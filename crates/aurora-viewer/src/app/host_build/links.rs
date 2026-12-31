//! Browser linkset drafts reuse the MCP family planner and receipt. The
//! browser holds short-lived handles, never object UUIDs or packet local IDs.
use super::{App, Focus, INVALID, LOCKED, ResultOf, STALE, Selected, Selection};
use crate::{
    build,
    mcp_bridge::{
        building::{self, Topology},
        objects::{self, Target},
    },
    ui::context::flags::{OBJECT_GROUP_OWNED, OBJECT_MOVE},
};
use aurora_net::{NetCommand, NetEvent, build::BuildCmd};
use folderstorm_mcp_bridge::protocol::building::LINK_MAX;
use glam::Vec3;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};
use uuid::Uuid;

const MAX_AGE: Duration = Duration::from_secs(120);
const EXPIRED: &str = "Link selection changed or expired. Clear the list and select again.";
const RESTRICTED: &str =
    "Linking requires movable, stationary prims you own and can modify. Check seats, physics, restrictions and the region limit.";

#[derive(Clone)]
struct Root {
    selection: Box<Selected>,
    token: Uuid,
    agent: Uuid,
    at: Instant,
    version: u64,
}

impl Root {
    fn summary(&self) -> Value {
        let o = &self.selection;
        json!({"token":self.token, "name":o.properties.as_ref().map(|p|p.name.chars().take(128).collect::<String>()),
            "position":o.pose.position.to_array(), "parts":o.members.len()+1})
    }
    fn valid(&self, ev: &NetEvent) -> bool {
        let o = &self.selection;
        match ev {
            NetEvent::ObjectProperties(props) => !props.iter().any(|p| {
                (p.object_id == o.id
                    && (p.owner_id != self.agent || (p.full && o.properties.as_ref().is_none_or(|old| old.name != p.name))))
                    || (p.owner_id != self.agent && o.members.iter().any(|(_, id)| *id == p.object_id))
            }),
            NetEvent::ObjectsKilled { handle, local_ids } if *handle == o.key.region => {
                !local_ids.contains(&o.key.local_id) && !o.members.iter().any(|(key, _)| local_ids.contains(&key.local_id))
            }
            _ => true,
        }
    }
}

enum Operation {
    Link,
    Unlink(Vec<usize>),
    Dissolve,
}

struct Review {
    token: Uuid,
    selection: Uuid,
    roots: Vec<Root>,
    operation: Operation,
}

#[derive(Default)]
pub(super) struct Pool {
    saved: Vec<Root>,
    review: Option<Review>,
}

impl Pool {
    pub(super) fn observe(&mut self, ev: &NetEvent) {
        if !matches!(ev, NetEvent::ObjectsKilled { .. } | NetEvent::ObjectProperties(_)) {
            return;
        }
        self.saved.retain(|r| r.valid(ev));
        if self.review.as_ref().is_some_and(|r| r.roots.iter().any(|root| !root.valid(ev))) {
            self.review = None;
        }
    }
}

fn handle(value: &Value) -> ResultOf<Uuid> {
    value.as_str().and_then(|s| Uuid::parse_str(s).ok()).ok_or(INVALID)
}

fn operation(input: &Value, count: usize) -> ResultOf<Operation> {
    if input.as_object().is_none_or(|args| args.len() != 1) || count == 0 || count >= LINK_MAX {
        return Err(INVALID);
    }
    if input["all"] == true {
        return Ok(Operation::Dissolve);
    }
    let items = input["children"]
        .as_array()
        .filter(|v| !v.is_empty() && v.len() <= count)
        .ok_or(INVALID)?;
    let mut seen = HashSet::new();
    let mut selected = Vec::new();
    for item in items {
        let part = item
            .as_u64()
            .and_then(|v| usize::try_from(v).ok())
            .filter(|&v| v > 0 && v <= count && seen.insert(v))
            .ok_or(INVALID)?;
        selected.push(part);
    }
    Ok(Operation::Unlink(selected))
}

impl App {
    fn link_snapshot(&self, selected: &Selection, allow_child: bool) -> ResultOf<Root> {
        let Focus::Object(o) = &selected.focus else { return Err(STALE) };
        if (!allow_child && o.child.is_some()) || o.members.len() >= LINK_MAX || selected.at.elapsed() >= MAX_AGE || !self.hosted_part(o)?.3
        {
            return Err(LOCKED);
        }
        let idx = self.hosted_root(o)?;
        let mut root = o.clone();
        root.child = None;
        Ok(Root {
            selection: root,
            token: Uuid::new_v4(),
            agent: selected.agent,
            at: selected.at,
            version: building::fingerprint(&self.world, idx),
        })
    }

    fn link_targets(&self, r: &Root, map: &mut HashMap<Uuid, Target>) -> ResultOf<()> {
        let o = &r.selection;
        let w = &self.world;
        if r.agent != w.agent_id || r.at.elapsed() >= MAX_AGE {
            return Err(EXPIRED);
        }
        let (idx, _, _, editable) = self.hosted_part(o)?;
        let root = w.objects.get(idx).ok_or(STALE)?;
        if !editable
            || root.update_flags & OBJECT_MOVE == 0
            || root.position.distance(w.agent.position) > 256.0
            || building::fingerprint(w, idx) != r.version
        {
            return Err(EXPIRED);
        }
        let owner = o.properties.as_ref().ok_or(LOCKED)?.owner_id;
        for id in std::iter::once(o.id).chain(o.members.iter().map(|p| p.1)) {
            let t = objects::hosted_build_target(w, id, owner).map_err(|_| RESTRICTED)?;
            let prim = w.objects.get(t.idx).ok_or(STALE)?;
            if t.root_idx != idx
                || prim.update_flags & OBJECT_GROUP_OWNED != 0
                || (!prim.owner_id.is_nil() && prim.owner_id != owner)
                || prim.velocity != Vec3::ZERO
                || prim.angular_velocity != Vec3::ZERO
                || self.build.edits_object(w, &id)
                || !build::selectable(w, t.idx)
                || !build::passes_select_filters(w, &self.settings.build, t.idx)
                || map.insert(id, t).is_some()
            {
                return Err(RESTRICTED);
            }
        }
        Ok(())
    }

    fn plan_links(&self, review: &Review) -> ResultOf<(BuildCmd, Topology)> {
        let mut targets = HashMap::new();
        for root in &review.roots {
            self.link_targets(root, &mut targets)?;
        }
        let first = &review.roots.first().ok_or(INVALID)?.selection;
        let root = targets.get(&first.id).ok_or(STALE)?;
        let ids: Vec<_> = match &review.operation {
            Operation::Link => review.roots.iter().skip(1).map(|r| r.selection.id).collect(),
            Operation::Unlink(items) => items.iter().map(|i| first.members[*i - 1].1).collect(),
            Operation::Dissolve => Vec::new(),
        };
        let children = ids
            .iter()
            .map(|id| targets.get(id).cloned().ok_or(STALE))
            .collect::<ResultOf<Vec<_>>>()?;
        building::hosted_link_plan(
            &self.world,
            root,
            matches!(review.operation, Operation::Link),
            matches!(review.operation, Operation::Dissolve),
            &children,
            &targets,
        )
        .map_err(|_| RESTRICTED)
    }

    pub(super) fn hosted_links(&mut self, action: &str, args: &Value) -> ResultOf<Value> {
        let target = handle(&args["target"])?;
        let selected = self.host_build.selection(target, &self.world)?;
        let input = &args["input"];
        if action == "link_apply" {
            if args["enabled"] != true || input.as_object().is_none_or(|a| a.len() != 1) {
                return Err(INVALID);
            }
            let token = handle(&input["review"])?;
            let review = self
                .host_build
                .links
                .review
                .take()
                .filter(|r| r.selection == target && r.token == token)
                .ok_or(EXPIRED)?;
            let (cmd, expected) = self.plan_links(&review)?;
            self.send(NetCommand::Build(cmd));
            return Ok(self.host_build.begin(self.world.agent_id, super::Pending::Links(expected)));
        }
        if action == "link_add" {
            let root = self.link_snapshot(selected, false)?;
            self.link_targets(&root, &mut HashMap::new())?;
            let pool = &mut self.host_build.links;
            pool.saved
                .retain(|r| r.at.elapsed() < MAX_AGE && r.agent == root.agent && r.selection.key.region == root.selection.key.region);
            if let Some(old) = pool
                .saved
                .iter()
                .find(|r| r.selection.id == root.selection.id && r.version == root.version)
            {
                return Ok(old.summary());
            }
            if pool.saved.len() >= LINK_MAX {
                return Err("Too many saved roots. Wait for the previous selections to expire.");
            }
            let reply = root.summary();
            pool.saved.push(root);
            return Ok(reply);
        }
        let (roots, operation) = if action == "link_review" {
            if input.as_object().is_none_or(|a| a.len() != 2) {
                return Err(INVALID);
            }
            let first = handle(&input["root"])?;
            let others = input["others"]
                .as_array()
                .filter(|v| !v.is_empty() && v.len() < LINK_MAX)
                .ok_or(INVALID)?;
            let mut roots = Vec::new();
            let mut count = 0;
            for id in std::iter::once(Ok(first)).chain(others.iter().map(handle)) {
                let token = id?;
                let root = self.host_build.links.saved.iter().find(|r| r.token == token).ok_or(EXPIRED)?;
                count += root.selection.members.len() + 1;
                if count > LINK_MAX {
                    return Err("The selected linksets exceed the prim limit.");
                }
                roots.push(root.clone());
            }
            (roots, Operation::Link)
        } else {
            let root = self.link_snapshot(selected, true)?;
            let operation = operation(input, root.selection.members.len())?;
            (vec![root], operation)
        };
        let review = Review {
            token: Uuid::new_v4(),
            selection: target,
            roots,
            operation,
        };
        let (_, topology) = self.plan_links(&review)?;
        let response = json!({"review":review.token,"roots":review.roots.iter().map(Root::summary).collect::<Vec<_>>(),
            "parts":1+topology.linked.len(), "detached":topology.detached.len()});
        self.host_build.links.review = Some(review);
        Ok(response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hosted_build_unlink_requires_unambiguous_children() {
        for bad in [
            json!({}),
            json!({"all":false}),
            json!({"children":[]}),
            json!({"children":[0]}),
            json!({"children":[3]}),
            json!({"children":[1,1]}),
            json!({"children":[1],"all":true}),
            json!({"all":true,"extra":1}),
        ] {
            assert!(operation(&bad, 2).is_err());
        }
        assert!(matches!(operation(&json!({"all":true}), 2), Ok(Operation::Dissolve)));
        assert!(matches!(operation(&json!({"children":[2,1]}),2),Ok(Operation::Unlink(list)) if list==[2,1]));
    }
}
