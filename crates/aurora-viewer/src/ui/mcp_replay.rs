//! Local recording diagnostics projected through the current free-inspection camera.
use crate::build::geom::Cam;
use crate::mcp_bridge::RecordingReplayDisplay;
use crate::theme::Palette;
use crate::world::World;
use egui::{Align2, FontId, Id, LayerId, Order, Stroke, Vec2};
use glam::{Quat, Vec3};

#[derive(Clone)]
struct ImageTexture {
    recording_id: String,
    sequence: u64,
    texture: egui::TextureHandle,
}
fn image_cache_id(index: usize, view: usize) -> Id {
    Id::unique(("mcp-recording-replay-image", index, view))
}
pub fn clear(ctx: &egui::Context) {
    for index in 0..4 {
        for view in 0..2 {
            ctx.data_mut(|data| data.remove::<ImageTexture>(image_cache_id(index, view)));
        }
    }
}

pub fn show(ctx: &egui::Context, p: &Palette, cam: &Cam, world: &World, replay: &RecordingReplayDisplay) {
    let colors = [p.violet_light, p.teal, p.amber, p.axis_z];
    let painter = ctx
        .layer_painter(LayerId::new(Order::Background, Id::unique("mcp_recording_replay_ghosts")))
        .with_clip_rect(crate::ui::layout::work_area(ctx));
    let project = |position| {
        cam.project(position)
            .filter(|point| point.x.is_finite() && point.y.is_finite() && point.x.abs() < 1e6 && point.y.abs() < 1e6)
    };
    let mut visible = 0;
    for (index, track) in replay.tracks.iter().enumerate() {
        let Some(ghost) = &track.ghost else {
            continue;
        };
        let Some(offset) = world.region_offset(ghost.region_handle) else {
            continue;
        };
        let center = Vec3::from_array(ghost.position) + offset;
        let rotation = Quat::from_array(ghost.rotation);
        let half = Vec3::from_array(ghost.scale) * 0.5;
        let color = colors[index % colors.len()];
        let stroke = Stroke::new(1.7, color);
        let mut points = [None; 8];
        for (corner, point) in points.iter_mut().enumerate() {
            let sign = |bit: usize| if corner & (1usize << bit) == 0 { -1.0 } else { 1.0 };
            *point = project(center + rotation * (half * Vec3::new(sign(0), sign(1), sign(2))));
        }
        for index in 0..8 {
            for bit in [1, 2, 4] {
                if index & bit == 0
                    && let (Some(a), Some(b)) = (points[index], points[index | bit])
                {
                    painter.line_segment([a, b], stroke);
                }
            }
        }
        let axis_length = half.max_element().clamp(0.25, 2.0);
        for (axis, color) in [(Vec3::X, p.danger), (Vec3::Y, p.success), (Vec3::Z, p.axis_z)] {
            if let (Some(a), Some(b)) = (project(center), project(center + rotation * axis * axis_length)) {
                painter.line_segment([a, b], Stroke::new(2.0, color));
            }
        }
        for (vector, color, scale) in [(ghost.velocity, p.teal, 0.25), (ghost.acceleration, p.amber, 0.0625)] {
            if let Some(vector) = vector {
                let vector = Vec3::from_array(vector);
                if let (Some(a), Some(b)) = (project(center), project(center + (vector * scale).clamp_length_max(10.0))) {
                    painter.arrow(a, b - a, Stroke::new(1.5, color));
                }
            }
        }
        for probe in &ghost.probes {
            let origin = Vec3::from_array(probe.origin) + offset;
            let Some(screen) = project(origin) else {
                continue;
            };
            painter.circle_filled(screen, 2.5, p.teal);
            if let Some(terrain) = probe.terrain {
                let terrain = Vec3::from_array(terrain) + offset;
                if let Some(end) = project(terrain) {
                    let color = if probe.clearance.is_some_and(|value| value < 0.0) {
                        p.danger
                    } else {
                        p.success
                    };
                    painter.line_segment([screen, end], Stroke::new(1.3, color));
                    if let Some(normal) = probe.normal.and_then(|normal| project(terrain + Vec3::from_array(normal) * 0.5)) {
                        painter.arrow(end, normal - end, Stroke::new(1.1, p.axis_z));
                    }
                    if let Some(clearance) = probe.clearance {
                        painter.text(
                            end,
                            Align2::LEFT_TOP,
                            format!("{clearance:+.2} m"),
                            FontId::proportional(10.0),
                            color,
                        );
                    }
                }
            }
        }
        for ray in &ghost.configured_rays {
            let origin = Vec3::from_array(ray.origin) + offset;
            if let Some(screen) = project(origin) {
                painter.circle_filled(screen, 2.5, p.teal);
                if let Some(end) = project(Vec3::from_array(ray.end) + offset) {
                    painter.line_segment([screen, end], Stroke::new(1.0, p.teal.gamma_multiply(0.4)));
                }
            }
            for hit in &ray.hits {
                let position = Vec3::from_array(hit.position) + offset;
                let Some(screen) = project(position) else { continue };
                painter.circle_filled(screen, 3.0, p.success);
                if let Some(normal) = hit.normal.and_then(|normal| project(position + Vec3::from_array(normal) * 0.5)) {
                    painter.arrow(screen, normal - screen, Stroke::new(1.1, p.axis_z));
                }
                painter.text(
                    screen,
                    Align2::LEFT_TOP,
                    format!("{:.2} m", hit.distance),
                    FontId::proportional(10.0),
                    p.success,
                );
            }
        }
        for pair in track.path.windows(2) {
            if let (Some(a), Some(b)) = (
                project(Vec3::from_array(pair[0]) + offset),
                project(Vec3::from_array(pair[1]) + offset),
            ) {
                painter.line_segment([a, b], Stroke::new(1.0, color.gamma_multiply(0.7)));
            }
        }
        if let Some(screen) = project(center + Vec3::Z * (half.z + 0.15)) {
            let label = if track.archived {
                aurora_i18n::tr!("fs-mcp-replay-archive-ghost", track = (index + 1).to_string())
            } else if ghost.bounds_known {
                aurora_i18n::tr!("fs-mcp-replay-ghost", track = (index + 1).to_string())
            } else {
                aurora_i18n::tr!("fs-mcp-replay-placeholder", track = (index + 1).to_string())
            };
            painter.text(screen, Align2::CENTER_BOTTOM, label, FontId::proportional(12.0), color);
            if painter.clip_rect().contains(screen) {
                visible += 1;
            }
        }
    }
    let area = crate::ui::layout::work_area(ctx);
    egui::Area::new(Id::unique("mcp_recording_replay_status"))
        .order(Order::Foreground)
        .interactable(false)
        .anchor(Align2::LEFT_TOP, Vec2::new(area.left() + 8.0, area.top() + 48.0))
        .show(ctx, |ui| {
            crate::ui::widgets::overlay(ui, p, egui::Margin::symmetric(10, 6), |ui| {
                ui.label(egui::RichText::new(aurora_i18n::tr!("fs-mcp-replay-history")).strong().color(p.ink));
                ui.label(aurora_i18n::tr!(
                    "fs-mcp-replay-time",
                    seconds = format!("{:.2}", replay.offset_us as f64 / 1e6),
                    duration = format!("{:.2}", replay.duration_us as f64 / 1e6)
                ));
                ui.label(aurora_i18n::tr!(
                    "fs-mcp-replay-tracks",
                    count = visible.to_string(),
                    total = replay.tracks.len().to_string()
                ));
                if replay
                    .tracks
                    .iter()
                    .any(|track| track.ghost.as_ref().is_some_and(|ghost| ghost.velocity.is_some()))
                {
                    ui.colored_label(p.teal, aurora_i18n::tr!("fs-mcp-replay-velocity"));
                }
                if replay
                    .tracks
                    .iter()
                    .any(|track| track.ghost.as_ref().is_some_and(|ghost| ghost.acceleration.is_some()))
                {
                    ui.colored_label(p.amber, aurora_i18n::tr!("fs-mcp-replay-acceleration"));
                }
                for (index, track) in replay.tracks.iter().enumerate() {
                    if let Some(control) = &track.control {
                        ui.label(aurora_i18n::tr!(
                            "fs-mcp-replay-local-controls",
                            track = (index + 1).to_string(),
                            seconds = format!("{:.2}", control.elapsed_us as f64 / 1e6),
                            requested = format!("{:08X}", control.state.requested_flags),
                            prepared = format!("{:08X}", control.state.prepared_flags),
                            captured = format!("{:08X}", control.state.captured_flags)
                        ));
                    }
                }
                for index in 0..4 {
                    ui.horizontal(|ui| {
                        for view in 0..2 {
                            let id = image_cache_id(index, view);
                            let Some(image) = replay.tracks.get(index).and_then(|track| track.images[view].as_ref()) else {
                                ctx.data_mut(|data| data.remove::<ImageTexture>(id));
                                continue;
                            };
                            let cached = ctx.data(|data| data.get_temp::<ImageTexture>(id));
                            let texture = if let Some(cached) =
                                cached.filter(|cached| cached.recording_id == image.recording_id && cached.sequence == image.sequence)
                            {
                                cached.texture
                            } else {
                                let texture = ctx.load_texture(
                                    format!("historical-camera-{index}-{view}"),
                                    (*image.pixels).clone(),
                                    egui::TextureOptions::LINEAR,
                                );
                                ctx.data_mut(|data| {
                                    data.insert_temp(
                                        id,
                                        ImageTexture {
                                            recording_id: image.recording_id.clone(),
                                            sequence: image.sequence,
                                            texture: texture.clone(),
                                        },
                                    )
                                });
                                texture
                            };
                            ui.vertical(|ui| {
                                ui.label(aurora_i18n::tr!(
                                    "fs-mcp-replay-camera-frame",
                                    track = (index + 1).to_string(),
                                    view = (view + 1).to_string(),
                                    seconds = format!("{:.2}", image.requested_us as f64 / 1e6)
                                ));
                                let size = texture.size_vec2();
                                let factor = (144.0 / size.x.max(size.y)).min(1.0);
                                ui.add(egui::Image::from_texture((texture.id(), size * factor)));
                            });
                        }
                    });
                }
            });
        });
    if replay.playing {
        ctx.request_repaint_after(std::time::Duration::from_millis(40));
    }
}
