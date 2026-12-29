//! Build Tool linksets, with explicit MCP targets. A roots-only link
//! absorbs each source family. A delink names individual prims. Check
//! each family before planning and again on send, then wait for the
//! complete parent graph instead of assuming the first update is final.
use super::{Expect, Target, World, invalid, not_allowed, stale};
use aurora_net::build::BuildCmd;
use folderstorm_mcp_bridge::{ToolError, protocol::building::LINK_MAX};
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Clone, Debug)]
pub(super) struct Topology {
    pub root: Uuid,
    pub linked: Vec<Uuid>,
    pub detached: Vec<Uuid>,
    region: u64,
}

impl Topology {
    pub fn affected(&self) -> impl Iterator<Item = Uuid> + '_ {
        std::iter::once(self.root).chain(self.linked.iter().chain(&self.detached).copied())
    }

    pub fn seen(&self, world: &World) -> bool {
        let Some(root) = world.objects.index_of_uuid(&self.root) else {
            return false;
        };
        let prim = |id: &Uuid| {
            world
                .objects
                .index_of_uuid(id)
                .and_then(|i| world.objects.get(i))
                .filter(|o| o.key.region == self.region)
        };
        if world.main_region != Some(self.region) || prim(&self.root).is_none_or(|o| o.parent_id != 0) {
            return false;
        }
        // A late object update for only one former source root is not
        // sufficient. Its children must also have arrived at this root.
        if !self
            .linked
            .iter()
            .all(|id| prim(id).is_some_and(|o| world.objects.parent_of(o) == Some(root)))
        {
            return false;
        }
        self.detached
            .iter()
            .all(|id| prim(id).is_some_and(|o| o.parent_id == 0 && world.objects.children_of(&o.key).is_empty()))
            && crate::build::family(world, root).len() == self.linked.len() + 1
    }
}

/// Use the same selection as build::family, including a check for
/// occupants (excluded by that helper). The MCP editor cannot estimate
/// animated mesh costs, so it declines them instead of guessing.
fn members(world: &World, root: usize) -> Result<Vec<usize>, ToolError> {
    let prims = crate::build::family(world, root);
    if prims.len() > LINK_MAX {
        return Err(not_allowed("the linkset exceeds the tool's prim limit"));
    }
    for &i in &prims {
        let o = world.objects.get(i).ok_or_else(|| stale("a member is no longer loaded"))?;
        if (i == root && o.parent_id != 0)
            || (i != root && world.objects.parent_of(o) != Some(root))
            || o.full_id.is_nil()
            || o.key.local_id == 0
        {
            return Err(not_allowed("select fully loaded rezzed linksets"));
        }
        // A child may carry no permission bits. The native linked editor
        // applies its root's effective rights and checks the prim's locks.
        if !crate::build::can_transform(world, i, true, crate::build::EditMode::Move)
            || o.update_flags & super::FLAGS_USE_PHYSICS != 0
            || o.is_client_preview()
            || o.extra.extended_mesh_flags.unwrap_or_default() & aurora_prim::extra::EXTENDED_MESH_ANIMATED != 0
            || world
                .objects
                .children_of(&o.key)
                .iter()
                .any(|&child| world.objects.get(child).is_none_or(|c| c.is_avatar()))
        {
            return Err(not_allowed(
                "link changes require editable, movable, unoccupied, nonphysical prims without animated mesh",
            ));
        }
    }
    Ok(prims)
}

pub(super) fn plan(
    world: &World,
    t: &Target,
    link: bool,
    all: bool,
    children: &[Target],
    validate: &dyn Fn(Uuid) -> Result<Target, ToolError>,
) -> Result<(BuildCmd, Expect), ToolError> {
    let root = t.root_idx;
    let handle = t.handle;
    let mut roots = vec![root];
    let mut selected = HashSet::new();
    for c in children {
        if c.handle != handle || c.idx == root || !selected.insert(c.idx) {
            return Err(invalid("each selection must be distinct from the destination and in its region"));
        }
        if link {
            if c.root_idx != c.idx {
                return Err(invalid("link complete roots only. Unlink a child first to move it independently"));
            }
            roots.push(c.idx);
        } else if c.root_idx != root {
            return Err(invalid("unlink only children belonging to the specified root"));
        }
    }
    if link {
        if t.idx != root || all || roots.len() < 2 {
            return Err(invalid("link requires a destination root and at least one source root"));
        }
        if !world.rlva_can_link(&roots) {
            return Err(not_allowed("an RLV restriction forbids linking"));
        }
    } else {
        if children.is_empty() && !all {
            if t.idx == root {
                return Err(invalid("specify one child, a root and children, or a root with all=true"));
            }
            selected.insert(t.idx);
        } else if t.idx != root || (all && !children.is_empty()) {
            return Err(invalid("use a root with either children or all=true"));
        }
        if !world.rlva_can_unlink(root) {
            return Err(not_allowed("an RLV restriction forbids unlinking"));
        }
    }
    let mut topology = Topology {
        root: t.root,
        region: handle,
        linked: Vec::new(),
        detached: Vec::new(),
    };
    let mut local_ids = Vec::new();
    let mut seen = HashSet::new();
    for &r in &roots {
        let family = members(world, r)?;
        if family.len() + seen.len() > LINK_MAX || (link && family.len() + seen.len() > world.link_limit()) {
            return Err(not_allowed("the combined linksets exceed the prim limit"));
        }
        for i in family {
            let prim = world.objects.get(i).ok_or_else(|| stale("missing prim"))?;
            let member = validate(prim.full_id)?;
            if member.idx != i || member.root_idx != r || member.handle != handle || !seen.insert(member.local_id) {
                return Err(stale("a member of the selection changed"));
            }
            if link && i == r {
                local_ids.push(member.local_id);
            }
            if i == root {
                continue;
            }
            if !link && (all || selected.remove(&i)) {
                topology.detached.push(member.object);
                local_ids.push(member.local_id);
            } else {
                topology.linked.push(member.object);
            }
        }
    }
    let command = if link {
        BuildCmd::Link { handle, local_ids }
    } else {
        if local_ids.is_empty() || !selected.is_empty() {
            return Err(invalid("no matching child selection in that linkset"));
        }
        // A whole-family selection includes the original root. For
        // selected children never add the root implicitly, even if all
        // currently visible children were named.
        if all {
            local_ids.push(t.local_id);
        }
        BuildCmd::Delink { handle, local_ids }
    };
    Ok((command, Expect::Linkset(topology)))
}
