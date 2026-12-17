use super::*;
use gpui::{Div, Pixels, div, rgba};

#[derive(Clone, Copy)]
pub(in crate::desktop) enum Lens {
    Play,
    Format,
    Cloud,
    State,
    Family,
    Duration,
}

impl Lens {
    // Shared optical bounds. Interaction stays on the GPUI card and Buttons.
    fn rect(self, side: f32) -> [f32; 5] {
        match self {
            Self::Format if side < 104. => [side - 48., 49., 36., 16., 8.],
            Self::Format => [side - 48., 53., 36., 18., 9.],
            Self::Play => [side - 48., 12., 36., 36., 18.],
            Self::Cloud => [9., 9., 34., 25., 12.],
            Self::State => [9., 9., 70., 25., 12.],
            Self::Family => [8., side - 31., 48., 23., 9.],
            Self::Duration if side < 104. => [side - 56., side - 20., 52., 18., 9.],
            Self::Duration => [side - 62., side - 31., 54., 23., 9.],
        }
    }
    pub(in crate::desktop) fn overlay(self, side: Pixels) -> Div {
        let [x, y, w, h, r] = self.rect(side.into());
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .h(px(h))
            .rounded(px(r))
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |area, _, window, _| {
                        let glass = if matches!(self, Self::Play) {
                            Glass::Play
                        } else {
                            Glass::Inset
                        };
                        glass.paint(area, r, window);
                    },
                )
                .absolute()
                .inset_0(),
            )
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(13.))
            .text_color(gpui::white())
            .when(matches!(self, Self::Play), |el| {
                el.border_1()
                    .border_color(rgba(0xffffff60))
                    .bg(rgba(0x00000091))
            })
            .when(matches!(self, Self::Family), |el| el.bg(rgba(0x0000009e)))
    }
}
