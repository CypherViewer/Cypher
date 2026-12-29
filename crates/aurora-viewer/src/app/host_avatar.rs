//! Authenticated in-world avatar tools. Commands resolve opaque handles
//! against the current native catalog before invoking the desktop action.
//! Send display labels only, never asset identifiers, descriptions, gesture
//! steps, scripts, gesture chat, server diagnostics or raw inventory records.
use super::App;
use crate::{
    ao::State,
    ui::{ao, appearance::items, gestures},
    world::{
        appearance,
        bridge::LockMode,
        inventory::{FetchState, actions},
        outfit_folders, wearable_favorites as favorites,
    },
};
use aurora_net::inventory::owned_by;
use serde_json::{Value, json};
use std::{
    hash::{BuildHasher, Hash, RandomState},
    sync::LazyLock,
    time::Instant,
};
use uuid::Uuid;

type Reply = Result<Value, &'static str>;
const PAGE: usize = 60;
const STALE: &str = "Selection changed. Refresh and select again.";

// Process-local random keys and the native login session isolate even two
// successive logins of the same avatar. Handles are selectors, never permission.
struct Scope(Uuid);
impl Scope {
    fn token(&self, kind: &str, id: impl Hash) -> String {
        static KEYS: LazyLock<RandomState> = LazyLock::new(RandomState::new);
        format!("{:016x}", KEYS.hash_one((self.0, kind, id)))
    }
    fn resolve(&self, kind: &str, ids: impl Iterator<Item = Uuid>, args: &Value) -> Result<Uuid, &'static str> {
        let target = args["target"].as_str().filter(|v| v.len() == 16).ok_or(STALE)?;
        let mut found = ids.filter(|id| self.token(kind, *id) == target);
        let id = found.next().ok_or(STALE)?;
        if found.next().is_some() {
            return Err(STALE);
        }
        Ok(id)
    }

    // Native Gestures permits a range or a Ctrl selection. Resolve every
    // opaque handle before submitting one action, bounded to one visible page.
    fn gesture_selection(&self, catalog: &[Uuid], args: &Value) -> Result<Vec<Uuid>, &'static str> {
        let Some(items) = args["changes"].get("items") else {
            return self.resolve("gesture", catalog.iter().copied(), args).map(|id| vec![id]);
        };
        let items = items.as_array().filter(|items| (2..=PAGE).contains(&items.len())).ok_or(STALE)?;
        if args["changes"]["confirmed"] != true {
            return Err(STALE);
        }
        let mut requested = std::collections::HashSet::new();
        for token in items {
            if !requested.insert(token.as_str().filter(|key| key.len() == 16).ok_or(STALE)?) {
                return Err(STALE);
            }
        }
        let mut matched = Vec::new();
        let mut found = std::collections::HashSet::new();
        for &id in catalog {
            let token = self.token("gesture", id);
            if requested.contains(token.as_str()) {
                if !found.insert(token) {
                    return Err(STALE);
                }
                matched.push(id);
            }
        }
        (matched.len() == requested.len()).then_some(matched).ok_or(STALE)
    }
}

// Labels can be freely renamed to contain an asset UUID (even inside a
// link or a longer word). Filter before truncating the exposed text.
fn label(text: &str) -> String {
    static UUID: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new("(?i)[0-9a-f]{8}(?:-?[0-9a-f]{4}){3}-?[0-9a-f]{12}").expect("constant UUID pattern"));
    UUID.replace_all(text, "…").chars().filter(|c| !c.is_control()).take(160).collect()
}

// ui/ao/slot.rs::Order. Manual preserves the shuffle flag and the
// configured interval for a later switch back to automatic playback.
fn reviewed_cycle(saved: &crate::ao::Cycle, changes: &Value) -> Result<crate::ao::Cycle, &'static str> {
    let mut edit = saved.clone();
    match changes["order"].as_str() {
        Some("manual") => edit.cycle = false,
        Some(order @ ("sequence" | "shuffle")) => {
            let seconds = changes["seconds"].as_f64().ok_or(STALE)?;
            if seconds != 0.0 && !(0.01..=86400.0).contains(&seconds) {
                return Err(STALE);
            }
            edit.cycle = true;
            edit.random = order == "shuffle";
            edit.seconds = ((seconds * 100.0).round() / 100.0) as f32;
        }
        _ => return Err(STALE),
    }
    Ok(edit)
}

fn enabled(args: &Value) -> Result<bool, &'static str> {
    args["enabled"].as_bool().ok_or("Expected an on/off value.")
}

fn page(args: &Value) -> Result<(String, usize), &'static str> {
    let query = args["query"].as_str().unwrap_or_default();
    let offset = args["offset"].as_u64().unwrap_or_default();
    if query.len() > 512 || offset > 10_000_000 {
        return Err("Invalid search or page.");
    }
    Ok((query.trim().to_lowercase(), offset as usize))
}

impl App {
    // Share the desktop Attach To menu with Inventory. Callers also require
    // a fresh, eligible Attach action, including the current COF readiness.
    fn hosted_attachment_choices(&self, item: Uuid) -> Vec<(u8, String, String, bool)> {
        let w = &self.world;
        let inv = &w.inventory;
        let (Some(login), Some(it)) = (self.hosted_scope(), inv.items.get(&item)) else {
            return Vec::new();
        };
        if inv.owner.is_nil()
            || inv.owner != w.agent_id
            || it.id != item
            || it.asset_type != 6
            || !owned_by(it, w.agent_id)
            || actions::library(inv, item)
            || actions::in_type(inv, it.parent, 14)
            || appearance::is_bridge(inv, item)
            || items::worn_items(w).contains(&item)
        {
            return Vec::new();
        }
        let scope = Scope(login);
        let locks = w.rlva_wear_locks();
        let mut choices: Vec<_> = w
            .avatar_lib
            .attach_points
            .iter()
            .filter_map(|(&point, attachment)| {
                if point == 0 || !locks.wear(inv, item, point).add {
                    return None;
                }
                let name = w
                    .avatar_lib
                    .attach_names
                    .get(&point)
                    .map(String::as_str)
                    .unwrap_or(aurora_i18n::tr!("common-attachment"));
                let name = label(items::point_name(name));
                let title = if attachment.hud { name } else { format!("{name} ({point})") };
                Some((point, scope.token("attach-point", (item, point)), title, attachment.hud))
            })
            .collect();
        choices.sort_by_cached_key(|(point, _, title, hud)| (*hud, title.to_lowercase(), *point));
        choices
    }

    pub(super) fn hosted_attachment_points(&self, item: Uuid) -> Vec<Value> {
        self.hosted_attachment_choices(item)
            .into_iter()
            .map(|(_, id, name, hud)| json!({"id":id,"name":name,"hud":hud}))
            .collect()
    }

    pub(super) fn hosted_attachment_point(&self, item: Uuid, token: &str) -> Result<u8, &'static str> {
        let mut matches = self.hosted_attachment_choices(item).into_iter().filter(|(_, id, _, _)| id == token);
        let point = matches.next().ok_or(STALE)?.0;
        matches.next().is_none().then_some(point).ok_or(STALE)
    }

    pub(super) fn hosted_gesture_token(&self, id: Uuid) -> Option<String> {
        Some(Scope(self.hosted_scope()?).token("gesture", id))
    }

    pub(super) fn hosted_worn_token(&self, id: Uuid) -> Option<String> {
        Some(Scope(self.hosted_scope()?).token("worn", id))
    }

    pub(super) fn hosted_avatar(&mut self, args: &Value) -> Reply {
        let scope = Scope(self.hosted_scope().ok_or("No active session.")?);
        let action = args["action"].as_str().ok_or("Missing avatar action.")?;
        if matches!(
            action,
            "gestures"
                | "gesture_active"
                | "gesture_play"
                | "gesture_stop"
                | "appearance"
                | "wearableFavorites"
                | "favorite_wear"
                | "worn"
                | "outfit"
                | "outfit_review"
                | "outfit_wear"
                | "outfit_add"
                | "outfit_save_as"
                | "outfit_remove"
                | "outfit_item"
                | "worn_touch"
                | "temporary_touch"
                | "worn_remove"
                | "layer_in"
                | "layer_out"
        ) && (self.world.inventory.owner.is_nil() || self.world.inventory.owner != self.world.agent_id)
        {
            return Err("Avatar inventory is loading.");
        }
        match action {
            "gestures" | "gesture_play" | "gesture_stop" | "gesture_active" => self.hosted_gestures(&scope, action, args),
            "appearance" | "worn" | "outfit" | "outfit_review" | "outfit_wear" | "outfit_add" | "outfit_save_as" | "outfit_remove"
            | "outfit_item" | "worn_remove" | "worn_touch" | "temporary_touch" | "layer_in" | "layer_out" | "wearableFavorites"
            | "favorite_wear" => self.hosted_outfits(&scope, action, args),
            "ao" | "ao_enabled" | "ao_set" | "ao_next" | "ao_previous" | "ao_reload" | "ao_steps" | "ao_choose" | "ao_option"
            | "ao_cycle" => self.hosted_ao(&scope, action, args),
            "animationExplorer" | "animation_stop" => self.hosted_animation_log(&scope, action, args),
            "movelock" | "lock_enabled" | "lock_mode" | "lock_repair" => self.hosted_lock(action, args),
            _ => Err("Unknown avatar action."),
        }
    }

    fn hosted_gestures(&mut self, scope: &Scope, action: &str, args: &Value) -> Reply {
        let (q, offset) = page(args)?;
        let inv = &mut self.world.inventory;
        // Match App::show_gestures. Only request unknown folders in the
        // gesture system tree. The catalog excludes Trash and Library.
        if action == "gestures" && offset == 0 {
            let unknown: Vec<_> = inv
                .folders
                .values()
                .filter(|f| f.state == FetchState::Unknown)
                .filter(|f| f.info.type_default == 21 || actions::in_type(inv, f.info.id, 21))
                .take(32)
                .map(|f| f.info.id)
                .collect();
            for id in unknown {
                inv.request(id);
            }
        }
        self.gesture_state.ui.refresh_catalog(inv);
        let catalog = &self.gesture_state.ui.catalog;
        let manager = &self.gesture_state.manager;
        // Playing an inactive gesture can activate it and send chat.
        // Do not apply the confirmation to an edited definition or an
        // item whose activation changed while the dialog was open.
        let play_key = |id: Uuid| {
            inv.items
                .get(&id)
                .map(|it| scope.token("gesture-play", (id, it.asset_id, &it.name, manager.active.contains(&id))))
        };
        if action == "gesture_active" {
            let ids = scope.gesture_selection(catalog, args)?;
            self.gesture_action(gestures::Action::Active(ids, enabled(args)?));
            return Ok(json!({"requested":true}));
        }
        if action != "gestures" {
            let id = scope.resolve("gesture", catalog.iter().copied(), args)?;
            let act = match action {
                "gesture_stop" => gestures::Action::Stop(id),
                "gesture_play" => {
                    if args["changes"]["confirmed"] != true || args["changes"]["revision"] != play_key(id).ok_or(STALE)? {
                        return Err(STALE);
                    }
                    if !manager.enabled || self.world.rlva.has("sendgesture") {
                        return Err("Gesture playback is disabled.");
                    }
                    if manager.is_playing(id) {
                        return Err("Gesture is already playing.");
                    }
                    gestures::Action::Play(id)
                }
                _ => return Err(STALE),
            };
            self.gesture_action(act);
            return Ok(json!({"requested":true}));
        }
        let active_only = args["changes"]["active"].as_bool().unwrap_or(false);
        let mut rows = Vec::new();
        let mut total = 0;
        // GesturesUi::refresh_rows sorts the entire catalog before paging.
        // Loading a replacement gesture must not reuse its old key or trigger.
        let mut ordered = std::borrow::Cow::Borrowed(catalog.as_slice());
        let sort = args["changes"]["sort"].as_str().unwrap_or("name");
        if matches!(sort, "trigger" | "key") {
            ordered.to_mut().sort_by_cached_key(|id| {
                let item = &inv.items[id];
                let key = manager
                    .entries
                    .get(id)
                    .filter(|e| e.asset == item.asset_id)
                    .map(|entry| {
                        let d = &entry.definition;
                        if sort == "trigger" {
                            crate::natural_order::key(&d.trigger)
                        } else {
                            crate::natural_order::key(&crate::gestures::keys::shortcut(d.key, d.mask))
                        }
                    })
                    .unwrap_or_default();
                (key, crate::natural_order::key(&item.name), *id)
            });
        }
        if args["changes"]["descending"] == true {
            ordered.to_mut().reverse();
        }
        for id in ordered.as_ref() {
            let active = manager.active.contains(id);
            if active_only && !active {
                continue;
            }
            let Some(item) = inv.items.get(id) else { continue };
            let definition = manager.entries.get(id).filter(|e| e.asset == item.asset_id).map(|e| &e.definition);
            let trigger = definition.map_or("", |d| d.trigger.as_str());
            if !q.is_empty() && !label(&item.name).to_lowercase().contains(&q) && !label(trigger).to_lowercase().contains(&q) {
                continue;
            }
            if (offset..offset + PAGE).contains(&total) {
                let shortcut = definition.map(|d| crate::gestures::keys::shortcut(d.key, d.mask));
                rows.push(json!({"id":scope.token("gesture",*id),"name":label(&item.name),"active":active,
                    "play_key":play_key(*id),
                    "reveal":owned_by(item,inv.owner) && !actions::library(inv,*id) && !actions::in_type(inv,item.parent,14),
                    "playing":manager.is_playing(*id),"trigger":label(trigger),"key":shortcut,
                    "failed":self.gesture_state.ui.failed.contains_key(&(*id,item.asset_id))}));
            }
            total += 1;
        }
        Ok(json!({"rows":rows,"total":total,"page":PAGE,"playable":manager.enabled && !self.world.rlva.has("sendgesture")}))
    }

    fn hosted_outfits(&mut self, scope: &Scope, action: &str, args: &Value) -> Reply {
        let (q, offset) = page(args)?;
        use appearance::Action;
        let reading = matches!(action, "appearance" | "worn" | "outfit" | "wearableFavorites");
        let favorites_view = matches!(action, "wearableFavorites" | "favorite_wear");
        if reading {
            // Use the same tree as Favorite Wearables. Opening a read-only
            // remote window must never auto-create an inventory folder.
            if favorites_view && let Some(root) = favorites::folder(&self.world.inventory) {
                actions::request_tree(&mut self.world.inventory, root);
            }
            let worn = self.world.outfit_attachment_items();
            let commands = self.appearance_ui.prepare(&mut self.world.inventory, self.world.agent_id, &worn);
            for command in commands {
                self.send(command);
            }
        }
        // ui/appearance.rs::temporary_attachments. Their AttachItemID
        // denotes a task, not an inventory original. Never offer a COF
        // mutation, inventory lookup or irreversible detach on these rows.
        let temporary = self.world.temp_attachments();
        if action == "worn" && offset == 0 {
            self.world.request_temp_attachment_names(&temporary, Instant::now());
        }
        let w = &self.world;
        let mut transient = Vec::new();
        if matches!(action, "worn" | "temporary_touch") {
            let filter = args["changes"]["category"].as_str().unwrap_or("all");
            let mut found = None;
            for t in &temporary {
                let Some(index) = w.objects.index_of(&t.key) else { continue };
                if Some(t.key.region) != w.main_region
                    || t.key.local_id == 0
                    || w.concealed(index)
                    || w.worn_attachment(&t.id) != Some(index)
                {
                    continue;
                }
                let name = w.temp_attachment_names.get(&t.id).unwrap_or("Temporary object");
                let token = scope.token("temporary", (t.id, t.key.region, t.key.local_id, t.point, name));
                let can_touch = t.touch && w.rlva_can_touch(t.key.region, t.key.local_id);
                if action == "temporary_touch" {
                    if args["target"] == token {
                        if found.is_some() || !can_touch {
                            return Err(STALE);
                        }
                        found = Some(t.id);
                    }
                    continue;
                }
                let hud = w.avatar_lib.attach_points.get(&t.point).is_some_and(|p| p.hud);
                let kind = if hud { "hud" } else { "attachments" };
                if filter != "all" && filter != kind {
                    continue;
                }
                let name = super::host_messages::text(name, 160);
                let place = w
                    .avatar_lib
                    .attach_names
                    .get(&t.point)
                    .map_or_else(|| format!("Point {}", t.point), |name| label(items::point_name(name)));
                if !q.is_empty() && !name.to_lowercase().contains(&q) && !place.to_lowercase().contains(&q) {
                    continue;
                }
                transient.push(
                    json!({"id":token,"name":name,"place":place,"hud":hud,"touch":can_touch,"locked":!w.rlva_can_remove(t.id,Uuid::nil())}),
                );
            }
            if action == "temporary_touch" {
                if args["changes"]["confirmed"] != true {
                    return Err(STALE);
                }
                self.on_ctx_action(crate::ui::context::CtxAction::TouchWorn(found.ok_or(STALE)?));
                return Ok(json!({"requested":true}));
            }
        }
        let inv = &w.inventory;
        let base = appearance::base(inv);
        let active = base.and_then(|id| inv.folders.get(&id)).map(|f| label(&f.info.name));
        let busy = self.appearance_ui.pending.is_some() || self.inventory_ui.pending.is_some() || inv.undo.busy();
        let cof = appearance::cof(inv);
        let ready = cof.is_some_and(|id| appearance::complete_for_wear(inv, id));
        let mut worn = items::worn_items(w);
        for t in &temporary {
            worn.remove(&t.id);
        }
        // A previously displayed confirmation cannot silently target new
        // inventory, replaced layer links or a different attachment point.
        let mut points: Vec<_> = w.worn_attachment_points().into_iter().collect();
        points.sort_unstable();
        let proof = scope.token("wardrobe", (inv.generation, cof, &points));
        if !reading
            && (busy
                || !ready
                || (action != "outfit_review" && args["changes"]["confirmed"] != true)
                || args["changes"]["revision"] != proof)
        {
            return Err(STALE);
        }
        let outfits = outfit_folders::my_outfits(inv);
        let can_save = ready && !busy && !worn.is_empty() && outfits.is_some_and(|id| appearance::loaded(inv, id));
        if action == "outfit_save_as" {
            let name = args["changes"]["name"].as_str().ok_or(STALE)?.trim();
            if !can_save
                || !crate::world::outfit_backup::valid_name(name)
                || super::host_messages::text(name, 63) != name
                || inv
                    .folders
                    .values()
                    .any(|f| Some(f.info.parent) == outfits && f.info.name.eq_ignore_ascii_case(name))
            {
                return Err("Choose a new outfit name.");
            }
            return self.hosted_apply_wear(Action::Save(Some(name.into())));
        }
        if action == "appearance" {
            let tree = outfit_folders::tree(inv, &q, Default::default(), outfit_folders::Order::List);
            let rows: Vec<_> = tree
                .iter()
                .skip(offset)
                .take(PAGE)
                .filter_map(|entry| {
                    let folder = inv.folders.get(&entry.id)?;
                    Some(json!({"id":scope.token("outfit",entry.id),"name":label(&folder.info.name),
                    "current":base==Some(entry.id),"group":entry.group,"depth":entry.depth,"count":entry.outfits}))
                })
                .collect();
            let loading = outfits.is_none_or(|id| !appearance::loaded(inv, id));
            return Ok(json!({"rows":rows,"total":tree.len(),"page":PAGE,"active":active,
                "busy":busy,"loading":loading,"modified":appearance::dirty(inv),"revision":proof,"can_save":can_save}));
        }
        let folder = if favorites_view || matches!(action, "worn" | "worn_touch" | "worn_remove" | "layer_in" | "layer_out") {
            None
        } else {
            let tree = outfit_folders::tree(inv, "", Default::default(), outfit_folders::Order::List);
            let id = scope.resolve("outfit", tree.iter().filter(|e| !e.group).map(|e| e.id), args)?;
            if !outfit_folders::own_outfit(inv, id) || actions::in_type(inv, id, 14) {
                return Err(STALE);
            }
            Some(id)
        };
        let mut favorites_data = None;
        if favorites_view {
            use favorites::SortOrder;
            let Some(root) = favorites::folder(inv) else {
                return if reading {
                    Ok(json!({"rows":[],"page":PAGE,"total":0,"folders":[],"absent":true}))
                } else {
                    Err(STALE)
                };
            };
            let folders = favorites::subfolders(inv, root);
            let shown = if args.get("target").is_none() {
                root
            } else {
                scope.resolve("favorite-folder", folders.iter().map(|f| f.0), args)?
            };
            let sort = match args["changes"]["sort"].as_str() {
                Some("name") => SortOrder::Name,
                Some("recent") => SortOrder::MostRecent,
                Some("type") => SortOrder::TypeName,
                Some("custom") => SortOrder::Custom,
                _ => self.settings.wearable_favorites_sort,
            };
            let saved = self
                .settings
                .wearable_favorites_order
                .get(&w.agent_id)
                .and_then(|orders| orders.get(&shown))
                .map_or(&[][..], Vec::as_slice);
            let mut entries = favorites::entries(inv, root, shown);
            favorites::sort(inv, &mut entries, sort, saved);
            // A single original can appear via multiple links in subfolders.
            // The same wear action should appear once per original.
            let mut seen = std::collections::HashSet::new();
            let ids = entries
                .into_iter()
                .filter_map(|e| seen.insert(e.target).then_some(e.target))
                .collect::<Vec<_>>();
            let order = match sort {
                SortOrder::Name => "name",
                SortOrder::MostRecent => "recent",
                SortOrder::Custom => "custom",
                SortOrder::TypeName => "type",
            };
            let names = folders
                .iter()
                .take(256)
                .map(|(id, name)| json!({"id":scope.token("favorite-folder",*id),"name":label(name)}))
                .collect::<Vec<_>>();
            favorites_data = Some((ids, favorites::loaded(inv, shown), names, order));
        }
        let ready =
            ready && folder.is_none_or(|id| appearance::complete_for_wear(inv, id)) && favorites_data.as_ref().is_none_or(|data| data.1);
        let links = folder.map(|id| appearance::usable_links(inv, id)).unwrap_or_default();
        let wearable = ready && links.iter().any(|l| !l.folder);
        let removable = wearable
            && links.iter().any(|l| {
                !l.folder
                    && worn.contains(&l.target)
                    && inv.items.get(&l.target).is_some_and(|it| matches!(it.asset_type, 5 | 6))
                    && !appearance::is_bridge(inv, l.target)
            });
        if let Some(id) = folder {
            let op = if action == "outfit_review" {
                args["changes"]["operation"].as_str().ok_or(STALE)?
            } else {
                action
            };
            match op {
                "outfit_wear" | "outfit_add" if wearable => return self.hosted_outfit_review(scope, id, &proof, args),
                "outfit_remove" if removable => return self.hosted_outfit_review(scope, id, &proof, args),
                "outfit" | "outfit_item" if action == op => {}
                _ => return Err(STALE),
            }
        }

        let labels = items::worn_labels_for(w, &worn);
        // The same order as the native MoveLayer planner, innermost first.
        let mut layers = std::collections::HashMap::<u32, Vec<(Uuid, String)>>::new();
        if let Some(cof) = cof {
            for link in appearance::folder_links(inv, cof) {
                if !link.folder
                    && let Some(it) = inv.items.get(&link.target).filter(|it| it.asset_type == 5)
                {
                    layers.entry(it.flags & 0xff).or_default().push((link.target, link.desc));
                }
            }
            for stack in layers.values_mut() {
                stack.sort_by(|a, b| a.1.cmp(&b.1));
            }
        }
        let mut ids = if let Some(data) = &mut favorites_data {
            std::mem::take(&mut data.0)
        } else if folder.is_some() {
            links.iter().filter(|l| !l.folder).map(|l| l.target).collect::<Vec<_>>()
        } else {
            worn.iter().copied().collect()
        };
        let kind = |id: &Uuid| match inv.items.get(id).map(|it| it.asset_type) {
            Some(5) => "clothing",
            Some(13) => "body",
            Some(21) => "gestures",
            Some(6)
                if points
                    .iter()
                    .any(|(item, point)| item == id && w.avatar_lib.attach_points.get(point).is_some_and(|p| p.hud)) =>
            {
                "hud"
            }
            Some(6) => "attachments",
            _ => "other",
        };
        let item_name = |id: &Uuid| inv.items.get(id).map(|it| label(&it.name)).unwrap_or_else(|| "…".into());
        let layer = |id: &Uuid| {
            let it = inv.items.get(id)?;
            let stack = layers.get(&(it.flags & 0xff))?;
            Some((stack.iter().position(|(item, _)| item == id)?, stack.len()))
        };
        let toggle = |id: &Uuid| {
            let it = inv.items.get(id)?;
            // Stricter than a desktop double-click. Only currently held,
            // personal originals. Never detach the scripting bridge.
            if busy
                || !ready
                || it.id != *id
                || !owned_by(it, w.agent_id)
                || actions::library(inv, *id)
                || actions::in_type(inv, it.parent, 14)
                || appearance::is_bridge(inv, *id)
            {
                return None;
            }
            items::wear_toggle(w, it, worn.contains(id), folder)
        };
        // Recheck the exact root and the native TouchWorn flags. A replacement
        // object attached from the same inventory item needs a fresh prompt.
        let touch = |id: &Uuid| {
            let idx = w.worn_attachment(id)?;
            let obj = w.objects.get(idx)?;
            if w.concealed(idx)
                || Some(obj.key.region) != w.main_region
                || obj.full_id.is_nil()
                || obj.update_flags & crate::ui::context::flags::HANDLE_TOUCH == 0
                || !w.rlva_can_touch(obj.key.region, obj.key.local_id)
            {
                return None;
            }
            Some(scope.token("worn-touch", (*id, obj.key.region, obj.key.local_id, obj.full_id)))
        };
        if !reading || args["changes"].get("point_for").is_some() {
            let target = args["changes"][if reading { "point_for" } else { "item" }].as_str().ok_or(STALE)?;
            let mut matches = ids.iter().filter(|id| scope.token("worn", **id) == target);
            let id = *matches.next().ok_or(STALE)?;
            if matches.next().is_some() {
                return Err(STALE);
            }
            let mut change = toggle(&id).ok_or(STALE)?;
            if reading {
                if args["changes"]["revision"] != proof
                    || !matches!(action, "outfit" | "wearableFavorites")
                    || !matches!(&change, Action::WearItem { replace: false, .. })
                {
                    return Err(STALE);
                }
                return Ok(json!({"points": self.hosted_attachment_points(id)}));
            }
            if let Some(handle) = args["changes"].get("point") {
                let Action::WearItem {
                    item,
                    replace: false,
                    point,
                } = &mut change
                else {
                    return Err(STALE);
                };
                if *item != id || !matches!(action, "outfit_item" | "favorite_wear") {
                    return Err(STALE);
                }
                *point = self.hosted_attachment_point(id, handle.as_str().ok_or(STALE)?)?;
            }
            if action == "worn_touch" && matches!(&change, Action::Remove(_)) {
                let handle = args["changes"]["touch"].as_str().ok_or(STALE)?;
                if touch(&id).as_deref() != Some(handle) {
                    return Err(STALE);
                }
                self.on_ctx_action(crate::ui::context::CtxAction::TouchWorn(id));
                return Ok(json!({"requested":true}));
            }
            let intended = match action {
                "outfit_item" if folder.is_some() => change,
                "favorite_wear" if favorites_view => change,
                "worn_remove" if matches!(change, Action::Remove(_)) => change,
                "layer_in" | "layer_out" if matches!(change, Action::Remove(_)) => {
                    let (index, count) = layer(&id).ok_or(STALE)?;
                    let inward = action == "layer_in";
                    if (inward && index == 0) || (!inward && index + 1 >= count) {
                        return Err(STALE);
                    }
                    Action::MoveLayer(id, inward)
                }
                _ => return Err(STALE),
            };
            return self.hosted_apply_wear(intended);
        }
        let filter = args["changes"]["category"].as_str().unwrap_or("all");
        ids.retain(|id| {
            (filter == "all" || filter == kind(id))
                && (q.is_empty()
                    || item_name(id).to_lowercase().contains(&q)
                    || (favorites_view
                        && (kind(id).contains(&q)
                            || inv.items.get(id).is_some_and(|it| {
                                matches!(it.asset_type, 5 | 13)
                                    && appearance::wearables()
                                        .get((it.flags & 0xff) as usize)
                                        .is_some_and(|s| s.to_lowercase().contains(&q))
                            })))
                    || labels.get(id).is_some_and(|s| s.to_lowercase().contains(&q)))
        });
        if !favorites_view && folder.is_none() {
            ids.sort_by_cached_key(|id| {
                let group = match kind(id) {
                    "body" => 0,
                    "clothing" => 1,
                    "attachments" => 2,
                    "hud" => 3,
                    _ => 4,
                };
                let layer_kind = inv
                    .items
                    .get(id)
                    .filter(|it| it.asset_type == 5 || it.asset_type == 13)
                    .map_or(0, |it| it.flags & 0xff);
                (
                    group,
                    layer_kind,
                    std::cmp::Reverse(layer(id)),
                    crate::natural_order::key(&item_name(id)),
                    *id,
                )
            });
        }
        let total = ids.len();
        let rows = ids
            .iter()
            .skip(offset)
            .take(PAGE)
            .map(|id| {
                let item = inv.items.get(id);
                let category = kind(id);
                let place = item
                    .filter(|it| matches!(it.asset_type, 5 | 13))
                    .and_then(|it| appearance::wearables().get((it.flags & 0xff) as usize))
                    .map(|s| s.to_string())
                    .or_else(|| labels.get(id).map(|s| label(s)));
                let change = match toggle(id) {
                    Some(Action::Remove(_)) => Some(if matches!(category, "hud" | "attachments") {
                        "detach"
                    } else {
                        "take_off"
                    }),
                    Some(Action::WearItem { replace, .. }) => Some(if replace {
                        "replace"
                    } else if category == "attachments" {
                        "attach"
                    } else {
                        "add"
                    }),
                    _ => None,
                };
                json!({"id":self.hosted_worn_token(*id),"name":item_name(id),"kind":category,
                "locked":worn.contains(id) && !w.rlva_can_remove(*id,Uuid::nil()),
                "bridge":appearance::is_bridge(inv,*id),
                "favorite":item.filter(|it|it.favorite_known).map(|it|it.favorite),
                "touch": if action=="worn" && change==Some("detach") {touch(id)} else {None},
                "place":place,"worn":worn.contains(id),"action":change,"layer":layer(id).map(|(i,n)|[i+1,n])})
            })
            .collect::<Vec<_>>();
        if let Some((_, _, folders, sort)) = favorites_data {
            return Ok(json!({"rows":rows,"page":PAGE,"total":total,"folders":folders,"sort":sort,
                "busy":busy,"ready":ready,"revision":proof}));
        }
        Ok(
            json!({"rows":rows,"total":total,"page":PAGE,"active":active,"ready":ready,"wearable":wearable,
            "temporary":transient,
            "name":folder.and_then(|id|inv.folders.get(&id)).map(|f|label(&f.info.name)),
            "removable":removable,"modified":appearance::dirty(inv),"can_save":can_save,
            "busy":busy,"revision":proof}),
        )
    }

    // Resolve and plan the whole outfit, independent of the browser's page,
    // filter and displayed name. Do this again on Apply, before delegating
    // to the ordinary policy-checked native action. No command leaves review.
    fn hosted_outfit_review(&mut self, scope: &Scope, id: Uuid, revision: &str, args: &Value) -> Reply {
        use aurora_net::NetCommand;
        use std::collections::{BTreeMap, BTreeSet};
        let changes = &args["changes"];
        let reviewing = args["action"] == "outfit_review";
        let op = if reviewing { &changes["operation"] } else { &args["action"] }
            .as_str()
            .ok_or(STALE)?;
        let action = match op {
            "outfit_wear" => appearance::Action::Wear(id, false),
            "outfit_add" => appearance::Action::Wear(id, true),
            "outfit_remove" => appearance::Action::RemoveOutfit(id),
            _ => return Err(STALE),
        };
        let w = &self.world;
        let inv = &w.inventory;
        let cof = appearance::cof(inv).ok_or(STALE)?;
        let saved = inv.folders.get(&id).ok_or(STALE)?;
        let before = appearance::folder_links(inv, cof);
        let source = appearance::folder_links(inv, id);
        // Be stricter than desktop's best-effort wear. Never confirm a
        // partial replacement based on a broken or still-loading link.
        if before
            .iter()
            .chain(&source)
            .any(|l| !l.folder && (inv.broken(&l.target) || !inv.items.contains_key(&l.target)))
        {
            return Err("Resolve broken or unavailable outfit items before changing outfits.");
        }
        let worn = w.outfit_attachment_points();
        let (change, _) = appearance::plan(inv, action.clone(), &worn)
            .map_err(|_| "The viewer cannot apply this outfit. Check items and wearable limits.")?;
        if change.folder != cof || change.create.is_some() || change.cof.is_some() {
            return Err(STALE);
        }
        // Reject rather than pretending a policy-modified plan is the
        // reviewed outfit. apply_appearance_action performs the final check.
        let mut check = NetCommand::UpdateOutfit {
            request: Uuid::nil(),
            change: change.clone(),
        };
        if !w.rlva_prepare_outfit(&mut check, Uuid::nil()).is_empty()
            || !matches!(&check,NetCommand::UpdateOutfit{change:checked,..} if checked.links == change.links)
            || !w.rlva_allows_command(&check, Uuid::nil())
        {
            return Err("The outfit change is restricted.");
        }
        let links = |list: &[aurora_net::outfits::OutfitLink]| {
            list.iter()
                .filter(|l| !l.folder)
                .map(|l| (l.target, scope.token("outfit-link", (&l.name, &l.desc, l.inv_type))))
                .collect::<BTreeMap<_, _>>()
        };
        let mut old = links(&before);
        for item in worn.keys() {
            old.entry(*item).or_default();
        }
        let new = links(&change.links);
        let base = change.links.iter().find(|l| l.folder).map(|l| l.target);
        let stamp = scope.token("review-outfit", (revision, id, &saved.info.name, op, &old, &new, base));
        if !reviewing && (changes["approval"] != stamp || changes["confirmed"] != true) {
            return Err(STALE);
        }
        let all: BTreeSet<_> = old.keys().chain(new.keys()).copied().collect();
        let mut rows = Vec::new();
        for item in all {
            let effect = match (old.get(&item), new.get(&item)) {
                (Some(_), None) => "remove",
                (None, Some(_)) => "add",
                (Some(a), Some(b)) if !a.is_empty() && a != b => "update",
                _ => "keep",
            };
            let it = inv.items.get(&item).ok_or(STALE)?;
            if effect != "keep"
                && (!owned_by(it, w.agent_id)
                    || actions::library(inv, item)
                    || actions::in_type(inv, it.parent, 14)
                    || appearance::is_bridge(inv, item))
            {
                return Err("This outfit would change a protected item.");
            }
            if effect == "remove"
                && it.asset_type == 13
                && !new.keys().any(|key| {
                    inv.items
                        .get(key)
                        .is_some_and(|n| n.asset_type == 13 && n.flags & 0xff == it.flags & 0xff)
                })
            {
                return Err("Body parts can only be replaced.");
            }
            if reviewing {
                let kind = match it.asset_type {
                    5 | 13 => appearance::wearables()
                        .get((it.flags & 0xff) as usize)
                        .copied()
                        .unwrap_or("Wearable"),
                    6 => "Attachment",
                    21 => "Gesture",
                    _ => return Err(STALE),
                };
                rows.push(json!({"effect":effect,"kind":kind,"name":label(&it.name)}));
            }
        }
        if !reviewing {
            return self.hosted_apply_wear(action);
        }
        Ok(
            json!({"operation":op,"name":label(&saved.info.name),"approval":stamp,"revision":revision,
            "base_changed":base!=appearance::base(inv),"rows":rows}),
        )
    }

    fn hosted_apply_wear(&mut self, action: appearance::Action) -> Reply {
        // An orphaned attachment can be recovered directly; the normal
        // COF path instead leaves a pending request until the server replies.
        let detachable = matches!(&action, appearance::Action::Remove(id) if self.world.worn_attachment(id).is_some());
        self.apply_appearance_action(action);
        if self.appearance_ui.pending.is_none() && !(detachable && self.appearance_ui.message.is_empty()) {
            return Err("The viewer could not apply the outfit change.");
        }
        Ok(json!({"requested":true}))
    }

    fn hosted_animation_log(&mut self, scope: &Scope, action: &str, args: &Value) -> Reply {
        use crate::ui::animation_explorer::Row;
        let (q, offset) = page(args)?;
        let mut rows = self.animation_rows();
        let agent = self.world.agent_id;
        // A web window does not hold the in-viewer record_own flag open.
        // Complete the native history only with currently signalled motions
        // for which this avatar is the simulator's confirmed source.
        for motion in self.world.own_signals() {
            if !self.world.animation_playing_from(&agent, &motion.id) || rows.iter().any(|r| r.own && r.animation == motion.id) {
                continue;
            }
            rows.push(Row {
                id: 0,
                animation: motion.id,
                source: agent,
                name: "You".into(),
                own: true,
                playing: true,
                started: motion.continuous_start,
                priority: self.scene.anims.peek(&motion.id).map(|b| b.anim.base_priority),
                animation_shown: false,
            });
        }
        let token = |row: &Row| scope.token("motion", (row.id, row.source, row.animation, row.started));
        if action == "animation_stop" {
            let target = args["target"].as_str().ok_or(STALE)?;
            let mut matches = rows.iter().filter(|r| r.playing && token(r) == target);
            let row = matches.next().ok_or(STALE)?;
            if matches.next().is_some() || args["changes"]["confirmed"] != true || row.animation.is_nil() {
                return Err(STALE);
            }
            self.stop_explored_animation(row);
            return Ok(json!({"requested":true}));
        }
        rows.retain(|r| !(args["changes"]["hide_own"] == true && r.own) && (q.is_empty() || label(&r.name).to_lowercase().contains(&q)));
        rows.sort_by(|a, b| {
            let order = match args["changes"]["sort"].as_str() {
                Some("name") => crate::natural_order::cmp(&a.name, &b.name),
                Some("priority") => a.priority.cmp(&b.priority),
                Some("playing") => b.playing.cmp(&a.playing).then(b.started.cmp(&a.started)),
                _ => b.started.cmp(&a.started),
            };
            if args["changes"]["descending"] == true {
                order.reverse()
            } else {
                order
            }
        });
        let total = rows.len();
        let rows = rows
            .iter()
            .skip(offset)
            .take(PAGE)
            .map(|r| {
                json!({
                    "id":token(r),"name":super::host_messages::text(&r.name,160),"own":r.own,"playing":r.playing,
                    "seconds":if r.playing {0}else{r.started.elapsed().as_secs()},"priority":r.priority
                })
            })
            .collect::<Vec<_>>();
        Ok(json!({"rows":rows,"page":PAGE,"total":total}))
    }

    // Only directly configured, editable main lists. A read fallback
    // (e.g. underwater borrowing forward swimming) must never rename
    // its source folder, nor may an imported read-only AO be edited.
    fn hosted_cycle_key(&self, scope: &Scope, set: &crate::ao::Set, key: State, config: &crate::ao::StateConfig) -> Option<String> {
        let inv = &self.world.inventory;
        let slot = inv.folders.get(&config.folder)?;
        let current = inv.folders.get(&set.id)?;
        let params = slot.info.name.split(':').collect::<Vec<_>>();
        if config.steps.len() < 2
            || set.states.get(&key)?.folder != config.folder
            || config.folder.is_nil()
            || self.world.agent_id.is_nil()
            || inv.owner != self.world.agent_id
            || slot.library
            || current.library
            || slot.info.parent != set.id
            || slot.state != FetchState::Fetched
            || current.state != FetchState::Fetched
            || State::parse(params.first()?) != Some(key)
            || crate::ao::Cycle::parse(&params) != config.cycle
        {
            return None;
        }
        let dry = crate::ao::inventory::save_cycle(inv, key, config).ok()?;
        if !crate::ao::inventory::editable(inv, &dry, &self.settings.inventory.protected) {
            return None;
        }
        let steps = config.steps.iter().map(|s| s.id).collect::<Vec<_>>();
        Some(scope.token(
            "ao-cycle",
            (
                set.id,
                &current.info.name,
                key,
                config.folder,
                &slot.info.name,
                slot.info.version,
                steps,
            ),
        ))
    }

    fn hosted_ao(&mut self, scope: &Scope, action: &str, args: &Value) -> Reply {
        let agent = self.world.agent_id;
        let account = self.settings.ao.accounts.get(&agent).cloned().unwrap_or_default();
        let set = self.ao_catalog.selected(account.selected);
        let state = self.ao_runtime.current.unwrap_or(State::Standing);
        let busy = self.ao_ui.busy() || self.ao_catalog.loading;
        let options = set.map(|s| scope.token("ao-options", (s.id, &s.name, s.sits, s.smart, s.mouselook, s.default)));
        match action {
            "ao_option" => {
                let set = set.ok_or(STALE)?;
                if busy
                    || self.world.inventory.owner != agent
                    || agent.is_nil()
                    || args["changes"]["confirmed"] != true
                    || args["target"].as_str() != options.as_deref()
                {
                    return Err(STALE);
                }
                // ui/ao/sidebar.rs::set_options. Inventory owns validation
                // and encoding of the set's options. Never rename it by hand.
                let mut edit = set.clone();
                match args["changes"]["option"].as_str() {
                    Some("sits") => edit.sits = enabled(args)?,
                    Some("smart") => edit.smart = enabled(args)?,
                    Some("mouselook") => edit.mouselook = enabled(args)?,
                    _ => return Err(STALE),
                }
                let mutation = crate::ao::inventory::save_set(&self.world.inventory, &edit).map_err(|_| STALE)?;
                self.apply_ao_action(ao::Action::Edit(mutation, None));
                if self.ao_ui.pending.is_none() {
                    return Err(STALE);
                }
            }
            "ao_steps" | "ao_choose" | "ao_cycle" => {
                let set = set.ok_or(STALE)?;
                let target = args["target"].as_str().ok_or(STALE)?;
                let mut slots = State::ALL.into_iter().filter_map(|key| {
                    let config = set.animation_config(key)?;
                    (scope.token("ao-slot", (set.id, key, config.folder)) == target).then_some((key, config))
                });
                let (key, config) = slots.next().ok_or(STALE)?;
                if slots.next().is_some() || config.steps.is_empty() {
                    return Err(STALE);
                }
                let choice = |step: Uuid| scope.token("ao-choice", (set.id, key, config.folder, step));
                if action == "ao_cycle" {
                    let changes = &args["changes"];
                    let token = self.hosted_cycle_key(scope, set, key, config).ok_or(STALE)?;
                    if busy
                        || self.inventory_ui.pending.is_some()
                        || self.world.inventory.undo.busy()
                        || changes["confirmed"] != true
                        || changes["revision"] != token
                    {
                        return Err(STALE);
                    }
                    let mut edit = config.clone();
                    edit.cycle = reviewed_cycle(&config.cycle, changes)?;
                    if edit.cycle != config.cycle {
                        let mutation = crate::ao::inventory::save_cycle(&self.world.inventory, key, &edit).map_err(|_| STALE)?;
                        self.apply_ao_action(ao::Action::Edit(mutation, None));
                        if self.ao_ui.pending.is_none() {
                            return Err(STALE);
                        }
                    }
                } else if action == "ao_choose" {
                    let step = args["changes"]["step"].as_str().ok_or(STALE)?;
                    let mut selected = config.steps.iter().enumerate().filter(|(_, s)| choice(s.id) == step);
                    let (index, _) = selected.next().ok_or(STALE)?;
                    if busy || selected.next().is_some() {
                        return Err(STALE);
                    }
                    // ui/ao/slot.rs::play remembers an inactive state's
                    // choice until that state is entered.
                    self.ao_runtime.choose(key, config.folder, index);
                } else {
                    let (_, offset) = page(args)?;
                    let index = self.ao_runtime.index(key, config.folder).min(config.steps.len() - 1);
                    let rows = config
                        .steps
                        .iter()
                        .enumerate()
                        .skip(offset)
                        .take(PAGE)
                        .map(|(i, s)| {
                            json!({
                                "id":choice(s.id),"name":label(&s.name),"selected":i==index,"members":s.members.len(),
                                "stack":s.members.iter().filter(|_|s.members.len()>1).take(16).map(|m|label(&m.name)).collect::<Vec<_>>()
                            })
                        })
                        .collect::<Vec<_>>();
                    return Ok(
                        json!({"active":key==state && account.enabled && !self.ao_runtime.paused,"name":key.label(),
                        "cycle":self.hosted_cycle_key(scope,set,key,config).map(|revision|json!({"revision":revision,
                            "order":if !config.cycle.cycle {"manual"} else if config.cycle.random {"shuffle"} else {"sequence"},
                            "seconds":config.cycle.seconds})),
                        "set":label(&set.name),"rows":rows,"page":PAGE,"total":config.steps.len(),"busy":busy}),
                    );
                }
            }
            "ao_enabled" => {
                let on = enabled(args)?;
                if on != account.enabled {
                    self.settings.ao.accounts.entry(agent).or_default().enabled = on;
                    if on {
                        self.ao_runtime.stands = true;
                        self.ao_runtime.paused = false;
                    }
                    self.apply_ao_action(ao::Action::Preferences);
                }
            }
            "ao_set" => {
                let id = scope.resolve("ao", self.ao_catalog.sets.iter().map(|s| s.id), args)?;
                self.settings.ao.accounts.entry(agent).or_default().selected = id;
                self.apply_ao_action(ao::Action::Preferences);
            }
            "ao_reload" => {
                if self.ao_ui.busy() || self.ao_catalog.loading {
                    return Err("Animation sets are busy.");
                }
                self.apply_ao_action(ao::Action::Reload);
            }
            "ao_previous" | "ao_next" => {
                let set = set.ok_or(STALE)?;
                let config = set.animation_config(state).ok_or(STALE)?;
                scope.resolve("ao-step", std::iter::once(config.folder), args)?;
                if !account.enabled || config.steps.len() < 2 || !self.ao_runtime.step(set, state, action == "ao_next") {
                    return Err("No alternative animation is available.");
                }
            }
            "ao" => {
                let sets: Vec<_> = account
                    .ordered(&self.ao_catalog.sets)
                    .into_iter()
                    .take(512)
                    .map(|s| {
                        json!({"id":scope.token("ao",s.id),"name":label(&s.name),"default":s.default,
                        "selected":set.is_some_and(|selected|selected.id==s.id)})
                    })
                    .collect();
                let states: Vec<_> = State::ALL
                    .into_iter()
                    .filter_map(|key| {
                        let set = set?;
                        let c = set.animation_config(key)?;
                        if c.steps.is_empty() {
                            return None;
                        }
                        let index = self.ao_runtime.index(key, c.folder).min(c.steps.len() - 1);
                        Some(
                            json!({"name":key.label(),"active":state==key,"animation":label(&c.steps[index].name),
                        "index":index+1,"total":c.steps.len(),"cycle":c.cycle.cycle,"seconds":c.cycle.seconds,
                        "id":scope.token("ao-step",c.folder),"slot":scope.token("ao-slot",(set.id,key,c.folder))}),
                        )
                    })
                    .collect();
                return Ok(
                    json!({"enabled":account.enabled,"paused":self.ao_runtime.paused,"state":state.label(),
                    "busy":busy,"sets":sets,"states":states,
                    "options":set.map(|s|json!({"id":options,"sits":s.sits,"smart":s.smart,"mouselook":s.mouselook}))}),
                );
            }
            _ => return Err(STALE),
        }
        Ok(json!({"requested":true}))
    }

    fn hosted_lock(&mut self, action: &str, args: &Value) -> Reply {
        let agent = self.world.agent_id;
        let prefs = self.settings.bridge.get(&agent).copied().unwrap_or_default();
        let confirmed = args["changes"]["confirmed"].as_bool() == Some(true);
        let consent = "Confirm the bridge operation first.";
        match action {
            "lock_enabled" => {
                let on = enabled(args)?;
                if on && !confirmed {
                    return Err(consent);
                }
                if on && prefs.mode == LockMode::Bridge && !self.settings.use_bridge {
                    return Err("The bridge is disabled in the viewer.");
                }
                if on != prefs.enabled {
                    self.toggle_move_lock();
                }
            }
            "lock_mode" => {
                let mode = match args["target"].as_str() {
                    Some("bridge") => LockMode::Bridge,
                    Some("sit") => LockMode::NativeSit,
                    _ => return Err("Unknown lock method."),
                };
                if mode != prefs.mode {
                    if prefs.enabled && !confirmed {
                        return Err(consent);
                    }
                    if prefs.enabled && mode == LockMode::Bridge && !self.settings.use_bridge {
                        return Err("The bridge is disabled in the viewer.");
                    }
                    self.settings.bridge.entry(agent).or_default().mode = mode;
                    if !self.demo {
                        self.settings.save();
                    }
                    self.update_native_movelock();
                    self.update_bridge();
                }
            }
            "lock_repair" => {
                if !confirmed {
                    return Err(consent);
                }
                if !self.settings.use_bridge || (prefs.mode != LockMode::Bridge && !self.native_anchor.bridge_fallback()) {
                    return Err("Bridge repair is unavailable.");
                }
                self.bridge_runtime.retry(Instant::now());
            }
            "movelock" => {}
            _ => return Err(STALE),
        }
        // Match App::movelock_window, but do not forward raw bridge errors.
        let prefs = self.settings.bridge.get(&agent).copied().unwrap_or_default();
        let sit = prefs.mode == LockMode::NativeSit;
        let fallback = prefs.enabled && sit && self.native_anchor.bridge_fallback();
        let status = if fallback {
            aurora_i18n::tr!("movelock-sit-needs-stand")
        } else if prefs.enabled && sit {
            self.native_anchor.status.label()
        } else {
            prefs.state()
        };
        Ok(json!({"enabled":prefs.enabled,"mode":if sit{"sit"}else{"bridge"},"status":status,
          "fallback":fallback,"bridge":self.settings.use_bridge,"ready":self.bridge_runtime.available(),
          "failed":self.bridge_runtime.error.is_some(),"progress":self.bridge_runtime.progress()}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ao_cycle_requires_a_valid_order_and_interval() {
        let initial = crate::ao::Cycle {
            cycle: true,
            random: true,
            seconds: 23.0,
        };
        let manual = reviewed_cycle(&initial, &json!({"order":"manual"})).unwrap();
        assert!(!manual.cycle && manual.random);
        assert_eq!(manual.seconds, initial.seconds);
        for (order, seconds) in [("sequence", 0.0), ("shuffle", 0.01), ("sequence", 86400.0)] {
            let edit = reviewed_cycle(&initial, &json!({"order":order,"seconds":seconds})).unwrap();
            assert!(edit.cycle);
            assert_eq!(edit.random, order == "shuffle");
            assert_eq!(edit.seconds, seconds as f32);
        }
        for seconds in [json!(-1), json!(0.001), json!(86401), json!("0"), Value::Null] {
            assert!(reviewed_cycle(&initial, &json!({"order":"shuffle","seconds":seconds})).is_err());
        }
        assert!(reviewed_cycle(&initial, &json!({"order":"invalid","seconds":42})).is_err());
    }

    #[test]
    fn handles_are_scoped_to_the_login_and_current_catalog() {
        let a = Scope(Uuid::from_u128(1));
        let other = Scope(Uuid::from_u128(2));
        let id = Uuid::from_u128(3);
        let args = json!({"target":a.token("outfit",id)});
        assert_eq!(a.resolve("outfit", [id].into_iter(), &args), Ok(id));
        assert!(a.resolve("gesture", [id].into_iter(), &args).is_err());
        assert!(other.resolve("outfit", [id].into_iter(), &args).is_err());
        assert!(a.resolve("outfit", std::iter::empty(), &args).is_err());
        assert!(a.resolve("outfit", [id, id].into_iter(), &args).is_err());
    }

    #[test]
    fn gesture_selection_rejects_stale_partial_or_ambiguous_requests() {
        let scope = Scope(Uuid::from_u128(34));
        let ids = [Uuid::from_u128(1), Uuid::from_u128(2)];
        let tokens = ids.map(|id| scope.token("gesture", id));
        let mut args = json!({"changes":{"items":tokens,"confirmed":true}});
        assert_eq!(scope.gesture_selection(&ids, &args).unwrap(), ids);
        assert!(scope.gesture_selection(&ids[..1], &args).is_err());
        assert!(scope.gesture_selection(&[ids[0], ids[0], ids[1]], &args).is_err());
        args["changes"]["confirmed"] = json!(false);
        assert!(scope.gesture_selection(&ids, &args).is_err());
        args["changes"] = json!({"confirmed":true,"items":[tokens[1],tokens[1]]});
        assert!(scope.gesture_selection(&ids, &args).is_err());
    }

    #[test]
    fn labels_and_inputs_do_not_expose_identifiers_or_coerce_commands() {
        let id = Uuid::from_u128(42);
        assert_eq!(label(&format!("before {id} {} after", id.simple())), "before … … after");
        assert!(enabled(&json!({"enabled":"false"})).is_err());
        assert!(page(&json!({"query":"a".repeat(513)})).is_err());
    }
}
