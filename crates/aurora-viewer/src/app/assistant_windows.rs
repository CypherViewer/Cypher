//! Semantic window requests. No arbitrary keyboard, clipboard, OS window or
//! widget input. A browser claims a short-lived offer for the same login.
use super::{App, Screen};
use folderstorm_mcp_bridge::{
    ErrorCode, ToolError,
    protocol::preferences::{LIST, WINDOWS},
    server::Pending,
};
use serde_json::{Value, json};
#[cfg(all(target_os = "linux", feature = "cypher-host"))]
use {std::time::Instant, uuid::Uuid};

#[cfg(all(target_os = "linux", feature = "cypher-host"))]
pub(super) struct Offer {
    key: Uuid,
    owner: Uuid,
    at: Instant,
    window: &'static str,
}

impl App {
    pub(super) fn assistant_window(&mut self, call: &Pending) -> Result<Value, ToolError> {
        if !matches!(self.screen, Screen::World) || self.settings.rlva_enabled || call.ask {
            return Err(ToolError::new(ErrorCode::NotAllowed, "Windows unavailable during this session"));
        }
        let args = call
            .arguments
            .as_object()
            .ok_or_else(|| ToolError::new(ErrorCode::InvalidArguments, "Expected an object"))?;
        #[cfg(all(target_os = "linux", feature = "cypher-host"))]
        let web = self.hosted.is_some();
        #[cfg(not(all(target_os = "linux", feature = "cypher-host")))]
        let web = false;
        if call.tool == LIST && args.is_empty() {
            return Ok(json!({"display":if web{"browser"}else{"desktop"},"windows":WINDOWS}));
        }
        let requested = call.arguments["window"].as_str().unwrap_or_default();
        if call.tool == LIST || args.keys().any(|k| !matches!(k.as_str(), "window" | "client_request_id")) || !WINDOWS.contains(&requested)
        {
            return Err(ToolError::new(ErrorCode::InvalidArguments, "Choose a window from viewer_windows"));
        }
        #[cfg(all(target_os = "linux", feature = "cypher-host"))]
        if web {
            let owner = self
                .hosted_scope()
                .ok_or_else(|| ToolError::new(ErrorCode::NotAllowed, "Not connected"))?;
            if self.window_offer().is_some() {
                return Err(ToolError::new(ErrorCode::Busy, "A browser window is awaiting collection"));
            }
            let window = match requested {
                "inventory" => "nativeInventory",
                "settings" => "nativePreferences",
                "world_map" => "map",
                "minimap" => "minimap",
                "search" => "search",
                "area_search" => "area",
                "people" => "people",
                "camera_position" => "cameraPosition",
                "owned_land" => "ownedLand",
                "region_tracker" => "regionTracker",
                "beacons" => "beacons",
                "personal_lighting" => "lighting",
                "environment" => "environment",
                "sound_explorer" => "soundExplorer",
                "group_titles" => "groupTitles",
                "omnifilter" => "omniFilter",
                "asset_blacklist" => "assetBlacklist",
                "avatar_render_settings" => "avatarRender",
                "bumps" => "bumps",
                "stream_title" => "streamTitle",
                "stream_title_history" => "streamHistory",
                "director" => "director",
                _ => return Err(ToolError::new(ErrorCode::InvalidArguments, "Unsupported hosted window")),
            };
            self.window_request = Some(Offer {
                key: Uuid::new_v4(),
                owner,
                at: Instant::now(),
                window,
            });
            return Ok(json!({"window":requested,"state":"queued","expires_seconds":10}));
        }
        let (id, field) = match requested {
            "inventory" => ("inventory", &mut self.panels.inventory),
            "settings" => ("preferences", &mut self.panels.settings),
            "world_map" => ("worldmap", &mut self.panels.world_map),
            "minimap" => ("minimap", &mut self.panels.minimap),
            "search" => ("search", &mut self.panels.search),
            "area_search" => ("area_search", &mut self.panels.area_search),
            "people" => ("people", &mut self.panels.people),
            "camera_position" => ("camera_position", &mut self.panels.camera_position),
            "owned_land" => ("owned_land", &mut self.panels.owned_land),
            "region_tracker" => ("region_tracker", &mut self.panels.region_tracker),
            "beacons" => ("beacons", &mut self.panels.beacons),
            "personal_lighting" => ("personal_lighting", &mut self.panels.personal_lighting),
            "environment" => ("environment_selector", &mut self.panels.environment),
            "sound_explorer" => ("sound_explorer", &mut self.panels.sound_explorer),
            "group_titles" => ("group_titles", &mut self.panels.group_titles),
            "omnifilter" => ("omnifilter", &mut self.panels.omnifilter),
            "asset_blacklist" => ("asset_blacklist", &mut self.panels.asset_blacklist),
            "avatar_render_settings" => ("avatar_render_settings", &mut self.panels.avatar_render_settings),
            "bumps" => ("bumps", &mut self.panels.bumps),
            "stream_title" => ("stream_title", &mut self.panels.stream_title),
            "stream_title_history" => ("stream_title_history", &mut self.panels.stream_title_history),
            "director" => ("director", &mut self.panels.director),
            _ => return Err(ToolError::new(ErrorCode::InvalidArguments, "Unknown viewer window")),
        };
        crate::ui::widgets::show_floater(&self.egui_ctx, id, field);
        Ok(json!({"window":requested,"state":"requested"}))
    }
    #[cfg(all(target_os = "linux", feature = "cypher-host"))]
    pub(super) fn window_offer(&self) -> Option<Value> {
        let request = self.window_request.as_ref()?;
        (request.at.elapsed().as_secs() < 10 && Some(request.owner) == self.hosted_scope() && !self.settings.rlva_enabled)
            .then(|| json!({"key":request.key,"window":request.window}))
    }
    #[cfg(all(target_os = "linux", feature = "cypher-host"))]
    pub(super) fn claim_window(&mut self, target: &Value) -> Result<Value, &'static str> {
        let offer = self
            .window_offer()
            .filter(|o| o["key"] == *target)
            .ok_or("Window request expired")?;
        self.window_request = None;
        Ok(offer)
    }
}
