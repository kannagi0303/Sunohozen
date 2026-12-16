use gpui::{ObjectFit, RenderImage, img, prelude::*, px};
use std::sync::{Arc, LazyLock};
mod lens;
pub(super) use lens::Lens;

static BACKDROP: LazyLock<Arc<RenderImage>> = LazyLock::new(|| {
    let mut image = image::RgbaImage::new(1024, 768);
    for x in 0..1024 {
        let u = x as f32 / 1024.;
        let waves = [
            (70. + 46. * (u * 9. - 2.).sin() + 13. * (u * 19.).cos(), 1.),
            (
                136. + 26. * (u * 12. + 1.).sin() + 14. * (u * 23.).cos(),
                0.75,
            ),
            (
                80. + 17. * (u * 23. + 0.6).sin() + 6. * (u * 38.).cos(),
                0.95,
            ),
        ];
        for y in 0..768 {
            let v = y as f32;
            let mut light = 0.;
            if y < 225 {
                for (line, strength) in waves {
                    let d = v - line;
                    light += (if y < 210 { 1. } else { (225 - y) as f32 / 15. })
                        * strength
                        * (64. * (-d.abs() / 1.35).exp()
                            + 29. * (-d.abs() / if d > 0. { 5. } else { 24. }).exp());
                }
            }
            let d = (v + u * 270. + 25. * (u * 13.).sin()).rem_euclid(91.) - 45.5;
            light += (if y < 210 { 10. } else { 6. })
                * (-d.abs() / 9.).exp()
                * ((767 - y) as f32 / 40.).min(1.);
            image[(x, y)] = image::Rgba([
                (12. + light) as u8,
                (12. + light * 0.87) as u8,
                (12. + light * 0.70) as u8,
                255,
            ]);
        }
    }
    Arc::new(RenderImage::new([image::Frame::new(image)]))
});
pub(super) fn graphite() -> impl IntoElement {
    img(BACKDROP.clone())
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(px(768.))
        .object_fit(ObjectFit::Fill)
}

pub(super) use gpui_renderer_d3d11::Glass;

// GPUI owns layout, stacking, clipping, event routing and focus. Insert a
// non-interactive paint command between the lower layers and the content.
pub(super) trait GlassExt: ParentElement + Sized {
    fn glass(self, material: Glass) -> Self {
        self.child(layer(material))
    }
}
impl GlassExt for gpui::Div {}

// Component Button paints its built-in label before any extra children.
// Keep the effect underneath the entire native control, including its icon.
pub(super) fn control(button: impl IntoElement) -> gpui::Div {
    gpui::div()
        .relative()
        .flex_none()
        .self_start()
        .glass(Glass::Control)
        .child(button)
}

pub(super) fn layer(material: Glass) -> gpui::Canvas<()> {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let radius = match material {
                Glass::Card | Glass::Panel => 11.,
                Glass::Player => 8.,
                Glass::Popup => 14.,
                Glass::Inset => 12_f32.min(f32::from(bounds.size.height) * 0.5),
                Glass::Title => 0.,
                _ => f32::from(bounds.size.height) * 0.5,
            };
            material.paint(bounds, radius, window);
        },
    )
    .absolute()
    .inset_0()
}

// The GPUI Button owns focus, hit testing, and press cancellation. Only the
// highlight changes size. An icon gets a centered disc, text gets a capsule.
pub(super) fn action(
    id: &'static str,
    width: f32,
    height: f32,
    diameter: f32,
    selected: bool,
    cx: &gpui::App,
) -> gpui_component::button::Button {
    use gpui::{div, linear_color_stop, linear_gradient, px, rgb, rgba};
    use gpui_component::button::{Button, ButtonCustomVariant, ButtonVariants};
    let clear = rgba(0x00000000).into();
    let variant = ButtonCustomVariant::new(cx)
        .color(clear)
        .hover(clear)
        .active(clear)
        .foreground(rgb(0xf5f8ff).into());
    let close = id == "window-close";
    let highlight = |down: bool| {
        let (top, bottom) = match (close, down) {
            (true, true) => (0xff9584dd, 0xde3939bc),
            (true, false) => (0xff796aaa, 0xcd303076),
            (false, true) => (0xf7fcff68, 0x8ccfff3c),
            (false, false) => (0xf4faff39, 0xb4d9ff12),
        };
        linear_gradient(
            155.,
            linear_color_stop(rgba(top), 0.),
            linear_color_stop(rgba(bottom), 1.),
        )
    };
    let x = if width > 0. {
        (width - diameter) * 0.5
    } else {
        2.
    };
    let y = (height - diameter) * 0.5;
    Button::new(id)
        .custom(variant)
        .rounded(px(height * 0.5))
        .p_0()
        .h(px(height))
        .when(width > 0., |el| el.w(px(width)))
        .group(id)
        .child(
            div()
                .id("feedback")
                .absolute()
                .left(px(x))
                .right(px(x))
                .top(px(y))
                .bottom(px(y))
                .rounded_full()
                .when(selected, |el| {
                    el.bg(rgba(0x77bcff42))
                        .border_1()
                        .border_color(rgba(0x9cd5ff66))
                })
                .group_hover(id, |el| {
                    el.border_1()
                        .border_color(rgba(0xe1f3ff47))
                        .bg(highlight(false))
                })
                .group_active(id, |el| {
                    el.left(px(x + 1.))
                        .right(px(x + 1.))
                        .top(px(y + 1.))
                        .bottom(px(y + 1.))
                        .border_1()
                        .border_color(rgba(0xebfaff91))
                        .bg(highlight(true))
                }),
        )
}
