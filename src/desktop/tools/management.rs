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
    pub(super) fn management(&self, d: &Collection, cx: &Context<Self>) -> Div {
        let t = &self.tools;
        let mut body = v_flex().gap_3().pb(px(120.));
        let title = |key: &str| {
            d.lib
                .songs
                .iter()
                .find(|s| s.key() == key)
                .map(|s| s.display_name().to_string())
                .unwrap_or_default()
        };
        match t.panel {
            Panel::Versions => {
                body = body
                    .child("版本管理")
                    .child("勾選本機作品可建立或重組家族。")
                    .child(self.selection_controls(cx));
                for (f, family) in d.lib.families.iter().enumerate() {
                    if family.len() > 1 {
                        body = body.child(
                            h_flex()
                                .gap_3()
                                .child(format!(
                                    "{}　{} 個版本",
                                    d.lib.songs[family[0].0].display_name(),
                                    family.len()
                                ))
                                .child(material::control(
                                    Button::new(("edit-family", f))
                                        .rounded(px(17.))
                                        .label("編輯家族")
                                        .on_click(cx.listener(move |s, _, w, cx| {
                                            s.begin_family(Some(f), w, cx)
                                        })),
                                ))
                                .child(material::control(
                                    Button::new(("select-all", f))
                                        .rounded(px(17.))
                                        .label("選取家族")
                                        .on_click(
                                            cx.listener(move |s, _, _, cx| s.toggle_family(f, cx)),
                                        ),
                                )),
                        );
                    }
                    for (i, label) in family {
                        let i = *i;
                        let song = &d.lib.songs[i];
                        if song.local() {
                            body = body.child(
                                Checkbox::new(("member", i))
                                    .label(format!(
                                        "{}　{}　{}",
                                        song.display_name(),
                                        label,
                                        song.date()
                                    ))
                                    .checked(t.selected.contains(&song.key()))
                                    .on_click(
                                        cx.listener(move |s, _, _, cx| s.toggle_selection(i, cx)),
                                    ),
                            );
                        }
                    }
                }
            }
            Panel::Selected => {
                body = body.child(self.selection_controls(cx));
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
            Panel::Family => {
                let editor = &t.family;
                body = body.child("編輯作品家族");
                for (i, entry) in editor.entries.iter().enumerate() {
                    let mut row = h_flex()
                        .gap_2()
                        .child(div().w(px(200.)).truncate().child(title(&entry.key)))
                        .child(material::control(
                            Button::new(("root", i))
                                .selected(i == editor.root())
                                .label(if i == editor.root() {
                                    "根作品"
                                } else {
                                    "設為根作品"
                                })
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    s.tools.family.reroot(i);
                                    s.tools.review_family = false;
                                    cx.notify()
                                })),
                        ));
                    if i != editor.root() {
                        let choices = editor
                            .entries
                            .iter()
                            .enumerate()
                            .filter(|(n, _)| *n != i)
                            .map(|(n, e)| (n, title(&e.key)))
                            .collect::<Vec<_>>();
                        let view = cx.weak_entity();
                        row = row
                            .child(material::control(
                                Button::new(("parent", i))
                                    .child(div().w(px(165.)).truncate().child(format!(
                                        "上層　{}",
                                        title(&editor.entries[entry.parent].key)
                                    )))
                                    .dropdown_menu(move |mut menu, _, _| {
                                        for (n, label) in choices.clone() {
                                            let view = view.clone();
                                            menu = menu.item(PopupMenuItem::new(label).on_click(
                                                move |_, _, cx| {
                                                    let _ = view.update(cx, |s, cx| {
                                                        if let Some(e) =
                                                            s.tools.family.entries.get_mut(i)
                                                        {
                                                            e.parent = n;
                                                            s.tools.review_family = false;
                                                            cx.notify()
                                                        }
                                                    });
                                                },
                                            ));
                                        }
                                        menu
                                    }),
                            ))
                            .child(material::control(
                                Button::new(("kind", i))
                                    .label(if entry.language { "語言" } else { "風格" })
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        let e = &mut s.tools.family.entries[i];
                                        e.language = !e.language;
                                        s.tools.review_family = false;
                                        cx.notify()
                                    })),
                            ))
                            .child(div().flex_1().child(Textarea::new(&t.inputs[i])));
                    }
                    body = body.child(row);
                }
                if t.review_family
                    && let Ok(tree) = editor.tree()
                {
                    for (i, depth) in tree {
                        let entry = &editor.entries[i];
                        body = body.child(format!(
                            "{}{}　{}",
                            "　".repeat(depth),
                            title(&entry.key),
                            entry.label
                        ));
                    }
                }
                body = body.child(material::control(
                    Button::new("family-save")
                        .primary()
                        .label(if t.review_family {
                            "確認保存家族"
                        } else {
                            "核對關係"
                        })
                        .on_click(cx.listener(|s, _, w, cx| {
                            for (i, e) in s.tools.family.entries.iter_mut().enumerate() {
                                let label = s.tools.inputs[i].read(cx).value().to_string();
                                if e.label != label {
                                    e.label = label;
                                    s.tools.review_family = false
                                }
                            }
                            if let Err(e) = s.tools.family.tree() {
                                s.report(Err(e), w, cx);
                                return;
                            }
                            if !s.tools.review_family {
                                s.tools.review_family = true;
                                cx.notify();
                                return;
                            }
                            let Ok(data) = &s.data else { return };
                            match s.tools.family.save(&data.root) {
                                Ok(()) => {
                                    s.tools.selected.clear();
                                    s.tools.selecting = false;
                                    let key = s.tools.family.primary.clone();
                                    s.reload(Some(key), w, cx);
                                    if let Page::Song(f, _) = s.page {
                                        s.page = Page::Family(f)
                                    }
                                    s.report(Ok("已保存家族".into()), w, cx)
                                }
                                Err(e) => s.report(Err(e), w, cx),
                            }
                        })),
                ));
            }
            Panel::Export => {
                body = body.child(format!(
                    "輸出 {} 首作品　{}",
                    t.selected.len(),
                    if t.plan.site { "網站" } else { "Markdown" }
                ));
                for (i, name) in publish::OPTIONS
                    .into_iter()
                    .enumerate()
                    .filter(|(i, _)| t.plan.allowed(*i))
                {
                    body = body.child(
                        Checkbox::new(("export", i))
                            .checked(t.plan.options[i])
                            .label(name)
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.tools.plan.toggle(i);
                                cx.notify()
                            })),
                    );
                }
                body=body.child("請核對作品、公開欄位與輸出位置。音訊可能含原始標籤，輸出至公開目錄可能立即公開。")
                    .child(Checkbox::new("confirm-export").checked(t.plan.confirm).label("已確認作品及欄位").on_click(cx.listener(|s,v:&bool,_,cx|{s.tools.plan.confirm=*v;cx.notify()})))
                    .when(t.plan.confirm,|el|el.child(material::control(Button::new("build").primary().rounded(px(17.)).label("選擇位置並輸出").loading(self.busy).on_click(cx.listener(|s,_,w,cx|s.export(w,cx))))));
            }
            _ => (),
        }
        body
    }
    fn selection_controls(&self, cx: &Context<Self>) -> Div {
        h_flex()
            .gap_2()
            .child(format!("已選 {} 首", self.tools.selected.len()))
            .child(material::control(
                Button::new("group")
                    .label("編輯家族")
                    .on_click(cx.listener(|s, _, w, cx| s.begin_family(None, w, cx))),
            ))
            .children(
                ["另存 Markdown", "佈署網站"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, label)| {
                        Button::new(label)
                            .label(label)
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.tools.plan = publish::Plan::new(i == 1);
                                s.panel(Panel::Export, cx)
                            }))
                    }),
            )
            .child(material::control(
                Button::new("clear")
                    .label("清除選取")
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
            self.report(Err("請重新選取本機作品".into()), w, cx);
            return;
        }
        let Some(dir) = rfd::FileDialog::new()
            .set_title("選擇輸出位置")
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
