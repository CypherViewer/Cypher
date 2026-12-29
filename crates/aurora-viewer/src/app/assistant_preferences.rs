//! Display-only MCP operations. The same atomic validator as the web controls
//! applies edits. Project the result explicitly so settings for accounts,
//! private files, network, moderation and assistant access never cross MCP.
use super::{App, Screen, host_graphics};
use folderstorm_mcp_bridge::{
    ErrorCode, ToolError,
    protocol::preferences::{SECTIONS, SET},
    server::Pending,
};
use serde_json::{Value, json};

fn invalid(message: &'static str) -> ToolError {
    ToolError::new(ErrorCode::InvalidArguments, message)
}

fn section(args: &Value, write: bool) -> Result<Option<&str>, ToolError> {
    let map = args.as_object().ok_or_else(|| invalid("Expected an object"))?;
    if map
        .keys()
        .any(|k| k != "section" && !(write && matches!(k.as_str(), "expected" | "changes" | "client_request_id")))
    {
        return Err(invalid("Unknown preference argument"));
    }
    match args.get("section") {
        None if !write => Ok(None),
        Some(Value::String(section)) if SECTIONS.iter().any(|s| s.0 == section) => Ok(Some(section.as_str())),
        _ => Err(invalid("Choose a supported preference section")),
    }
}
fn projection(state: &Value, section: Option<&str>) -> Value {
    let mut out = json!({});
    for &(name, keys) in SECTIONS {
        if section.is_some_and(|s| s != name) {
            continue;
        }
        let mut current = json!({});
        let mut defaults = json!({});
        for &key in keys {
            if let Some(value) = state["values"].get(key) {
                current[key] = value.clone();
                defaults[key] = state["defaults"][key].clone();
            }
        }
        out[name] = json!({"values":current,"defaults":defaults});
    }
    out
}
fn patch(args: &Value, state: &Value, section: &str) -> Result<Value, ToolError> {
    let keys = SECTIONS
        .iter()
        .find(|s| s.0 == section)
        .ok_or_else(|| invalid("Unknown section"))?
        .1;
    let expected = args["expected"].as_object().ok_or_else(|| invalid("Expected current values"))?;
    let changes = args["changes"].as_object().ok_or_else(|| invalid("Expected changes"))?;
    if changes.is_empty()
        || changes.len() > 32
        || expected.len() != changes.len()
        || changes.keys().any(|k| !keys.contains(&k.as_str()) || !expected.contains_key(k))
    {
        return Err(invalid("Use matching nonempty sets of keys from one section"));
    }
    if expected.iter().any(|(k, v)| state["values"].get(k) != Some(v)) {
        return Err(ToolError::new(ErrorCode::Stale, "Preferences changed. Read this section again."));
    }
    Ok(json!({"changes":changes}))
}
impl App {
    pub(super) fn assistant_preferences(&mut self, call: &Pending) -> Result<Value, ToolError> {
        if !matches!(self.screen, Screen::World) || call.ask {
            return Err(ToolError::new(
                ErrorCode::NotAllowed,
                "Display preferences unavailable for this session",
            ));
        }
        let write = call.tool == SET;
        let args = &call.arguments;
        let requested = section(args, write)?;
        let locked = self.settings.rlva_enabled
            || self.viewfinder_on()
            || self.world.rlva.camera_fov_limits(1.0).is_some()
            || self.world.rlva.camera_preset_locked(uuid::Uuid::nil());
        let gfx = self
            .gfx
            .as_ref()
            .ok_or_else(|| ToolError::new(ErrorCode::Busy, "Renderer not ready"))?;
        let scale = gfx.window.scale_factor();
        let gpu = &gfx.renderer.info;
        let state = host_graphics::command(&mut self.settings, gpu, &json!({}), scale).map_err(invalid)?;
        if !write {
            return Ok(projection(&state, requested));
        }
        let key = requested.ok_or_else(|| invalid("Choose a section"))?;
        if locked || self.settings.photo_held.is_some() {
            return Err(ToolError::new(ErrorCode::NotAllowed, "Display controls are currently locked"));
        }
        let edit = patch(args, &state, key)?;
        let next = host_graphics::command(&mut self.settings, gpu, &edit, scale).map_err(invalid)?;
        let render = self.photo_render_settings();
        if let Some(gfx) = &mut self.gfx {
            gfx.renderer.apply_settings(render);
        }
        self.settings.save();
        Ok(projection(&next, requested))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn assistant_preferences_privacy_and_concurrent_edits() {
        let state = json!({"values":{"ui_scale":1.0,"private_path":"private","language_is_public":true},"defaults":{"ui_scale":0.9},"profiles":["private"]});
        let visible = projection(&state, Some("layout"));
        assert_eq!(visible, json!({"layout":{"values":{"ui_scale":1.0},"defaults":{"ui_scale":0.9}}}));
        let mut args = json!({"section":"layout","expected":{"ui_scale":1.0},"changes":{"ui_scale":0.95}});
        assert_eq!(section(&args, true).expect("valid section"), Some("layout"));
        assert!(section(&args, false).is_err());
        assert_eq!(patch(&args, &state, "layout").expect("fresh"), json!({"changes":{"ui_scale":0.95}}));
        assert!(patch(&args, &state, "graphics").is_err());
        args["expected"]["ui_scale"] = json!(1.2);
        assert_eq!(patch(&args, &state, "layout").expect_err("stale").code, ErrorCode::Stale);
        for key in [
            "language_is_public",
            "local_assistant",
            "camera_ignore_sim_constraints",
            "private_path",
        ] {
            let mut bad = json!({"changes":{},"expected":{}});
            bad["changes"][key] = json!(false);
            bad["expected"][key] = json!(true);
            assert!(patch(&bad, &state, "layout").is_err());
        }
    }
}
