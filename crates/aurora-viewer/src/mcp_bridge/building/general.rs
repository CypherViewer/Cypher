//! Native General-tab ownership, group, sale and sharing controls.
use super::*;
use crate::build::edits::{CLICK_ACTION_BUY, CLICK_ACTION_TOUCH, FLAGS_INCLUDE_IN_SEARCH};
use aurora_net::build::{ObjectProps, perm, perm_field};

const GROUP_DEED: u64 = 1 << 36;
const GROUP_MANIPULATE: u64 = 1 << 38;
const GROUP_SET_SALE: u64 = 1 << 39;
const SHARE_BITS: u32 = perm::COPY | perm::MODIFY | perm::MOVE;

pub(super) fn handles(action: &str) -> bool {
    matches!(
        action,
        "sale" | "include_in_search" | "group" | "deed_to_group" | "group_share" | "everyone_move" | "everyone_copy"
    )
}

fn group_power(world: &World, props: &ObjectProps, power: u64) -> bool {
    !props.group_id.is_nil()
        && (props.owner_id.is_nil() || props.owner_id == props.group_id)
        && world.groups.group(&props.group_id).is_some_and(|group| group.powers & power != 0)
}

pub(super) fn allowed(world: &World, target: &Target, props: &ObjectProps, action: &str) -> bool {
    if target.idx != target.root_idx
        || !world.rlva_can_edit(target.idx)
        || crate::build::contents_drop::linkset(world, target.idx).is_none_or(|(_, worn)| worn)
    {
        return false;
    }
    let own = props.owner_id == world.agent_id;
    match action {
        "sale" | "include_in_search" => own || group_power(world, props, GROUP_SET_SALE),
        "group" | "deed_to_group" => own,
        "group_share" | "everyone_move" | "everyone_copy" => own || group_power(world, props, GROUP_MANIPULATE),
        _ => false,
    }
}

#[derive(Debug, Clone)]
pub(super) enum Readback {
    Sale {
        owner: Uuid,
        sale_type: u8,
        price: i32,
        click: Option<(u8, u64)>,
    },
    Search {
        include: bool,
        previous_serial: u64,
    },
    Group {
        owner: Uuid,
        group: Uuid,
    },
    Deed {
        group: Uuid,
    },
    Mask {
        owner: Uuid,
        field: u8,
        mask: u32,
        wanted: u32,
    },
}

impl Readback {
    pub(super) fn seen(&self, objects: &Objects, world: &World, object: Uuid) -> bool {
        let native = world.objects.index_of_uuid(&object).and_then(|idx| world.objects.get(idx));
        if let Self::Search { include, previous_serial } = self {
            return native
                .is_some_and(|o| o.full_update_serial != *previous_serial && (o.update_flags & FLAGS_INCLUDE_IN_SEARCH != 0) == *include);
        }
        let Some(props) = objects.permissions(object) else { return false };
        match self {
            Self::Sale {
                owner,
                sale_type,
                price,
                click,
            } => {
                props.owner_id == *owner
                    && props.sale_type == *sale_type
                    && props.sale_price == *price
                    && click
                        .is_none_or(|(action, serial)| native.is_some_and(|o| o.full_update_serial != serial && o.click_action == action))
            }
            Self::Group { owner, group } => props.owner_id == *owner && props.group_id == *group,
            Self::Deed { group } => props.group_id == *group && (props.owner_id.is_nil() || props.owner_id == *group),
            Self::Mask {
                owner,
                field,
                mask,
                wanted,
            } => {
                let current = if *field == perm_field::GROUP {
                    props.group_mask
                } else {
                    props.everyone_mask
                };
                props.owner_id == *owner && current & mask == *wanted
            }
            Self::Search { .. } => false,
        }
    }
}

impl Building {
    pub(super) fn plan_general(
        &self,
        args: &Map<String, Value>,
        action: &str,
        objects: &Objects,
        cx: &Ctx,
        now: Instant,
        at_send: bool,
    ) -> Result<Planned, ToolError> {
        let world = world(cx)?;
        if args.len() != 4 || !args.contains_key("value") {
            return Err(invalid("General edits require object_id, revision, action and value"));
        }
        let target = self.editable(objects, cx, args, now, at_send, EditAuthority::General)?;
        let props = objects
            .permissions(target.object)
            .ok_or_else(|| stale("read build_object_get with permissions=true first"))?;
        let revision = text(args, "revision")?;
        if !self
            .revisions
            .iter()
            .any(|r| r.id == revision && r.permissions == Some(PermissionStamp::from_props(props)))
        {
            return Err(stale("request a fresh revision with permissions=true"));
        }
        if !allowed(world, &target, props, action) {
            return Err(not_allowed("native General property permissions refuse this action"));
        }
        let native = world.objects.get(target.idx).ok_or_else(|| stale("object left the region"))?;
        if native.full_update_serial == 0 || native.pcode != aurora_prim::params::LL_PCODE_VOLUME {
            return Err(not_allowed("General edits require a received volume root"));
        }
        let handle = target.handle;
        let id = target.local_id;
        let local_ids = vec![id];
        let value = &args["value"];
        let mut followups = Vec::new();
        let (command, readback) = match action {
            "sale" => {
                let sale = known(value, &["type", "price"])?;
                let kind = text(sale, "type")?;
                let sale_type = match kind {
                    "none" => 0,
                    "original" => 1,
                    "copy" => 2,
                    "contents" => 3,
                    _ => return Err(invalid("unknown sale type")),
                };
                let price = sale
                    .get("price")
                    .and_then(Value::as_i64)
                    .and_then(|price| i32::try_from(price).ok())
                    .filter(|price| *price >= 0)
                    .ok_or_else(|| invalid("give a nonnegative sale price"))?;
                if sale_type != 0 && (props.owner_mask & perm::TRANSFER == 0 || sale_type == 2 && props.owner_mask & perm::COPY == 0) {
                    return Err(not_allowed("sale requires owner Transfer and Copy for copy sales"));
                }
                let click = if crate::build::can_modify(world, target.idx)
                    && matches!(native.click_action, CLICK_ACTION_BUY | CLICK_ACTION_TOUCH)
                    && (props.sale_type != 0) != (sale_type != 0)
                {
                    let click = if sale_type != 0 { CLICK_ACTION_BUY } else { CLICK_ACTION_TOUCH };
                    followups.push(BuildCmd::SetClickAction {
                        handle,
                        local_ids: vec![id],
                        action: click,
                    });
                    Some((click, native.full_update_serial))
                } else {
                    None
                };
                (
                    BuildCmd::SetSaleInfo {
                        handle,
                        local_ids,
                        sale_type,
                        price,
                    },
                    Readback::Sale {
                        owner: props.owner_id,
                        sale_type,
                        price,
                        click,
                    },
                )
            }
            "include_in_search" => {
                let include = value.as_bool().ok_or_else(|| invalid("give true or false"))?;
                let flags = native.update_flags;
                followups.push(BuildCmd::SetIncludeInSearch {
                    handle,
                    local_ids,
                    include,
                });
                (
                    BuildCmd::SetFlags {
                        handle,
                        local_id: id,
                        physics: flags & FLAGS_USE_PHYSICS != 0,
                        temporary: flags & FLAGS_TEMPORARY_ON_REZ != 0,
                        phantom: flags & FLAGS_PHANTOM != 0,
                    },
                    Readback::Search {
                        include,
                        previous_serial: native.full_update_serial,
                    },
                )
            }
            "group" | "deed_to_group" => {
                let group = value
                    .as_str()
                    .and_then(|id| Uuid::parse_str(id).ok())
                    .ok_or_else(|| invalid("give an exact group UUID"))?;
                if !group.is_nil() && world.groups.group(&group).is_none() {
                    return Err(not_allowed("group membership is required"));
                }
                if action == "deed_to_group" {
                    if group.is_nil()
                        || props.group_id != group
                        || props.owner_mask & perm::TRANSFER == 0
                        || props.group_mask & perm::MOVE == 0
                        || !world
                            .groups
                            .group(&group)
                            .is_some_and(|membership| membership.powers & GROUP_DEED != 0)
                    {
                        return Err(not_allowed("deed requires the assigned group, Transfer, group Move and deed power"));
                    }
                    (
                        BuildCmd::SetOwner {
                            handle,
                            local_ids,
                            owner_id: Uuid::nil(),
                            group_id: group,
                        },
                        Readback::Deed { group },
                    )
                } else {
                    (
                        BuildCmd::SetGroup {
                            handle,
                            local_ids,
                            group_id: group,
                        },
                        Readback::Group {
                            owner: props.owner_id,
                            group,
                        },
                    )
                }
            }
            "group_share" | "everyone_move" | "everyone_copy" => {
                let set = value.as_bool().ok_or_else(|| invalid("give true or false"))?;
                let (field, mask, permitted) = match action {
                    "group_share" => (perm_field::GROUP, SHARE_BITS, props.owner_mask & SHARE_BITS == SHARE_BITS),
                    "everyone_move" => (perm_field::EVERYONE, perm::MOVE, props.owner_mask & perm::MOVE != 0),
                    _ => (
                        perm_field::EVERYONE,
                        perm::COPY,
                        props.owner_mask & (perm::COPY | perm::TRANSFER) == (perm::COPY | perm::TRANSFER),
                    ),
                };
                if set && !permitted {
                    return Err(not_allowed("owner permission bits do not allow this grant"));
                }
                (
                    BuildCmd::SetPermissions {
                        handle,
                        local_ids,
                        field,
                        set,
                        mask,
                    },
                    Readback::Mask {
                        owner: props.owner_id,
                        field,
                        mask,
                        wanted: if set { mask } else { 0 },
                    },
                )
            }
            _ => return Err(invalid("unknown General edit")),
        };
        if !world.rlva_allows_build(&command) || followups.iter().any(|command| !world.rlva_allows_build(command)) {
            return Err(not_allowed("RLVa refuses General property edit"));
        }
        let summary = aurora_i18n::tr!(
            "fs-mcp-ask-build-edit",
            object = label(world, &props.name),
            action = action.to_owned()
        );
        Ok(build_work(
            Send {
                tool: EDIT,
                object: target.object,
                command,
                followups,
                expect: Expect::General(readback),
            },
            summary.to_string(),
            json!({"object_id":target.object,"action":action,"value":value}),
        ))
    }
}
