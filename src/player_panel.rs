//! Native two-row transport. The panel and full lyrics share one playback clock.
const WHITE: C = C::WHITE;
const GREY: C = C::from_gray(220);
const BLUE: C = C::from_rgb(150, 207, 255);
use crate::{
    App,
    layout::Part,
    ui::{Action, Page},
    views::{clock, line},
};
use eframe::egui::{self, Align2, Color32 as C, FontId, Rect, Sense, Stroke, pos2, vec2};
use egui_rell::{Insets, LayoutLength::*, Slot, UiElement, block, cols, rows};
#[derive(Clone, Copy, PartialEq)]
pub enum Control {
    Surface,
    Title,
    Lyrics,
    Previous,
    Toggle,
    Next,
    Mode,
    Seek,
    Volume,
    Repeat,
    Menu,
    Elapsed,
    Duration,
}
use Control::*;
pub const INSET: f32 = 12.;
pub const HEIGHT: f32 = 80.;
pub fn layout(app: &App, i: usize, width: f32) -> UiElement<Part> {
    let node = |role| block(Part::Player(role));
    let controls = cols([
        node(Previous).width(Pixel(36.)),
        node(Toggle).width(Pixel(44.)),
        node(Next).width(Pixel(36.)),
    ])
    .gap(6.)
    .width(Pixel(128.));
    let progress = cols([
        node(Elapsed).width(Pixel(40.)),
        node(Seek).width(Star(1.)),
        node(Duration).width(Pixel(40.)),
    ])
    .height(Pixel(16.));
    let center = rows([node(Lyrics).height(Pixel(40.)), progress]).width(Star(1.));
    let tools = cols([Mode, Repeat, Volume, Menu].map(|role| node(role).width(Pixel(36.))))
        .width(Pixel(144.));
    cols([
        block(Part::Cover(i, app.lib.songs[i].cover_path())).width(Pixel(56.)),
        node(Title).width(Pixel((width * 0.17).clamp(140., 240.))),
        controls,
        center,
        tools,
    ])
    .gap(((width - 850.) / 40. + 8.).clamp(8., 12.))
    .padding(Insets {
        left: 12.,
        right: 12.,
        top: 12.,
        bottom: 12.,
    })
    .height(Pixel(HEIGHT))
    .decorate(Part::Player(Surface))
}
fn caption(p: &egui::Painter, r: Rect, text: &str, size: f32, color: C) {
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        FontId::proportional(size),
        color,
    );
    job.wrap.max_width = r.width();
    job.wrap.max_rows = 1;
    let galley = p.layout_job(job);
    p.galley(r.center() - 0.5 * galley.size(), galley, color);
}

// Interpolate the decoder's discrete position samples only for visual motion.
// Word highlighting, seeks and the transport remain bound to the audio clock.
#[derive(Clone, Copy, Default)]
struct MotionClock {
    last: Option<(usize, f64, f64, f64)>,
}
impl MotionClock {
    fn sample(&mut self, song: usize, pos: f64, now: f64, paused: bool) -> f64 {
        if paused {
            self.last = None;
            return pos;
        }
        let mut value = pos;
        if let Some((old, raw, time, shown)) = self.last
            && old == song
            && pos >= raw
            && (0.0..0.12).contains(&(now - time))
        {
            let predicted = shown + now - time;
            if (predicted - pos).abs() < 0.075 {
                value = (predicted + (pos - predicted) * 0.12)
                    .clamp(shown.min(pos + 0.032), pos + 0.032);
            }
        }
        self.last = Some((song, pos, now, value));
        value
    }
}
fn lyrics(app: &App, i: usize, p: &egui::Painter, r: Rect, pos: f64, active: Option<usize>) {
    let s = &app.lib.songs[i];
    let t = &s.timeline;
    if t.0.is_empty() {
        caption(
            p,
            r,
            if s.legacy_timing {
                "只有舊版時間軸，更新後可同步歌詞"
            } else {
                "尚無同步歌詞"
            },
            15.,
            GREY,
        );
        return;
    }
    let crate::lyrics::Lines {
        current: j,
        start,
        prev,
        next,
    } = t.lines(pos, active);
    let paused = app
        .playback
        .as_ref()
        .is_none_or(|play| play.player.is_paused());
    let now = p.ctx().input(|i| i.time);
    let shown = p.ctx().data_mut(|data| {
        data.get_temp_mut_or_default::<MotionClock>(egui::Id::unique("subtitle-motion"))
            .sample(i, pos, now, paused)
    });
    let phase = if prev.is_some() {
        slide(shown - start, next.map(|(_, v)| v - start))
    } else {
        1.
    };
    if !paused && (phase < 1. || next.is_some_and(|(_, time)| time - pos < 0.06)) {
        p.ctx().request_repaint();
    }
    let clip = p.with_clip_rect(r.intersect(p.clip_rect()));
    let paint = |index: usize, y: f32, size: f32, opacity: f32, highlight: bool| {
        if opacity <= 0. {
            return;
        }
        let mut job = egui::text::LayoutJob::default();
        for n in 0..t.0.len() {
            if n != index && !t.simultaneous(n, index) {
                continue;
            }
            if !job.text.is_empty() {
                job.append(
                    "  ",
                    0.,
                    egui::TextFormat {
                        font_id: FontId::proportional(16.),
                        ..Default::default()
                    },
                )
            }
            let fragment = line(app, i, n, pos, highlight, 16.);
            for mut section in fragment.sections {
                section.format.color = match section.format.color {
                    crate::style::MUTED => GREY,
                    crate::style::INK => WHITE,
                    crate::style::ACCENT => BLUE,
                    color => color,
                };
                job.append(
                    &fragment.text[section.byte_range.start.0..section.byte_range.end.0],
                    0.,
                    section.format,
                );
            }
        }
        job.wrap.max_width = (r.width() - 16.).max(1.);
        job.wrap.max_rows = 1;
        let g = clip.layout_job(job);
        // A single glyph layout keeps kerning and truncation stable while scaling.
        let scale = size / 16.;
        let at = pos2(r.center().x, r.top() + y) - g.size() * (0.5 * scale);
        let mut shape = egui::epaint::TextShape::new(egui::Pos2::ZERO, g, WHITE);
        if scale != 1. {
            shape.transform(egui::emath::TSTransform::from_scaling(scale));
        }
        shape.pos = at;
        shape.opacity_factor = opacity;
        let mut shadow = shape.clone();
        shadow.pos.y += 1.;
        shadow.override_text_color = Some(C::from_black_alpha(185));
        clip.add(shadow);
        if size > 13. {
            let mut weight = shape.clone();
            weight.pos.x += 0.55;
            weight.opacity_factor *= 0.65 * (size - 13.) / 3.;
            clip.add(weight);
        }
        clip.add(shape);
    };
    if let Some((n, _)) = prev
        && phase < 1.
    {
        paint(n, 11. - 20. * phase, 16., 1. - phase, true);
    }
    paint(
        j,
        31. - 20. * phase,
        13. + 3. * phase,
        0.95 + 0.05 * phase,
        active.is_some(),
    );
    if let Some((n, _)) = next {
        paint(n, 51. - 20. * phase, 13., 0.95 * phase, false)
    }
}
fn slide(elapsed: f64, gap: Option<f64>) -> f32 {
    let duration = gap.unwrap_or(1.).clamp(0.001, 0.42);
    let t = (elapsed / duration).clamp(0., 1.) as f32;
    t * t * (3. - 2. * t)
}
fn mode_icon(
    p: &egui::Painter,
    r: Rect,
    mode: crate::queue::Mode,
    repeat: Option<crate::queue::Repeat>,
    hover: bool,
) {
    use crate::queue::Mode::*;
    let c = r.center();
    let stroke = Stroke::new(
        1.8,
        if hover || repeat.map_or(mode != Sequence, |v| v != crate::queue::Repeat::Off) {
            BLUE
        } else {
            WHITE
        },
    );
    if hover {
        p.circle_filled(c, 16., C::from_white_alpha(24));
    }
    let path = |points: &[(f32, f32)]| {
        p.add(egui::Shape::line(
            points.iter().map(|&(x, y)| c + vec2(x, y)).collect(),
            stroke,
        ));
    };
    match repeat {
        None if mode == Sequence => {
            for y in [-6., 0., 6.] {
                path(&[(-9., y), (-7., y)]);
                path(&[(-3., y), (if y < 0. { 9. } else { 2. }, y)]);
            }
            p.add(egui::Shape::convex_polygon(
                vec![c + vec2(5., -1.), c + vec2(11., 3.), c + vec2(5., 7.)],
                stroke.color,
                Stroke::NONE,
            ));
        }
        None => {
            path(&[(-10., 6.), (-6., 6.), (5., -6.), (10., -6.)]);
            path(&[(-10., -6.), (-6., -6.), (-3., -3.)]);
            path(&[(2., 3.), (5., 6.), (10., 6.)]);
            for y in [-6., 6.] {
                path(&[(7., y - 3.), (10., y), (7., y + 3.)]);
            }
        }
        Some(state) => {
            for d in [-1., 1.] {
                path(&[
                    (-9. * d, 2. * d),
                    (-9. * d, -4. * d),
                    (-7. * d, -6. * d),
                    (6. * d, -6. * d),
                ]);
                path(&[(3. * d, -9. * d), (6. * d, -6. * d), (3. * d, -3. * d)]);
            }
            if state == crate::queue::Repeat::One {
                path(&[(-2., -1.), (0., -3.), (0., 3.)]);
            }
        }
    }
}
fn transport(p: &egui::Painter, r: Rect, control: Control, hover: bool, paused: bool) {
    let c = r.center();
    let main = control == Toggle;
    let dir = if control == Previous { -1. } else { 1. };
    let color = if main { C::from_rgb(11, 26, 43) } else { WHITE };
    if main || hover {
        p.circle_filled(
            c,
            if main { 20. } else { 16. },
            if main {
                if hover { WHITE } else { BLUE }
            } else {
                C::from_white_alpha(32)
            },
        );
    }
    if main && !paused {
        for x in [-4., 4.] {
            p.rect_filled(
                Rect::from_center_size(c + vec2(x, 0.), vec2(4., 16.)),
                1.,
                color,
            );
        }
    } else {
        let origin = c + vec2(if main { 1.5 } else { -2. * dir }, 0.);
        let size = if main { 8. } else { 6. };
        p.add(egui::Shape::convex_polygon(
            vec![
                origin + vec2(-size * 0.7 * dir, -size),
                origin + vec2(size * dir, 0.),
                origin + vec2(-size * 0.7 * dir, size),
            ],
            color,
            Stroke::NONE,
        ));
        if !main {
            p.rect_filled(
                Rect::from_center_size(c + vec2(7. * dir, 0.), vec2(2.5, 13.)),
                1.,
                color,
            );
        }
    }
}
fn volume_control(app: &mut App, slot: &Slot<'_>) {
    let p = slot.painter();
    let ctx = p.ctx();
    let r = slot.rect();
    let c = r.center();
    let resp = slot
        .interact(Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let id = resp.id.with("volume");
    let mut value = app.settings.volume;
    let color = if resp.hovered() { BLUE } else { WHITE };
    p.add(egui::Shape::convex_polygon(
        [
            (-10., -3.),
            (-6., -3.),
            (-1., -8.),
            (-1., 8.),
            (-6., 3.),
            (-10., 3.),
        ]
        .map(|(x, y)| c + vec2(x, y))
        .to_vec(),
        color,
        Stroke::NONE,
    ));
    let stroke = Stroke::new(1.7, color);
    if value == 0 {
        for d in [-1., 1.] {
            p.line_segment([c + vec2(3., 3. * d), c + vec2(9., -3. * d)], stroke);
        }
    } else {
        for n in 0..value.div_ceil(34).min(3) {
            let radius = 5. + n as f32 * 3.5;
            p.add(egui::Shape::line(
                (-5..=5)
                    .map(|k| c + vec2(-1., 0.) + egui::Vec2::angled(k as f32 * 0.14) * radius)
                    .collect(),
                stroke,
            ));
        }
    }
    let (now, pointer) = ctx.input(|i| (i.time, i.pointer.hover_pos()));
    let area = Rect::from_min_size(pos2(c.x - 26., r.top() - 146.), vec2(52., 144.));
    let until = ctx.data(|d| d.get_temp::<f64>(id)).unwrap_or(-1.);
    let over =
        resp.hovered() || (now < until && pointer.is_some_and(|pt| area.expand(4.).contains(pt)));
    if !over && now >= until && !resp.clicked() {
        return;
    }
    let mut save = false;
    if resp.clicked() {
        value = ctx.data_mut(|d| {
            if value == 0 {
                d.get_temp(id.with("restore")).unwrap_or(60)
            } else {
                d.insert_temp(id.with("restore"), value);
                0
            }
        });
        save = true;
    }
    if over {
        let wheel = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| {
                    if let egui::Event::MouseWheel { delta, .. } = e {
                        Some(delta.y)
                    } else {
                        None
                    }
                })
                .sum::<f32>()
        });
        if wheel != 0. {
            value = (value as i32 + wheel.signum() as i32 * 3).clamp(0, 100) as u32;
            save = true;
        }
    }
    let dragging = egui::Area::new(id.with("area"))
        .order(egui::Order::Foreground)
        .fixed_pos(area.min)
        .movable(false)
        .show(ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(area.size(), Sense::click_and_drag());
            let painter = ui.painter();
            crate::glass::popup(painter, id, 14, || rect);
            let x = rect.center().x;
            let top = rect.top() + 36.;
            let bottom = rect.bottom() - 14.;
            if (response.dragged() || response.clicked() || response.drag_stopped())
                && let Some(pt) = response.interact_pointer_pos()
            {
                value = (((bottom - pt.y) / (bottom - top)).clamp(0., 1.) * 100.).round() as u32;
            }
            save |= response.clicked() || response.drag_stopped();
            let y = bottom - (bottom - top) * value as f32 / 100.;
            painter.text(
                rect.center_top() + vec2(0., 16.),
                Align2::CENTER_CENTER,
                format!("{value}%"),
                FontId::monospace(12.),
                WHITE,
            );
            painter.line_segment([pos2(x, top), pos2(x, bottom)], (3., GREY));
            painter.line_segment([pos2(x, y), pos2(x, bottom)], (3., BLUE));
            painter.circle_filled(pos2(x, y), 5., WHITE);
            response.dragged()
        })
        .inner;
    if over || dragging {
        ctx.data_mut(|d| d.insert_temp(id, now + 0.4));
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(200));
    if value != app.settings.volume {
        app.settings.volume = value;
        if let Some(play) = &app.playback {
            play.player.set_volume(value as f32 / 100.);
        }
    }
    if save {
        app.save("volume");
    }
}
pub fn draw(
    app: &mut App,
    control: Control,
    slot: &mut Slot<'_>,
    pos: f64,
    active: Option<usize>,
) -> Option<Action> {
    let play = app.playback.as_ref()?;
    let i = play.song;
    let s = &app.lib.songs[i];
    let r = slot.rect();
    let p = slot.painter();
    let c = r.center();
    let paused = play.player.is_paused();
    match control {
        Surface => {
            slot.interact(Sense::click_and_drag());
            app.player_glass.paint(&p, r);
        }
        Title | Lyrics => {
            if control == Title {
                let mut title = egui::text::LayoutJob::simple_singleline(
                    s.display_name().to_string(),
                    FontId::proportional(16.),
                    WHITE,
                );
                title.wrap.max_width = r.width();
                title.wrap.max_rows = 1;
                let galley = p.layout_job(title);
                p.galley(
                    r.left_center() + vec2(0., -10. - galley.size().y / 2.),
                    galley,
                    WHITE,
                );
                let date = s
                    .date()
                    .chars()
                    .take(16)
                    .collect::<String>()
                    .replace('T', " ");
                p.with_clip_rect(r.intersect(p.clip_rect())).text(
                    r.left_center() + vec2(0., 12.),
                    Align2::LEFT_CENTER,
                    date,
                    FontId::proportional(12.),
                    GREY,
                );
            } else {
                lyrics(app, i, &p, r, pos, active)
            }
            if slot
                .interact(Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("回到播放中的歌曲")
                .clicked()
            {
                return Some(if control == Lyrics {
                    Action::ShowLyrics(i)
                } else {
                    Action::Open(Page::Song(s.key()))
                });
            }
        }
        Previous | Next | Toggle => {
            let (action, hint) = match control {
                Previous => (Action::Previous, "上一首"),
                Next => (Action::Next, "下一首"),
                _ => (Action::Play(i), if paused { "播放" } else { "暫停" }),
            };
            let resp = slot
                .interact(Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(hint);
            transport(&p, r, control, resp.hovered(), paused);
            if resp.clicked() {
                return Some(action);
            }
        }
        Mode | Repeat => {
            let repeat = (control == Repeat).then_some(app.queue.repeat);
            let response = slot
                .interact(Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(repeat.map_or(app.queue.mode.label(), |v| v.label()));
            mode_icon(&p, r, app.queue.mode, repeat, response.hovered());
            if response.clicked() {
                return Some(if control == Repeat {
                    Action::Repeat
                } else {
                    Action::Mode
                });
            }
        }
        Menu => {
            for x in [-6., 0., 6.] {
                p.circle_filled(c + vec2(x, 0.), 1.8, C::from_gray(135));
            }
            slot.interact(Sense::hover())
                .on_hover_text("更多功能尚未開放");
        }
        Volume => volume_control(app, slot),
        Elapsed | Duration => {
            p.text(
                c,
                Align2::CENTER_CENTER,
                clock(if control == Elapsed {
                    pos
                } else {
                    play.duration
                }),
                FontId::monospace(11.),
                GREY,
            );
        }
        Seek => {
            let bounds = r;
            let response = slot
                .interact(Sense::click_and_drag())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let hot = response.hovered() || response.dragged();
            let track =
                Rect::from_center_size(bounds.center(), vec2((bounds.width() - 16.).max(1.), 3.));
            let hover = response
                .interact_pointer_pos()
                .or_else(|| response.hover_pos())
                .map(|m| ((m.x - track.left()) / track.width()).clamp(0., 1.));
            let mut ratio = (pos / play.duration.max(0.01)).clamp(0., 1.) as f32;
            if let Some(h) = hover {
                if response.dragged() || response.clicked() || response.drag_stopped() {
                    ratio = h;
                }
                {
                    if (response.clicked() || response.drag_stopped())
                        && play.duration > 0.
                        && let Err(e) = play.seek(h as f64 * play.duration)
                    {
                        app.message = e
                    }
                    response.on_hover_text(clock(h as f64 * play.duration));
                }
            }
            let x = track.left() + track.width() * ratio;
            p.rect_filled(track, 2., C::from_white_alpha(50));
            p.rect_filled(
                Rect::from_min_max(track.min, pos2(x, track.bottom())),
                2.,
                BLUE,
            );
            p.circle_filled(pos2(x, c.y), if hot { 5. } else { 4. }, WHITE);
        }
    }
    None
}
