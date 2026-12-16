use super::*;
use super::{remote::Job, shelf::field};
use gpui_component::{Icon, Selectable, clipboard::Clipboard, text::TextView};

impl Desktop {
    fn toggle_section(&self, key: &'static str, label: &'static str, cx: &Context<Self>) -> Div {
        material::control(
            Button::new(key)
                .h(px(if key == "raw" { 38. } else { 32. }))
                .w(px(match key {
                    "style" => 85.,
                    "raw" => 132.,
                    "negative" => 104.,
                    _ => 106.,
                }))
                .text_size(px(15.))
                .rounded(px(17.))
                .label(label)
                .selected(self.tools.flags.contains(key))
                .on_click(cx.listener(move |s, _, _, cx| {
                    if !s.tools.flags.insert(key) {
                        s.tools.flags.remove(key);
                    }
                    cx.notify()
                })),
        )
    }
    fn status(&self, d: &Collection, i: usize) -> Div {
        let song = &d.lib.songs[i];
        let yes = |v: bool| if v { "已備份" } else { "未備份" };
        let caption = if !song.local() {
            "未備份"
        } else if !song.display_caption().trim().is_empty() {
            "已備份"
        } else {
            d.items
                .iter()
                .find(|v| !song.id().is_empty() && v.id.eq_ignore_ascii_case(song.id()))
                .and_then(|v| v.metadata.as_ref()?.caption.as_deref())
                .map_or("未知", |v| yes(v.trim().is_empty()))
        };
        let compare = self.comparisons.get(song.id());
        let cover = compare.map_or_else(
            || {
                yes(song
                    .cloud_cover
                    .as_ref()
                    .is_some_and(|name| song.dir.join("covers").join(name).is_file()))
            },
            |v| v.cover,
        );
        let unlocked = match self.unlocks.get(song.id()) {
            Some(Some(true)) => "已解鎖",
            Some(Some(false)) => "未解鎖",
            _ => "未知",
        };
        glass()
            .w(px(250.))
            .h(px(60.))
            .flex_none()
            .flex()
            .justify_center()
            .items_center()
            .child(
                h_flex().children(
                    [
                        ("封面", cover),
                        ("說明", caption),
                        ("歌詞", yes(song.local() && !song.lyric.trim().is_empty())),
                        ("音樂", yes(song.official_audio)),
                        ("下載", unlocked),
                    ]
                    .into_iter()
                    .map(|(label, state)| {
                        let (icon, color) = match state {
                            "已備份" | "已解鎖" => (IconName::Check, 0x88e593),
                            "未知" | "無法比對" | "可更新" => (IconName::Info, 0xffd065),
                            _ => (IconName::X, 0xadb0ba),
                        };
                        v_flex()
                            .items_center()
                            .w(px(49.))
                            .gap_1()
                            .text_sm()
                            .child(label)
                            .child(Icon::new(icon).text_color(rgb(color)).small())
                    }),
                ),
            )
    }
    pub(super) fn detail(
        &self,
        d: &Collection,
        i: usize,
        width: Pixels,
        cx: &Context<Self>,
    ) -> Div {
        let side = px(((f32::from(width) - 56.) * 0.20).clamp(192., 226.));
        let song = &d.lib.songs[i];
        let text = song.detail_text(&d.items);
        let details = crate::backup::insights::combined(song, &d.items);
        let sections = crate::backup::insights::sections(&details);
        let expanded = self.tools.flags.contains("info");
        let transfer = self.transfer.as_ref().filter(|(id, _)| id == song.id());
        let mut body = v_flex().gap(px(14.)).child(
            glass().p(px(13.)).child(
                h_flex()
                    .gap(px(20.))
                    .items_start()
                    .child(
                        div()
                            .id("artwork")
                            .relative()
                            .group("hero-cover")
                            .when(song.local(), |el| {
                                el.cursor_pointer().on_click(
                                    cx.listener(move |s, _, _, cx| s.panel(Panel::Gallery(i), cx)),
                                )
                            })
                            .child(d.art(song, side))
                            .when(song.local(), |el| {
                                el.child(
                                    h_flex()
                                        .absolute()
                                        .bottom_3()
                                        .left_3()
                                        .right_3()
                                        .h(px(30.))
                                        .rounded(px(9.))
                                        .justify_center()
                                        .bg(rgba(0x000000be))
                                        .text_sm()
                                        .child("管理封面")
                                        .invisible()
                                        .group_hover("hero-cover", |s| s.visible()),
                                )
                            }),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .min_h(side)
                            .gap(px(3.))
                            .child(
                                h_flex()
                                    .items_start()
                                    .gap_3()
                                    .child(
                                        v_flex()
                                            .min_w_0()
                                            .flex_1()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .text_size(px(21.))
                                                    .child(song.display_name().to_owned()),
                                            )
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .text_color(rgb(0xabb4be))
                                                    .child(song.date().to_owned()),
                                            ),
                                    )
                                    .child(self.status(d, i)),
                            )
                            .child(field("說明", text.caption))
                            .when(text.caption.trim().is_empty(), |el| {
                                el.child(text.placeholder)
                            })
                            .child(div().flex_1())
                            .child(h_flex().gap_2().map(|el| {
                                if song.audio.is_some() {
                                    el.child(material::control(
                                        self.play(i, cx)
                                            .rounded(px(17.))
                                            .w(px(112.))
                                            .h(px(34.))
                                            .label(if self.player.read(cx).playing(i) {
                                                "暫停"
                                            } else {
                                                "播放"
                                            }),
                                    ))
                                } else if !song.id().is_empty() {
                                    el.child(material::control(
                                        Button::new("download")
                                            .w(px(112.))
                                            .h(px(34.))
                                            .rounded(px(17.))
                                            .primary()
                                            .label(
                                                transfer
                                                    .map_or("下載", |(_, stage)| stage)
                                                    .to_owned(),
                                            )
                                            .on_click(cx.listener(move |s, _, w, cx| {
                                                s.request(Job::Download(i, false), w, cx)
                                            })),
                                    ))
                                } else {
                                    el
                                }
                            })),
                    ),
            ),
        );
        let mut styles = h_flex().gap(px(9.)).flex_wrap();
        for (key, label, value) in [
            ("style", "風格", song.style.as_str()),
            ("negative", "反向風格", song.negative_style.as_str()),
        ] {
            styles = styles
                .child(self.toggle_section(key, label, cx))
                .when(!value.is_empty(), |el| {
                    el.child(Clipboard::new(label).value(value.to_owned()))
                });
        }
        body = body.child(styles);
        for (key, value) in [
            ("style", song.style.as_str()),
            ("negative", song.negative_style.as_str()),
        ] {
            if self.tools.flags.contains(key) {
                body = body.child(gpui_base::SelectableText::new(
                    key,
                    if value.is_empty() {
                        "尚無資料"
                    } else {
                        value
                    }
                    .to_owned(),
                ));
            }
        }
        if !text.prompt.trim().is_empty() {
            body = body
                .child(
                    h_flex()
                        .h(px(30.))
                        .gap(px(9.))
                        .child(div().text_size(px(20.)).child("生曲提示詞"))
                        .child(Clipboard::new("prompt").value(text.prompt.to_owned())),
                )
                .child(gpui_base::SelectableText::new(
                    "prompt-text",
                    text.prompt.to_owned(),
                ));
        }
        if !song.id().is_empty() {
            body = body
                .child(
                    h_flex()
                        .gap_3()
                        .child(self.toggle_section(
                            "info",
                            if expanded {
                                "收起資訊"
                            } else {
                                "作品資訊"
                            },
                            cx,
                        ))
                        .children(
                            [
                                ("play_count", IconName::Play),
                                ("like_count", IconName::ThumbsUp),
                                ("comment_count", IconName::MessageCircle),
                            ]
                            .into_iter()
                            .map(|(key, icon)| {
                                glass().px_2().py_1().child(
                                    h_flex().gap_1().child(Icon::new(icon).small()).child(
                                        details[key]
                                            .as_u64()
                                            .map_or_else(|| "—".into(), |v| v.to_string()),
                                    ),
                                )
                            }),
                        ),
                )
                .child(super::information::information(d, i, &details, expanded));
        }
        let synced = !song.timeline.0.is_empty();
        let raw = self.tools.flags.contains("raw") || !synced;
        body = body.child(
            h_flex()
                .gap(px(9.))
                .h(px(38.))
                .id("lyrics-tools")
                .anchor_scroll(Some(self.lyrics_anchor.clone()))
                .child(div().w(px(52.)).text_size(px(20.)).child("歌詞"))
                .child(
                    div()
                        .flex_1()
                        .text_sm()
                        .text_color(rgb(0xa6a6a6))
                        .when(!raw && song.audio.is_some(), |el| {
                            el.child("拖曳選取 · 雙擊跳播")
                        }),
                )
                .when(synced, |el| {
                    el.child(self.toggle_section(
                        "raw",
                        if raw {
                            "查看同步歌詞"
                        } else {
                            "查看原始歌詞"
                        },
                        cx,
                    ))
                })
                .when(!song.lyric.is_empty(), |el| {
                    el.child(Clipboard::new("full").value(song.lyric.clone()))
                        .child(Clipboard::new("clean").value(crate::lyrics::clean(&song.lyric)))
                })
                .when(!raw && song.local() && !song.id().is_empty(), |el| {
                    el.child(material::control(
                        Button::new("align")
                            .w(px(112.))
                            .h(px(38.))
                            .rounded(px(19.))
                            .label("更新時間軸")
                            .on_click(
                                cx.listener(move |s, _, w, cx| s.request(Job::Alignment(i), w, cx)),
                            ),
                    ))
                }),
        );
        if raw {
            if !synced && song.local() {
                let hint = if song.id().is_empty() {
                    "缺少 Suno ID，無法取得時間軸"
                } else if song.legacy_timing {
                    "只有舊版時間軸。更新後即可逐字同步，雙擊歌詞跳轉。"
                } else {
                    "尚無官方時間軸。更新後即可逐字同步，雙擊歌詞跳轉。"
                };
                body = body.child(
                    glass().pl(px(12.)).pr(px(6.)).py(px(6.)).child(
                        h_flex()
                            .gap(px(9.))
                            .child(div().flex_1().text_size(px(15.)).child(hint))
                            .when(!song.id().is_empty(), |el| {
                                el.child(material::control(
                                    Button::new("align-missing")
                                        .primary()
                                        .rounded(px(17.))
                                        .w(px(130.))
                                        .h(px(34.))
                                        .label("更新時間軸")
                                        .on_click(cx.listener(move |s, _, w, cx| {
                                            s.request(Job::Alignment(i), w, cx)
                                        })),
                                ))
                            }),
                    ),
                );
            }
            let lyric = song.lyric.trim_start();
            body = body.child(gpui_base::SelectableText::new(
                "raw-lyrics",
                if lyric.is_empty() {
                    "尚無已保存的歌詞"
                } else {
                    lyric
                }
                .to_owned(),
            ));
        } else {
            let mut previous = None;
            let position = self.player.read(cx).position(i);
            let active = position.and_then(|pos| song.timeline.active(pos));
            let mut lyrics = v_flex().line_height(px(24.));
            for (n, words) in song.timeline.0.iter().enumerate() {
                let section = song
                    .timeline
                    .start(n)
                    .map(|start| sections.partition_point(|(time, _)| *time <= start));
                let gap = section.is_some() && previous.is_some() && section > previous;
                if section.is_some() {
                    previous = section
                }
                let mut text = String::new();
                let mut highlights = vec![];
                for word in words {
                    let start = text.len();
                    text.push_str(&word.text);
                    if let Some(pos) = position
                        && active == Some(n)
                        && pos >= word.start
                        && start < text.len()
                    {
                        highlights.push((
                            start..text.len(),
                            HighlightStyle {
                                color: Some(
                                    rgb(if pos < word.end { 0xffdf75 } else { 0x8bcfff }).into(),
                                ),
                                ..Default::default()
                            },
                        ))
                    }
                }
                lyrics = lyrics.child(
                    div()
                        .id(("line", n))
                        .when(gap, |e| e.mt_4())
                        .child(
                            gpui_base::SelectableText::new(("lyrics", n), text)
                                .document_order(n as u64)
                                .highlights(highlights),
                        )
                        .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                            if e.click_count() == 2 {
                                s.player.update(cx, |p, cx| p.jump(i, n, w, cx))
                            }
                        })),
                );
            }
            body = body.child(lyrics);
        }
        if song.local() {
            body = body
                .child(
                    h_flex()
                        .gap_2()
                        .child(div().text_lg().child("Note"))
                        .child(Clipboard::new("note").value(song.note.clone()))
                        .child(material::control(
                            Button::new("edit-note").label("編輯筆記").on_click(
                                cx.listener(move |s, _, w, cx| s.edit(Some(i), true, None, w, cx)),
                            ),
                        )),
                )
                .child(
                    TextView::markdown("note-view", song.note.clone())
                        .selectable(true)
                        .scrollable(false)
                        .image_source(|_| {
                            ImageSource::from(std::sync::Arc::new(RenderImage::new([
                                image::Frame::new(image::RgbaImage::new(1, 1)),
                            ])))
                        })
                        .on_link_click(|_, _, _, _| {}),
                );
        }
        body
    }
}
