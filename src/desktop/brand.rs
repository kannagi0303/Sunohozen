use super::*;
use std::sync::{Arc, LazyLock};

fn icon(size: f32) -> impl IntoElement {
    static LOGO: LazyLock<Arc<RenderImage>> = LazyLock::new(|| {
        let mut pixels =
            image::load_from_memory(include_bytes!(concat!(env!("OUT_DIR"), "/logo.png")))
                .expect("embedded brand icon")
                .into_rgba8();
        // GPUI RenderImage uses BGRA.
        for pixel in pixels.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        Arc::new(RenderImage::new([image::Frame::new(pixels)]))
    });
    img(LOGO.clone()).size(px(size)).flex_none()
}

// Clip the light reflection to the glyphs, leaving the title bar draggable.
fn lettering(text: &'static str, size: f32) -> Div {
    let height = size * 1.5;
    div()
        .relative()
        .flex_none()
        .whitespace_nowrap()
        .line_height(px(height))
        .font_weight(FontWeight::BOLD)
        .text_size(px(size))
        .text_color(rgb(0xaad9ff))
        .child(text)
        .child(
            div()
                .absolute()
                .left_0()
                .top_0()
                .h(px(height * 0.49))
                .overflow_hidden()
                .text_color(rgb(0xf2fcff))
                .child(text),
        )
}

pub(super) fn title() -> Div {
    h_flex()
        .flex_none()
        .gap_2()
        .child(icon(24.))
        .child(lettering(env!("CARGO_BIN_NAME"), 16.))
}

pub(super) fn about(cx: &App) -> Div {
    let words = lang(cx, "About.Description");
    v_flex().items_center().w_full().py_8().gap_3().text_center()
        .child(icon(104.))
        .child(v_flex().items_center()
            .child(lettering("スノホゼン", 30.))
            .child(div().text_size(px(18.)).text_color(rgb(0xaddaff))
                .child(concat!("- ",env!("CARGO_BIN_NAME")," -"))))
        .child(div().text_sm().text_color(rgb(0xb0c4d9))
            .child(concat!("v",env!("CARGO_PKG_VERSION"),"  ·  MIT License")))
        .child(div().mt_3().child(words.key("Tagline","Keep the story behind every song.")))
        .child(div().text_sm().text_color(rgb(0xc6d6e7))
            .child(words.key("Summary","Back up song details, lyrics, covers and analysis. Download audio separately.")))
        .child(v_flex().mt_6().gap_1().text_sm().text_color(rgb(0xa6b6c9))
            .child(words.key("Disclaimer","Sunohozen is an independent open-source app. It is not affiliated with, sponsored by or endorsed by Suno Inc."))
            .child(words.key("Trademark","Suno is a trademark of Suno Inc. The MIT license does not grant trademark rights.")))
}
