//! What the startup splash draws, on the CPU (egui through the crash
//! window's software painter, `crash/software.rs`), whatever shows it: the
//! splash process's window (`window.rs`) or the Mac's (`mac.rs`).

use super::progress::{Bar, Step};
use crate::theme::Palette;
use crate::ui::widgets;
use egui::{RichText, Vec2};
use std::time::{Duration, Instant};

/// The card's size, in points.
pub const SIZE: Vec2 = Vec2::new(420.0, 236.0);

const BAR: f32 = 300.0;

pub struct Card {
    context: egui::Context,
    palette: Palette,
    painter: crate::crash::software::Painter,
    /// What lies under the content, painted once for a size.
    background: Option<([usize; 2], Vec<u32>)>,
    /// The last frame drawn, 0x00RRGGBB, and its size.
    pixels: Vec<u32>,
    size: [usize; 2],
    started: Instant,
    reduced_motion: bool,
    step: Step,
    forced: bool,
    /// Under the title: this executable's, or the one an update installs.
    version: String,
    bar: Bar,
}

impl Card {
    /// With its fonts, a few milliseconds.
    pub fn new() -> Card {
        let context = egui::Context::default();
        let theme = crate::theme::Theme::default();
        theme.apply(&context, 1.0);
        // the system's fonts for the scripts the embedded ones lack
        // (Japanese)
        crate::ui::fonts::fallback::wait();
        crate::ui::fonts::apply(&context, "");
        let forced = forced_step();
        Card {
            context,
            palette: theme.palette(),
            painter: Default::default(),
            background: None,
            pixels: Vec::new(),
            size: [0, 0],
            started: Instant::now(),
            reduced_motion: reduced_motion_at_start(),
            step: forced.unwrap_or(Step::Starting),
            forced: forced.is_some(),
            version: aurora_version::version().to_owned(),
            bar: Bar::default(),
        }
    }

    pub fn context(&self) -> &egui::Context {
        &self.context
    }

    /// The start's step; whether the card is to be drawn again.
    pub fn set_step(&mut self, step: Step) -> bool {
        let changed = !self.forced && step != self.step;
        if changed {
            self.step = step;
        }
        changed
    }

    /// The version under the title; whether the card is to be drawn again.
    pub fn set_version(&mut self, version: String) -> bool {
        let changed = version != self.version;
        self.version = version;
        changed
    }

    /// Draws the card `size` pixels large, and says when it changes again
    /// by itself (the bar sliding).
    pub fn draw(&mut self, raw: egui::RawInput, size: [usize; 2]) -> Duration {
        let context = self.context.clone();
        let mut output = context.run_ui(raw, |ui| self.content(ui));
        let ppp = output.pixels_per_point;
        let primitives = context.tessellate(output.shapes, ppp);
        self.painter.update_textures(&output.textures_delta);
        if self.background.as_ref().is_none_or(|(d, _)| *d != size) {
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size[0] as f32, size[1] as f32) / ppp);
            let clipped = context.tessellate(background(&self.palette, &context, rect), ppp);
            let mut pixels = vec![0; size[0] * size[1]];
            self.painter.fill_and_draw(&mut pixels, size, &clipped, ppp, self.palette.navy);
            self.background = Some((size, pixels));
        }
        if let Some((_, background)) = &self.background {
            self.pixels.clone_from(background);
        }
        self.size = size;
        self.painter.draw(&mut self.pixels, size, &primitives, ppp);
        self.painter.free_textures(&output.textures_delta);
        // the painter has applied them: egui asserts, in a build with debug
        // assertions, that none is dropped unhandled
        output.textures_delta.clear();
        output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map_or(Duration::MAX, |o| o.repaint_delay)
    }

    /// The last frame drawn, 0x00RRGGBB from the top left.
    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    /// `AURORA_SPLASH_CAPTURE=<file.png>`: the last frame, as the splash
    /// closes.
    pub fn capture(&self) {
        let Some(path) = std::env::var_os("AURORA_SPLASH_CAPTURE") else {
            return;
        };
        if self.pixels.is_empty() {
            return;
        }
        let rgba: Vec<u8> = self
            .pixels
            .iter()
            .flat_map(|p| [(*p >> 16) as u8, (*p >> 8) as u8, *p as u8, 255])
            .collect();
        let [width, height] = self.size.map(|v| v as u32);
        if let Err(e) = image::save_buffer(path, &rgba, width, height, image::ColorType::Rgba8) {
            eprintln!("startup splash: capture not written: {e}");
        }
    }

    fn content(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let fraction = self.bar.advance(self.step);
        let frame = crate::ui::brand_animation::texture(&self.context, self.started.elapsed().as_secs_f32(), true, self.reduced_motion);
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            if let Some(frame) = &frame {
                let screen = ui.max_rect();
                // theme-guard: brand — the original animation is authored against black.
                ui.painter().rect_filled(screen, 0.0, egui::Color32::BLACK);
                crate::ui::brand_animation::paint(ui.painter(), screen, frame, 1.0);
            }
            ui.vertical_centered(|ui| {
                if frame.is_none() {
                    ui.add_space(26.0);
                    ui.label(
                        RichText::new(crate::folderstorm_characters::splash::title())
                            .size(19.0)
                            .strong()
                            .color(p.ink),
                    );
                }
                ui.add_space((ui.available_height() - 30.0).max(0.0));
                ui.allocate_ui(Vec2::new(BAR, 30.0), |ui| {
                    let text = format!("{{}} · {}", self.step.status());
                    widgets::progress(ui, &p, "splash", fraction, BAR, &text, None);
                });
            });
            let corner = ui.max_rect().right_top() + egui::vec2(-8.0, 6.0);
            ui.painter().text(
                corner,
                egui::Align2::RIGHT_TOP,
                &self.version,
                egui::FontId::proportional(11.0),
                p.muted_dim,
            );
        });
    }
}

fn reduced_motion_at_start() -> bool {
    #[derive(serde::Deserialize, Default)]
    struct Preferences {
        #[serde(default)]
        reduce_motion: bool,
    }
    std::fs::read(crate::settings::Settings::path())
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Preferences>(&bytes).ok())
        .is_some_and(|preferences| preferences.reduce_motion)
}

/// `AURORA_DEMO_SPLASH=<step>`, in demo: that step shown whatever the start
/// does.
fn forced_step() -> Option<Step> {
    std::env::var_os("AURORA_DEMO")?;
    Step::parse(&std::env::var("AURORA_DEMO_SPLASH").ok()?)
}

/// `AURORA_DEMO_SPLASH_HOLD=<seconds>`, in demo: the splash stays open at
/// least that long.
pub fn hold() -> Option<Duration> {
    std::env::var_os("AURORA_DEMO")?;
    std::env::var("AURORA_DEMO_SPLASH_HOLD")
        .ok()?
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|s| s.is_finite() && *s > 0.0)
        .map(|s| Duration::from_secs_f32(s.min(600.0)))
}

/// The login screen's accent card over the whole window
/// (`ui/login.rs`, `glass_card`): the aurora's sky out of focus with two of
/// its lights under the panel tint, the brand line along the top, the
/// border of the overlays. Painted once: the sky stands still here.
fn background(p: &Palette, ctx: &egui::Context, rect: egui::Rect) -> Vec<egui::epaint::ClippedShape> {
    use crate::ui::aurora_bg;
    let lights = vec![
        aurora_bg::radial_glow_shape(
            rect.left_top() + Vec2::new(rect.width() * 0.18, rect.height() * 0.12),
            rect.width() * 0.95,
            p.violet,
            0.24,
        ),
        aurora_bg::radial_glow_shape(
            rect.right_bottom() - Vec2::new(rect.width() * 0.12, rect.height() * 0.14),
            rect.width() * 0.8,
            p.teal,
            0.13,
        ),
    ];
    // the moment of the sky the login screen opens on
    let mut shapes = aurora_bg::frosted_pane(p, rect, rect, lights);
    shapes.push(crate::ui::login::strip(
        egui::Rect::from_min_size(rect.min, Vec2::new(rect.width(), 2.0)),
        &[(0.0, p.violet), (1.0, p.teal)],
    ));
    let stroke = widgets::overlay_frame(ctx, p).stroke;
    let corners = ctx.global_style().visuals.window_corner_radius;
    shapes.push(egui::Shape::rect_stroke(rect, corners, stroke, egui::StrokeKind::Inside));
    shapes
        .into_iter()
        .map(|shape| egui::epaint::ClippedShape {
            clip_rect: rect,
            shape,
            transform_after_tessellation: egui::emath::TSTransform::IDENTITY,
        })
        .collect()
}
