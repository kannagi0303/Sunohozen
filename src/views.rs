use crate::{
    App,
    layout::Part,
    ui::{Action, Page},
};
use crate::{
    covers::CoverFit,
    style::{self, ACCENT, INK, MUTED},
};
use eframe::egui::{self, Align2, Color32 as C, FontFamily, FontId, Rect, RichText, Sense};
use egui_rell::Slot;
pub(crate) fn clock(t: f64) -> String {
    format!("{:02}:{:02}", t as u64 / 60, t as u64 % 60)
}
pub(crate) fn line(
    app: &App,
    i: usize,
    j: usize,
    pos: f64,
    active: bool,
    size: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    for p in &app.lib.songs[i].timeline.0[j] {
        let color = if !active {
            MUTED
        } else if pos < p.start {
            INK
        } else if pos < p.end {
            C::GOLD
        } else {
            ACCENT
        };
        job.append(
            &p.text,
            0.,
            egui::TextFormat {
                color,
                font_id: FontId::proportional(size),
                ..Default::default()
            },
        );
    }
    job
}
// Ui::put centers small widgets. Give the label the full row for left-aligned
// text and stable selection, even as synchronized colors change.
pub(crate) fn body_format(job: &mut egui::text::LayoutJob, w: f32) {
    job.wrap.max_width = w.max(1.);
    for section in &mut job.sections {
        section.format.line_height = Some(24f32.max(section.format.font_id.size + 4.));
    }
}
fn selectable(slot: &mut Slot<'_>, mut job: egui::text::LayoutJob) -> egui::Response {
    let r = slot.rect();
    body_format(&mut job, r.width());
    let mut galley = slot.painter().layout_job(job);
    std::sync::Arc::make_mut(&mut galley)
        .rect
        .set_width(r.width());
    slot.label(egui::Label::new(galley).selectable(true))
}
pub fn render(
    app: &mut App,
    part: &Part,
    slot: &mut Slot<'_>,
    pos: f64,
    current: Option<usize>,
    active: Option<usize>,
) -> Option<Action> {
    use Part::*;
    let r = slot.rect();
    let p = slot.painter();
    if matches!(part, Card(..)) && !r.intersect(p.clip_rect()).is_positive() {
        return None;
    }
    let glass = crate::glass::background(&app.backdrop, &p);
    match part {
        Markdown(job) => {
            selectable(slot, job.clone());
        }
        DownloadStage(stage) => {
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                stage,
                FontId::proportional(15.),
                INK,
            );
        }
        SyncStatus(i) => {
            let s = &app.lib.songs[*i];
            let c = app.comparisons.get(s.id());
            let saved = |yes| if yes { "已備份" } else { "未備份" };
            let cover = c.map_or(saved(s.cloud_cover.is_some()), |v| v.cover);
            let timing = c.map_or(saved(!s.timeline.0.is_empty()), |v| v.lyrics);
            let unlock = match app.unlocks.get(s.id()) {
                Some(true) => "已解鎖",
                Some(false) => "未解鎖",
                None => "未知",
            };
            glass.lens(&p, r, 9.);
            style::rim(&p, r, 9);
            let mut tips = vec![];
            for (k, (label, status)) in [
                ("封面", cover),
                ("說明", caption_status(s, &app.cloud)),
                ("歌詞", saved(s.local() && !s.lyric.trim().is_empty())),
                ("音樂", saved(s.official_audio)),
                ("下載", unlock),
            ]
            .into_iter()
            .enumerate()
            {
                let x = r.left() + 25. + k as f32 * 50.;
                p.text(
                    egui::pos2(x, r.top() + 15.),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(14.),
                    INK,
                );
                let pt = |dx, dy| egui::pos2(x + dx, r.top() + 42. + dy);
                match status {
                    "已備份" | "已解鎖" => {
                        p.add(egui::Shape::line(
                            vec![pt(-6., 0.), pt(-2., 4.), pt(6., -5.)],
                            (2., C::LIGHT_GREEN),
                        ));
                    }
                    "可更新" | "無法比對" | "未知" => {
                        p.text(
                            pt(0., 0.),
                            Align2::CENTER_CENTER,
                            if status == "可更新" { "更新" } else { "?" },
                            FontId::proportional(13.),
                            C::GOLD,
                        );
                    }
                    _ => {
                        for dx in [-4., 4.] {
                            p.line_segment([pt(dx, -4.), pt(-dx, 4.)], (1.6, MUTED));
                        }
                    }
                }
                tips.push(format!("{label}　{status}"));
            }
            slot.interact(Sense::hover()).on_hover_text(format!("{}\n動態歌詞　{timing}\n封面以 Suno 備份為準，音樂代表已保存官方音檔，下載代表本次連線查得的解鎖狀態。",tips.join("\n")));
        }
        Field(n) => {
            glass.lens(&p, r, 14.);
            style::rim(&p, r, 14);
            let draft = &mut app.draft;
            let value = &mut draft.values[*n];
            let input = if *n < 3 {
                egui::TextEdit::singleline(value)
            } else {
                egui::TextEdit::multiline(value).desired_rows(3)
            };
            if slot
                .text_edit(style::editor(input.font(FontId::proportional(16.)), *n < 3))
                .changed()
            {
                draft.discard = false
            }
        }
        Social(values) => crate::chrome::social(&p, r, values),
        Chrome(control) => return crate::chrome::draw(app, slot, *control),
        Frost => {
            glass.card(&p, r);
            style::card_edge(&p, r, false);
        }
        VersionName(j) => {
            glass.lens(&p, r, 14.);
            style::rim(&p, r, 14);
            slot.text_edit(style::editor(
                egui::TextEdit::singleline(&mut app.editor.entries[*j].label).hint_text("版本名稱"),
                true,
            ));
        }
        Blank => {}
        Text(t, size) => {
            let title = *size >= 28.;
            let family = FontFamily::Proportional;
            let color = if *size <= 14. { MUTED } else { INK };
            let galley = p.layout(t.clone(), FontId::new(*size, family), color, r.width());
            let y = if r.height() <= 54. {
                ((r.height() - galley.size().y) * 0.5).max(0.)
            } else {
                0.
            };
            let at = r.min + egui::vec2(0., y);
            if title {
                p.galley(at + egui::vec2(1., 0.), galley.clone(), color);
            }
            p.galley(at, galley, color);
        }
        Button(t, action, on) => {
            if matches!(action, Action::Copy(_)) {
                let resp = slot
                    .interact(Sense::click())
                    .on_hover_text(t)
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let color = if resp.hovered() { ACCENT } else { INK };
                let c = r.center();
                let front = Rect::from_center_size(c + egui::vec2(2., 2.), egui::vec2(12., 14.));
                p.rect_stroke(front, 2., (1.5, color), egui::StrokeKind::Inside);
                let b = front.translate(egui::vec2(-4., -4.));
                p.add(egui::Shape::line(
                    vec![b.left_bottom(), b.left_top(), b.right_top()],
                    (1.5, color),
                ));
                return resp.clicked().then(|| action.clone());
            }
            let button = egui::Button::new(RichText::new(t).size(15.).color(INK))
                .selected(*on)
                .truncate();
            let radius = style::capsule(r);
            glass.lens(&p, r, radius as f32);
            let hover = p
                .ctx()
                .pointer_hover_pos()
                .is_some_and(|pt| r.contains(pt) && p.clip_rect().contains(pt));
            let fill = if *on {
                C::from_rgba_unmultiplied(22, 92, 150, 145)
            } else {
                C::from_white_alpha(if hover { 36 } else { 14 })
            };
            let button = button
                .corner_radius(radius)
                .fill(fill)
                .stroke(egui::Stroke::new(
                    1.,
                    if *on {
                        ACCENT
                    } else {
                        C::from_white_alpha(if hover { 97 } else { 44 })
                    },
                ));
            let response = slot.button(button).on_hover_text(t);
            if !response.is_pointer_button_down_on() {
                style::rim(&p, response.rect, radius);
            }
            if response.clicked() {
                return Some(action.clone());
            }
        }
        VersionRow(i, label) => {
            let s = &app.lib.songs[*i];
            let selected = app.selected.contains(&s.key());
            let resp = slot
                .interact(Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let indent = ((label.len() - label.trim_start().len()) / 2) as f32 * 12.;
            let x = r.left() + 8. + indent.min(r.width() * 0.22);
            glass.lens(&p, r, 7.);
            p.rect_filled(
                r,
                7.,
                if selected {
                    C::from_rgba_unmultiplied(34, 85, 132, 155)
                } else if resp.hovered() {
                    C::from_white_alpha(34)
                } else {
                    C::from_white_alpha(15)
                },
            );
            let role = if label.is_empty() {
                "根作品"
            } else {
                label.trim()
            };
            let tag = if selected {
                format!("✓ {role}")
            } else {
                role.to_string()
            };
            let g = p.text(
                egui::pos2(x, r.center().y),
                Align2::LEFT_CENTER,
                tag,
                FontId::proportional(13.),
                ACCENT,
            );
            p.text(
                egui::pos2(g.right() + 10., r.center().y),
                Align2::LEFT_CENTER,
                s.display_name(),
                FontId::proportional(15.),
                INK,
            );
            if resp
                .on_hover_text(format!("{role}  ·  {}", s.display_name()))
                .clicked()
            {
                return Some(Action::Choose(*i));
            }
        }
        Card(i, family, count) => {
            let i = *i;
            let s = &app.lib.songs[i];
            let response = slot
                .interact(Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let cover = Rect::from_min_size(r.min, egui::Vec2::splat(r.width()));
            let source = app.covers.paint(
                &p,
                cover,
                s.cover_path(),
                s.preview_cover(),
                CoverFit::Card(r),
            );
            let hot = response.hovered() || app.selected.contains(&s.key());
            let mut footer = r;
            footer.min.y = cover.bottom();
            glass.card(&p.with_clip_rect(p.clip_rect().intersect(footer)), r);
            style::card_edge(&p, r, hot);
            let p = p.with_clip_rect(r.shrink(5.).intersect(p.clip_rect()));
            let row = |y: f32, t: &str, size: f32, color: C| {
                let mut job = egui::text::LayoutJob::simple_singleline(
                    t.to_owned(),
                    FontId::proportional(size),
                    color,
                );
                job.wrap.max_width = r.width() - 28.;
                job.wrap.max_rows = 1;
                let g = p.layout_job(job);
                p.galley(cover.left_bottom() + egui::vec2(14., y), g, color);
            };
            row(6., s.display_name(), 14., if hot { ACCENT } else { INK });
            if matches!(app.page, Page::Family(_)) {
                return response
                    .on_hover_text(s.display_name())
                    .clicked()
                    .then_some(Action::Choose(i));
            }
            let seconds = app
                .playback
                .as_ref()
                .filter(|v| v.song == i)
                .map(|p| p.duration)
                .filter(|t| *t > 0.)
                .or(s.local_duration)
                .or_else(|| s.preview.as_ref().map(|v| v.duration));
            if let Some(t) = seconds.filter(|t| *t > 0. && t.is_finite()) {
                let rect = Rect::from_min_size(
                    cover.right_bottom() - egui::vec2(62., 31.),
                    egui::vec2(54., 23.),
                );
                if let Some(src) = source {
                    src.lens(&p, rect, 9.);
                }
                style::inset(&p, rect, 9);
                p.text(
                    rect.center() + egui::vec2(0., 0.8),
                    Align2::CENTER_CENTER,
                    clock(t),
                    FontId::monospace(13.),
                    C::from_black_alpha(190),
                );
                p.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    clock(t),
                    FontId::monospace(13.),
                    C::WHITE,
                );
            }
            if *count > 1 {
                let label = if app.selecting {
                    "整組".into()
                } else {
                    format!("{} 版", count)
                };
                let rect = Rect::from_min_size(
                    cover.left_bottom() - egui::vec2(-8., 31.),
                    egui::vec2(48., 23.),
                );
                let hover = response.hover_pos().is_some_and(|pt| rect.contains(pt));
                if let Some(src) = source {
                    src.lens(&p, rect, 9.);
                }
                p.rect_filled(
                    rect,
                    9.,
                    if hover {
                        C::from_rgba_unmultiplied(31, 84, 128, 190)
                    } else {
                        C::from_black_alpha(158)
                    },
                );
                p.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(13.),
                    C::WHITE,
                );
                if response.clicked()
                    && response
                        .interact_pointer_pos()
                        .is_some_and(|pt| rect.contains(pt))
                {
                    return Some(if app.selecting {
                        Action::SelectFamily(*family)
                    } else {
                        Action::Choose(i)
                    });
                }
            }
            let update = app
                .comparisons
                .get(s.id())
                .is_some_and(|c| c.cover == "可更新" || c.lyrics == "可更新");
            if app.selecting
                || update
                || matches!(
                    app.states[i],
                    crate::catalog::Status::Cloud | crate::catalog::Status::Changed
                )
            {
                let tag = if app.selecting {
                    if app.selected.contains(&s.key()) {
                        "✓ 已選取"
                    } else {
                        "選取"
                    }
                } else {
                    if update {
                        "可更新"
                    } else {
                        app.states[i].label()
                    }
                };
                let cloud = !app.selecting
                    && !update
                    && matches!(app.states[i], crate::catalog::Status::Cloud);
                let badge = Rect::from_min_size(
                    r.min + egui::vec2(9., 9.),
                    egui::vec2(if cloud { 34. } else { 70. }, 25.),
                );
                if let Some(src) = source {
                    src.lens(&p, badge, 12.);
                }
                style::inset(&p, badge, 12);
                if cloud {
                    let c = badge.center();
                    cloud_outline(&p, c);
                    if response.hover_pos().is_some_and(|pt| badge.contains(pt)) {
                        response.clone().on_hover_text("僅雲端");
                    }
                } else {
                    p.text(
                        badge.center(),
                        Align2::CENTER_CENTER,
                        tag,
                        FontId::proportional(13.),
                        ACCENT,
                    );
                }
            }
            if !app.selecting && s.audio.is_some() {
                let center = cover.right_top() + egui::vec2(-30., 30.);
                let hit = Rect::from_center_size(center, egui::Vec2::splat(42.));
                let running = app
                    .playback
                    .as_ref()
                    .is_some_and(|v| v.song == i && !v.player.is_paused() && !v.ended());
                let hint = if running {
                    "暫停"
                } else {
                    "播放本機音訊"
                };
                let hovered = response.hover_pos().is_some_and(|pt| hit.contains(pt));
                if hovered {
                    response.clone().on_hover_text(hint);
                }
                if let Some(src) = source {
                    src.lens(
                        &p,
                        Rect::from_center_size(center, egui::Vec2::splat(36.)),
                        18.,
                    );
                }
                p.circle_filled(
                    center,
                    18.,
                    if hovered {
                        C::from_rgba_unmultiplied(31, 84, 128, 190)
                    } else {
                        C::from_black_alpha(145)
                    },
                );
                let button = Rect::from_center_size(center, egui::Vec2::splat(36.));
                p.circle_filled(
                    center,
                    18.,
                    C::from_white_alpha(if hovered { 26 } else { 12 }),
                );
                style::rim(&p, button, 18);
                p.circle_stroke(center, 18., egui::Stroke::new(1., C::from_white_alpha(96)));
                if running {
                    for x in [-4., 4.] {
                        p.rect_filled(
                            Rect::from_center_size(center + egui::vec2(x, 0.), egui::vec2(4., 15.)),
                            1.,
                            C::WHITE,
                        );
                    }
                } else {
                    p.add(egui::Shape::convex_polygon(
                        vec![
                            center + egui::vec2(-5., -8.),
                            center + egui::vec2(8., 0.),
                            center + egui::vec2(-5., 8.),
                        ],
                        C::WHITE,
                        egui::Stroke::NONE,
                    ));
                }
                if response.clicked()
                    && response
                        .interact_pointer_pos()
                        .is_some_and(|pt| hit.contains(pt))
                {
                    return Some(Action::Play(i));
                }
            }
            if response.on_hover_text(s.display_name()).clicked() {
                return Some(Action::Choose(i));
            }
        }
        Cover(i, path) => {
            app.covers.paint(
                &p,
                r,
                path.clone(),
                app.lib.songs.get(*i).and_then(|s| s.preview_cover()),
                CoverFit::Square,
            );
            if (current == Some(*i) || matches!(app.page, Page::Family(_)))
                && slot.interact(Sense::click()).clicked()
            {
                return Some(Action::Open(Page::Song(app.lib.songs[*i].key())));
            }
        }
        HeroCover(i) => {
            let s = &app.lib.songs[*i];
            app.covers
                .paint(&p, r, s.cover_path(), s.preview_cover(), CoverFit::Square);
            if s.local() {
                let response = slot
                    .interact(Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if response.hovered() {
                    let overlay = Rect::from_center_size(
                        r.center_bottom() - egui::vec2(0., 27.),
                        egui::vec2(r.width() - 24., 30.),
                    );
                    p.rect_filled(overlay, 9., C::from_black_alpha(190));
                    p.text(
                        overlay.center(),
                        Align2::CENTER_CENTER,
                        "管理封面",
                        FontId::proportional(14.),
                        INK,
                    );
                }
                if response.clicked() {
                    return Some(Action::Open(Page::Gallery(s.key())));
                }
            }
        }
        GalleryCover(j, large, selected) => {
            if !r.intersect(p.clip_rect()).is_positive() {
                return None;
            }
            let path = app.gallery.get(*j)?;
            if *large {
                app.covers
                    .paint(&p, r, Some(path.clone()), None, CoverFit::Contain);
            } else {
                let resp = slot
                    .interact(Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let focus = app.preview == *j;
                glass.lens(&p, r, 12.);
                style::rim(&p, r, 12);
                p.rect_filled(
                    r,
                    12.,
                    C::from_white_alpha(if focus || resp.hovered() { 36 } else { 16 }),
                );
                if *selected || focus {
                    p.rect_stroke(
                        r,
                        12.,
                        egui::Stroke::new(
                            if *selected { 2. } else { 1. },
                            if *selected { ACCENT } else { MUTED },
                        ),
                        egui::StrokeKind::Inside,
                    );
                }
                let picture = Rect::from_min_size(
                    r.min + egui::vec2(8., 8.),
                    egui::Vec2::splat(r.width() - 16.),
                );
                app.covers
                    .paint(&p, picture, Some(path.clone()), None, CoverFit::Contain);
                if *selected {
                    let badge =
                        Rect::from_min_size(picture.min + egui::vec2(5., 5.), egui::vec2(74., 24.));
                    p.rect_filled(badge, 6., C::from_black_alpha(202));
                    p.text(
                        badge.center(),
                        Align2::CENTER_CENTER,
                        "目前使用",
                        FontId::proportional(14.),
                        ACCENT,
                    );
                }
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                p.text(
                    r.left_bottom() + egui::vec2(9., -21.),
                    Align2::LEFT_CENTER,
                    &name,
                    FontId::proportional(14.),
                    INK,
                );
                if resp.on_hover_text(name).clicked() {
                    return Some(Action::PreviewCover(*j));
                }
            }
        }
        Words(i, j) => {
            let synced = current == Some(*i)
                && active.is_some_and(|k| app.lib.songs[*i].timeline.simultaneous(k, *j));
            let job = line(app, *i, *j, pos, synced, 16.);
            selectable(slot, job);
        }
        Line(i, j) => {
            let song = &app.lib.songs[*i];
            let can_seek = matches!(app.page, Page::Song(_) | Page::Family(_))
                && song.audio.is_some()
                && song.timeline.start(*j).is_some();
            let resp = slot.interact(Sense::hover());
            if can_seek
                && resp.contains_pointer()
                && p.ctx().input(|input| {
                    input
                        .pointer
                        .button_double_clicked(egui::PointerButton::Primary)
                })
            {
                return Some(Action::Jump(*i, *j));
            }
        }
        Player(control) => return crate::player_panel::draw(app, *control, slot, pos, active),
    }
    None
}
fn caption_status(s: &crate::library::Song, cloud: &[crate::suno::Item]) -> &'static str {
    if !s.local() {
        return "未備份";
    }
    if !s.display_caption().trim().is_empty() {
        return "已備份";
    }
    match cloud
        .iter()
        .find(|v| !s.id().is_empty() && v.id.eq_ignore_ascii_case(s.id()))
        .and_then(|v| v.metadata.as_ref()?.caption.as_deref())
    {
        Some(v) if v.trim().is_empty() => "已備份",
        Some(_) => "未備份",
        None => "未知",
    }
}

fn cloud_outline(p: &egui::Painter, c: egui::Pos2) {
    // One continuous silhouette avoids seams where the lobes meet.
    let mut points = Vec::with_capacity(25);
    for (x, y, r, start, end) in [
        (-5., 1.5, 4., 90., 252.),
        (-0.5, -0.5, 6., 199., 334.),
        (5., 1., 4.5, 265., 450.),
    ] {
        for i in 0..=7 {
            let degrees: f32 = start + (end - start) * i as f32 / 7.;
            points.push(c + egui::vec2(x, y) + egui::Vec2::angled(degrees.to_radians()) * r);
        }
    }
    p.add(egui::Shape::closed_line(
        points.clone(),
        egui::Stroke::new(2.6, C::from_black_alpha(112)),
    ));
    p.add(egui::Shape::closed_line(
        points,
        egui::Stroke::new(1.45, ACCENT),
    ));
}
