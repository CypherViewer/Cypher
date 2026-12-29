//! Hosted Social floaters use the same native state, requests and actions as
//! People, Profile, Group Titles and Blocked. A public resident ID from People
//! locates a friend, sighting, recent contact or IM peer. Changes recheck that
//! row in this login. History pages are bound to a single peer and login.
//! No image IDs, links, notes, real-life data or raw network records.
use super::App;
use crate::{
    ui::{
        contacts,
        context::CtxAction,
        presence::{self, Status},
    },
    world::{
        mutes::{self, LoadState, MuteType, flag},
        names::NameScope,
        partial_blocks, profiles, radar,
        social::{Friend, rights},
    },
};
use aurora_net::NetCommand;
use serde_json::{Value, json};
use std::{
    hash::{BuildHasher, Hash, RandomState},
    sync::LazyLock,
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

type Reply = Result<Value, &'static str>;
const STALE: &str = "Selection has changed. Refresh and select again.";

pub(super) struct Scope(pub(super) Uuid);
impl Scope {
    pub(super) fn token(&self, kind: &str, key: impl Hash) -> String {
        static KEYS: LazyLock<RandomState> = LazyLock::new(RandomState::new);
        format!("{:016x}", KEYS.hash_one((self.0, kind, key)))
    }
}

fn confirmed(args: &Value) -> Result<(), &'static str> {
    if args["changes"]["confirmed"] != true {
        return Err("Confirmation required.");
    }
    Ok(())
}
fn enabled(args: &Value) -> Result<bool, &'static str> {
    args["enabled"].as_bool().ok_or("Expected an on/off value.")
}

// Resident-authored strings may contain a protected asset identifier.
// Redact before truncating, and insert as plain text in the browser.
pub(super) fn plain(s: &str, n: usize) -> String {
    static UUID: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new("(?i)[0-9a-f]{8}(?:-?[0-9a-f]{4}){3}-?[0-9a-f]{12}").expect("constant UUID pattern"));
    UUID.replace_all(s, "…")
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(n)
        .collect()
}
fn label(s: &str) -> String {
    plain(s, 160)
}

// ui/people/groups.rs::actions uses this role power for the Chat button.
pub(super) const GP_SESSION_JOIN: u64 = aurora_net::groups::powers::SESSION_JOIN;

fn contact_text(args: &Value, limit: usize) -> Result<String, &'static str> {
    confirmed(args)?;
    let s = args["changes"]["text"].as_str().ok_or(STALE)?;
    if (s.trim().is_empty() && args["action"] != "request_tp")
        || s.len() > 1023
        || s.chars().count() > limit
        || s.chars().any(char::is_control)
    {
        return Err("Invalid contact message.");
    }
    Ok(s.to_owned())
}

fn access(bits: i32) -> Value {
    json!({"online":bits&rights::ONLINE_STATUS!=0,"map":bits&rights::MAP_LOCATION!=0,"modify":bits&rights::MODIFY_OBJECTS!=0})
}

fn friend_access(f: &Friend) -> Value {
    json!({"given":access(f.rights_given),"received":access(f.rights_has)})
}

// The authenticated command body must fit a 16 KiB frame after JSON
// escaping. Keep long or filtered biographies read-only to avoid accidentally
// replacing invisible text. Native Picks fields have their own byte limits.
const ABOUT_BYTES: usize = 4096;
fn editable_text(s: &str, limit: usize) -> bool {
    s.len() <= limit && super::host_messages::text(s, limit) == s
}

fn pick_revision(scope: &Scope, info: &aurora_net::PickInfo) -> Option<String> {
    use crate::ui::profile::{PICK_DESC_MAX_BYTES, PICK_NAME_MAX_BYTES};
    // session::PickUpdate sends enabled=true and sort_order=0. Restrict
    // text edits to picks already in that state, with a confirmed parcel.
    if info.parcel.is_nil()
        || !info.enabled
        || info.sort_order != 0
        || !info.pos_global.is_finite()
        || info.pos_global == glam::DVec3::ZERO
        || !editable_text(&info.name, PICK_NAME_MAX_BYTES)
        || label(&info.name) != info.name
        || !editable_text(&info.desc, PICK_DESC_MAX_BYTES)
    {
        return None;
    }
    Some(scope.token(
        "edit-pick",
        (
            info.creator,
            info.id,
            info.parcel,
            info.snapshot,
            info.pos_global.to_array().map(f64::to_bits),
            &info.name,
            &info.desc,
        ),
    ))
}

// ui/profile/aurora.rs::visibility_card. AgentProfile must explicitly
// support this setting. Compute eligibility here without returning the
// account's private birth date, year or age to the remote controller.
fn visibility(scope: &Scope, profile: &aurora_net::AvatarProfile, now: f64) -> (String, Option<bool>) {
    let full = profile
        .born
        .filter(|born| born.is_finite() && *born > 0.0 && now - *born > 365.0 * 86_400.0)
        .and_then(|_| profile.hide_age.map(|hidden| !hidden));
    let key = scope.token("profile-visibility", (profile.id, profile.allow_publish(), full));
    (key, full)
}

fn about_revision(scope: &Scope, profile: &aurora_net::AvatarProfile) -> Option<String> {
    editable_text(&profile.sl_about, ABOUT_BYTES).then(|| scope.token("edit-about", (profile.id, &profile.sl_about)))
}

// Reviewing never sends a grid command. Publication revalidates the exact
// login, original full values and all proposed text, even on another tab.
fn review_profile(
    scope: &Scope,
    args: &Value,
    revision: &str,
    proposed: (&str, &str),
    publish: bool,
) -> Result<Option<Value>, &'static str> {
    let changes = &args["changes"];
    if changes["revision"] != revision {
        return Err(STALE);
    }
    let proof = scope.token("profile-review", (revision, proposed));
    if !publish {
        return Ok(Some(json!({"review":proof})));
    }
    confirmed(args)?;
    if changes["review"] != proof {
        return Err(STALE);
    }
    Ok(None)
}

impl App {
    pub(super) fn hosted_social(&mut self, args: &Value) -> Reply {
        let scope = Scope(self.hosted_scope().ok_or("No active session.")?);
        let action = args["action"].as_str().unwrap_or_default();
        match action {
            "recent" => self.hosted_recent(),
            "mentions" => self.hosted_mentions(&scope, args),
            "starters" => self.hosted_starters(&scope, args),
            "sets" | "set_create" | "set_member" | "set_section" | "set_online" => self.hosted_sets(&scope, action, args),
            "group_open" | "group_refresh" | "group_view" | "group_notice" | "group_profile_title" => {
                self.hosted_group_profile(&scope, action, args)
            }
            "group_history" | "group_history_page" | "group_history_close" => self.group_history(&scope, action, args),
            "nearby_history" => self.contact_history(&scope, Uuid::nil(), "history", args),
            "nearby_history_page" => self.contact_history(&scope, Uuid::nil(), "history_page", args),
            "nearby_history_close" => self.contact_history(&scope, Uuid::nil(), "history_close", args),
            "profile"
            | "profile_refresh"
            | "profile_pick"
            | "profile_pick_check"
            | "profile_visibility_review"
            | "profile_visibility_save"
            | "zoom"
            | "online"
            | "map"
            | "block"
            | "offer_tp"
            | "request_tp"
            | "offer_friend"
            | "end_friend"
            | "history"
            | "history_page"
            | "history_close"
            | "contact_detail"
            | "contact_nickname"
            | "profile_about_review"
            | "profile_about_save"
            | "profile_pick_review"
            | "profile_pick_save" => self.hosted_profile(&scope, action, args),
            "groups" | "groups_refresh" | "activate" | "deactivate" | "title" | "favorite" | "notices" | "visible" | "group_chat" => {
                self.hosted_groups(&scope, action, args)
            }
            "blocked" | "unblock" | "block_name" => self.hosted_blocked(&scope, action, args),
            _ => Err("Unknown social action."),
        }
    }

    // ui/chat/sidebar.rs can start an IM from a matching friend or an
    // enabled group. Filter the roster in memory and never issue a
    // directory query or a role lookup while someone types.
    fn hosted_starters(&self, scope: &Scope, args: &Value) -> Reply {
        let w = &self.world;
        let query = args["query"].as_str().unwrap_or_default().trim();
        if query.len() > 512 || !w.mutes.is_loaded_from_server() {
            return Ok(json!({"friends":[],"groups":[]}));
        }
        let query = query.to_lowercase();
        let mut friends = Vec::new();
        let mut groups = Vec::new();
        if query.is_empty() {
            for g in &w.groups.groups {
                if g.id.is_nil() || g.powers & GP_SESSION_JOIN == 0 || w.mutes.group_chat_muted(&g.id) {
                    continue;
                }
                groups.push(json!({"id":scope.token("group",g.id),"name":label(&g.name)}));
            }
        } else {
            for f in w.social.friends.iter() {
                if f.id.is_nil() || f.id == w.agent_id || w.is_avatar_blocked(&f.id) || !w.rlva_shows_name(NameScope::Roster, f.id) {
                    continue;
                }
                if let Some(name) = w.person_name_in(NameScope::Roster, &f.id)
                    && name.to_lowercase().contains(&query)
                {
                    friends.push((crate::natural_order::key(&name), json!({"id":f.id.to_string(),"name":label(&name)})));
                }
            }
            friends.sort_by(|a, b| a.0.cmp(&b.0));
        }
        let friends = friends.into_iter().take(16).map(|(_, row)| row).collect::<Vec<_>>();
        Ok(json!({"friends":friends,"groups":groups}))
    }

    // Only offer cached names in the native chat composer's scope. No
    // lookups, group joins or typing updates are triggered by a picker.
    fn hosted_mentions(&self, scope: &Scope, args: &Value) -> Reply {
        use crate::ui::chat::suggest;
        let w = &self.world;
        if !self.settings.chat_mention_autocomplete || !w.mutes.is_loaded_from_server() {
            return Ok(json!({"people":[]}));
        }
        let target = args["target"].as_str().unwrap_or_default();
        let (people, names) = match args["query"].as_str() {
            Some("nearby") if !w.rlva.has("shownearby") && !w.rlva.has("showloc") => {
                (suggest::nearby(w).into_iter().map(|(p, _)| p).collect::<Vec<_>>(), NameScope::World)
            }
            Some("direct") => {
                let id = Uuid::parse_str(target).map_err(|_| STALE)?;
                if id.is_nil()
                    || w.is_group_session(&id)
                    || w.groups.is_member(&id)
                    || (!w.social.has_session(&id) && w.social.friends.get(&id).is_none() && !w.recent.list().iter().any(|r| r.id == id))
                {
                    return Err(STALE);
                }
                (suggest::members(w, id), NameScope::Roster)
            }
            Some("group") => {
                let mut groups = w
                    .groups
                    .groups
                    .iter()
                    .filter(|g| !g.id.is_nil() && scope.token("group", g.id) == target);
                let g = groups.next().ok_or(STALE)?;
                if groups.next().is_some()
                    || g.powers & GP_SESSION_JOIN == 0
                    || w.mutes.group_chat_muted(&g.id)
                    || !w
                        .groups
                        .sessions
                        .get(&g.id)
                        .is_some_and(|s| s.group && s.active && !s.closed && !s.text_muted)
                {
                    return Err(STALE);
                }
                (suggest::members(w, g.id), NameScope::Roster)
            }
            _ => return Err(STALE),
        };
        let people = people
            .into_iter()
            .filter(|p| !p.id.is_nil() && !w.is_avatar_blocked(&p.id) && w.rlva_shows_name(names, p.id))
            .take(512)
            .map(|p| json!({"id":p.id.to_string(),"display":label(&p.display),"user":label(&p.user)}))
            .collect::<Vec<_>>();
        Ok(json!({"people":people}))
    }

    // Contact sets are account-local viewer data, never grid groups. As in
    // ui/people/sets.rs the three smart lists cannot be edited as sets.
    fn hosted_sets(&mut self, scope: &Scope, action: &str, args: &Value) -> Reply {
        use crate::world::contact_sets::{ALL_SETS, ContactSets, NO_SETS, PSEUDONYM};
        let w = &mut self.world;
        const SMART: [(&str, &str); 3] = [(ALL_SETS, "In any set"), (NO_SETS, "Not in a set"), (PSEUDONYM, "With a nickname")];
        let wanted = args["target"].as_str().unwrap_or_default();
        let mut names = w.contact_sets.ordered_set_names();
        let token = |name: &str| scope.token("set", name);
        let mut selected = if wanted.is_empty() {
            names.first().cloned().unwrap_or_else(|| ALL_SETS.to_owned())
        } else {
            let mut found = names
                .iter()
                .map(String::as_str)
                .chain(SMART.map(|(s, _)| s))
                .filter(|s| token(s) == wanted);
            let chosen = found.next().ok_or(STALE)?.to_owned();
            if found.next().is_some() {
                return Err(STALE);
            }
            chosen
        };
        if action != "sets" {
            confirmed(args)?;
            if args["changes"]["revision"] != scope.token("sets", w.contact_sets.generation) {
                return Err(STALE);
            }
            if self.demo {
                w.contact_sets.keep_in_memory();
            }
            match action {
                "set_create" => {
                    let name = args["changes"]["name"].as_str().ok_or(STALE)?.trim();
                    if name.is_empty()
                        || name.chars().count() > 64
                        || name.chars().any(char::is_control)
                        || super::host_messages::text(name, 64) != name
                        || !w.contact_sets.add_set(name)
                    {
                        return Err("Choose a unique contact set name.");
                    }
                    selected = name.to_owned();
                    names = w.contact_sets.ordered_set_names();
                }
                "set_section" | "set_online" if !wanted.is_empty() && !ContactSets::is_internal(&selected) => {
                    let on = enabled(args)?;
                    let current = w.contact_sets.set(&selected).ok_or(STALE)?;
                    if action == "set_section" {
                        w.contact_sets.set_separate_chats(&selected, on);
                    } else if current.sort_by_online != on {
                        w.contact_sets.set_sort_by_online(&selected, on);
                    }
                }
                "set_member" if !wanted.is_empty() && !ContactSets::is_internal(&selected) => {
                    let id = args["changes"]["resident"]
                        .as_str()
                        .and_then(|s| Uuid::parse_str(s).ok())
                        .ok_or(STALE)?;
                    let add = enabled(args)?;
                    if id.is_nil()
                        || id == w.agent_id
                        || w.is_group_session(&id)
                        || w.groups.is_member(&id)
                        || !w.rlva_shows_name(NameScope::Roster, id)
                    {
                        return Err(STALE);
                    }
                    let friend = w.social.is_friend(&id);
                    let member = w.contact_sets.set(&selected).is_some_and(|set| set.friends.contains(&id));
                    if member == add {
                        return Err(STALE);
                    }
                    if add {
                        if !friend
                            && !w.contact_sets.in_any_set(&id)
                            && !w.recent.list().iter().any(|m| m.id == id)
                            && (w.rlva.has("shownearby")
                                || !w.rlva_shows_name(NameScope::World, id)
                                || !radar::sightings(w).iter().any(|a| a.id == id))
                        {
                            return Err(STALE);
                        }
                        w.contact_sets.add_to_set(&[id], &selected, |_| friend);
                    } else {
                        w.contact_sets.remove_from_set(&[id], &selected, |_| friend);
                    }
                }
                _ => return Err(STALE),
            }
        }
        let options = names
            .iter()
            .take(500)
            .map(|s| json!({"id":token(s),"name":super::host_messages::text(s,160)}))
            .chain(SMART.into_iter().map(|(s, name)| json!({"id":token(s),"name":name,"smart":true})))
            .collect::<Vec<_>>();
        let friends = w.social.friends.iter().map(|f| f.id).collect::<Vec<_>>();
        let ids = w.contact_sets.members(&selected, &friends, |id| w.social.is_friend(id));
        let total = ids.len();
        const PAGE: usize = 300;
        let offset = if action == "set_create" {
            0
        } else {
            args["offset"].as_u64().unwrap_or_default() as usize
        };
        let offset = offset.min(total.saturating_sub(1) / PAGE * PAGE);
        let mut missing = Vec::new();
        let rows = ids
            .into_iter()
            .skip(offset)
            .take(PAGE)
            .filter(|id| !id.is_nil() && *id != w.agent_id && w.rlva_shows_name(NameScope::Roster, *id))
            .map(|id| {
                let name = w.person_name_in(NameScope::Roster, &id);
                if name.is_none() {
                    missing.push(id);
                }
                let friend = w.social.friends.get(&id);
                let sets = w
                    .contact_sets
                    .friend_sets(&id)
                    .into_iter()
                    .filter(|s| *s != selected)
                    .take(4)
                    .map(|s| label(&s))
                    .collect::<Vec<_>>();
                json!({"id":id.to_string(),"name":name.as_deref().map(label),"friend":friend.is_some(),"sets":sets,
                "online":friend.filter(|f|f.rights_has&rights::ONLINE_STATUS!=0).map(|f|f.online)})
            })
            .collect::<Vec<_>>();
        for person in missing.into_iter().take(50) {
            w.social.want_name(person);
        }
        Ok(
            json!({"options":options,"selected":token(&selected),"revision":scope.token("sets",w.contact_sets.generation),
           "separate":w.contact_sets.set(&selected).map(|s|s.separate_chats),
           "status":w.contact_sets.sorts_by_online(&selected),"rows":rows,"total":total,"offset":offset,"page_size":PAGE}),
        )
    }

    fn hosted_recent(&self) -> Reply {
        let w = &self.world;
        let rows = w
            .recent
            .list()
            .iter()
            .filter(|m| {
                !m.id.is_nil()
                    && m.id != w.agent_id
                    && !w.groups.is_member(&m.id)
                    && !w.is_group_session(&m.id)
                    && w.rlva_shows_name(NameScope::Roster, m.id)
            })
            .map(|m| {
                let region = if w.rlva.has("showloc") || w.rlva_hides_region(&m.region) {
                    String::new()
                } else {
                    label(&m.region)
                };
                let name = w.person_name_in(NameScope::Roster, &m.id).as_deref().map(label);
                let username = w.social.avatar_names.get_in(NameScope::Roster, &m.id).map(|n| label(&n.username));
                json!({"id":m.id.to_string(),"name":name,"username":username,"region":region,
                    "when":m.when.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs(),
                    "online":w.social.friends.get(&m.id).filter(|f|f.rights_has & rights::ONLINE_STATUS!=0).map(|f|f.online)})
            })
            .collect::<Vec<_>>();
        Ok(json!({"recent":rows}))
    }

    fn hosted_profile(&mut self, scope: &Scope, action: &str, args: &Value) -> Reply {
        let w = &self.world;
        let id = match args["target"].as_str() {
            None | Some("") => w.agent_id,
            Some(id) => Uuid::parse_str(id).map_err(|_| STALE)?,
        };
        let own = id == w.agent_id;
        let friend = w.social.friends.get(&id);
        let nearby = if own || w.rlva.has("shownearby") || w.rlva.has("showloc") {
            None
        } else {
            radar::sightings(w)
                .into_iter()
                .find(|a| a.id == id && Some(a.region) == w.main_region && a.position.is_finite())
        };
        let known = w.recent.list().iter().any(|m| m.id == id)
            || w.social.has_session(&id)
            || w.contact_sets.in_any_set(&id)
            || w.contact_sets.pseudonym(&id).is_some()
            || (w.mutes.is_loaded_from_server()
                && !w.is_avatar_blocked(&id)
                && w.groups.groups.iter().any(|g| {
                    g.powers & GP_SESSION_JOIN != 0
                        && !w.mutes.group_chat_muted(&g.id)
                        && w.groups
                            .sessions
                            .get(&g.id)
                            .is_some_and(|s| s.group && s.active && !s.closed && s.participants.contains(&id))
                }));
        let names = if own || friend.is_some() || known {
            NameScope::Roster
        } else {
            NameScope::World
        };
        if id.is_nil()
            || w.groups.is_member(&id)
            || w.is_group_session(&id)
            || (!known && !own && friend.is_none() && nearby.is_none())
            || !w.rlva_shows_name(names, id)
        {
            return Err("Select a friend or nearby resident in People.");
        }
        if matches!(action, "contact_detail" | "contact_nickname") {
            // ui/people/sheet.rs::nickname_and_sets. These are local viewer
            // aliases. Never send one to the grid or overwrite a deliberately
            // hidden display name using its reserved sentinel as a label.
            use crate::world::contact_sets::DN_REMOVED;
            if own || w.is_avatar_blocked(&id) || !w.rlva_shows_name(NameScope::Roster, id) {
                return Err(STALE);
            }
            let resident = scope.token("resident", (id, false, friend.map(|f| f.rights_given)));
            let friend = friend.is_some();
            let can_add = friend || nearby.is_some() || w.contact_sets.in_any_set(&id) || w.recent.list().iter().any(|m| m.id == id);
            let proof = |generation| scope.token("nickname", (id, generation, friend));
            let w = &mut self.world;
            let can_name = !w.contact_sets.has_display_name_removed(&id);
            if action == "contact_nickname" {
                confirmed(args)?;
                if !can_name || args["changes"]["handle"] != proof(w.contact_sets.generation) {
                    return Err(STALE);
                }
                let alias = args["changes"]["name"].as_str().ok_or(STALE)?.trim();
                if alias == DN_REMOVED || alias.chars().any(char::is_control) || super::host_messages::text(alias, 64) != alias {
                    return Err("Choose a valid private nickname.");
                }
                if self.demo {
                    w.contact_sets.keep_in_memory();
                }
                if alias.is_empty() {
                    w.contact_sets.clear_pseudonym(&[id], |_| friend);
                } else {
                    w.contact_sets.set_pseudonym(&[id], alias, |_| friend);
                }
            }
            let names = w.contact_sets.friend_sets(&id);
            let sets = w
                .contact_sets
                .ordered_set_names()
                .iter()
                .map(|name| json!({"id":scope.token("set",name),"name":label(name),"member":names.contains(name)}))
                .collect::<Vec<_>>();
            return Ok(json!({
                "handle":proof(w.contact_sets.generation),"can_add":can_add,"can_name":can_name,
                "resident":resident,"friend":w.social.friends.get(&id).map(friend_access),
                "zoom":nearby.as_ref().is_some_and(|r|r.loaded),
                "nickname":w.contact_sets.pseudonym(&id).filter(|n|*n!=DN_REMOVED).map(label),
                "revision":scope.token("sets", w.contact_sets.generation),"sets":sets
            }));
        }
        if !own && matches!(action, "history" | "history_page" | "history_close") {
            return self.contact_history(scope, id, action, args);
        }
        let blocked = w.is_avatar_blocked(&id);
        let contact =
            |w: &crate::world::World, blocked: bool| !own && !blocked && w.mutes.is_loaded_from_server() && w.rlva_can_start_im(id);
        let offer = |w: &crate::world::World, blocked: bool| {
            contact(w, blocked)
                && !w.rlva.has("showloc")
                && w.main_region.is_some()
                && w.rlva_can_offer_teleport(id)
                && (nearby.is_some()
                    || w.social
                        .friends
                        .get(&id)
                        .is_some_and(|f| f.online && f.rights_has & rights::ONLINE_STATUS != 0))
        };
        let place = scope.token("offer", (id, w.main_region));
        // ContactsUi::ask_teleport_request and Social::can_request_teleport.
        // Keep an offline friend's state private unless they share presence.
        let request = |w: &crate::world::World, blocked: bool| {
            contact(w, blocked)
                && !w.status.cfg.reject_teleports
                && w.social.friends.get(&id).is_none_or(|f| f.rights_has & rights::ONLINE_STATUS != 0)
                && w.social.can_request_teleport(&id)
        };
        let allow_block = !own
            && w.mutes.is_loaded_from_server()
            && (blocked
                || w.resident_block_name(&id)
                    .is_some_and(|n| !n.trim().is_empty() && !mutes::is_linden(&n)));
        let handle = scope.token("resident", (id, blocked, friend.map(|f| f.rights_given)));
        if !matches!(action, "profile" | "profile_refresh") && args["changes"]["handle"] != handle {
            return Err(STALE);
        }
        let editable = own
            && !blocked
            && !w.profiles.awaiting(&id)
            && w.profiles.get(&id).is_some_and(|p| p.id == id && !p.legacy)
            && w.login
                .as_ref()
                .is_some_and(|login| login.agent_id == id && login.session_id == scope.0);
        if matches!(action, "profile_visibility_review" | "profile_visibility_save") {
            if !editable || args["target"].as_str() != Some("") {
                return Err(STALE);
            }
            let profile = w.profiles.get(&id).ok_or(STALE)?;
            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64();
            let (revision, full) = visibility(scope, profile, now);
            let field = args["changes"]["field"].as_str().ok_or(STALE)?;
            let value = args["changes"]["enabled"].as_bool().ok_or(STALE)?;
            let data = match field {
                "search" if profile.allow_publish() != value => aurora_llsd::llsd_map! {"allow_publish"=>value},
                "full" if full == Some(!value) => aurora_llsd::llsd_map! {"hide_age"=>!value},
                _ => return Err(STALE),
            };
            let proposed = (field, if value { "on" } else { "off" });
            if let Some(result) = review_profile(scope, args, &revision, proposed, action == "profile_visibility_save")? {
                return Ok(result);
            }
            let command = self.world.save_profile(id, data);
            self.send(command);
            return Ok(json!({"requested":true}));
        }
        if matches!(action, "profile_about_review" | "profile_about_save") {
            if !editable || args["target"].as_str() != Some("") {
                return Err(STALE);
            }
            let profile = w.profiles.get(&id).ok_or(STALE)?;
            let old = about_revision(scope, profile).ok_or(STALE)?;
            let about = args["changes"]["about"].as_str().ok_or(STALE)?;
            if about.trim().is_empty() || about == profile.sl_about || !editable_text(about, ABOUT_BYTES) {
                return Err("Use changed, plain About text within the byte limit.");
            }
            if let Some(result) = review_profile(scope, args, &old, ("", about), action == "profile_about_save")? {
                return Ok(result);
            }
            // Match ProfileAction::Save. No fields other than this user's
            // public About text can reach the profile capability here.
            let command = self
                .world
                .save_profile(id, aurora_llsd::llsd_map! {"sl_about_text"=>about.to_owned()});
            self.send(command);
            return Ok(json!({"requested":true}));
        }
        let editing_pick = matches!(action, "profile_pick_review" | "profile_pick_save");
        if editing_pick || matches!(action, "profile_pick" | "profile_pick_check") {
            // ui/profile/aurora/tabs::pick_view. Restrict this remote read to
            // one advertised pick. Never request the asset or use a parcel,
            // resident, snapshot or arbitrary client UUID as a lookup key.
            if blocked || w.rlva.has("showloc") {
                return Err(STALE);
            }
            let profile = w.profiles.get(&id).filter(|p| p.id == id).ok_or(STALE)?;
            let handle = args["changes"]["pick"].as_str().ok_or(STALE)?;
            let mut rows = profile
                .picks
                .iter()
                .take(20)
                .filter(|(key, _)| !key.is_nil() && scope.token("pick", (id, *key)) == handle);
            let pick = rows.next().ok_or(STALE)?.0;
            if rows.next().is_some() {
                return Err(STALE);
            }
            // Never carry an old picture or parcel into a text-only save.
            // Profile refresh and optimistic local updates also invalidate
            // this timestamp. Polls never send another grid request.
            let recent = w.profiles.own_pick_read_at(id, pick).is_some_and(|at| at.elapsed().as_secs() < 300);
            let Some(info) = w.profiles.picks.get(&pick).filter(|_| !editable || recent) else {
                if editing_pick {
                    return Err(STALE);
                }
                // One request per selection. Timer polls only inspect the
                // viewer's cache, avoiding duplicate grid requests.
                if action == "profile_pick" {
                    self.send(NetCommand::PickInfoRequest { creator: id, pick });
                }
                return Ok(json!({"pending":true}));
            };
            if info.creator != id || info.id != pick {
                return Err(STALE);
            }
            let revision = if editable && profile.picks.iter().any(|(key, name)| *key == pick && *name == info.name) {
                pick_revision(scope, info)
            } else {
                None
            };
            if editing_pick {
                use crate::ui::profile::{PICK_DESC_MAX_BYTES, PICK_NAME_MAX_BYTES};
                if args["target"].as_str() != Some("") {
                    return Err(STALE);
                }
                let old = revision.ok_or(STALE)?;
                let name = args["changes"]["name"].as_str().ok_or(STALE)?;
                let desc = args["changes"]["description"].as_str().ok_or(STALE)?;
                if name.trim().is_empty()
                    || name.contains('\n')
                    || name.chars().count() > 63
                    || !editable_text(name, PICK_NAME_MAX_BYTES)
                    || !editable_text(desc, PICK_DESC_MAX_BYTES)
                    || (info.name == name && info.desc == desc)
                {
                    return Err("Use a valid pick name and plain description within the limits.");
                }
                if let Some(result) = review_profile(scope, args, &old, (name, desc), action == "profile_pick_save")? {
                    return Ok(result);
                }
                // Content only, just like Window::save_pick. Carry the
                // native confirmed parcel and existing picture unchanged.
                let mut update = info.clone();
                update.name = name.to_owned();
                update.desc = desc.to_owned();
                let command = NetCommand::PickUpdate(Box::new(update));
                if !w.rlva_allows_command(&command, Uuid::nil()) {
                    return Err(STALE);
                }
                self.world.profile_command(&command);
                self.send(command);
                return Ok(json!({"requested":true}));
            }
            let g = info.pos_global;
            let location =
                (g.is_finite() && g != glam::DVec3::ZERO && (0.0..16777216.0).contains(&g.x) && (0.0..16777216.0).contains(&g.y))
                    .then(|| super::host_places::location(&w.map, g, &info.sim_name))
                    .filter(|p| {
                        p["region"]
                            .as_str()
                            .is_some_and(|s| !s.trim().is_empty() && super::host_messages::text(s, 160) == s)
                    });
            return Ok(
                json!({"name":label(&info.name),"description":super::host_messages::text(&info.desc,4096),
                "location":location,"map":!w.rlva.has("showworldmap"),"revision":revision}),
            );
        }
        match action {
            "profile_refresh" => self.world.profiles.refresh(id),
            "profile" => self.world.want_profile(id),
            "request_tp" if request(w, blocked) => {
                let message = contact_text(args, 1023)?;
                // ui/contacts.rs::Dialog::TeleportRequest keeps the message
                // optional and sends no location or local conversation data.
                self.send(NetCommand::SendImDialog {
                    to: id,
                    dialog: contacts::IM_TELEPORT_REQUEST,
                    id: Uuid::nil(),
                    message,
                    bucket: Vec::new(),
                });
            }
            "offer_tp" if offer(w, blocked) && args["changes"]["place"] == place => {
                let text = contact_text(args, contacts::LURE_MESSAGE_MAX)?;
                let cmd = self.world.offer_teleport(vec![id], &text);
                self.send(cmd);
            }
            "offer_friend" if contact(w, blocked) && friend.is_none() => {
                let text = contact_text(args, 1023)?;
                let folder = self.world.calling_card_folder();
                self.send(contacts::friendship_offer(id, text, folder));
                self.world.friendship_offer_sent(id);
            }
            "end_friend" if !own && friend.is_some() => {
                confirmed(args)?;
                self.world.social.end_friendship(&id);
                self.send(NetCommand::TerminateFriendship(id));
            }
            "zoom" if nearby.as_ref().is_some_and(|r| r.loaded) => self.on_ctx_action(CtxAction::ZoomAvatar(id)),
            "online" | "map" if !own => {
                confirmed(args)?;
                let current = friend.ok_or(STALE)?.rights_given;
                let bit = if action == "online" {
                    rights::ONLINE_STATUS
                } else {
                    rights::MAP_LOCATION
                };
                // Native dependencies (map requires online), never grant edit
                // permission or silently overwrite a concurrently changed row.
                let next = contacts::rights_after(current, bit, enabled(args)?);
                if next != current {
                    self.on_ctx_action(CtxAction::GrantRights { friend: id, rights: next });
                }
            }
            "block" if allow_block => {
                confirmed(args)?;
                let on = enabled(args)?;
                if on != blocked {
                    self.toggle_block_resident(id);
                    if self.world.is_avatar_blocked(&id) != on {
                        return Err("The block list could not be updated.");
                    }
                }
            }
            _ => return Err(STALE),
        }

        let w = &self.world;
        let profile = w.profiles.get(&id);
        let friend = w.social.friends.get(&id);
        let blocked = w.is_avatar_blocked(&id);
        let seen = presence::of(w, &id);
        // ui/profile/aurora.rs::status_of, including hidden online status.
        let status = if own {
            Status::Online
        } else if seen != Status::Unknown {
            seen
        } else {
            match profiles::online_status(
                profile,
                false,
                friend.map(|f| (f.online, f.rights_has & rights::ONLINE_STATUS != 0)),
            ) {
                profiles::Online::Yes => Status::Online,
                profiles::Online::No => Status::Offline,
                profiles::Online::Unknown => Status::Unknown,
            }
        };
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64();
        let detail = profile.map(|p| {
            json!({
                "about":plain(&p.sl_about,4096),
                "revision":if editable && !w.profiles.awaiting(&id) {about_revision(scope,p)}else{None},
                "born":if !own && p.hide_age!=Some(true) {profiles::birth_text(p,false,now)} else {None},
                "visibility":(editable && !w.profiles.awaiting(&id)).then(||{
                    let (revision,full)=visibility(scope,p,now);
                    json!({"revision":revision,"search":p.allow_publish(),"full":full})
                }),
                "groups":p.groups.iter().take(100).map(|g|json!({
                    "name":label(&g.name),
                    "group":(!g.id.is_nil() && w.groups.is_member(&g.id)).then(||scope.token("group",g.id))
                })).collect::<Vec<_>>(),
                "picks":p.picks.iter().take(20).map(|(key,name)|json!({
                    "name":label(name),
                    "pick":(!blocked && !w.rlva.has("showloc") && !key.is_nil() && p.id==id).then(||scope.token("pick",(id,*key)))
                })).collect::<Vec<_>>()
            })
        });
        Ok(json!({
            "handle":scope.token("resident",(id,blocked,friend.map(|f|f.rights_given))),
            "own":own, "pending":w.profiles.awaiting(&id), "detail":detail,
            "friend_offer":contact(w,blocked) && friend.is_none(),
            "request":request(w,blocked),
            "offer":offer(w,blocked).then(||json!({"place":place,"region":label(&w.region_name()),"limit":contacts::LURE_MESSAGE_MAX})),
            "name":w.person_name_in(names,&id).as_deref().map(label),
            "username":w.social.avatar_names.get_in(names,&id).map(|n|label(&n.username)),
            "status":status.label(),
            "nearby":nearby.map(|r|json!({"loaded":r.loaded,"typing":r.typing,"sitting":r.sitting})),
            "friend":friend.map(friend_access),
            "blocked":blocked, "allow_block":allow_block
        }))
    }

    // Mirrors ui/group_profile/{view,home,members,notices}. Read-only group
    // data belongs to the selected current membership. Never expose raw group,
    // role, notice or attachment IDs. Opening a notice is an explicit action
    // since the viewer records it as read, including in a remote session.
    fn hosted_group_profile(&mut self, scope: &Scope, action: &str, args: &Value) -> Reply {
        use super::host_messages::text;
        use aurora_net::groups::{LastSeen, powers};
        let target = args["target"].as_str().ok_or(STALE)?;
        let mut groups = self
            .world
            .groups
            .groups
            .iter()
            .filter(|g| !g.id.is_nil() && scope.token("group", g.id) == target);
        let group = groups.next().ok_or(STALE)?;
        if groups.next().is_some() {
            return Err(STALE);
        }
        let id = group.id;
        let name = label(&group.name);
        let can_read = group.powers & powers::NOTICES_RECEIVE != 0;
        let can_chat = group.powers & powers::SESSION_JOIN != 0;
        let member_flags = (group.accept_notices, group.list_in_profile);
        let notice = args["changes"]["notice"].as_str();
        if notice.is_some() && !can_read {
            return Err(STALE);
        }
        if action == "group_open" || action == "group_refresh" {
            if notice.is_some() {
                return Err(STALE);
            }
            self.send(NetCommand::GroupProfileRequest(id));
            if action == "group_refresh" {
                self.world.group_data.refresh(id, can_read);
            } else {
                self.world.group_data.open(id, can_read);
            }
        }
        let w = &mut self.world;
        if action == "group_profile_title" {
            confirmed(args)?;
            if notice.is_some() || !w.rlva_can_change_group() {
                return Err(STALE);
            }
            let selected = args["changes"]["role"].as_str().ok_or(STALE)?;
            let details = w.group_data.get(&id).ok_or(STALE)?;
            let last = details.selected_title().map(|t| t.role);
            let mut choices = details
                .titles
                .iter()
                .filter(|t| !t.selected && !t.title.is_empty() && scope.token("profile-title", (id, t.role, &t.title, last)) == selected);
            let role = choices.next().ok_or(STALE)?.role;
            if choices.next().is_some() {
                return Err(STALE);
            }
            // ui/group_profile/home::me updates only this membership's
            // title. Unlike Group Titles it does not activate the group.
            w.group_data.set_title(id, role);
        }
        let chosen = if let Some(handle) = notice {
            let mut matches = w
                .group_data
                .get(&id)
                .and_then(|d| d.notices.as_ref())
                .into_iter()
                .flatten()
                .filter(|n| !n.id.is_nil() && scope.token("notice", (id, n.id)) == handle);
            let selected = matches.next().ok_or(STALE)?.id;
            if matches.next().is_some() {
                return Err(STALE);
            }
            Some(selected)
        } else {
            None
        };
        if action == "group_notice" {
            w.group_data.open_notice(id, chosen.ok_or(STALE)?);
        }
        let d = w.group_data.get(&id).ok_or(STALE)?;
        let p = w.search.groups.get(&id);
        let title = d
            .selected_title()
            .map(|t| t.title.as_str())
            .or_else(|| p.map(|p| p.member_title.as_str()))
            .map(label);
        let roles = d
            .roles_of(&w.agent_id)
            .into_iter()
            .map(|r| json!({"name":label(&r.name),"title":label(&r.title),"description":text(&r.description,512)}))
            .take(16)
            .collect::<Vec<_>>();
        let notices = if can_read {
            let mut summaries = d.notices.iter().flatten().filter(|n| !n.id.is_nil()).collect::<Vec<_>>();
            summaries.sort_unstable_by_key(|n| (std::cmp::Reverse(n.timestamp), n.id));
            Some(summaries.into_iter().take(100).map(|n|json!({
                "id":scope.token("notice",(id,n.id)), "from":text(&n.from,160), "time":n.timestamp, "subject":text(&n.subject,256),
                "read":w.group_data.is_read(&id,&n.id),"attachment":n.has_attachment
            })).collect::<Vec<_>>())
        } else {
            None
        };
        let opened = chosen
            .and_then(|notice| d.sent_notice(notice).or_else(|| d.notice.as_ref().filter(|n| n.id == notice)))
            .map(|n| {
                json!({
                    "id":scope.token("notice",(id,n.id)), "from":text(&n.from_name,160), "time":n.timestamp, "subject":text(&n.subject,256),
                    "body":text(&n.message,4096),"attachment":n.attachment.as_ref().map(|(s,_)|text(s,160))
                })
            });
        const PAGE: usize = 48;
        let offset = args["offset"].as_u64().unwrap_or_default() as usize;
        use crate::ui::group_profile::hosted as native;
        let view = native::View::of(w, id);
        let manage = native::manages(&view);
        let today = native::today();
        let mut available = d.roles.values().collect::<Vec<_>>();
        available.sort_by_cached_key(|r| (!r.id.is_nil(), crate::natural_order::key(&native::role_name(&r.name))));
        let role_filter = |role| scope.token("role-filter", (id, role));
        let filters = available
            .iter()
            .map(|r| json!({"id":role_filter(r.id),"name":label(&native::role_name(&r.name))}))
            .collect::<Vec<_>>();
        let filter = args["filter"].as_str().unwrap_or("all");
        let role = match filter {
            "all" | "online" => None,
            key => {
                let mut matches = available.iter().filter(|r| role_filter(r.id) == key);
                let found = matches.next().ok_or(STALE)?.id;
                if matches.next().is_some() {
                    return Err(STALE);
                }
                Some(found)
            }
        };
        let query = args["query"].as_str().unwrap_or_default().trim().to_lowercase();
        if query.len() > 512 {
            return Err(STALE);
        }
        let sort = args["changes"]["sort"].as_str().unwrap_or("status");
        let reverse = args["changes"]["reverse"] == true;
        let by_name = matches!(sort, "name" | "title");
        let mut unknown = 0;
        // Match ui/group_profile/members::rows over the entire available
        // roster. A query uses the native cache, never a burst of lookups.
        let mut members = d
            .members
            .values()
            .filter(|m| {
                !m.id.is_nil()
                    && (filter != "online" || m.last_seen == LastSeen::Online)
                    && role.is_none_or(|r| d.member_roles.get(&m.id).is_some_and(|roles| roles.contains(&r)))
                    && w.rlva_shows_name(NameScope::Roster, m.id)
            })
            .filter_map(|m| {
                let name = if by_name || !query.is_empty() {
                    w.person_name_in(NameScope::Roster, &m.id)
                } else {
                    None
                };
                if !query.is_empty() && name.is_none() {
                    unknown += 1;
                }
                (query.is_empty()
                    || name.as_deref().is_some_and(|s| label(s).to_lowercase().contains(&query))
                    || label(&m.title).to_lowercase().contains(&query))
                .then_some((m, name))
            })
            .collect::<Vec<_>>();
        let total = members.len();
        let offset = offset.min(total.saturating_sub(1) / PAGE * PAGE);
        // Partial ordering keeps the default status view linear even for
        // large groups. Only the visible page can request uncached names.
        type Entry<'a> = (&'a aurora_net::groups::GroupMember, Option<String>);
        let rank = |(a, an): &Entry<'_>, (b, bn): &Entry<'_>| {
            let order = match sort {
                "name" => std::cmp::Ordering::Equal,
                "title" => crate::natural_order::cmp(&a.title, &b.title),
                "donation" if manage => b.contribution.cmp(&a.contribution),
                _ => b.last_seen.rank().cmp(&a.last_seen.rank()),
            }
            .then_with(|| match (an, bn) {
                (Some(x), Some(y)) => crate::natural_order::cmp(x, y),
                _ => an.is_none().cmp(&bn.is_none()),
            })
            .then(a.id.cmp(&b.id));
            if reverse { order.reverse() } else { order }
        };
        if members.len() > offset + PAGE {
            members.select_nth_unstable_by(offset + PAGE, rank);
            members.truncate(offset + PAGE);
        }
        if offset > 0 {
            members.select_nth_unstable_by(offset, rank);
        }
        members[offset..].sort_unstable_by(rank);
        let mut missing = Vec::new();
        let rows = members[offset..]
            .iter()
            .map(|(m, cached)| {
                let name = cached.clone().or_else(|| w.person_name_in(NameScope::Roster, &m.id));
                if name.is_none() {
                    missing.push(m.id);
                }
                let status = label(&native::status_text(&m.last_seen, today));
                let chip = match native::chip_of(&view, m) {
                    native::Chip::Owner => Some("Owner"),
                    native::Chip::Officer => Some("Officer"),
                    native::Chip::Plain => None,
                };
                let roles = manage.then(|| {
                    d.roles_of(&m.id)
                        .iter()
                        .map(|r| label(&native::role_name(&r.name)))
                        .collect::<Vec<_>>()
                });
                let known =
                    w.social.friends.get(&m.id).is_some() || w.social.has_session(&m.id) || w.recent.list().iter().any(|r| r.id == m.id);
                json!({"name":name.as_deref().map(label),"status":status,"title":text(&m.title,160),
                "badge":chip,"roles":roles,"donation":manage.then_some(m.contribution),
                "resident":known.then(||m.id.to_string())})
            })
            .collect::<Vec<_>>();
        let pending = p.is_none()
            || !d.members_complete
            || !d.roles_complete
            || !d.role_members_complete
            || !missing.is_empty()
            || can_read && d.notices.is_none()
            || chosen.is_some() && opened.is_none();
        let response = json!({"id":target,"name":name,"title":title,"active":w.groups.active==id,
            "membership":{"name":name,"notices":member_flags.0,"visible":member_flags.1,
              "chat":w.mutes.is_loaded_from_server().then(||!w.mutes.group_chat_muted(&id)),
              "can_title":w.rlva_can_change_group(),
              "titles":d.titles.iter().filter(|t|!t.title.is_empty()).map(|t|json!({
                "id":scope.token("profile-title",(id,t.role,&t.title,d.selected_title().map(|t|t.role))),
                "title":label(&t.title),"selected":t.selected
              })).collect::<Vec<_>>()
            },
            "can_chat":can_chat&&w.mutes.is_loaded_from_server()&&!w.mutes.group_chat_muted(&id),
            "profile":p.map(|p|json!({"charter":text(&p.charter,4096),"open":p.open_enrollment,"fee":p.membership_fee,
                "moderate":p.mature_publish})),
            "roles":roles,"members":w.group_member_count(id),"online":d.members_complete.then(||d.online().count()),
            "notices":notices,"unread":can_read.then(||w.group_data.unread(&id)),"notice":opened,
            "rows":rows,"total":total,"offset":offset,"pending":pending,
            "filters":filters,"manage":manage,"unknown":unknown});
        for person in missing {
            w.social.want_name(person);
        }
        Ok(response)
    }

    fn hosted_groups(&mut self, scope: &Scope, action: &str, args: &Value) -> Reply {
        let w = &self.world;
        if !matches!(action, "groups" | "groups_refresh") {
            let target = args["target"].as_str().ok_or(STALE)?;
            let mut matches = w
                .groups
                .groups
                .iter()
                .filter(|g| !g.id.is_nil() && scope.token("group", g.id) == target);
            let g = matches.next().ok_or(STALE)?;
            if matches.next().is_some() {
                return Err(STALE);
            }
            let id = g.id;
            match action {
                "notices" => self.world.groups.set_accept_notices(id, enabled(args)?),
                "group_chat" if w.mutes.is_loaded_from_server() => {
                    confirmed(args)?;
                    let chat = enabled(args)?;
                    if chat == w.mutes.group_chat_muted(&id) {
                        self.world.set_group_chat_blocked(id, !chat);
                    }
                    if chat == self.world.mutes.group_chat_muted(&id) {
                        return Err("Could not change group chat setting.");
                    }
                }
                "visible" => {
                    confirmed(args)?;
                    self.world.groups.set_list_in_profile(id, enabled(args)?);
                }
                "favorite" => {
                    if w.groups.favorites.contains(&id) != enabled(args)? {
                        self.world.groups.toggle_favorite(id);
                    }
                }
                "activate" if w.rlva_can_change_group() => self.on_ctx_action(CtxAction::ActivateGroup(id)),
                "deactivate" if w.groups.active == id && w.rlva_can_change_group() => {
                    self.on_ctx_action(CtxAction::ActivateGroup(Uuid::nil()))
                }
                "title" if w.rlva_can_change_group() => {
                    // Same sequence as app/group_titles.rs::on_group_titles_action.
                    // Roles must come from this membership's returned titles.
                    let chosen = args["changes"]["role"].as_str().ok_or(STALE)?;
                    let mut matches = w
                        .region_titles
                        .titles
                        .get(&id)
                        .into_iter()
                        .flatten()
                        .filter(|t| scope.token("role", (id, t.role)) == chosen);
                    let role = matches.next().ok_or(STALE)?.role;
                    if matches.next().is_some() {
                        return Err(STALE);
                    }
                    self.send(NetCommand::GroupTitleUpdate { group: id, role });
                    if self.world.groups.active != id {
                        self.send(NetCommand::ActivateGroup(id));
                    }
                    self.world.region_titles.refresh_titles([id]);
                }
                _ => return Err(STALE),
            }
        }
        let w = &mut self.world;
        let ids = w.groups.groups.iter().map(|g| g.id);
        if action == "groups_refresh" {
            w.region_titles.refresh_titles(ids)
        } else {
            w.region_titles.request_titles(ids)
        }
        let mut pending = false;
        let groups = w
            .groups
            .groups
            .iter()
            .filter(|g| !g.id.is_nil())
            .map(|g| {
                let titles = w.region_titles.titles.get(&g.id);
                pending |= titles.is_none();
                let roles = titles
                    .into_iter()
                    .flatten()
                    .map(|t| {
                        json!({
                            "id":scope.token("role",(g.id,t.role)),"title":label(&t.title),"selected":t.selected
                        })
                    })
                    .collect::<Vec<_>>();
                json!({"id":scope.token("group",g.id),"name":label(&g.name),"active":w.groups.active==g.id,
                "favorite":w.groups.favorites.contains(&g.id),"notices":g.accept_notices,"visible":g.list_in_profile,
                "can_chat":g.powers&GP_SESSION_JOIN!=0,"chat":w.mutes.is_loaded_from_server().then(||!w.mutes.group_chat_muted(&g.id)),
                "roles":roles})
            })
            .collect::<Vec<_>>();
        Ok(json!({"rows":groups,"pending":pending,"can_activate":w.rlva_can_change_group(),"title":label(&w.groups.active_title)}))
    }

    fn hosted_blocked(&mut self, scope: &Scope, action: &str, args: &Value) -> Reply {
        const PAGE: usize = 60;
        let query = args["query"].as_str().unwrap_or_default();
        let offset = args["offset"].as_u64().unwrap_or_default();
        if query.len() > 512 || offset > 100_000 {
            return Err("Invalid filter or page.");
        }
        let query = query.trim().to_lowercase();
        let writable = self.world.mutes.is_loaded_from_server();
        let token = |m: &mutes::Mute| scope.token("blocked", (m.id, &m.name, m.flags));
        if action != "blocked" {
            if !writable {
                return Err("Wait for the server block list.");
            }
            confirmed(args)?;
            match action {
                "unblock" => {
                    let target = args["target"].as_str().ok_or(STALE)?;
                    let mut matches = self.world.blocked_entries().into_iter().filter(|m| token(m) == target);
                    let m = matches.next().ok_or(STALE)?;
                    if matches.next().is_some() {
                        return Err(STALE);
                    }
                    self.world.unblock_row(m.id, &m.name);
                    self.clear_local_blocks(m.id);
                }
                "block_name" => {
                    if args["target"] != scope.token("block_name", self.world.agent_id) {
                        return Err(STALE);
                    }
                    let name = args["changes"]["name"].as_str().unwrap_or_default().trim();
                    if name.is_empty() || name.len() > 254 || name.chars().any(char::is_control) || plain(name, 254) != name {
                        return Err("Enter an exact object name.");
                    }
                    self.world
                        .block(Uuid::nil(), name, MuteType::ByName)
                        .map_err(|_| "Could not block that name.")?;
                }
                _ => return Err(STALE),
            }
        }
        let mut list = self.world.blocked_entries();
        list.retain(|m| query.is_empty() || plain(&m.name, 254).to_lowercase().contains(&query));
        list.sort_by_cached_key(|m| m.name.to_lowercase());
        let total = list.len();
        let offset = (offset as usize).min(total.saturating_sub(1) / PAGE * PAGE);
        let rows = list
            .iter()
            .skip(offset)
            .take(PAGE)
            .map(|m| {
                json!({
                    "id":token(m),"name":plain(&m.name,254),"kind":m.kind.label(),
                    "local":partial_blocks::local_only(m),
                    "text":m.flags&flag::TEXT_CHAT==0,"voice":m.flags&flag::VOICE_CHAT==0,
                    "particles":m.flags&flag::PARTICLES==0,"sounds":m.flags&flag::OBJECT_SOUNDS==0
                })
            })
            .collect::<Vec<_>>();
        Ok(
            json!({"rows":rows,"handle":scope.token("block_name",self.world.agent_id),"writable":writable,
            "pending":matches!(self.world.mutes.state,LoadState::Initial|LoadState::Requested(_)),
            "offset":offset,"total":total}),
        )
    }
}

use crate::world::{
    World,
    chat_log::{
        Entry,
        transcript::{PAGE as HISTORY_PAGE, Reply as FileReply, Transcript},
    },
};

#[derive(Default)]
pub(super) struct HostedHistory {
    direct: History,
    nearby: History,
    group: History,
}

#[derive(Default)]
struct History {
    owner: Option<(Uuid, Uuid)>,
    ticket: String,
    file: Option<Transcript>,
    pages: Option<usize>,
    loaded: Option<usize>,
    pending: Option<usize>,
    entries: Vec<Entry>,
}

impl App {
    fn group_history(&mut self, scope: &Scope, action: &str, args: &Value) -> Reply {
        let target = args["target"].as_str().ok_or(STALE)?;
        let w = &self.world;
        let mut groups = w
            .groups
            .groups
            .iter()
            .filter(|g| !g.id.is_nil() && scope.token("group", g.id) == target);
        let group = groups.next().ok_or(STALE)?;
        if groups.next().is_some()
            || group.powers & GP_SESSION_JOIN == 0
            || w.mutes.group_chat_muted(&group.id)
            || group.name.trim().is_empty()
        {
            return Err(STALE);
        }
        let id = group.id;
        self.contact_history(scope, id, action.strip_prefix("group_").ok_or(STALE)?, args)
    }

    // Resolve the source exactly as app/conversation_log.rs does. Nearby,
    // direct and group histories have independent native reader slots.
    // Only the nearby route may supply nil, never a client-selected peer.
    fn contact_history(&mut self, scope: &Scope, id: Uuid, action: &str, args: &Value) -> Reply {
        let w = &mut self.world;
        let nearby = id.is_nil();
        let peer = w.private_peer(id);
        let group = !nearby && peer.is_none();
        if !w
            .login
            .as_ref()
            .is_some_and(|login| login.agent_id == w.agent_id && login.session_id == scope.0)
            || !w.mutes.is_loaded_from_server()
            || w.rlva.has("shownames")
            || w.rlva.has("showloc")
            || (nearby && (w.rlva.has("recvchat") || w.rlva.has("recvemote")))
            || (!nearby && !w.rlva_allows_im("recvim", id))
            || (peer.is_some() && w.is_avatar_blocked(&id))
        {
            return Err(STALE);
        }
        let h = if nearby {
            &mut self.hosted_history.nearby
        } else if group {
            &mut self.hosted_history.group
        } else {
            &mut self.hosted_history.direct
        };
        let (_, source) = w.transcript_of((!nearby).then_some(id));
        if group {
            let current = w.groups.group(&id).ok_or(STALE)?;
            if let Some(source) = source.as_ref()
                && source.stem() != Some(crate::world::chat_log::names::group(&current.name).as_str())
            {
                return Err(STALE);
            }
        }
        if action == "history" {
            *h = History {
                owner: Some((scope.0, id)),
                ticket: scope.token("history", (id, Uuid::new_v4())),
                ..Default::default()
            };
            if peer.is_none() || !w.open_direct_preview(id, source.as_ref().and_then(|s| s.stem())) {
                h.file = source.and_then(Transcript::open_source);
                if h.file.is_none() {
                    h.pages = Some(0);
                }
            }
        } else if h.owner != Some((scope.0, id))
            || args["changes"]["ticket"] != h.ticket
            || h.file.as_ref().is_some_and(|file| Some(file.source()) != source.as_ref())
        {
            return Err(STALE);
        }
        if action == "history_close" {
            *h = History::default();
            return Ok(json!({}));
        }
        if let Some(file) = &h.file {
            while let Ok(reply) = file.replies.try_recv() {
                match reply {
                    FileReply::Indexed(index) => h.pages = Some(index.map_or(0, |i| i.pages)),
                    FileReply::Page { page, entries } => {
                        h.loaded = Some(page);
                        h.entries = entries;
                        h.pending = None;
                    }
                    _ => {}
                }
            }
        } else if h.pages.is_none()
            && let Some(rows) = w.chat_service.take_preview(id)
        {
            h.entries = World::service_entries(&rows, w.agent_id, id);
            h.pages = Some(h.entries.len().div_ceil(HISTORY_PAGE));
        }
        let Some(pages) = h.pages else {
            return Ok(json!({"ticket":h.ticket,"pending":true,"progress":h.file.as_ref().map(Transcript::progress)}));
        };
        let page = (args["offset"].as_u64().unwrap_or(u64::MAX) as usize).min(pages.saturating_sub(1));
        let entries = if let Some(file) = &h.file {
            if pages > 0 && h.loaded != Some(page) {
                if h.pending.is_none() {
                    file.page(page);
                    h.pending = Some(page);
                }
                return Ok(json!({"ticket":h.ticket,"pending":true}));
            }
            h.entries.clone()
        } else {
            h.entries.iter().skip(page * HISTORY_PAGE).take(HISTORY_PAGE).cloned().collect()
        };
        let rows = w
            .history_lines(entries, nearby, false, peer)
            .into_iter()
            .filter(|l| {
                !l.blocked
                    && l.speaker != crate::world::Speaker::Hidden
                    && !w.mutes.text_muted(&l.source, &l.from)
                    && (l.source.is_nil()
                        || (!w.is_avatar_blocked(&l.source)
                            && w.rlva_shows_name(if nearby { NameScope::World } else { NameScope::Roster }, l.source)))
            })
            .map(|l| {
                json!({
                    "time":l.time.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs(),
                    "from":super::host_messages::text(&l.from,160),"own":l.kind.is_own(),"text":super::host_messages::text(&l.text,2048)
                })
            })
            .collect::<Vec<_>>();
        Ok(json!({"ticket":h.ticket,"rows":rows,"page":page,"pages":pages}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosted_contact_offers_check_confirmation_text_and_unicode_limits() {
        let message = |text: &str| json!({"changes":{"confirmed":true,"text":text}});
        assert!(contact_text(&json!({"changes":{"text":"Hi"}}), 2).is_err());
        assert!(contact_text(&message(""), 2).is_err());
        assert!(contact_text(&json!({"action":"request_tp","changes":{"confirmed":true,"text":""}}), 1023).is_ok());
        assert!(contact_text(&json!({"action":"request_tp","changes":{"text":""}}), 1023).is_err());
        assert!(contact_text(&message("x\n"), 2).is_err());
        assert!(contact_text(&message("日本"), 2).is_ok());
        assert!(contact_text(&message("日本語"), 2).is_err());
        assert!(contact_text(&message(&"語".repeat(342)), 1023).is_err());
    }

    #[test]
    fn social_selectors_are_scoped_by_session_kind_and_row_state() {
        let a = Scope(Uuid::from_u128(1));
        let b = Scope(Uuid::from_u128(2));
        let id = Uuid::from_u128(3);
        assert_ne!(a.token("group", id), b.token("group", id));
        assert_ne!(a.token("group", id), a.token("role", id));
        assert_ne!(a.token("pick", (a.0, id)), a.token("pick", (b.0, id)));
        assert_ne!(a.token("resident", (id, false)), a.token("resident", (id, true)));
        assert_ne!(a.token("blocked", (Uuid::nil(), "A")), a.token("blocked", (Uuid::nil(), "B")));
    }

    #[test]
    fn hosted_profile_visibility_restricts_the_age_switch() {
        let login = Scope(Uuid::from_u128(1));
        let mut p = aurora_net::AvatarProfile {
            born: Some(1.0),
            hide_age: Some(true),
            ..Default::default()
        };
        let cutoff = 1.0 + 365.0 * 86_400.0;
        assert_eq!(visibility(&login, &p, cutoff).1, None);
        let (old, full) = visibility(&login, &p, cutoff + 1.0);
        assert_eq!(full, Some(false));
        p.hide_age = Some(false);
        assert_ne!(visibility(&login, &p, cutoff + 1.0).0, old);
        assert_eq!(visibility(&login, &p, cutoff + 1.0).1, Some(true));
        p.hide_age = None;
        assert_eq!(visibility(&login, &p, cutoff + 1.0).1, None);
        p.hide_age = Some(false);
        p.born = None;
        assert_eq!(visibility(&login, &p, cutoff + 1.0).1, None);
    }

    #[test]
    fn hosted_profile_review_binds_original_text_proposed_text_and_login() {
        let login = Scope(Uuid::from_u128(1));
        let next = Scope(Uuid::from_u128(2));
        let mut args = json!({"changes":{"revision":"old"}});
        let proposed = ("Title", "Description");
        let preview = review_profile(&login, &args, "old", proposed, false).unwrap().unwrap();
        args["changes"]["review"] = preview["review"].clone();
        assert!(review_profile(&login, &args, "old", proposed, true).is_err());
        args["changes"]["confirmed"] = Value::Bool(true);
        assert!(review_profile(&next, &args, "old", proposed, true).is_err());
        assert!(review_profile(&login, &args, "other", proposed, true).is_err());
        assert!(review_profile(&login, &args, "old", ("Title", "Different"), true).is_err());
        assert!(review_profile(&login, &args, "old", proposed, true).unwrap().is_none());
    }

    #[test]
    fn hosted_profile_prevents_truncation_and_pick_metadata_loss() {
        assert!(editable_text("éé", 4));
        assert!(!editable_text("éé", 3));
        assert!(!editable_text("https://example.invalid", 128));
        assert!(!editable_text(&Uuid::nil().to_string(), 128));
        let login = Scope(Uuid::from_u128(4));
        let mut pick = aurora_net::PickInfo {
            id: Uuid::from_u128(1),
            creator: Uuid::from_u128(2),
            parcel: Uuid::from_u128(3),
            enabled: true,
            name: "Home".into(),
            pos_global: glam::DVec3::ONE,
            ..Default::default()
        };
        let first = pick_revision(&login, &pick).unwrap();
        pick.snapshot = Uuid::from_u128(5);
        assert_ne!(pick_revision(&login, &pick).unwrap(), first);
        pick.sort_order = 1;
        assert!(pick_revision(&login, &pick).is_none());
        pick.sort_order = 0;
        pick.enabled = false;
        assert!(pick_revision(&login, &pick).is_none());
        pick.enabled = true;
        pick.parcel = Uuid::nil();
        assert!(pick_revision(&login, &pick).is_none());
    }

    #[test]
    fn hosted_profile_filters_asset_ids_and_requires_explicit_confirmation() {
        let id = Uuid::from_u128(23);
        assert_eq!(plain(&format!("{}!\n{}", id, id.simple()), 20), "…!\n…");
        assert!(confirmed(&json!({"changes":{"confirmed":"true"}})).is_err());
        assert!(confirmed(&json!({"changes":{"confirmed":true}})).is_ok());
    }
}
