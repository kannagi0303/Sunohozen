//! The selected song stays the parent throughout an add operation.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    Add,
    Edit,
    Detach,
}

struct Version {
    index: usize,
    language: bool,
    label: Entity<InputState>,
}

pub(super) struct Change {
    source: usize,
    action: Action,
    search: Entity<InputState>,
    pending: Vec<Version>,
}

impl Desktop {
    pub(in crate::desktop) fn open_family(
        &mut self,
        f: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        let Ok(d) = &self.data else { return };
        let uid = d.lib.songs[d.lib.families[f][0].0].uid.clone();
        let mut b = Browser::new(w, cx);
        b.reveal = Some(uid.into());
        self.tools.browser = Some(b);
        self.panel(Panel::Versions, cx);
    }

    pub(in crate::desktop::tools) fn cancel_members(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(b) = self.tools.browser.as_mut() else {
            return false;
        };
        let Some(c) = b.draft.take() else {
            return false;
        };
        if let Ok(d) = &self.data {
            b.reveal = Some(d.lib.songs[c.source].uid.clone().into());
        }
        cx.notify();
        true
    }

    pub(super) fn start_change(
        &mut self,
        i: usize,
        action: Action,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(b) = self.tools.browser.as_mut() else {
            return;
        };
        let search = cx.new(|cx| InputState::new(w, cx));
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        b.draft = Some(Change {
            source: i,
            action,
            search,
            pending: vec![],
        });
        if action == Action::Edit {
            self.toggle_member(i, w, cx);
        }
        cx.notify();
    }

    fn toggle_member(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(change) = self.tools.browser.as_mut().and_then(|b| b.draft.as_mut()) else {
            return;
        };
        if let Some(n) = change.pending.iter().position(|v| v.index == i) {
            change.pending.remove(n);
        } else {
            let Ok(d) = &self.data else { return };
            let member = d
                .lib
                .groups
                .iter()
                .flat_map(|g| &g.members)
                .find(|m| m.uid == d.lib.songs[i].uid);
            let label = cx.new(|cx| {
                InputState::new(w, cx)
                    .default_value(member.map(|m| m.label.clone()).unwrap_or_default())
            });
            cx.observe(&label, |_, _, cx| cx.notify()).detach();
            change.pending.push(Version {
                index: i,
                language: member.is_none_or(|m| m.kind == "language"),
                label,
            });
        }
        cx.notify();
    }

    fn confirm_members(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let (Ok(d), Some(b)) = (&self.data, &mut self.tools.browser) else {
            return;
        };
        if b.source.as_ptr() != Rc::as_ptr(d) {
            return;
        }
        let Some(change) = &b.draft else { return };
        let uid = d.lib.songs[change.source].uid.clone();
        let action = change.action;
        let pending: Vec<_> = change
            .pending
            .iter()
            .map(|v| (v.index, v.language, v.label.read(cx).value().to_string()))
            .collect();
        self.reload(w, cx, move |root, lib| {
            let op = match action {
                Action::Add => family::Change::Add {
                    parent: &uid,
                    members: pending
                        .into_iter()
                        .map(|(i, language, label)| (lib.songs[i].uid.as_str(), language, label))
                        .collect(),
                },
                Action::Edit => {
                    let Some((_, language, label)) = pending.into_iter().next() else {
                        return Err("InvalidOperation".into());
                    };
                    family::Change::Edit {
                        uid: &uid,
                        language,
                        label,
                    }
                }
                Action::Detach => family::Change::Detach(&uid),
            };
            family::save(root, lib, op)?;
            Ok((Some(uid), Some("FamilySaved".into())))
        });
    }
    pub(in crate::desktop::tools) fn finish_members(
        &mut self,
        uid: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(b) = &mut self.tools.browser {
            b.draft = None;
            b.reveal = uid.map(Into::into);
            b.search = cx.new(|cx| InputState::new(w, cx));
            cx.observe(&b.search, |_, _, cx| cx.notify()).detach();
        }
    }
    fn version_fields(&self, v: &Version, cx: &Context<Self>) -> Div {
        let t = lang(cx, "Families.Change");
        let index = v.index;
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .children([true, false].map(|language| {
                        material::control(
                            Button::new((if language { "language" } else { "style" }, index))
                                .small()
                                .when(language == v.language, |btn| btn.primary())
                                .selected(language == v.language)
                                .label(t.text(if language { "Language" } else { "Style" }))
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    if let Some(entry) = s
                                        .tools
                                        .browser
                                        .as_mut()
                                        .and_then(|b| b.draft.as_mut())
                                        .and_then(|c| {
                                            c.pending.iter_mut().find(|v| v.index == index)
                                        })
                                    {
                                        entry.language = language;
                                        cx.notify();
                                    }
                                })),
                        )
                    })),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(t.text("Version name"))
                    .child(Input::new(&v.label)),
            )
    }

    pub(super) fn relationship(
        &self,
        d: &Collection,
        change: &Change,
        cx: &Context<Self>,
    ) -> AnyElement {
        let t = lang(cx, "Families.Change");
        let b = self.tools.browser.as_ref().unwrap();
        let source = change.source;
        let current = &d.lib.songs[source];
        let rows = &b.rows;
        let root = &rows[current.uid.as_str()];
        let card = |i: usize, side: f32| {
            let song = &d.lib.songs[i];
            h_flex()
                .gap_2()
                .min_w_0()
                .child(
                    div()
                        .flex_none()
                        .size(px(side))
                        .child(d.art(song, px(side))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(song.display_name().to_owned()),
                )
        };
        let add = change.action == Action::Add;
        let mut header = v_flex()
            .gap_2()
            .px_4()
            .pt_4()
            .flex_none()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t.text(match change.action {
                        Action::Add => "Add members",
                        Action::Edit => "Edit version",
                        Action::Detach => "Remove from family",
                    })),
            )
            .child(card(source, 48.));
        let mut list = v_flex().gap_2().px_4().py_2().flex_none();
        let mut total = 0;
        if add {
            header = header.child(
                h_flex()
                    .gap_2()
                    .child(t.text("Search"))
                    .child(Input::new(&change.search).cleanable(true)),
            );
            let query = change.search.read(cx).value().trim().to_lowercase();
            let mut choices = [Vec::new(), Vec::new()];
            for (f, members) in d.lib.families.iter().enumerate() {
                if f == root.family {
                    continue;
                }
                let Some(&(i, _)) = members.first() else {
                    continue;
                };
                let song = &d.lib.songs[i];
                if !song.local() || change.pending.iter().any(|v| v.index == i) {
                    continue;
                }
                let name = song.display_name().to_lowercase();
                if name.contains(&query) {
                    choices[usize::from(members.len() > 1)].push(i);
                }
            }
            let button = |i: usize, remove: bool| {
                material::control(
                    Button::new(("member", i))
                        .rounded_full()
                        .icon(if remove {
                            IconName::Minus
                        } else {
                            IconName::Plus
                        })
                        .accessibility_label(t.text(if remove { "Remove" } else { "Add" }))
                        .on_click(cx.listener(move |s, _, w, cx| s.toggle_member(i, w, cx))),
                )
            };
            let count = |i: usize| rows[d.lib.songs[i].uid.as_str()].count;
            let entry = |i: usize, remove: bool| {
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(card(i, 36.).flex_1())
                    .when(count(i) > 1, |el| {
                        el.child(
                            div()
                                .text_sm()
                                .rounded_full()
                                .bg(rgba(0xffffff16))
                                .px_2()
                                .child(count(i).to_string()),
                        )
                    })
                    .child(button(i, remove))
            };
            if !change.pending.is_empty() {
                list = list.child(div().text_color(rgb(0x99cffa)).child(t.text("Pending")));
            }
            for v in &change.pending {
                total += count(v.index);
                list = list.child(
                    v_flex()
                        .gap_2()
                        .pb_2()
                        .border_b_1()
                        .border_color(rgba(0xffffff22))
                        .child(entry(v.index, true))
                        .child(self.version_fields(v, cx)),
                );
            }
            if choices.iter().all(Vec::is_empty) && (change.pending.is_empty() || !query.is_empty())
            {
                list = list.child(t.key("NoMatches", "No available songs"));
            }
            for (mut items, section) in choices.into_iter().zip(["Unassigned", "Families"]) {
                if items.is_empty() {
                    continue;
                }
                items.sort_by_key(|&i| d.lib.songs[i].display_name() != current.display_name());
                list = list.child(div().text_color(rgb(0x99cffa)).child(t.text(section)));
                for i in items {
                    list = list.child(entry(i, false));
                }
            }
        } else {
            if let Some(parent) = root.parent {
                list = list
                    .child(t.text("Current parent"))
                    .child(card(parent, 40.));
            }
            if let Some(v) = change.pending.first() {
                list = list.child(self.version_fields(v, cx));
            } else {
                let mut branch = HashSet::from([source]);
                for &(i, _) in &d.lib.families[root.family] {
                    if rows
                        .get(d.lib.songs[i].uid.as_str())
                        .and_then(|r| r.parent)
                        .is_some_and(|p| branch.contains(&p))
                    {
                        branch.insert(i);
                    }
                }
                list = list.child(t.key(
                    "Detach",
                    "Only the link to the parent will be removed. Song files will be kept.",
                ));
                if branch.len() > 1 {
                    list = list.child(t.format(
                        "Branch",
                        "All {count} songs in this branch will stay together.",
                        &[("count", &branch.len().to_string())],
                    ));
                }
            }
        }
        let invalid = change
            .pending
            .iter()
            .any(|v| !(1..=80).contains(&v.label.read(cx).value().trim().chars().count()));
        let footer = v_flex()
            .flex_none()
            .gap_1()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(rgba(0xffffff20))
            .when(invalid, |el| {
                el.child(div().text_sm().child(t.key(
                    "LabelHint",
                    "Enter a version name of 1 to 80 characters for each song.",
                )))
            })
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .when(add, |el| {
                        el.child(t.format(
                            "Total",
                            "Songs: {count}",
                            &[("count", &total.to_string())],
                        ))
                    })
                    .child(material::control(
                        Button::new("cancel-members")
                            .label(t.text("Cancel"))
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.cancel_members(cx);
                            })),
                    ))
                    .child(material::control(
                        Button::new("confirm-members")
                            .primary()
                            .disabled(invalid || add && total == 0 || self.busy)
                            .label(t.text(if change.action == Action::Detach {
                                "Confirm removal"
                            } else {
                                "Confirm"
                            }))
                            .on_click(cx.listener(|s, _, w, cx| s.confirm_members(w, cx))),
                    )),
            );
        v_flex()
            .size_full()
            .gap_2()
            .child(header)
            .child(
                div()
                    .id(("candidates", source))
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .overflow_y_scrollbar(),
            )
            .child(footer)
            .into_any_element()
    }
}
