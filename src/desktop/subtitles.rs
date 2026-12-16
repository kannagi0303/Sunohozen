use crate::lyrics::Timeline;
use gpui::{prelude::*, *};
use std::time::Duration;

fn line(t: &Timeline, index: usize, pos: f64, highlight: bool) -> StyledText {
    let mut text = String::new();
    let mut highlights = Vec::new();
    for (n, words) in t.0.iter().enumerate() {
        if n != index && !t.simultaneous(n, index) {
            continue;
        }
        if !text.is_empty() {
            text.push_str("  ")
        }
        for word in words {
            let start = text.len();
            text.push_str(&word.text);
            if highlight && pos >= word.start && start < text.len() {
                let color = if pos < word.end {
                    rgb(0xffdf75)
                } else {
                    rgb(0x99d2ff)
                };
                highlights.push((
                    start..text.len(),
                    HighlightStyle {
                        color: Some(color.into()),
                        ..Default::default()
                    },
                ));
            }
        }
    }
    StyledText::new(text).with_highlights(highlights)
}

pub(super) fn render(t: &Timeline, song: usize, pos: f64) -> Option<Div> {
    if t.0.is_empty() {
        return None;
    }
    let active = t.active(pos);
    let lines = t.lines(pos, active);
    let duration = lines
        .next
        .map_or(0.36, |(_, time)| (time - lines.start).clamp(0.01, 0.36));
    let rows = [
        lines.prev.map(|v| v.0),
        Some(lines.current),
        lines.next.map(|v| v.0),
    ];
    let mut viewport = div().relative().w_full().h(px(40.)).overflow_hidden();
    for (slot, index) in rows.into_iter().enumerate() {
        let Some(index) = index else { continue };
        let row = div()
            .absolute()
            .w_full()
            .h(px(20.))
            .line_height(px(20.))
            .truncate()
            .text_center()
            .text_color(if slot == 2 {
                rgb(0xc0c9d1)
            } else {
                rgb(0xffffff)
            })
            .child(line(
                t,
                index,
                pos,
                slot == 0 || (slot == 1 && active.is_some()),
            ));
        let place = move |row: Div, phase: f32| {
            let (opacity, size) = match slot {
                0 => (1. - phase, 15.),
                1 => (1., 13. + 2. * phase),
                _ => (phase, 13.),
            };
            row.top(px(20. * (slot as f32 - phase)))
                .opacity(opacity)
                .font_weight(if slot == 2 {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::BOLD
                })
                .text_size(px(size))
        };
        if lines.prev.is_some() && pos - lines.start < duration + 0.08 {
            // A new key only on a line change. Per-word highlighting must not restart the slide.
            let id = SharedString::from(format!("subtitle-{song}-{}-{slot}", lines.current));
            viewport = viewport.child(
                row.with_animation(
                    id,
                    Animation::new(Duration::from_secs_f64(duration))
                        .with_easing(|v| v * v * (3. - 2. * v)),
                    place,
                ),
            );
        } else if slot != 0 {
            viewport = viewport.child(place(row, 1.));
        }
    }
    Some(viewport)
}
