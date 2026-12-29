//! Session-local travel and inventory. Reuse the desktop network
//! commands and account rating policy. The browser never supplies grid handles,
//! object UUIDs or inventory identifiers.
use crate::worker::ResultValue;
use aurora_net::{
    NetClient, NetCommand, NetEvent, control, handle_to_origin, origin_to_handle, parcel_flags, region_flags,
    search::{AgentAccess, SIM_ACCESS_ADULT, SIM_ACCESS_MATURE, SIM_ACCESS_PG},
};
use glam::Vec3;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[path = "controller_directory.rs"]
mod directory;
#[path = "controller_discovery.rs"]
mod discovery;
#[path = "controller_inventory.rs"]
mod inventory;
use aurora_net::map_item;

type Cell = [u16; 2];

#[derive(Default)]
pub(crate) struct Controller {
    cells: HashMap<Cell, Region>,
    last_block: Option<(Cell, Instant)>,
    last_query: Option<(String, Instant)>,
    access: AgentAccess,
    inventory: inventory::Browser,
    directory: directory::Directory,
    tools: discovery::Discovery,
    markers: HashMap<(u32, u32, u32), MapMarker>,
    marker_time: Option<Instant>,
    region_fly: bool,
    parcel_fly: bool,
    pub flying: bool,
    teleport: Option<Instant>,
    travel: &'static str,
}

struct MapMarker {
    kind: &'static str,
    name: String,
    extra: i32,
    extra2: i32,
}

struct Region {
    name: String,
    access: u8,
    agents: Option<u8>,
    at: Instant,
}

fn cell(handle: u64) -> Option<Cell> {
    let (x, y) = handle_to_origin(handle);
    Some([u16::try_from(x / 256).ok()?, u16::try_from(y / 256).ok()?])
}

fn parse_cell(v: &Value) -> Option<Cell> {
    let [x, y] = v.as_array()?.as_slice() else {
        return None;
    };
    Some([u16::try_from(x.as_u64()?).ok()?, u16::try_from(y.as_u64()?).ok()?])
}

fn destination(v: &Value) -> Option<Vec3> {
    let [x, y, z] = v.as_array()?.as_slice() else {
        return None;
    };
    let p = Vec3::new(x.as_f64()? as f32, y.as_f64()? as f32, z.as_f64()? as f32);
    ((0.0..256.0).contains(&p.x) && (0.0..256.0).contains(&p.y) && (0.0..=4096.0).contains(&p.z)).then_some(p)
}

impl Controller {
    pub fn discovery(&mut self, net: &NetClient, handle: Option<u64>, position: Vec3, op: &str, args: &Value, demo: bool) -> ResultValue {
        if demo {
            return Err("Requires an online session");
        }
        match op {
            "search" => self.directory.read(net, args, self.access),
            "area" => self.tools.area(net, handle, position, args),
            "experiences" => self.tools.experiences(net, args),
            _ => Err("Unknown tool"),
        }
    }

    pub(crate) fn set_inventory_guards(&mut self, blocked: std::collections::HashSet<uuid::Uuid>) {
        self.inventory.set_guards(blocked);
    }

    pub fn cancel_edit(&mut self) {
        self.inventory.cancel_edit();
    }

    pub fn event<'a>(&mut self, net: &NetClient, e: &'a NetEvent) -> Option<&'a aurora_net::inventory::FolderContents> {
        self.tools.event(e);
        self.directory.event(e);
        match e {
            NetEvent::LoggedIn(login) => {
                self.cells.clear();
                self.marker_time = None;
                self.markers.clear();
                self.access = AgentAccess::from_login(
                    &login.raw["agent_access_max"].to_string_value(),
                    &login.raw["agent_region_access"].to_string_value(),
                );
                self.inventory.init(login.agent_id, login.inventory_root);
            }
            NetEvent::InventoryTreeFetched {
                request,
                result,
                read_scope,
            } => {
                if let Some(command) = self.inventory.receive(
                    *request,
                    result.as_ref().ok().map(Vec::as_slice),
                    read_scope.as_ref().is_some_and(|scope| scope.upgrade().is_some()),
                ) {
                    net.send(command);
                }
                return self.inventory.take_move_readback(e);
            }
            NetEvent::InventoryEdited { request, result } => return self.inventory.edited(*request, result.as_ref().ok()),
            NetEvent::MainRegionChanged { .. } => {
                self.region_fly = false;
                self.parcel_fly = false;
            }
            NetEvent::RegionHandshake(info) if info.is_main => {
                self.region_fly = info.region_flags & region_flags::BLOCK_FLY == 0;
                if let Some(grid) = cell(info.handle) {
                    self.remember(grid, &info.name, info.sim_access);
                }
            }
            NetEvent::AgentParcel(parcel) => self.parcel_fly = parcel.flags & parcel_flags::ALLOW_FLY != 0,
            NetEvent::MapItems { item_type, items } if self.marker_time.is_some() => {
                for it in items {
                    if self.markers.len() >= 16384 {
                        break;
                    }
                    let kind = match *item_type {
                        map_item::TELEHUB if it.extra2 != 0 => "info",
                        map_item::TELEHUB => "hub",
                        map_item::PG_EVENT => "event",
                        map_item::MATURE_EVENT if self.access.can_access_mature() => "mature",
                        map_item::ADULT_EVENT if self.access.can_access_adult() => "adult",
                        map_item::LAND_FOR_SALE => "land",
                        map_item::LAND_FOR_SALE_ADULT if self.access.can_access_adult() => "land",
                        _ => continue,
                    };
                    self.markers.insert(
                        (*item_type, it.x, it.y),
                        MapMarker {
                            kind,
                            name: it.name.chars().take(100).collect(),
                            extra: it.extra,
                            extra2: it.extra2,
                        },
                    );
                }
            }
            NetEvent::MapBlocks { blocks, null_sims } => {
                for b in blocks {
                    if b.access == 255 {
                        // Name search replies end with a sentinel. Only a
                        // block query can declare a grid position empty.
                        if *null_sims {
                            self.cells.remove(&[b.x, b.y]);
                        }
                    } else {
                        self.remember([b.x, b.y], &b.name, b.access);
                        if let Some(row) = self.cells.get_mut(&[b.x, b.y]).filter(|r| r.name == b.name) {
                            row.agents = Some(b.agents);
                        }
                    }
                }
            }
            NetEvent::TeleportStarted { .. } | NetEvent::TeleportProgress { .. } => self.travel = "Teleporting",
            NetEvent::TeleportFailed { .. } => {
                self.teleport = None;
                self.travel = "Teleport failed";
            }
            NetEvent::TeleportLocal { flying } | NetEvent::TeleportFinished { flying, .. } => {
                self.flying = *flying;
                self.travel = "Arriving";
            }
            NetEvent::AgentMovementComplete { .. } if self.teleport.is_some() => {
                self.teleport = None;
                self.travel = "Arrived";
            }
            _ => {}
        }
        None
    }

    fn remember(&mut self, grid: Cell, name: &str, access: u8) {
        if name.is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
            return;
        }
        if self.cells.len() >= 4096 && !self.cells.contains_key(&grid) {
            self.cells.retain(|_, s| s.at.elapsed() < Duration::from_secs(90));
            if self.cells.len() >= 4096 {
                return;
            }
        }
        self.cells.insert(
            grid,
            Region {
                name: name.into(),
                access,
                agents: None,
                at: Instant::now(),
            },
        );
    }

    fn eligible(&self, r: &Region) -> bool {
        match r.access {
            SIM_ACCESS_PG => true,
            SIM_ACCESS_MATURE => self.access.can_access_mature(),
            SIM_ACCESS_ADULT => self.access.can_access_adult(),
            _ => false,
        }
    }

    pub fn map(&mut self, net: &NetClient, handle: Option<u64>, args: &Value, demo: bool) -> ResultValue {
        let here = handle.and_then(cell).or(demo.then_some([1000, 1000])).ok_or("Region unavailable")?;
        let center = if args["center"].is_null() {
            here
        } else {
            parse_cell(&args["center"]).ok_or("Invalid map coordinates")?
        };
        let query = args["query"].as_str().unwrap_or_default().trim().to_lowercase();
        if query.len() > 128 || query.chars().any(char::is_control) {
            return Err("Invalid region search");
        }
        let now = Instant::now();
        if demo {
            self.remember(here, "Demo", SIM_ACCESS_PG);
            self.remember([1001, 1000], "Demo East", SIM_ACCESS_PG);
        }
        // Polling only reads cached replies. Suppress repeated queries from
        // multiple open tabs without blocking a new search on the same area.
        if !demo && args["refresh"] == true {
            if self.marker_time.is_none_or(|t| t.elapsed() >= Duration::from_secs(600)) {
                self.marker_time = Some(now);
                self.markers.clear();
                // Match WorldMap::reload_items, with account maturity
                // checks before both requesting and accepting each class.
                let mut classes = vec![map_item::TELEHUB, map_item::PG_EVENT, map_item::LAND_FOR_SALE];
                if self.access.can_access_mature() {
                    classes.push(map_item::MATURE_EVENT);
                }
                if self.access.can_access_adult() {
                    classes.extend([map_item::ADULT_EVENT, map_item::LAND_FOR_SALE_ADULT]);
                }
                for item_type in classes {
                    net.send(NetCommand::MapItemRequest { item_type, handle: 0 });
                }
            }
            if self
                .last_block
                .is_none_or(|(c, t)| t.elapsed() >= Duration::from_millis(if c == center { 5000 } else { 350 }))
            {
                self.last_block = Some((center, now));
                let [x, y] = center;
                net.send(NetCommand::MapBlockRequest {
                    min_x: x.saturating_sub(2),
                    min_y: y.saturating_sub(2),
                    max_x: x.saturating_add(2),
                    max_y: y.saturating_add(2),
                    null_sims: true,
                });
            }
            if !query.is_empty()
                && self
                    .last_query
                    .as_ref()
                    .is_none_or(|(q, t)| t.elapsed() >= Duration::from_millis(if q == &query { 4000 } else { 350 }))
            {
                self.last_query = Some((query.clone(), now));
                // Same short-name convention as WorldMap::search_region.
                let name = if query.chars().count() < 3 {
                    format!("{query}#")
                } else {
                    query.clone()
                };
                net.send(NetCommand::MapNameRequest { name });
            }
        }
        let mut nearby = Vec::new();
        let mut matches = Vec::new();
        for (&grid, r) in &self.cells {
            if r.at.elapsed() >= Duration::from_secs(300) {
                continue;
            }
            let data = || json!({"grid":grid,"name":r.name,"access":r.access,"allowed":self.eligible(r),"agents":self.eligible(r).then_some(r.agents).flatten()});
            if grid[0].abs_diff(center[0]) <= 2 && grid[1].abs_diff(center[1]) <= 2 {
                nearby.push(data());
            }
            if !query.is_empty() && r.name.to_lowercase().contains(&query) {
                matches.push((r.name.to_lowercase(), data()));
            }
        }
        matches.sort_by(|a, b| a.0.cmp(&b.0));
        let results = matches.into_iter().take(32).map(|(_, r)| r).collect::<Vec<_>>();
        let markers = self
            .markers
            .iter()
            .filter_map(|(&(_, x, y), marker)| {
                let grid = [u16::try_from(x / 256).ok()?, u16::try_from(y / 256).ok()?];
                if grid[0].abs_diff(center[0]) <= 2
                    && grid[1].abs_diff(center[1]) <= 2
                    && self.cells.get(&grid).is_some_and(|r| self.eligible(r))
                {
                    Some(json!({"grid":grid,"position":[x%256,y%256],"kind":marker.kind,"name":marker.name,"extra":marker.extra,"extra2":marker.extra2}))
                } else {
                    None
                }
            })
            .take(512)
            .collect::<Vec<_>>();
        Ok(
            json!({"center":center,"here":here,"cells":nearby,"markers":markers,"results":results,"travel":self.travel_status(),"mature":self.access.can_access_mature(),"adult":self.access.can_access_adult()}),
        )
    }

    pub(crate) fn route_region(&self, grid: [u16; 2], name: &str) -> bool {
        self.cells.get(&grid).is_some_and(|region| {
            region.at.elapsed() < Duration::from_secs(300) && self.eligible(region) && region.name.to_lowercase() == name
        })
    }

    fn travel_command(&self, args: &Value) -> Result<NetCommand, &'static str> {
        let grid = parse_cell(&args["center"]).ok_or("Select a region")?;
        let target = self
            .cells
            .get(&grid)
            .filter(|s| s.at.elapsed() < Duration::from_secs(300) && args["region"].as_str() == Some(s.name.as_str()))
            .ok_or("Destination changed. Refresh the map.")?;
        if !self.eligible(target) {
            return Err("Region unavailable or outside the account rating");
        }
        let position = destination(&args["position"]).ok_or("Use local coordinates 0–255 and height 0–4096")?;
        let handle = origin_to_handle(u32::from(grid[0]) * 256, u32::from(grid[1]) * 256);
        Ok(NetCommand::TeleportTo {
            handle,
            position,
            look_at: Vec3::X,
        })
    }

    pub fn travel(&mut self, net: &NetClient, op: &str, args: &Value, demo: bool) -> ResultValue {
        if demo {
            return Err("Teleport requires an online avatar");
        }
        if self.teleport.is_some_and(|t| t.elapsed() < Duration::from_secs(45)) {
            return Err("Waiting for the previous teleport");
        }
        let command = if op == "home" {
            NetCommand::TeleportHome
        } else {
            self.travel_command(args)?
        };
        self.teleport = Some(Instant::now());
        self.travel = "Teleport requested";
        net.send(command);
        Ok(json!({"queued":true}))
    }

    pub fn flight_flag(&self) -> u32 {
        if self.flying { control::FLY } else { 0 }
    }
    pub fn can_fly(&self) -> bool {
        self.region_fly && self.parcel_fly
    }
    pub fn posture(&mut self, net: &NetClient, op: &str, args: &Value, demo: bool) -> ResultValue {
        match op {
            "sit" if self.flying => return Err("Land before sitting"),
            "sit" | "stand" => {
                if !demo {
                    net.send(NetCommand::OneShotControl(if op == "sit" {
                        control::SIT_ON_GROUND
                    } else {
                        control::STAND_UP
                    }));
                }
            }
            "fly" => {
                let enabled = args["enabled"].as_bool().ok_or("Specify flight mode")?;
                if enabled && !demo && !self.can_fly() {
                    return Err("Flight is restricted or parcel information has not arrived");
                }
                self.flying = enabled;
            }
            _ => return Err("Unknown posture"),
        }
        Ok(json!({"queued":true,"flying":self.flying}))
    }

    pub fn viewer_area(&self, args: &Value) -> ResultValue {
        self.tools.viewer_area(args)
    }

    pub fn viewer_catalog(&mut self, page: Value) -> ResultValue {
        self.inventory.viewer_catalog(page)
    }

    pub fn viewer_item(&self, args: &Value) -> ResultValue {
        self.inventory.viewer_item(args)
    }

    pub fn inventory(&mut self, net: &NetClient, args: &Value, demo: bool) -> ResultValue {
        self.inventory.browse(net, args, demo)
    }

    pub fn travel_status(&self) -> &str {
        if self.teleport.is_some_and(|t| t.elapsed() >= Duration::from_secs(45)) {
            "Teleport unconfirmed"
        } else {
            self.travel
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn walk_crosses_only_an_expected_accessible_neighbour_and_waits_for_its_avatar() {
        use crate::route::{Route, Step};
        let mut c = Controller::default();
        let now = Instant::now();
        let start = origin_to_handle(25600, 51200);
        let east = origin_to_handle(25856, 51200);
        let here = Vec3::new(255.5, 125., 32.);
        let mut r = Route::default();
        let mut args = json!({"cross_regions":true,"points":[{"region":"East","grid":[101,200],"position":[3,125,20]}]});
        assert!(r.start(&args, Some(start), "Home", here, now, &c).is_err());
        c.remember([101, 200], "East", SIM_ACCESS_ADULT);
        assert!(r.start(&args, Some(start), "Home", here, now, &c).is_err());
        c.remember([101, 200], "East", SIM_ACCESS_PG);
        c.remember([102, 200], "Far", SIM_ACCESS_PG);
        let far = json!({"cross_regions":true,"points":[{"region":"Far","grid":[102,200],"position":[3,125,20]}]});
        assert!(r.start(&far, Some(start), "Home", here, now, &c).is_err());
        let scene = crate::scene::Scene::default();
        for expected in [true, false] {
            r.start(&args, Some(start), "Home", here, now, &c).expect("adjoining region");
            assert_eq!(r.step(Some(start), here, now, &scene, true), Step::Walk(Vec3::X));
            if !expected {
                assert!(!r.enter_region(origin_to_handle(25600, 51456), now));
                assert!(!r.active());
                break;
            }
            assert!(r.enter_region(east, now));
            assert_eq!(r.step(Some(east), here, now, &scene, false), Step::Idle);
            assert!(r.enter_region(east, now));
            let later = now + Duration::from_secs(3);
            assert_eq!(
                r.step(Some(east), Vec3::new(0., 125., 30.), later, &scene, true),
                Step::Walk(Vec3::X)
            );
            assert_eq!(r.step(Some(east), Vec3::new(3., 125., 30.), later, &scene, true), Step::Stop);
            assert_eq!(r.status()["reason"], "Walk completed");
        }
        args["cross_regions"] = json!(false);
        assert!(r.start(&args, Some(start), "Home", here, now, &c).is_err());
    }

    #[test]
    fn teleport_uses_verified_name_coordinates_and_rating() {
        let mut controller = Controller::default();
        let mut request = json!({"center":[100,200],"position":[128,192,35],"region":"Example"});
        assert!(controller.travel_command(&request).is_err());
        controller.remember([100, 200], "Example", SIM_ACCESS_ADULT);
        assert!(controller.travel_command(&request).is_err());
        controller.remember([100, 200], "Example", SIM_ACCESS_PG);
        let NetCommand::TeleportTo { position, handle, .. } = controller.travel_command(&request).expect("allowed") else {
            panic!("unexpected command")
        };
        assert_eq!(handle_to_origin(handle), (25600, 51200));
        assert_eq!(position, Vec3::new(128., 192., 35.));
        request["position"] = json!([256, 192, 35]);
        assert!(controller.travel_command(&request).is_err());
        request["position"] = json!([0, 0, 30]);
        request["region"] = json!("Old name");
        assert!(controller.travel_command(&request).is_err());
        request["center"] = json!([-1, 0]);
        assert!(parse_cell(&request["center"]).is_none());
    }
}
