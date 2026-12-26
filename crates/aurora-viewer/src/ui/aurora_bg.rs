//! Cypher's Matrix background for login, loading and subtle window decoration.
//! The glyph atlas uses the same bitmaps as the world material. Each frame is
//! one textured mesh, with deterministic streams sharing the theme gradient.

pub mod snow;

use crate::theme::Palette;
use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Color32, Pos2, Rect, Shape};

fn v(pos: Pos2, color: Color32) -> Vertex {
    Vertex { pos, uv: WHITE_UV, color }
}

/// Additive light: premultiplied color with zero alpha adds to what is below.
fn glow(c: Color32, k: f32) -> Color32 {
    let k = k.clamp(0.0, 1.0);
    Color32::from_rgba_premultiplied((c.r() as f32 * k) as u8, (c.g() as f32 * k) as u8, (c.b() as f32 * k) as u8, 0)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Deterministic pseudo-random in 0..1.
fn hash(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.0
}

/// Vertical gradient quad.
fn gradient(mesh: &mut Mesh, r: Rect, top: Color32, bottom: Color32) {
    let i = mesh.vertices.len() as u32;
    mesh.vertices.push(v(r.left_top(), top));
    mesh.vertices.push(v(r.right_top(), top));
    mesh.vertices.push(v(r.right_bottom(), bottom));
    mesh.vertices.push(v(r.left_bottom(), bottom));
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i, i + 2, i + 3);
}

/// Paint the background over `rect`; `t` = time in seconds, `alpha` fades it,
/// `snow` (0–1, `snow::amount`) is how much it snows.
pub fn paint(painter: &egui::Painter, p: &Palette, rect: Rect, t: f32, alpha: f32, snow: f32) {
    painter.extend(shapes(p, rect, rect, t, alpha, false, snow));
    paint_rain(painter, p, rect, t, alpha * 0.85);
}

/// The background as a frosted pane shows it: the same sky at the same
/// moment, out of focus (no stars, the rays of the curtains melted together,
/// their edges and the ridgelines feathered). The cards of the login screen
/// draw it under their tint: the blur of the in-world windows only knows the
/// 3D scene, and there is none behind them. The snow shows through too,
/// blurred, where it falls outside; only the flakes that reach `visible` are
/// drawn.
pub fn frosted(p: &Palette, rect: Rect, visible: Rect, t: f32, snow: f32) -> Vec<Shape> {
    shapes(p, rect, visible, t, 1.0, true, snow)
}

/// Shared login glass: a softened sky under the skin's lighter panel tint.
pub const LOGIN_TINT: f32 = 0.56;

/// The sky shown through a login card, with its own lights and panel tint.
pub fn frosted_pane(p: &Palette, screen: Rect, t: f32, pane: Rect, lights: Vec<Shape>, snow: f32) -> Vec<Shape> {
    let mut out = frosted(p, screen, pane, t, snow);
    out.extend(lights);
    let alpha = (f32::from(p.panel_alpha) * LOGIN_TINT) as u8;
    out.push(Shape::rect_filled(
        pane,
        0.0,
        Color32::from_rgba_unmultiplied(p.panel.r(), p.panel.g(), p.panel.b(), alpha),
    ));
    out
}

/// `visible`: the part of `rect` that will show (the flakes elsewhere are
/// skipped).
fn shapes(p: &Palette, rect: Rect, visible: Rect, t: f32, alpha: f32, soft: bool, snow: f32) -> Vec<Shape> {
    let mut mesh = Mesh::default();
    let deep = mix(p.navy, Color32::BLACK, 0.5).gamma_multiply(alpha);
    let base = mix(p.navy, Color32::BLACK, 0.28).gamma_multiply(alpha);
    gradient(&mut mesh, rect, deep, base);
    let mut out = vec![Shape::mesh(mesh)];
    for depth in [snow::Depth::Far, snow::Depth::Middle, snow::Depth::Near] {
        out.extend(snow::flakes(p, rect, visible, t, snow * alpha, depth, soft));
    }
    out
}

const RAIN_ATLAS: &[u8] = include_bytes!("../../../../assets/branding/cypher-rain-atlas.png");
const GLYPHS: u32 = 46;

fn atlas(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique("cypher-matrix-rain-atlas");
    if let Some(texture) = ctx.data(|data| data.get_temp::<egui::TextureHandle>(id)) {
        return Some(texture);
    }
    let rgba = image::load_from_memory(RAIN_ATLAS).ok()?.to_rgba8();
    let image = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
    let texture = ctx.load_texture("cypher-matrix-rain", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    Some(texture)
}

/// Draw only Matrix glyphs, so the same effect can be laid over a floater.
/// No per-glyph text layout or texture upload is needed after the first frame.
pub fn paint_rain(painter: &egui::Painter, p: &Palette, rect: Rect, time: f32, alpha: f32) {
    if alpha <= 0.0 || !rect.is_positive() {
        return;
    }
    let ctx = painter.ctx();
    let Some(texture) = atlas(ctx) else {
        return;
    };
    let time = if ctx.global_style().animation_time <= 0.0 { 12.0 } else { time };
    let cell = (rect.width() / 90.0).clamp(12.0, 16.0);
    let columns = (rect.width() / cell).ceil() as u32;
    let rows = (rect.height() / cell).ceil() as i32 + 2;
    let mut mesh = Mesh::with_texture(texture.id());
    for col in 0..columns {
        let seed = hash(col.wrapping_mul(7).wrapping_add(17));
        if seed < 0.12 {
            continue;
        }
        let length = 10 + (hash(col.wrapping_mul(7).wrapping_add(3)) * 15.0) as i32;
        let period = length + 8 + (seed * 14.0) as i32;
        let phase = time * (1.5 + 4.0 * seed) + seed * 61.0;
        let head = phase.floor() as i32;
        for y in -1..rows {
            let row = y - head;
            let tail = (-row).rem_euclid(period);
            if tail >= length {
                continue;
            }
            let fade = (1.0 - tail as f32 / length as f32).powf(1.4);
            let base = if tail == 0 {
                p.violet_light
            } else if tail < 4 {
                p.violet
            } else {
                p.indigo
            };
            let brightness = if tail == 0 {
                0.97
            } else {
                (0.55 * 2.0f32.powf(-0.80 * (tail - 1) as f32) + 0.055) * fade
            };
            let glyph = (hash(
                col.wrapping_mul(7919)
                    .wrapping_add((row as u32).wrapping_mul(37))
                    .wrapping_add((time * 3.0).floor() as u32),
            ) * GLYPHS as f32) as u32
                % GLYPHS;
            let src = Rect::from_min_max(
                Pos2::new((glyph * 10 + 1) as f32 / 460.0, 1.0 / 14.0),
                Pos2::new((glyph * 10 + 9) as f32 / 460.0, 13.0 / 14.0),
            );
            let at = Pos2::new(
                rect.left() + col as f32 * cell + cell * 0.16,
                rect.top() + (y as f32 + phase.fract()) * cell,
            );
            let dst = Rect::from_min_size(at, egui::vec2(cell * 0.65, cell * 0.90));
            let color = base.gamma_multiply((alpha * brightness).clamp(0.0, 1.0));
            mesh.add_rect_with_uv(dst, src, color);
        }
    }
    painter.with_clip_rect(rect).add(Shape::mesh(mesh));
}

/// Soft radial light (additive): `intensity` at the center fading to zero
/// at `radius`, smooth (no visible rings).
pub fn radial_glow(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32, intensity: f32) {
    painter.add(radial_glow_shape(center, radius, color, intensity));
}

/// `radial_glow` as a shape, for a caller that orders its own shapes.
pub fn radial_glow_shape(center: Pos2, radius: f32, color: Color32, intensity: f32) -> Shape {
    let mut m = Mesh::default();
    const SEG: usize = 48;
    const RINGS: [(f32, f32); 4] = [(0.0, 1.0), (0.35, 0.62), (0.7, 0.22), (1.0, 0.0)];
    for (r, k) in RINGS {
        for s in 0..SEG {
            let a = s as f32 / SEG as f32 * std::f32::consts::TAU;
            let pos = center + egui::vec2(a.cos(), a.sin()) * radius * r;
            m.vertices.push(v(pos, glow(color, intensity * k)));
        }
    }
    for ring in 0..RINGS.len() as u32 - 1 {
        for s in 0..SEG as u32 {
            let (a0, a1) = (ring * SEG as u32 + s, ring * SEG as u32 + (s + 1) % SEG as u32);
            let (b0, b1) = (a0 + SEG as u32, a1 + SEG as u32);
            m.add_triangle(a0, b0, b1);
            m.add_triangle(a0, b1, a1);
        }
    }
    Shape::mesh(m)
}
