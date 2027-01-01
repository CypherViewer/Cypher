//! Remote counterparts of the viewer's menu actions in App::handle_actions.
//! Use the same methods and state as the desktop. Unlisted commands are never
//! routed to an unrestricted UI dispatcher.
use super::App;
use serde_json::{Value, json};
use std::time::Instant;

impl App {
    // The offline plaza simulates the agent without creating a grid login.
    // Keep its handles local to this viewer process and to synthetic data.
    pub(super) fn hosted_scope(&self) -> Option<uuid::Uuid> {
        if self.demo && self.world.agent_id == crate::demo::DEMO_AGENT {
            static DEMO: std::sync::LazyLock<uuid::Uuid> = std::sync::LazyLock::new(uuid::Uuid::new_v4);
            return Some(*DEMO);
        }
        self.world.login.as_ref().map(|login| login.session_id).filter(|id| !id.is_nil())
    }

    pub(super) fn hosted_viewer(&mut self, args: &Value) -> Result<Value, &'static str> {
        let action = args["action"].as_str().ok_or("missing action")?;
        let enabled = || args["enabled"].as_bool().ok_or("missing state");
        let mut save = false;
        match action {
            "state" => {}
            "cancel_mcp_activity" => {
                crate::mcp_bridge::cancel_activity();
                return Ok(json!({"cancelled":true}));
            }
            "window_claim" => return self.claim_window(&args["target"]),
            "inspect_selection" => return self.inspect_hosted_selection(&args["target"]),
            "camera_views" | "camera_view" | "delete_camera_view" => {
                // Camera Position saves into the viewer's library, which can
                // also contain lens, focus and lighting presets. Keep those
                // private. Bind selection to this session, name and position.
                let scope = super::host_social::Scope(self.hosted_scope().ok_or("not connected")?);
                let entries = |app: &App| {
                    app.settings
                        .camera_shots
                        .iter()
                        .enumerate()
                        .map(|(i, s)| {
                            let target = scope.token("camera_view", (i, s.name.as_str()));
                            (target, s.name.clone())
                        })
                        .collect::<Vec<_>>()
                };
                let locked = self.world.rlva.camera_preset_locked(uuid::Uuid::nil());
                let mut warning = false;
                if action != "camera_views" {
                    let target = args["target"].as_str().ok_or("missing preset")?;
                    let i = entries(self).iter().position(|(id, _)| id == target).ok_or("preset unavailable")?;
                    if locked {
                        return Err("camera locked");
                    }
                    if action == "delete_camera_view" {
                        if args["enabled"] != true {
                            return Err("confirmation required");
                        }
                        self.delete_camera_preset(i);
                    } else {
                        warning = self.apply_camera_preset(i).is_err();
                    }
                }
                return Ok(json!({"views":entries(self),"locked":locked,"warning":warning}));
            }
            "environment" => {
                let n = args["target"]
                    .as_u64()
                    .filter(|n| *n <= u64::from(crate::world::env::TIME_OF_DAY_PRESETS))
                    .ok_or("invalid sky")?;
                use crate::ui::environment::EnvAction;
                self.env_actions([if n == 0 { EnvAction::Shared } else { EnvAction::Preset(n as u8) }]);
            }
            "huds" => self.set_show_huds(enabled()?),
            "hud_zoom" => {
                let scale = args["target"].as_f64().filter(|n| *n > 0. && *n <= 1.).ok_or("invalid zoom")?;
                self.world.hud_zoom = (scale as f32).clamp(self.world.hud_zoom_min(), 1.);
            }
            "ban_lines" => {
                self.settings.maps.ban_lines = args["target"].as_u64().filter(|&v| v <= 2).ok_or("invalid ban lines")? as u8;
                save = true;
            }
            "hover_tips_enabled" | "hover_tips_land" | "hover_tips_all_objects" => {
                let tips = &mut self.settings.hover_tips;
                match action {
                    "hover_tips_enabled" => tips.enabled = enabled()?,
                    "hover_tips_land" if tips.enabled => tips.land = enabled()?,
                    "hover_tips_all_objects" if tips.enabled => tips.all_objects = enabled()?,
                    _ => return Err("enable hover tips first"),
                }
                save = true;
            }
            // Cypher ui/bars::render_types_menu uses positive ticks. Only
            // particles persist across logins, as in BarAction::RenderTypes.
            "draw_all" => {
                self.settings.debug.hidden_types = Default::default();
                save = self.settings.world_overlays.hide_particles;
                self.settings.world_overlays.hide_particles = false;
            }
            "draw_terrain" => self.settings.debug.hidden_types.terrain = !enabled()?,
            "draw_water" => self.settings.debug.hidden_types.water = !enabled()?,
            "draw_sky" => self.settings.debug.hidden_types.sky = !enabled()?,
            "draw_clouds" => self.settings.debug.hidden_types.clouds = !enabled()?,
            "draw_objects" => self.settings.debug.hidden_types.objects = !enabled()?,
            "draw_avatars" => self.settings.debug.hidden_types.avatars = !enabled()?,
            "draw_animesh" => self.settings.debug.hidden_types.animesh = !enabled()?,
            "draw_trees" => self.settings.debug.hidden_types.trees = !enabled()?,
            "draw_grass" => self.settings.debug.hidden_types.grass = !enabled()?,
            "draw_particles" => {
                self.settings.world_overlays.hide_particles = !enabled()?;
                save = true;
            }
            "draw_unloaded" => self.settings.debug.hidden_types.unloaded = !enabled()?,
            "property_lines" => {
                self.settings.world_overlays.property_lines = enabled()?;
                save = true;
            }
            "land_owners" => {
                self.settings.world_overlays.land_owners = enabled()?;
                save = true;
            }
            "hide_particles" => {
                self.settings.world_overlays.hide_particles = enabled()?;
                save = true;
            }
            "transparency" => self.settings.debug.show_alpha = enabled()? && self.rlva_can_highlight_transparent(),
            "slow_motion" => self.scene.slow_motion_animations = enabled()?,
            "speed" => {
                self.scene.animation_speed = args["target"]
                    .as_f64()
                    .filter(|n| (0.1..=2.).contains(n))
                    .ok_or("invalid animation speed")? as f32
            }
            "resync" => self.scene.resync_animations(Instant::now()),
            "stop_animations" => self.stop_current_animations(),
            "release_keys" => self.release_keys(),
            "face_nearest" => self.face_nearest_avatar(),
            "quickjump" => {
                self.settings.quickjump = enabled()?;
                save = true;
            }
            "show_balance" => {
                self.settings.show_balance = enabled()?;
                save = true;
            }
            _ => return Err("unsupported viewer action"),
        }
        if save {
            self.settings.save();
        }
        let overlays = &self.settings.world_overlays;
        Ok(json!({
            "environment":self.panels.time_of_day,
            "huds":self.settings.show_huds, "hud_zoom":self.world.hud_zoom,
            "ban_lines": self.settings.maps.ban_lines,
            "hover_tips_enabled":self.settings.hover_tips.enabled,
            "hover_tips_land": self.settings.hover_tips.land,
            "hover_tips_all_objects":self.settings.hover_tips.all_objects,
            "draw_terrain":!self.settings.debug.hidden_types.terrain,
            "draw_water":!self.settings.debug.hidden_types.water,
            "draw_sky":!self.settings.debug.hidden_types.sky,
            "draw_clouds":!self.settings.debug.hidden_types.clouds,
            "draw_objects":!self.settings.debug.hidden_types.objects,
            "draw_avatars":!self.settings.debug.hidden_types.avatars,
            "draw_animesh":!self.settings.debug.hidden_types.animesh,
            "draw_trees":!self.settings.debug.hidden_types.trees,
            "draw_grass":!self.settings.debug.hidden_types.grass,
            "draw_particles":!self.settings.world_overlays.hide_particles,
            "draw_unloaded":!self.settings.debug.hidden_types.unloaded,
            "property_lines":overlays.property_lines,"land_owners":overlays.land_owners,
            "hide_particles":overlays.hide_particles,"transparency":self.settings.debug.show_alpha,
            "slow_motion":self.scene.slow_motion_animations,"speed":self.scene.animation_speed,
            "quickjump":self.settings.quickjump,"show_balance":self.settings.show_balance,
            "balance":self.world.balance.filter(|_|self.settings.show_balance)
        }))
    }
}
