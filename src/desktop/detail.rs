use super::remote::Job;
use super::*;
use gpui_component::{Icon, Selectable, clipboard::Clipboard, text::TextView};

impl Desktop {
    fn toggle_section(&self, key: &'static str, label: &'static str, cx: &Context<Self>) -> Div {
        material::control(
            Button::new(key)
                .h(px(32.))
                .rounded(px(16.))
                .label(lang(cx, "Song.Lyrics").text(label))
                .selected(self.tools.flags.contains(key))
                .on_click(cx.listener(move |s, _, _, cx| {
                    if !s.tools.flags.insert(key) {
                        s.tools.flags.remove(key);
                    }
                    cx.notify()
                })),
        )
    }
    fn status(&self, cx: &App, d: &Collection, i: usize) -> Div {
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
                .map_or("無資料", |v| {
                    if v.trim().is_empty() {
                        "無資料"
                    } else {
                        "未備份"
                    }
                })
        };
        let compare = self.comparisons.get(song.id());
        // A cached cloud comparison cannot prove local availability.
        let state = |present: bool, remote: Option<&'static str>| {
            if !present {
                "未備份"
            } else {
                remote.unwrap_or("已備份")
            }
        };
        let cover = state(
            song.cloud_cover
                .as_ref()
                .is_some_and(|name| song.dir.join("covers").join(name).is_file()),
            compare.map(|c| c.cover),
        );
        let timing = state(
            !song.timeline.0.is_empty() && song.dir.join("source/alignment.json").is_file(),
            compare.map(|c| c.lyrics),
        );
        glass()
            .min_w(px(250.))
            .px_2()
            .h(px(60.))
            .flex_none()
            .flex()
            .justify_center()
            .items_center()
            .child(
                h_flex().children(
                    [
                        ("Cover", cover),
                        ("Caption", caption),
                        ("Lyrics", yes(song.local() && !song.lyric.trim().is_empty())),
                        ("Timing", timing),
                        (
                            "Audio",
                            yes(song.audio.as_ref().is_some_and(|p| p.is_file())),
                        ),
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
                            .min_w(px(49.))
                            .gap_1()
                            .text_sm()
                            .child(lang(cx, "Song.BackupStatus").text(label))
                            .child(
                                h_flex()
                                    .h(px(18.))
                                    .justify_center()
                                    .when(state == "無資料", |el| el.child("—"))
                                    .when(state != "無資料", |el| {
                                        el.child(Icon::new(icon).text_color(rgb(color)).small())
                                    }),
                            )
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
        let words = lang(cx, "Song.Overview");
        let side = px(((f32::from(width) - 56.) * 0.20).clamp(192., 226.));
        let song = &d.lib.songs[i];
        let text = song.detail_text(&d.items);
        let details = crate::backup::insights::combined(song, &d.items);
        let sections = crate::backup::insights::sections(&details);
        let date = song
            .date()
            .parse::<jiff::Timestamp>()
            .map(|stamp| {
                stamp
                    .to_zoned(jiff::tz::TimeZone::system())
                    .strftime(&words.key("Date", "%Y-%m-%d %H:%M"))
                    .to_string()
            })
            .unwrap_or_else(|_| song.date().replace('T', " ").chars().take(16).collect());
        let actions = lang(cx, "Song.Toolbar");
        let changed = d.states[i] == crate::catalog::Status::Changed
            || self.comparisons.get(song.id()).is_some_and(|c| {
                [c.cover, c.lyrics]
                    .iter()
                    .any(|v| matches!(*v, "可更新" | "待備份"))
            });
        let transfer = self.transfer.as_ref().filter(|(id, _)| id == song.id());
        let title = h_flex()
            .gap_2()
            .flex_wrap()
            .child(
                div()
                    .min_w_0()
                    .text_size(px(21.))
                    .font_weight(FontWeight::BOLD)
                    .child(gpui_base::SelectableText::new(
                        "song-name",
                        song.display_name().to_owned(),
                    )),
            )
            .when_some(
                d.visibility[i].map(|public| {
                    if public {
                        (IconName::Globe, "Public")
                    } else {
                        (IconName::Lock, "Private")
                    }
                }),
                |row, (icon, label)| {
                    row.child(
                        h_flex()
                            .gap_1()
                            .text_sm()
                            .text_color(rgb(0xa9bfd4))
                            .child(Icon::new(icon).small())
                            .child(gpui_base::SelectableText::new(
                                "visibility",
                                lang(cx, "Song.Information.Library").text(label),
                            )),
                    )
                },
            );
        let playback_icon = if self.player.read(cx).playing(i) {
            IconName::Pause
        } else {
            IconName::Play
        };
        let update_icon = if song.local() {
            IconName::RefreshCw
        } else {
            IconName::CloudDownload
        };
        let overview = glass().p(px(13.)).child(
            h_flex()
                .gap(px(20.))
                .items_start()
                .child(
                    div()
                        .id("artwork")
                        .relative()
                        .group("hero-cover")
                        .when(song.local() && !self.busy, |el| {
                            el.cursor_default().on_click(
                                cx.listener(move |s, _, _, cx| s.panel(Panel::Gallery(i), cx)),
                            )
                        })
                        .child(d.art(song, side))
                        .when(song.local() && !self.busy, |el| {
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
                                    .child(words.text("Manage covers"))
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
                                .flex_wrap()
                                .gap_3()
                                .child(
                                    v_flex().min_w_0().flex_1().gap_1().child(title).child(
                                        h_flex()
                                            .gap_2()
                                            .flex_wrap()
                                            .text_sm()
                                            .text_color(rgb(0xabb4be))
                                            .child(gpui_base::SelectableText::new(
                                                "song-date",
                                                date,
                                            ))
                                            .children(
                                                [
                                                    ("play_count", IconName::Play),
                                                    ("like_count", IconName::ThumbsUp),
                                                    ("comment_count", IconName::MessageCircle),
                                                ]
                                                .into_iter()
                                                .filter_map(|(key, icon)| {
                                                    details[key].as_u64().map(|v| {
                                                        h_flex()
                                                            .gap_1()
                                                            .child("·")
                                                            .child(Icon::new(icon).small())
                                                            .child(gpui_base::SelectableText::new(
                                                                key,
                                                                v.to_string(),
                                                            ))
                                                    })
                                                }),
                                            ),
                                    ),
                                )
                                .child(self.status(cx, d, i)),
                        )
                        .when(!text.caption.trim().is_empty(), |el| {
                            el.child(gpui_base::SelectableText::new(
                                "caption",
                                text.caption.to_owned(),
                            ))
                        })
                        .child(div().flex_1())
                        .child(
                            h_flex()
                                .gap_2()
                                .flex_wrap()
                                .map(|el| {
                                    if song.audio.is_some() {
                                        el.child(material::control(
                                            self.play(i, cx)
                                                .icon(playback_icon)
                                                .rounded(px(17.))
                                                .min_w(px(112.))
                                                .h(px(34.))
                                                .label(if self.player.read(cx).playing(i) {
                                                    words.text("Pause")
                                                } else {
                                                    words.text("Play")
                                                }),
                                        ))
                                    } else if song.local() && !song.id().is_empty() {
                                        el.child(material::control(
                                            Button::new("download")
                                                .icon(IconName::Download)
                                                .disabled(
                                                    self.refreshing
                                                        || self.busy
                                                        || self.waiting.is_some(),
                                                )
                                                .min_w(px(112.))
                                                .h(px(34.))
                                                .rounded(px(17.))
                                                .primary()
                                                .label(language::download_stage(
                                                    cx,
                                                    transfer.map_or("Download", |(_, stage)| stage),
                                                ))
                                                .on_click(cx.listener(move |s, _, w, cx| {
                                                    s.request(Job::Download(i, false), w, cx)
                                                })),
                                        ))
                                    } else {
                                        el
                                    }
                                })
                                .when(song.local(), |el| {
                                    el.child(material::control(
                                        Button::new("edit")
                                            .icon(IconName::Pencil)
                                            .disabled(self.busy)
                                            .min_w(px(100.))
                                            .h(px(34.))
                                            .text_size(px(15.))
                                            .rounded(px(18.))
                                            .label(actions.text("Edit"))
                                            .on_click(cx.listener(move |s, _, w, cx| {
                                                s.edit(Some(i), false, None, w, cx)
                                            })),
                                    ))
                                })
                                .when(
                                    !song.id().is_empty()
                                        && d.states[i] != crate::catalog::Status::Local,
                                    |el| {
                                        el.child(material::control(
                                            Button::new("backup")
                                                .icon(update_icon)
                                                .disabled(
                                                    self.refreshing
                                                        || self.waiting.is_some()
                                                        || self.busy,
                                                )
                                                .min_w(px(92.))
                                                .h(px(34.))
                                                .text_size(px(15.))
                                                .rounded(px(18.))
                                                .when(!song.local() || changed, |b| b.primary())
                                                .label(actions.text(if song.local() {
                                                    "Update"
                                                } else {
                                                    "Back up"
                                                }))
                                                .loading(self.busy && self.checking.is_none())
                                                .on_click(cx.listener(move |s, _, w, cx| {
                                                    if let Ok(d) = &s.data
                                                        && !d.lib.songs[i].local()
                                                        && crate::local_edit::candidates(
                                                            &d.lib,
                                                            &d.lib.songs[i],
                                                        )
                                                        .next()
                                                        .is_some()
                                                    {
                                                        s.panel(Panel::Match(i), cx)
                                                    } else {
                                                        s.request(remote::Job::Backup(i), w, cx)
                                                    }
                                                })),
                                        ))
                                    },
                                )
                                .when_some(uuid::Uuid::parse_str(song.id()).ok(), |el, id| {
                                    el.child(material::control(
                                        Button::new("open-suno-page")
                                            .icon(IconName::ExternalLink)
                                            .min_w(px(100.))
                                            .h(px(34.))
                                            .text_size(px(15.))
                                            .rounded(px(18.))
                                            .label(actions.text("Open in Suno"))
                                            .on_click(move |_, _, cx| {
                                                cx.open_url(&format!("https://suno.com/song/{id}"));
                                            }),
                                    ))
                                }),
                        ),
                ),
        );
        let mut body = v_flex().min_w_0().flex_1().gap_3();
        let synced = !song.timeline.0.is_empty();
        let raw = self.tools.flags.contains("raw") || !synced;
        let mut copy_text = String::new();
        let toolbar = h_flex()
            .gap(px(9.))
            .flex_wrap()
            .id("lyrics-tools")
            .anchor_scroll(Some(self.lyrics_anchor.clone()))
            .child(
                div()
                    .min_w(px(52.))
                    .text_size(px(20.))
                    .child(lang(cx, "Song.Lyrics").text("Lyrics")),
            )
            .child(div().flex_1().text_sm().text_color(rgb(0xa6a6a6)).when(
                !raw && song.audio.is_some(),
                |el| {
                    el.child(
                        lang(cx, "Song.Lyrics")
                            .key("LyricsHint", "Drag to select · Double-click to seek"),
                    )
                },
            ))
            .when(synced, |el| {
                el.child(self.toggle_section(
                    "raw",
                    if raw {
                        "Synced lyrics"
                    } else {
                        "Original lyrics"
                    },
                    cx,
                ))
            });
        let lyrics_content = if raw {
            let lyric = song.lyric.trim_start();
            copy_text.push_str(&song.lyric);
            div().child(gpui_base::SelectableText::new(
                "raw-lyrics",
                if lyric.is_empty() {
                    lang(cx, "Song.Lyrics").key("NoLyrics", "No saved lyrics")
                } else {
                    lyric.to_owned()
                },
            ))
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
                if n > 0 {
                    copy_text.push('\n');
                    if gap {
                        copy_text.push('\n');
                    }
                }
                copy_text.push_str(&text);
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
            lyrics
        };
        body = body
            .child(toolbar.when(!copy_text.is_empty(), |row| {
                row.child(
                    Clipboard::new(if raw { "copy-original" } else { "copy-synced" })
                        .value(copy_text),
                )
            }))
            .child(lyrics_content);
        let style = song.style.trim();
        let excludes = song
            .negative_style
            .split([',', '，', '\n'])
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(|v| format!("-{}", v.trim_start_matches('-')))
            .collect::<Vec<_>>()
            .join(", ");
        let combined = [style, excludes.as_str()]
            .into_iter()
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        if !combined.is_empty() {
            body = body
                .child(
                    h_flex()
                        .gap_2()
                        .child(div().text_lg().child(lang(cx, "Song.Style").text("Style")))
                        .child(Clipboard::new("styles").value(combined.clone()))
                        .when(!style.is_empty() && !excludes.is_empty(), |row| {
                            row.child(
                                Button::new("copy-style-menu")
                                    .small()
                                    .icon(IconName::ChevronDown)
                                    .dropdown_menu({
                                        let positive = style.to_owned();
                                        let negative = song.negative_style.clone();
                                        move |menu, _, cx| {
                                            menu.item(
                                                PopupMenuItem::new(
                                                    lang(cx, "Song.Style").text("Style"),
                                                )
                                                .on_click({
                                                    let value = positive.clone();
                                                    move |_, _, cx| {
                                                        cx.write_to_clipboard(
                                                            ClipboardItem::new_string(
                                                                value.clone(),
                                                            ),
                                                        )
                                                    }
                                                }),
                                            )
                                            .item(
                                                PopupMenuItem::new(
                                                    lang(cx, "Song.Style").text("Exclude styles"),
                                                )
                                                .on_click({
                                                    let value = negative.clone();
                                                    move |_, _, cx| {
                                                        cx.write_to_clipboard(
                                                            ClipboardItem::new_string(
                                                                value.clone(),
                                                            ),
                                                        )
                                                    }
                                                }),
                                            )
                                        }
                                    }),
                            )
                        }),
                )
                .child(gpui_base::SelectableText::new("style-text", combined));
        }
        if !text.prompt.trim().is_empty() {
            body = body
                .child(
                    h_flex()
                        .h(px(30.))
                        .gap(px(9.))
                        .child(
                            div()
                                .text_size(px(20.))
                                .child(lang(cx, "Song.Style").text("Generation prompt")),
                        )
                        .child(Clipboard::new("prompt").value(text.prompt.to_owned())),
                )
                .child(gpui_base::SelectableText::new(
                    "prompt-text",
                    text.prompt.to_owned(),
                ));
        }
        if song.local() {
            body = body
                .child(
                    h_flex()
                        .gap_2()
                        .when(!song.note.trim().is_empty(), |el| {
                            el.child(div().text_lg().child(lang(cx, "Song.Note").text("Note")))
                                .child(Clipboard::new("note").value(song.note.clone()))
                        })
                        .child(material::control(
                            Button::new("edit-note")
                                .disabled(self.busy)
                                .label(lang(cx, "Song.Note").text("Edit note"))
                                .on_click(cx.listener(move |s, _, w, cx| {
                                    s.edit(Some(i), true, None, w, cx)
                                })),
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
        let wide = width >= px(940.);
        let columns = div()
            .flex()
            .items_start()
            .gap_4()
            .when(!wide, |el| el.flex_col())
            .child(body.when(!wide, |el| el.w_full().flex_none()))
            .when(!song.id().is_empty(), |el| {
                el.child(
                    super::information::information(cx, d, i, &details)
                        .when(wide, |v| v.w(px((f32::from(width) * 0.39).min(550.))))
                        .when(!wide, |v| v.w_full()),
                )
            });
        v_flex().gap_4().child(overview).child(columns)
    }
}
