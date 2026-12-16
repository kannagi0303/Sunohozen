use eframe::egui::{self, Align2, FontId, Sense, vec2};
use std::time::{Duration, Instant};
#[derive(Default)]
pub(super) struct Notice {
    current: String,
    started: Option<Instant>,
}
impl Notice {
    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        message: &mut String,
        task: Option<&str>,
        player: bool,
    ) {
        let body = task.unwrap_or(message);
        if body.is_empty() {
            self.current.clear();
            self.started = None;
            return;
        }
        if self.current != body {
            self.current = body.to_owned();
            self.started = Some(Instant::now());
        }
        let elapsed = self
            .started
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_secs_f32();
        let life = if task.is_some() { f32::INFINITY } else { 6. };
        if elapsed >= life {
            self.current.clear();
            message.clear();
            return;
        }
        let slide = (elapsed.min(life - elapsed) / 0.20).clamp(0., 1.);
        if slide < 1. {
            ctx.request_repaint()
        } else if task.is_none() {
            ctx.request_repaint_after(Duration::from_secs_f32((life - elapsed - 0.19).max(0.)));
        }
        let bottom = 16.
            + if player {
                crate::player_panel::HEIGHT + crate::player_panel::INSET
            } else {
                0.
            };
        let notice = egui::Area::new(egui::Id::unique("app-notice"))
            .order(egui::Order::Foreground)
            .movable(false)
            .constrain(false)
            .anchor(
                Align2::RIGHT_BOTTOM,
                vec2(-16. + (1. - slide).powi(3) * 420., -bottom),
            )
            .show(ctx, |ui| {
                let width = 370f32.min(ui.ctx().content_rect().width() - 40.);
                let g = ui.painter().layout(
                    body.to_owned(),
                    FontId::proportional(15.),
                    crate::style::INK,
                    width - 36.,
                );
                let (r, resp) =
                    ui.allocate_exact_size(vec2(width, g.size().y + 28.), Sense::click());
                let p = ui.painter();
                crate::glass::popup(p, ui.scope_id(), 12, || r);
                p.rect_filled(
                    egui::Rect::from_min_size(r.min + vec2(7., 12.), vec2(3., r.height() - 24.)),
                    2.,
                    crate::style::ACCENT,
                );
                p.galley(r.min + vec2(20., 14.), g, crate::style::INK);
                resp.clicked()
            });
        if notice.inner && task.is_none() {
            message.clear();
            self.current.clear();
            ctx.request_repaint();
        }
    }
}
