//! GPUI application shell.
mod language;
mod tools;
use language::lang;
use std::collections::HashMap;
use std::sync::Arc;
use tools::{Panel, Tools};
mod artwork;
mod brand;
mod detail;
mod information;
mod material;
use material::{Glass, GlassExt};
mod playback;
mod remote;
mod shelf;
mod subtitles;
mod turntable;

const TITLE_HEIGHT: Pixels = px(38.);
const CONTENT_TOP: Pixels = px(44.);

use crate::{
    library::Library,
    settings::Settings,
    suno::{Item, account},
};
use gpui::{prelude::*, *};
use gpui_component::{
    Disableable, Root, Sizable, Theme, ThemeMode, TitleBar,
    button::{Button, ButtonVariants},
    h_flex,
    menu::{DropdownMenu, PopupMenuItem},
    v_flex,
};
use gpui_kit_assets::IconName;
use std::{path::Path, rc::Rc};

pub fn run() {
    launch(|window, cx| {
        let desktop = cx.new(|cx| Desktop::new(window, cx));
        desktop.update(cx, |_, cx| {
            cx.spawn_in(window, async move |view, cx| {
                let result = smol::unblock(|| {
                    let root = crate::paths::root().map_err(|_| "OpenLibraryFailed")?;
                    let instance = crate::paths::instance_lock(&root)?;
                    let data = crate::library_path()
                        .map_err(|_| "OpenLibraryFailed".to_owned())
                        .and_then(|path| Collection::load(&path))?;
                    let connected = !data.config.offline && account::load().is_some();
                    Ok::<_, String>((data, connected, instance))
                })
                .await;
                let _ = view.update_in(cx, move |s, w, cx| {
                    s.busy = false;
                    match result {
                        Ok((data, connected, instance)) => {
                            s._instance = Some(instance);
                            let root = data.root.clone();
                            w.on_window_should_close(cx, move |w, _| {
                                save_window_size(&root, w);
                                true
                            });
                            let offline = data.config.offline;
                            s.player
                                .update(cx, |p, cx| p.initial_settings(&data.config, w, cx));
                            s.replace(data, cx);
                            if connected {
                                s.request(remote::Job::Refresh, w, cx)
                            } else if !offline {
                                s.panel(Panel::Welcome, cx)
                            }
                        }
                        Err(e) => s.data = Err(e),
                    }
                    cx.notify();
                });
            })
            .detach();
        });
        desktop
    });
}

// GPUI on Windows reports the normal placement even while maximized or minimized.
fn save_window_size(root: &Path, window: &Window) {
    let bounds = match window.window_bounds() {
        WindowBounds::Windowed(b) | WindowBounds::Maximized(b) | WindowBounds::Fullscreen(b) => b,
    };
    let size = [
        f32::from(bounds.size.width).round() as u32,
        f32::from(bounds.size.height).round() as u32,
    ];
    if !size.contains(&0)
        && Settings::window_size(root) != Some(size)
        && Settings::save_window_size(root, size).is_err()
    {
        eprintln!("Could not save window size");
    }
}
fn launch(create: impl FnOnce(&mut Window, &mut App) -> Entity<Desktop> + 'static) {
    let platform =
        gpui_platform_windows::WindowsPlatform::new(false).expect("無法啟動 Windows 介面");
    Application::with_platform(Rc::new(platform))
        .with_assets(gpui_kit_assets::AllAssets)
        .run(move |cx| {
            gpui_component::init(cx);
            language::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            Theme::update(cx, |theme| {
                theme.notification.placement = Anchor::BottomRight;
                theme.radius = px(12.);
                theme.radius_lg = px(14.);
                theme.button_foreground = rgb(0xe6e6e6).into();
                theme.button_hover = rgba(0xffffff24).into();
                theme.input = rgba(0xffffff2c).into();
                theme.button = rgba(0xffffff0e).into();
                theme.button_primary = rgba(0x165c9691).into();
                theme.button_primary_foreground = rgb(0xe6e6e6).into();
                theme.button_primary_hover = rgb(0x246699).into();
                theme.button_primary_active = rgb(0x174369).into();
                theme.title_bar = rgba(0x090d12ef).into();
                theme.background = rgb(0x0c0e11).into();
                theme.primary = rgb(0x76bdff).into();
                theme.popover = Glass::popover_color();
            });
            let saved = crate::paths::root()
                .ok()
                .and_then(|root| Settings::window_size(&root));
            let [width, height] = saved.unwrap_or([1280, 860]);
            let preferred = size(px(width as f32), px(height as f32));
            let bounds = cx.primary_display().map_or_else(
                || Bounds::centered(None, preferred, cx),
                |display| {
                    let area = display.visible_bounds();
                    let fitted = if saved.is_some() {
                        size(
                            preferred
                                .width
                                .max(px(850.).min(area.size.width * 0.96))
                                .min(area.size.width),
                            preferred
                                .height
                                .max(px(570.).min(area.size.height * 0.94))
                                .min(area.size.height),
                        )
                    } else {
                        size(
                            preferred.width.min(area.size.width * 0.96),
                            preferred.height.min(area.size.height * 0.94),
                        )
                    };
                    Bounds::centered_at(area.center(), fitted)
                },
            );
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(
                    px(850.).min(bounds.size.width),
                    px(570.).min(bounds.size.height),
                )),
                ..TitleBar::window_options()
            };
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit()
                }
            })
            .detach();
            let open = cx.open_window(options, move |window, cx| {
                window.set_window_title(env!("CARGO_BIN_NAME"));
                let view = create(window, cx);
                cx.new(|cx| Root::new(view, window, cx))
            });
            cx.spawn(async move |cx| {
                open.await.expect("無法開啟 Sunohozen");
                cx.update(|cx| cx.activate(true));
            })
            .detach();
        });
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Shelf,
    Family(usize),
    Song(usize, usize),
    Profile,
    About,
}

struct Collection {
    complete: bool,
    states: Vec<crate::catalog::Status>,
    visibility: Vec<Option<bool>>,
    songs_by_date: Vec<(usize, usize)>,
    root: std::path::PathBuf,
    lib: Arc<Library>,
    items: Arc<[Item]>,
    summary: std::cell::RefCell<account::Summary>,
    config: Settings,
}
impl Collection {
    fn page_for(&self, key: &str) -> Option<Page> {
        self.lib.families.iter().enumerate().find_map(|(f, group)| {
            group
                .iter()
                .find(|(i, _)| self.lib.songs[*i].key() == key)
                .map(|(i, _)| Page::Song(f, *i))
        })
    }
    fn family(&self, i: usize) -> Option<usize> {
        self.lib
            .families
            .iter()
            .position(|group| group.iter().any(|(j, _)| *j == i))
    }
    fn load(root: &Path) -> Result<Self, String> {
        if Settings::load(root)?.offline {
            return Self::from_items(root, Arc::from([]), Default::default(), false);
        }
        let key = account::load().map(|(id, _)| account::key(&id));
        let (items, summary) = account::cached(key.as_deref().unwrap_or(account::SESSION))
            .map(|cache| (cache.items, cache.summary))
            .unwrap_or_default();
        Self::from_items(root, items.into(), summary, false)
    }
    fn from_items(
        root: &Path,
        items: Arc<[Item]>,
        summary: account::Summary,
        complete: bool,
    ) -> Result<Self, String> {
        let mut lib = Library::load(root).map_err(|_| "ReadLibraryFailed")?;
        let config = Settings::load(root)?;
        let states = lib.merge(&items, complete);
        let visibility = shelf::song_visibility(&lib, &items);
        let mut songs_by_date: Vec<_> = lib
            .families
            .iter()
            .enumerate()
            .flat_map(|(f, group)| group.iter().map(move |&(i, _)| (f, i)))
            .collect();
        songs_by_date.sort_by(|a, b| lib.songs[b.1].date().cmp(lib.songs[a.1].date()));
        Ok(Self {
            complete,
            states,
            visibility,
            songs_by_date,
            root: root.to_owned(),
            lib: Arc::new(lib),
            items,
            summary: summary.into(),
            config,
        })
    }
}

struct Desktop {
    _instance: Option<std::fs::File>,
    checked_songs: std::collections::HashSet<String>,
    waiting: Option<(Arc<[Item]>, account::Summary)>,
    detail_scroll: ScrollHandle,
    lyrics_anchor: ScrollAnchor,
    shelf_grid: ListState,
    family_grid: ListState,
    tools: Tools,
    transfer: Option<(String, String)>,
    unlocks: HashMap<String, Option<bool>>,
    comparisons: HashMap<String, crate::backup::Comparison>,
    reloading: bool,
    busy: bool,
    refreshing: bool,
    checking: Option<usize>,
    after_check: Option<remote::Job>,
    session: Option<crate::suno::Session>,
    data: Result<Rc<Collection>, String>,
    page: Page,
    previous: Page,
    newest: bool,
    player: Entity<playback::Player>,
}

impl Desktop {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let player = cx.new(|cx| playback::Player::new(window, cx));
        cx.subscribe(
            &player,
            |this, player, event: &playback::PlayerEvent, cx| {
                if matches!(event, playback::PlayerEvent::Changed) {
                    let margin = if player.read(cx).visible() {
                        px(114.)
                    } else {
                        px(16.)
                    };
                    if Theme::global(cx).notification.margins.bottom != margin {
                        Theme::update(cx, |theme| theme.notification.margins.bottom = margin);
                    }
                }
                if let playback::PlayerEvent::Tick(i) = event
                    && (this.tools.panel != Panel::Closed
                        || this.tools.flags.contains("raw")
                        || this.data.as_ref().is_ok_and(|d| {
                            d.lib
                                .songs
                                .get(*i)
                                .is_none_or(|song| song.timeline.0.is_empty())
                        })
                        || !matches!(this.page, Page::Song(_, n) if n == *i))
                {
                    return;
                }
                if let playback::PlayerEvent::Open(i) | playback::PlayerEvent::Lyrics(i) = event
                    && this.tools.panel == Panel::Closed
                    && let Ok(data) = &this.data
                    && let Some(f) = data
                        .lib
                        .families
                        .iter()
                        .position(|group| group.iter().any(|(n, _)| n == i))
                {
                    this.navigate(Page::Song(f, *i), cx);
                    if matches!(event, playback::PlayerEvent::Lyrics(_)) {
                        this.tools.flags.insert("show_lyrics");
                    }
                }
                cx.notify();
            },
        )
        .detach();

        cx.observe_keystrokes(|s, event, window, cx| {
            // GPUI dispatches unfocused keys above Root's Copy binding.
            let key = &event.keystroke;
            if event.action.is_none()
                && key.modifiers.control
                && !key.modifiers.alt
                && !key.modifiers.shift
                && !key.modifiers.platform
                && key.key.eq_ignore_ascii_case("c")
            {
                let selected = gpui_base::TextSelection::selected_text(window, cx);
                if !selected.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(selected));
                }
                return;
            }
            if event.action.is_some() {
                return;
            }
            let mods = &key.modifiers;
            if !mods.control
                && !mods.shift
                && !mods.platform
                && ((!mods.alt && key.key == "escape") || (mods.alt && key.key == "left"))
            {
                s.go_back(cx);
            } else if key.key == "space"
                && !mods.control
                && !mods.shift
                && !mods.alt
                && !mods.platform
                && s.tools.panel == Panel::Closed
                && !s.tools.selecting
                // Text inputs live in panels. GPUI Root can retain focus after closing one.
                && s.data.is_ok()
            {
                s.player.update(cx, |p, cx| p.toggle_current(window, cx));
            }
        })
        .detach();

        let detail_scroll = ScrollHandle::new();
        Self {
            _instance: None,
            lyrics_anchor: ScrollAnchor::for_handle(detail_scroll.clone()),
            detail_scroll,
            checked_songs: Default::default(),
            waiting: None,
            shelf_grid: ListState::new(0, ListAlignment::Top, px(256.)).measure_all(),
            family_grid: ListState::new(0, ListAlignment::Top, px(256.)).measure_all(),
            tools: Tools::default(),
            transfer: None,
            unlocks: HashMap::new(),
            comparisons: HashMap::new(),
            reloading: false,
            busy: true,
            refreshing: false,
            checking: None,
            after_check: None,
            session: None,
            data: Err(String::new()),
            page: Page::Shelf,
            previous: Page::Shelf,
            newest: true,
            player,
        }
    }
    fn go_back(&mut self, cx: &mut Context<Self>) {
        if self.tools.panel != Panel::Closed {
            self.close_panel(cx)
        } else if self.tools.selecting {
            self.tools.selecting = false;
            self.tools.selected.clear();
            cx.notify();
        } else if let Ok(data) = &self.data
            && self.page != Page::Shelf
        {
            self.navigate(self.back(data), cx)
        }
    }
    fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.tools.panel != Panel::Closed {
            return;
        }
        self.detail_scroll.set_offset(Default::default());
        self.tools.flags.clear();
        if matches!(page, Page::Family(_)) && self.page == Page::Shelf {
            self.family_grid.reset(0);
        }
        self.after_check = None;
        if !matches!(self.page, Page::Profile | Page::About) {
            self.previous = self.page;
        }
        self.page = page;
        cx.notify();
    }
    fn title(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let locked = self.busy || self.reloading || self.data.is_err();
        let selecting = self.tools.selecting;
        let online_locked = locked || self.refreshing;
        let account_view = cx.weak_entity();
        let mut bar = h_flex()
            .flex_1()
            .items_center()
            .gap_2()
            .child(brand::title())
            .min_w_0()
            .when_some(self.data.as_ref().ok(), |bar, d| {
                bar.child(self.navigation(d, cx))
            })
            .child(div().flex_1());
        if let Ok(data) = &self.data {
            let usage = data.summary.borrow();
            bar = bar.child(
                material::action("account", 0., 30., 30., false, cx)
                    .text_size(px(13.))
                    .small()
                    .child(
                        h_flex()
                            .gap_2()
                            .px_2()
                            .child(data.avatar(window, cx).with_size(px(23.)))
                            .child(
                                div().max_w(px(205.)).truncate().child(
                                    usage
                                        .profile
                                        .as_ref()
                                        .map(|p| p.display_name.clone())
                                        .unwrap_or_else(|| {
                                            lang(cx, "TitleBar.Account").text("Profile")
                                        }),
                                ),
                            )
                            .when(
                                usage.profile.is_some()
                                    || usage.credits.is_some()
                                    || usage.downloads.is_some(),
                                |row| {
                                    row.child(IconName::Music)
                                        .child(account::count(usage.credits))
                                        .child(IconName::Download)
                                        .child(account::count(usage.downloads))
                                },
                            ),
                    )
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                        let a = account_view.clone();
                        let b = a.clone();
                        let c = b.clone();
                        menu.item(
                            PopupMenuItem::new(lang(cx, "TitleBar.Account").text("Profile"))
                                .disabled(locked)
                                .on_click(move |_, _, cx| {
                                    let _ = a.update(cx, |s, cx| {
                                        if s.leave_for_menu(cx) {
                                            s.navigate(Page::Profile, cx)
                                        }
                                    });
                                }),
                        )
                        .item(
                            PopupMenuItem::new(
                                lang(cx, "TitleBar.Account").text("Reconnect or switch"),
                            )
                            .disabled(online_locked)
                            .on_click(move |_, w, cx| {
                                let _ = b.update(cx, |s, cx| {
                                    if s.leave_for_menu(cx) {
                                        s.request(remote::Job::Connect, w, cx)
                                    }
                                });
                            }),
                        )
                        .item(
                            PopupMenuItem::new(lang(cx, "TitleBar.Account").text("Disconnect"))
                                .disabled(online_locked)
                                .on_click(move |_, _, cx| {
                                    let _ = c.update(cx, |s, cx| {
                                        if s.leave_for_menu(cx) {
                                            s.panel(Panel::Disconnect, cx)
                                        }
                                    });
                                }),
                        )
                    }),
            );
        }
        let view = cx.weak_entity();
        TitleBar::new()
            .window_controls(!cfg!(target_os = "windows"))
            .h(TITLE_HEIGHT)
            .bg(transparent_black())
            .border_b_0()
            .child(
                bar.child(
                    material::action("menu", 38., 30., 30., false, cx)
                        .small()
                        .icon(IconName::ChevronDown)
                        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                            let refresh = view.clone();
                            let versions = view.clone();

                            let settings = view.clone();
                            let view = view.clone();
                            let add = view.clone();
                            menu.item(
                                PopupMenuItem::new(lang(cx, "Home.Toolbar").text("Add song"))
                                    .disabled(locked || selecting)
                                    .on_click(move |_, w, cx| {
                                        let _ = add.update(cx, |s, cx| {
                                            if s.leave_for_menu(cx) {
                                                s.edit(None, false, None, w, cx)
                                            }
                                        });
                                    }),
                            )
                            .item(
                                PopupMenuItem::new(
                                    lang(cx, "TitleBar.Menu").text("Check for updates"),
                                )
                                .disabled(online_locked)
                                .on_click(move |_, window, cx| {
                                    let _ = refresh.update(cx, |this, cx| {
                                        if this.leave_for_menu(cx) {
                                            this.request(remote::Job::Refresh, window, cx)
                                        }
                                    });
                                }),
                            )
                            .item(
                                PopupMenuItem::new(lang(cx, "TitleBar.Menu").text("Song families"))
                                    .disabled(locked)
                                    .on_click(move |_, _, cx| {
                                        let _ = versions.update(cx, |s, cx| {
                                            if s.leave_for_menu(cx) {
                                                s.panel(Panel::Versions, cx)
                                            }
                                        });
                                    }),
                            )
                            .item(
                                PopupMenuItem::new(lang(cx, "TitleBar.Menu").text("Settings"))
                                    .disabled(locked)
                                    .on_click(move |_, _, cx| {
                                        let _ = settings.update(cx, |s, cx| {
                                            if s.leave_for_menu(cx) {
                                                s.panel(Panel::Settings, cx)
                                            }
                                        });
                                    }),
                            )
                            .item(
                                PopupMenuItem::new(lang(cx, "TitleBar.Menu").text("About"))
                                    .disabled(locked)
                                    .on_click(move |_, _, cx| {
                                        let _ = view.update(cx, |this, cx| {
                                            if this.leave_for_menu(cx) {
                                                this.navigate(Page::About, cx)
                                            }
                                        });
                                    }),
                            )
                        }),
                )
                .pr_3()
                .map(|bar| {
                    #[cfg(target_os = "windows")]
                    {
                        let maximize = if window.is_maximized() {
                            IconName::WindowRestore
                        } else {
                            IconName::WindowMaximize
                        };
                        // Preserve Windows caption hit tests, including Snap Layouts.
                        bar.pr_0().child(
                            h_flex().ml_1().children(
                                [
                                    (
                                        "window-min",
                                        IconName::WindowMinimize,
                                        WindowControlArea::Min,
                                        lang(cx, "TitleBar.Window").text("Minimize"),
                                    ),
                                    (
                                        "window-max",
                                        maximize,
                                        WindowControlArea::Max,
                                        if window.is_maximized() {
                                            lang(cx, "TitleBar.Window").text("Restore")
                                        } else {
                                            lang(cx, "TitleBar.Window").text("Maximize")
                                        },
                                    ),
                                    (
                                        "window-close",
                                        IconName::WindowClose,
                                        WindowControlArea::Close,
                                        lang(cx, "TitleBar.Window").text("Close"),
                                    ),
                                ]
                                .into_iter()
                                .map(|(id, icon, area, label)| {
                                    let root =
                                        self.data.as_ref().ok().map(|data| data.root.clone());
                                    material::action(id, 34., 38., 30., false, cx)
                                        .small()
                                        .icon(icon)
                                        .accessibility_label(label)
                                        .window_control_area(area)
                                        // Keep native snap hit regions. Handle both client and
                                        // non-client clicks once through the same GPUI button.
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation();
                                        })
                                        .on_click(move |_, window, cx| {
                                            cx.stop_propagation();
                                            match area {
                                                WindowControlArea::Min => window.minimize_window(),
                                                WindowControlArea::Max => toggle_maximize(window),
                                                WindowControlArea::Close => {
                                                    if let Some(root) = &root {
                                                        save_window_size(root, window);
                                                    }
                                                    window.remove_window()
                                                }
                                                _ => {}
                                            }
                                        })
                                }),
                            ),
                        )
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        bar
                    }
                }),
            )
    }
}

fn glass() -> Div {
    div()
        .relative()
        .glass(Glass::Panel)
        .rounded(px(11.))
        .border_1()
        .border_color(rgba(0xffffff21))
        .bg(rgba(0xffffff05))
}

impl Render for Desktop {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.waiting.is_some()
            && self.tools.panel == Panel::Closed
            && !self.busy
            && !self.refreshing
        {
            self.apply_waiting(window, cx);
        }
        if self.tools.flags.remove("show_lyrics") {
            self.lyrics_anchor.scroll_to(window, cx);
            let scroll = self.detail_scroll.clone();
            window.on_next_frame(move |_, _| {
                let mut offset = scroll.offset();
                offset.y = (offset.y + CONTENT_TOP).min(px(0.));
                scroll.set_offset(offset);
            });
            window.request_animation_frame();
        }
        if let Page::Song(_, i) = self.page
            && self.tools.panel == Panel::Closed
            && !self.busy
            && !self.refreshing
            && self.waiting.is_none()
            && let Ok(data) = &self.data
            && !data.config.offline
            && let Some(session) = &self.session
            && data.states[i] != crate::catalog::Status::Local
        {
            let song = &data.lib.songs[i];
            let id = song.id();
            let job = if id.is_empty() {
                None
            } else if !self.unlocks.contains_key(id)
                && session.scopes().is_none_or(|s| s.contains("download"))
            {
                Some(remote::Job::Check(i))
            } else if song.local() && !self.checked_songs.contains(id) {
                Some(remote::Job::Compare(i))
            } else {
                None
            };
            if let Some(job) = job {
                let id = id.to_owned();
                cx.on_next_frame(window, move |s, w, cx| {
                    if matches!(s.page,Page::Song(_,j) if j==i)
                        && s.tools.panel == Panel::Closed
                        && !s.busy
                        && !s.refreshing
                        && s.data.as_ref().is_ok_and(|d| d.lib.songs[i].id() == id)
                        && (job != remote::Job::Compare(i) || s.checked_songs.insert(id))
                    {
                        s.request(job, w, cx);
                    }
                });
            }
        }
        let content = match &self.data {
            Ok(_) if self.reloading && self.tools.panel != Panel::Closed => div()
                .p_5()
                .mt(CONTENT_TOP)
                .child(lang(cx, "LibraryHealth").text("Scanning…"))
                .into_any_element(),
            Ok(data) if matches!(self.tools.panel, Panel::Gallery(_)) => {
                self.cover_browser(window, cx)
            }
            Ok(data) if self.tools.panel == Panel::Versions => {
                self.family_browser(data.clone(), window, cx)
            }
            Ok(data) if self.tools.panel != Panel::Closed => v_flex()
                .flex_1()
                .min_h_0()
                .pt(CONTENT_TOP)
                .child(self.tools_page(data, cx))
                .into_any_element(),
            Ok(data) => self.content(data, window, cx),
            Err(_) if self.busy => div()
                .p_5()
                .mt(CONTENT_TOP)
                .child(lang(cx, "LibraryHealth").text("Scanning…"))
                .into_any_element(),
            Err(error) => div()
                .p_5()
                .mt(CONTENT_TOP)
                .child(language::notice(cx, error))
                .into_any_element(),
        };
        v_flex()
            .when(
                matches!(self.page, Page::Song(..))
                    && matches!(self.tools.panel, Panel::Closed | Panel::Gallery(_)),
                |el| {
                    let last = window.mouse_position();
                    el.on_mouse_move(cx.listener(move |_, event: &MouseMoveEvent, _, cx| {
                        if (event.position.x - last.x).abs() >= px(2.)
                            || (event.position.y - last.y).abs() >= px(2.)
                        {
                            cx.notify();
                        }
                    }))
                },
            )
            .size_full()
            .relative()
            .bg(rgb(0x0c0c0c))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|s, _, _, cx| s.go_back(cx)),
            )
            .child(material::graphite())
            .text_color(rgb(0xe6e6e6))
            .child(content)
            // Fade the scrolling layer only, below both fixed surfaces.
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(TITLE_HEIGHT)
                    .h(px(19.))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(rgba(0x05080d72), 0.),
                        linear_color_stop(rgba(0x05080d00), 1.),
                    )),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(26.))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(rgba(0x0c0c0c00), 0.),
                        linear_color_stop(rgba(0x0c0c0cb0), 1.),
                    )),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(TITLE_HEIGHT)
                    .occlude()
                    .glass(Glass::Title)
                    .child(self.title(window, cx)),
            )
            .child(self.player.clone())
    }
}

#[cfg(target_os = "windows")]
fn toggle_maximize(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_RESTORE, ShowWindowAsync};

    // GPUI 0.3 on Windows only maximizes when calling zoom_window().
    if !window.is_maximized() {
        window.zoom_window();
    } else if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::Win32(native) = handle.as_raw()
    {
        // SAFETY: the live GPUI window owns this HWND for the call.
        unsafe {
            ShowWindowAsync(native.hwnd.get() as *mut _, SW_RESTORE);
        }
    }
}
