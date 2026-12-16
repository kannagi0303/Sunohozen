use eframe::egui::{self, Color32 as C, CornerRadius, Painter, Rect, Stroke, StrokeKind};

pub const ACCENT: C = C::from_rgb(118, 189, 255);
pub const INK: C = C::from_gray(230);
pub const MUTED: C = C::from_gray(165);
pub fn editor(input: egui::TextEdit<'_>, single: bool) -> egui::TextEdit<'_> {
    let input = input.frame(
        egui::Frame::new()
            .corner_radius(14.)
            .fill(C::from_black_alpha(53))
            .stroke(Stroke::new(1., C::from_white_alpha(28)))
            .inner_margin(egui::Margin::symmetric(10, 4)),
    );
    if single {
        input.align(egui::Align2::LEFT_CENTER)
    } else {
        input
    }
}
pub const RADIUS: u8 = 11;

pub fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    v.selection.bg_fill = C::from_rgb(36, 74, 106);
    v.selection.stroke = Stroke::new(1., ACCENT);
    v.extreme_bg_color = C::from_gray(19);
    v.panel_fill = C::from_gray(12);
    v.window_fill = C::from_rgba_unmultiplied(25, 28, 33, 232);
    v.window_stroke = Stroke::new(1., C::from_white_alpha(42));
    v.window_corner_radius = CornerRadius::same(RADIUS);
    let w = &mut v.widgets;
    for (state, fill, edge) in [
        (&mut w.inactive, 46, 67),
        (&mut w.hovered, 57, 94),
        (&mut w.active, 39, 110),
        (&mut w.open, 50, 87),
    ] {
        state.corner_radius = CornerRadius::same(13);
        state.weak_bg_fill = C::from_gray(fill);
        state.bg_stroke = Stroke::new(1., C::from_gray(edge));
        state.expansion = 0.;
    }
    w.inactive.fg_stroke.color = INK;
    v
}

// Directional glints on opposing lips, with a soft inner falloff.
// One mesh per visible surface. The center stays transparent.
pub fn rim(p: &Painter, r: Rect, radius: u8) {
    bevel(p, r, radius, false, 1.);
}
pub fn inset(p: &Painter, r: Rect, radius: u8) {
    bevel(p, r, radius, true, 0.85);
}
fn bevel(p: &Painter, r: Rect, radius: u8, inverted: bool, depth: f32) {
    if !r.intersects(p.clip_rect()) || r.size().min_elem() < 6. {
        return;
    }
    let radius = (radius as f32).min(r.size().min_elem() * 0.5);
    let inside = r.shrink(radius);
    let corners = [
        inside.right_bottom(),
        inside.left_bottom(),
        inside.left_top(),
        inside.right_top(),
    ];
    let mut m = egui::Mesh::default();
    let cursor = p
        .ctx()
        .pointer_hover_pos()
        .filter(|v| r.expand(32.).contains(*v));
    let direction = egui::vec2(-0.56, -0.83);
    const N: usize = 32;
    for i in 0..N {
        let normal = egui::Vec2::angled(
            (i / 8) as f32 * std::f32::consts::FRAC_PI_2
                + (i % 8) as f32 * std::f32::consts::FRAC_PI_2 / 7.,
        );
        let point = corners[i / 8] + normal * radius;
        let dot = normal.dot(direction);
        let light = dot.abs().powi(5) * if dot > 0. { 105. } else { 65. };
        let near = cursor.map_or(0., |pt| (1. - point.distance(pt) / 110.).max(0.) * 60.);
        for (inset, intensity) in [(0., 0.2), (0.8, 1.), (1.7, 0.22), (3., 0.)] {
            m.colored_vertex(
                point - normal * inset * depth,
                if inverted && dot > 0. {
                    C::from_black_alpha(((light + 40.) * intensity) as u8)
                } else {
                    C::from_white_alpha(((light + near + 9.) * intensity * depth) as u8)
                },
            );
        }
        let a = (4 * i) as u32;
        let b = (4 * ((i + 1) % N)) as u32;
        for k in 0..3 {
            m.add_triangle(a + k, b + k, a + k + 1);
            m.add_triangle(b + k, b + k + 1, a + k + 1);
        }
    }
    p.add(m);
}

pub fn capsule(r: Rect) -> u8 {
    (r.size().min_elem() * 0.5).round() as u8
}
pub fn card_edge(p: &Painter, card: Rect, hot: bool) {
    let edge = if hot { ACCENT } else { C::from_white_alpha(33) };
    p.rect(
        card,
        RADIUS,
        C::from_white_alpha(if hot { 10 } else { 5 }),
        Stroke::new(1., edge),
        StrokeKind::Inside,
    );
    bevel(p, card, RADIUS, false, 1.14);
}
