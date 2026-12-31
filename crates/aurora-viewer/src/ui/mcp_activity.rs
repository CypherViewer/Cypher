//! Peripheral automation feedback. The mesh only paints the viewport edge;
//! the small top banner is the only interactive surface.
use crate::theme::Palette;
use crate::ui::widgets;
use egui::{Color32, Id, Mesh, Pos2, Rect, RichText, Stroke, StrokeKind, Vec2};

const GRADIENT_WIDTH: f32 = 30.0;

fn corners(rect: Rect) -> [Pos2; 4] {
    [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()]
}

fn perimeter(rect: Rect, color: Color32) -> Mesh {
    let mut mesh = Mesh::default();
    let width = GRADIENT_WIDTH.min(rect.width() * 0.25).min(rect.height() * 0.25);
    if width <= 0.0 {
        return mesh;
    }
    let inner = rect.shrink(width);
    let outer_color = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 155);
    for point in corners(rect) {
        mesh.colored_vertex(point, outer_color);
    }
    for point in corners(inner) {
        mesh.colored_vertex(point, Color32::TRANSPARENT);
    }
    for edge in 0..4u32 {
        let next = (edge + 1) % 4;
        mesh.add_triangle(edge, next, next + 4);
        mesh.add_triangle(edge, next + 4, edge + 4);
    }
    mesh
}

/// Returns true only when the user clicked the cancel button. It neither
/// captures input over the world nor draws anything for an idle connection.
pub fn show(ctx: &egui::Context, p: &Palette, active: bool) -> bool {
    if !active {
        return false;
    }
    let rect = ctx.content_rect();
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return false;
    }
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::unique("mcp_activity_perimeter")));
    painter.add(egui::Shape::mesh(perimeter(rect, p.success)));
    painter.rect_stroke(rect, 0.0, Stroke::new(2.0, p.success), StrokeKind::Inside);
    let top = (crate::ui::layout::work_area(ctx).top() - rect.top()).max(0.0) + 10.0;
    let mut cancelled = false;
    egui::Area::new(Id::unique("mcp_activity_banner"))
        .order(egui::Order::Foreground)
        .fade_in(false)
        .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, top))
        .constrain(true)
        .show(ctx, |ui| {
            widgets::overlay(ui, p, egui::Margin::symmetric(12, 6), |ui| {
                ui.horizontal_wrapped(|ui| {
                    widgets::glyph(ui, "circle-filled", p.success, 12.0);
                    ui.label(RichText::new(aurora_i18n::tr!("fs-mcp-automation-active")).strong().color(p.ink));
                    cancelled = widgets::flat_button(ui, p, aurora_i18n::tr!("fs-mcp-automation-cancel")).clicked();
                });
            });
        });
    ctx.request_repaint_after(std::time::Duration::from_millis(100));
    cancelled
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn perimeter_has_a_transparent_inner_edge_without_covering_the_world() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0));
        let mesh = perimeter(rect, Color32::GREEN);
        assert_eq!(mesh.vertices.len(), 8);
        assert_eq!(mesh.indices.len(), 24);
        assert!(mesh.vertices[..4].iter().all(|v| v.color.a() > 0));
        assert!(mesh.vertices[4..].iter().all(|v| v.color.a() == 0));
        assert_eq!(mesh.vertices[4].pos, rect.shrink(GRADIENT_WIDTH).min);
        for triangle in mesh.indices.as_chunks::<3>().0 {
            assert!(triangle.iter().any(|&index| index < 4));
            assert!(triangle.iter().any(|&index| index >= 4));
        }
    }
    #[test]
    fn active_banner_cancel_button_receives_a_native_egui_click() {
        fn label_rect(shape: &egui::Shape, label: &str) -> Option<Rect> {
            match shape {
                egui::Shape::Text(t) if t.galley.text() == label && !t.galley.elided => Some(Rect::from_min_size(t.pos, t.galley.size())),
                egui::Shape::Vec(shapes) => shapes.iter().find_map(|s| label_rect(s, label)),
                _ => None,
            }
        }
        let ctx = egui::Context::default();
        let theme = crate::theme::Theme::default();
        theme.apply(&ctx, 1.0);
        crate::ui::fonts::apply(&ctx, crate::ui::fonts::DEFAULT);
        let palette = theme.palette();
        let mut time = 0.0;
        let mut frame = |active, events| {
            time += 0.1;
            let mut cancelled = false;
            let out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0))),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |_| {
                    cancelled = show(&ctx, &palette, active);
                },
            );
            (crate::ui::login::test_output(out), cancelled)
        };
        let label = aurora_i18n::tr!("fs-mcp-automation-cancel");
        let (idle, cancelled) = frame(false, vec![]);
        assert!(!cancelled);
        assert!(idle.shapes.iter().all(|shape| label_rect(&shape.shape, label).is_none()));
        for _ in 0..3 {
            frame(true, vec![]);
        }
        let (active, _) = frame(true, vec![]);
        let at = active
            .shapes
            .iter()
            .find_map(|shape| label_rect(&shape.shape, label))
            .expect("visible cancel label")
            .center();
        let click = |pressed| {
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ]
        };
        assert!(!frame(true, click(true)).1);
        assert!(frame(true, click(false)).1);
    }

    #[test]
    fn narrow_viewports_keep_the_gradient_inside_the_viewport() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(20.0, 12.0));
        let mesh = perimeter(rect, Color32::GREEN);
        assert!(mesh.vertices.iter().all(|v| rect.contains(v.pos)));
        assert!(mesh.vertices[4].pos.x < mesh.vertices[6].pos.x);
    }
}
