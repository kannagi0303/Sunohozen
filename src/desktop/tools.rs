use crate::{audio_check, settings::AudioFormat};
mod covers;
mod families;
mod health;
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

    Versions,
    Selected,

    Export,
    Health,
    Settings,
    Disconnect,
}
#[derive(Default)]
pub(super) struct Tools {
    pub panel: Panel,
    pub(super) health: Option<Result<health::Report, ()>>,
    pub(super) scan: Option<Task<()>>,
    pub(super) audio_progress: Option<(usize, usize)>,
    pub filter: usize,
    pub selected: HashSet<String>,
    pub selecting: bool,
    pub flags: HashSet<&'static str>,
    pub columns: u8,
    pub audio_format: AudioFormat,
    covers: Option<covers::Browser>,
    cover_task: Option<Task<()>>,
    cover_focus: Option<std::path::PathBuf>,
    pub(super) inputs: Vec<Entity<TextareaState>>,
    pub(super) draft: Draft,

    pub(super) plan: publish::Plan,

    pub(super) browser: Option<families::Browser>,
}
impl Desktop {
    pub(super) fn panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        if panel == Panel::Closed {
            self.tools.browser = None;
            self.tools.scan = None;
            self.tools.audio_progress = None;
            self.tools.health = None;
        }

        self.tools.panel = panel;
        self.tools.cover_task = None;
        self.tools.covers = None;
        if let Panel::Gallery(i) = panel {
            self.load_covers(i, cx);
        } else {
            self.tools.cover_focus = None;
        }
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
                Ok(m) => Notification::info(language::notice(cx, &m)),
                Err(e) => Notification::error(language::notice(cx, &e)),
            },
            cx,
        );
    }
    // Keep the old snapshot playable. Only immutable data crosses the worker boundary.
    pub(super) fn reload(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
        save: impl FnOnce(&Path, &Library) -> Result<(Option<String>, Option<String>), String>
        + Send
        + 'static,
    ) {
        if self.busy {
            return;
        }
        let Ok(old) = &self.data else { return };
        let (root, lib, items, summary, complete) = (
            old.root.clone(),
            old.lib.clone(),
            old.items.clone(),
            old.summary.borrow().clone(),
            old.complete,
        );
        let panel = self.tools.panel;
        self.busy = true;
        self.reloading = true;
        cx.notify();
        cx.spawn_in(w, async move |view, cx| {
            let result = smol::unblock(move || {
                let outcome = save(&root, &lib)?;
                drop(lib);
                Ok::<_, String>((
                    outcome,
                    Collection::from_items(&root, items, summary, complete),
                ))
            })
            .await;
            let _ = view.update_in(cx, move |s, w, cx| {
                s.busy = false;
                s.reloading = false;
                cx.notify();
                match result {
                    Err(e) => s.report(Err(e), w, cx),
                    Ok((_, Err(_))) => {
                        s.panel(Panel::Closed, cx);
                        s.report(Err("SavedReloadFailed".into()), w, cx)
                    }
                    Ok(((key, msg), Ok(data))) => {
                        let target = key.as_deref().and_then(|k| data.page_for(k));
                        s.replace(data, cx);
                        match panel {
                            Panel::Versions => s.finish_members(key, w, cx),
                            Panel::Gallery(_) => {
                                if let Some(Page::Song(f, i)) = target {
                                    s.page = Page::Song(f, i);
                                    s.panel(Panel::Gallery(i), cx)
                                } else {
                                    s.panel(Panel::Closed, cx)
                                }
                            }
                            _ => {
                                s.panel(Panel::Closed, cx);
                                if let Some(page) = target {
                                    s.page = page
                                }
                            }
                        }
                        if let Some(msg) = msg {
                            s.report(Ok(msg), w, cx)
                        }
                    }
                }
            });
        })
        .detach();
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

    // Menu navigation must never act as a second click on "Discard changes".
    pub(super) fn leave_for_menu(&mut self, cx: &mut Context<Self>) -> bool {
        if self.busy || self.reloading || self.data.is_err() {
            return false;
        }
        if self.tools.panel == Panel::Closed {
            return true;
        }
        if self.tools.panel == Panel::Edit && self.tools.draft.discard {
            return false;
        }
        self.close_panel(cx);
        self.tools.panel == Panel::Closed
    }

    pub(super) fn close_panel(&mut self, cx: &mut Context<Self>) {
        if self.reloading {
            return;
        }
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
        if self.tools.panel == Panel::Versions && self.cancel_members(cx) {
            return;
        }
        self.panel(Panel::Closed, cx)
    }
    pub(super) fn tools_page(&self, d: &Collection, cx: &Context<Self>) -> AnyElement {
        let words = lang(
            cx,
            match self.tools.panel {
                Panel::Closed => return div().into_any_element(),
                Panel::Welcome => "Dialog.Welcome",
                Panel::Edit if self.tools.draft.note => "Dialog.EditNote",
                Panel::Edit if self.tools.draft.uid.is_empty() => "Dialog.AddSong",
                Panel::Edit => "Dialog.EditSong",
                Panel::Match(_) => "Dialog.Match",
                Panel::Gallery(_) => "Dialog.ManageCovers",
                Panel::Unlock(_) => "Dialog.Download",

                Panel::Health => "LibraryHealth",
                Panel::Settings => "Settings",
                Panel::Disconnect => "Dialog.Disconnect",
                Panel::Versions => "Families.Toolbar",
                Panel::Selected => "SelectedSongs",

                Panel::Export => "Dialog.Export",
            },
        );
        let t = &self.tools;
        let mut body = v_flex().gap_3().pb(px(120.));
        match t.panel {
            Panel::Closed => return div().into_any_element(),
            Panel::Welcome => {
                body = body
                    .child(words.key("Welcome", "Welcome to Sunohozen"))
                    .child(words.key(
                        "WelcomeHint",
                        "Connect to Suno to see your cloud library. Choose which songs to back up or download.",
                    ))
                    .child(
                        h_flex()
                            .gap_3()
                            .child(material::control(
                                Button::new("login")
                                    .primary()
                                    .rounded(px(17.))
                                    .label(words.text("Connect to Suno"))
                                    .on_click(cx.listener(|s, _, w, cx| {
                                        s.panel(Panel::Closed, cx);
                                        s.request(remote::Job::Connect, w, cx)
                                    })),
                            ))
                            .child(material::control(
                                Button::new("offline")
                                    .rounded(px(17.))
                                    .label(words.text("Use offline"))
                                    .on_click(cx.listener(|s, _, w, cx| {
                                        let Ok(d) = &s.data else { return };
                                        let mut settings = Settings::fallback(&d.root);
                                        settings.offline = true;
                                        match settings.save("skip_connection") {
                                            Ok(()) => s.reload(w,cx,|_,_|Ok((None,None))),
                                            Err(e) => s.report(Err(e), w, cx),
                                        }
                                    })),
                            )),
                    );
            }
            Panel::Edit => {
                let draft = &t.draft;
                body = body.child(if draft.review {
                    words.key(
                        "ReviewHint",
                        "Review changes · Saving updates the local copy",
                    )
                } else if draft.note {
                    words.text("Edit note")
                } else {
                    words.text("Song details")
                });
                for (i, label) in FIELDS.iter().enumerate() {
                    if draft.editable(i) {
                        if draft.review {
                            if draft.values[i] != draft.original[i] {
                                body = body.child(words.text(language::source(label))).child(
                                    glass().p_3().child(words.format(
                                        "Change",
                                        "Original: {old}\nNew: {new}",
                                        &[("old", &draft.original[i]), ("new", &draft.values[i])],
                                    )),
                                );
                            }
                        } else {
                            body = body
                                .child(words.text(language::source(label)))
                                .child(Textarea::new(&t.inputs[i]));
                        }
                    } else if i == 2 && !draft.note {
                        body = body.child(words.format(
                            "Locked",
                            "Suno ID: {id} (locked)",
                            &[("id", &(draft.original[2]).to_string())],
                        ))
                    }
                }
                body = body.child(
                    h_flex()
                        .gap_2()
                        .when(draft.review, |el| {
                            el.child(material::control(
                                Button::new("revise")
                                    .rounded(px(17.))
                                    .label(words.text("Keep editing"))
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
                                    words.text("Save changes")
                                } else {
                                    words.text("Review changes")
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
                                    let draft = s.tools.draft.clone();
                                    s.reload(w, cx, move |root, _| {
                                        draft.save(root).map(|(key, msg)| (Some(key), Some(msg)))
                                    });
                                })),
                        )),
                );
            }
            Panel::Match(i) => {
                let song = &d.lib.songs[i];
                body = body.child(words.format(
                    "Match",
                    "A local song has the same title. Check “{title}”.",
                    &[("title", song.display_name())],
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
                                        .label(words.text("Check link"))
                                        .on_click(cx.listener(move |s, _, w, cx| {
                                            s.edit(Some(j), false, Some(id.clone()), w, cx)
                                        })),
                                )),
                        ),
                    );
                }
                body = body.child(material::control(
                    Button::new("separate")
                        .label(words.text("Back up separately"))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.panel(Panel::Closed, cx);
                            s.request(remote::Job::Backup(i), w, cx)
                        })),
                ));
            }
            Panel::Gallery(_) => unreachable!("cover browser has a dedicated layout"),
            Panel::Unlock(i) => {
                let song = &d.lib.songs[i];
                let key = song.key();
                let confirmation = words.format(
                    "DownloadConfirm",
                    "Unlocking “{title}” costs one Suno download credit. Save as {format}?",
                    &[
                        ("title", song.display_name()),
                        ("format", t.audio_format.label()),
                    ],
                );
                body = body.child(confirmation).child(material::control(
                    Button::new("confirm-credit")
                        .primary()
                        .label(words.key("ConfirmDownload", "Use 1 credit and download"))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            if s.tools.panel == Panel::Unlock(i)
                                && matches!(s.page, Page::Song(_, j) if j == i)
                                && s.data.as_ref().is_ok_and(|d| d.lib.songs[i].key() == key)
                            {
                                s.request(remote::Job::Download(i, true), w, cx);
                            }
                        })),
                ));
            }
            Panel::Health => body = self.health_page(body, words, cx),
            Panel::Settings => {
                let view = cx.weak_entity();
                let columns = t.columns;
                let heading = |label: String| {
                    div()
                        .mt_4()
                        .pb_2()
                        .border_b_1()
                        .border_color(rgba(0xffffff22))
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(label)
                };
                let row = |label: String| {
                    h_flex()
                        .w_full()
                        .justify_between()
                        .flex_wrap()
                        .gap_3()
                        .child(label)
                };
                body = body
                    .w_full()
                    .max_w(px(780.))
                    .mx_auto()
                    .gap_4()
                    .child(heading(lang(cx, "Settings.Layout").text("Appearance")))
                    .child(
                        row(lang(cx, "Settings.Layout").text("Songs per row")).child(
                            material::control(
                                Button::new("columns")
                                    .min_w(px(140.))
                                    .h(px(34.))
                                    .rounded(px(17.))
                                    .label(if columns == 0 {
                                        lang(cx, "Settings.Layout").text("Auto")
                                    } else {
                                        columns.to_string()
                                    })
                                    .child(IconName::ChevronDown)
                                    .dropdown_menu(move |mut menu, _, cx| {
                                        for n in [0, 3, 4, 5, 6, 7, 8] {
                                            let v = view.clone();
                                            let label = if n == 0 {
                                                lang(cx, "Settings.Layout").text("Auto")
                                            } else {
                                                format!("{n}")
                                            };
                                            menu = menu.item(
                                                PopupMenuItem::new(label)
                                                    .checked(n == columns)
                                                    .on_click(move |_, w, cx| {
                                                        let _ = v.update(cx, |s, cx| {
                                                            let Ok(d) = &s.data else { return };
                                                            let mut settings =
                                                                Settings::fallback(&d.root);
                                                            settings.columns = n;
                                                            match settings.save("grid_columns") {
                                                                Ok(()) => {
                                                                    s.tools.columns = n;
                                                                    cx.notify()
                                                                }
                                                                Err(e) => s.report(Err(e), w, cx),
                                                            }
                                                        });
                                                    }),
                                            );
                                        }
                                        menu
                                    }),
                            ),
                        ),
                    )
                    .child(heading(lang(cx, "Settings.Audio").text("Downloads")))
                    .child(
                        row(lang(cx, "Settings.Audio").text("Default audio format")).child(
                            h_flex()
                                .gap_2()
                                .children(AudioFormat::ALL.into_iter().map(|format| {
                                    material::control(
                                        Button::new(format.label())
                                            .h(px(34.))
                                            .min_w(px(64.))
                                            .rounded(px(17.))
                                            .selected(t.audio_format == format)
                                            .label(format.label())
                                            .on_click(cx.listener(move |s, _, w, cx| {
                                                let Ok(data) = &s.data else { return };
                                                let mut settings = Settings::fallback(&data.root);
                                                settings.audio_format = format;
                                                match settings.save("audio_format") {
                                                    Ok(()) => {
                                                        s.tools.audio_format = format;
                                                        cx.notify();
                                                    }
                                                    Err(e) => s.report(Err(e), w, cx),
                                                }
                                            })),
                                    )
                                })),
                        ),
                    )
                    .when(t.audio_format == AudioFormat::M4a, |el| {
                        el.child(div().text_sm().child(lang(cx, "Settings.Audio").key(
                            "M4aHint",
                            "M4A downloads require support from the Suno API.",
                        )))
                    })
                    .child(heading(lang(cx, "Settings.Player").text("Playback")))
                    .child(row(lang(cx, "Settings.Player").text("Player cover")).child(
                        h_flex().gap_2().children(
                            [(false, "Artwork"), (true, "Turntable")].into_iter().map(
                                |(enabled, label)| {
                                    material::control(
                                        Button::new(label)
                                            .h(px(34.))
                                            .rounded(px(17.))
                                            .selected(self.player.read(cx).turntable == enabled)
                                            .label(lang(cx, "Settings.Player").text(label))
                                            .on_click(cx.listener(move |s, _, w, cx| {
                                                let Ok(d) = &s.data else { return };
                                                let mut settings = Settings::fallback(&d.root);
                                                settings.turntable = enabled;
                                                match settings.save("turntable") {
                                                    Ok(()) => {
                                                        s.player.update(cx, |p, cx| {
                                                            p.turntable = enabled;
                                                            cx.notify()
                                                        });
                                                        cx.notify()
                                                    }
                                                    Err(e) => s.report(Err(e), w, cx),
                                                }
                                            })),
                                    )
                                },
                            ),
                        ),
                    ));
            }
            Panel::Disconnect => {
                body = body
                    .child(words.key(
                        "DisconnectConfirm",
                        "Disconnect this device? Local access will be removed. Saved songs will stay on this device.",
                    ))
                    .child(material::control(
                        Button::new("disconnect")
                            .rounded(px(17.))
                            .disabled(self.refreshing)
                            .label(words.text("Disconnect"))
                            .on_click(cx.listener(|s, _, w, cx| {
                                if s.busy || s.refreshing {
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
                                                Arc::from([]),
                                                Default::default(),
                                                false,
                                            )
                                        {
                                            s.replace(data, cx);
                                        }
                                        s.report(Ok("Disconnected".into()), w, cx)
                                    }
                                    Err(e) => s.report(Err(e), w, cx),
                                }
                            })),
                    ));
            }
            _ => body = self.management(d, words, cx),
        }
        v_flex()
            .flex_1()
            .min_h_0()
            .px_5()
            .pt_3()
            .gap_3()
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
