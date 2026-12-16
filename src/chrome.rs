use crate::{
    App,
    ui::{Action, Page},
};
use eframe::egui::{
    self, Align2, Color32 as C, FontId, Sense, Stroke, ViewportCommand as Cmd, vec2,
};
use egui_rell::Slot;
#[derive(Clone, Copy, PartialEq)]
pub enum Control {
    Strip,
    Avatar,
    Title,
    State,
    Menu,
    Min,
    Max,
    Close,
    Filter,
}
pub const FILTERS: [&str; 3] = ["全部", "線上", "備份"];

pub fn draw(app: &mut App, slot: &mut Slot<'_>, part: Control) -> Option<Action> {
    use Control::*;
    let p = slot.painter();
    let ctx = p.ctx();
    let r = slot.rect();
    let c = r.center();
    let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let stroke = Stroke::new(1.35, crate::style::INK);
    let mut action = None;
    if part == Title {
        let resp = slot.interact(Sense::click_and_drag());
        p.text(
            r.left_center() + vec2(14., 0.),
            Align2::LEFT_CENTER,
            "SunoLibrary",
            FontId::proportional(15.),
            crate::style::INK,
        );
        if resp.double_clicked() {
            ctx.send_viewport_cmd(Cmd::Maximized(!max))
        } else if resp.drag_started() && !max {
            ctx.send_viewport_cmd(Cmd::StartDrag)
        }
        return None;
    }
    if part == Strip {
        let bg = crate::glass::background(&app.backdrop, &p);
        bg.lens(&p, r, 4.);
        p.rect_filled(r, 0., C::from_rgba_unmultiplied(5, 8, 12, 178));
        p.line_segment(
            [r.left_bottom(), r.right_bottom()],
            (1., C::from_white_alpha(35)),
        );
        return None;
    }
    if part == Avatar {
        avatar(app, &p, r);
        return None;
    }
    let resp = slot
        .interact(Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let radius = crate::style::capsule(r);
    if part == State {
        avatar(
            app,
            &p,
            egui::Rect::from_center_size(r.left_center() + vec2(18., 0.), vec2(24., 24.)),
        );
        let color = if app.connected() {
            crate::style::INK
        } else {
            crate::style::MUTED
        };
        let [name, generation, download_count] = account_labels(ctx, app);
        let origin = r.left_center() + vec2(38., 0.);
        let mut x = origin.x + name.size().x + 20.;
        p.galley(origin - vec2(0., name.size().y / 2.), name, color);
        for (value, download) in [(generation, false), (download_count, true)] {
            let at = egui::pos2(x, r.center().y);
            let st = Stroke::new(1.5, color);
            if download {
                p.line_segment([at - vec2(0., 7.), at + vec2(0., 3.)], st);
                p.add(egui::Shape::line(
                    vec![at + vec2(-4., -1.), at + vec2(0., 3.), at + vec2(4., -1.)],
                    st,
                ));
                p.line_segment([at + vec2(-6., 6.), at + vec2(6., 6.)], st);
            } else {
                p.circle_filled(at + vec2(-3., 4.), 3.3, color);
                p.add(egui::Shape::line(
                    vec![at + vec2(0., 4.), at - vec2(0., 6.), at + vec2(6., -7.)],
                    st,
                ));
            }
            x += 10. + value.size().x + 20.;
            p.galley(at + vec2(10., -value.size().y / 2.), value, color);
        }
        resp.clone()
            .on_hover_text(format!("生成／下載剩餘額度\n{}", freshness(app)));
    }
    if part == Filter {
        crate::glass::background(&app.backdrop, &p).lens(&p, r, radius as f32);
        crate::style::rim(&p, r, radius);
        p.rect(
            r,
            radius,
            C::from_white_alpha(16),
            Stroke::new(1., C::from_white_alpha(65)),
            egui::StrokeKind::Inside,
        );
        p.text(
            r.left_center() + vec2(15., 0.),
            Align2::LEFT_CENTER,
            FILTERS[app.filter],
            FontId::proportional(14.),
            crate::style::INK,
        );
    }
    if resp.hovered() {
        p.rect_filled(
            r,
            if part == Filter { radius } else { 6 },
            if part == Close {
                C::from_rgb(172, 46, 54)
            } else {
                C::from_white_alpha(21)
            },
        );
    }
    match part {
        Menu | Filter | State => {
            if part != State {
                let d = if part == Menu {
                    c
                } else {
                    r.right_center() - vec2(16., 0.)
                };
                p.line_segment([d + vec2(-5., -2.), d + vec2(0., 3.)], stroke);
                p.line_segment([d + vec2(0., 3.), d + vec2(5., -2.)], stroke);
            }
            egui::Popup::menu(&resp)
                .frame(egui::Frame::new().inner_margin(7))
                .show(|ui| {
                    let painter = ui.painter().clone();
                    crate::glass::popup(&painter, ui.scope_id(), 11, || {
                        ui.set_min_width(130.);
                        if part == State {
                            if ui.button("個人檔案").clicked() {
                                action = Some(Action::Open(Page::Profile));
                                ui.close();
                            }
                            if ui
                                .add_enabled(
                                    !app.busy(),
                                    egui::Button::new(if app.linked {
                                        "重連或切換"
                                    } else {
                                        "連結 Suno"
                                    }),
                                )
                                .clicked()
                            {
                                action = Some(Action::Connect);
                                ui.close();
                            }
                            if app.linked
                                && ui
                                    .add_enabled(!app.busy(), egui::Button::new("解除連結"))
                                    .clicked()
                            {
                                action = Some(Action::ReviewDisconnect);
                                ui.close();
                            }
                        } else if part == Filter {
                            for (j, name) in FILTERS.iter().enumerate() {
                                if ui.selectable_label(app.filter == j, *name).clicked() {
                                    action = Some(Action::Filter(j));
                                    ui.close();
                                }
                            }
                        } else {
                            let waiting = app.waiting.is_some();
                            if ui
                                .add_enabled(
                                    !app.busy() && (waiting || app.linked),
                                    egui::Button::new("檢查更新"),
                                )
                                .clicked()
                            {
                                action = Some(if waiting {
                                    Action::Apply
                                } else {
                                    Action::Refresh
                                });
                                ui.close();
                            }
                            for (label, page) in [
                                ("版本管理", Page::Versions),
                                ("設定", Page::Settings),
                                ("關於", Page::About),
                            ] {
                                if ui.button(label).clicked() {
                                    action = Some(Action::Open(page));
                                    ui.close();
                                }
                            }
                        }
                        ui.min_rect().expand(7.)
                    });
                });
        }
        Min => {
            p.line_segment([c - vec2(6., 0.), c + vec2(6., 0.)], stroke);
            if resp.clicked() {
                ctx.send_viewport_cmd(Cmd::Minimized(true));
            }
        }
        Max => {
            let rect =
                egui::Rect::from_center_size(c, egui::Vec2::splat(if max { 9. } else { 11. }));
            if max {
                p.rect_stroke(
                    rect.translate(vec2(2., -2.)),
                    1.,
                    stroke,
                    egui::StrokeKind::Inside,
                );
            }
            p.rect_stroke(rect, 1., stroke, egui::StrokeKind::Inside);
            if resp.clicked() {
                ctx.send_viewport_cmd(Cmd::Maximized(!max));
            }
        }
        Close => {
            for y in [-5., 5.] {
                p.line_segment([c - vec2(5., y), c + vec2(5., y)], stroke);
            }
            if resp.clicked() {
                ctx.send_viewport_cmd(Cmd::Close);
            }
        }
        _ => {}
    }
    action
}

// Borderless windows need explicit edge hit testing. Keep it outside the scroll area.
pub fn resize(ui: &egui::Ui) {
    use egui::{CursorIcon as C, ResizeDirection as D};
    if ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let r = ui.max_rect();
    let Some(pt) = ui.ctx().pointer_hover_pos() else {
        return;
    };
    let x = if pt.x <= r.left() + 4. {
        -1
    } else if pt.x >= r.right() - 4. {
        1
    } else {
        0
    };
    let y = if pt.y <= r.top() + 4. {
        -1
    } else if pt.y >= r.bottom() - 4. {
        1
    } else {
        0
    };
    let (dir, cursor) = match (x, y) {
        (-1, -1) => (D::NorthWest, C::ResizeNwSe),
        (1, 1) => (D::SouthEast, C::ResizeNwSe),
        (-1, 1) => (D::SouthWest, C::ResizeNeSw),
        (1, -1) => (D::NorthEast, C::ResizeNeSw),
        (-1, 0) => (D::West, C::ResizeHorizontal),
        (1, 0) => (D::East, C::ResizeHorizontal),
        (0, -1) => (D::North, C::ResizeVertical),
        (0, 1) => (D::South, C::ResizeVertical),
        _ => return,
    };
    ui.ctx().set_cursor_icon(cursor);
    if ui.ctx().input(|i| i.pointer.primary_pressed()) {
        ui.ctx().send_viewport_cmd(Cmd::BeginResize(dir));
    }
}
pub fn freshness(app: &App) -> String {
    let state = if app.connected() {
        "已連線"
    } else if app.reconnecting {
        "連線中"
    } else if app.linked {
        "離線"
    } else {
        "未連結"
    };
    if app.usage_checked == 0 {
        return format!("{state} · 額度未知");
    }
    let ago = crate::suno::account::now().saturating_sub(app.usage_checked);
    format!(
        "{state} · 額度快取 {}",
        if ago >= 86400 {
            "已過期".to_owned()
        } else if ago < 60 {
            "剛更新".to_owned()
        } else {
            format!("{} 分鐘前", ago / 60)
        }
    )
}
fn avatar(app: &mut App, p: &egui::Painter, r: egui::Rect) {
    let url = app
        .usage
        .profile
        .as_ref()
        .and_then(|v| v.avatar_url.as_deref());
    let online = app.connected() || app.reconnecting;
    if let Some(url) = url
        && app.covers.paint_avatar(p, r, url, online)
    {
        return;
    }
    let c = r.center();
    let n = r.width().min(r.height());
    p.circle_filled(c, n * 0.49, C::from_gray(58));
    p.circle_filled(c - vec2(0., n * 0.14), n * 0.14, crate::style::INK);
    p.rect_filled(
        egui::Rect::from_center_size(c + vec2(0., n * 0.19), vec2(n * 0.51, n * 0.21)),
        8.,
        crate::style::INK,
    );
}
pub fn social(p: &egui::Painter, r: egui::Rect, values: &[String; 3]) {
    let mut x = r.left();
    for (j, value) in values.iter().enumerate() {
        let col = crate::style::INK;
        let g = p.layout_no_wrap(value.clone(), FontId::proportional(14.), col);
        let w = g.size().x + 43.;
        let pill = egui::Rect::from_min_size(egui::pos2(x, r.center().y - 13.), vec2(w, 26.));
        p.rect_filled(pill, 13., C::from_white_alpha(16));
        let c = pill.left_center() + vec2(16., 0.);
        let points = |items: &[(f32, f32)]| {
            items
                .iter()
                .map(|&(x, y)| c + vec2(x, y))
                .collect::<Vec<_>>()
        };
        match j {
            0 => {
                p.add(egui::Shape::convex_polygon(
                    points(&[(-4., -6.), (-4., 6.), (6., 0.)]),
                    col,
                    Stroke::NONE,
                ));
            }
            1 => {
                p.rect_filled(
                    egui::Rect::from_center_size(c + vec2(-6., 2.), vec2(2., 9.)),
                    1.,
                    col,
                );
                p.add(egui::Shape::convex_polygon(
                    points(&[(-3., -1.), (1., -7.), (3., -6.), (3., -2.), (-3., 3.)]),
                    col,
                    Stroke::NONE,
                ));
                p.add(egui::Shape::convex_polygon(
                    points(&[(-3., -2.), (6., -2.), (7., 0.), (5., 6.), (-3., 6.)]),
                    col,
                    Stroke::NONE,
                ));
            }
            _ => {
                p.rect_filled(
                    egui::Rect::from_center_size(c - vec2(0., 1.), vec2(15., 11.)),
                    5.,
                    col,
                );
                p.add(egui::Shape::convex_polygon(
                    points(&[(-4., 2.), (-5., 7.), (1., 3.)]),
                    col,
                    Stroke::NONE,
                ));
                for x in [-3., 0., 3.] {
                    p.circle_filled(c + vec2(x, -1.), 0.85, C::from_gray(38));
                }
            }
        }
        p.galley(egui::pos2(x + 30., c.y - g.size().y * 0.5), g, col);
        x += w + 6.;
    }
}

fn account_labels(ctx: &egui::Context, app: &App) -> [std::sync::Arc<egui::Galley>; 3] {
    let user = app
        .usage
        .profile
        .as_ref()
        .map(|p| {
            if p.display_name.trim().is_empty() {
                &p.handle
            } else {
                &p.display_name
            }
        })
        .map(String::as_str)
        .unwrap_or(if app.linked { "Suno" } else { "未連結" });
    let labels = [
        user.replace(['\r', '\n'], " "),
        crate::suno::account::count(app.usage.credits),
        crate::suno::account::count(app.usage.downloads),
    ];
    ctx.fonts_mut(|fonts| {
        labels.map(|label| {
            let mut job = egui::text::LayoutJob::simple_singleline(
                label,
                FontId::proportional(13.),
                C::PLACEHOLDER,
            );
            job.wrap.max_width = 180.;
            job.wrap.max_rows = 1;
            job.wrap.break_anywhere = true;
            fonts.layout_job(job)
        })
    })
}
pub fn account_width(ctx: &egui::Context, app: &App) -> f32 {
    38. + 2. * (20. + 10.)
        + 6.
        + account_labels(ctx, app)
            .iter()
            .map(|g| g.size().x)
            .sum::<f32>()
}
