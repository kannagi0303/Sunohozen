use super::*;

use gpui_component::{Icon, clipboard::Clipboard, scroll::ScrollableElement};

pub(super) fn field(name: &'static str, text: &str) -> impl IntoElement {
    v_flex()
        .gap_1()
        .child(
            h_flex()
                .gap_2()
                .text_sm()
                .text_color(rgb(0xacc0d5))
                .child(name)
                .when(!text.is_empty(), |row| {
                    row.child(Clipboard::new(name).value(text.to_owned()))
                }),
        )
        .when(!text.is_empty(), |el| {
            el.child(gpui_base::SelectableText::new(
                SharedString::from(format!("field-{name}")),
                text.to_owned(),
            ))
        })
}

impl Desktop {
    pub(super) fn play(&self, index: usize, cx: &Context<Self>) -> Button {
        Button::new(("play", index))
            .primary()
            .tooltip(if self.player.read(cx).playing(index) {
                "暫停"
            } else {
                "播放本機音訊"
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.player.update(cx, |p, cx| p.toggle(index, window, cx));
                cx.notify();
            }))
    }
    fn card(
        &self,
        data: &Collection,
        f: usize,
        i: usize,
        side: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let song = &data.lib.songs[i];
        let page = if self.page == Page::Shelf && data.lib.families[f].len() > 1 {
            Page::Family(f)
        } else {
            Page::Song(f, i)
        };
        let title = song.display_name().to_owned();
        let duration = song
            .local_duration
            .or_else(|| {
                song.preview
                    .as_ref()
                    .map(|p| p.duration)
                    .filter(|v| *v > 0.)
            })
            .or_else(|| window.use_asset::<playback::TrackDuration>(song.audio.as_ref()?, cx)?);
        let art = data.art(song, side).card();
        use crate::catalog::Status;
        use material::Lens;
        let shelf = self.page == Page::Shelf;
        let selecting = shelf && self.tools.selecting;
        let selected = selecting && self.tools.selected.contains(&song.key());
        let changed = data.states[i] == Status::Changed
            || self
                .comparisons
                .get(song.id())
                .is_some_and(|c| c.cover == "可更新" || c.lyrics == "可更新");
        let count = data.lib.families[f].len();
        let mut cover = div().relative().size(side);
        let mut badges = Vec::new();
        if shelf {
            if selecting || changed || data.states[i] == Status::Cloud {
                let kind = if selecting || changed {
                    Lens::State
                } else {
                    Lens::Cloud
                };
                badges.push(
                    kind.overlay(side)
                        .text_color(rgb(0x76bdff))
                        .child(match kind {
                            Lens::Cloud => div()
                                .id(("cloud", i))
                                .size_full()
                                .flex()
                                .justify_center()
                                .items_center()
                                .child(Icon::new(IconName::Cloud).with_size(px(19.)))
                                .tooltip(|w, cx| {
                                    gpui_component::tooltip::Tooltip::new("僅雲端").build(w, cx)
                                })
                                .into_any_element(),
                            _ => div()
                                .child(if selected {
                                    "✓ 已選取"
                                } else if selecting {
                                    "選取"
                                } else {
                                    "可更新"
                                })
                                .into_any_element(),
                        })
                        .into_any_element(),
                );
            }
            if let Some(v) = duration.filter(|v| *v > 0.) {
                badges.push(
                    Lens::Duration
                        .overlay(side)
                        .child(playback::clock(v))
                        .into_any_element(),
                );
            }
            if count > 1 {
                badges.push(
                    Lens::Family
                        .overlay(side)
                        .child(
                            Button::new(("versions", i))
                                .h(px(23.))
                                .text_size(px(13.))
                                .ghost()
                                .compact()
                                .rounded(px(9.))
                                .w_full()
                                .label(if selecting {
                                    "整組".into()
                                } else {
                                    format!("{count} 版")
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if selecting {
                                        this.toggle_family(f, cx)
                                    } else {
                                        this.navigate(Page::Family(f), cx)
                                    }
                                })),
                        )
                        .into_any_element(),
                );
            }
            if !selecting && song.audio.is_some() {
                badges.push(
                    div()
                        .absolute()
                        .top(px(9.))
                        .right(px(9.))
                        .size(px(42.))
                        .group("play-area")
                        .child(
                            Lens::Play
                                .overlay(side)
                                .left(px(3.))
                                .top(px(3.))
                                .group_hover("play-area", |s| {
                                    s.bg(rgba(0x1f5480be)).border_color(rgb(0xaadaff))
                                }),
                        )
                        .child(
                            self.play(i, cx)
                                .icon(Icon::new(if self.player.read(cx).playing(i) {
                                    IconName::Pause
                                } else {
                                    IconName::Play
                                }))
                                .ghost()
                                .rounded(px(21.))
                                .size(px(42.)),
                        )
                        .into_any_element(),
                );
            }
        }
        cover = cover
            .child(art)
            .child(material::layer(Glass::Card).bottom(-px(32.)))
            .children(badges);
        let tooltip = title.clone();
        div()
            .relative()
            .rounded(px(11.))
            .border_1()
            .id(("card", i))
            .text_color(rgb(0xe6e6e6))
            .bg(rgba(0xffffff05))
            .border_color(rgba(0xffffff21))
            .cursor_pointer()
            .when(selected, |e| {
                e.border_color(rgb(0x76bdff))
                    .text_color(rgb(0x76bdff))
                    .bg(rgba(0xffffff0a))
            })
            .hover(|s| {
                s.bg(rgba(0xffffff0a))
                    .border_color(rgb(0x76bdff))
                    .text_color(rgb(0x76bdff))
            })
            .tooltip(move |w, cx| {
                gpui_component::tooltip::Tooltip::new(tooltip.clone()).build(w, cx)
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                if selecting {
                    this.toggle_selection(i, cx)
                } else {
                    this.navigate(page, cx)
                }
            }))
            .w(side + px(2.))
            .overflow_hidden()
            .flex_none()
            .flex()
            .flex_col()
            .child(cover)
            .child(
                h_flex()
                    .h(px(32.))
                    .px(px(13.))
                    .text_size(px(14.))
                    .child(div().flex_1().truncate().child(title)),
            )
            .into_any_element()
    }
    fn grid(&self, data: &Collection, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let family = match self.page {
            Page::Family(f) => Some(f),
            _ => None,
        };
        let mut visible: Vec<_> = data
            .lib
            .families
            .iter()
            .enumerate()
            .filter(|(_, g)| {
                g.iter().any(|(i, _)| match self.tools.filter {
                    1 => !data.lib.songs[*i].local(),
                    2 => data.lib.songs[*i].local(),
                    _ => true,
                })
            })
            .map(|(f, _)| f)
            .collect();
        if !self.newest {
            visible.reverse()
        }
        let count = family.map_or(visible.len(), |f| data.lib.families[f].len());
        let width = f32::from(window.viewport_size().width) - 48.;
        let cols = if self.tools.columns == 0 {
            ((width - 8. + 24.) / 214.).floor() as usize
        } else {
            self.tools.columns as usize
        }
        .clamp(2, 8);
        let side = px((width + 12.) / cols as f32 - 14.);
        let state = if family.is_some() {
            &self.family_grid
        } else {
            &self.shelf_grid
        };
        let rows = count.div_ceil(cols);
        // Toolbar and bottom clearance participate in the same virtual scroll as the cards.
        let tail = if self.player.read(cx).visible() {
            120.
        } else {
            28.
        };
        let items = rows.max(1) + 2;
        let current = state.item_count();
        if current != items {
            state.splice(current.min(items)..current, items.saturating_sub(current));
        }
        let (motion, delta) = WheelMotion::sample(self.page, window, cx);
        if delta != px(0.) {
            state.scroll_by(delta);
        }
        let grid = list(
            state.clone(),
            cx.processor(move |this, r: usize, window, cx| {
                let Ok(data) = &this.data else {
                    return div().into_any_element();
                };
                let row = WheelMotion::listen(div().w_full(), motion.clone(), cx);
                if r == 0 {
                    return row.child(this.header(data, count, cx)).into_any_element();
                }
                let r = r - 1;
                if r == rows.max(1) {
                    return row.h(px(tail)).into_any_element();
                }
                if count == 0 {
                    return row
                        .px(px(20.))
                        .child(if data.lib.families.is_empty() {
                            "尚無作品。請從右上角個人檔案連結 Suno，或使用選單檢查更新。"
                        } else {
                            "沒有符合條件的作品"
                        })
                        .into_any_element();
                }
                row.flex()
                    .items_start()
                    .pl(px(20.))
                    .pr(px(28.))
                    .gap(px(12.))
                    .when(r + 1 < rows, |el| {
                        el.pb(px(if family.is_some() { 14. } else { 10. }))
                    })
                    .children((r * cols..((r + 1) * cols).min(count)).map(|n| {
                        let (f, i) = match family {
                            Some(f) => (f, data.lib.families[f][n].0),
                            None => {
                                let f = visible[n];
                                (f, data.lib.families[f][0].0)
                            }
                        };
                        let card = this.card(data, f, i, side, window, cx);
                        if family.is_some() || !this.tools.selecting {
                            return card;
                        }
                        v_flex()
                            .w(side + px(2.))
                            .flex_none()
                            .gap(px(4.))
                            .child(card)
                            .children(data.lib.families[f].iter().skip(1).map(|(child, role)| {
                                let index = *child;
                                let song = &data.lib.songs[index];
                                let name = format!("{} · {}", role.trim(), song.display_name());
                                let chosen = this.tools.selected.contains(&song.key());
                                h_flex()
                                    .relative()
                                    .glass(Glass::Control)
                                    .id(("version-row", index))
                                    .h(px(38.))
                                    .px_2()
                                    .rounded(px(10.))
                                    .bg(rgba(0xffffff0f))
                                    .when(chosen, |el| {
                                        el.bg(rgba(0x2255849b)).text_color(rgb(0x76bdff))
                                    })
                                    .when(song.local(), |el| {
                                        el.cursor_pointer()
                                            .hover(|s| {
                                                s.bg(rgba(0xffffff22)).text_color(rgb(0x76bdff))
                                            })
                                            .on_click(cx.listener(move |s, _, _, cx| {
                                                s.toggle_selection(index, cx)
                                            }))
                                    })
                                    .child(div().truncate().text_sm().child(if chosen {
                                        format!("✓ {name}")
                                    } else {
                                        name.clone()
                                    }))
                                    .tooltip(move |w, cx| {
                                        gpui_component::tooltip::Tooltip::new(name.clone())
                                            .build(w, cx)
                                    })
                            }))
                            .into_any_element()
                    }))
                    .into_any_element()
            }),
        )
        .size_full();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(grid)
            .child(scrollbar_region().vertical_scrollbar(state))
            .into_any_element()
    }
    pub(super) fn back(&self, data: &Collection) -> Page {
        match self.page {
            Page::Song(f, _) if data.lib.families[f].len() > 1 => Page::Family(f),
            Page::Profile | Page::About => self.previous,
            _ => Page::Shelf,
        }
    }
    fn header(&self, data: &Collection, count: usize, cx: &Context<Self>) -> Div {
        let back = self.back(data);
        let view = cx.weak_entity();
        let mut header = h_flex().w_full().flex_wrap().gap(px(9.)).text_size(px(14.));
        if self.page != Page::Shelf {
            header = header.child(material::control(
                Button::new("back")
                    .w(px(if matches!(self.page, Page::Family(_)) {
                        140.
                    } else {
                        146.
                    }))
                    .h(px(34.))
                    .text_size(px(15.))
                    .rounded(px(18.))
                    .icon(Icon::new(IconName::ArrowLeft))
                    .label(match back {
                        Page::Family(_) => "回到作品家族",
                        Page::Shelf => "回到書架",
                        _ => "返回",
                    })
                    .on_click(cx.listener(move |s, _, _, cx| s.navigate(back, cx))),
            ));
        }
        if self.page == Page::Shelf {
            let labels = ["全部", "線上", "備份"];
            header = header
                .child(material::control(
                    Button::new("filter")
                        .w(px(96.))
                        .h(px(34.))
                        .text_size(px(15.))
                        .rounded(px(18.))
                        .child(
                            h_flex()
                                .w_full()
                                .justify_between()
                                .child(labels[self.tools.filter])
                                .child(Icon::new(IconName::ChevronDown)),
                        )
                        .dropdown_menu(move |mut menu, _, _| {
                            for (n, label) in labels.into_iter().enumerate() {
                                let v = view.clone();
                                menu = menu.item(PopupMenuItem::new(label).on_click(
                                    move |_, _, cx| {
                                        let _ = v.update(cx, |s, cx| {
                                            s.tools.filter = n;
                                            s.shelf_grid.reset(0);
                                            cx.notify()
                                        });
                                    },
                                ));
                            }
                            menu
                        }),
                ))
                .child(
                    div()
                        .w(px(62.))
                        .text_color(rgb(0xa6a6a6))
                        .child(format!("{count} 組")),
                )
                .when(data.lib.warnings > 0, |el| {
                    el.child(
                        div()
                            .text_xs()
                            .text_color(rgb(0xffcf78))
                            .child(format!("{} 項資料讀取異常", data.lib.warnings)),
                    )
                })
                .child(material::control(
                    Button::new("sort")
                        .w(px(88.))
                        .h(px(34.))
                        .text_size(px(15.))
                        .rounded(px(18.))
                        .label(if self.newest {
                            "新到舊 ↓"
                        } else {
                            "舊到新 ↑"
                        })
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.newest = !s.newest;
                            s.shelf_grid.reset(0);
                            cx.notify()
                        })),
                ));
        }
        header = header
            .child(div().flex_1())
            .when(self.waiting.is_some(), |el| {
                el.child(material::control(
                    Button::new("apply")
                        .w(px(106.))
                        .h(px(34.))
                        .text_size(px(15.))
                        .rounded(px(18.))
                        .label("套用新清單")
                        .on_click(cx.listener(|s, _, w, cx| s.apply_waiting(w, cx))),
                ))
            })
            .when(self.busy, |row| row.child("處理中…"));
        header = match self.page {
            Page::Shelf => header
                .when(
                    self.tools.selecting || !self.tools.selected.is_empty(),
                    |el| {
                        el.child(material::control(
                            Button::new("selected")
                                .w(px(150.))
                                .h(px(34.))
                                .text_size(px(15.))
                                .rounded(px(18.))
                                .label(format!("查看已選（{}）", self.tools.selected.len()))
                                .on_click(cx.listener(|s, _, _, cx| s.panel(Panel::Selected, cx))),
                        ))
                    },
                )
                .child(material::control(
                    Button::new("select")
                        .w(px(if self.tools.selecting { 96. } else { 94. }))
                        .h(px(34.))
                        .text_size(px(15.))
                        .rounded(px(18.))
                        .label(if self.tools.selecting {
                            "取消選取"
                        } else {
                            "選取作品"
                        })
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.tools.selecting = !s.tools.selecting;
                            s.shelf_grid.reset(0);
                            if !s.tools.selecting {
                                s.tools.selected.clear()
                            }
                            cx.notify()
                        })),
                ))
                .when(!self.tools.selecting, |row| {
                    row.child(material::control(
                        Button::new("versions")
                            .w(px(94.))
                            .h(px(34.))
                            .text_size(px(15.))
                            .rounded(px(18.))
                            .label("版本管理")
                            .on_click(cx.listener(|s, _, _, cx| s.panel(Panel::Versions, cx))),
                    ))
                    .child(material::control(
                        Button::new("new")
                            .w(px(100.))
                            .h(px(34.))
                            .text_size(px(15.))
                            .rounded(px(18.))
                            .primary()
                            .label("新增歌曲")
                            .on_click(cx.listener(|s, _, w, cx| s.edit(None, false, None, w, cx))),
                    ))
                }),
            Page::Family(f) => header.child(material::control(
                Button::new("family")
                    .w(px(110.))
                    .h(px(34.))
                    .text_size(px(15.))
                    .rounded(px(18.))
                    .label("編輯家族")
                    .on_click(cx.listener(move |s, _, w, cx| s.begin_family(Some(f), w, cx))),
            )),
            Page::Song(_, i) => {
                let song = &data.lib.songs[i];
                header
                    .when(song.local(), |el| {
                        el.child(material::control(
                            Button::new("edit")
                                .w(px(100.))
                                .h(px(34.))
                                .text_size(px(15.))
                                .rounded(px(18.))
                                .label("編輯資料")
                                .on_click(cx.listener(move |s, _, w, cx| {
                                    s.edit(Some(i), false, None, w, cx)
                                })),
                        ))
                    })
                    .when(song.local() && !song.id().is_empty(), |el| {
                        el.child(material::control(
                            Button::new("compare")
                                .w(px(90.))
                                .h(px(34.))
                                .text_size(px(15.))
                                .rounded(px(18.))
                                .label("比對更新")
                                .on_click(cx.listener(move |s, _, w, cx| {
                                    s.request(remote::Job::Compare(i), w, cx)
                                })),
                        ))
                    })
                    .when(
                        !song.id().is_empty() && data.states[i] != crate::catalog::Status::Local,
                        |el| {
                            el.child(material::control(
                                Button::new("backup")
                                    .w(px(92.))
                                    .h(px(34.))
                                    .text_size(px(15.))
                                    .rounded(px(18.))
                                    .primary()
                                    .label("備份")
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
            }
            _ => header,
        };
        header
            .pl(px(20.))
            .pr(px(28.))
            .pt(CONTENT_TOP + px(15.))
            .pb(px(if self.page == Page::Shelf { 10. } else { 14. }))
    }
    pub(super) fn content(
        &self,
        data: &Collection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let panel = v_flex().flex_1().min_h_0();
        let body =
            match self.page {
                Page::Shelf | Page::Family(_) => {
                    return panel.child(self.grid(data, window, cx)).into_any_element();
                }
                Page::Song(_, i) => self.detail(data, i, window.viewport_size().width, cx),
                Page::Profile => {
                    let u = &data.summary;
                    v_flex()
                        .gap_3()
                        .child(data.avatar(window, cx).with_size(px(72.)))
                        .child("個人檔案 · 本機快取")
                        .child(material::control(
                            Button::new("connect")
                                .w(px(100.))
                                .h(px(34.))
                                .text_size(px(15.))
                                .rounded(px(18.))
                                .label("連結或切換 Suno")
                                .loading(self.busy)
                                .on_click(cx.listener(|this, _, w, cx| {
                                    this.request(remote::Job::Connect, w, cx)
                                })),
                        ))
                        .child(
                            u.profile
                                .as_ref()
                                .map(|p| p.display_name.clone())
                                .unwrap_or_default(),
                        )
                        .child(format!(
                            "生成 {}　下載 {}　視覺 {}",
                            account::count(u.credits),
                            account::count(u.downloads),
                            account::count(u.visuals)
                        ))
                        .child(format!("方案　{}　續訂日　{}", u.plan, u.renewal))
                        .child("連結時請求的權限")
                        .children(crate::suno::PERMISSIONS.into_iter().map(
                            |(scope, description)| {
                                h_flex()
                                    .gap_3()
                                    .child(div().w(px(160.)).child(scope))
                                    .child(description)
                            },
                        ))
                }
                Page::About => brand::about(),
            };
        let (motion, delta) = WheelMotion::sample(self.page, window, cx);
        if delta != px(0.) {
            let scroll = &self.detail_scroll;
            let mut offset = scroll.offset();
            offset.y = (offset.y - delta).clamp(-scroll.max_offset().y, px(0.));
            scroll.set_offset(offset);
        }
        panel
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(
                        div()
                            .id("page-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.detail_scroll)
                            .child(
                                WheelMotion::listen(v_flex().min_h_full().w_full(), motion, cx)
                                    .child(self.header(data, 0, cx))
                                    .child(body.pl(px(20.)).pr(px(28.)).pb(
                                        if self.player.read(cx).visible() {
                                            px(120.)
                                        } else {
                                            px(20.)
                                        },
                                    )),
                            ),
                    )
                    .child(scrollbar_region().vertical_scrollbar(&self.detail_scroll)),
            )
            .into_any_element()
    }
}

// The viewport runs under the title, but the scrollbar must remain draggable.
fn scrollbar_region() -> Div {
    div()
        .absolute()
        .top(TITLE_HEIGHT)
        .left_0()
        .right_0()
        .bottom_0()
}

#[derive(Default)]
struct WheelMotion {
    transition: gpui_base::motion::TransitionState<f32>,
    target: f32,
    applied: f32,
}

impl WheelMotion {
    fn sample(
        page: Page,
        window: &mut Window,
        cx: &mut Context<Desktop>,
    ) -> (Entity<Self>, Pixels) {
        let key = match page {
            Page::Shelf => ("shelf-wheel", 0),
            Page::Family(f) => ("family-wheel", f),
            Page::Song(_, i) => ("song-wheel", i),
            Page::Profile => ("profile-wheel", 0),
            Page::About => ("about-wheel", 0),
        };
        let motion = window.use_keyed_state(key, cx, |_, _| Self::default());
        let m = motion.read(cx);
        let (target, applied, transition) = (m.target, m.applied, m.transition.clone());
        let value = transition
            .sample(
                target,
                gpui_base::motion::Transition::new(std::time::Duration::from_millis(155))
                    .ease(|v| 1. - (1. - v).powi(3)),
                window,
                cx,
            )
            .value;
        if value != applied {
            motion.update(cx, |m, _| m.applied = value);
        }
        (motion, px(value - applied))
    }
    // Listen inside the scrollable, before its default bubble handler.
    // Windows already includes the system lines-per-notch preference.
    fn listen(content: Div, motion: Entity<Self>, cx: &Context<Desktop>) -> Div {
        content.on_scroll(cx.listener(move |_, ev: &ScrollEvent, _, cx| {
            if let ScrollDelta::Lines(d) = ev.delta
                && d.y != 0.
            {
                cx.stop_propagation();
                motion.update(cx, |m, _| {
                    if (m.target - m.applied) * d.y > 0. {
                        m.target = m.applied;
                    }
                    m.target -= d.y * 40.;
                });
                cx.notify();
            }
        }))
    }
}
