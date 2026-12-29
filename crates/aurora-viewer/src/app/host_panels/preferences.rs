//! A native Preferences window for the remote renderer. Never run a whole
//! desktop settings page against host settings. Borrow enrolled rows only,
//! and publish each accepted edit via the standard graphics command.
use super::super::host_graphics;
use super::{App, Result};
use crate::{
    settings::Settings,
    ui::{
        options::{self, OptionsUi, Page},
        widgets,
    },
};
use serde_json::json;

#[derive(Default)]
pub(super) struct State {
    controls: OptionsUi,
    draft: Settings,
    fields: Vec<&'static str>,
}

const SECTIONS: &[(Page, &[usize])] = &[
    (Page::Graphics, &[0, 1, 2, 3, 4, 5]),
    (Page::Camera, &[0, 1, 2]),
    (Page::Build, &[1]),
    (Page::Layout, &[1]),
];

fn enrolled(path: &str) -> bool {
    match path.split_once('.') {
        Some((group, field)) => host_graphics::panel_effect(group) || host_graphics::panel_group(group, field),
        // GPU selection, packages, local sound and avatar files, and all
        // other platform operations are absent from the row registry.
        None => host_graphics::panel_root(path),
    }
}

impl State {
    pub(super) fn draw(&mut self, ctx: &egui::Context, app: &App) -> bool {
        let fields = host_graphics::panel_draft(&app.settings, &mut self.draft);
        let st = &mut self.controls;
        if self.fields.is_empty() {
            self.fields.extend(fields.iter().copied().filter(|path| enrolled(path)));
            st.open(Page::Graphics, 0);
        }
        st.rlva_camera_preset_locked = app.world.rlva.camera_preset_locked(uuid::Uuid::nil());
        st.rlva_camera_fov_locked = app.viewfinder_on() || app.world.rlva.camera_fov_limits(1.).is_some();
        st.sky_tone_mapped = app.options_ui.sky_tone_mapped;
        let p = &app.palette;
        let mut changed = false;
        ctx.root_ui(|root| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(root, |ui| {
                let full = ui.available_rect_before_wrap();
                let now = ui.input(|i| i.time);
                crate::ui::aurora_bg::paint_rain(ui.painter(), p, full, now as f32 * 0.32, 0.085);
                let split = full.left() + 236.0;
                let mut side = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(egui::Rect::from_min_max(full.left_top(), egui::pos2(split, full.bottom())).shrink(10.0))
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                for &(page, tabs) in SECTIONS {
                    if widgets::navigation(&mut side, p, page.icon(), page.name(), st.page == page).clicked() {
                        st.open(page, tabs[0]);
                    }
                }
                let mut main = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(
                            egui::Rect::from_min_max(egui::pos2(split, full.top()), full.right_bottom()).shrink2(egui::vec2(22., 14.)),
                        )
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                let page = st.page;
                let tabs = SECTIONS
                    .iter()
                    .find(|(id, _)| *id == page)
                    .map(|(_, tabs)| *tabs)
                    .unwrap_or_default();
                if tabs.is_empty() {
                    return;
                }
                main.heading(page.name());
                main.label(egui::RichText::new(page.about()).size(12.5).color(p.muted));
                main.add_space(10.);
                let names = page.tabs();
                let labels: Vec<_> = tabs.iter().map(|&i| (names[i], true)).collect();
                let mut index = tabs.iter().position(|&i| i == st.tab).unwrap_or(0);
                widgets::wrapping_tabs(&mut main, p, &mut index, &labels);
                st.tab = tabs[index];
                changed = options::hosted_rows(&mut main, p, &mut self.draft, st, &self.fields);
            });
        });
        changed
    }

    pub(super) fn apply(&self, app: &mut App) -> Result<bool> {
        let patch = host_graphics::panel_diff(&app.settings, &self.draft);
        if patch.as_object().is_none_or(serde_json::Map::is_empty) {
            return Ok(false);
        }
        if (patch.get("camera_offset_scale").is_some() && app.world.rlva.camera_preset_locked(uuid::Uuid::nil()))
            || (patch.get("camera_fov").is_some() && (app.viewfinder_on() || app.world.rlva.camera_fov_limits(1.).is_some()))
        {
            return Err("The camera setting is currently locked.");
        }
        let gfx = app.gfx.as_ref().ok_or("graphics unavailable")?;
        host_graphics::command(
            &mut app.settings,
            &gfx.renderer.info,
            &json!({"changes":patch}),
            gfx.window.scale_factor(),
        )?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_preferences_enroll_only_remote_rows() {
        let live = Settings::default();
        let mut draft = Settings::default();
        let keys = host_graphics::panel_draft(&live, &mut draft);
        for field in [
            "camera.smoothing",
            "draw_distance",
            "build.grid_resolution",
            "hover_tips.enabled",
            "dof.enabled",
        ] {
            assert!(keys.contains(&field) && enrolled(field), "{field}");
        }
        for field in [
            "camera.ignore_sim_constraints",
            "camera.disable_constraints",
            "proxy",
            "cache_location",
            "gpu_adapter",
            "camera.preset",
            "language_is_public",
            "antialiasing",
        ] {
            assert!(!keys.contains(&field) || !enrolled(field), "{field}");
        }
        draft.camera.disable_constraints = !live.camera.disable_constraints;
        draft.camera.ignore_sim_constraints = !live.camera.ignore_sim_constraints;
        draft.language_is_public = !live.language_is_public;
        draft.antialiasing = live.antialiasing ^ 1;
        draft.ray_tracing.enabled = !live.ray_tracing.enabled;
        draft.bloom = !live.bloom;
        assert_eq!(host_graphics::panel_diff(&live, &draft), json!({"bloom":!live.bloom}));
        for &(page, tabs) in SECTIONS {
            assert!(tabs.iter().all(|&tab| tab < page.tabs().len()));
        }
    }
}
