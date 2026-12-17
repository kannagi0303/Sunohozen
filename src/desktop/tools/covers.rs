//! Stable file paths keep a preview independent of the saved cover and sort order.
use super::*;
use gpui_component::Icon;
use std::cell::Cell;

pub(super) struct Browser {
    pictures: Rc<Vec<gallery::Picture>>,
    preview: usize,
    scroll: UniformListScrollHandle,
    columns: Cell<usize>,
}

impl Desktop {
    pub(super) fn load_covers(&mut self, index: usize, cx: &mut Context<Self>) {
        let Ok(data) = &self.data else { return };
        let lib = data.lib.clone();
        let focus = self.tools.cover_focus.take();
        self.tools.cover_task = Some(cx.spawn(async move |view, cx| {
            let pictures = smol::unblock(move || gallery::pictures(&lib.songs[index])).await;
            let preview = focus
                .and_then(|p| pictures.iter().position(|item| item.path == p))
                .or_else(|| pictures.iter().position(|item| item.current))
                .unwrap_or_default();
            let _ = view.update(cx, |s, cx| {
                if s.tools.panel == Panel::Gallery(index) {
                    s.tools.covers = Some(Browser {
                        pictures: Rc::new(pictures),
                        preview,
                        scroll: UniformListScrollHandle::new(),
                        columns: Cell::new(0),
                    });
                    cx.notify();
                }
            });
        }));
    }

    fn import_covers(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.tools.panel != Panel::Gallery(index) {
            return;
        }
        let files = match gallery::pick() {
            Ok(Some(files)) => files,
            Ok(None) => return,
            Err(e) => return self.report(Err(e), w, cx),
        };
        let Ok(data) = &self.data else { return };
        let lib = data.lib.clone();
        self.busy = true;
        cx.notify();
        cx.spawn_in(w, async move |view, cx| {
            let result = smol::unblock(move || gallery::add_files(&lib.songs[index], &files)).await;
            let _ = view.update_in(cx, move |s, w, cx| {
                s.busy = false;
                match result {
                    Ok(path) => s.tools.cover_focus = path,
                    Err(e) => s.report(Err(e), w, cx),
                }
                s.panel(Panel::Gallery(index), cx);
            });
        })
        .detach();
    }

    fn cover_actions(&self, index: usize, picture: &gallery::Picture, cx: &Context<Self>) -> Div {
        let t = lang(cx, "Dialog.ManageCovers");
        let current = picture.current;
        let path = picture.path.clone();
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut actions = h_flex().gap_2().flex_wrap();
        for (n, (label, icon)) in [
            (
                if current {
                    "Current cover"
                } else {
                    "Set as cover"
                },
                IconName::Check,
            ),
            ("Open image", IconName::ExternalLink),
            ("Open folder", IconName::FolderOpen),
        ]
        .into_iter()
        .enumerate()
        {
            let file = path.clone();
            actions = actions.child(material::control(
                Button::new(("cover-action", n))
                    .small()
                    .h(px(32.))
                    .rounded(px(16.))
                    .icon(icon)
                    .label(t.text(label))
                    .when(n == 0 && !current, |b| b.primary())
                    .disabled(self.busy || (n == 0 && current))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        if s.busy || s.tools.panel != Panel::Gallery(index) {
                            return;
                        }
                        if n == 0 {
                            if current {
                                return;
                            }
                            let path = file.clone();
                            s.reload(w, cx, move |_, lib| {
                                let song = &lib.songs[index];
                                gallery::select(song, &path)?;
                                Ok((Some(song.key()), None))
                            });
                        } else if let Ok(data) = &s.data
                            && let Err(e) =
                                gallery::open_file(&data.lib.songs[index], &file, n == 2)
                        {
                            s.report(Err(e), w, cx);
                        }
                    })),
            ));
        }
        v_flex()
            .flex_none()
            .gap_2()
            .pt_2()
            .border_t_1()
            .border_color(rgba(0xffffff21))
            .child(div().truncate().text_sm().child(name))
            .when(!picture.info.is_empty(), |el| {
                el.child(div().text_sm().text_color(rgb(0xa9bfd4)).child(
                    gpui_base::SelectableText::new("cover-info", picture.info.clone()),
                ))
            })
            .child(actions)
    }

    pub(in crate::desktop) fn cover_browser(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Panel::Gallery(index) = self.tools.panel else {
            return div().into_any_element();
        };
        let t = lang(cx, "Dialog.ManageCovers");
        let layout = h_flex()
            .size_full()
            .items_start()
            .gap(px(16.))
            .px(px(20.))
            .pt(CONTENT_TOP + px(10.))
            .pb(px(if self.player.read(cx).visible() {
                112.
            } else {
                18.
            }));
        let Some(browser) = &self.tools.covers else {
            return layout
                .child(lang(cx, "LibraryHealth").text("Scanning…"))
                .into_any_element();
        };
        let pictures = browser.pictures.clone();
        let selected = browser.preview;
        let preview = browser.pictures.get(selected);
        let width = (f32::from(window.viewport_size().width) - 56.).max(1.);
        let right = (width * 0.43).max(364.).min(width * 0.55);
        let cols = (((right - 36.) / 120.).floor() as usize).clamp(2, 6);
        let side = ((right - 44. - (cols - 1) as f32 * 10.) / cols as f32)
            .floor()
            .max(40.);
        let left = glass()
            .h_full()
            .min_w_0()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .p_2()
            .overflow_hidden()
            .when_some(preview, |el, p| {
                el.child(
                    img(p.path.clone())
                        .size_full()
                        .rounded(px(8.))
                        .object_fit(ObjectFit::Contain),
                )
            });
        if browser.columns.replace(cols) != cols {
            browser
                .scroll
                .scroll_to_item(selected / cols, ScrollStrategy::Center);
        }
        let count = pictures.len();
        let view = cx.weak_entity();
        let add = t.text("Add cover");
        let busy = self.busy;
        let grid = uniform_list(
            "cover-grid",
            (count + 1).div_ceil(cols),
            move |range, _, _| {
                range
                    .map(|row| {
                        let mut line = h_flex()
                            .items_start()
                            .gap(px(10.))
                            .h(px(side + 10.))
                            .w_full();
                        for n in row * cols..((row + 1) * cols).min(count + 1) {
                            let owner = view.clone();
                            if let Some(p) = pictures.get(n) {
                                let tile = div()
                                    .id(("cover-thumb", n))
                                    .relative()
                                    .size(px(side))
                                    .flex_none()
                                    .rounded(px(10.))
                                    .overflow_hidden()
                                    .cursor_pointer()
                                    .border_2()
                                    .border_color(if n == selected {
                                        rgba(0x89ccffff)
                                    } else {
                                        rgba(0xffffff28)
                                    })
                                    .child(
                                        img(p.path.clone())
                                            .size_full()
                                            .object_fit(ObjectFit::Cover),
                                    )
                                    .child(material::layer(Glass::Card).inset_0())
                                    .hover(|s| s.bg(rgba(0xffffff15)))
                                    .when(p.official, |el| {
                                        el.child(
                                            div()
                                                .absolute()
                                                .top(px(6.))
                                                .left(px(6.))
                                                .glass(Glass::Inset)
                                                .bg(rgba(0x08111ec8))
                                                .rounded(px(11.))
                                                .px_2()
                                                .text_size(px(12.))
                                                .line_height(px(22.))
                                                .text_color(gpui::white())
                                                .child("Suno"),
                                        )
                                    })
                                    .when(p.current, |el| {
                                        el.child(
                                            h_flex()
                                                .absolute()
                                                .top(px(6.))
                                                .right(px(6.))
                                                .size(px(22.))
                                                .rounded_full()
                                                .justify_center()
                                                .bg(rgb(0x1977c3))
                                                .border_1()
                                                .border_color(rgba(0xffffffae))
                                                .text_color(gpui::white())
                                                .child(
                                                    Icon::new(IconName::Check).with_size(px(15.)),
                                                ),
                                        )
                                    })
                                    .on_click(move |_, _, cx| {
                                        let _ = owner.update(cx, |s, cx| {
                                            if !s.busy
                                                && let Some(browser) = &mut s.tools.covers
                                            {
                                                browser.preview = n;
                                                cx.notify();
                                            }
                                        });
                                    });
                                line = line.child(tile);
                            } else {
                                line = line.child(material::control(
                                    Button::new("add-cover")
                                        .size(px(side))
                                        .rounded(px(10.))
                                        .icon(Icon::new(IconName::Plus).with_size(px(26.)))
                                        .accessibility_label(add.clone())
                                        .disabled(busy)
                                        .on_click(move |_, w, cx| {
                                            let _ = owner
                                                .update(cx, |s, cx| s.import_covers(index, w, cx));
                                        }),
                                ));
                            }
                        }
                        line
                    })
                    .collect()
            },
        )
        .track_scroll(&browser.scroll)
        .size_full();
        let panel = glass()
            .w(px(right))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .p(px(14.))
            .gap_3()
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t.text("Manage covers")),
                    )
                    .child(div().text_sm().text_color(rgb(0xa9bfd4)).child(t.format(
                        "CoverCount",
                        "{count} covers",
                        &[("count", &count.to_string())],
                    ))),
            )
            .child(
                div().relative().flex_1().min_h_0().child(grid).child(
                    div()
                        .absolute()
                        .inset_0()
                        .right(-px(10.))
                        .vertical_scrollbar(&browser.scroll),
                ),
            )
            .when_some(preview, |el, p| el.child(self.cover_actions(index, p, cx)));
        layout.child(left).child(panel).into_any_element()
    }
}
