//! Per-row operations for the hosted inventory. The controller resolves an
//! opaque, current-page token before dispatch. Re-check the viewer's live item
//! and recompute its actions on every request, including preview polling.
use super::App;
use crate::{
    ui::{
        appearance::items,
        gestures,
        inventory::{self as ui, InvAction, PaneText},
    },
    world::{
        appearance,
        inventory::{Inventory, actions},
        landmarks,
    },
};
use aurora_net::{
    NetCommand, NetEvent,
    build::perm,
    inventory::{InvItem, agent_mask, owned_by},
    scripts::ScriptTarget,
};
use cypher_headless::Hosted;
use rayon::prelude::*;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::time::{Duration, Instant};
use uuid::Uuid;

const STALE: &str = "Item unavailable or changed. Refresh Inventory.";
const DENIED: &str = "The viewer cannot perform that action on this item.";
const WAIT: Duration = Duration::from_secs(45);
type Reply = Result<Value, &'static str>;

/// The hosted picker and the web catalog both stop at the first protected
/// or special ancestor. A disconnected or cyclic subtree is never personal.
pub(super) fn catalog_parent(inv: &Inventory, protected: &HashSet<Uuid>, mut parent: Uuid) -> bool {
    for _ in 0..48 {
        if parent.is_nil() || protected.contains(&parent) {
            return false;
        }
        if parent == inv.root {
            return true;
        }
        let Some(folder) = inv.folders.get(&parent) else { return false };
        if folder.library || folder.info.id != parent || !Hosted::inventory_parent(folder.info.type_default) {
            return false;
        }
        parent = folder.info.parent;
    }
    false
}

pub(super) fn catalog_original(inv: &Inventory, protected: &HashSet<Uuid>, it: &InvItem) -> bool {
    !it.id.is_nil() && owned_by(it, inv.owner) && !matches!(it.asset_type, 24 | 25) && !protected.contains(&it.id)
}

/// Compile the native smart rule once per request, never per row. All
/// inputs are user-visible fields. Asset and creator IDs are not searchable.
struct CatalogText<'a> {
    query: &'a str,
    rule: &'a str,
    pattern: Option<regex::Regex>,
}
impl<'a> CatalogText<'a> {
    fn new(query: &'a str, rule: &'a str) -> Result<Self, &'static str> {
        use ui::smart::{Op, name_stem, pattern};
        let pattern = if query.is_empty() && !matches!(rule, "number" | "version") {
            None
        } else {
            match rule {
                "word" => Some(pattern(Op::Is, query)),
                "similar" => Some(pattern(Op::StartsWith, &name_stem(query))),
                "pattern" => Some(pattern(Op::Pattern, query)),
                "number" => Some(pattern(Op::EndsInNumber, query)),
                "version" => Some(pattern(Op::HasVersion, query)),
                _ => None,
            }
            .transpose()
            .map_err(|_| DENIED)?
        };
        Ok(Self { query, rule, pattern })
    }
    fn active(&self) -> bool {
        !self.query.is_empty() || self.pattern.is_some()
    }
    fn matches(&self, text: &str) -> bool {
        let folded = text.to_lowercase();
        if let Some(pattern) = &self.pattern {
            return pattern.is_match(&folded);
        }
        match self.rule {
            "starts" => folded.starts_with(self.query),
            "ends" => folded.ends_with(self.query),
            "exact" => folded == self.query,
            "literal" => folded.contains(self.query),
            _ => ui::view::matches_text(&folded, self.query),
        }
    }
    fn item(&self, field: &str, name: &str, description: Option<&str>) -> bool {
        match field {
            "description" => description.is_some_and(|d| self.matches(d)),
            "both" if self.rule == "contains" && self.query.contains('+') => {
                self.matches(&format!("{} {}", name, description.unwrap_or_default()))
            }
            "both" => self.matches(name) || description.is_some_and(|d| self.matches(d)),
            _ => self.matches(name),
        }
    }
}

struct Approval {
    key: Uuid,
    owner: Uuid,
    item: Uuid,
    at: Instant,
    allowed: Vec<&'static str>,
    points: Vec<String>,
}

// The browser may omit the point to use the normal attachment location.
// An explicit, invalid choice must never fall back to that default.
fn attachment_token<'a>(input: &'a Value, action: &str, offered: &[String]) -> Result<Option<&'a str>, &'static str> {
    let Some(request) = input.get("point") else { return Ok(None) };
    let token = request.as_str().ok_or(DENIED)?;
    if action != "attach" || token.is_empty() || !offered.iter().any(|p| p == token) {
        return Err(DENIED);
    }
    Ok(Some(token))
}

struct Travel {
    ticket: Uuid,
    item: Uuid,
    sent: Instant,
    local: bool,
    arrival: Option<u64>,
    result: Option<bool>,
}

#[derive(Default)]
pub(super) struct State {
    approval: Option<Approval>,
    travel: Option<Travel>,
    text: Option<Reader>,
}

// At most one hosted source read at a time. The object, item and asset
// references stay in the viewer and the browser gets a one-use receipt.
struct Reader {
    request: Uuid,
    target: ScriptTarget,
    owner: Uuid,
    asset: Uuid,
    kind: i32,
    at: Instant,
    result: Option<Reply>,
}
const TEXT_WAIT: Duration = Duration::from_secs(25);

impl Reader {
    fn observe(&mut self, event: &NetEvent) {
        if self.result.is_some() {
            return;
        }
        self.result = match event {
            NetEvent::ScriptLoaded { request, target, result } if self.kind == 10 && self.request == *request && self.target == *target => {
                Some(result.as_deref().map(note_text).map_err(|_| DENIED))
            }
            NetEvent::TaskNotecardPreview {
                object,
                item,
                asset,
                result,
            } if self.kind == 7 && self.target.object == *object && self.target.item == *item && self.asset == *asset => Some(
                result
                    .as_ref()
                    .ok()
                    .and_then(|data| crate::world::inventory::preview::text(7, data).ok())
                    .map(|(text, _)| note_text(&text))
                    .ok_or(DENIED),
            ),
            _ => None,
        };
    }
}

// The desktop can show some read-only notes and scripts. Browser text
// crosses a process boundary. Require a personal original with all three
// rights, using LLViewerInventoryItem's shared pre-elevation check.
pub(super) fn text_allowed(it: &InvItem, owner: Uuid) -> bool {
    matches!(it.asset_type, 7 | 10)
        && !it.id.is_nil()
        && !it.asset_id.is_nil()
        && owned_by(it, owner)
        && agent_mask(it, owner) & actions::FULL == actions::FULL
}

impl State {
    pub(super) fn observe(&mut self, event: &NetEvent) {
        if matches!(
            event,
            NetEvent::LoggedIn(_) | NetEvent::LoggedOut | NetEvent::Disconnected { .. } | NetEvent::LoginCanceled
        ) {
            *self = Self::default();
            return;
        }
        if self.text.as_ref().is_some_and(|p| p.at.elapsed() >= TEXT_WAIT) {
            self.text = None;
        } else if let Some(p) = self.text.as_mut() {
            p.observe(event);
        }
        let Some(t) = self.travel.as_mut().filter(|t| t.result.is_none() && t.sent.elapsed() < WAIT) else {
            return;
        };
        match event {
            NetEvent::TeleportLocal { .. } => t.local = true,
            NetEvent::TeleportFinished { handle, .. } => t.arrival = Some(*handle),
            NetEvent::AgentMovementComplete { handle, .. } if t.local || t.arrival == Some(*handle) => t.result = Some(true),
            NetEvent::TeleportFailed { .. } => t.result = Some(false),
            _ => (),
        }
    }
}

fn token(v: &Value) -> Result<Uuid, &'static str> {
    v.as_str().and_then(|s| Uuid::parse_str(s).ok()).ok_or(STALE)
}
fn checked<'a>(inv: &'a Inventory, agent: Uuid, s: &Value) -> Result<&'a InvItem, &'static str> {
    if agent.is_nil() || agent != inv.owner || agent != token(&s["owner"])? {
        return Err(STALE);
    }
    let id = token(&s["item"])?;
    let it = inv.items.get(&id).ok_or(STALE)?;
    if id.is_nil()
        || it.id != id
        || !owned_by(it, agent)
        || it.parent != token(&s["parent"])?
        || it.asset_id != token(&s["asset"])?
        || s["kind"] != it.asset_type
        || s["name"] != it.name.as_str()
        || actions::library(inv, id)
        || !Hosted::inventory_action_kind(it.asset_type)
    {
        return Err(STALE);
    }
    // Browser::edit_path already restricts personal collections. Reject
    // moves, stale ancestry, broken links and newly protected trees here too.
    let mut folder = it.parent;
    for _ in 0..48 {
        if folder == inv.root && !folder.is_nil() {
            return Ok(it);
        }
        let f = inv.folders.get(&folder).ok_or(STALE)?;
        if f.library || !Hosted::inventory_parent(f.info.type_default) {
            return Err(STALE);
        }
        folder = f.info.parent;
    }
    Err(STALE)
}

// The native pane grants copyable text. Refuse embedded inventory and never
// turn a resident's text into markup, links, or an asset ID export path.
fn note_text(text: &str) -> Value {
    const LIMIT: usize = 16384;
    let mut out = String::new();
    // Keep a full UUID of lookahead at the preview limit and normalise
    // control characters before redaction so they cannot join ID fragments.
    let mut cleaned = String::new();
    let mut truncated = false;
    for c in text.chars() {
        if cleaned.len() >= LIMIT + 36 {
            truncated = true;
            break;
        }
        if !c.is_control() || matches!(c, '\n' | '\r' | '\t') {
            cleaned.push(c)
        }
    }
    let mut rest = cleaned.as_str();
    while !rest.is_empty() && out.len() < LIMIT {
        if rest.as_bytes()[0].is_ascii_hexdigit()
            && let Some(len) = [36, 32]
                .into_iter()
                .find(|&n| rest.get(..n).is_some_and(|s| Uuid::parse_str(s).is_ok()))
        {
            rest = &rest[len..];
            out.push_str("[ID]");
            continue;
        }
        let Some(c) = rest.chars().next() else { break };
        rest = &rest[c.len_utf8()..];
        if matches!(c,'\u{e000}'..='\u{f8ff}'|'\u{100000}'..='\u{10fffd}') {
            out.push_str("[embedded item]")
        } else {
            out.push(c)
        }
    }
    json!({"text":out,"truncated":truncated||!rest.is_empty()})
}

impl App {
    pub(super) fn hosted_text(&mut self, object: Uuid, it: &InvItem, input: &Value) -> Reply {
        let owner = self.world.agent_id;
        if !text_allowed(it, owner)
            || !self.world.inventory.can_preview(it.asset_type)
            || self.settings.rlva_enabled
            || self.world.rlva.has("showinv")
            || !self.in_world()
        {
            return Err(DENIED);
        }
        let target = ScriptTarget { object, item: it.id };
        let ticket = input.get("ticket").map(token).transpose()?;
        let request = ticket.unwrap_or_else(Uuid::new_v4);
        // Constructing the command is also our final permission check on
        // every poll. Only the first request can actually send anything.
        let command = match it.asset_type {
            7 if !object.is_nil() => self.hosted_task_note_load(object, it.id, it.asset_id),
            10 => self.hosted_script_load(target, it.asset_id, request),
            _ => None,
        }
        .ok_or(DENIED)?;
        if ticket.is_some() {
            let pending = self
                .host_items
                .text
                .as_mut()
                .filter(|r| {
                    r.request == request
                        && r.asset == it.asset_id
                        && r.owner == owner
                        && r.target == target
                        && r.kind == it.asset_type
                        && r.at.elapsed() < TEXT_WAIT
                })
                .ok_or(STALE)?;
            if let Some(text) = pending.result.take() {
                self.host_items.text = None;
                return text;
            }
        } else {
            if self
                .host_items
                .text
                .as_ref()
                .is_some_and(|r| r.at.elapsed() < Duration::from_millis(400))
            {
                return Err("Wait for the previous preview.");
            }
            self.host_items.text = Some(Reader {
                request,
                target,
                owner,
                asset: it.asset_id,
                kind: it.asset_type,
                at: Instant::now(),
                result: None,
            });
            self.send(command);
        }
        Ok(json!({"pending":true,"ticket":request}))
    }

    fn item_choices(&mut self, it: &InvItem) -> Vec<&'static str> {
        let inv = &self.world.inventory;
        let mut actions_list = Vec::new();
        match it.asset_type {
            3 if !it.asset_id.is_nil() => {
                actions_list.push("map");
                if !self.world.teleporting
                    && self.world.movement_complete
                    && !self
                        .host_items
                        .travel
                        .as_ref()
                        .is_some_and(|t| t.result.is_none() && t.sent.elapsed() < WAIT)
                {
                    actions_list.push("teleport");
                }
            }
            5 | 6 | 13 => {
                let busy = self.appearance_ui.pending.is_some() || self.inventory_ui.pending.is_some() || inv.undo.busy();
                if busy || !appearance::cof(inv).is_some_and(|cof| appearance::complete_for_wear(inv, cof)) {
                    return actions_list;
                }
                if it.asset_type == 6 && appearance::is_bridge(inv, it.id) {
                    return actions_list;
                }
                if items::worn_items(&self.world).contains(&it.id) {
                    // Body parts can be replaced but never taken off.
                    if it.asset_type != 13 {
                        actions_list.push(if it.asset_type == 6 { "detach" } else { "take_off" })
                    }
                } else if it.asset_type == 6 {
                    // Never replace another attachment or disturb the bridge.
                    // The preview exposes only addable point handles. Recheck
                    // the selected point against the live skeleton at commit.
                    actions_list.push("attach");
                } else {
                    actions_list.push("wear");
                    if it.asset_type == 5 {
                        actions_list.push("add")
                    }
                }
            }
            7 | 10
                if text_allowed(it, self.world.agent_id)
                    && crate::world::inventory::preview::can_edit(inv, it.id, 0)
                    && match it.asset_type {
                        7 => ui::pane_key(inv, it.id, 0).is_some_and(|(_, _, readable)| readable) && !self.world.rlva.has("viewnote"),
                        _ => inv.can_preview(10) && !self.world.rlva.has("viewscript"),
                    } =>
            {
                actions_list.push("read")
            }
            20 if actions::animation_playable(inv, it.id).is_some() => {
                if ui::plays::playing(&self.inventory_ui.plays, it.asset_id).is_some() {
                    actions_list.push("stop_animation")
                } else {
                    actions_list.extend(["play_animation", "play_local"])
                }
            }
            21 if !it.asset_id.is_nil() => {
                self.gesture_state.ui.refresh_catalog(inv);
                let manager = &self.gesture_state.manager;
                if self.gesture_state.ui.catalog.contains(&it.id) {
                    if manager.is_playing(it.id) {
                        actions_list.push("stop_gesture")
                    } else if manager.enabled && !self.world.rlva.has("sendgesture") {
                        actions_list.push("play_gesture")
                    }
                    actions_list.push(if manager.active.contains(&it.id) {
                        "deactivate"
                    } else {
                        "activate"
                    });
                }
            }
            _ => (),
        }
        actions_list
    }
    /// Search only the viewer's loaded personal originals. Never follow links
    /// into an outfit, protected subtree or the Library. Nothing is fetched
    /// and the private selection and ancestry stay inside Hosted::turn.
    fn hosted_catalog(&self, input: &Value) -> Reply {
        let inv = &self.world.inventory;
        let owner = self.world.agent_id;
        let root = inv.root;
        if owner.is_nil() || owner != inv.owner || root.is_nil() {
            return Err(STALE);
        }
        let mode = input["mode"].as_str().ok_or(DENIED)?;
        let query = input["text"].as_str().unwrap_or_default().trim().to_lowercase();
        if !matches!(mode, "search" | "worn" | "recent") || query.len() > 384 {
            return Err(DENIED);
        }
        let offset = usize::try_from(input["offset"].as_u64().unwrap_or_default()).map_err(|_| DENIED)?;
        let prefs = &self.settings.inventory;
        let now = ui::view::now();
        let age = input["age"].as_u64().unwrap_or_default().min(36500) as i64;
        let mut cutoff = if age == 0 { 0 } else { now - age * 86400 };
        if mode == "recent" && age == 0 {
            cutoff = ui::view::recent_cutoff(prefs, now);
        }
        let worn = items::worn_items(&self.world);
        let kind = input["kind"].as_str().unwrap_or_default();
        let field = input["field"].as_str().unwrap_or("name");
        let favorite = input["favorite"] == true;
        let created_by_me = match input["creator"].as_str() {
            Some("self") => Some(true),
            Some("other") => Some(false),
            _ => None,
        };
        let permission = match input["permission"].as_str() {
            Some("copy") => Some((perm::COPY, true)),
            Some("modify") => Some((perm::MODIFY, true)),
            Some("transfer") => Some((perm::TRANSFER, true)),
            Some("no-copy") => Some((perm::COPY, false)),
            Some("no-modify") => Some((perm::MODIFY, false)),
            Some("no-transfer") => Some((perm::TRANSFER, false)),
            _ => None,
        };
        let search = CatalogText::new(&query, input["match"].as_str().unwrap_or("contains"))?;
        let folders = &inv.folders;
        let protected = &prefs.protected;
        let eligible = |it: &InvItem| {
            if !catalog_original(inv, protected, it)
                || (mode == "worn" && !worn.contains(&it.id))
                || (cutoff > 0 && it.created_at < cutoff)
                || (favorite && !(it.favorite_known && it.favorite))
                || created_by_me.is_some_and(|mine| it.asset_type == 2 || it.creator.is_nil() || (it.creator == owner) != mine)
                || permission.is_some_and(|(flag, want)| it.asset_type == 2 || (agent_mask(it, owner) & flag != 0) != want)
                || (!kind.is_empty() && Hosted::inventory_kind(it.asset_type) != kind)
                || (search.active() && field != "folder" && !search.item(field, &it.name, (it.asset_type != 2).then_some(it.desc.as_str())))
            {
                return false;
            }
            catalog_parent(inv, protected, it.parent)
                && (field != "folder"
                    || !search.active()
                    || if it.parent == root {
                        search.matches("My Inventory")
                    } else {
                        folders.get(&it.parent).is_some_and(|f| search.matches(&f.info.name))
                    })
        };
        let all = &inv.items;
        let row = |it: &InvItem| (it.name.to_lowercase(), it.id);
        // Appearance, Places and Gestures point at an original by their own
        // session-scoped token. Never select by label when tokens collide.
        let reveal = input["reveal"].as_str();
        let exact = mode == "search" && reveal.is_some();
        if !input["reveal"].is_null() && ((!exact && mode != "worn") || reveal.is_none_or(|v| v.is_empty() || v.len() > 128)) {
            return Err(STALE);
        }
        let mut found: Vec<_> = if exact && input["source"] == "native" {
            let id = self
                .host_panels
                .inventory_original(self.hosted_scope().ok_or(STALE)?, reveal.ok_or(STALE)?)
                .ok_or(STALE)?;
            let it = all.get(&id).filter(|it| it.id == id && eligible(it)).ok_or(STALE)?;
            vec![row(it)]
        } else if exact && input["source"] == "landmark" {
            let id = self.hosted_place_original(reveal.ok_or(STALE)?)?;
            let it = all.get(&id).filter(|it| it.id == id && eligible(it)).ok_or(STALE)?;
            vec![row(it)]
        } else if exact {
            self.gesture_state
                .ui
                .catalog
                .iter()
                .filter(|id| self.hosted_gesture_token(**id).as_deref() == reveal)
                .filter_map(|id| all.get(id).filter(|it| it.id == *id && it.asset_type == 21))
                .filter(|it| eligible(it))
                .map(row)
                .collect()
        } else if mode == "worn" {
            worn.iter()
                .filter(|id| reveal.is_none() || self.hosted_worn_token(**id).as_deref() == reveal)
                .filter_map(|id| all.get(id).filter(|it| it.id == *id))
                .filter(|it| eligible(it))
                .map(row)
                .collect()
        } else {
            all.par_iter()
                .filter(|(id, it)| **id == it.id && eligible(it))
                .map(|(_, it)| row(it))
                .collect()
        };
        let total = found.len();
        if reveal.is_some() && total != 1 {
            return Err(STALE);
        }
        let from = offset.min(total);
        let end = (from + 64).min(total);
        let group = input["group"].as_str().unwrap_or_default();
        let order = input["order"].as_str().unwrap_or_default();
        let reverse = input["reverse"] == true;
        // Partition first so only one page is sorted, even for large wardrobes.
        let compare = |(an, a): &(String, Uuid), (bn, b): &(String, Uuid)| {
            let mut cmp = std::cmp::Ordering::Equal;
            if group == "kind" || order == "kind" {
                cmp = Hosted::inventory_kind(all[a].asset_type).cmp(Hosted::inventory_kind(all[b].asset_type));
            }
            if group == "created_at" || order == "created_at" {
                let date = all[a].created_at.cmp(&all[b].created_at);
                if group == "created_at" {
                    cmp = date.then(cmp);
                } else {
                    cmp = cmp.then(date);
                }
            }
            let cmp = cmp.then_with(|| an.cmp(bn)).then_with(|| a.cmp(b));
            if reverse { cmp.reverse() } else { cmp }
        };
        if end < total {
            found.select_nth_unstable_by(end, compare);
        }
        if from > 0 && from < end {
            found[..end].select_nth_unstable_by(from, compare);
        }
        found[from..end].sort_unstable_by(compare);
        let mut rows = Vec::with_capacity(end - from);
        for (_, id) in &found[from..end] {
            let it = all.get(id).ok_or(STALE)?;
            let mut folder = it.parent;
            let mut path = Vec::new();
            while folder != root {
                let f = &folders.get(&folder).ok_or(STALE)?.info;
                path.push(
                    json!({"folder":folder.to_string(),"name":f.name.chars().take(255).collect::<String>(),"category":f.type_default}),
                );
                folder = f.parent;
            }
            path.reverse();
            let selection = json!({"item":it.id.to_string(),"asset":it.asset_id.to_string(),
                "parent":it.parent.to_string(),"owner":owner.to_string(),"name":it.name,"kind":it.asset_type});
            let grant = (it.name.chars().count() <= 255 && checked(inv, owner, &selection).is_ok()).then_some(selection);
            rows.push(
                json!({"item":it.id.to_string(),"name":it.name.chars().take(255).collect::<String>(),
                "kind":it.asset_type,"created_at":(it.created_at>0).then_some(it.created_at),
                "favorite":it.favorite_known.then_some(it.favorite),"worn":worn.contains(id),
                "properties":Hosted::inventory_properties(it,owner),"path":path,"selection":grant}),
            );
        }
        Ok(json!({"owner":owner.to_string(),"root":root.to_string(),"rows":rows,
            "offset":offset,"count":total,"cutoff":cutoff,"exact":reveal.is_some()}))
    }
    pub(super) fn hosted_items(&mut self, args: &Value) -> Reply {
        let owner = self.world.agent_id;
        if self.demo || self.settings.rlva_enabled || !self.in_world() || self.world.rlva.has("showinv") {
            return Err(DENIED);
        }
        if args["action"] == "catalog" {
            return self.hosted_catalog(&args["input"]);
        }
        let it = checked(&self.world.inventory, owner, &args["selection"])?.clone();
        let id = it.id;
        let action = args["action"].as_str().unwrap_or_default();
        if action == "status" {
            let key = token(&args["input"]["ticket"])?;
            let t = self
                .host_items
                .travel
                .as_ref()
                .filter(|t| t.ticket == key && t.item == id)
                .ok_or(STALE)?;
            return match t.result {
                Some(ok) => Ok(json!({"pending":false,"confirmed":ok})),
                None if t.sent.elapsed() < WAIT => Ok(json!({"pending":true})),
                None => Err("No teleport confirmation received."),
            };
        }
        if action == "inspect" && matches!(it.asset_type, 5 | 6 | 13) {
            let worn = self.world.outfit_attachment_items();
            let commands = self.appearance_ui.prepare(&mut self.world.inventory, owner, &worn);
            for c in commands {
                self.send(c)
            }
        }
        let mut allowed = self.item_choices(&it);
        if action == "inspect" {
            let key = Uuid::new_v4();
            let targets = if allowed.contains(&"attach") {
                self.hosted_attachment_points(id)
            } else {
                Vec::new()
            };
            if targets.is_empty() {
                allowed.retain(|a| *a != "attach");
            }
            let points = targets.iter().filter_map(|p| p["id"].as_str().map(str::to_owned)).collect();
            let reply = json!({"actions":allowed,"approval":key,"points":targets});
            self.host_items.approval = Some(Approval {
                key,
                owner,
                item: id,
                at: Instant::now(),
                allowed,
                points,
            });
            return Ok(reply);
        }
        if !allowed.contains(&action) {
            return Err(DENIED);
        }
        if action == "read" {
            if it.asset_type == 10 {
                return self.hosted_text(Uuid::nil(), &it, &args["input"]);
            }
            self.apply_inventory_action(InvAction::PaneText(id));
            return match self.inventory_ui.pane_texts.get(&(id, it.asset_id, true)) {
                Some(PaneText::Loading) => Ok(json!({"pending":true})),
                Some(PaneText::Text(text)) => Ok(note_text(text)),
                _ => Err("Notecard unavailable."),
            };
        }
        if action == "map" {
            return match self.world.landmarks.resolve(it.asset_id) {
                landmarks::Resolved::Pending => Ok(json!({"pending":true})),
                landmarks::Resolved::Ready { global: g, .. }
                    if g.is_finite() && g.x >= 0.0 && g.y >= 0.0 && g.x < 16777216.0 && g.y < 16777216.0 =>
                {
                    let gx = (g.x / 256.0).floor() as i64;
                    let gy = (g.y / 256.0).floor() as i64;
                    let Some((_, sim)) = self.world.map.sim_at_global(g.x, g.y) else {
                        self.world.map.want_regions(gx, gy, gx, gy);
                        return Ok(json!({"pending":true}));
                    };
                    let (x, y) = self.world.map.local_xy(g.x, g.y);
                    Ok(json!({"location":{"region":sim.name,"grid":[gx,gy],"position":[x,y,g.z]}}))
                }
                _ => Err("Landmark unavailable."),
            };
        }
        let key = token(&args["input"]["approval"])?;
        if args["enabled"] != true
            || !self.host_items.approval.as_ref().is_some_and(|a| {
                a.key == key && a.item == id && a.owner == owner && a.at.elapsed() < Duration::from_secs(60) && a.allowed.contains(&action)
            })
        {
            return Err(STALE);
        }
        let approval = self.host_items.approval.take().ok_or(STALE)?;
        let point = match attachment_token(&args["input"], action, &approval.points)? {
            Some(token) => self.hosted_attachment_point(id, token)?,
            None if action == "attach" && self.hosted_attachment_points(id).is_empty() => return Err(DENIED),
            None => 0,
        };
        match action {
            "wear" | "add" | "attach" | "detach" | "take_off" => {
                let change = if matches!(action, "detach" | "take_off") {
                    appearance::Action::RemoveItems(vec![id])
                } else {
                    appearance::Action::WearItem {
                        item: appearance::wear_entry(&self.world.inventory, id, id),
                        replace: action == "wear",
                        point,
                    }
                };
                self.apply_inventory_action(InvAction::Appearance(change));
                if self.appearance_ui.pending.is_none() && action != "detach" {
                    return Err("The viewer could not apply the outfit change.");
                }
            }
            "play_animation" | "play_local" | "stop_animation" => {
                self.play_preview_animation(it.asset_id, action == "play_local", action != "stop_animation")
            }
            "play_gesture" => self.gesture_action(gestures::Action::Play(id)),
            "stop_gesture" => self.gesture_action(gestures::Action::Stop(id)),
            "activate" | "deactivate" => self.gesture_action(gestures::Action::Active(vec![id], action == "activate")),
            "teleport" => {
                if !self.request_user_teleport(NetCommand::TeleportLandmark(it.asset_id), it.name, false) {
                    return Err("Teleport unavailable.");
                }
                let ticket = Uuid::new_v4();
                self.host_items.travel = Some(Travel {
                    ticket,
                    item: id,
                    sent: Instant::now(),
                    local: false,
                    arrival: None,
                    result: None,
                });
                return Ok(json!({"pending":true,"ticket":ticket}));
            }
            _ => return Err(DENIED),
        }
        Ok(json!({"requested":true}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hosted_catalog_uses_inventory_word_pattern_and_version_rules() {
        let rule = |text, op| CatalogText::new(text, op).expect("valid search");
        assert!(rule("box+blue", "contains").item("both", "Blue", Some("BOX")));
        assert!(!rule("box+blue", "contains").item("both", "Blue", None));
        assert!(rule("\"coat\"", "contains").matches("A Coat"));
        assert!(!rule("\"coat\"", "contains").matches("Raincoat"));
        assert!(rule("a+b", "literal").matches("A+B"));
        assert!(rule("a.?*", "pattern").matches("A.12"));
        assert!(!rule("a.?*", "pattern").matches("ABC"));
        assert!(rule("", "version").matches("Box 1.5"));
        assert!(rule("box", "number").matches("Box (2)"));
        assert!(rule("box v2", "similar").matches("Box 2.1"));
        assert!(!rule("box", "word").matches("Boxes"));
    }
    #[test]
    fn hosted_attachment_choice_is_specific_to_the_reviewed_item_and_action() {
        let offered = vec!["wrist".to_owned()];
        assert_eq!(attachment_token(&json!({}), "attach", &offered), Ok(None));
        assert_eq!(attachment_token(&json!({"point":"wrist"}), "attach", &offered), Ok(Some("wrist")));
        for action in ["wear", "add", "detach", "activate", "teleport"] {
            assert_eq!(attachment_token(&json!({"point":"wrist"}), action, &offered), Err(DENIED));
        }
        for value in [json!(null), json!(""), json!(5), json!("unseen")] {
            assert_eq!(attachment_token(&json!({"point":value}), "attach", &offered), Err(DENIED));
        }
    }
    #[test]
    fn hosted_inventory_actions_require_a_current_personal_original() {
        use crate::world::inventory::{FetchState, Folder};
        let id = Uuid::new_v4();
        let owner = Uuid::new_v4();
        let root = Uuid::new_v4();
        let asset = Uuid::new_v4();
        let mut inv = Inventory {
            owner,
            root,
            ..Default::default()
        };
        let selection = json!({"item":id,"owner":owner,"parent":root,"asset":asset,"kind":6,"name":"Example"});
        let item = InvItem {
            id,
            owner,
            parent: root,
            asset_type: 6,
            asset_id: asset,
            name: "Example".into(),
            ..Default::default()
        };
        // Inspecting a personal item never grants copy, transfer or modify:
        // the native wearer handles Add and only the actual item is passed.
        for mask in [
            actions::FULL,
            actions::FULL & !perm::MODIFY,
            actions::FULL & !perm::COPY,
            actions::FULL & !perm::TRANSFER,
            0,
        ] {
            inv.items.insert(
                id,
                InvItem {
                    owner_mask: mask,
                    ..item.clone()
                },
            );
            let current = checked(&inv, owner, &selection).unwrap();
            assert_eq!(agent_mask(current, owner), mask);
        }
        for invalid in [
            InvItem {
                group_owned: true,
                ..item.clone()
            },
            InvItem {
                owner: Uuid::new_v4(),
                ..item.clone()
            },
            InvItem {
                asset_type: 24,
                ..item.clone()
            },
            InvItem {
                asset_id: Uuid::new_v4(),
                ..item.clone()
            },
            InvItem {
                name: "Moved".to_owned(),
                ..item.clone()
            },
            InvItem {
                parent: Uuid::new_v4(),
                ..item.clone()
            },
        ] {
            inv.items.insert(id, invalid);
            assert!(checked(&inv, owner, &selection).is_err());
        }
        inv.items.insert(id, item);
        inv.folders.insert(
            root,
            Folder {
                info: Default::default(),
                children: Vec::new(),
                items: vec![id],
                state: FetchState::Fetched,
                library: true,
            },
        );
        assert!(checked(&inv, owner, &selection).is_err());
        assert!(checked(&inv, Uuid::new_v4(), &selection).is_err());
    }
    #[test]
    fn hosted_text_requires_all_rights_and_replies_only_to_the_matching_source() {
        let owner = Uuid::new_v4();
        let item = Uuid::new_v4();
        let asset = Uuid::new_v4();
        for kind in [7, 10] {
            let mut original = InvItem {
                owner,
                id: item,
                asset_id: asset,
                asset_type: kind,
                owner_mask: actions::FULL,
                ..Default::default()
            };
            assert!(text_allowed(&original, owner));
            assert!(!text_allowed(&original, Uuid::new_v4()));
            original.group_owned = true;
            assert!(!text_allowed(&original, owner));
            original.group_owned = false;
            for deny in [perm::MODIFY, perm::COPY, perm::TRANSFER] {
                original.owner_mask = actions::FULL & !deny;
                assert!(!text_allowed(&original, owner));
            }
        }
        let target = ScriptTarget {
            item,
            object: Uuid::new_v4(),
        };
        let request = Uuid::new_v4();
        let mut reader = Reader {
            request,
            target,
            owner,
            asset,
            kind: 10,
            at: Instant::now(),
            result: None,
        };
        reader.observe(&NetEvent::ScriptLoaded {
            request: Uuid::new_v4(),
            target,
            result: Ok("other".into()),
        });
        reader.observe(&NetEvent::ScriptLoaded {
            request,
            target: ScriptTarget { object: Uuid::nil(), item },
            result: Ok("other".into()),
        });
        assert!(reader.result.is_none());
        reader.observe(&NetEvent::ScriptLoaded {
            request,
            target,
            result: Ok(format!("// {} {}", asset, asset.simple())),
        });
        assert_eq!(reader.result.take().unwrap().unwrap()["text"], "// [ID] [ID]");
        reader.kind = 7;
        reader.observe(&NetEvent::TaskNotecardPreview {
            object: target.object,
            item,
            asset: Uuid::new_v4(),
            result: Ok(vec![]),
        });
        assert!(reader.result.is_none());
        reader.observe(&NetEvent::TaskNotecardPreview {
            object: target.object,
            item,
            asset,
            result: Err("internal data".into()),
        });
        assert_eq!(reader.result, Some(Err(DENIED)));
    }
    #[test]
    fn item_note_text_is_bounded_without_embedded_ids() {
        let id = Uuid::new_v4();
        let note = note_text(&format!("hello 📎 {id} \u{e000} {}", "字".repeat(24000)));
        let text = note["text"].as_str().expect("text");
        assert!(text.starts_with("hello 📎 [ID] [embedded item]"));
        assert!(!text.contains(&id.to_string()));
        assert_eq!(note["truncated"], true);
    }
}
