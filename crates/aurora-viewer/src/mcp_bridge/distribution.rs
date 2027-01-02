//! Distribution uses the same share preflight, outgoing queue and resident
//! gift cards as the Inventory and Chat windows. An outbound receipt only
//! proves local dispatch. Verify against the recipient's inventory.
use super::changes::{Planned, Work};
use super::tools::{Ctx, err, uuid_arg};
use crate::world::World;
use crate::world::inventory::actions;
use crate::world::inventory_offers::{Answer, Offer};
use crate::world::names::NameScope;
use aurora_net::NetCommand;
use folderstorm_mcp_bridge::{ErrorCode, ToolError};
use serde_json::{Value, json};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub enum Distribution {
    Give { avatar: Uuid, id: Uuid, bucket: Vec<u8> },
    Respond { offer: u64, accept: bool },
}

fn invalid(message: &str) -> ToolError {
    err(ErrorCode::InvalidArguments, message)
}

fn required(args: &Value, key: &str) -> Result<Uuid, ToolError> {
    uuid_arg(args, key)?
        .filter(|id| !id.is_nil())
        .ok_or_else(|| invalid("expected a non-nil UUID"))
}

pub(super) fn resident_visible(world: &World, id: Uuid) -> bool {
    !world.rlva.has("shownearby") && world.social.avatar_names.shows(NameScope::World, &id) && world.rlva_names_giver(id, false)
}

fn resolve(world: &World, args: &Value) -> Result<Value, ToolError> {
    let names = &world.social.avatar_names;
    let id = match (args.get("avatar_id"), args.get("name")) {
        (Some(_), None) => required(args, "avatar_id")?,
        (None, Some(Value::String(name))) if !name.trim().is_empty() && name.chars().count() <= 128 => names
            .find_id_by_name(&name.replace('.', " "))
            .ok_or_else(|| err(ErrorCode::NotFound, "account name is not cached or visible; supply its UUID"))?,
        _ => return Err(invalid("give either avatar_id or an exact account name")),
    };
    if !resident_visible(world, id) {
        return Err(err(ErrorCode::NotFound, "account name is not cached or visible; supply its UUID"));
    }
    // Queue the ordinary name lookup on a cache miss. Never use a display
    // alias for identity or a stand-in for a hidden resident.
    names.want(&id);
    let account = names
        .raw(&id)
        .filter(|n| !n.legacy_first.is_empty())
        .ok_or_else(|| err(ErrorCode::NotReady, "resident name pending or unknown"))?;
    Ok(json!({"avatar_id":id.to_string(),"name":account.user_name(),"self":id==world.agent_id}))
}

fn offer_row(world: &World, offer: &Offer) -> Value {
    let inv = &world.inventory;
    let id = offer.object;
    let present = !id.is_nil()
        && (inv.items.contains_key(&id) || inv.folders.contains_key(&id))
        && actions::under(inv, id, inv.root)
        && !actions::in_type(inv, id, 14);
    let named = offer.named && resident_visible(world, offer.from);
    json!({
        "offer_id": (offer.id!=0).then_some(offer.id),
        "from_id": named.then(||offer.from.to_string()),
        "transaction_id":offer.transaction.to_string(), "asset_type":offer.asset_type,
        "name":if offer.asset_type==2 { super::tools::CALLING_CARD_NAME.to_owned() } else { super::objects::shown(world,&offer.item) },
        "status":match offer.answer { Answer::Pending=>"pending", Answer::Kept=>"kept", Answer::Rejected=>"declined" },
        "delivered_id":(offer.answer==Answer::Kept && present).then(||id.to_string()),
        "in_inventory":present,
        "requires_confirmation":offer.requires_confirmation
    })
}

pub(super) fn read(tool: &str, args: &Value, cx: &Ctx) -> Result<Value, ToolError> {
    let world = cx.objects.world.ok_or_else(|| err(ErrorCode::NotReady, "world unavailable"))?;
    if tool == "avatar_resolve" {
        super::changes::known(args, &["name", "avatar_id"])?;
        return resolve(world, args);
    }
    super::changes::known(args, &["transaction_id"])?;
    let tx = args.get("transaction_id").map(|_| required(args, "transaction_id")).transpose()?;
    let records = &world.inventory_offers;
    let mut offers: Vec<_> = records
        .list
        .iter()
        .chain(&records.auto_kept)
        .filter(|o| tx.is_none_or(|t| t == o.transaction))
        .collect();
    offers.sort_unstable_by_key(|o| std::cmp::Reverse(o.notification));
    let truncated = offers.len() > 100;
    let rows: Vec<_> = offers.into_iter().take(100).map(|o| offer_row(world, o)).collect();
    Ok(json!({"offers":rows,"truncated":truncated}))
}

fn response_args(args: &Value) -> Result<(u64, Uuid, bool), ToolError> {
    let id = args["offer_id"]
        .as_u64()
        .filter(|id| *id > 0)
        .ok_or_else(|| invalid("positive offer_id required"))?;
    let tx = required(args, "transaction_id")?;
    let accept = args["accept"].as_bool().ok_or_else(|| invalid("accept must be boolean"))?;
    Ok((id, tx, accept))
}

pub(super) fn plan(tool: &str, args: &Value, cx: &Ctx) -> Result<Planned, ToolError> {
    let world = cx.objects.world.ok_or_else(|| err(ErrorCode::NotReady, "world unavailable"))?;
    let (work, summary) = if tool == "inventory_offer" {
        super::changes::known(args, &["avatar_id", "id", "allow_no_copy"])?;
        let avatar = required(args, "avatar_id")?;
        let id = required(args, "id")?;
        if avatar == world.agent_id || !resident_visible(world, avatar) || !world.rlva.allows("share", &avatar.to_string()) {
            return Err(err(ErrorCode::NotAllowed, "recipient unavailable or sharing restricted"));
        }
        let recipient = resolve(world, &json!({"avatar_id":avatar.to_string()}))?;
        super::changes::marketplace_guard(cx.inv, [id])?;
        let worn = crate::ui::appearance::items::worn_labels(world).into_keys().collect();
        let bucket = actions::offer_for_residents(cx.inv, id, &worn, 1).map_err(|reason| err(ErrorCode::NotAllowed, reason))?;
        let allow_no_copy = match args.get("allow_no_copy") {
            None => false,
            Some(Value::Bool(value)) => *value,
            _ => return Err(invalid("allow_no_copy must be boolean")),
        };
        let no_copy = actions::offer_has_no_copy(cx.inv, &bucket);
        let name = super::objects::shown(world, &actions::name(cx.inv, id));
        let recipient_name = recipient["name"].as_str().unwrap_or_default().to_owned();
        let loss_warning = || {
            aurora_i18n::tr!(
                "fs-mcp-give-original-warning",
                item = name.clone(),
                recipient = recipient_name.clone()
            )
        };
        if no_copy && !allow_no_copy {
            return Err(err(
                ErrorCode::NotAllowed,
                format!("{} Confirm the loss by setting allow_no_copy=true.", loss_warning()),
            ));
        }
        let summary = if allow_no_copy {
            loss_warning()
        } else {
            format!("{} {} → {}", aurora_i18n::tr!("ui-inventory-dialogs-give"), name, recipient_name)
        };
        (Distribution::Give { avatar, id, bucket }, summary)
    } else {
        super::changes::known(args, &["offer_id", "transaction_id", "accept"])?;
        let (offer, tx, accept) = response_args(args)?;
        let record = world
            .inventory_offers
            .get(offer)
            .filter(|v| v.transaction == tx && v.answer == Answer::Pending)
            .ok_or_else(|| err(ErrorCode::NotFound, "matching pending offer not found"))?;
        if record.requires_confirmation || !record.named || !resident_visible(world, record.from) {
            return Err(err(ErrorCode::NotAllowed, "this gift requires review in the viewer"));
        }
        let label = if accept {
            aurora_i18n::tr!("ui-notifications-keep")
        } else {
            aurora_i18n::tr!("ui-gift-moment-decline")
        };
        let summary = format!("{} {}", label, super::objects::shown(world, &record.item));
        (Distribution::Respond { offer, accept }, summary)
    };
    Ok(Planned {
        work: Work::Distribution(work),
        summary,
        reply: Value::Null,
        created: None,
    })
}

impl Distribution {
    pub(crate) fn dispatch(self, world: &mut World) -> Result<(Vec<NetCommand>, Value), ToolError> {
        match self {
            Self::Give { avatar, id, bucket } => {
                let context = world.inventory_offer_context(avatar);
                let session = world.login.as_ref().map(|login| login.session_id);
                let command = world
                    .inventory
                    .begin_offer(session, avatar, id, bucket, context)
                    .map_err(|reason| err(ErrorCode::NotReady, reason.text()))?;
                let reply = match &command {
                    NetCommand::OfferInventory { id: tx, .. } => json!({"state":"queued","queued":true,"transaction_id":tx.to_string(),
                        "from_id":world.agent_id.to_string(),"avatar_id":avatar.to_string(),"id":id.to_string()}),
                    _ => json!({"state":"checking_original","queued":true,"id":id.to_string()}),
                };
                Ok((vec![command], reply))
            }
            Self::Respond { offer, accept } => {
                let commands = world.answer_inventory_offer(offer, accept);
                let record = world
                    .inventory_offers
                    .get(offer)
                    .ok_or_else(|| err(ErrorCode::NotFound, "offer expired"))?;
                Ok((commands, offer_row(world, record)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resident_lookup_and_gift_preflight_use_real_demo_permissions() {
        use super::super::building_tests::{ctx, plaza};
        let mut world = plaza();
        let id = Uuid::from_u128(0xa001);
        world.social.avatar_names.on_legacy(id, "Test", "Resident");
        let cx = ctx(&world);
        let named = read("avatar_resolve", &json!({"name":"test"}), &cx).expect("cached name");
        assert_eq!(named["avatar_id"], id.to_string());
        assert!(resolve(&world, &json!({"name":"test","avatar_id":id})).is_err());
        let send = |item: u128, allow_no_copy: bool| {
            plan(
                "inventory_offer",
                &json!({"avatar_id":id.to_string(),"id":Uuid::from_u128(item).to_string(),"allow_no_copy":allow_no_copy}),
                &cx,
            )
        };
        assert!(matches!(
            send(8100, false).expect("ordinary demo object").work,
            Work::Distribution(Distribution::Give { .. })
        ));
        assert!(send(8109, false).is_err(), "copy-protected original requires opt-in");
        let protected = send(8109, true).expect("transferable original");
        assert!(matches!(protected.work, Work::Distribution(Distribution::Give { .. })));
        assert!(protected.summary.to_lowercase().contains("test"));
        assert!(send(8110, false).is_err(), "non-transferable object");
        assert!(send(8110, true).is_err(), "opt-in cannot bypass Transfer");
        assert!(send(8000, true).is_err(), "folder containing non-transferable entries");
        world.inventory.remove(&[Uuid::from_u128(8110), Uuid::from_u128(8113)]);
        let cx = ctx(&world);
        let mixed = |allow_no_copy| {
            plan(
                "inventory_offer",
                &json!({"avatar_id":id,"id":Uuid::from_u128(8000),"allow_no_copy":allow_no_copy}),
                &cx,
            )
        };
        assert!(mixed(false).is_err(), "folder includes a no-copy original");
        assert!(mixed(true).is_ok(), "loaded mixed Copy folder with Transfer");
    }

    #[test]
    fn no_copy_gift_asks_in_interactive_mode_and_cancellation_keeps_original() {
        use super::super::building_tests::{ctx, plaza};
        use super::super::desk::{Bake, Desk};
        use folderstorm_mcp_bridge::{Class, Level, Permissions, server::Pending};

        let mut world = plaza();
        let avatar = Uuid::from_u128(0xa001);
        let original = Uuid::from_u128(8109);
        let copyable = Uuid::from_u128(8100);
        world.social.avatar_names.on_legacy(avatar, "Test", "Resident");
        let args = json!({"avatar_id":avatar,"id":original,"allow_no_copy":true,"client_request_id":"gift-original"});
        let now = std::time::Instant::now();
        let mut permissions = Permissions::default();
        for class in Class::ALL {
            permissions.set(class, Level::Allow);
        }
        let mut desk = Desk::default();
        desk.set_permissions(permissions);
        let (request, answer) = Pending::detached("inventory_offer", args, false, None);
        desk.take(request, &ctx(&world), now);
        let question = desk.question(now).expect("loss confirmation even on Allow");
        assert!(question.summary.contains("no-copy"));
        desk.decide(question.number, false);
        let idle = Bake {
            outfit_change_pending: false,
            cof_version: 0,
            appearance_cof_version: 0,
            server_bakes: true,
        };
        assert!(desk.tick(&idle, now).is_empty());
        assert!(answer.try_recv().expect("cancelled").is_err());
        assert!(world.inventory.items.contains_key(&original));

        // The confirmed plan uses the native sender's protected-original queue.
        // A real simulator receipt is needed before the original disappears.
        let args = json!({"avatar_id":avatar,"id":original,"allow_no_copy":true});
        let planned = plan("inventory_offer", &args, &ctx(&world)).expect("confirmed original");
        let Work::Distribution(gift @ Distribution::Give { .. }) = planned.work else {
            panic!("expected planned gift");
        };
        world.login = crate::demo::events().into_iter().find_map(|event| match event {
            aurora_net::NetEvent::LoggedIn(login) => Some(login),
            _ => None,
        });
        let session = world.login.as_ref().map(|login| login.session_id);
        let duplicate = gift.clone();
        let (mut commands, response) = gift.dispatch(&mut world).expect("native offer");
        assert_eq!(commands.len(), 1);
        let NetCommand::OfferInventory {
            receipt, id: transaction, ..
        } = commands.pop().expect("command")
        else {
            panic!("expected queued offer");
        };
        assert_eq!(response["state"], "queued");
        assert_eq!(response["queued"], true);
        assert_eq!(response["transaction_id"], json!(transaction));
        receipt.send(aurora_net::InventoryOfferStatus::Transmitted).expect("transmit");
        assert!(world.inventory.poll_offers(session).is_empty());
        assert!(world.inventory.items.contains_key(&original));
        assert!(duplicate.dispatch(&mut world).is_err());
        receipt.send(aurora_net::InventoryOfferStatus::Acknowledged).expect("ack");
        assert_eq!(world.inventory.poll_offers(session).len(), 1);
        assert!(!world.inventory.items.contains_key(&original));
        assert!(world.inventory.items.contains_key(&copyable));
    }

    #[test]
    fn delivery_is_matched_by_transaction_and_verified_against_the_recipient_model() {
        use super::super::building_tests::{ctx, plaza};
        let mut world = plaza();
        let tx = Uuid::new_v4();
        let object = Uuid::from_u128(8100);
        world.inventory_offers.list.push(Offer {
            id: 1,
            notification: 2,
            transaction: tx,
            requires_confirmation: false,
            from: Uuid::from_u128(0xa001),
            item: "Gift".into(),
            object,
            asset_type: 6,
            answer: Answer::Pending,
            named: true,
        });
        let query = json!({"transaction_id":tx.to_string()});
        let list = |w: &World| read("inventory_offers_list", &query, &ctx(w)).expect("offers");
        assert!(list(&world)["offers"][0]["delivered_id"].is_null(), "pending is not proof");
        let stale = json!({"offer_id":1,"transaction_id":Uuid::new_v4().to_string(),"accept":true});
        assert!(plan("inventory_offer_respond", &stale, &ctx(&world)).is_err());
        world.inventory_offers.list[0].answer = Answer::Kept;
        assert_eq!(list(&world)["offers"][0]["delivered_id"], object.to_string());
        world.inventory_offers.list[0].object = Uuid::new_v4();
        assert_eq!(list(&world)["offers"][0]["in_inventory"], false, "acceptance alone is not delivery");
    }

    #[test]
    fn answer_requires_an_exact_offer_transaction_pair_and_explicit_boolean() {
        let tx = Uuid::new_v4();
        let valid = json!({"offer_id":23,"transaction_id":tx.to_string(),"accept":false});
        assert_eq!(response_args(&valid).expect("valid decline"), (23, tx, false));
        for (key, bad) in [
            ("transaction_id", json!(Uuid::nil().to_string())),
            ("transaction_id", json!("invalid")),
            ("offer_id", json!(0)),
            ("offer_id", json!(-1)),
            ("accept", json!("false")),
            ("accept", Value::Null),
        ] {
            let mut request = valid.clone();
            request[key] = bad;
            assert!(response_args(&request).is_err());
        }
    }
}
