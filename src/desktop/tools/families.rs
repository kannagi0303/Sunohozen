//! Local relationships drive navigation. Suno source links are preview-only.
mod members;
use super::*;
use gpui_component::{
    Icon,
    input::{Input, InputState},
    list::ListItem,
    resizable::{h_resizable, resizable_panel},
    tree::{TreeItem, TreeState, tree},
};
use members::{Action, Change};
use std::rc::Weak;

struct Row {
    index: usize,
    family: usize,
    parent: Option<usize>,
    role: String,
    count: usize,
}

#[derive(Default)]
struct Outline {
    rows: HashMap<SharedString, Row>,
    items: Vec<TreeItem>,
    first: Option<SharedString>,
}

impl Outline {
    fn build(lib: &Library, query: &str, reveal: Option<&SharedString>, cx: &App) -> Self {
        let t = lang(cx, "Families.Tree");
        let mut result = Self::default();
        let mut singles = Vec::new();
        let mut groups = Vec::new();
        let mut links = HashMap::new();
        for group in &lib.groups {
            for member in &group.members {
                links
                    .entry(member.uid.as_str())
                    .or_insert((group.primary_uid.as_str(), member));
            }
        }
        for (family, members) in lib.families.iter().enumerate() {
            let local: Vec<_> = members
                .iter()
                .map(|(i, _)| *i)
                .filter(|&i| lib.songs[i].local())
                .collect();
            let Some(&root) = local.first() else { continue };
            let count = local.len();
            let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
            let mut seen = HashMap::new();
            let mut matches = query.is_empty();
            // The library has already validated and ordered these members. Only
            // attach to an earlier member of this family, never to remote IDs.
            for &index in &local {
                let song = &lib.songs[index];
                let mut role = String::new();
                let mut parent = None;
                if index != root {
                    let mut p = root;
                    if let Some(&(uid, m)) = links.get(song.uid.as_str()) {
                        p = seen.get(uid).copied().unwrap_or(root);
                        let kind = t.text(if m.kind == "language" {
                            "Language"
                        } else {
                            "Style"
                        });
                        role = if m.label.trim().is_empty() {
                            kind
                        } else {
                            format!("{kind}  ·  {}", m.label)
                        };
                    }
                    parent = Some(p);
                    children.entry(p).or_default().push(index);
                }
                seen.insert(song.uid.as_str(), index);
                if !query.is_empty()
                    && (song.display_name().to_lowercase().contains(query)
                        || role.to_lowercase().contains(query))
                {
                    matches = true;
                    result.first.get_or_insert_with(|| song.uid.clone().into());
                }
                result.rows.insert(
                    song.uid.clone().into(),
                    Row {
                        index,
                        family,
                        parent,
                        role,
                        count,
                    },
                );
            }
            if !matches {
                continue;
            }
            // Search retains the full matching branch so its context is visible.
            let expand_branch =
                reveal.is_some_and(|uid| local.iter().any(|&i| lib.songs[i].uid == uid.as_ref()));
            let mut built = HashMap::new();
            for &i in local.iter().rev() {
                let s = &lib.songs[i];
                let node = TreeItem::new(s.uid.clone(), s.display_name().to_owned())
                    .children(
                        children
                            .remove(&i)
                            .unwrap_or_default()
                            .into_iter()
                            .filter_map(|child| built.remove(&child)),
                    )
                    .expanded(
                        !query.is_empty()
                            || expand_branch
                            || (reveal.is_none() && groups.is_empty() && i == root),
                    );
                built.insert(i, node);
            }
            if let Some(item) = built.remove(&root) {
                if count == 1 {
                    singles.push(item)
                } else {
                    groups.push(item)
                }
            }
        }
        let expand = groups.is_empty()
            || !query.is_empty()
            || reveal.is_some_and(|id| singles.iter().any(|x| x.id == *id));

        if result.first.is_none() {
            result.first = groups.first().or(singles.first()).map(|i| i.id.clone());
        }
        for (id, name, items, open) in [
            ("singles", "Unassigned", singles, expand),
            ("groups", "Families", groups, true),
        ] {
            if !items.is_empty() {
                result.items.push(
                    TreeItem::new(id, format!("{}    {}", t.text(name), items.len()))
                        .children(items)
                        .expanded(open),
                );
            }
        }
        result
    }
}

pub(in crate::desktop) struct Browser {
    tree: Entity<TreeState>,
    search: Entity<InputState>,
    query: String,

    source: Weak<Collection>,
    rows: Rc<HashMap<SharedString, Row>>,
    language: [String; 4],
    draft: Option<Change>,

    pub(super) reveal: Option<SharedString>,
}
impl Browser {
    fn new(window: &mut Window, cx: &mut Context<Desktop>) -> Self {
        let tree = cx.new(|cx| TreeState::new(cx));
        let search = cx.new(|cx| InputState::new(window, cx));
        cx.observe(&tree, |_, _, cx| cx.notify()).detach();
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        Self {
            tree,
            search,
            query: String::new(),

            source: Weak::new(),
            rows: Default::default(),
            language: Default::default(),
            draft: None,
            reveal: None,
        }
    }
    fn update(&mut self, d: &Rc<Collection>, cx: &mut App) {
        let query = self.search.read(cx).value().trim().to_lowercase();
        let language = ["Language", "Style", "Unassigned", "Families"]
            .map(|k| lang(cx, "Families.Tree").text(k));
        if self.source.as_ptr() == Rc::as_ptr(d)
            && query == self.query
            && language == self.language
            && self.reveal.is_none()
        {
            return;
        }
        let active = self
            .tree
            .read(cx)
            .selected_item()
            .map(|item| item.id.clone());
        let outline = Outline::build(&d.lib, &query, self.reveal.as_ref().or(active.as_ref()), cx);

        let searching = query != self.query && !query.is_empty();
        self.query = query;
        self.language = language;
        if self.source.as_ptr() != Rc::as_ptr(d) {
            self.draft = None;
        }
        self.source = Rc::downgrade(d);
        self.rows = Rc::new(outline.rows);
        let selected = self.reveal.take().or_else(|| {
            if searching {
                outline.first.clone()
            } else {
                self.tree.read(cx).selected_item().map(|i| i.id.clone())
            }
        });
        self.tree.update(cx, |tree, cx| {
            tree.set_items(outline.items, cx);
            let ix = selected
                .filter(|id| self.rows.contains_key(id))
                .and_then(|id| {
                    tree.reveal_item(&id, ScrollStrategy::Top, cx);
                    tree.index_of(&id)
                })
                .or_else(|| outline.first.and_then(|id| tree.index_of(&id)));
            tree.set_selected_index(ix, cx);
            if let Some(i) = ix {
                tree.scroll_to_item(i, ScrollStrategy::Top);
            }
        });
    }
}

impl Desktop {
    pub(in crate::desktop) fn family_browser(
        &mut self,
        d: Rc<Collection>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let browser = self
            .tools
            .browser
            .get_or_insert_with(|| Browser::new(window, cx));

        browser.update(&d, cx);
        let browser = self.tools.browser.as_ref().unwrap();
        let draft = browser.draft.as_ref();
        let search = browser.search.clone();
        let state = browser.tree.clone();
        let rows = browser.rows.clone();
        let selected = state.read(cx).selected_item().map(|item| item.id.clone());
        let preview = selected.as_ref().and_then(|id| rows.get(id));
        let draft_panel = draft.map(|draft| self.relationship(&d, draft, cx));

        let right = glass().size_full().child(if let Some(panel) = draft_panel {
            panel
        } else {
            match preview {
                Some(row) => self.family_preview(&d, row, cx),
                None => div()
                    .p_4()
                    .child(
                        lang(cx, "Families.Preview")
                            .key("ChooseSong", "Select a song to preview it."),
                    )
                    .into_any_element(),
            }
        });
        let pick = state.clone();
        let empty = state.read(cx).entry(0).is_none();
        let left = glass().size_full().pt_2().pb_1().child(
            v_flex()
                .size_full()
                .gap_2()
                .child(
                    h_flex()
                        .gap_2()
                        .px_4()
                        .child(Icon::new(IconName::Search))
                        .child(lang(cx, "Families.Tree").text("Search"))
                        .child(Input::new(&search).cleanable(true)),
                )
                .when(empty, |el| {
                    el.child(div().p_3().child(
                        lang(cx, "Families.Tree").key("NoMatches", "No matching local songs"),
                    ))
                })
                .child(div().flex_1().min_h_0().child(tree(
                    &state,
                    move |ix, entry, active, _, _| {
                        let item = entry.item();
                        let state = pick.clone();
                        // Tree handles disclosure and keyboard navigation. Stop only the row's
                        // selection click so it cannot also toggle a folder.
                        let select = move |_: &ClickEvent, w: &mut Window, cx: &mut App| {
                            cx.stop_propagation();
                            state.update(cx, |tree, cx| {
                                tree.focus(w, cx);
                                tree.set_selected_index(Some(ix), cx);
                            });
                        };
                        let mut line =
                            h_flex()
                                .w_full()
                                .min_w_0()
                                .h(px(56.))
                                .pl_2()
                                .when(active, |el| {
                                    el.relative()
                                        .glass(Glass::Control)
                                        .bg(rgba(0x438ee438))
                                        .text_color(rgb(0x9fd5ff))
                                });
                        let depth = entry.depth().saturating_sub(1);
                        if depth > 0 {
                            let mut guides = h_flex()
                                .id(("guides", ix))
                                .h_full()
                                .flex_none()
                                .on_click(select.clone());
                            for n in 0..depth {
                                let last = n + 1 == depth;
                                let tint = if last {
                                    rgba(0x96cfff99)
                                } else {
                                    rgba(0x96cfff40)
                                };
                                guides = guides.child(
                                    h_flex().w(px(34.)).h_full().pl(px(12.)).child(
                                        h_flex()
                                            .flex_1()
                                            .h_full()
                                            .border_l_1()
                                            .border_color(tint)
                                            .when(last, |el| {
                                                el.child(div().w_full().h(px(1.)).bg(tint))
                                            }),
                                    ),
                                );
                            }
                            line = line.child(guides);
                        }
                        if entry.is_folder() {
                            let disclosure = pick.clone();
                            line = line.child(
                                h_flex()
                                    .id(("disclosure", ix))
                                    .on_click(move |_, _, cx| {
                                        // Let Tree toggle the branch, then keep the preview if its row remains visible.
                                        let tree = disclosure.clone();
                                        let previous = tree
                                            .read(cx)
                                            .selected_item()
                                            .map(|item| item.id.clone());
                                        cx.defer(move |cx| {
                                            tree.update(cx, |tree, cx| {
                                                if let Some(index) =
                                                    previous.and_then(|id| tree.index_of(&id))
                                                {
                                                    tree.set_selected_index(Some(index), cx);
                                                }
                                            })
                                        });
                                    })
                                    .w(px(24.))
                                    .h_full()
                                    .justify_center()
                                    .flex_none()
                                    .child(
                                        Icon::new(if entry.is_expanded() {
                                            IconName::ChevronDown
                                        } else {
                                            IconName::ChevronRight
                                        })
                                        .small(),
                                    ),
                            );
                        }
                        let mut content = h_flex()
                            .id(("select", ix))
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .gap_2()
                            .pr(px(24.))
                            .on_click(select)
                            .pl(px(if entry.is_folder() { 6. } else { 30. }));
                        if let Some(row) = rows.get(&item.id) {
                            let song = &d.lib.songs[row.index];
                            let side = if row.parent.is_none() && row.count > 1 {
                                px(46.)
                            } else {
                                px(38.)
                            };
                            content = content
                                .child(div().size(side).flex_none().child(d.art(song, side)))
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .child(div().truncate().child(item.label.clone()))
                                        .when(row.parent.is_some() && !row.role.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .truncate()
                                                    .text_xs()
                                                    .text_color(rgb(0xacbdcd))
                                                    .child(row.role.clone()),
                                            )
                                        }),
                                );
                            if row.parent.is_none() && row.count > 1 {
                                content = content.child(
                                    div()
                                        .flex_none()
                                        .text_sm()
                                        .rounded_full()
                                        .px_2()
                                        .bg(rgba(0xffffff12))
                                        .child(row.count.to_string()),
                                );
                            }
                        } else {
                            content = content.child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0xb5d9fc))
                                    .child(item.label.clone()),
                            );
                        }
                        ListItem::new(ix)
                            .p_0()
                            .h(px(56.))
                            .rounded(px(9.))
                            .child(line.child(content))
                    },
                ))),
        );
        let left = left.when(draft.is_some(), |el| {
            el.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(11.))
                    .bg(rgba(0x060a112a))
                    .occlude(),
            )
        });
        v_flex()
            .size_full()
            .pt(CONTENT_TOP + px(10.))
            .px_5()
            .gap_3()
            .pb(px(if self.player.read(cx).visible() {
                112.
            } else {
                18.
            }))
            .child(
                div().min_h_0().flex_1().child(
                    h_resizable("family-split")
                        .child(
                            resizable_panel()
                                .size((window.viewport_size().width - px(40.)) * 0.55)
                                .size_range(px(270.)..px(1800.))
                                .child(div().size_full().pr_2().child(left)),
                        )
                        .child(
                            resizable_panel()
                                .size_range(px(250.)..px(1800.))
                                .child(div().size_full().pl_2().child(right)),
                        ),
                ),
            )
            .into_any_element()
    }

    fn family_preview(&self, d: &Collection, row: &Row, cx: &Context<Self>) -> AnyElement {
        let i = row.index;

        let song = &d.lib.songs[i];
        let t = lang(cx, "Families.Preview");
        let details = crate::backup::insights::combined(song, &d.items);
        let caption = song.detail_text(&d.items).caption.to_owned();
        let playing = self.player.read(cx).playing(i);
        let mut actions = h_flex().justify_center().flex_wrap().gap_2();
        if song.audio.is_some() {
            actions = actions.child(material::control(
                Button::new("listen")
                    .primary()
                    .icon(Icon::new(if playing {
                        IconName::Pause
                    } else {
                        IconName::Play
                    }))
                    .label(t.text(if playing { "Pause" } else { "Play" }))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.player.update(cx, |p, cx| p.toggle(i, w, cx));
                        cx.notify()
                    })),
            ));
        }
        actions = actions.child(material::control(
            Button::new("add-members")
                .label(t.text("Add members"))
                .on_click(cx.listener(move |s, _, w, cx| s.start_change(i, Action::Add, w, cx))),
        ));
        if row.parent.is_some() {
            actions = actions.child(material::control(
                Button::new("detach")
                    .label(t.text("Remove from family"))
                    .on_click(
                        cx.listener(move |s, _, w, cx| s.start_change(i, Action::Detach, w, cx)),
                    ),
            ));
        }

        let mut body = v_flex()
            .flex_none()
            .gap_3()
            .p_6()
            .w_full()
            .child(h_flex().justify_center().child(d.art(song, px(164.))))
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_center()
                    .child(gpui_base::SelectableText::new(
                        "family-title",
                        song.display_name().to_owned(),
                    )),
            )
            .when(!caption.trim().is_empty(), |el| {
                el.child(div().text_center().text_color(rgb(0xb6c9dc)).child(
                    gpui_base::SelectableText::new("family-caption", caption.to_owned()),
                ))
            })
            .child(actions);
        let section = |name: &str, text: String| {
            v_flex()
                .gap_1()
                .border_t_1()
                .border_color(rgba(0xffffff1d))
                .pt_3()
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(0x99cffa))
                        .child(t.text(name)),
                )
                .child(gpui_base::SelectableText::new(
                    SharedString::from(format!("family-{name}")),
                    text,
                ))
        };
        if let Some(parent) = row.parent {
            body = body.child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(0x99cffa))
                            .child(t.text("Local relationship")),
                    )
                    .child(material::control(
                        Button::new("edit-version")
                            .label(t.text("Edit version"))
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.start_change(i, Action::Edit, w, cx)
                            })),
                    )),
            );
            body = body.child(format!(
                "{}  ›  {}",
                d.lib.songs[parent].display_name(),
                row.role
            ));
        } else if row.count == 1 {
            body = body.child(section("Local relationship", t.text("Unassigned")));
        }
        if let Some(model) = details["model"].as_str() {
            body = body.child(section("Model", model.to_owned()));
        }
        if !song.style.trim().is_empty() {
            body = body.child(section("Style", song.style.clone()));
        }
        let links =
            information::source_links(lang(cx, "Families.Sources"), d, i, &details).join("\n");
        body = body.child(section("Suno sources", links));
        if !song.lyric.trim().is_empty() {
            body = body.child(section("Lyrics", song.lyric.clone()));
        }
        div()
            .id(("family-preview", i))
            .size_full()
            .child(body)
            .overflow_y_scrollbar()
            .into_any_element()
    }
}
