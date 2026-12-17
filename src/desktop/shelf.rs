use super::*;

use gpui_component::{Icon, scroll::ScrollableElement};

// Resolve visibility once per collection, not on every frame. As in insights::combined,
// prefer the newest observation and keep a known value if the other source omits it.
pub(super) fn song_visibility(lib: &Library, items: &[Item]) -> Vec<Option<bool>> {
    let mut remote = std::collections::HashMap::new();
    for item in items.iter().filter(|item| !item.id.is_empty()) {
        remote
            .entry(item.id.to_ascii_lowercase())
            .or_insert(&item.details);
    }
    lib.songs
        .iter()
        .map(|song| {
            let local = &song.insights;
            let cloud = remote.get(&song.id().to_ascii_lowercase()).copied();
            let value = match cloud {
                Some(v)
                    if !v["visibility"].is_null()
                        && (local["visibility"].is_null()
                            || v["observed"].as_u64().unwrap_or_default()
                                > local["observed"].as_u64().unwrap_or_default()) =>
                {
                    v
                }
                _ => local,
            };
            match value["visibility"].as_str() {
                Some("public") => Some(true),
                Some("private") => Some(false),
                _ => None,
            }
        })
        .collect()
}

const PUBLIC: usize = 3;
const PRIVATE: usize = 4;

impl Collection {
    fn visibility_icon(&self, family: usize, song: usize, collapsed: bool) -> Option<IconName> {
        let mut known = self.visibility[song];
        if collapsed {
            for &(member, _) in &self.lib.families[family] {
                if let Some(public) = self.visibility[member] {
                    if known.is_some_and(|value| value != public) {
                        return Some(IconName::GlobeLock);
                    }
                    known = Some(public);
                }
            }
        }
        known.map(|public| {
            if public {
                IconName::Globe
            } else {
                IconName::Lock
            }
        })
    }

    fn shelf_cards(&self, filter: usize) -> Vec<(usize, usize)> {
        if matches!(filter, PUBLIC | PRIVATE) {
            return self
                .songs_by_date
                .iter()
                .copied()
                .filter(|&(_, i)| self.matches_filter(i, filter))
                .collect();
        }
        self.lib
            .families
            .iter()
            .enumerate()
            .filter_map(|(f, group)| {
                group
                    .iter()
                    .find(|(i, _)| self.matches_filter(*i, filter))
                    .map(|&(i, _)| (f, i))
            })
            .collect()
    }

    fn matches_filter(&self, i: usize, filter: usize) -> bool {
        match filter {
            1 => !self.lib.songs[i].local(),
            2 => self.lib.songs[i].local(),
            PUBLIC => self.visibility[i] == Some(true),
            PRIVATE => self.visibility[i] == Some(false),
            _ => true,
        }
    }
}

// Measure the same single line the label draws, including the selection mark.
pub(super) fn clipped_title(
    value: String,
    width: Pixels,
    font_size: Pixels,
    window: &Window,
) -> impl IntoElement {
    let text: SharedString = value.replace(['\r', '\n'], " ").into();
    let run = window.text_style().to_run(text.len());
    let clipped = window
        .text_system()
        .shape_line(text.clone(), font_size, &[run], None)
        .width
        > width;
    div()
        .id("clipped-title")
        .flex_1()
        .min_w_0()
        .text_size(font_size)
        .truncate()
        .child(text.clone())
        .when(clipped, |el| {
            el.tooltip(move |w, cx| {
                gpui_component::tooltip::Tooltip::new(text.clone()).build(w, cx)
            })
        })
}
impl Desktop {
    pub(super) fn play(&self, index: usize, cx: &Context<Self>) -> Button {
        let words = lang(
            cx,
            match self.page {
                Page::Shelf => "Home.Card",
                Page::Family(_) => "Family.Card",
                _ => "Song.Overview",
            },
        );
        Button::new(("play", index))
            .primary()
            .accessibility_label(if self.player.read(cx).playing(index) {
                words.text("Pause")
            } else {
                words.text("Play local audio")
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
        let page = if self.page == Page::Shelf
            && !matches!(self.tools.filter, PUBLIC | PRIVATE)
            && data.lib.families[f].len() > 1
        {
            Page::Family(f)
        } else {
            Page::Song(f, i)
        };
        let title = song.display_name().to_owned();
        let visibility = data.visibility_icon(
            f,
            i,
            matches!(page, Page::Family(_)) && !self.tools.selecting,
        );
        let title_width = side - px(if visibility.is_some() { 46. } else { 26. });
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
                                .into_any_element(),
                            _ => div()
                                .child(if selected {
                                    format!("✓ {}", lang(cx, "Home.Card").text("Selected"))
                                } else if selecting {
                                    lang(cx, "Home.Card").text("Select")
                                } else {
                                    lang(cx, "Home.Card").text("Update")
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
                                    lang(cx, "Home.Card").text("Group")
                                } else {
                                    lang(cx, "Home.Card").format(
                                        "VersionCount",
                                        "{count} ver.",
                                        &[("count", &(count).to_string())],
                                    )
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
            if !selecting && let Some(audio) = &song.audio {
                if let Some(format) = self.tools.audio_format.differing_format(audio) {
                    badges.push(
                        Lens::Format
                            .overlay(side)
                            .text_size(px(10.))
                            .line_height(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .bg(rgba(0x08111ed0))
                            .border_1()
                            .border_color(rgba(0xffffff50))
                            .child(format.label())
                            .into_any_element(),
                    );
                }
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

        div()
            .relative()
            .rounded(px(11.))
            .border_1()
            .id(("card", i))
            .text_color(rgb(0xe6e6e6))
            .bg(rgba(0xffffff05))
            .border_color(rgba(0xffffff21))
            .cursor_default()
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
                    .gap(px(6.))
                    .when_some(visibility, |row, icon| {
                        row.child(
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .text_color(rgb(0xa9bfd4))
                                .child(Icon::new(icon).with_size(px(14.))),
                        )
                    })
                    .child(clipped_title(title, title_width, px(14.), window)),
            )
            .into_any_element()
    }
    fn grid(&self, data: &Collection, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let family = match self.page {
            Page::Family(f) => Some(f),
            _ => None,
        };
        // Cloud-only songs are standalone groups and have no local export source.
        let selecting = family.is_none() && self.tools.selecting;
        let filter = if selecting { 2 } else { self.tools.filter };
        let mut visible = if family.is_none() {
            data.shelf_cards(filter)
        } else {
            Vec::new()
        };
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
        // Preserve the first visible song when a refreshed list inserts rows above it.
        let mut offset = state.logical_scroll_top();
        if family.is_none() {
            let anchors = window.use_keyed_state("shelf-anchors", cx, |_, _| {
                (
                    std::rc::Weak::<Collection>::new(),
                    Vec::<String>::new(),
                    cols,
                )
            });
            if let Ok(current) = &self.data {
                let previous = anchors.read(cx);
                let refreshed = !previous.0.ptr_eq(&Rc::downgrade(current));
                if refreshed || state.item_count() == 0 || previous.2 != cols {
                    let keys = visible
                        .iter()
                        .map(|&(_, i)| data.lib.songs[i].key())
                        .collect::<Vec<_>>();
                    if refreshed
                        && state.item_count() > 0
                        && offset.item_ix > 0
                        && let Some(key) = previous.1.get((offset.item_ix - 1) * previous.2)
                        && let Some(n) = keys.iter().position(|k| k == key)
                    {
                        offset.item_ix = 1 + n / cols;
                        if state.item_count() == items {
                            state.scroll_to(offset);
                        }
                    }
                    anchors.update(cx, |v, _| *v = (Rc::downgrade(current), keys, cols));
                }
            }
        }
        let current = state.item_count();

        let gap = if family.is_some() { 14. } else { 10. };
        let heights: Vec<Pixels> = (0..rows)
            .map(|r| {
                let extra = if selecting {
                    visible[r * cols..((r + 1) * cols).min(count)]
                        .iter()
                        .map(|&(f, _)| data.lib.families[f].len().saturating_sub(1))
                        .max()
                        .unwrap_or(0)
                } else {
                    0
                };
                // Cover, two borders, title, optional version rows and inter-row gap.
                side + px(34. + 42. * extra as f32 + if r + 1 < rows { gap } else { 0. })
            })
            .collect();
        let geometry = window.use_keyed_state(
            ("grid-layout", usize::from(family.is_some())),
            cx,
            |_, _| (Vec::<Pixels>::new(), 0f32),
        );
        if current != items || geometry.read(cx).0 != heights || geometry.read(cx).1 != tail {
            offset.item_ix = offset.item_ix.min(items - 1);
            state.reset(items);
            if current > 0 {
                state.scroll_to(offset);
            }
            geometry.update(cx, |g, _| *g = (heights.clone(), tail));
        }

        let (motion, delta) = WheelMotion::sample(self.page, window, cx);
        if delta != px(0.) {
            state.scroll_by(delta);
        }
        let render_row = Rc::new(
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
.child(if selecting {
lang(cx,"Home.Selection").key("NoLocalSongs","Back up songs before selecting them for export.")
} else if data.lib.families.is_empty() {
                            lang(cx, "Home.Empty").key(
                                "Empty",
                                "No songs yet. Connect to Suno from your profile or check for updates in the menu.",
                            )
                        } else {
                            lang(cx, "Home.Empty").key("NoMatches", "No matching songs")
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
                            None => visible[n],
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
                                        el.cursor_default()
                                            .hover(|s| {
                                                s.bg(rgba(0xffffff22)).text_color(rgb(0x76bdff))
                                            })
                                            .on_click(cx.listener(move |s, _, _, cx| {
                                                s.toggle_selection(index, cx)
                                            }))
                                    })
                                    .child(clipped_title(
                                        if chosen { format!("✓ {name}") } else { name },
                                        side + px(2.) - window.rem_size(),
                                        px(14.),
                                        window,
                                    ))
                            }))
                            .into_any_element()
                    }))
                    .into_any_element()
            }),
        );
        // GPUI measures the header normally. Give it cheap row bounds for the entire
        // list, and only instantiate cards and their assets during visible prepaint.
        let grid = list(state.clone(), move |r, window, cx| {
            let Some(&height) = r.checked_sub(1).and_then(|i| heights.get(i)) else {
                return render_row(r, window, cx);
            };
            let render = render_row.clone();
            canvas(
                move |bounds, w, cx| {
                    let mut row = render(r, w, cx);
                    row.prepaint_as_root(
                        bounds.origin,
                        bounds.size.map(AvailableSpace::Definite),
                        w,
                        cx,
                    );
                    row
                },
                |_, mut row, w, cx| row.paint(w, cx),
            )
            .w_full()
            .h(height)
            .into_any_element()
        })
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
            Page::Song(..)
                if self.previous == Page::Shelf
                    && matches!(self.tools.filter, PUBLIC | PRIVATE) =>
            {
                Page::Shelf
            }
            Page::Song(f, _) if data.lib.families[f].len() > 1 => Page::Family(f),
            Page::Profile | Page::About => self.previous,
            _ => Page::Shelf,
        }
    }
    pub(super) fn navigation(&self, data: &Collection, cx: &Context<Self>) -> Div {
        let view = cx.weak_entity();
        let mut header = h_flex().min_w_0().gap_2().text_size(px(14.));
        let panel = self.tools.panel;
        if panel != Panel::Closed || self.page != Page::Shelf {
            let draft = &self.tools.draft;
            let caption = match panel {
                Panel::Closed => match self.page {
                    Page::Shelf => unreachable!(),
                    Page::Song(_, i) => data.lib.songs[i].display_name().to_owned(),
                    Page::Family(_) => lang(cx, "Family.Toolbar").text("Song families").to_string(),
                    Page::Profile => lang(cx, "TitleBar.Account").text("Profile").to_string(),
                    Page::About => lang(cx, "TitleBar.Menu").text("About").to_string(),
                },
                Panel::Edit if draft.note => {
                    lang(cx, "Dialog.EditNote").text("Edit note").to_string()
                }
                Panel::Edit if !draft.uid.is_empty() => {
                    lang(cx, "Song.Toolbar").text("Edit").to_string()
                }
                Panel::Edit | Panel::Match(_) => {
                    lang(cx, "Home.Toolbar").text("Add song").to_string()
                }
                Panel::Versions => lang(cx, "TitleBar.Menu").text("Song families").to_string(),
                Panel::Settings => lang(cx, "TitleBar.Menu").text("Settings").to_string(),
                Panel::Gallery(_) => lang(cx, "Dialog.ManageCovers")
                    .text("Manage covers")
                    .to_string(),
                Panel::Welcome => lang(cx, "Dialog.Welcome").text("Welcome").to_string(),
                Panel::Disconnect => lang(cx, "TitleBar.Account").text("Disconnect").to_string(),
                Panel::Unlock(_) => lang(cx, "Song.Download").text("Download").to_string(),
                Panel::Selected | Panel::Export => {
                    lang(cx, "SelectedSongs").text("Export").to_string()
                }
                Panel::Health => lang(cx, "LibraryHealth").text("Library health").to_string(),
            };
            let back = if panel == Panel::Edit && draft.discard {
                lang(
                    cx,
                    if draft.note {
                        "Dialog.EditNote"
                    } else if draft.uid.is_empty() {
                        "Dialog.AddSong"
                    } else {
                        "Dialog.EditSong"
                    },
                )
                .text("Discard changes")
            } else {
                lang(cx, "Settings").text("Back")
            };
            header = header.child(
                div().flex_none().occlude().child(
                    material::action("back", 0., 30., 30., false, cx)
                        .small()
                        .disabled(panel != Panel::Closed && (self.busy || self.reloading))
                        .child(
                            h_flex()
                                .px_3()
                                .gap_1()
                                .child(Icon::new(IconName::ArrowLeft).small())
                                .child(back),
                        )
                        .on_click(cx.listener(|s, _, _, cx| s.go_back(cx))),
                ),
            );
            if panel == Panel::Closed
                && let Page::Family(f) = self.page
            {
                return header.child(
                    material::action("family", 0., 30., 30., false, cx)
                        .small()
                        .disabled(self.busy)
                        .child(h_flex().px_3().child(caption))
                        .on_click(cx.listener(move |s, _, w, cx| s.open_family(f, w, cx))),
                );
            }
            return header.child(div().min_w_0().truncate().child(caption));
        }
        if !self.tools.selecting {
            let labels = ["All", "Online", "Backed up", "Public", "Private"]
                .map(|s| lang(cx, "Home.Filter").text(s));
            let filter = self.tools.filter;
            let newest = self.newest;
            let count = (0..data.lib.songs.len())
                .filter(|&i| data.matches_filter(i, filter))
                .count();
            let summary = lang(cx, "Home.Filter").format(
                "SongCount",
                "{filter} · {count} songs",
                &[("filter", &labels[filter]), ("count", &count.to_string())],
            );
            let sort = ["Newest", "Oldest"].map(|s| lang(cx, "Home.Sort").text(s));
            header = header.child(
                material::action("filter", 0., 30., 30., false, cx)
                    .small()
                    .child(
                        h_flex()
                            .gap_2()
                            .px_2()
                            .child(summary)
                            .child(Icon::new(IconName::ChevronDown).small()),
                    )
                    .dropdown_menu(move |mut menu, _, _| {
                        for (n, label) in labels.iter().cloned().enumerate() {
                            let v = view.clone();
                            menu =
                                menu.item(PopupMenuItem::new(label).checked(filter == n).on_click(
                                    move |_, _, cx| {
                                        let _ = v.update(cx, |s, cx| {
                                            s.tools.filter = n;
                                            s.shelf_grid.reset(0);
                                            cx.notify()
                                        });
                                    },
                                ));
                        }
                        menu = menu.separator();
                        for (n, label) in sort.iter().cloned().enumerate() {
                            let v = view.clone();
                            menu = menu.item(
                                PopupMenuItem::new(label)
                                    .checked(newest == (n == 0))
                                    .on_click(move |_, _, cx| {
                                        let _ = v.update(cx, |s, cx| {
                                            s.newest = n == 0;
                                            s.shelf_grid.reset(0);
                                            cx.notify()
                                        });
                                    }),
                            );
                        }
                        menu
                    }),
            );
        }

        header
    }
    fn header(&self, data: &Collection, _count: usize, cx: &Context<Self>) -> Div {
        let header = h_flex()
            .w_full()
            .gap_2()
            .text_size(px(14.))
            .when(self.page == Page::Shelf, |el| {
                el.when(self.tools.selecting, |el| {
                    el.child(lang(cx, "Home.Selection").text("Local songs only"))
                })
                .when(data.lib.warnings > 0, |el| {
                    el.child(div().text_xs().text_color(rgb(0xffcf78)).child(
                        lang(cx, "Home.Filter").format(
                            "Warnings",
                            "Read errors: {count}",
                            &[("count", &data.lib.warnings.to_string())],
                        ),
                    ))
                })
            })
            .child(div().flex_1());
        let header = match self.page {
            Page::Shelf => header
                .when(
                    self.tools.selecting || !self.tools.selected.is_empty(),
                    |el| {
                        el.child(material::control(
                            Button::new("selected")
                                .disabled(self.busy || self.tools.selected.is_empty())
                                .min_w(px(150.))
                                .h(px(34.))
                                .text_size(px(15.))
                                .rounded(px(18.))
                                .label(lang(cx, "Home.Selection").format(
                                    "Selected",
                                    "Selected ({count})",
                                    &[("count", &self.tools.selected.len().to_string())],
                                ))
                                .on_click(cx.listener(|s, _, _, cx| s.panel(Panel::Selected, cx))),
                        ))
                    },
                )
                .when(self.tools.selecting, |row| {
                    row.child(material::control(
                        Button::new("select")
                            .min_w(px(96.))
                            .h(px(34.))
                            .text_size(px(15.))
                            .rounded(px(18.))
                            .label(lang(cx, "Home.Selection").text("Cancel"))
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.tools.selecting = false;
                                s.shelf_grid.reset(0);
                                s.tools.selected.clear();
                                cx.notify()
                            })),
                    ))
                }),
            _ => header,
        };
        header
            .pl(px(20.))
            .pr(px(28.))
            .pt(CONTENT_TOP + px(9.))
            .when(self.tools.selecting || data.lib.warnings > 0, |el| {
                el.pb(px(10.))
            })
    }
    pub(super) fn content(
        &self,
        data: &Collection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let panel = v_flex().flex_1().min_h_0();
        let body = match self.page {
            Page::Shelf | Page::Family(_) => {
                return panel.child(self.grid(data, window, cx)).into_any_element();
            }
            Page::Song(_, i) => self.detail(data, i, window.viewport_size().width, cx),
            Page::Profile => {
                let u = data.summary.borrow();
                v_flex()
                    .gap_3()
                    .child(data.avatar(window, cx).with_size(px(72.)))
                    .child(lang(cx, "Profile.Account").key("ProfileCache", "Profile · Local cache"))
                    .child(material::control(
                        Button::new("connect")
                            .disabled(self.refreshing || self.busy)
                            .px_3()
                            .h(px(34.))
                            .text_size(px(15.))
                            .rounded(px(18.))
                            .label(
                                lang(cx, "Profile.Account")
                                    .key("ConnectAccount", "Connect or switch Suno account"),
                            )
                            .loading(self.busy)
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.request(remote::Job::Connect, w, cx)
                            })),
                    ))
                    .child(gpui_base::SelectableText::new(
                        "profile-name",
                        u.profile
                            .as_ref()
                            .map(|p| p.display_name.clone())
                            .unwrap_or_default(),
                    ))
                    .child(gpui_base::SelectableText::new(
                        "profile-usage",
                        lang(cx, "Profile.Credits").format(
                            "Usage",
                            "Credits {credits} · Downloads {downloads} · Visuals {visuals}",
                            &[
                                ("credits", &(account::count(u.credits)).to_string()),
                                ("downloads", &(account::count(u.downloads)).to_string()),
                                ("visuals", &(account::count(u.visuals)).to_string()),
                            ],
                        ),
                    ))
                    .child(gpui_base::SelectableText::new(
                        "profile-plan",
                        lang(cx, "Profile.Credits").format(
                            "Plan",
                            "Plan: {plan} · Renewal: {date}",
                            &[
                                ("plan", &(u.plan).to_string()),
                                ("date", &(u.renewal).to_string()),
                            ],
                        ),
                    ))
                    .child(
                        lang(cx, "Profile.Permissions")
                            .key("PermissionsTitle", "Requested permissions"),
                    )
                    .children(
                        crate::suno::PERMISSIONS
                            .into_iter()
                            .map(|(scope, description)| {
                                h_flex()
                                    .gap_3()
                                    .child(div().w(px(160.)).child(gpui_base::SelectableText::new(
                                        scope,
                                        scope.to_string(),
                                    )))
                                    .child(div().flex_1().child(gpui_base::SelectableText::new(
                                        SharedString::from(format!("permission-{scope}")),
                                        language::permission(
                                            lang(cx, "Profile.Permissions"),
                                            scope,
                                            description,
                                        ),
                                    )))
                                    .when(
                                        self.session
                                            .as_ref()
                                            .and_then(|s| s.scopes())
                                            .is_some_and(|set| !set.contains(scope)),
                                        |row| {
                                            row.child(
                                                lang(cx, "Settings.Permissions")
                                                    .text("Not granted"),
                                            )
                                        },
                                    )
                            }),
                    )
            }
            Page::About => brand::about(cx),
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
                                    .pt(CONTENT_TOP + px(9.))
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
