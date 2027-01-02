//! Resident-to-resident distribution. Only the receiver can verify delivery.
use super::{CHANGE_WAIT, Class, Duration, ToolSpec, Value, json};
use crate::binding::DISTRIBUTION;

fn resolve() -> Value {
    json!({
        "type":"object","additionalProperties":false,
        "properties":{"avatar_id":{"type":"string","format":"uuid"},"name":{"type":"string","minLength":1,"maxLength":128}},
        "description":"Provide exactly one of avatar_id or name."
    })
}
fn offer() -> Value {
    json!({
        "type":"object","additionalProperties":false,
        "properties":{"avatar_id":{"type":"string","format":"uuid"},"id":{"type":"string","format":"uuid"},"allow_no_copy":{"type":"boolean","default":false,"description":"Explicitly authorize losing any transferable no-copy originals in the item or folder. Leave unset to reject offers containing protected originals."}},
        "required":["avatar_id","id"]
    })
}
fn list() -> Value {
    json!({"type":"object","additionalProperties":false,"properties":{"transaction_id":{"type":"string","format":"uuid"}}})
}
fn respond() -> Value {
    json!({
        "type":"object","additionalProperties":false,
        "properties":{"offer_id":{"type":"integer","minimum":1},"transaction_id":{"type":"string","format":"uuid"},"accept":{"type":"boolean"}},
        "required":["offer_id","transaction_id","accept"]
    })
}

pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "avatar_resolve",
        description: "Resolve one exact cached account name (not display name), or a resident UUID. Retry not_ready while the viewer fetches a UUID's name. No anonymous or hidden names.",
        class: Some(Class::Read),
        also: None,
        group: DISTRIBUTION,
        schema: resolve,
        wait: Duration::ZERO,
    },
    ToolSpec {
        name: "inventory_offer",
        description: "Offer a transferable inventory item or fully loaded eligible folder to one resolved avatar by UUID. No-copy originals require allow_no_copy=true after the loss warning and native confirmation in interactive mode. Queued is not delivered. Match transaction_id on the receiving session with inventory_offers_list, check the sender inventory for originals and consult assistant_operation_status with the original request ID. Never automatically retry uncertain gifts.",
        class: Some(Class::Move),
        also: Some(Class::Interact),
        group: DISTRIBUTION,
        schema: offer,
        wait: CHANGE_WAIT,
    },
    ToolSpec {
        name: "inventory_offers_list",
        description: "Recent resident gifts, newest first. Check from_id and transaction_id against the controlled sender, status kept and in_inventory true on the recipient. A missing record does not prove non-delivery.",
        class: Some(Class::Read),
        also: None,
        group: DISTRIBUTION,
        schema: list,
        wait: Duration::ZERO,
    },
    ToolSpec {
        name: "inventory_offer_respond",
        description: "Keep or decline a pending resident gift by local offer_id and matching transaction_id. Declining can trash a delivered item. Verify using inventory_offers_list.",
        class: Some(Class::Trash),
        also: Some(Class::Interact),
        group: DISTRIBUTION,
        schema: respond,
        wait: CHANGE_WAIT,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distribution_writes_require_receipts_and_session_binding() {
        for spec in TOOLS {
            assert!(spec.bound());
            let schema = spec.input_schema();
            assert_eq!(schema["additionalProperties"], false);
            assert_eq!(
                schema["required"]
                    .as_array()
                    .is_some_and(|args| args.contains(&json!("client_request_id"))),
                spec.changes()
            );
            assert_eq!(spec.needs_client_request_id(), spec.changes());
        }
    }
}
