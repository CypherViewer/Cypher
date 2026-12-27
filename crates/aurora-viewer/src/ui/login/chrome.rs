//! Login notices, footer links and version updates, and the preferences button.
use super::{LoginAction, LoginForm};
use crate::theme::Palette;
use crate::ui::{
    icons::Icons,
    news::{LoginInfo, VersionState},
    widgets::{self, ActionKind},
};
use egui::{Color32, Context, Id, Rect, Sense, Vec2};

const ACTION_TOP: f32 = 20.0;
const ACTION_SIZE: f32 = 30.0;

/// Height of the footer's buttons, and of its texts, which line up with them.
const FOOTER_ROW: f32 = 30.0;

/// A tagged release may still ship without an updater configuration.
fn unconfigured_version_label(version: &str) -> &'static str {
    if version.is_empty() || version.contains('+') || version == "0.0.0" {
        aurora_i18n::tr!("ui-login-development-version")
    } else {
        aurora_i18n::tr!("ui-login-updates-not-configured")
    }
}

/// The installed version's update state: its icon, its words and their
/// colour.
fn update_state(p: &Palette, info: &LoginInfo) -> (&'static str, String, Color32) {
    match &info.version {
        VersionState::UpToDate => ("circle-check-filled", aurora_i18n::tr!("ui-login-up-to-date").to_owned(), p.success),
        VersionState::Available { version, .. } => (
            "sparkles-filled",
            aurora_i18n::tr!("status-v-version-available", version = version.to_string()),
            p.amber,
        ),
        VersionState::Checking => ("refresh", aurora_i18n::tr!("ui-login-checking").to_owned(), p.muted),
        VersionState::Failed => ("refresh", aurora_i18n::tr!("ui-login-unable-to-check").to_owned(), p.muted),
        VersionState::NotConfigured => ("refresh", unconfigured_version_label(aurora_version::version()).to_owned(), p.muted),
    }
}

/// A text of the footer's row, with its icon, as tall as the buttons and
/// placed like their labels (`row_text_origin`), so the whole row lines up.
fn row_text(ui: &mut egui::Ui, icons: &Icons, icon: Option<&str>, text: &str, color: Color32) {
    let font = widgets::control_font(ui, 12.5);
    let side = font.size + 1.0;
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let lead = if icon.is_some() { side + 5.0 } else { 0.0 };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(lead + galley.size().x, FOOTER_ROW), Sense::hover());
    if let Some(icon) = icon {
        let at = egui::pos2(rect.left() + side / 2.0, rect.center().y);
        super::img(ui, icons, icon, Rect::from_center_size(at, Vec2::splat(side)), color);
    }
    let at = widgets::row_text_origin(ui.painter(), &galley, rect.left() + lead, rect.center().y);
    ui.painter().galley(at, galley, color);
}

pub fn footer(ctx: &Context, p: &Palette, icons: &Icons, info: &LoginInfo, form: &mut LoginForm) -> LoginAction {
    let mut action = LoginAction::None;
    if form.safe_graphics.is_some()
        || form.photo_quality_off
        || form.vr_start_off
        || form.camera_limits_restored
        || form.driver_notice.is_some()
        || form.software_notice.is_some()
    {
        super::driver_notice::column(ctx, |ui, width| {
            // first: nothing else on this screen matters as much while the
            // processor draws every image
            if let Some(s) = &form.software_notice
                && super::software_notice::card(ui, p, icons, s, width)
            {
                action = LoginAction::DismissSoftwareNotice;
            }
            if let Some(state) = form.safe_graphics
                && let Some(choice) = super::safe_graphics_notice::card(ui, p, icons, state, width)
            {
                action = LoginAction::SafeGraphics(choice);
            }
            if form.photo_quality_off
                && let Some(back_on) = super::photo_quality_notice::card(ui, p, icons, width)
            {
                action = LoginAction::PhotoQualityOff(back_on);
            }
            if form.vr_start_off
                && let Some(back_on) = super::vr_start_notice::card(ui, p, icons, width)
            {
                action = LoginAction::VrStartOff(back_on);
            }
            if form.camera_limits_restored
                && let Some(open) = super::camera_limits_notice::card(ui, p, icons, width)
            {
                action = LoginAction::CameraLimits(open);
            }
            if let Some(notice) = &form.driver_notice
                && super::driver_notice::card(ui, p, icons, notice, width)
            {
                action = LoginAction::DismissDriverNotice;
            }
        });
    }
    let links = egui::Area::new(Id::unique("login_links"))
        .anchor(egui::Align2::LEFT_BOTTOM, Vec2::new(25.0, -20.0))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                super::link_button(ui, p, "brand-github-filled", "GitHub", crate::links::GITHUB);
                let bug = widgets::action_button(
                    ui,
                    p,
                    "bug-filled",
                    aurora_i18n::tr!("bug-title"),
                    ActionKind::Caution,
                    Vec2::new(0.0, 30.0),
                );
                if bug.clicked() {
                    action = LoginAction::ReportBug;
                } else if bug.secondary_clicked() {
                    action = LoginAction::CopyVersion;
                }
            });
        });
    // The preferences before login (Firestorm opens them from the menu bar of
    // its login screen, menu_login.xml): one cogwheel in the top right corner.
    egui::Area::new(Id::unique("login_settings"))
        .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-25.0, ACTION_TOP))
        .show(ctx, |ui| {
            if widgets::action_button(ui, p, "settings-filled", "", ActionKind::Flat, Vec2::splat(ACTION_SIZE))
                .on_hover_text(aurora_i18n::tr!("common-preferences"))
                .clicked()
            {
                action = LoginAction::Preferences;
            }
        });
    // Left of it, the way to a larger, more readable interface before the
    // first login: Preferences › Accessibility.
    egui::Area::new(Id::unique("login_accessibility"))
        .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-63.0, ACTION_TOP))
        .show(ctx, |ui| {
            if widgets::action_button(ui, p, "accessible-filled", "", ActionKind::Flat, Vec2::splat(ACTION_SIZE))
                .on_hover_text(aurora_i18n::tr!("login-accessibility"))
                .clicked()
            {
                action = LoginAction::Accessibility;
            }
        });
    // The version, its update state, Check for updates (and the update's
    // download once one is out) and Quit, on one row beside the links when
    // there is room, else the version and its state on a row above the
    // buttons. They took the place of the version card of the right column
    // (the human's choice, 2026-12-05).
    let buttons = egui::Area::new(Id::unique("login_quit"))
        .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-25.0, -20.0))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let size = Vec2::new(0.0, FOOTER_ROW);
                if info.can_check_updates
                    && widgets::action_button(ui, p, "refresh", aurora_i18n::tr!("update-check"), ActionKind::Flat, size)
                        .on_hover_text(aurora_i18n::tr!("update-check-hint"))
                        .clicked()
                {
                    action = LoginAction::CheckUpdates;
                }
                if let VersionState::Available { url, .. } = &info.version
                    && !url.is_empty()
                    && widgets::action_button(
                        ui,
                        p,
                        "download-filled",
                        aurora_i18n::tr!("ui-login-download-update"),
                        ActionKind::Primary,
                        size,
                    )
                    .clicked()
                {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                }
                if widgets::action_button(ui, p, "power", aurora_i18n::tr!("common-quit"), ActionKind::FlatDanger, size).clicked() {
                    action = LoginAction::Quit;
                }
            });
        });
    // the state row's width of the last frame decides where it goes
    let state_width_id = Id::unique("login_footer_state_width");
    let state_width = ctx.data(|d| d.get_temp::<f32>(state_width_id)).unwrap_or(f32::INFINITY);
    const ROW_GAP: f32 = 14.0;
    let inline = buttons.response.rect.left() - ROW_GAP - state_width >= links.response.rect.right() + 24.0;
    let offset = if inline {
        Vec2::new(-25.0 - buttons.response.rect.width() - ROW_GAP, -20.0)
    } else {
        Vec2::new(-25.0, -20.0 - FOOTER_ROW - 6.0)
    };
    let state = egui::Area::new(Id::unique("login_footer_version"))
        .anchor(egui::Align2::RIGHT_BOTTOM, offset)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let label = aurora_i18n::tr!("ui-login-aurora-viewer-v", value0 = aurora_version::version().to_string());
                row_text(ui, icons, None, &label, p.muted);
                let (icon, text, color) = update_state(p, info);
                row_text(ui, icons, Some(icon), &text, color);
            });
        });
    ctx.data_mut(|d| d.insert_temp(state_width_id, state.response.rect.width()));
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unconfigured_updates_keep_the_release_and_development_labels_distinct() {
        for version in ["1.0.0", "1.0.0-beta.1"] {
            assert_eq!(
                unconfigured_version_label(version),
                aurora_i18n::tr!("ui-login-updates-not-configured")
            );
        }
        for version in ["1.0.0+2.gabcdef", "0.0.0+0.gunknown", "0.0.0"] {
            assert_eq!(
                unconfigured_version_label(version),
                aurora_i18n::tr!("ui-login-development-version")
            );
        }
    }
}
