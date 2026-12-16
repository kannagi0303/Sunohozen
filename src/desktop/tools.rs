mod management;
use super::*;
use crate::{
    family, gallery,
    local_edit::{Draft, FIELDS},
    publish,
};
use gpui_component::{
    Selectable, WindowExt,
    checkbox::Checkbox,
    input::{Textarea, TextareaState},
    notification::Notification,
    scroll::ScrollableElement,
};
use std::collections::HashSet;

#[derive(Default, Clone, Copy, PartialEq)]
pub(super) enum Panel {
    #[default]
    Closed,
    Welcome,
    Edit,
    Gallery(usize),
    Match(usize),
    Unlock(usize),
    Compare(usize),
    Versions,
    Selected,
    Family,
    Export,
    Settings,
    Disconnect,
}
#[derive(Default)]
pub(super) struct Tools {
    pub panel: Panel,
    pub filter: usize,
    pub selected: HashSet<String>,
    pub selecting: bool,
    pub flags: HashSet<&'static str>,
    pub columns: u8,
    pub(super) preview: usize,
    pub(super) cloud_covers: bool,
    pub(super) inputs: Vec<Entity<TextareaState>>,
    pub(super) draft: Draft,
    pub(super) family: family::Editor,
    pub(super) plan: publish::Plan,
    pub(super) review_family: bool,
}
impl Desktop {
    pub(super) fn panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.tools.panel = panel;
        self.tools.preview = 0;
        if let Panel::Gallery(i) = panel
            && let Ok(d) = &self.data
        {
            let song = &d.lib.songs[i];
            let pictures = gallery::list(song);
            let selected = song.cover_path();
            self.tools.cloud_covers = selected
                .as_ref()
                .or(pictures.first())
                .is_some_and(|p| gallery::from_suno(song, p));
            self.tools.preview = pictures
                .iter()
                .position(|p| Some(p) == selected.as_ref())
                .unwrap_or(0);
        }
        self.tools.review_family = false;
        cx.notify();
    }
    pub(super) fn report(
        &self,
        message: Result<String, String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        w.push_notification(
            match message {
                Ok(m) => Notification::info(m),
                Err(e) => Notification::error(e),
            },
            cx,
        );
    }
    pub(super) fn reload(&mut self, key: Option<String>, w: &mut Window, cx: &mut Context<Self>) {
        let Ok(old) = &self.data else { return };
        match Collection::from_items(
            &old.root,
            old.items.clone(),
            old.summary.clone(),
            old.complete,
        ) {
            Ok(data) => {
                self.replace(data, cx);
                self.tools.panel = Panel::Closed;
                if let Some(key) = key
                    && let Ok(data) = &self.data
                {
                    self.page = data.page_for(&key).unwrap_or(Page::Shelf);
                }
                cx.notify()
            }
            Err(e) => self.report(Err(e), w, cx),
        }
    }
    pub(super) fn edit(
        &mut self,
        index: Option<usize>,
        note: bool,
        link: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        let Ok(data) = &self.data else { return };
        let mut draft = index
            .map(|i| Draft::start(&data.lib.songs[i], note))
            .unwrap_or_default();
        if let Some(id) = link {
            draft.values[2] = id;
            draft.review = true;
        }
        self.open_draft(draft, w, cx)
    }
    fn open_draft(&mut self, draft: Draft, w: &mut Window, cx: &mut Context<Self>) {
        self.tools.inputs = draft
            .values
            .iter()
            .enumerate()
            .map(|(i, v)| {
                cx.new(|cx| {
                    TextareaState::new(w, cx)
                        .auto_grow(if i >= 6 { 6 } else { 1 }, if i < 3 { 1 } else { 16 })
                        .default_value(v.clone())
                })
            })
            .collect();
        self.tools.draft = draft;
        self.panel(Panel::Edit, cx)
    }
    pub(super) fn begin_family(
        &mut self,
        f: Option<usize>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        let Ok(data) = &self.data else { return };
        if let Some(f) = f {
            self.tools.selected = data.lib.families[f]
                .iter()
                .map(|(i, _)| data.lib.songs[*i].key())
                .collect();
        }
        match family::Editor::new(&data.lib, &self.tools.selected) {
            Ok(editor) => {
                self.tools.inputs = editor
                    .entries
                    .iter()
                    .map(|e| {
                        cx.new(|cx| {
                            TextareaState::new(w, cx)
                                .auto_grow(1, 2)
                                .default_value(e.label.clone())
                        })
                    })
                    .collect();
                self.tools.family = editor;
                self.panel(Panel::Family, cx)
            }
            Err(e) => self.report(Err(e), w, cx),
        }
    }
    pub(super) fn close_panel(&mut self, cx: &mut Context<Self>) {
        if self.tools.panel == Panel::Edit
            && !self.tools.draft.discard
            && self
                .tools
                .inputs
                .iter()
                .enumerate()
                .any(|(i, v)| v.read(cx).value().as_ref() != self.tools.draft.original[i])
        {
            self.tools.draft.discard = true;
            cx.notify();
            return;
        }
        self.panel(Panel::Closed, cx)
    }
    pub(super) fn tools_page(&self, d: &Collection, cx: &Context<Self>) -> AnyElement {
        let t = &self.tools;
        let mut body = v_flex().gap_3().pb(px(120.));
        match t.panel {
            Panel::Closed => return div().into_any_element(),
            Panel::Welcome => {
                body = body
                    .child(concat!("歡迎使用 ", env!("CARGO_BIN_NAME")))
                    .child("連結 Suno 可查看雲端清單。備份與下載由你逐首決定。")
                    .child(
                        h_flex()
                            .gap_3()
                            .child(material::control(
                                Button::new("login")
                                    .primary()
                                    .rounded(px(17.))
                                    .label("連結 Suno")
                                    .on_click(cx.listener(|s, _, w, cx| {
                                        s.panel(Panel::Closed, cx);
                                        s.request(remote::Job::Connect, w, cx)
                                    })),
                            ))
                            .child(material::control(
                                Button::new("offline")
                                    .rounded(px(17.))
                                    .label("僅使用本機")
                                    .on_click(cx.listener(|s, _, w, cx| {
                                        let Ok(d) = &s.data else { return };
                                        let mut settings = Settings::fallback(&d.root);
                                        settings.offline = true;
                                        match settings.save("skip_connection") {
                                            Ok(()) => s.reload(None, w, cx),
                                            Err(e) => s.report(Err(e), w, cx),
                                        }
                                    })),
                            )),
                    );
            }
            Panel::Edit => {
                let draft = &t.draft;
                body = body.child(if draft.review {
                    "核對變更 · 儲存後會更新本機作品"
                } else if draft.note {
                    "編輯 Note"
                } else {
                    "作品資料"
                });
                for (i, label) in FIELDS.iter().enumerate() {
                    if draft.editable(i) {
                        if draft.review {
                            if draft.values[i] != draft.original[i] {
                                body = body.child(*label).child(glass().p_3().child(format!(
                                    "原內容　{}\n新內容　{}",
                                    draft.original[i], draft.values[i]
                                )));
                            }
                        } else {
                            body = body.child(*label).child(Textarea::new(&t.inputs[i]));
                        }
                    } else if i == 2 && !draft.note {
                        body = body.child(format!("Suno ID　{}（已鎖定）", draft.original[2]))
                    }
                }
                body = body.child(
                    h_flex()
                        .gap_2()
                        .when(draft.review, |el| {
                            el.child(material::control(
                                Button::new("revise")
                                    .rounded(px(17.))
                                    .label("繼續編輯")
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        s.tools.draft.review = false;
                                        s.tools.draft.discard = false;
                                        cx.notify()
                                    })),
                            ))
                        })
                        .child(material::control(
                            Button::new("save")
                                .primary()
                                .label(if draft.review {
                                    "確認儲存"
                                } else {
                                    "核對變更"
                                })
                                .on_click(cx.listener(|s, _, w, cx| {
                                    if !s.tools.draft.review {
                                        for (i, input) in s.tools.inputs.iter().enumerate() {
                                            if s.tools.draft.editable(i) {
                                                s.tools.draft.values[i] =
                                                    input.read(cx).value().to_string();
                                            }
                                        }
                                        s.tools.draft.review = true;
                                        s.tools.draft.discard = false;
                                        cx.notify();
                                        return;
                                    }
                                    let Ok(d) = &s.data else { return };
                                    match s.tools.draft.save(&d.root) {
                                        Ok((key, msg)) => {
                                            s.reload(Some(key), w, cx);
                                            s.report(Ok(msg), w, cx)
                                        }
                                        Err(e) => s.report(Err(e), w, cx),
                                    }
                                })),
                        )),
                );
            }
            Panel::Match(i) => {
                let song = &d.lib.songs[i];
                body = body.child(format!(
                    "找到同名本機作品，請核對「{}」",
                    song.display_name()
                ));
                for (j, other) in crate::local_edit::candidates(&d.lib, song) {
                    let id = song.id().to_owned();
                    body = body.child(
                        glass().p_3().child(
                            v_flex()
                                .gap_2()
                                .child(format!(
                                    "{}　{}\n{}\n{}",
                                    other.display_name(),
                                    other.date(),
                                    other.display_caption(),
                                    other.lyric.chars().take(140).collect::<String>()
                                ))
                                .child(material::control(
                                    Button::new(("link", j))
                                        .rounded(px(17.))
                                        .label("核對連結")
                                        .on_click(cx.listener(move |s, _, w, cx| {
                                            s.edit(Some(j), false, Some(id.clone()), w, cx)
                                        })),
                                )),
                        ),
                    );
                }
                body = body.child(material::control(
                    Button::new("separate")
                        .label("另建備份")
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.panel(Panel::Closed, cx);
                            s.request(remote::Job::Backup(i), w, cx)
                        })),
                ));
            }
            Panel::Gallery(i) => {
                let song = &d.lib.songs[i];
                let pictures = gallery::list(song);
                let mut tabs = h_flex().gap_2().child("管理封面");
                for (cloud, label) in [(true, "Suno 封面"), (false, "本機封面")] {
                    let Some((first, _)) = pictures
                        .iter()
                        .enumerate()
                        .find(|(_, p)| gallery::from_suno(song, p) == cloud)
                    else {
                        continue;
                    };
                    tabs = tabs.child(material::control(
                        Button::new(label)
                            .label(label)
                            .selected(t.cloud_covers == cloud)
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.tools.cloud_covers = cloud;
                                s.tools.preview = first;
                                cx.notify();
                            })),
                    ));
                }
                body = body.child(tabs).child(
                    h_flex().gap_2().flex_wrap().children(
                        pictures
                            .iter()
                            .enumerate()
                            .filter(|(_, p)| gallery::from_suno(song, p) == t.cloud_covers)
                            .map(|(n, path)| {
                                div()
                                    .id(("cover", n))
                                    .cursor_pointer()
                                    .rounded_md()
                                    .border_2()
                                    .border_color(if n == t.preview {
                                        rgb(0x85caff)
                                    } else {
                                        rgb(0x283242)
                                    })
                                    .child(
                                        img(path.clone())
                                            .size(px(92.))
                                            .object_fit(ObjectFit::Cover),
                                    )
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        s.tools.preview = n;
                                        cx.notify()
                                    }))
                            }),
                    ),
                );
                if let Some(path) = pictures.get(t.preview) {
                    body = body
                        .child(
                            img(path.clone())
                                .w_full()
                                .h(px(380.))
                                .object_fit(ObjectFit::Contain),
                        )
                        .child(if gallery::from_suno(song, path) {
                            "Suno 封面"
                        } else {
                            "本機封面"
                        });
                }
                let mut actions = h_flex().gap_2();
                for (n, label) in ["新增封面", "設為目前封面", "開啟原圖", "開啟資料夾"]
                    .into_iter()
                    .enumerate()
                {
                    if n != 0 && pictures.is_empty() {
                        continue;
                    }
                    actions = actions.child(material::control(
                        Button::new(("cover-action", n))
                            .rounded(px(17.))
                            .label(label)
                            .on_click(cx.listener(move |s, _, w, cx| {
                                let Ok(d) = &s.data else { return };
                                let song = &d.lib.songs[i];
                                let key = song.key();
                                let files = gallery::list(song);
                                let result = if n == 0 {
                                    gallery::add(song)
                                } else if let Some(path) = files.get(s.tools.preview) {
                                    if n == 1 {
                                        gallery::select(song, path).map(|_| Some(path.clone()))
                                    } else {
                                        gallery::open_file(song, path, n == 3).map(|_| None)
                                    }
                                } else {
                                    return;
                                };
                                match result {
                                    Ok(Some(path)) => {
                                        s.reload(Some(key), w, cx);
                                        if let Page::Song(_, j) = s.page
                                            && let Ok(data) = &s.data
                                        {
                                            s.tools.panel = Panel::Gallery(j);
                                            s.tools.cloud_covers =
                                                gallery::from_suno(&data.lib.songs[j], &path);
                                            s.tools.preview = gallery::list(&data.lib.songs[j])
                                                .iter()
                                                .position(|p| p == &path)
                                                .unwrap_or(0);
                                        }
                                    }
                                    Ok(None) => (),
                                    Err(e) => s.report(Err(e), w, cx),
                                }
                            })),
                    ));
                }
                body = body.child(actions)
            }
            Panel::Unlock(i) => {
                let song = &d.lib.songs[i];
                let key = song.key();
                body = body
                    .child(format!(
                        "解鎖「{}」將扣除 1 次 Suno 下載額度。確認後下載 WAV 並無損保存為 FLAC。",
                        song.display_name()
                    ))
                    .child(material::control(
                        Button::new("confirm-credit")
                            .primary()
                            .label("確認扣除 1 次並下載")
                            .on_click(cx.listener(move |s, _, w, cx| {
                                if s.tools.panel == Panel::Unlock(i)
                                    && matches!(s.page,Page::Song(_,j) if j==i)
                                    && s.data.as_ref().is_ok_and(|d| d.lib.songs[i].key() == key)
                                {
                                    s.request(remote::Job::Download(i, true), w, cx);
                                }
                            })),
                    ));
            }
            Panel::Compare(i) => {
                let song = &d.lib.songs[i];
                body = body.child("比對更新");
                if let Some(item) = d
                    .items
                    .iter()
                    .find(|v| v.id.eq_ignore_ascii_case(song.id()))
                {
                    for (n, (label, local, remote)) in
                        item.differences(song).into_iter().enumerate()
                    {
                        body = body.child(label).child(
                            glass()
                                .p_3()
                                .child(format!("本機　{local}\n雲端　{remote}")),
                        );
                        if let Some(j) = FIELDS.iter().position(|f| *f == label) {
                            let value = remote.to_owned();
                            body = body.child(material::control(
                                Button::new(("adopt", n))
                                    .label("核對後採用雲端內容")
                                    .on_click(cx.listener(move |s, _, w, cx| {
                                        let Ok(data) = &s.data else { return };
                                        let mut draft = Draft::start(&data.lib.songs[i], false);
                                        draft.values[j] = value.clone();
                                        draft.review = true;
                                        s.open_draft(draft, w, cx)
                                    })),
                            ));
                        }
                    }
                }
                if let Some(c) = self.comparisons.get(song.id()) {
                    body = body.child(format!("封面　{}　動態歌詞　{}", c.cover, c.lyrics))
                }
                body = body.child(material::control(
                    Button::new("apply-backup")
                        .label("備份")
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.panel(Panel::Closed, cx);
                            s.request(remote::Job::Backup(i), w, cx)
                        })),
                ));
            }
            Panel::Settings => {
                body = body
                    .child("書架每列作品數")
                    .child(
                        h_flex()
                            .gap_2()
                            .children([0, 3, 4, 5, 6, 7, 8].into_iter().map(|n| {
                                Button::new(("columns", n as usize))
                                    .rounded(px(17.))
                                    .selected(n == t.columns)
                                    .label(if n == 0 {
                                        "自動".into()
                                    } else {
                                        format!("{n}")
                                    })
                                    .on_click(cx.listener(move |s, _, w, cx| {
                                        let Ok(d) = &s.data else { return };
                                        let mut settings = Settings::fallback(&d.root);
                                        settings.columns = n;
                                        match settings.save("grid_columns") {
                                            Ok(()) => {
                                                s.tools.columns = n;
                                                cx.notify()
                                            }
                                            Err(e) => s.report(Err(e), w, cx),
                                        }
                                    }))
                                    .map(material::control)
                            })),
                    )
                    .child(material::control(
                        Button::new("connect-settings")
                            .label("連結或切換 Suno")
                            .on_click(cx.listener(|s, _, w, cx| {
                                s.panel(Panel::Closed, cx);
                                s.request(remote::Job::Connect, w, cx)
                            })),
                    ))
                    .children(crate::suno::PERMISSIONS.into_iter().map(|(key, label)| {
                        let missing = self
                            .session
                            .as_ref()
                            .and_then(|s| s.scopes())
                            .is_some_and(|set| !set.contains(key));
                        h_flex()
                            .gap_3()
                            .child(div().w(px(160.)).child(key))
                            .child(label)
                            .when(missing, |el| el.child("未授權"))
                    }));
            }
            Panel::Disconnect => {
                body = body
                    .child("解除本機連結？會移除本機授權，已保存的作品會保留。")
                    .child(material::control(
                        Button::new("disconnect")
                            .rounded(px(17.))
                            .label("確認解除連結")
                            .on_click(cx.listener(|s, _, w, cx| {
                                if s.busy {
                                    return;
                                }
                                match account::disconnect() {
                                    Ok(()) => {
                                        s.session = None;
                                        s.waiting = None;
                                        s.tools = Tools::default();
                                        s.page = Page::Shelf;
                                        s.previous = Page::Shelf;
                                        s.unlocks.clear();
                                        s.comparisons.clear();
                                        if let Ok(d) = &s.data
                                            && let Ok(data) = Collection::from_items(
                                                &d.root,
                                                vec![],
                                                Default::default(),
                                                false,
                                            )
                                        {
                                            s.replace(data, cx);
                                        }
                                        s.report(Ok("已解除本機連結".into()), w, cx)
                                    }
                                    Err(e) => s.report(Err(e), w, cx),
                                }
                            })),
                    ));
            }
            _ => body = self.management(d, cx),
        }
        v_flex()
            .flex_1()
            .min_h_0()
            .px_5()
            .pt_3()
            .gap_3()
            .child(
                h_flex().child(material::control(
                    Button::new("return")
                        .icon(gpui_component::Icon::new(IconName::ArrowLeft))
                        .label(if t.panel == Panel::Edit && t.draft.discard {
                            "確認放棄變更"
                        } else {
                            "返回"
                        })
                        .on_click(cx.listener(|s, _, _, cx| s.close_panel(cx))),
                )),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(body.pb(if self.player.read(cx).visible() {
                        px(112.)
                    } else {
                        px(20.)
                    }))
                    .overflow_y_scrollbar(),
            )
            .into_any_element()
    }
}
