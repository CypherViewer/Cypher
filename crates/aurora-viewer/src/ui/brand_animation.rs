//! The original Cypher startup and loading animation, exported at 24 fps.
//! Indexed independent WebP frames allow the CPU splash to seek without a decoder
//! process or GPU and the viewer to upload only the frame currently displayed.

use egui::{Color32, Rect, TextureHandle, Vec2};
use std::time::Duration;

const FRAMES: &[u8] = include_bytes!("../../../../assets/branding/cypher-animation.frames");
const STILL: &[u8] = include_bytes!("../../../../assets/branding/cypher-still.png");
const FPS: f32 = 24.0;
const INTRO: usize = 80;
const LOOP: usize = 96;

#[derive(Clone)]
struct CachedFrame {
    index: usize,
    texture: TextureHandle,
}

fn frame_index(elapsed: f32, opening: bool, reduced_motion: bool) -> usize {
    if reduced_motion {
        return INTRO;
    }
    let frame = (elapsed.max(0.0) * FPS) as usize;
    if opening && frame < INTRO {
        frame
    } else {
        INTRO + (frame.saturating_sub(if opening { INTRO } else { 0 })) % LOOP
    }
}

fn frame_bytes(index: usize) -> Option<&'static [u8]> {
    let offset = |i: usize| {
        let word: [u8; 4] = FRAMES.get(i * 4..(i + 1) * 4)?.try_into().ok()?;
        Some(u32::from_le_bytes(word) as usize)
    };
    FRAMES.get(offset(index)?..offset(index + 1)?)
}

fn decode(index: usize) -> Option<egui::ColorImage> {
    let mut image = frame_bytes(index)
        .and_then(|bytes| image::load_from_memory_with_format(bytes, image::ImageFormat::WebP).ok())
        .or_else(|| image::load_from_memory(STILL).ok())?
        .to_rgba8();
    // The original animation is lit against black. Treat its radiance as
    // premultiplied colour so it blends into the viewer's existing backdrop.
    for pixel in image.pixels_mut() {
        pixel[3] = pixel[0].max(pixel[1]).max(pixel[2]);
    }
    let size = [image.width() as usize, image.height() as usize];
    Some(egui::ColorImage::from_rgba_premultiplied(size, image.as_raw()))
}

/// Replace the pixels of one texture only when the displayed frame changes.
pub fn texture(ctx: &egui::Context, elapsed: f32, opening: bool, reduced_motion: bool) -> Option<TextureHandle> {
    let index = frame_index(elapsed, opening, reduced_motion);
    let id = egui::Id::unique("cypher-brand-animation");
    let previous = ctx.data(|data| data.get_temp::<CachedFrame>(id));
    if !reduced_motion {
        ctx.request_repaint_after(Duration::from_secs_f32(1.0 / FPS));
    }
    if let Some(frame) = &previous
        && frame.index == index
    {
        return Some(frame.texture.clone());
    }
    let image = decode(index)?;
    let texture = if let Some(frame) = previous {
        let mut texture = frame.texture;
        texture.set(image, egui::TextureOptions::LINEAR);
        texture
    } else {
        ctx.load_texture("cypher-brand-animation", image, egui::TextureOptions::LINEAR)
    };
    ctx.data_mut(|data| {
        data.insert_temp(
            id,
            CachedFrame {
                index,
                texture: texture.clone(),
            },
        )
    });
    Some(texture)
}

/// Draw the frame at its original aspect ratio with an independently fading backdrop.
pub fn paint(painter: &egui::Painter, rect: Rect, texture: &TextureHandle, alpha: f32) {
    let size = Vec2::new(640.0, 360.0);
    let scale = (rect.width() / size.x).min(rect.height() / size.y);
    let frame = Rect::from_center_size(rect.center(), size * scale);
    painter.image(
        texture.id(),
        frame,
        Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
        // theme-guard: brand — preserve the animation's authored colours.
        Color32::WHITE.gamma_multiply(alpha.clamp(0.0, 1.0)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_once_then_repeats_the_loading_loop() {
        assert_eq!(frame_index(0.0, true, false), 0);
        assert_eq!(frame_index(4.0, true, false), 96);
        assert_eq!(frame_index(0.0, false, false), INTRO);
        assert_eq!(frame_index(4.0, false, false), INTRO);
        assert_eq!(frame_index(100.0, true, true), INTRO);
        for i in 0..INTRO + LOOP {
            assert!(frame_bytes(i).is_some_and(|bytes| bytes.starts_with(b"RIFF")));
        }
    }
}
