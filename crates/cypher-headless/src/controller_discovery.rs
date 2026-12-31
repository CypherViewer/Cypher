//! Region-local object names and personal experience lists. All identifiers
//! stay on the worker. Request object family details only with Area Search
//! attached, in small batches nearest the avatar.
use super::{Duration, HashMap, Instant, NetClient, NetCommand, NetEvent, ResultValue, Value, Vec3, json};
use aurora_net::experience::ExperienceListKind as List;
use uuid::Uuid;

#[derive(Default)]
struct AreaInfo {
    local: u32,
    flags: u32,
    click: u8,
    mine: bool,
    price: Option<i32>,
}

#[derive(Default)]
pub(super) struct Discovery {
    handle: Option<u64>,
    region: String,
    agent: Option<Uuid>,
    properties: HashMap<Uuid, AreaInfo>,
    selected: HashMap<Uuid, Uuid>,
    issued: Option<Instant>,
    roots: HashMap<u32, (Uuid, Vec3)>,
    names: HashMap<Uuid, (String, String)>,
    asked: HashMap<Uuid, Instant>,
    last: Option<Instant>,
    started: Option<Instant>,
    lists: HashMap<List, Option<Vec<Uuid>>>,
    details: HashMap<Uuid, Value>,
    wanted: std::collections::HashSet<Uuid>,
}

impl Discovery {
    fn region(&mut self, handle: u64) {
        if self.handle != Some(handle) {
            self.handle = Some(handle);
            self.region.clear();
            self.names.clear();
            self.roots.clear();
            self.properties.clear();
            self.selected.clear();
            self.asked.clear();
        }
    }
    fn remove(&mut self, local: u32) {
        if let Some((id, _)) = self.roots.remove(&local) {
            self.names.remove(&id);
            self.properties.remove(&id);
            self.asked.remove(&id);
        }
    }
    pub fn event(&mut self, event: &NetEvent) {
        match event {
            NetEvent::LoggedIn(login) => {
                *self = Self::default();
                self.agent = Some(login.agent_id);
                self.region(login.region_handle());
            }
            NetEvent::LoggedOut | NetEvent::Disconnected { .. } => *self = Self::default(),
            NetEvent::MainRegionChanged { handle } | NetEvent::AgentMovementComplete { handle, .. } => self.region(*handle),
            NetEvent::RegionHandshake(info) if info.is_main => {
                self.region(info.handle);
                self.region = info.name.clone();
            }
            NetEvent::ObjectUpdates { handle, objects } if self.handle == Some(*handle) => {
                for obj in objects {
                    if obj.parent_id != 0 || obj.pcode != 9 || !obj.position.is_finite() || obj.full_id.is_nil() {
                        self.remove(obj.local_id);
                        continue;
                    }
                    if self.roots.get(&obj.local_id).is_some_and(|(id, _)| *id != obj.full_id) {
                        self.remove(obj.local_id);
                    }
                    if self.roots.len() < 32768 || self.roots.contains_key(&obj.local_id) {
                        self.roots.insert(obj.local_id, (obj.full_id, obj.position));
                        let info = self.properties.entry(obj.full_id).or_default();
                        info.local = obj.local_id;
                        info.flags = obj.update_flags;
                        info.click = obj.click_action;
                    }
                }
            }
            NetEvent::TerseUpdates { handle, updates } if self.handle == Some(*handle) => {
                for obj in updates {
                    if let Some((_, pos)) = self.roots.get_mut(&obj.local_id)
                        && obj.position.is_finite()
                    {
                        *pos = obj.position;
                    }
                }
            }
            NetEvent::ObjectsKilled { handle, local_ids } if self.handle == Some(*handle) => {
                for &local in local_ids {
                    self.remove(local);
                }
            }
            NetEvent::ObjectProperties(rows) => {
                for r in rows {
                    if self.asked.contains_key(&r.object_id) {
                        if let Some(info) = self.properties.get_mut(&r.object_id) {
                            info.mine = !r.owner_id.is_nil() && Some(r.owner_id) == self.agent;
                            info.price = (r.sale_type != 0 && r.sale_price >= 0).then_some(r.sale_price);
                        }
                        self.names.insert(
                            r.object_id,
                            (r.name.chars().take(128).collect(), r.description.chars().take(256).collect()),
                        );
                    }
                }
            }
            NetEvent::ExperienceList { kind, ids } if self.started.is_some() => {
                self.lists.insert(
                    *kind,
                    ids.as_ref()
                        .map(|ids| ids.iter().filter(|id| !id.is_nil()).copied().take(1024).collect()),
                );
            }
            NetEvent::ExperienceInfo(rows) if self.started.is_some() => {
                for r in rows {
                    if self.wanted.contains(&r.id) {
                        self.details.insert(r.id,json!({"name":r.name.chars().take(128).collect::<String>(),"description":r.description.chars().take(512).collect::<String>(),"grid":r.grid_wide(),"invalid":r.invalid()}));
                    }
                }
            }
            _ => {}
        }
    }

    // Only targets from the latest result page can be used by the hosted
    // viewer. Never forward browser-provided object identifiers.
    pub fn viewer_area(&self, args: &Value) -> ResultValue {
        let stale = "Search results changed. Refresh Area Search.";
        let key = args["target"].as_str().and_then(|v| Uuid::parse_str(v).ok()).ok_or(stale)?;
        let id = self.selected.get(&key).ok_or(stale)?;
        let info = self.properties.get(id).ok_or(stale)?;
        if !self.issued.is_some_and(|at| at.elapsed() < Duration::from_secs(120)) || self.roots.get(&info.local).is_none_or(|r| r.0 != *id)
        {
            return Err(stale);
        }
        Ok(json!({"region":self.handle.ok_or(stale)?,"object":id}))
    }

    pub fn area(&mut self, net: &NetClient, handle: Option<u64>, pos: Vec3, args: &Value) -> ResultValue {
        let handle = handle.filter(|h| Some(*h) == self.handle).ok_or("Region unavailable")?;
        let radius = args["radius"].as_u64().unwrap_or(32).clamp(1, 256) as f32;
        let term = args["query"].as_str().unwrap_or("").trim().to_lowercase();
        if term.len() > 128 || !pos.is_finite() {
            return Err("Invalid area search");
        }
        let mut nearby: Vec<_> = self
            .roots
            .values()
            .filter_map(|&(id, p)| {
                let d = p.distance(pos);
                (d <= radius).then_some((d, id, p))
            })
            .collect();
        let order = |a: &(f32, Uuid, Vec3), b: &(f32, Uuid, Vec3)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1));
        let total = nearby.len();
        if total > 256 {
            nearby.select_nth_unstable_by(256, order);
            nearby.truncate(256);
        }
        nearby.sort_unstable_by(order);
        let now = Instant::now();
        if self.last.is_none_or(|t| t.elapsed() >= Duration::from_millis(500)) {
            let mut sent = 0;
            for &(_, id, _) in &nearby {
                if sent >= 8 {
                    break;
                }
                let fresh = self.names.contains_key(&id) && args["refresh"] != true;
                if !fresh && self.asked.get(&id).is_none_or(|t| t.elapsed() >= Duration::from_secs(30)) {
                    self.asked.insert(id, now);
                    net.send(NetCommand::RequestObjectProperties { handle, object: id });
                    sent += 1;
                }
            }
            self.last = Some(now);
        }
        let mut read = 0;
        let mut rows = Vec::new();
        let previous: HashMap<_, _> = self.selected.drain().map(|(key, id)| (id, key)).collect();
        self.issued = Some(now);
        for (distance, id, p) in nearby {
            if let Some((name, description)) = self.names.get(&id) {
                read += 1;
                if !term.is_empty() && !name.to_lowercase().contains(&term) && !description.to_lowercase().contains(&term) {
                    continue;
                }
                let Some(info) = self.properties.get(&id) else { continue };
                let key = previous.get(&id).copied().unwrap_or_else(Uuid::new_v4);
                self.selected.insert(key, id);
                // Same simulator flags as Cypher's ui/area_search/model::Kind.
                // Object rights for edits are checked independently at selection.
                let f = info.flags;
                rows.push(
                    json!({"target":key,"name":name,"description":description,"distance":distance.round() as u32,"position":p.to_array(),
                    "physical":f&1!=0,"phantom":f&(1<<10)!=0,"temporary":f&(1<<29)!=0,"scripted":f&(1<<6)!=0,
                    "mine":info.mine,"click":info.click,"price":info.price}),
                );
            }
        }
        Ok(json!({"rows":rows,"read":read,"total":total,"region":self.region,"grid":super::cell(handle),"pending":read<total.min(256)}))
    }

    pub fn experiences(&mut self, net: &NetClient, args: &Value) -> ResultValue {
        let kind = match args["category"].as_str() {
            Some("allowed") => List::Allowed,
            Some("blocked") => List::Blocked,
            Some("admin") => List::Admin,
            Some("owned") => List::Owned,
            Some("contributor") => List::Contributor,
            _ => return Err("Select an experience list"),
        };
        if self.started.is_none() || args["refresh"] == true && self.started.is_some_and(|t| t.elapsed() >= Duration::from_secs(15)) {
            self.started = Some(Instant::now());
            self.lists.clear();
            self.details.clear();
            self.wanted.clear();
            net.send(NetCommand::MyExperiences);
        }
        let Some(Some(ids)) = self.lists.get(&kind) else {
            return Ok(
                json!({"pending":!self.lists.contains_key(&kind)&&self.started.is_some_and(|t|t.elapsed()<Duration::from_secs(12)),"rows":[],"unavailable":true}),
            );
        };
        let mut request = Vec::new();
        for &id in ids {
            if self.wanted.insert(id) {
                request.push(id);
            }
            if request.len() >= 32 {
                break;
            }
        }
        if !request.is_empty() {
            net.send(NetCommand::ExperienceInfo(request));
        }
        let rows: Vec<_> = ids.iter().filter_map(|id| self.details.get(id)).collect();
        Ok(json!({"pending":rows.len()<ids.len(),"rows":rows,"total":ids.len()}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn region_change_and_kill_drop_object_details() {
        let mut d = Discovery::default();
        d.region(1);
        let id = Uuid::new_v4();
        d.roots.insert(2, (id, Vec3::ZERO));
        d.names.insert(id, ("Example".into(), String::new()));
        d.event(&NetEvent::ObjectsKilled {
            handle: 1,
            local_ids: vec![2],
        });
        assert!(d.roots.is_empty() && d.names.is_empty());
        d.roots.insert(2, (id, Vec3::ZERO));
        d.region(2);
        assert!(d.roots.is_empty());
    }
}

#[cfg(test)]
mod area_tests {
    use super::*;
    #[test]
    fn area_selection_requires_an_issued_current_region_target() {
        let mut tools = Discovery::default();
        let key = Uuid::new_v4();
        let id = Uuid::new_v4();
        tools.region(99);
        tools.roots.insert(5, (id, Vec3::ZERO));
        tools.properties.insert(
            id,
            AreaInfo {
                local: 5,
                ..Default::default()
            },
        );
        tools.issued = Some(Instant::now());
        tools.selected.insert(key, id);
        let args = json!({"target":key});
        assert!(tools.viewer_area(&json!({"target":id})).is_err());
        assert_eq!(tools.viewer_area(&args).expect("valid handle")["object"], json!(id));
        tools.roots.insert(5, (Uuid::new_v4(), Vec3::ZERO));
        assert!(tools.viewer_area(&args).is_err());
        tools.region(100);
        assert!(tools.viewer_area(&args).is_err());
    }
}
