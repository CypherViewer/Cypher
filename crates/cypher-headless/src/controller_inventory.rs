//! Browse one folder at a time with depth-zero AIS requests. A per-session
//! random token represents each folder, single-use edit or receipt. Item metadata is
//! limited to visible inventory fields. No asset, item, group or resident IDs
//! or effective permissions are exported, including for unresolved links.
use crate::worker::ResultValue;
use aurora_llsd::llsd_map;
use aurora_net::{
    NetClient, NetCommand, NetEvent,
    build::perm,
    inventory::{
        FolderContents, InvItem, agent_mask,
        operations::{Mutation, Operation, Reply},
        owned_by,
    },
    text_validation::Policy,
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    hash::{BuildHasher, RandomState},
    time::{Duration, Instant},
};
use uuid::Uuid;

const PAGE: usize = 64;
const MAX_VISITED: usize = 65536;

#[derive(Default)]
pub(super) struct Browser {
    owner: Uuid,
    root: Uuid,
    // Tokens belong to one worker lifetime and are never grid identifiers.
    keys: HashMap<Uuid, Uuid>,
    folders: HashMap<Uuid, Folder>,
    current: Option<Uuid>,
    rows: Vec<Row>,
    catalog: HashMap<Uuid, (Instant, Value)>,
    // UI identity only. No retained table of previously browsed items.
    highlights: RandomState,
    pending: Option<(u64, Instant)>,
    failed: bool,
    last_request: Option<Instant>,
    create_token: Option<Uuid>,
    edit: Option<Edit>,
    blocked: Option<HashSet<Uuid>>,
    systems: HashMap<i32, Uuid>,
    clipboard: Option<Clipboard>,
    origins: HashMap<Uuid, Uuid>,
    readback: Option<(u64, Uuid)>,
}

struct Folder {
    token: Uuid,
    parent: Uuid,
    label: String,
    category: i32,
}

struct ItemGrant {
    token: Uuid,
    item: Uuid,
    asset: Uuid,
    kind: i32,
    issued: Instant,
}

struct Row {
    locator: Option<u64>,
    viewer: Option<Box<ItemGrant>>,
    name: String,
    kind: &'static str,
    token: Option<Uuid>,
    created_at: Option<i64>,
    favorite: Option<bool>,
    properties: Option<Box<ItemProperties>>,
    // Opaque per-snapshot edit handle and its private grid identifier.
    rename: Option<(Uuid, Uuid)>,
    relocate: Option<MoveGrant>,
}

// Mirrors the declared flags shown by ui/inventory/properties.rs. These
// describe the item only, never the agent's rights. No action, asset UUID,
// preview or other content is authorized by them. Such actions must use
// the viewer's inventory::actions::held and asset_uuid_shown checks.
struct ItemProperties {
    description: String,
    held: u32,
    owner: u32,
    group: u32,
    everyone: u32,
    next_owner: u32,
    owned_by_you: Option<bool>,
    created_by_you: Option<bool>,
    group_owned: bool,
    sale_type: u8,
    sale_price: i32,
}

impl ItemProperties {
    fn from_item(item: &InvItem, agent: Uuid) -> Option<Box<Self>> {
        // A depth-zero fetch cannot resolve the target of a link. Calling
        // cards have their own resident details, not asset permissions.
        if matches!(item.asset_type, 2 | 24 | 25) {
            return None;
        }
        let is_self = |id: Uuid| (!agent.is_nil() && !id.is_nil()).then_some(id == agent);
        Some(Box::new(Self {
            description: item.desc.chars().take(255).collect(),
            held: agent_mask(item, agent),
            owner: item.owner_mask,
            group: item.group_mask,
            everyone: item.everyone_mask,
            next_owner: item.next_owner_mask,
            owned_by_you: if item.group_owned { Some(false) } else { is_self(item.owner) },
            created_by_you: is_self(item.creator),
            group_owned: item.group_owned,
            sale_type: item.sale_type,
            sale_price: item.sale_price,
        }))
    }

    fn visible(&self) -> Value {
        fn flags(mask: u32) -> Value {
            json!({
                "modify": mask & perm::MODIFY != 0,
                "copy": mask & perm::COPY != 0,
                "transfer": mask & perm::TRANSFER != 0,
            })
        }
        json!({
            "description":self.description, "group_owned":self.group_owned,
            "owned_by_you":self.owned_by_you, "created_by_you":self.created_by_you,
            "sale_type":self.sale_type, "sale_price":self.sale_price,
            "held":flags(self.held),
            "permissions":{
                "owner":flags(self.owner), "group":flags(self.group),
                "everyone":flags(self.everyone), "next_owner":flags(self.next_owner),
            }
        })
    }
}

fn kind(code: i32) -> &'static str {
    match code {
        0 | 12 | 19 => "Texture",
        1 => "Sound",
        2 => "Calling card",
        3 => "Landmark",
        5 => "Clothing",
        6 => "Object",
        7 => "Notecard",
        10 | 11 => "Script",
        13 => "Body part",
        15 => "Snapshot",
        20 => "Animation",
        21 => "Gesture",
        24 => "Link",
        25 => "Folder link",
        49 => "Mesh",
        56 => "Environment",
        57 => "Material",
        _ => "Item",
    }
}

// The hosted viewer uses the same metadata and protected-tree rules as
// an ordinary folder page. These never authorize access to an asset.
impl crate::Hosted {
    pub fn inventory_properties(it: &InvItem, agent: Uuid) -> Option<Value> {
        ItemProperties::from_item(it, agent).as_deref().map(ItemProperties::visible)
    }
    pub fn inventory_kind(code: i32) -> &'static str {
        kind(code)
    }
    // The same opaque selection must be usable from folder and catalog
    // pages. Script bytecode (11) is never source text, despite its label.
    pub fn inventory_action_kind(code: i32) -> bool {
        matches!(code, 3 | 5 | 6 | 7 | 10 | 13 | 20 | 21)
    }
    pub fn inventory_parent(category: i32) -> bool {
        editable_parent(category)
    }
}

impl Browser {
    pub(super) fn init(&mut self, owner: Uuid, root: Uuid) {
        *self = Self {
            owner,
            root,
            ..Self::default()
        };
        if !root.is_nil() {
            self.register(root, Uuid::nil(), "My Inventory", 8);
        }
    }

    // The highlight remains stable between pages and tabs of one login.
    // Its 16-digit label cannot parse as an item, folder or edit grant.
    // A missing or ambiguous match never restores a selection.
    fn highlight(&self, parent: Uuid, item: Uuid, ty: i32) -> u64 {
        self.highlights.hash_one((parent, item, ty))
    }
    fn register(&mut self, id: Uuid, parent: Uuid, name: &str, category: i32) -> Uuid {
        let folder = self.folders.entry(id).or_insert_with(|| {
            let token = Uuid::new_v4();
            self.keys.insert(token, id);
            Folder {
                token,
                parent,
                label: String::new(),
                category,
            }
        });
        folder.parent = parent;
        folder.category = category;
        folder.label = name.chars().take(255).collect();
        folder.token
    }

    pub(super) fn receive(&mut self, request: u64, reply: Option<&[FolderContents]>, live_scope: bool) -> Option<NetCommand> {
        self.readback = None;
        if let Some(edit) = &mut self.edit {
            match edit.stage {
                Stage::Reading { request: id, destination } if id == request => {
                    return self.move_readback(request, destination, reply.filter(|_| live_scope));
                }
                Stage::Checking(id) if id == request => {
                    if matches!(edit.action, Change::Move(_)) && self.blocked.as_ref().is_none_or(|blocked| blocked.contains(&edit.target))
                    {
                        edit.stage = Stage::Done(false);
                        return None;
                    }
                    return edit.verify(self.owner, reply.filter(|_| live_scope));
                }
                _ => (),
            }
        }
        self.receive_page(request, reply, live_scope);
        None
    }

    fn receive_page(&mut self, request: u64, reply: Option<&[FolderContents]>, live_scope: bool) {
        if self.pending.is_none_or(|(id, _)| id != request) {
            return;
        }
        self.pending = None;
        self.failed = true;
        let Some(contents) = reply
            .filter(|_| live_scope)
            .and_then(|v| v.iter().find(|f| Some(f.folder_id) == self.current && f.owner_id == self.owner))
        else {
            return;
        };
        let here = contents.folder_id;
        let writable = contents.version >= 0 && self.edit_path(here).is_some();
        let restore = contents.version >= 0 && self.system_folder(14) == Some(here);
        if here == self.root {
            self.systems.clear();
        }
        let mut rows = Vec::new();
        for child in &contents.folders {
            if child.id.is_nil() || child.id == self.root || child.id == here || child.parent != here {
                continue;
            }
            if self.folders.len() >= MAX_VISITED && !self.folders.contains_key(&child.id) {
                return;
            }
            let token = self.register(child.id, here, &child.name, child.type_default);
            if here == self.root && child.type_default >= 0 {
                self.systems.entry(child.type_default).or_insert(child.id);
            }
            rows.push(Row {
                viewer: None,
                locator: None,
                name: child.name.chars().take(255).collect(),
                kind: "Folder",
                token: Some(token),
                created_at: None,
                favorite: child.favorite_known.then_some(child.favorite),
                rename: (writable && child.type_default == -1).then(|| (Uuid::new_v4(), child.id)),
                relocate: if (writable || restore) && child.type_default == -1 && movable_folder(&child.name) {
                    self.move_grant(child.id, None, -1, restore)
                } else {
                    None
                },
                properties: None,
            });
        }
        rows.extend(contents.items.iter().filter(|item| item.parent == here).map(|item| {
            Row {
                name: item.name.chars().take(255).collect(),
                locator: (!item.id.is_nil()).then(|| self.highlight(here, item.id, item.asset_type)),
                kind: kind(item.asset_type),
                viewer: (writable
                    && !item.id.is_nil()
                    && owned_by(item, self.owner)
                    && !item.group_owned
                    && item.owner == self.owner
                    && item.name.chars().count() <= 255
                    && crate::Hosted::inventory_action_kind(item.asset_type))
                .then(|| {
                    Box::new(ItemGrant {
                        token: Uuid::new_v4(),
                        item: item.id,
                        asset: item.asset_id,
                        kind: item.asset_type,
                        issued: Instant::now(),
                    })
                }),
                token: None,
                created_at: (item.created_at > 0).then_some(item.created_at),
                favorite: item.favorite_known.then_some(item.favorite),
                rename: (writable && rename_item(item, self.owner)).then(|| (Uuid::new_v4(), item.id)),
                relocate: if (writable || restore) && movable(item, self.owner) {
                    self.move_grant(
                        item.id,
                        Some(item.asset_type),
                        if item.inv_type == 15 { 15 } else { item.asset_type },
                        restore,
                    )
                } else {
                    None
                },
                properties: ItemProperties::from_item(item, self.owner),
            }
        }));
        rows.sort_by_cached_key(|r| (r.token.is_none(), r.name.to_lowercase()));
        // Only verified depth-zero pages from the current personal tree
        // can update the viewer inventory used to revalidate these items.
        if writable && rows.iter().any(|row| row.viewer.is_some()) {
            self.readback = Some((request, here));
        }
        self.create_token = writable.then(Uuid::new_v4);
        self.rows = rows;
        self.failed = false;
    }

    // Consume the viewer's private catalog reply here, never pass it through
    // to the browser. A path permits reading the real folder, not editing it.
    // Do not rewrite ancestry if a newer folder read disagrees.
    pub(super) fn viewer_catalog(&mut self, page: Value) -> ResultValue {
        if self.owner.is_nil()
            || self.root.is_nil()
            || handle(&page["owner"])? != self.owner
            || handle(&page["root"])? != self.root
            || self.edit_busy()
        {
            return Err(STALE);
        }
        let records = page["rows"].as_array().filter(|v| v.len() <= PAGE).ok_or(STALE)?;
        let mut rows = Vec::new();
        let mut grants = HashMap::new();
        let mut locators = HashSet::new();
        for entry in records {
            let path = entry["path"].as_array().filter(|v| v.len() < 48).ok_or(STALE)?;
            let mut parent = self.root;
            let mut labels = vec!["My Inventory".to_string()];
            let mut seen = HashSet::from([self.root]);
            for f in path {
                let id = handle(&f["folder"])?;
                let ty = i32::try_from(f["category"].as_i64().ok_or(STALE)?).map_err(|_| STALE)?;
                if id.is_nil() || !editable_parent(ty) || !seen.insert(id) {
                    return Err(STALE);
                }
                let name = f["name"].as_str().ok_or(STALE)?;
                if let Some(existing) = self.folders.get(&id) {
                    if existing.parent != parent || existing.category != ty {
                        return Err(STALE);
                    }
                } else if self.folders.len() < MAX_VISITED {
                    self.register(id, parent, name, ty);
                } else {
                    return Err(STALE);
                }
                parent = id;
                labels.push(name.chars().take(255).collect());
            }
            let origin = self.folders.get(&parent).ok_or(STALE)?.token;
            let ty = i32::try_from(entry["kind"].as_i64().ok_or(STALE)?).map_err(|_| STALE)?;
            if matches!(ty, 24 | 25) {
                return Err(STALE);
            }
            let item = handle(&entry["item"])?;
            let locator = self.highlight(parent, item, ty);
            if item.is_nil() || !locators.insert(locator) {
                return Err(STALE);
            }
            let selection = &entry["selection"];
            let viewer = if selection.is_null() {
                None
            } else {
                if !crate::Hosted::inventory_action_kind(ty)
                    || selection["kind"] != ty
                    || selection["name"] != entry["name"]
                    || handle(&selection["owner"])? != self.owner
                    || handle(&selection["parent"])? != parent
                    || handle(&selection["item"])? != item
                {
                    return Err(STALE);
                }
                let key = Uuid::new_v4();
                grants.insert(key, (Instant::now(), selection.clone()));
                Some(key.to_string())
            };
            rows.push(json!({"name":entry["name"],"kind":kind(ty),"created_at":entry["created_at"],
                "favorite":entry["favorite"],"worn":entry["worn"],"properties":entry["properties"],
                "origin":origin.to_string(),"locator":format!("{locator:016x}"),"location":labels.join(" / "),"parentName":labels.last(),"viewer":viewer}));
        }
        self.catalog = grants;
        Ok(
            json!({"rows":rows,"offset":page["offset"],"count":page["count"],"cutoff":page["cutoff"],"exact":page["exact"]==true,"limit":PAGE}),
        )
    }

    /// Private hand-off to the native App dispatch only. Never an API response.
    pub(super) fn viewer_item(&self, args: &Value) -> ResultValue {
        let token = handle(&args["target"])?;
        if let Some((issued, selection)) = self.catalog.get(&token) {
            if issued.elapsed() >= Duration::from_secs(600) || self.edit_busy() || self.edit_path(handle(&selection["parent"])?).is_none() {
                return Err(STALE);
            }
            return Ok(selection.clone());
        }
        let folder = self.current.ok_or(STALE)?;
        if self.owner.is_nil() || self.failed || self.pending.is_some() || self.edit_busy() || self.edit_path(folder).is_none() {
            return Err(STALE);
        }
        let (row, grant) = self
            .rows
            .iter()
            .find_map(|row| {
                let g = row.viewer.as_ref()?;
                (g.token == token && g.issued.elapsed() < Duration::from_secs(600)).then_some((row, g))
            })
            .ok_or(STALE)?;
        Ok(
            json!({"owner":self.owner.to_string(),"parent":folder.to_string(),"item":grant.item.to_string(),
            "asset":grant.asset.to_string(),"name":row.name,"kind":grant.kind}),
        )
    }

    fn page(&self, folder: Uuid, args: &Value) -> ResultValue {
        let query = args["query"].as_str().unwrap_or_default().trim().to_lowercase();
        if query.len() > 256 {
            return Err("Search text is too long");
        }
        let offset = usize::try_from(args["offset"].as_u64().unwrap_or_default()).map_err(|_| "Invalid page")?;
        let mut trail = Vec::new();
        let mut id = folder;
        let mut seen = std::collections::HashSet::new();
        while let Some(f) = self.folders.get(&id) {
            if trail.len() >= 48 || !seen.insert(id) {
                break;
            }
            trail.push(json!({"name":f.label,"folder":f.token.to_string()}));
            id = f.parent;
        }
        trail.reverse();
        let mut rows = Vec::new();
        let mut count = 0;
        for row in &self.rows {
            if !query.is_empty() && !row.name.to_lowercase().contains(&query) {
                continue;
            }
            if count >= offset && rows.len() < PAGE {
                rows.push(json!({
                    "name":row.name, "kind":row.kind, "created_at":row.created_at,
                    "favorite":row.favorite, "folder":row.token.map(|id|id.to_string()),
                    "properties":row.properties.as_deref().map(ItemProperties::visible),
                    "viewer":row.viewer.as_ref().map(|g|g.token.to_string()),
                    "locator":row.locator.map(|l|format!("{l:016x}")),
                    "destination":row.token.and_then(|t|self.keys.get(&t)).map(|id|{
                        if Some(*id)==self.system_folder(14) { "trash" }
                        else if self.edit_path(*id).is_some() { "folder" }
                        else { "blocked" }
                    }),
                    "rename":row.rename.map(|(handle,_)|handle.to_string()),
                    "relocate":row.relocate.map(|g|g.token.to_string()),
                    "restore":row.relocate.and_then(|g|g.restore).and_then(|id|self.folders.get(&id)).map(|f|&f.label),
                    "trash":row.relocate.is_some_and(|g|g.restore.is_none()) && self.system_folder(14).is_some(),
                }));
            }
            count += 1;
        }
        Ok(json!({
            "trail":trail,"rows":rows,"count":count,"offset":offset,"limit":PAGE,
            "pending":self.pending.is_some(),"failed":self.failed,
            "create_folder":self.create_token.map(|handle|handle.to_string()),
        }))
    }

    pub(super) fn browse(&mut self, net: &NetClient, args: &Value, demo: bool) -> ResultValue {
        self.catalog.clear();
        if demo && self.root.is_nil() {
            self.init(Uuid::new_v4(), Uuid::new_v4());
        }
        if self.root.is_nil() || self.owner.is_nil() {
            return Err("Inventory root unavailable");
        }
        let folder = if args["folder"].is_null() {
            self.root
        } else {
            args["folder"]
                .as_str()
                .and_then(|s| Uuid::parse_str(s).ok())
                .and_then(|id| self.keys.get(&id).copied())
                .ok_or("Folder unavailable. Reopen My Inventory.")?
        };
        if self
            .edit
            .as_ref()
            .is_some_and(|edit| edit.started.elapsed() >= Duration::from_secs(60))
        {
            self.edit = None;
        }
        if !args["changes"].is_null() {
            if demo {
                return Err("Inventory changes are unavailable in demo mode.");
            }
            return self.change(net, folder, &args["changes"]);
        }
        if self.edit_busy() {
            // Reopening Inventory after a dropped browser connection must
            // also finish a queued move, even if the receipt was lost.
            if let Some(edit) = &mut self.edit
                && matches!(edit.stage, Stage::Queued)
                && let Some(command) = edit.read_after_move(self.owner, false)
            {
                net.send(command);
            }
            return Ok(json!({"pending":true}));
        }
        if self.pending.is_some_and(|(_, t)| t.elapsed() >= Duration::from_secs(22)) {
            self.pending = None;
            self.failed = true;
        }
        if self.current != Some(folder) || (args["refresh"] == true && self.pending.is_none()) {
            if !demo && self.last_request.is_some_and(|t| t.elapsed() < Duration::from_millis(200)) {
                return Err("Inventory is busy. Try again.");
            }
            self.create_token = None;
            self.current = Some(folder);
            self.rows.clear();
            self.failed = false;
            if demo {
                if folder == self.root {
                    let token = self.register(Uuid::new_v4(), self.root, "Objects", 6);
                    self.rows.push(Row {
                        viewer: None,
                        locator: None,
                        name: "Objects".into(),
                        kind: "Folder",
                        created_at: None,
                        favorite: None,
                        rename: None,
                        relocate: None,
                        properties: None,
                        token: Some(token),
                    });
                } else {
                    self.rows.push(Row {
                        viewer: None,
                        locator: None,
                        name: "Demo cube".into(),
                        kind: "Object",
                        created_at: Some(1700000000),
                        favorite: Some(true),
                        rename: None,
                        relocate: None,
                        properties: ItemProperties::from_item(
                            &InvItem {
                                asset_type: 6,
                                owner: self.owner,
                                creator: self.owner,
                                desc: "Demo object".into(),
                                owner_mask: perm::COPY | perm::TRANSFER | perm::MODIFY,
                                next_owner_mask: perm::TRANSFER,
                                ..Default::default()
                            },
                            self.owner,
                        ),
                        token: None,
                    });
                }
            } else {
                let now = Instant::now();
                let request = Uuid::new_v4().as_u64_pair().0;
                self.last_request = Some(now);
                self.pending = Some((request, now));
                net.send(NetCommand::FetchInventoryTree {
                    request,
                    parent: folder,
                    children: Vec::new(),
                    depth: 0,
                    owner: self.owner,
                    library: false,
                });
            }
        }
        self.page(folder, args)
    }
}

// Editing follows world/inventory/actions.rs (renameable, destination,
// clean_name and create_folder). More restrictive than desktop: only the
// owner's items and ordinary folders, no special trees, system renames,
// library or unresolved links. Never trust a client-supplied grid ID,
// permission flag, path, previous name or item type.
struct Edit {
    ticket: Uuid,
    started: Instant,
    stage: Stage,
    path: Vec<Uuid>,
    parent: Uuid,
    target: Uuid,
    action: Change,
    name: String,
}

enum Change {
    Create,
    Rename { original: String, folder: bool },
    Move(Box<Relocation>),
}

#[derive(Clone, Copy)]
enum Stage {
    Checking(u64),
    Writing,
    Queued,
    Reading { request: u64, destination: bool },
    Done(bool),
}

const STALE: &str = "Inventory changed. Refresh this folder before editing.";
const UNCONFIRMED: &str = "Inventory change not confirmed. Refresh before trying again.";

fn rename_item(item: &InvItem, owner: Uuid) -> bool {
    !item.id.is_nil()
        && item.id != item.parent
        && owned_by(item, owner)
        && agent_mask(item, owner) & perm::MODIFY != 0
        && !matches!(item.asset_type, 2 | 24 | 25)
        && kind(item.asset_type) != "Item"
}

fn editable_parent(ty: i32) -> bool {
    // Ordinary folders and the standard collections for individual types.
    // Excludes Trash, Current Outfit, My Outfits, Inbox and Marketplace
    // even if a descendant is a regular folder.
    matches!(ty, -1 | 0 | 1 | 3 | 5 | 6 | 7 | 10 | 13 | 15 | 20 | 21 | 49 | 56 | 57)
}

fn edit_name(value: &Value) -> Result<String, &'static str> {
    let raw = value.as_str().unwrap_or_default();
    let name = raw.trim();
    if name.is_empty() || name.len() > 63 || !Policy::PrintableNoPipe.accepts(raw) {
        return Err("Use 1–63 printable ASCII characters, excluding |.");
    }
    Ok(name.to_owned())
}

impl Edit {
    fn fetch(&mut self, owner: Uuid) -> NetCommand {
        let request = Uuid::new_v4().as_u64_pair().0;
        self.stage = Stage::Checking(request);
        let folder = match &self.action {
            Change::Move(plan) => plan.checks.front().copied().map(Check::folder),
            _ => self.path.last().copied(),
        };
        snapshot_request(request, folder.unwrap_or(self.parent), owner)
    }

    // Re-read each ancestor from the personal root through the target
    // folder. A stale listing must not rename a moved entry, or an item
    // which has been transferred or lost MODIFY since the page loaded.
    fn verify(&mut self, owner: Uuid, reply: Option<&[FolderContents]>) -> Option<NetCommand> {
        self.stage = Stage::Done(false);
        if self.started.elapsed() >= Duration::from_secs(25) {
            return None;
        }
        if matches!(self.action, Change::Move(_)) {
            return self.verify_move(owner, reply);
        }
        let parent = self.path.pop()?;
        let data = reply?
            .iter()
            .find(|d| d.folder_id == parent && d.owner_id == owner && d.version >= 0)?;
        if let Some(&child) = self.path.last() {
            data.folders
                .iter()
                .find(|f| f.parent == parent && f.id == child && editable_parent(f.type_default))?;
            return Some(self.fetch(owner));
        }
        if parent != self.parent {
            return None;
        }
        let mut change = Mutation {
            refresh: vec![parent],
            ..Default::default()
        };
        let id = self.target;
        match &self.action {
            Change::Move(_) => return None,
            Change::Create => {
                change.operations.push(Operation::Folder {
                    id,
                    parent,
                    name: self.name.clone(),
                    type_default: -1,
                });
                change.refresh.push(id);
            }
            Change::Rename { original, folder } => {
                if *folder {
                    let entry = data
                        .folders
                        .iter()
                        .find(|f| f.id == id && f.parent == parent && f.type_default == -1 && f.name == *original)?;
                    change.known.folders.insert(id, entry.clone());
                } else {
                    let entry = data
                        .items
                        .iter()
                        .find(|i| i.id == id && i.parent == parent && i.name == *original && rename_item(i, owner))?;
                    change.known.items.insert(id, entry.clone());
                }
                change.operations.push(Operation::Patch {
                    id,
                    folder: *folder,
                    body: llsd_map! {"name"=>self.name.clone()},
                });
            }
        }
        self.stage = Stage::Writing;
        Some(NetCommand::EditInventory {
            request: self.ticket,
            change,
        })
    }

    fn confirmed(&self, owner: Uuid, reply: &Reply) -> bool {
        // Only the read-back snapshot proves this exact name and parent.
        // AIS may replace our provisional folder ID.
        let Some(data) = reply
            .contents
            .iter()
            .find(|d| d.folder_id == self.parent && d.owner_id == owner && d.version >= 0)
        else {
            return false;
        };
        match self.action {
            Change::Rename { folder: false, .. } => data
                .items
                .iter()
                .any(|item| item.id == self.target && item.parent == self.parent && owned_by(item, owner) && item.name == self.name),
            _ => {
                let id = reply.created.get(&self.target).copied().unwrap_or(self.target);
                !id.is_nil()
                    && data
                        .folders
                        .iter()
                        .any(|f| f.id == id && f.parent == self.parent && f.type_default == -1 && f.name == self.name)
            }
        }
    }

    fn result(&self) -> Value {
        match self.stage {
            Stage::Checking(_) | Stage::Writing | Stage::Queued | Stage::Reading { .. } => {
                json!({"pending":true,"ticket":self.ticket.to_string()})
            }
            Stage::Done(confirmed) => json!({"pending":false,"confirmed":confirmed}),
        }
    }
}

impl Browser {
    fn edit_path(&self, parent: Uuid) -> Option<Vec<Uuid>> {
        let mut path = vec![parent];
        let mut id = parent;
        while id != self.root {
            let f = self.folders.get(&id)?;
            if !editable_parent(f.category) || path.contains(&f.parent) || path.len() >= 48 {
                return None;
            }
            id = f.parent;
            path.push(id);
        }
        Some(path)
    }

    fn prepare_edit(&self, folder: Uuid, args: &Value) -> Result<Edit, &'static str> {
        let token = args["token"].as_str().and_then(|s| Uuid::parse_str(s).ok()).ok_or(STALE)?;
        if self.current != Some(folder) || self.failed || self.pending.is_some() || self.create_token.is_none() {
            return Err(STALE);
        }
        let path = self.edit_path(folder).ok_or(STALE)?;
        let name = edit_name(&args["name"])?;
        let (target, action) = match args["action"].as_str() {
            Some("new_folder") if Some(token) == self.create_token => (Uuid::new_v4(), Change::Create),
            Some("rename") => {
                let row = self
                    .rows
                    .iter()
                    .find(|r| r.rename.is_some_and(|(handle, _)| handle == token))
                    .ok_or(STALE)?;
                let (_, id) = row.rename.ok_or(STALE)?;
                if row.name == name || path.contains(&id) {
                    return Err("Choose a different name.");
                }
                (
                    id,
                    Change::Rename {
                        original: row.name.clone(),
                        folder: row.token.is_some(),
                    },
                )
            }
            _ => return Err(STALE),
        };
        Ok(Edit {
            ticket: Uuid::new_v4(),
            started: Instant::now(),
            stage: Stage::Done(false),
            path,
            parent: folder,
            target,
            action,
            name,
        })
    }

    pub(super) fn edited<'a>(&mut self, request: Uuid, reply: Option<&'a Reply>) -> Option<&'a FolderContents> {
        if let Some(edit) = &mut self.edit
            && edit.ticket == request
            && matches!(edit.stage, Stage::Writing)
        {
            if matches!(edit.action, Change::Move(_)) {
                edit.stage = if reply.is_some_and(|data| data.moves_queued) {
                    Stage::Queued
                } else {
                    Stage::Done(false)
                };
                return None;
            }
            let confirmed = reply.filter(|data| edit.confirmed(self.owner, data));
            edit.stage = Stage::Done(confirmed.is_some());
            return confirmed?
                .contents
                .iter()
                .find(|f| f.folder_id == edit.parent && f.owner_id == self.owner && f.version >= 0);
        }
        None
    }

    pub(super) fn cancel_edit(&mut self) {
        self.catalog.clear();
        self.highlights = RandomState::new();
        self.edit = None;
        self.clipboard = None;
        self.readback = None;
        self.blocked = None;
        self.invalidate_page();
    }

    fn invalidate_page(&mut self) {
        self.pending = None;
        self.current = None;
        self.rows.clear();
        self.create_token = None;
    }

    fn edit_busy(&self) -> bool {
        self.edit.as_ref().is_some_and(|edit| !matches!(edit.stage, Stage::Done(_)))
    }

    fn change(&mut self, net: &NetClient, folder: Uuid, args: &Value) -> ResultValue {
        if args["action"] == "status" {
            let ticket = handle(&args["token"])?;
            let edit = self.edit.as_mut().filter(|e| e.ticket == ticket).ok_or(UNCONFIRMED)?;
            if matches!(edit.stage, Stage::Queued)
                && let Some(command) = edit.read_after_move(self.owner, false)
            {
                net.send(command);
            }
            return Ok(edit.result());
        }
        if self.edit_busy() {
            return Err("An inventory change is still pending.");
        }
        let mut edit = match args["action"].as_str() {
            Some("cut") => return self.cut(folder, args),
            Some("paste" | "trash" | "restore") => {
                let edit = self.prepare_move(folder, args)?;
                self.clipboard = None;
                edit
            }
            _ => self.prepare_edit(folder, args)?,
        };
        let command = edit.fetch(self.owner);
        let response = edit.result();
        // Consume every edit handle on this page before sending anything.
        // Replayed submissions must not create a second folder.
        self.invalidate_page();
        self.edit = Some(edit);
        net.send(command);
        Ok(response)
    }
}

// The desktop uses world/inventory/actions.rs::move_selection and
// session/inventory_moves.rs. Use the same parent-only Mutation, never a
// delete or an AIS parent patch. Remote scope is deliberately narrower:
// one owned, non-linked item or an ordinary empty folder at a time. No
// take-off, gesture changes, marketplace moves or purges.
#[derive(Clone, Copy)]
struct MoveGrant {
    token: Uuid,
    id: Uuid,
    asset_type: Option<i32>,
    restore: Option<Uuid>,
}

struct Clipboard {
    ticket: Uuid,
    grant: MoveGrant,
    from: Uuid,
    name: String,
    since: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Direction {
    Move,
    Trash,
    Restore,
}

struct Relocation {
    to: Uuid,
    direction: Direction,
    asset_type: Option<i32>,
    checks: VecDeque<Check>,
    attempts: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Check {
    Edge(Uuid, Uuid, i32),
    Empty(Uuid),
    Destination(Uuid),
    Source(Uuid),
}

impl Check {
    fn folder(self) -> Uuid {
        match self {
            Self::Edge(parent, _, _) | Self::Empty(parent) | Self::Destination(parent) | Self::Source(parent) => parent,
        }
    }
}

fn snapshot_request(request: u64, parent: Uuid, owner: Uuid) -> NetCommand {
    NetCommand::FetchInventoryTree {
        request,
        parent,
        children: vec![],
        depth: 0,
        owner,
        library: false,
    }
}

fn contains_entry(data: &FolderContents, id: Uuid) -> bool {
    data.items.iter().any(|it| it.id == id) || data.folders.iter().any(|f| f.id == id)
}

fn movable(item: &InvItem, owner: Uuid) -> bool {
    !item.id.is_nil()
        && item.id != item.parent
        && owned_by(item, owner)
        && !matches!(item.asset_type, 2 | 24 | 25)
        && kind(item.asset_type) != "Item"
}

fn movable_folder(name: &str) -> bool {
    !matches!(name, "#RLV" | "#Firestorm" | "#Aurora")
}

impl Relocation {
    fn matches(&self, data: &FolderContents, id: Uuid, original: &str) -> bool {
        match self.asset_type {
            Some(ty) => data
                .items
                .iter()
                .any(|i| i.id == id && i.parent == data.folder_id && i.asset_type == ty && i.name == original && movable(i, data.owner_id)),
            None => data
                .folders
                .iter()
                .any(|f| f.id == id && f.parent == data.folder_id && f.name == original && f.type_default == -1 && movable_folder(&f.name)),
        }
    }
}

impl Edit {
    fn verify_move(&mut self, owner: Uuid, reply: Option<&[FolderContents]>) -> Option<NetCommand> {
        let Change::Move(plan) = &mut self.action else { return None };
        let check = plan.checks.pop_front()?;
        let data = reply?
            .iter()
            .find(|f| f.folder_id == check.folder() && f.owner_id == owner && f.version >= 0)?;
        let valid = match check {
            Check::Edge(parent, child, ty) => data
                .folders
                .iter()
                .any(|f| f.id == child && f.parent == parent && f.type_default == ty),
            Check::Empty(_) => data.folders.is_empty() && data.items.is_empty(),
            Check::Destination(_) => !contains_entry(data, self.target),
            Check::Source(_) => plan.matches(data, self.target, &self.name),
        };
        if !valid {
            return None;
        }
        if !plan.checks.is_empty() {
            return Some(self.fetch(owner));
        }
        if !matches!(check, Check::Source(_)) {
            return None;
        }
        let change = Mutation {
            operations: vec![Operation::Patch {
                id: self.target,
                folder: plan.asset_type.is_none(),
                body: llsd_map! {"parent_id"=>plan.to},
            }],
            refresh: vec![self.parent, plan.to],
            ..Default::default()
        };
        self.stage = Stage::Writing;
        Some(NetCommand::EditInventory {
            request: self.ticket,
            change,
        })
    }

    fn read_after_move(&mut self, owner: Uuid, destination: bool) -> Option<NetCommand> {
        let Change::Move(plan) = &mut self.action else { return None };
        if !destination {
            if plan.attempts >= 8 {
                self.stage = Stage::Done(false);
                return None;
            }
            plan.attempts += 1;
        }
        let request = Uuid::new_v4().as_u64_pair().0;
        self.stage = Stage::Reading { request, destination };
        Some(snapshot_request(request, if destination { plan.to } else { self.parent }, owner))
    }
}

impl Browser {
    pub(super) fn set_guards(&mut self, blocked: HashSet<Uuid>) {
        // Hosted provides fresh desktop guards before processing each
        // proof. Standalone workers without worn/locked state fail closed.
        self.blocked = (!blocked.contains(&Uuid::nil())).then_some(blocked);
    }

    fn can_move(&self, id: Uuid) -> bool {
        self.blocked.as_ref().is_some_and(|blocked| !blocked.contains(&id))
    }

    fn system_folder(&self, ty: i32) -> Option<Uuid> {
        self.systems
            .get(&ty)
            .copied()
            .filter(|id| self.folders.get(id).is_some_and(|f| f.parent == self.root && f.category == ty))
    }

    fn move_grant(&self, id: Uuid, asset_type: Option<i32>, default_type: i32, restore: bool) -> Option<MoveGrant> {
        if !self.can_move(id) {
            return None;
        }
        // context_catalog.rs::restore_folder falls back to the item's
        // system folder (snapshots use the photo album), then the root.
        let origin = restore.then(|| {
            self.origins
                .get(&id)
                .copied()
                .filter(|&prev| self.edit_path(prev).is_some())
                .or_else(|| {
                    if editable_parent(default_type) && default_type >= 0 {
                        self.system_folder(default_type)
                    } else {
                        None
                    }
                })
                .unwrap_or(self.root)
        });
        Some(MoveGrant {
            token: Uuid::new_v4(),
            id,
            asset_type,
            restore: origin,
        })
    }

    fn source(&self, folder: Uuid, token: Uuid) -> Result<(MoveGrant, String), &'static str> {
        if self.current != Some(folder) || self.failed || self.pending.is_some() {
            return Err(STALE);
        }
        self.rows
            .iter()
            .find_map(|row| {
                row.relocate
                    .filter(|g| g.token == token && self.can_move(g.id))
                    .map(|g| (g, row.name.clone()))
            })
            .ok_or(STALE)
    }

    fn cut(&mut self, folder: Uuid, args: &Value) -> ResultValue {
        let (grant, name) = self.source(folder, handle(&args["token"])?)?;
        if grant.restore.is_some() {
            return Err(STALE);
        }
        let ticket = Uuid::new_v4();
        self.clipboard = Some(Clipboard {
            ticket,
            grant,
            from: folder,
            name,
            since: Instant::now(),
        });
        Ok(json!({"clipboard":ticket.to_string()}))
    }

    fn prepare_move(&self, folder: Uuid, args: &Value) -> Result<Edit, &'static str> {
        let token = handle(&args["token"])?;
        let trash = self.system_folder(14);
        let (grant, name, from, to, direction) = match args["action"].as_str() {
            Some("paste") => {
                let clip = self
                    .clipboard
                    .as_ref()
                    .filter(|c| c.ticket == token && c.since.elapsed() < Duration::from_secs(600))
                    .ok_or(STALE)?;
                if self.current != Some(folder)
                    || self.failed
                    || self.pending.is_some()
                    || Some(handle(&args["destination"])?) != self.create_token
                {
                    return Err(STALE);
                }
                (clip.grant, clip.name.clone(), clip.from, folder, Direction::Move)
            }
            Some("trash") => {
                let (grant, name) = self.source(folder, token)?;
                if grant.restore.is_some() {
                    return Err(STALE);
                }
                (grant, name, folder, trash.ok_or(STALE)?, Direction::Trash)
            }
            Some("restore") => {
                let (grant, name) = self.source(folder, token)?;
                if Some(folder) != trash {
                    return Err(STALE);
                }
                (grant, name, folder, grant.restore.ok_or(STALE)?, Direction::Restore)
            }
            _ => return Err(STALE),
        };
        if !self.can_move(grant.id) || from == to || grant.id == self.root {
            return Err(STALE);
        }
        let mut checks = VecDeque::new();
        for (container, is_trash) in [(from, direction == Direction::Restore), (to, direction == Direction::Trash)] {
            let path = if is_trash {
                if Some(container) != trash {
                    return Err(STALE);
                }
                vec![container, self.root]
            } else {
                self.edit_path(container).ok_or(STALE)?
            };
            if path.contains(&grant.id) {
                return Err("Choose a different folder.");
            }
            for edge in path.windows(2).rev() {
                let ty = self.folders.get(&edge[0]).ok_or(STALE)?.category;
                let check = Check::Edge(edge[1], edge[0], ty);
                if !checks.contains(&check) {
                    checks.push_back(check);
                }
            }
        }
        checks.push_back(Check::Destination(to));
        if grant.asset_type.is_none() {
            checks.push_back(Check::Empty(grant.id));
        }
        checks.push_back(Check::Source(from));
        Ok(Edit {
            ticket: Uuid::new_v4(),
            started: Instant::now(),
            stage: Stage::Done(false),
            path: Vec::new(),
            parent: from,
            target: grant.id,
            name,
            action: Change::Move(Box::new(Relocation {
                to,
                direction,
                asset_type: grant.asset_type,
                checks,
                attempts: 0,
            })),
        })
    }

    fn move_readback(&mut self, request: u64, destination: bool, reply: Option<&[FolderContents]>) -> Option<NetCommand> {
        let edit = self.edit.as_mut()?;
        edit.stage = Stage::Done(false);
        let Change::Move(plan) = &edit.action else { return None };
        let folder = if destination { plan.to } else { edit.parent };
        let data = reply?
            .iter()
            .find(|f| f.folder_id == folder && f.owner_id == self.owner && f.version >= 0)?;
        // The reliable-circuit acknowledgement means queued, not moved.
        // Retry only reads. Confirm both disappearance and exact arrival.
        let pending = if destination {
            !plan.matches(data, edit.target, &edit.name)
        } else {
            contains_entry(data, edit.target)
        };
        if pending {
            edit.stage = Stage::Queued;
            return None;
        }
        self.readback = Some((request, folder));
        if !destination {
            return edit.read_after_move(self.owner, true);
        }
        if plan.direction == Direction::Trash {
            if self.origins.len() < MAX_VISITED {
                self.origins.insert(edit.target, edit.parent);
            }
        } else {
            self.origins.remove(&edit.target);
        }
        if plan.asset_type.is_none()
            && let Some(f) = self.folders.get_mut(&edit.target)
        {
            f.parent = plan.to;
        }
        edit.stage = Stage::Done(true);
        None
    }

    pub(super) fn take_move_readback<'a>(&mut self, e: &'a NetEvent) -> Option<&'a FolderContents> {
        let (expected, folder) = self.readback.take()?;
        let NetEvent::InventoryTreeFetched {
            request, result: Ok(data), ..
        } = e
        else {
            return None;
        };
        if *request != expected {
            return None;
        }
        data.iter()
            .find(|f| f.folder_id == folder && f.owner_id == self.owner && f.version >= 0)
    }
}

fn handle(value: &Value) -> Result<Uuid, &'static str> {
    value.as_str().and_then(|s| Uuid::parse_str(s).ok()).ok_or(STALE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aurora_net::inventory::InvFolder;

    fn move_setup() -> (Browser, FolderContents, FolderContents) {
        let owner = Uuid::new_v4();
        let root = Uuid::new_v4();
        let mut browser = Browser::default();
        browser.init(owner, root);
        let mut source = listing(owner, root);
        let trash_id = Uuid::new_v4();
        source.folders.push(InvFolder {
            id: trash_id,
            parent: root,
            name: "Trash".into(),
            type_default: 14,
            ..Default::default()
        });
        let empty = FolderContents {
            folder_id: trash_id,
            owner_id: owner,
            version: 2,
            items: vec![],
            folders: vec![],
        };
        (browser, source, empty)
    }

    fn advance(browser: &mut Browser, read: NetCommand, folder: &FolderContents) -> Option<NetCommand> {
        let NetCommand::FetchInventoryTree {
            request,
            parent,
            depth,
            owner,
            library,
            ..
        } = read
        else {
            panic!("expected proof")
        };
        assert!(!library && depth == 0 && owner == browser.owner && parent == folder.folder_id);
        browser.receive(request, Some(std::slice::from_ref(folder)), true)
    }

    fn move_begin(browser: &mut Browser, mut edit: Edit) -> NetCommand {
        let command = edit.fetch(browser.owner);
        browser.invalidate_page();
        browser.edit = Some(edit);
        command
    }

    #[test]
    fn inventory_moves_fail_closed_on_stale_guards_and_denied_targets() {
        let (mut browser, mut source, trash) = move_setup();
        let id = source.items[0].id;
        for denied in [None, Some(Uuid::nil()), Some(id)] {
            if let Some(locked) = denied {
                browser.set_guards(HashSet::from([locked]));
            }
            let page = snapshot(&mut browser, &source);
            assert!(page["rows"][2]["relocate"].is_null());
        }
        browser.set_guards(HashSet::new());
        let page = snapshot(&mut browser, &source);
        assert!(page["rows"][1]["relocate"].is_null());
        let args = json!({"action":"trash","token":page["rows"][2]["relocate"]});
        let edit = browser.prepare_move(browser.root, &args).expect("editable item");
        let start = move_begin(&mut browser, edit);
        let read = advance(&mut browser, start, &source).expect("check destination");
        let read = advance(&mut browser, read, &trash).expect("check source");
        browser.set_guards(HashSet::from([id]));
        assert!(advance(&mut browser, read, &source).is_none());
        assert!(!browser.edit_busy());
        browser.set_guards(HashSet::new());
        snapshot(&mut browser, &source);
        assert!(browser.prepare_move(browser.root, &args).is_err());
        source.items[0].owner = Uuid::new_v4();
        assert!(snapshot(&mut browser, &source)["rows"][2]["relocate"].is_null());
        source.items[0].owner = browser.owner;
        for ty in [2, 24, 25] {
            source.items[0].asset_type = ty;
            assert!(snapshot(&mut browser, &source)["rows"][2]["relocate"].is_null());
        }
    }

    #[test]
    fn inventory_cut_rejects_cycle_duplicate_and_nonempty_folder() {
        let (mut browser, source, trash) = move_setup();
        browser.set_guards(HashSet::new());
        let page = snapshot(&mut browser, &source);
        let folder = source.folders[0].id;
        let nested = listing(browser.owner, folder);
        let clip = browser
            .cut(browser.root, &json!({"token":page["rows"][0]["relocate"]}))
            .expect("clip");
        let inside = snapshot(&mut browser, &nested);
        let paste = json!({"action":"paste","token":clip["clipboard"],"destination":inside["create_folder"]});
        assert!(browser.prepare_move(folder, &paste).is_err());

        let page = snapshot(&mut browser, &source);
        let args = json!({"action":"trash","token":page["rows"][0]["relocate"]});
        let edit = browser.prepare_move(browser.root, &args).expect("folder");
        let read = move_begin(&mut browser, edit);
        let read = advance(&mut browser, read, &source).expect("check destination");
        let read = advance(&mut browser, read, &trash).expect("check emptiness");
        assert!(advance(&mut browser, read, &nested).is_none());
        assert!(!browser.edit_busy());

        let page = snapshot(&mut browser, &source);
        let clip = browser
            .cut(browser.root, &json!({"token":page["rows"][2]["relocate"]}))
            .expect("clip");
        let inside = snapshot(&mut browser, &nested);
        let paste = json!({"action":"paste","token":clip["clipboard"],"destination":inside["create_folder"]});
        let edit = browser.prepare_move(folder, &paste).expect("item");
        let read = move_begin(&mut browser, edit);
        let read = advance(&mut browser, read, &source).expect("destination");
        let mut duplicate = nested.clone();
        duplicate.items[0].id = source.items[0].id;
        assert!(advance(&mut browser, read, &duplicate).is_none());
        assert!(!browser.edit_busy());
    }

    #[test]
    fn inventory_trash_waits_for_both_readbacks_and_restores_to_source() {
        let (mut browser, mut root, mut trash) = move_setup();
        browser.set_guards(HashSet::new());
        snapshot(&mut browser, &root);
        let origin = root.folders[0].id;
        let mut source = listing(browser.owner, origin);
        let page = snapshot(&mut browser, &source);
        let args = json!({"action":"trash","token":page["rows"][1]["relocate"]});
        let edit = browser.prepare_move(origin, &args).expect("item");
        let mut command = move_begin(&mut browser, edit);
        for snapshot in [&root, &root, &trash, &source] {
            command = advance(&mut browser, command, snapshot).expect("preflight");
        }
        let NetCommand::EditInventory { request, change } = command else {
            panic!("expected move")
        };
        assert!(change.move_only());
        assert_eq!(change.operations.len(), 1);
        assert_eq!(change.refresh, vec![origin, trash.folder_id]);
        let reply = Reply {
            contents: vec![],
            folders: vec![],
            moves_queued: true,
            refresh: change.refresh,
            copies: vec![],
            removed: vec![],
            created: HashMap::new(),
        };
        assert!(browser.edited(request, Some(&reply)).is_none());
        assert!(browser.edit_busy());
        let read = browser
            .edit
            .as_mut()
            .expect("pending")
            .read_after_move(browser.owner, false)
            .expect("first read");
        assert!(advance(&mut browser, read, &source).is_none());
        assert!(browser.edit_busy());
        let mut item = source.items.remove(0);
        item.parent = trash.folder_id;
        trash.items.push(item);
        let read = browser
            .edit
            .as_mut()
            .expect("pending")
            .read_after_move(browser.owner, false)
            .expect("read");
        let read = advance(&mut browser, read, &source).expect("destination");
        assert!(browser.edit_busy());
        assert!(advance(&mut browser, read, &trash).is_none());
        assert_eq!(browser.edit.as_ref().expect("receipt").result()["confirmed"], true);
        let page = snapshot(&mut browser, &trash);
        assert_eq!(page["rows"][0]["restore"], "Album");
        assert_eq!(page["rows"][0]["trash"], false);
        let args = json!({"action":"restore","token":page["rows"][0]["relocate"]});
        let edit = browser.prepare_move(trash.folder_id, &args).expect("restore");
        let Change::Move(plan) = &edit.action else {
            panic!("expected move")
        };
        assert_eq!(plan.to, origin);
        let read = move_begin(&mut browser, edit);
        root.folders[1].type_default = 50;
        assert!(advance(&mut browser, read, &root).is_none());
        assert!(!browser.edit_busy());
    }
    fn listing(owner: Uuid, root: Uuid) -> FolderContents {
        FolderContents {
            folder_id: root,
            owner_id: owner,
            version: 1,
            folders: vec![InvFolder {
                id: Uuid::new_v4(),
                parent: root,
                name: "Album".into(),
                type_default: -1,
                ..Default::default()
            }],
            items: vec![InvItem {
                id: Uuid::new_v4(),
                parent: root,
                name: "Card".into(),
                owner,
                asset_type: 7,
                owner_mask: perm::MODIFY,
                ..Default::default()
            }],
        }
    }

    fn snapshot(browser: &mut Browser, data: &FolderContents) -> Value {
        browser.current = Some(data.folder_id);
        browser.pending = Some((31, Instant::now()));
        assert!(browser.receive(31, Some(std::slice::from_ref(data)), true).is_none());
        browser.page(data.folder_id, &json!({})).expect("page")
    }

    #[test]
    fn tab_highlights_survive_refresh_without_becoming_item_grants() {
        let mut browser = Browser::default();
        let owner = Uuid::new_v4();
        let root = Uuid::new_v4();
        browser.init(owner, root);
        let data = listing(owner, root);
        let first = snapshot(&mut browser, &data);
        let key = &first["rows"][1]["locator"];
        assert_eq!(key.as_str().map(str::len), Some(16));
        assert!(browser.viewer_item(&json!({"target":key})).is_err());
        let current = snapshot(&mut browser, &data);
        assert_eq!(*key, current["rows"][1]["locator"]);
        assert_ne!(first["rows"][1]["viewer"], current["rows"][1]["viewer"]);
        browser.init(owner, root);
        assert_ne!(*key, snapshot(&mut browser, &data)["rows"][1]["locator"]);
    }
    #[test]
    fn viewer_catalog_replaces_handles_and_keeps_private_ids_inside_the_host() {
        let mut browser = Browser::default();
        let [owner, root, folder, item, asset] = std::array::from_fn(|_| Uuid::new_v4().to_string());
        let id = |key: &str| Uuid::parse_str(key).expect("fixture");
        browser.init(id(&owner), id(&root));
        let mut page = json!({"owner":owner,"root":root,"count":1,"offset":0,
            "rows":[{"item":item,"name":"Example","kind":6,"path":[{"name":"Objects","folder":folder,"category":6}],
                "selection":{"owner":owner,"item":item,"asset":asset,"name":"Example","kind":6,"parent":folder}}]});
        let answer = browser.viewer_catalog(page.clone()).expect("personal original");
        let text = answer.to_string();
        for key in [&owner, &root, &folder, &item, &asset] {
            assert!(!text.contains(key));
        }
        let row = &answer["rows"][0];
        assert_eq!(browser.keys[&handle(&row["origin"]).expect("handle")], id(&folder));
        let target = json!({"target":row["viewer"]});
        assert_eq!(browser.viewer_item(&target).expect("granted")["item"], item);
        assert!(browser.viewer_item(&json!({"target":item})).is_err());
        let mut data = listing(id(&owner), id(&folder));
        data.items[0].id = id(&item);
        data.items[0].asset_type = 6;
        let mut duplicate = data.items[0].clone();
        duplicate.id = Uuid::new_v4();
        data.items.push(duplicate);
        let reread = snapshot(&mut browser, &data);
        let locator = &row["locator"];
        assert!(locator.is_string());
        assert!(browser.viewer_item(&json!({"target":locator})).is_err());
        assert_eq!(
            reread["rows"]
                .as_array()
                .expect("rows")
                .iter()
                .filter(|r| r["locator"] == *locator)
                .count(),
            1
        );
        browser.viewer_catalog(page.clone()).expect("refresh");
        assert!(browser.viewer_item(&target).is_err());
        let mut source = page.clone();
        source["rows"][0]["kind"] = json!(10);
        source["rows"][0]["selection"]["kind"] = json!(10);
        let scripts = browser.viewer_catalog(source.clone()).expect("source action");
        assert_eq!(scripts["rows"][0]["kind"], "Script");
        assert!(scripts["rows"][0]["viewer"].is_string());
        assert!(!scripts.to_string().contains(&asset));
        source["rows"][0]["kind"] = json!(11);
        source["rows"][0]["selection"]["kind"] = json!(11);
        assert!(browser.viewer_catalog(source).is_err());
        page["rows"][0]["kind"] = json!(24);
        assert!(browser.viewer_catalog(page.clone()).is_err());
        page["rows"][0]["kind"] = json!(6);
        page["rows"][0]["path"][0]["category"] = json!(14);
        assert!(browser.viewer_catalog(page.clone()).is_err());
        page["rows"][0]["path"][0]["category"] = json!(6);
        page["owner"] = json!(item);
        assert!(browser.viewer_catalog(page).is_err());
    }

    #[test]
    fn viewer_item_handles_are_opaque_and_expire_with_the_selected_page() {
        let owner = Uuid::new_v4();
        let root = Uuid::new_v4();
        let mut data = listing(owner, root);
        let item = data.items[0].id;
        let asset = Uuid::new_v4();
        data.items[0].asset_id = asset;
        let mut browser = Browser::default();
        browser.init(owner, root);
        let page = snapshot(&mut browser, &data);
        for secret in [owner, root, item, asset] {
            assert!(!page.to_string().contains(&secret.to_string()))
        }
        let args = json!({"target":page["rows"][1]["viewer"]});
        assert_eq!(browser.viewer_item(&args).expect("private selection")["item"], item.to_string());
        assert!(browser.viewer_item(&json!({"target":item.to_string()})).is_err());
        data.items[0].owner = Uuid::new_v4();
        let page = snapshot(&mut browser, &data);
        assert!(page["rows"][1]["viewer"].is_null());
        assert!(browser.viewer_item(&args).is_err());
        data.items[0].owner = owner;
        data.items[0].group_owned = true;
        assert!(snapshot(&mut browser, &data)["rows"][1]["viewer"].is_null());
        data.items[0].group_owned = false;
        data.items[0].asset_type = 24;
        assert!(snapshot(&mut browser, &data)["rows"][1]["viewer"].is_null());
    }

    fn begin_edit(browser: &mut Browser, args: Value) -> u64 {
        let mut edit = browser.prepare_edit(browser.current.expect("folder"), &args).expect("valid grant");
        let NetCommand::FetchInventoryTree { request, .. } = edit.fetch(browser.owner) else {
            panic!("expected fresh proof")
        };
        browser.invalidate_page();
        browser.edit = Some(edit);
        request
    }

    #[test]
    fn editable_inventory_only_offers_safe_grants() {
        let (agent, root) = (Uuid::new_v4(), Uuid::new_v4());
        let mut browser = Browser::default();
        browser.init(agent, root);
        let mut data = listing(agent, root);
        let page = snapshot(&mut browser, &data);
        let grant = &page["rows"][1]["rename"];
        assert!(grant.is_string() && page["create_folder"].is_string());
        assert!(!page.to_string().contains(&data.items[0].id.to_string()));
        for invalid in ["", "    ", "a|b", "bad\n", "é", &"N".repeat(64)] {
            assert!(edit_name(&json!(invalid)).is_err());
        }
        for token in [
            json!(data.items[0].id.to_string()),
            page["create_folder"].clone(),
            page["rows"][0]["folder"].clone(),
        ] {
            assert!(
                browser
                    .prepare_edit(root, &json!({"action":"rename","token":token,"name":"New"}))
                    .is_err()
            );
        }
        let source = data.items[0].clone();
        for item in [
            InvItem {
                owner: Uuid::new_v4(),
                everyone_mask: perm::MODIFY,
                ..source.clone()
            },
            InvItem {
                group_owned: true,
                ..source.clone()
            },
            InvItem {
                owner_mask: perm::COPY | perm::TRANSFER,
                ..source.clone()
            },
            InvItem {
                asset_type: 24,
                ..source.clone()
            },
            InvItem {
                asset_type: 25,
                ..source.clone()
            },
            InvItem {
                asset_type: 2,
                ..source.clone()
            },
        ] {
            assert!(!rename_item(&item, agent));
        }
        for ty in [14, 46, 47, 48, 50, 53, 54] {
            data.folders[0].type_default = ty;
            assert!(snapshot(&mut browser, &data)["rows"][0]["rename"].is_null());
            let inner = listing(agent, data.folders[0].id);
            let denied = snapshot(&mut browser, &inner);
            assert!(denied["create_folder"].is_null() && denied["rows"][1]["rename"].is_null());
        }
        browser.init(agent, root);
        snapshot(&mut browser, &data);
        assert!(
            browser
                .prepare_edit(root, &json!({"action":"rename","token":grant,"name":"New"}))
                .is_err()
        );
    }

    #[test]
    fn edit_proof_rejects_stale_foreign_or_changed_targets() {
        let (agent, root) = (Uuid::new_v4(), Uuid::new_v4());
        let mut browser = Browser::default();
        browser.init(agent, root);
        let data = listing(agent, root);
        for scenario in 0..7 {
            let page = snapshot(&mut browser, &data);
            let request = begin_edit(
                &mut browser,
                json!({"action":"rename","token":page["rows"][1]["rename"],"name":"Updated"}),
            );
            let mut after = data.clone();
            match scenario {
                0 => after.items[0].owner = Uuid::new_v4(),
                1 => after.items[0].owner_mask = perm::COPY,
                2 => after.items[0].parent = Uuid::new_v4(),
                3 => after.items[0].name = "Changed".into(),
                4 => after.owner_id = Uuid::new_v4(),
                5 => browser.cancel_edit(),
                _ => (),
            }
            assert!(browser.receive(request, Some(&[after]), scenario != 6).is_none());
            assert!(!browser.edit_busy());
        }
        let inner = listing(agent, data.folders[0].id);
        let page = snapshot(&mut browser, &inner);
        let request = begin_edit(
            &mut browser,
            json!({"action":"new_folder","token":page["create_folder"],"name":"Folder"}),
        );
        let mut restricted = data.clone();
        restricted.folders[0].type_default = 50;
        assert!(browser.receive(request, Some(&[restricted]), true).is_none());
        assert!(!browser.edit_busy());
    }

    #[test]
    fn edit_writes_once_and_confirms_exact_readback() {
        let (agent, root) = (Uuid::new_v4(), Uuid::new_v4());
        let mut browser = Browser::default();
        browser.init(agent, root);
        let data = listing(agent, root);
        for scenario in 0..3 {
            let page = snapshot(&mut browser, &data);
            let input = if scenario == 2 {
                json!({"action":"new_folder","token":page["create_folder"],"name":"Updated"})
            } else {
                json!({"action":"rename","token":page["rows"][scenario]["rename"],"name":"Updated"})
            };
            let proof = begin_edit(&mut browser, input.clone());
            assert!(browser.prepare_edit(root, &input).is_err());
            let read = Some(std::slice::from_ref(&data));
            assert!(browser.receive(proof.wrapping_add(1), read, true).is_none());
            let Some(NetCommand::EditInventory { request, change }) = browser.receive(proof, read, true) else {
                panic!("expected change")
            };
            assert!(browser.receive(proof, read, true).is_none());
            assert_eq!(change.operations.len(), 1);
            let mut reply = Reply {
                contents: vec![data.clone()],
                folders: vec![],
                moves_queued: false,
                refresh: vec![root],
                copies: vec![],
                removed: vec![],
                created: HashMap::new(),
            };
            assert!(!browser.edit.as_ref().expect("in flight").confirmed(agent, &reply));
            match &change.operations[0] {
                Operation::Patch { id, folder, body } => {
                    assert_eq!(body["name"].to_string_value(), "Updated");
                    if *folder {
                        assert!(change.known.folders.contains_key(id));
                        reply.contents[0].folders[0].name = "Updated".into();
                    } else {
                        assert!(change.known.items.contains_key(id));
                        reply.contents[0].items[0].name = "Updated".into();
                    }
                }
                Operation::Folder { id, parent, name, .. } => {
                    let actual = Uuid::new_v4();
                    reply.created.insert(*id, actual);
                    reply.contents[0].folders.push(InvFolder {
                        id: actual,
                        parent: *parent,
                        name: name.clone(),
                        type_default: -1,
                        ..Default::default()
                    });
                }
                _ => panic!("unexpected operation"),
            }
            assert!(browser.edited(Uuid::new_v4(), Some(&reply)).is_none());
            assert!(browser.edit_busy());
            assert!(browser.edited(request, Some(&reply)).is_some());
            assert!(browser.edited(request, Some(&reply)).is_none());
            assert_eq!(browser.edit.as_ref().expect("done").result()["confirmed"], true);
        }
    }

    #[test]
    fn declared_properties_do_not_assume_ownership_or_resolve_links() {
        let agent = Uuid::new_v4();
        let mut item = InvItem {
            asset_type: 6,
            creator: agent,
            owner: Uuid::new_v4(),
            desc: "x".repeat(500),
            owner_mask: perm::TRANSFER | perm::MODIFY,
            group_mask: perm::COPY,
            next_owner_mask: perm::TRANSFER,
            ..Default::default()
        };
        let data = ItemProperties::from_item(&item, agent).expect("object").visible();
        assert_eq!(data["description"].as_str().expect("text").len(), 255);
        assert_eq!(data["created_by_you"], true);
        assert_eq!(data["owned_by_you"], false);
        // Search filters use the agent's actual rights even where the
        // displayed owner and group columns grant additional permissions.
        assert_eq!(data["held"], json!({"copy":false,"modify":false,"transfer":false}));
        assert_eq!(data["permissions"]["owner"], json!({"copy":false, "modify":true, "transfer":true}));
        assert_eq!(data["permissions"]["group"]["copy"], true);
        assert_eq!(data["permissions"]["everyone"]["copy"], false);
        assert_eq!(data["permissions"]["next_owner"]["modify"], false);
        assert_eq!(data["permissions"]["next_owner"]["transfer"], true);
        for id in [item.creator, item.owner] {
            assert!(!data.to_string().contains(&id.to_string()));
        }
        item.owner = agent;
        item.group_owned = true;
        assert_eq!(ItemProperties::from_item(&item, agent).expect("group").owned_by_you, Some(false));
        item.everyone_mask = perm::TRANSFER;
        assert_eq!(ItemProperties::from_item(&item, agent).expect("group").held, perm::TRANSFER);
        item.group_owned = false;
        let full = perm::COPY | perm::MODIFY | perm::TRANSFER;
        for missing in [0, perm::COPY, perm::MODIFY, perm::TRANSFER] {
            item.owner_mask = full & !missing;
            assert_eq!(ItemProperties::from_item(&item, agent).expect("owner").held, item.owner_mask);
        }
        for ty in [2, 24, 25] {
            item.asset_type = ty;
            assert!(ItemProperties::from_item(&item, agent).is_none());
        }
    }

    #[test]
    fn browser_ignores_stale_and_foreign_reads_and_redacts_ids() {
        let mut browser = Browser::default();
        let (owner, root, child, item, asset) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        browser.init(owner, root);
        browser.current = Some(root);
        let mut contents = FolderContents {
            folder_id: root,
            owner_id: owner,
            version: 1,
            folders: vec![InvFolder {
                id: child,
                parent: root,
                name: "Demo".into(),
                ..Default::default()
            }],
            items: vec![InvItem {
                id: item,
                asset_id: asset,
                parent: root,
                name: "Book".into(),
                asset_type: 7,
                owner,
                desc: "Read me".into(),
                owner_mask: perm::COPY,
                created_at: 1700000000,
                favorite: true,
                favorite_known: true,
                ..Default::default()
            }],
        };
        browser.pending = Some((1, Instant::now()));
        browser.receive_page(2, Some(std::slice::from_ref(&contents)), true);
        assert!(browser.pending.is_some());
        browser.receive_page(1, Some(std::slice::from_ref(&contents)), false);
        assert!(browser.failed && browser.rows.is_empty());
        contents.owner_id = Uuid::new_v4();
        browser.pending = Some((3, Instant::now()));
        browser.receive_page(3, Some(std::slice::from_ref(&contents)), true);
        assert!(browser.failed && browser.rows.is_empty());
        contents.owner_id = owner;
        browser.pending = Some((4, Instant::now()));
        browser.receive_page(4, Some(&[contents]), true);
        let page = browser.page(root, &json!({})).expect("valid");
        assert_eq!(page["rows"][0]["kind"], "Folder");
        assert_eq!(page["rows"][1]["kind"], "Notecard");
        assert!(page["rows"][0]["favorite"].is_null());
        assert!(page["rows"][0]["created_at"].is_null());
        assert!(page["rows"][0]["properties"].is_null());
        let properties = &page["rows"][1]["properties"];
        assert_eq!(properties["owned_by_you"], true);
        assert_eq!(properties["description"], "Read me");
        assert_eq!(properties["permissions"]["owner"]["copy"], true);
        assert_eq!(properties["permissions"]["owner"]["transfer"], false);
        assert_eq!(page["rows"][1]["favorite"], true);
        assert_eq!(page["rows"][1]["created_at"], 1700000000);
        for id in [owner, root, child, item, asset] {
            assert!(!page.to_string().contains(&id.to_string()));
        }
        assert_eq!(browser.page(root, &json!({"query":"BOO"})).expect("filter")["count"], 1);
    }
}
