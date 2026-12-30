//! The sidecar's own tools (folderstorm/plans/mcp-routing.md, section 2):
//! `viewer_list` and `viewer_select`, answered by the sidecar itself, never
//! sent to a viewer, and needing no permission class. With the viewers'
//! catalogue (`protocol`) and the host controller's (`controller`), every
//! name `tools/list` gives.

use folderstorm_mcp_bridge::{controller, protocol};
use serde_json::{Value, json};

/// A tool the sidecar answers itself.
pub struct LocalTool {
    pub name: &'static str,
    pub description: &'static str,
    pub schema: fn() -> Value,
}

fn no_arguments() -> Value {
    json!({"type": "object", "properties": {}, "additionalProperties": false})
}

fn select_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "profile": {"type": "string", "description": "The viewer's profile, as viewer_list gives it (\"main\" for the main profile)."},
            "viewer_session": {"type": "string", "description": "An exact login from viewer_list: refused when that viewer is on another login now."},
            "pid": {"type": "integer", "minimum": 1, "description": "The viewer's process number, from viewer_list."}
        },
        "minProperties": 1,
        "maxProperties": 1,
        "additionalProperties": false
    })
}

fn launch_schema() -> Value {
    json!({"type": "object", "properties": {
        "demo": {"type": "boolean", "description": "Start the offline demo."},
        "account": {"type":"string","minLength":1,"maxLength":64,"description":"Exact saved username on the selected grid. Requires login_saved. Allows another viewer alongside running accounts."},
        "login_saved": {"type": "boolean", "description": "Explicitly request login with a previously saved account."}
    }, "additionalProperties": false})
}

fn dispatch_schema() -> Value {
    let names: Vec<_> = protocol::all().map(|t| t.name).collect();
    json!({"type":"object","properties":{"calls":{"type":"array","minItems":1,"maxItems":8,"items":{
        "type":"object","properties":{"viewer_session":{"type":"string","minLength":1},"tool":{"type":"string","enum":names},"arguments":{"type":"object"}},
        "required":["viewer_session","tool","arguments"],"additionalProperties":false
    }}},"required":["calls"],"additionalProperties":false})
}

pub const LOCAL_TOOLS: &[LocalTool] = &[
    LocalTool {
        name: "viewer_dispatch",
        description: "Run one native viewer call per distinct exact login concurrently without changing viewer_select. Use each tool's ordinary arguments and permissions. Non-atomic. Inspect each result or error in request order and reconcile uncertain writes before retrying.",
        schema: dispatch_schema,
    },
    LocalTool {
        name: "viewer_launch",
        description: "Start the installed Cypher viewer with MCP access. Default is the login screen; demo and login_saved are optional and mutually exclusive. Returns a process ID immediately. Poll viewer_list until it appears. Without account, reuses any running viewer. For another character specify account with login_saved. Verify PID and character before use.",
        schema: launch_schema,
    },
    LocalTool {
        name: "lua_compile",
        description: "Compile Second Life Lua (SLua) source offline to Luau bytecode. Reports compiler diagnostics without executing or uploading scripts. Does not validate grid APIs or permissions. The simulator is authoritative for deployment.",
        schema: crate::tailslide::lua_schema,
    },
    LocalTool {
        name: "lsl_compile",
        description: "Compile LSL offline with bundled Tailslide, independent of viewer or login. Returns compilation status and diagnostics; the grid compiler remains authoritative for deployment.",
        schema: crate::tailslide::schema,
    },
    LocalTool {
        name: "viewer_list",
        description: "The viewers running on this computer with local assistant access on, one per character (several when the session host runs characters): profile, process, logged in or not, its login (viewer_session), the character's name when that viewer allows reads, and which one this connector talks to. With several and none chosen, call viewer_select before any other tool.",
        schema: no_arguments,
    },
    LocalTool {
        name: "viewer_select",
        description: "Choose the viewer (character) every following call goes to, by profile, exact login (viewer_session) or process. Calls stay bound to it: if it logs out, logs in again or quits, calls are refused (session_changed or unavailable), never sent to another character. Select the character relevant to the task when several run.",
        schema: select_schema,
    },
];

pub fn local_tool(name: &str) -> Option<&'static LocalTool> {
    LOCAL_TOOLS.iter().find(|t| t.name == name)
}

/// A name this sidecar lists: a viewer's tool, its own, or the host's.
pub fn known(name: &str) -> bool {
    protocol::tool(name).is_some() || local_tool(name).is_some() || controller::host_tool(name).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_name_is_in_two_catalogues() {
        let mut names: Vec<&str> = protocol::all().map(|t| t.name).collect();
        names.extend(LOCAL_TOOLS.iter().map(|t| t.name));
        names.extend(controller::HOST_TOOLS.iter().map(|t| t.name));
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count);
        assert!(known("viewer_select") && known("host_logout") && known("worn_items") && !known("viewer_delete"));
    }
}
