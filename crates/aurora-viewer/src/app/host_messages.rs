//! Session-scoped web view of the native notification queue and group IM.
//! A browser answers one current card, never a caller-supplied channel,
//! object, sender or arbitrary permission mask. Network records stay here.
use super::{
    App,
    host_social::{Scope, plain},
};
use crate::world::{
    ChatKind, Origin, Speaker,
    notifications::{self, Data, Notification, Response},
};
use aurora_net::NetCommand;
use serde_json::{Value, json};
use std::{
    sync::LazyLock,
    time::{SystemTime, UNIX_EPOCH},
};

type Reply = Result<Value, &'static str>;
const STALE: &str = "This request is no longer available.";
const PAGE: usize = 30;

// Resident text and labels can contain embedded UUIDs or capability URLs.
// Never create links from them or return them as markup.
pub(super) fn text(s: &str, n: usize) -> String {
    static LINK: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?i)(?:https?|secondlife|hop)://[^\s]+").expect("constant link pattern"));
    plain(&LINK.replace_all(s, "…"), n)
}
fn time(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}
fn handle(scope: &Scope, n: &Notification) -> String {
    scope.token("prompt", (n.id, n.time, &n.title, &n.body))
}

// Deliberately narrower than desktop. Refuse grants involving money, land,
// ownership, estate administration, joining Experiences or unknown bits.
// Regular avatar control permissions still require an explicit second step.
fn can_grant(questions: i32) -> bool {
    const AVATAR: i32 = 0x4 | 0x8 | 0x10 | 0x20 | 0x400 | 0x800 | 0x1000 | 0x8000 | 0x20000 | 0x40000;
    questions != 0 && questions & !AVATAR == 0
}

fn kind(n: &Notification) -> Option<&'static str> {
    Some(match &n.data {
        Data::Dialog { .. } => "dialog",
        Data::TextBox { .. } => "text",
        Data::Permissions { .. } => "permission",
        Data::Friend { .. } => "friend",
        Data::CallingCard { .. } => "card",
        Data::Inventory { .. } => "inventory",
        Data::Group { .. } => "invitation",
        Data::GroupNotice { .. } if n.offered_attachment().is_some() => "attachment",
        Data::GroupNotice { .. } => "notice",
        Data::Lure { .. } => "teleport",
        Data::TeleportRequest { .. } => "request",
        Data::Delivery { .. } | Data::RegionMessage { .. } | Data::None => "info",
        // Desktop-only actions, outgoing URLs and private conversations
        // do not become remotely actionable or count towards the badge.
        _ => return None,
    })
}

fn prompt(n: &Notification) -> bool {
    matches!(n.data, Data::Dialog { .. } | Data::TextBox { .. } | Data::Permissions { .. })
}

// History on the web is intentionally narrower than To do. No contact
// targets, restore handles, URL actions, saved dialogs or IM content. Filter
// the display copy before matching so a search cannot probe hidden text.
fn history_row(entry: &crate::world::notification_history::Entry, query: &str) -> Option<(String, String)> {
    use crate::world::notification_history::Look;
    if !matches!(
        entry.look,
        Look::Friendship | Look::Teleport | Look::Inventory | Look::Group | Look::Permissions
    ) {
        return None;
    }
    let title = text(&entry.title, 256);
    let body = text(&entry.body, 4096);
    (query.is_empty() || title.to_lowercase().contains(query) || body.to_lowercase().contains(query)).then_some((title, body))
}

fn card(scope: &Scope, n: &Notification) -> Value {
    let mut value = json!({
        "id":handle(scope,n),"kind":kind(n),"time":time(n.time),
        "title":text(&n.title,256),"body":text(&n.body,4096),
        "read":n.read,"interactive":n.interactive()
    });
    match &n.data {
        Data::Dialog { buttons, own_object, .. } => {
            value["buttons"] = json!(buttons.iter().map(|s| text(s, 128)).collect::<Vec<_>>());
            value["block"] = json!(!own_object);
        }
        Data::TextBox { .. } => value["limit"] = json!(notifications::TEXT_BOX_MAX_BYTES),
        Data::Permissions {
            questions,
            caution,
            experience,
            ..
        } => {
            value["permissions"] = json!(notifications::permission_lines(*questions));
            value["grant"] = json!(caution.is_none() && experience.is_none() && can_grant(*questions));
        }
        Data::Group { fee, confirming, .. } => value["grant"] = json!(*fee == 0 && !confirming),
        Data::Lure { change_rating, .. } => value["grant"] = json!(!change_rating),
        _ => {}
    }
    value
}

fn answer(n: &mut Notification, action: &str, args: &Value) -> Result<Response, &'static str> {
    let confirmed = args["changes"]["confirmed"] == true;
    match (action, &n.data) {
        ("choose", Data::Dialog { buttons, .. }) => {
            let i = args["changes"]["index"]
                .as_u64()
                .filter(|i| *i < buttons.len() as u64)
                .ok_or(STALE)?;
            Ok(Response::Button(i as usize))
        }
        ("ignore", Data::TextBox { .. } | Data::Dialog { .. }) => Ok(Response::Dismiss),
        ("block", Data::Dialog { own_object: false, .. }) if confirmed => Ok(Response::Block),
        ("reply", Data::TextBox { .. }) => {
            let value = args["changes"]["text"].as_str().ok_or(STALE)?;
            if value.len() > notifications::TEXT_BOX_MAX_BYTES || value.contains('\0') {
                return Err("Invalid text box reply.");
            }
            n.text = value.to_owned();
            Ok(Response::SendText)
        }
        (
            "accept",
            Data::Permissions {
                questions,
                caution: None,
                experience: None,
                ..
            },
        ) if confirmed && can_grant(*questions) => Ok(Response::Accept),
        ("deny", Data::Permissions { .. }) => Ok(Response::Decline),
        (
            "accept",
            Data::Friend { .. }
            | Data::CallingCard { .. }
            | Data::Inventory { .. }
            | Data::Group {
                fee: 0, confirming: false, ..
            }
            | Data::Lure { change_rating: false, .. }
            | Data::TeleportRequest { .. },
        ) if confirmed => Ok(Response::Accept),
        (
            "deny",
            Data::Friend { .. }
            | Data::CallingCard { .. }
            | Data::Inventory { .. }
            | Data::Group { .. }
            | Data::Lure { .. }
            | Data::TeleportRequest { .. },
        ) if confirmed => Ok(Response::Decline),
        ("accept" | "deny", Data::GroupNotice { .. }) if confirmed && n.offered_attachment().is_some() => {
            Ok(if action == "accept" { Response::Accept } else { Response::Decline })
        }
        ("dismiss", Data::Delivery { .. } | Data::RegionMessage { .. } | Data::GroupNotice { .. } | Data::None) if !n.interactive() => {
            Ok(Response::Dismiss)
        }
        _ => Err("Unavailable response or confirmation missing."),
    }
}

fn direct_text(args: &Value) -> Result<String, &'static str> {
    conversation_text(&args["message"], 1023)
}

// Both direct and group IMs keep their explicit recipient. Channel
// shortcuts, including repeat-channel //, belong in Nearby exclusively.
fn conversation_text(value: &Value, limit: usize) -> Result<String, &'static str> {
    const INVALID: &str = "Invalid instant message.";
    let source = value
        .as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= limit && !s.contains('\0'))
        .ok_or(INVALID)?;
    let command = source.trim_start();
    let channel = command
        .strip_prefix('/')
        .is_some_and(|rest| rest.starts_with('/') || rest.trim_start_matches('-').starts_with(|c: char| c.is_ascii_digit()));
    if channel || crate::ui::chat::im_channel_redirect(source).is_some() {
        return Err("Use Nearby chat for channel commands.");
    }
    let message = crate::ui::emoji::expand_shortcodes(source);
    if message.len() > limit {
        return Err(INVALID);
    }
    Ok(message)
}

// A mention keeps its readable label, never its URL. Use only cached
// names, without scheduling lookups for untrusted chat text.
fn message(w: &crate::world::World, names: crate::world::names::NameScope, value: &str, limit: usize) -> String {
    if !value.contains("/mention") {
        return text(value, limit);
    }
    let body = crate::ui::chat::plain_text(
        value,
        |id, mention| {
            Some(if mention && !w.is_avatar_blocked(id) && w.rlva_shows_name(names, *id) {
                w.person_name_in(names, id).unwrap_or_else(|| "…".to_owned())
            } else {
                "…".to_owned()
            })
        },
        |_| "…".to_owned(),
        |_, _| "…".to_owned(),
    );
    text(&body, limit)
}

// Both a selected room and the inbox use the same visibility checks
// and LineClock positions. Neither path loads any transcript from disk.
fn group_rows(w: &crate::world::World, session: &crate::world::social::ImSession, count: usize) -> Vec<Value> {
    use crate::world::names::NameScope;
    let room = w.groups.sessions.get(&session.other).filter(|s| s.group && s.active && !s.closed);
    let mut rows = session
        .lines
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, l)| {
            l.origin == Origin::Live
                && !l.private_history
                && !l.blocked
                && l.speaker != Speaker::Hidden
                && matches!(l.kind, ChatKind::Im | ChatKind::Own(_) | ChatKind::System)
                && (!matches!(l.kind, ChatKind::Im) || (!w.is_avatar_blocked(&l.source) && w.rlva_shows_name(NameScope::Roster, l.source)))
        })
        .take(count)
        .map(|(i, l)| {
            // ui/chat/thread.rs shows a MOD tag. Keep resident identifiers
            // out of this passive feed, including for a moderator.
            let moderator = matches!(l.kind, ChatKind::Im)
                && room.is_some_and(|r| r.participants.contains(&l.source) && r.moderators.contains(&l.source));
            json!({
                "moderator":moderator,
                "from":text(&l.from,160),"text":message(w,NameScope::Roster,&l.text,2048),
                "mentioned":crate::ui::chat::mentions(&l.text,&w.agent_id),
                "own":l.kind.is_own(),"system":matches!(l.kind,ChatKind::System),"timestamp":time(l.time),
                "seq":session.clock.first+i as u64
            })
        })
        .collect::<Vec<_>>();
    rows.reverse();
    rows
}

impl App {
    // Only live 1:1 rows which passed the viewer's own spam, blocking and
    // protocol checks. The native LineClock gives each row a stable position
    // as log pages come and go. Sort references first, then format 50 rows.
    pub(super) fn hosted_messages(&self) -> Reply {
        use crate::ui::chat::conversation_options::TabOrder;
        use crate::world::names::NameScope;
        use std::{cmp::Reverse, collections::BinaryHeap};
        let scope = Scope(self.hosted_scope().ok_or("No active session.")?);
        let w = &self.world;
        let mut latest = BinaryHeap::new();
        let mut typing = Vec::new();
        const N: usize = 50;
        for (i, s) in w.social.ims.iter().enumerate() {
            let id = s.other;
            if id.is_nil()
                || id == w.agent_id
                || w.is_group_session(&id)
                || w.groups.is_member(&id)
                || w.is_avatar_blocked(&id)
                || !w.rlva_shows_name(NameScope::Roster, id)
            {
                continue;
            }
            if w.social.is_typing(&id) {
                typing.push(id.to_string());
            }
            for (j, l) in s
                .lines
                .iter()
                .enumerate()
                .rev()
                .filter(|(_, l)| {
                    l.origin == Origin::Live
                        && !l.private_history
                        && !l.blocked
                        && l.speaker != Speaker::Hidden
                        && (l.kind.is_own() || (matches!(l.kind, ChatKind::Im) && l.source == id))
                })
                .take(N)
            {
                latest.push(Reverse((l.time, i, j)));
                if latest.len() > N {
                    latest.pop();
                }
            }
        }
        let mut rows = Vec::with_capacity(latest.len());
        // ui/chat/sidebar.rs: a resident in several separate sections
        // belongs to the highest priority one only. Resolve this *after*
        // privacy filtering, and never send a roster of undisplayed sets.
        let mut sections = serde_json::Map::new();
        // Reuse desktop friend rights and nearby visibility. Only decorate
        // direct threads that survived all filters and the page limit.
        let mut presence = serde_json::Map::new();
        let show_presence = !w.teleporting && w.mutes.is_loaded_from_server() && !w.rlva.has("showloc") && !w.rlva.has("shownames");
        while let Some(Reverse((_, i, j))) = latest.pop() {
            let s = &w.social.ims[i];
            let l = &s.lines[j];
            let outgoing = l.kind.is_own();
            let id = s.other.to_string();
            if show_presence {
                presence.entry(id.clone()).or_insert_with(|| {
                    use crate::ui::presence::{self, Status};
                    let known = presence::known(w, &s.other);
                    let status = presence::decide(known);
                    let state = match status {
                        Status::Online => "online",
                        Status::Away => "away",
                        Status::Busy => "busy",
                        Status::Offline => "offline",
                        Status::Unknown => "unknown",
                    };
                    json!({"state":state,"nearby":known.nearby,"label":status.label()})
                });
            }
            if let Some(rank) = w.contact_sets.chat_section(&s.other)
                && let Some(name) = w.contact_sets.chat_sections().get(rank)
                && let Some(set) = w.contact_sets.set(name)
            {
                sections.entry(id.clone()).or_insert_with(|| {
                    let color = crate::ui::contacts::color32(set.color).to_srgba_unmultiplied();
                    json!({"rank":rank, "name":text(name,160), "color":color})
                });
            }
            let peer = w.person_name_in(NameScope::Roster, &s.other).as_deref().map(|s| text(s, 160));
            let from = if outgoing {
                "You".to_owned()
            } else {
                text(&w.chat_name(&s.other, &l.from), 160)
            };
            rows.push(json!({
                "id":id,"from":from,"peer_name":peer,"text":message(w,NameScope::Roster,&l.text,1024),
                "mentioned":crate::ui::chat::mentions(&l.text,&w.agent_id),
                "timestamp":time(l.time),"outgoing":outgoing,"seq":s.clock.first+j as u64,
                "key":scope.token("direct",(s.other,l.time,&l.text,outgoing))
            }));
        }
        let duration = self.settings.im_toast_seconds.clamp(3.0, 60.0);
        let seconds = if w.notifications.aurora {
            duration.min(crate::ui::notification_center::SHOW_INFO as f32)
        } else {
            duration
        };
        // Preview existing rooms passively, without joining, unmuting or
        // marking anything read. The selected tab fetches its full 80 lines.
        let mut rooms = Vec::new();
        if w.mutes.is_loaded_from_server() {
            for g in &w.groups.groups {
                if g.id.is_nil() || g.powers & super::host_social::GP_SESSION_JOIN == 0 || w.mutes.group_chat_muted(&g.id) {
                    continue;
                }
                let Some(info) = w.groups.sessions.get(&g.id).filter(|s| s.group && s.active && !s.closed) else {
                    continue;
                };
                let preview = w
                    .social
                    .ims
                    .iter()
                    .find(|s| s.other == g.id)
                    .map_or_else(Vec::new, |s| group_rows(w, s, 4));
                rooms.push(json!({"id":scope.token("group",g.id),"name":text(&g.name,160),"muted":info.text_muted,"rows":preview}));
            }
        }
        // Preserve conversation_options::section_kinds for the two kinds
        // currently available in a hosted session.
        let options = &self.settings.conversation_options;
        let groups_first = options.auto_order
            && matches!(
                options.order,
                TabOrder::GroupsConferencesIms | TabOrder::GroupsImsConferences | TabOrder::ConferencesGroupsIms
            );
        Ok(
            json!({"messages":rows,"typing":typing,"toast":self.settings.toast_im&&!w.status.dnd,"toast_seconds":seconds,
            "sections":sections,"groups_first":groups_first,"presence":presence,
            "rooms":rooms, "group_toast":self.settings.toast_group_im&&!w.status.dnd,
            "flash_unread":self.settings.flash_unread_conversations,
            "unread_mark":self.settings.conversation_unread_mark,
            "mentions":self.settings.chat_mention_autocomplete}),
        )
    }

    // App::handle_actions records the line in the same IM history that the
    // conversation reads. Unlike a desktop send we never implicitly unblock
    // anyone or redirect private text onto a public chat channel.
    pub(super) fn hosted_direct_im(&mut self, args: &Value) -> Reply {
        self.hosted_scope().ok_or("No active session.")?;
        let to = args["to"]
            .as_str()
            .and_then(|id| uuid::Uuid::parse_str(id).ok())
            .ok_or("Avatar UUID required.")?;
        let w = &self.world;
        if to.is_nil()
            || to == w.agent_id
            || w.is_group_session(&to)
            || w.groups.is_member(&to)
            || (!self.demo && !w.mutes.is_loaded_from_server())
            || w.is_avatar_blocked(&to)
            || !w.rlva_can_start_im(to)
        {
            return Err("Cannot send to that resident. Check their profile and block settings.");
        }
        let message = direct_text(args)?;
        self.world.own_im(to, &message);
        if !self.demo {
            self.send(NetCommand::SendIm { to, message });
        }
        Ok(json!({"queued":true,"demo":self.demo}))
    }

    // Surface the very same nearby lines as ui/chat/console.rs after native
    // filtering. Never replay a log entry as a toast, project private cards
    // into local chat, or disclose the underlying IDs of objects.
    pub(super) fn hosted_chat(&self) -> Reply {
        use crate::world::names::NameScope;
        use aurora_net::ChatType;
        let scope = Scope(self.hosted_scope().ok_or("No active session.")?);
        let w = &self.world;
        let mut lines = w
            .chat
            .iter()
            .rev()
            .filter(|l| l.origin == Origin::Live && !l.private_history && !l.blocked && l.speaker != Speaker::Hidden)
            .filter_map(|line| {
                let (kind, resident) = match line.kind {
                    ChatKind::Local(_) => ("resident", true),
                    ChatKind::Own(_) => ("own", true),
                    ChatKind::Object(_) => ("object", false),
                    ChatKind::System => ("system", false),
                    _ => return None,
                };
                let id = (resident && !line.source.is_nil()).then_some(line.source);
                if id.is_some_and(|id| id != w.agent_id && w.is_avatar_blocked(&id)) {
                    return None;
                }
                let id = id.filter(|&id| !w.rlva.has("shownearby") && w.rlva_shows_name(NameScope::World, id));
                let name = if resident {
                    text(&w.chat_name(&line.source, &line.from), 256)
                } else {
                    text(&line.from, 256)
                };
                let volume = match line.kind.volume() {
                    Some(ChatType::Shout) => "shout",
                    Some(ChatType::Whisper) => "whisper",
                    _ => "normal",
                };
                Some(json!({
                    "name":name, "text":message(w,NameScope::World,&line.text,1024), "kind":kind,
                    "can_im":id.is_some_and(|id|id!=w.agent_id && w.mutes.is_loaded_from_server() && w.rlva_can_start_im(id)),
                    "mentioned":crate::ui::chat::mentions(&line.text,&w.agent_id),
                    "volume":volume, "id":id.map(|id|id.to_string()), "time":time(line.time),
                    "beyond":line.beyond_range,
                    "source":scope.token("speaker",line.source),
                    "key":scope.token("nearby",(line.time,line.source,&line.text))
                }))
            })
            .take(50)
            .collect::<Vec<_>>();
        lines.reverse();
        // Match the native Nearby tab. Count people at all three volumes
        // so the composer can switch instantly. Keep typing anonymous.
        let earshot = (!w.teleporting
            && w.mutes.is_loaded_from_server()
            && !w.rlva.has("shownearby")
            && !w.rlva.has("showloc")
            && !w.rlva.has("shownames")
            && !w.rlva.has("recvchat"))
        .then(|| {
            let ranges = crate::world::radar::chat_ranges();
            let count = |range| crate::ui::chat::earshot_count(self.radar.entries().filter(|e| !e.left_behind).map(|e| e.range), range);
            let typing = self
                .radar
                .entries()
                .filter(|e| {
                    !e.left_behind
                        && e.range.is_some_and(|d| d <= ranges.say)
                        && e.typing
                        && !w.nearby_typing_hidden(&e.id)
                        && !w.is_avatar_blocked(&e.id)
                })
                .count();
            json!({"whisper":count(ranges.whisper),"say":count(ranges.say),"shout":count(ranges.shout),"typing":typing})
        });
        let messages = lines.iter().map(|l| &l["text"]).collect::<Vec<_>>();
        Ok(json!({"messages":messages,"lines":lines,"earshot":earshot,
            "history_available":true,
            "bubble_residents":self.chat_bubbles() && self.settings.chat_bubbles_hide_console,
            "mentions":self.settings.chat_mention_autocomplete,
            "range_alpha":self.settings.colors.chat_beyond_range.clamp(0.0,1.0),
            "compact_automated":self.settings.compact_automated_chat
        }))
    }

    pub(super) fn hosted_notifications(&mut self, args: &Value) -> Reply {
        let scope = Scope(self.hosted_scope().ok_or("No active session.")?);
        let action = args["action"].as_str().unwrap_or_default();
        if action == "history" && self.world.rlva.enabled() {
            return Err(STALE);
        }
        // The hosted frame can skip the desktop center. Snapshot before
        // answering, then collect departures with the native outcome below.
        let answering = !matches!(action, "list" | "count" | "history") && !action.starts_with("group_");
        if answering || action == "history" {
            self.world.record_notification_history();
        }
        match action {
            "group_start" | "group_read" | "group_send" | "group_close" | "group_snooze" | "group_members" => {
                return self.hosted_group_im(&scope, action, args);
            }
            "count" | "list" | "history" => {}
            "read_all" => {
                // Match read_all only for the visible subset. Leave every
                // unsupported card and transient toast completely alone.
                self.world.notifications.list.retain_mut(|n| {
                    if n.transient || kind(n).is_none() {
                        return true;
                    }
                    n.read = true;
                    n.interactive()
                });
            }
            "accept" | "deny" | "choose" | "ignore" | "reply" | "block" | "dismiss" => {
                let target = args["target"].as_str().ok_or(STALE)?;
                let mut matches = self
                    .world
                    .notifications
                    .list
                    .iter_mut()
                    .filter(|n| !n.transient && kind(n).is_some() && handle(&scope, n) == target);
                let n = matches.next().ok_or(STALE)?;
                if matches.next().is_some() {
                    return Err(STALE);
                }
                let id = n.id;
                let response = answer(n, action, args)?;
                // Same dispatch as the desktop notification center in App.
                for cmd in self.world.respond_notification(id, response).0 {
                    if matches!(cmd, NetCommand::AcceptLure { .. }) {
                        self.accept_teleport_offer(id, cmd);
                    } else {
                        self.send(cmd);
                    }
                }
            }
            _ => return Err("Unknown notification action."),
        }
        if answering {
            self.world.record_notification_history();
        }
        let mut rows: Vec<_> = self.world.notifications.listed().filter(|n| kind(n).is_some()).collect();
        let count = rows.iter().filter(|n| !n.read).count();
        let latest = rows.iter().filter(|n| prompt(n)).max_by_key(|n| n.id).map(|n| handle(&scope, n));
        if action == "count" {
            return Ok(json!({"count":count,"latest":latest}));
        }
        if action == "history" {
            use crate::{ui::notification_center as center, world::notification_history as history};
            let q = args["query"].as_str().unwrap_or_default().trim().to_lowercase();
            if q.len() > 512 {
                return Err(STALE);
            }
            let now = history::now_secs();
            let matches = self
                .world
                .notification_history
                .entries()
                .enumerate()
                .filter_map(|(i, e)| history_row(e, &q).map(|row| (i, e, row)))
                .collect::<Vec<_>>();
            let total = matches.len();
            let offset = (args["offset"].as_u64().unwrap_or_default() as usize).min(total.saturating_sub(1) / PAGE * PAGE);
            let cards = matches
                .into_iter()
                .skip(offset)
                .take(PAGE)
                .map(|(index, e, (title, body))| {
                    let time = e.time.min(now);
                    json!({"id":scope.token("past-notice",(index,time,&title,&body)),"kind":"history","time":time,"read":true,
                  "day":center::day_label(time,now),"outcome":center::outcome_label(e.outcome),"title":title,"body":body})
                })
                .collect::<Vec<_>>();
            return Ok(json!({"count":count,"latest":latest,"rows":cards,"offset":offset,"total":total}));
        }
        rows.sort_by_key(|n| std::cmp::Reverse((prompt(n), n.interactive(), n.id)));
        let total = rows.len();
        let offset = (args["offset"].as_u64().unwrap_or_default() as usize).min(total.saturating_sub(1) / PAGE * PAGE);
        let cards = rows
            .into_iter()
            .skip(offset)
            .take(PAGE)
            .map(|n| card(&scope, n))
            .collect::<Vec<_>>();
        Ok(json!({"count":count,"latest":latest,"rows":cards,"offset":offset,"total":total}))
    }

    fn hosted_group_im(&mut self, scope: &Scope, action: &str, args: &Value) -> Reply {
        let target = args["target"].as_str().ok_or(STALE)?;
        let w = &mut self.world;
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
        let name = text(&g.name, 160);
        if matches!(action, "group_close" | "group_snooze") {
            if !w.groups.sessions.get(&id).is_some_and(|s| s.group) || args["changes"]["confirmed"] != true {
                return Err(STALE);
            }
            if action == "group_close" {
                w.leave_session(id);
            } else {
                let minutes = args["changes"]["minutes"]
                    .as_u64()
                    .filter(|n| (1..=1440).contains(n))
                    .ok_or(STALE)?;
                if !w.snooze_group_chat(id, minutes as u32 * 60) {
                    return Err(STALE);
                }
            }
            return Ok(json!({"closed":true}));
        }
        if g.powers & super::host_social::GP_SESSION_JOIN == 0 {
            return Err(STALE);
        }
        // start_group_chat can auto-unmute. Never make that persistent
        // change through an IM preview, or from a stale session handle.
        if !w.mutes.is_loaded_from_server() || w.mutes.group_chat_muted(&id) {
            return Err("Group chat is blocked or the block list is still loading.");
        }
        if action == "group_start" {
            w.start_group_chat(id, false);
        }
        let info = w.groups.sessions.get(&id).filter(|s| s.group).ok_or(STALE)?;
        let active = info.active && !info.closed;
        let closed = info.closed;
        let muted = info.text_muted;
        // As in ui/chat/members.rs, this is the active chat roster, never
        // the entire group's membership. Recheck access on every refresh.
        if action == "group_members" {
            if !active {
                return Err(STALE);
            }
            use crate::world::names::NameScope;
            let query = args["query"]
                .as_str()
                .unwrap_or_default()
                .chars()
                .take(96)
                .collect::<String>()
                .to_lowercase();
            let mut members = Vec::new();
            for member in &info.participants {
                if member.is_nil() || w.is_avatar_blocked(member) || !w.rlva_shows_name(NameScope::Roster, *member) {
                    continue;
                }
                let Some(display) = w.person_name_in(NameScope::Roster, member) else {
                    continue;
                };
                let display = text(&display, 160);
                if !display.to_lowercase().contains(&query) {
                    continue;
                }
                let moderator = info.moderators.contains(member);
                members.push((
                    (!moderator, crate::natural_order::key(&display)),
                    json!({
                        "name":display,"id":member.to_string(),"moderator":moderator,
                        "own":*member==w.agent_id,"friend":w.social.friends.get(member).is_some(),
                        "can_im":*member!=w.agent_id && w.rlva_can_start_im(*member)
                    }),
                ));
            }
            members.sort_by(|a, b| a.0.cmp(&b.0));
            let total = members.len();
            let offset = args["offset"].as_u64().unwrap_or_default().min(total.saturating_sub(1) as u64) as usize / 64 * 64;
            let rows = members.into_iter().skip(offset).take(64).map(|(_, row)| row).collect::<Vec<_>>();
            return Ok(json!({"rows":rows,"total":total,"offset":offset}));
        }
        if action == "group_send" {
            if !active || muted {
                return Err("Cannot send to this group chat.");
            }
            let value = conversation_text(&args["changes"]["text"], 4096)?;
            w.send_session_im(id, &value);
        }
        let rows = w
            .social
            .ims
            .iter()
            .find(|s| s.other == id)
            .map_or_else(Vec::new, |s| group_rows(w, s, 80));
        Ok(json!({"name":name,"rows":rows,"active":active,"closed":closed,"muted":muted}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hosted_direct_messages_never_redirect_to_local_channels() {
        assert!(direct_text(&json!({"message":"/42 hidden"})).is_err());
        for value in ["/-42 hidden", "//repeat", " /9999999999999 too long"] {
            assert!(conversation_text(&json!(value), 4096).is_err());
        }
        assert!(conversation_text(&json!("first\nsecond"), 4096).is_ok());
        assert!(direct_text(&json!({"message":"test\0"})).is_err());
        assert!(direct_text(&json!({"message":"語".repeat(342)})).is_err());
        assert!(direct_text(&json!({"message":"/me waves"})).is_ok());
    }

    #[test]
    fn archived_notifications_only_match_disclosable_text() {
        use crate::world::notification_history::{Entry, Look};
        let mut e: Entry =
            serde_json::from_value(json!({"time":1,"title":"Earlier group invitation","body":"https://example.invalid/private-value"}))
                .unwrap();
        e.look = Look::Group;
        assert!(history_row(&e, "invitation").is_some());
        assert!(history_row(&e, "private-value").is_none());
        for look in [Look::Message, Look::Call, Look::Script, Look::Url, Look::Info, Look::Alert] {
            e.look = look;
            assert!(history_row(&e, "").is_none());
        }
    }
    #[test]
    fn hosted_permissions_reject_caution_and_unknown_flags() {
        assert!(can_grant(0x10 | 0x4));
        for mask in [0, 0x2, 0x80000, 0x4000, 0x2000, -1] {
            assert!(!can_grant(mask));
        }
        assert!(!can_grant(0x10 | notifications::CAUTION_PERMISSIONS));
    }
    #[test]
    fn hosted_dialog_labels_are_display_text_only() {
        assert_eq!(text("Visit https://example.invalid/offer now", 300), "Visit … now");
        assert_eq!(text(&uuid::Uuid::from_u128(1).to_string(), 300), "…");
    }
}
