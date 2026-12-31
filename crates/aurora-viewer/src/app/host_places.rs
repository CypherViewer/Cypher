//! Remote Places reads the desktop's own catalog, Favorites and visit
//! storage. The browser receives expiring selection handles, never asset
//! IDs, resident IDs, inventory IDs, SLURLs from disk or parcel media URLs.
use super::App;
use crate::{
    ui::places::model,
    world::{inventory::actions, landmarks, tphistory::HistoryItem},
};
use aurora_net::{NetCommand, NetEvent, home, parcel_flags as pf, region_flags as rf};
use glam::{DVec3, Vec3};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
use uuid::Uuid;

const STALE: &str = "This place changed. Refresh and select it again.";
const LIMIT: usize = 48;
type ResultValue = Result<Value, &'static str>;

#[derive(Clone)]
enum Target {
    Landmark {
        item: Uuid,
        original: Option<Uuid>,
        asset: Uuid,
        name: String,
    },
    Visit(HistoryItem),
    Session {
        index: usize,
        // A Back/Forward target expires as soon as the playhead moves.
        from: Option<usize>,
        at: i64,
        handle: u64,
        position: Vec3,
    },
    Here {
        handle: u64,
        parcel: i32,
        position: Vec3,
    },
}

struct Grant {
    key: Uuid,
    target: Target,
    agent: Uuid,
    at: Instant,
}

#[derive(Clone, Copy)]
enum Pending {
    Home,
    Travel { arrival: Option<u64>, local: bool },
}

struct Receipt {
    ticket: Uuid,
    request: Pending,
    at: Instant,
    outcome: Option<bool>,
}

#[derive(Default)]
pub(super) struct State {
    grants: VecDeque<Grant>,
    receipt: Option<Receipt>,
}

impl State {
    fn grant(&mut self, agent: Uuid, target: Target) -> String {
        while self.grants.len() >= 512 {
            self.grants.pop_front();
        }
        let key = Uuid::new_v4();
        self.grants.push_back(Grant {
            key,
            agent,
            target,
            at: Instant::now(),
        });
        key.to_string()
    }
    fn take(&mut self, args: &Value, agent: Uuid, consume: bool) -> Result<Target, &'static str> {
        let key = parse_key(args)?;
        let index = self
            .grants
            .iter()
            .position(|g| g.key == key && g.agent == agent && g.at.elapsed() < Duration::from_secs(600))
            .ok_or(STALE)?;
        if consume {
            self.grants.remove(index).map(|g| g.target).ok_or(STALE)
        } else {
            Ok(self.grants[index].target.clone())
        }
    }
    fn begin(&mut self, request: Pending) -> Value {
        let ticket = Uuid::new_v4();
        self.receipt = Some(Receipt {
            ticket,
            request,
            at: Instant::now(),
            outcome: None,
        });
        json!({"pending":true,"ticket":ticket.to_string()})
    }
    fn status(&self, args: &Value) -> ResultValue {
        let ticket = parse_key(args)?;
        let receipt = self.receipt.as_ref().filter(|r| r.ticket == ticket).ok_or(STALE)?;
        match receipt.outcome {
            Some(ok) => Ok(json!({"pending":false,"confirmed":ok})),
            None if receipt.at.elapsed() < Duration::from_secs(45) => Ok(json!({"pending":true})),
            None => Err("No confirmation received from the simulator."),
        }
    }
    pub(super) fn observe(&mut self, event: &NetEvent) {
        if matches!(
            event,
            NetEvent::LoggedIn(_) | NetEvent::LoggedOut | NetEvent::Disconnected { .. } | NetEvent::LoginCanceled
        ) {
            *self = Self::default();
            return;
        }
        let Some(receipt) = self
            .receipt
            .as_mut()
            .filter(|r| r.outcome.is_none() && r.at.elapsed() < Duration::from_secs(45))
        else {
            return;
        };
        match (&mut receipt.request, event) {
            (Pending::Home, NetEvent::HomeLocation(home::Reply::Set(_)) | NetEvent::HomeAlert(home::Alert::Set)) => {
                receipt.outcome = Some(true)
            }
            (Pending::Home, NetEvent::HomeLocation(_) | NetEvent::HomeAlert(_)) => receipt.outcome = Some(false),
            (Pending::Travel { arrival, .. }, NetEvent::TeleportFinished { handle, .. }) => *arrival = Some(*handle),
            (Pending::Travel { local, .. }, NetEvent::TeleportLocal { .. }) => *local = true,
            (Pending::Travel { arrival, local }, NetEvent::AgentMovementComplete { handle, .. }) if *local || *arrival == Some(*handle) => {
                receipt.outcome = Some(true)
            }
            (Pending::Travel { .. }, NetEvent::TeleportFailed { .. }) => receipt.outcome = Some(false),
            _ => (),
        }
    }
}

fn parse_key(args: &Value) -> Result<Uuid, &'static str> {
    args["target"].as_str().and_then(|s| Uuid::parse_str(s).ok()).ok_or(STALE)
}

fn visible_visit(item: &HistoryItem) -> bool {
    item.global.is_finite()
        && item.global != DVec3::ZERO
        && item.global.x >= 0.0
        && item.global.y >= 0.0
        && item.date.is_finite()
        && (item.slurl.is_empty() || crate::slurl::parse(&item.slurl).is_some_and(|place| place.grid.is_none()))
}

pub(super) fn location(map: &crate::world::worldmap::WorldMap, global: DVec3, hint: &str) -> Value {
    let (x, y) = map.local_xy(global.x, global.y);
    let name = map.sim_at_global(global.x, global.y).map_or(hint, |(_, sim)| sim.name.as_str());
    json!({"grid":[(global.x/256.).floor() as u32,(global.y/256.).floor() as u32],"region":name,"position":[x,y,global.z]})
}

fn fixed_location(handle: u64, name: &str, position: Vec3) -> Value {
    json!({"grid":[handle>>40,(handle&0xffff_ffff)>>8],"region":name,"position":position.to_array()})
}

// Build links from a resolved, visible coordinate, as ui::places::slurl_at
// does, never from the history file's arbitrary persisted URL.
fn display_location(mut point: Value) -> Value {
    let Some(region) = point["region"].as_str().filter(|s| !s.trim().is_empty()) else {
        return point;
    };
    let pos = &point["position"];
    if let (Some(x), Some(y), Some(z)) = (pos[0].as_f64(), pos[1].as_f64(), pos[2].as_f64()) {
        let p = Vec3::new(x as f32, y as f32, z as f32);
        if p.is_finite() {
            let link = crate::slurl::make(region, p);
            point["slurl"] = Value::String(link);
        }
    }
    point
}

fn clicked_landmark(app: &App, item: Uuid, asset: Uuid, name: &str) -> Result<Uuid, &'static str> {
    let inv = &app.world.inventory;
    let row = landmarks::inventory_item(inv, item).ok_or(STALE)?;
    if row.asset_id != asset
        || asset.is_nil()
        || row.name != name
        || actions::library(inv, item)
        || ![model::FOLDER_FAVORITES, model::FOLDER_LANDMARKS]
            .into_iter()
            .any(|ty| actions::in_type(inv, item, ty))
        || actions::in_type(inv, item, 14)
        || actions::in_type(inv, row.id, 14)
    {
        return Err(STALE);
    }
    Ok(asset)
}

impl App {
    // A Favorites row can be a copy or link. Reveal only the original
    // identified by the Places model, rechecked in the current Inventory.
    pub(super) fn hosted_place_original(&self, token: &str) -> Result<Uuid, &'static str> {
        let owner = self.world.agent_id;
        if self.settings.rlva_enabled
            || self.world.rlva.has("showloc")
            || self.world.rlva.has("showinv")
            || owner.is_nil()
            || !self.in_world()
        {
            return Err(STALE);
        }
        let key = Uuid::parse_str(token).map_err(|_| STALE)?;
        let grant = self
            .host_places
            .grants
            .iter()
            .find(|g| g.key == key && g.agent == owner && g.at.elapsed() < Duration::from_secs(600))
            .ok_or(STALE)?;
        let Target::Landmark {
            item,
            asset,
            name,
            original: Some(original),
        } = &grant.target
        else {
            return Err(STALE);
        };
        clicked_landmark(self, *item, *asset, name)?;
        let inv = &self.world.inventory;
        inv.items
            .get(original)
            .filter(|row| {
                row.id == *original
                    && row.asset_type == 3
                    && row.asset_id == *asset
                    && actions::in_type(inv, *original, model::FOLDER_LANDMARKS)
            })
            .map(|row| row.id)
            .ok_or(STALE)
    }
    pub(super) fn hosted_places(&mut self, args: &Value) -> ResultValue {
        if self.settings.rlva_enabled || self.world.rlva.has("showloc") || self.world.agent_id.is_nil() || !self.in_world() {
            return Err("Places unavailable in this session.");
        }
        let action = args["action"].as_str().unwrap_or("");
        let query = args["query"].as_str().unwrap_or("").trim().to_lowercase();
        if query.len() > 512 {
            return Err("Search text too long.");
        }
        let offset = args["offset"].as_u64().unwrap_or(0) as usize;
        let category = args["category"].as_str().unwrap_or_default();
        match action {
            "radar" => self.hosted_map_radar(args),
            "landmarks" | "favorites" => self.hosted_landmarks(action == "favorites", category, &query, offset),
            "history" | "session" => self.hosted_visits(action == "session", &query, offset),
            "land" | "region" => self.hosted_land_info(action == "land"),
            "status" => self.host_places.status(args),
            "map" | "teleport" | "set_home" => self.hosted_place_action(action, args),
            _ => Err("Unknown Places action."),
        }
    }

    // Share the native radar's privacy-filtered sightings, with no
    // contact-list dump. Only loaded residents of the current region
    // can be joined with the streamed scene's anonymous mini-map marks.
    fn hosted_map_radar(&self, args: &Value) -> ResultValue {
        let w = &self.world;
        let here = w.main_region.ok_or(STALE)?;
        let people: Vec<_> = crate::world::radar::sightings(w)
            .into_iter()
            .filter(|a| a.region == here && a.position.is_finite() && a.id != w.agent_id && !a.id.is_nil() && w.rlva_can_name(a.id))
            .take(512)
            .map(|a| {
                json!({"id":a.id,"name":w.person_name(&a.id).unwrap_or_default(),"position":a.position.to_array(),
                "friend":w.social.friends.get(&a.id).is_some(),"altitude":a.altitude_known,"sitting":a.sitting,"typing":a.typing})
            })
            .collect();
        let mut result = json!({"grid":[here>>40,(here&0xffff_ffff)>>8],"region":w.region_name(),
            "people":people,"water":w.main_water_height(),"generation":w.map.overlay_generation});
        if args["input"]["mini"] == true {
            // Native MapCamera follows a detached camera, but ordinary
            // orbit stays centred on the avatar. Use the rendered eye from
            // the stream in the browser so it stays aligned with the frame.
            result["detached"] = json!(self.camera.away_from_avatar());
            result["distance"] = json!(self.settings.draw_distance);
            // Only standard, live neighbouring regions. Public tile imagery
            // alone must never supply a name or a teleport destination.
            let grid = |handle: u64| [(handle >> 40) as u32, ((handle & 0xffff_ffff) >> 8) as u32];
            let [gx, gy] = grid(here);
            let mut neighbours = Vec::new();
            for (&handle, region) in &w.regions {
                let [x, y] = grid(handle);
                if handle == here
                    || gx.abs_diff(x) > 1
                    || gy.abs_diff(y) > 1
                    || region.name.is_empty()
                    || region.info.as_ref().is_none_or(|i| i.size_x != 256 || i.size_y != 256)
                {
                    continue;
                }
                neighbours.push(json!({"grid":[x,y],"region":region.name}));
            }
            result["neighbours"] = Value::Array(neighbours);
        }
        if args["input"]["parcels"] == true
            && args["input"]["generation"] != result["generation"]
            && let Some((width, height, data)) = w.map.overlays.get(&here)
            && *width == 64
            && *height == 64
            && data.len() == 4096
        {
            // ui/minimap::rasterize_parcels on the standard 4 m grid. Expose
            // just west/south lines, sale/auction and collision cells.
            let collision = w.map.collision.as_ref().filter(|c| c.handle == here);
            let mut cells = Vec::new();
            for (i, &b) in data.iter().enumerate() {
                let k = b & 7;
                let mut bits = b & 0xc0;
                if matches!(k, 4 | 5) {
                    bits |= k;
                }
                if collision.is_some_and(|c| c.cell(i as u32 % 64, i as u32 / 64, 64)) {
                    bits |= 8;
                }
                if bits != 0 {
                    cells.push((i, bits));
                }
            }
            result["parcels"] = json!(cells);
        }
        Ok(result)
    }

    fn hosted_landmarks(&mut self, favorites: bool, order: &str, query: &str, offset: usize) -> ResultValue {
        let world = &mut self.world;
        let inv = &mut world.inventory;
        if inv.owner != world.agent_id {
            return Err("Inventory is not ready.");
        }
        let missing = landmarks::unfetched_folders(inv);
        for &id in missing.iter().take(16) {
            inv.request(id);
        }
        let catalog = model::catalog(inv, &world.landmarks, &world.map, &world.tp_storage.items, false);
        let mut places = if favorites {
            model::favorites(&catalog, world.favorites.list(inv))
        } else {
            catalog.landmarks
        };
        places.retain(|p| p.matches(query));
        if !favorites || !order.is_empty() {
            model::sort(
                &mut places,
                match order {
                    "date" => model::PlacesSort::Created,
                    "name" => model::PlacesSort::Name,
                    _ => model::PlacesSort::Visit,
                },
            );
        }
        let count = places.len();
        let mut rows = Vec::new();
        for p in places.iter().skip(offset).take(LIMIT) {
            let item = if favorites { p.favorite } else { p.item };
            let Some(item) = item else { continue };
            let Some(original) = landmarks::inventory_item(inv, item) else {
                continue;
            };
            if actions::library(inv, item) || actions::in_type(inv, item, 14) || actions::in_type(inv, original.id, 14) {
                continue;
            }
            let source = p
                .item
                .and_then(|id| landmarks::inventory_item(inv, id))
                .filter(|s| {
                    s.asset_id == original.asset_id
                        && !s.asset_id.is_nil()
                        && aurora_net::inventory::owned_by(s, world.agent_id)
                        && !actions::library(inv, s.id)
                        && !actions::in_type(inv, s.id, 14)
                        && actions::in_type(inv, s.id, model::FOLDER_LANDMARKS)
                })
                .map(|s| s.id);
            let token = (!original.asset_id.is_nil()).then(|| {
                self.host_places.grant(
                    world.agent_id,
                    Target::Landmark {
                        item,
                        original: source,
                        asset: original.asset_id,
                        name: original.name.clone(),
                    },
                )
            });
            let folder = inv
                .items
                .get(&item)
                .and_then(|entry| inv.folders.get(&entry.parent))
                .map(|f| f.info.name.as_str());
            let point = p
                .global
                .filter(|g| g.is_finite())
                .map(|g| display_location(location(&world.map, g, &p.region)));
            rows.push(json!({"target":token,"name":p.name,"region":p.region,"folder":folder,
                "note":p.note.chars().take(255).collect::<String>(),"favorite":p.favorite.is_some(),
                "created":p.created,"last":p.last_visit,"location":point,"original":source.is_some(),"rating":p.rating}));
        }
        Ok(json!({"rows":rows,"count":count,"offset":offset,"limit":LIMIT,"loading":!missing.is_empty()}))
    }

    fn hosted_visits(&mut self, session: bool, query: &str, offset: usize) -> ResultValue {
        let world = &self.world;
        let mut rows = Vec::new();
        let count;
        let mut navigation = Value::Null;
        if session {
            let current = world.tp_history.session();
            // Use exactly the native adjacent session entries, even while
            // the displayed page has been filtered. Never skip a hidden stop.
            let mut adjacent = |index: usize| -> Option<Value> {
                let e = current
                    .items
                    .get(index)
                    .filter(|e| !e.is_hidden() && e.grid.is_none() && e.position.is_finite())?;
                let target = self.host_places.grant(
                    world.agent_id,
                    Target::Session {
                        index,
                        from: Some(current.current),
                        at: e.at,
                        handle: e.handle,
                        position: e.position,
                    },
                );
                Some(json!({"target":target,"name":e.title()}))
            };
            let back = current.current.checked_sub(1).and_then(&mut adjacent);
            let forward = current.current.checked_add(1).and_then(adjacent);
            navigation = json!({"back":back,"forward":forward});
            let entries: Vec<_> = current
                .items
                .iter()
                .enumerate()
                .rev()
                .filter(|(_, e)| !e.is_hidden() && e.grid.is_none() && e.position.is_finite() && e.title().to_lowercase().contains(query))
                .collect();
            count = entries.len();
            for (index, e) in entries.into_iter().skip(offset).take(LIMIT) {
                let token = self.host_places.grant(
                    world.agent_id,
                    Target::Session {
                        index,
                        from: None,
                        at: e.at,
                        handle: e.handle,
                        position: e.position,
                    },
                );
                rows.push(json!({"target":token,"name":e.title(),"region":e.region,"last":e.at,
                    "current":index==current.current,"location":display_location(fixed_location(e.handle,&e.region,e.position))}));
            }
        } else {
            let mut entries: Vec<_> = world
                .tp_storage
                .items
                .iter()
                .filter(|e| visible_visit(e) && e.title.to_lowercase().contains(query))
                .collect();
            entries.sort_by(|a, b| b.date.total_cmp(&a.date));
            count = entries.len();
            for e in entries.into_iter().skip(offset).take(LIMIT) {
                let token = self.host_places.grant(world.agent_id, Target::Visit(e.clone()));
                let (name, region) = model::split_title(&e.title);
                rows.push(
                    json!({"target":token,"name":name,"region":region,"last":e.date,"location":display_location(location(&world.map,e.global,&region))}),
                );
            }
        }
        Ok(json!({"rows":rows,"count":count,"offset":offset,"limit":LIMIT,"navigation":navigation}))
    }

    fn hosted_land_info(&mut self, include_parcel: bool) -> ResultValue {
        let world = &self.world;
        let info = world.main().and_then(|r| r.info.as_deref()).ok_or("Waiting for region details.")?;
        let position = world.agent.position;
        if !position.is_finite() || Some(info.handle) != world.main_region || !world.movement_complete {
            return Err("Waiting for arrival.");
        }
        let f = info.region_flags;
        let region = json!({
            "location":fixed_location(info.handle,&info.name,position),
            "name":info.name,"rating":info.sim_access,"product":info.product_name,
            "size":[info.size_x,info.size_y],"water":info.water_height,"billable":info.billable_factor,
            "manager":info.is_estate_manager,"owner":info.owner==world.agent_id,
            "allow":{"fly":f&rf::BLOCK_FLY==0,"damage":f&rf::ALLOW_DAMAGE!=0,
                "terraform":f&rf::BLOCK_TERRAFORM==0,"resell":f&rf::BLOCK_LAND_RESELL==0,
                "direct":f&rf::ALLOW_DIRECT_TELEPORT!=0,"parcel":f&rf::ALLOW_PARCEL_CHANGES!=0,
                "scripts":f&(rf::SKIP_SCRIPTS|rf::ESTATE_SKIP_SCRIPTS)==0,"voice":f&rf::ALLOW_VOICE!=0,
                "search":f&rf::BLOCK_PARCEL_SEARCH==0,"push":f&rf::RESTRICT_PUSHOBJECT==0}
        });
        if !include_parcel {
            return Ok(region);
        }
        let p = world.parcel.as_deref().ok_or("Waiting for parcel details.")?;
        let f = p.flags;
        let home = (world.can_set_home() && !world.teleporting && !self.demo).then(|| {
            self.host_places.grant(
                world.agent_id,
                Target::Here {
                    handle: info.handle,
                    parcel: p.local_id,
                    position,
                },
            )
        });
        let mut parcel = json!({
            "region":region,"home":home,"name":p.name,"description":p.desc.chars().take(1024).collect::<String>(),
            "area":p.area,"group":p.is_group_owned,"owner":p.owner_id==world.agent_id,
            "public":p.owner_id.is_nil(),"claim":p.claim_date,"sale":f&pf::FOR_SALE!=0,"price":p.sale_price,
            "landing":p.landing_type,"point":p.user_location.to_array(),
        });
        parcel["objects"] = json!({
            "capacity":p.max_prims,"used":p.total_prims,"owner_prims":p.owner_prims,"group_prims":p.group_prims,
            "other":p.other_prims,"return":p.other_clean_time,"bonus":p.prim_bonus,
            "region_capacity":p.sim_max_prims,"region_used":p.sim_total_prims,
            "media":!p.media_url.is_empty(),"music":!p.music_url.is_empty(),
        });
        parcel["allow"] = json!({"fly":f&pf::ALLOW_FLY!=0,"voice":f&pf::ALLOW_VOICE_CHAT!=0,
                "scripts":f&pf::ALLOW_OTHER_SCRIPTS!=0,"group_scripts":f&pf::ALLOW_GROUP_SCRIPTS!=0,
                "objects":f&pf::CREATE_OBJECTS!=0,"group_objects":f&pf::CREATE_GROUP_OBJECTS!=0,
                "entry":f&pf::ALLOW_ALL_OBJECT_ENTRY!=0,"group_entry":f&pf::ALLOW_GROUP_OBJECT_ENTRY!=0,
                "landmarks":f&pf::ALLOW_LANDMARK!=0,"damage":f&pf::ALLOW_DAMAGE!=0,
                "terraform":f&pf::ALLOW_TERRAFORM!=0,"push":f&pf::RESTRICT_PUSHOBJECT==0 && !p.region_push_override,
                "listed":f&pf::SHOW_DIRECTORY!=0,"group_access":f&pf::USE_ACCESS_GROUP!=0,
                "access_list":f&pf::USE_ACCESS_LIST!=0,"ban_list":f&pf::USE_BAN_LIST!=0,
                "passes":f&pf::USE_PASS_LIST!=0,"local_sound":f&pf::SOUND_LOCAL!=0,
                "visibility":p.have_new_parcel_limit_data.then_some(p.see_avatars)});
        Ok(parcel)
    }

    fn hosted_place_action(&mut self, action: &str, args: &Value) -> ResultValue {
        let resolve = action == "map";
        if !resolve {
            if self.demo || args["enabled"] != true {
                return Err("Confirm the requested action first.");
            }
            if self.world.teleporting
                || !self.world.movement_complete
                || self
                    .host_places
                    .receipt
                    .as_ref()
                    .is_some_and(|r| r.outcome.is_none() && r.at.elapsed() < Duration::from_secs(45))
            {
                return Err("A request is still pending.");
            }
        }
        let target = self.host_places.take(args, self.world.agent_id, !resolve)?;
        match target {
            Target::Here { handle, parcel, position } => {
                // Like BarAction::SetHome, with an additional stale-selection
                // check. The simulator alone confirms that this land allows it.
                if action != "set_home"
                    || !self.world.can_set_home()
                    || self.world.main_region != Some(handle)
                    || self.world.parcel.as_ref().is_none_or(|p| p.local_id != parcel)
                    || !self.world.agent.position.is_finite()
                    || self.world.agent.position.distance(position) > 1.0
                {
                    return Err("Location changed or unavailable. Refresh About Land.");
                }
                let command = self.world.set_home_here().ok_or(STALE)?;
                self.send(command);
                return Ok(self.host_places.begin(Pending::Home));
            }
            _ if action == "set_home" => return Err(STALE),
            Target::Landmark { item, asset, name, .. } => {
                let asset = clicked_landmark(self, item, asset, &name)?;
                if resolve {
                    return match self.world.landmarks.resolve(asset) {
                        landmarks::Resolved::Pending => Ok(json!({"pending":true})),
                        landmarks::Resolved::Failed => Err("Could not read this landmark."),
                        landmarks::Resolved::Ready { global, .. } if global.is_finite() && global.x >= 0.0 && global.y >= 0.0 => {
                            let point = location(&self.world.map, global, "");
                            if point["region"] == "" {
                                let x = (global.x / 256.).floor() as i64;
                                let y = (global.y / 256.).floor() as i64;
                                self.world.map.want_regions(x, y, x, y);
                                return Ok(json!({"pending":true}));
                            }
                            Ok(json!({"location":display_location(point)}))
                        }
                        _ => Err(STALE),
                    };
                }
                if !self.request_user_teleport(NetCommand::TeleportLandmark(asset), name, false) {
                    return Err("Teleport unavailable.");
                }
            }
            Target::Visit(item) => {
                if !visible_visit(&item) || !self.world.tp_storage.items.contains(&item) {
                    return Err(STALE);
                }
                if resolve {
                    return Ok(
                        json!({"location":display_location(location(&self.world.map,item.global,&model::split_title(&item.title).1))}),
                    );
                }
                self.teleport_history_item(item);
            }
            Target::Session {
                index,
                from,
                at,
                handle,
                position,
            } => {
                let session = self.world.tp_history.session();
                if from.is_some_and(|i| i != session.current || i.abs_diff(index) != 1) {
                    return Err(STALE);
                }
                let Some(e) = session
                    .items
                    .get(index)
                    .filter(|e| e.handle == handle && e.position == position && e.at == at && !e.is_hidden() && e.grid.is_none())
                else {
                    return Err(STALE);
                };
                if resolve {
                    return Ok(json!({"location":display_location(fixed_location(handle,&e.region,e.position))}));
                }
                let entry = self.world.tp_history.go_to(index).ok_or(STALE)?;
                self.teleport_history(Some(entry));
            }
        }
        Ok(self.host_places.begin(Pending::Travel {
            arrival: None,
            local: false,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_and_foreign_places_are_unusable() {
        let mut state = State::default();
        let agent = Uuid::new_v4();
        let token = state.grant(
            agent,
            Target::Here {
                handle: 2,
                parcel: 1,
                position: Vec3::ZERO,
            },
        );
        let args = json!({"target":token});
        assert!(state.take(&args, Uuid::new_v4(), true).is_err());
        assert!(state.take(&args, agent, false).is_ok());
        assert!(state.take(&args, agent, true).is_ok());
        assert!(state.take(&args, agent, true).is_err());
        let token = state.grant(
            agent,
            Target::Here {
                handle: 2,
                parcel: 2,
                position: Vec3::ZERO,
            },
        );
        state.observe(&NetEvent::LoggedOut);
        assert!(state.take(&json!({"target":token}), agent, true).is_err());
    }

    #[test]
    fn display_links_are_rebuilt_from_resolved_locations() {
        let point = display_location(fixed_location(0, "Demo region", Vec3::new(4.6, 7.7, 33.1)));
        assert!(point["slurl"].as_str().is_some_and(|v| v.ends_with("/Demo%20region/5/8/33")));
        assert!(display_location(fixed_location(0, "", Vec3::ZERO))["slurl"].is_null());
    }

    #[test]
    fn home_needs_a_simulator_reply() {
        let mut state = State::default();
        let request = state.begin(Pending::Home);
        let args = json!({"target":request["ticket"]});
        assert_eq!(state.status(&args).expect("submitted")["pending"], true);
        state.observe(&NetEvent::HomeAlert(home::Alert::NotHere));
        assert_eq!(state.status(&args).expect("refused")["confirmed"], false);
        let retry = state.begin(Pending::Home);
        assert!(state.status(&args).is_err());
        state.observe(&NetEvent::HomeLocation(home::Reply::Set(Vec3::ZERO)));
        assert_eq!(
            state.status(&json!({"target":retry["ticket"]})).expect("accepted")["confirmed"],
            true
        );
    }
}
