use super::*;

impl Desktop {
    pub(in crate::desktop) fn toggle_selection(&mut self, index: usize, cx: &mut Context<Self>) {
        let Ok(d) = &self.data else { return };
        let song = &d.lib.songs[index];
        if !song.local() {
            return;
        }
        let key = song.key();
        if !self.tools.selected.insert(key.clone()) {
            self.tools.selected.remove(&key);
        }
        cx.notify();
    }
    pub(in crate::desktop) fn toggle_family(&mut self, f: usize, cx: &mut Context<Self>) {
        let Ok(data) = &self.data else { return };
        let mut keys = data.lib.families[f]
            .iter()
            .map(|(i, _)| &data.lib.songs[*i])
            .filter(|song| song.local())
            .map(|song| song.key());
        let clear = keys.clone().all(|k| self.tools.selected.contains(&k));
        for k in keys.by_ref() {
            if clear {
                self.tools.selected.remove(&k);
            } else {
                self.tools.selected.insert(k);
            }
        }
        cx.notify();
    }
    pub(super) fn management(
        &self,
        d: &Collection,
        words: localeyaml::Scope<'_>,
        cx: &Context<Self>,
    ) -> Div {
        let t = &self.tools;
        let mut body = v_flex().gap_3().pb(px(120.));

        match t.panel {
            Panel::Selected => {
                body = body.child(self.selection_controls(words, cx));
                for (i, song) in d
                    .lib
                    .songs
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| t.selected.contains(&s.key()))
                {
                    body = body.child(
                        Checkbox::new(("selected", i))
                            .checked(true)
                            .label(format!("{}　{}", song.display_name(), song.date()))
                            .on_click(cx.listener(move |s, _, _, cx| s.toggle_selection(i, cx))),
                    );
                }
            }

            Panel::Export => {
                body = body.child(
                    words.format(
                        "Export",
                        "Export {count} songs · {format}",
                        &[
                            ("count", &t.selected.len().to_string()),
                            (
                                "format",
                                &(if t.plan.site {
                                    words.text("Website")
                                } else {
                                    "Markdown".into()
                                })
                                .to_string(),
                            ),
                        ],
                    ),
                );

                for (i, name) in publish::OPTIONS
                    .into_iter()
                    .enumerate()
                    .filter(|(i, _)| t.plan.allowed(*i))
                {
                    body = body.child(
                        Checkbox::new(("export", i))
                            .checked(t.plan.options[i])
                            .label(lang(cx, "Dialog.Export.Fields").text(language::source(name)))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.tools.plan.toggle(i);
                                cx.notify()
                            })),
                    );
                }
                body=body.child(words.key("PublishWarning","Check the songs, public fields and destination. Audio may contain original tags. Files in public folders may be visible immediately."))
                    .child(Checkbox::new("confirm-export").checked(t.plan.confirm).label(words.key("ConfirmFields", "I checked the songs and fields")).on_click(cx.listener(|s,v:&bool,_,cx|{s.tools.plan.confirm = *v;cx.notify()})))
                    .when(t.plan.confirm,|el|el.child(material::control(Button::new("build").primary().rounded(px(17.)).label(words.key("ChooseDestination", "Choose folder and export")).loading(self.busy).on_click(cx.listener(|s,_,w,cx|s.export(w,cx))))));
            }
            _ => (),
        }
        body
    }
    fn selection_controls(&self, words: localeyaml::Scope<'_>, cx: &Context<Self>) -> Div {
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(words.format(
                "Selected",
                "Selected: {count}",
                &[("count", &(self.tools.selected.len()).to_string())],
            ))
            .child({
                let view = cx.weak_entity();
                let labels = ["Save Markdown", "Publish site"].map(|k| words.text(k));
                material::control(
                    Button::new("export-menu")
                        .disabled(self.tools.selected.is_empty())
                        .label(words.text("Export"))
                        .icon(IconName::ChevronDown)
                        .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                            for (i, label) in labels.iter().enumerate() {
                                let view = view.clone();
                                menu = menu.item(PopupMenuItem::new(label.clone()).on_click(
                                    move |_, _, cx| {
                                        let _ = view.update(cx, |s, cx| {
                                            s.tools.plan = publish::Plan::new(i == 1);
                                            s.panel(Panel::Export, cx)
                                        });
                                    },
                                ));
                            }
                            menu
                        }),
                )
            })
            .child(material::control(
                Button::new("clear")
                    .disabled(self.tools.selected.is_empty())
                    .label(words.text("Clear selection"))
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.tools.selected.clear();
                        cx.notify()
                    })),
            ))
    }
    fn export(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || !self.tools.plan.confirm {
            return;
        }
        let Ok(data) = &self.data else { return };
        let ids: HashSet<_> = data
            .lib
            .songs
            .iter()
            .filter(|s| s.local() && self.tools.selected.contains(&s.key()))
            .map(|s| s.uid.clone())
            .collect();
        if ids.is_empty() || ids.len() != self.tools.selected.len() {
            self.report(Err("ReselectSongs".into()), w, cx);
            return;
        }
        let Some(dir) = rfd::FileDialog::new()
            .set_title(lang(cx, "Dialog.Export").key("OutputFolder", "Choose output folder"))
            .pick_folder()
        else {
            return;
        };
        let root = data.root.clone();
        let plan = self.tools.plan.clone();
        self.tools.plan.confirm = false;
        self.busy = true;
        cx.notify();
        cx.spawn_in(w, async move |view, cx| {
            let result = smol::unblock(move || plan.build(&root, &ids, &dir)).await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.busy = false;
                s.report(result, w, cx);
                cx.notify()
            });
        })
        .detach();
    }
}
