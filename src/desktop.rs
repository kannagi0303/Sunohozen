//! GPUI application shell.
mod tools;
use std::collections::HashMap;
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

const TITLE_HEIGHT: Pixels = px(38.);
const CONTENT_TOP: Pixels = px(44.);

use crate::{
    library::Library,
    settings::Settings,
    suno::{Item, account},
};
use gpui::{prelude::*, *};
use gpui_component::{
    Root, Sizable, Theme, ThemeMode, TitleBar,
    button::{Button, ButtonVariants},
    h_flex,
    menu::{DropdownMenu, PopupMenuItem},
    v_flex,
};
use gpui_kit_assets::IconName;
use std::{path::Path, rc::Rc};

pub fn run() {
    launch(|window, cx| {
        let data = crate::library_path()
            .map_err(|_| "無法開啟作品庫".to_owned())
            .and_then(|path| Collection::load(&path));
        cx.new(|cx| Desktop::new(data, window, cx))
    });
}

fn launch(create: impl FnOnce(&mut Window, &mut App) -> Entity<Desktop> + 'static) {
    let platform =
        gpui_platform_windows::WindowsPlatform::new(false).expect("無法啟動 Windows 介面");
    Application::with_platform(Rc::new(platform))
        .with_assets(gpui_kit_assets::AllAssets)
        .run(move |cx| {
            gpui_component::init(cx);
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
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1280.), px(860.)),
                    cx,
                ))),
                window_min_size: Some(size(px(850.), px(570.))),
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
    root: std::path::PathBuf,
    lib: Library,
    items: Vec<Item>,
    summary: account::Summary,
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
            return Self::from_items(root, Vec::new(), Default::default(), false);
        }
        let key = account::load().map(|(id, _)| account::key(&id));
        let (items, summary) = account::cached(key.as_deref().unwrap_or(account::SESSION))
            .map(|cache| (cache.items, cache.summary))
            .unwrap_or_default();
        Self::from_items(root, items, summary, false)
    }
    fn from_items(
        root: &Path,
        items: Vec<Item>,
        summary: account::Summary,
        complete: bool,
    ) -> Result<Self, String> {
        let mut lib = Library::load(root).map_err(|_| "無法讀取作品庫")?;
        let config = Settings::load(root)?;
        let states = lib.merge(&items, complete);
        Ok(Self {
            complete,
            states,
            root: root.to_owned(),
            lib,
            items,
            summary,
            config,
        })
    }
}

struct Desktop {
    waiting: Option<(Vec<Item>, account::Summary)>,
    detail_scroll: ScrollHandle,
    lyrics_anchor: ScrollAnchor,
    shelf_grid: ListState,
    family_grid: ListState,
    tools: Tools,
    transfer: Option<(String, String)>,
    unlocks: HashMap<String, Option<bool>>,
    comparisons: HashMap<String, crate::backup::Comparison>,
    busy: bool,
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
    fn new(data: Result<Collection, String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let data = data.map(Rc::new);
        let player = cx.new(|cx| playback::Player::new(data.as_ref().ok().cloned(), window, cx));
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
        let columns = data.as_ref().map_or(0, |d| d.config.columns);
        cx.observe_keystrokes(|s, event, _, cx| {
            if event.keystroke.key != "escape" || event.action.is_some() {
                return;
            }
            if s.tools.panel != Panel::Closed {
                s.close_panel(cx)
            } else if s.tools.selecting {
                s.tools.selecting = false;
                s.tools.selected.clear();
                cx.notify();
            } else if let Ok(data) = &s.data {
                s.navigate(s.back(data), cx)
            }
        })
        .detach();
        let mut panel = Panel::Closed;
        if data.as_ref().is_ok_and(|d| !d.config.offline) {
            if account::load().is_some() {
                cx.on_next_frame(window, |s, w, cx| s.request(remote::Job::Refresh, w, cx));
            } else {
                panel = Panel::Welcome;
            }
        }
        let detail_scroll = ScrollHandle::new();
        Self {
            lyrics_anchor: ScrollAnchor::for_handle(detail_scroll.clone()),
            detail_scroll,
            waiting: None,
            shelf_grid: ListState::new(0, ListAlignment::Top, px(256.)),
            family_grid: ListState::new(0, ListAlignment::Top, px(256.)),
            tools: Tools {
                panel,
                columns,
                ..Default::default()
            },
            transfer: None,
            unlocks: HashMap::new(),
            comparisons: HashMap::new(),
            busy: false,
            checking: None,
            after_check: None,
            session: None,
            data,
            page: Page::Shelf,
            previous: Page::Shelf,
            newest: true,
            player,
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
        let account_view = cx.weak_entity();
        let mut bar = h_flex()
            .flex_1()
            .items_center()
            .gap_2()
            .child(brand::title())
            .child(div().flex_1());
        if let Ok(data) = &self.data {
            let usage = &data.summary;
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
                                        .unwrap_or_else(|| "個人檔案".into()),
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
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                        let a = account_view.clone();
                        let b = a.clone();
                        let c = b.clone();
                        menu.item(PopupMenuItem::new("個人檔案").on_click(move |_, _, cx| {
                            let _ = a.update(cx, |s, cx| s.navigate(Page::Profile, cx));
                        }))
                        .item(PopupMenuItem::new("重連或切換").on_click(move |_, w, cx| {
                            let _ = b.update(cx, |s, cx| s.request(remote::Job::Connect, w, cx));
                        }))
                        .item(PopupMenuItem::new("解除連結").on_click(move |_, _, cx| {
                            let _ = c.update(cx, |s, cx| {
                                if s.tools.panel == Panel::Closed {
                                    s.panel(Panel::Disconnect, cx)
                                }
                            });
                        }))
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
                        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                            let refresh = view.clone();
                            let versions = view.clone();
                            let settings = view.clone();
                            let view = view.clone();
                            menu.item(PopupMenuItem::new("檢查更新").on_click(
                                move |_, window, cx| {
                                    let _ = refresh.update(cx, |this, cx| {
                                        this.request(remote::Job::Refresh, window, cx)
                                    });
                                },
                            ))
                            .item(PopupMenuItem::new("版本管理").on_click(move |_, _, cx| {
                                let _ = versions.update(cx, |s, cx| {
                                    if s.tools.panel == Panel::Closed {
                                        s.panel(Panel::Versions, cx)
                                    }
                                });
                            }))
                            .item(PopupMenuItem::new("設定").on_click(move |_, _, cx| {
                                let _ = settings.update(cx, |s, cx| {
                                    if s.tools.panel == Panel::Closed {
                                        s.panel(Panel::Settings, cx)
                                    }
                                });
                            }))
                            .item(
                                PopupMenuItem::new("關於").on_click(move |_, _, cx| {
                                    let _ =
                                        view.update(cx, |this, cx| this.navigate(Page::About, cx));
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
                                        "最小化",
                                    ),
                                    (
                                        "window-max",
                                        maximize,
                                        WindowControlArea::Max,
                                        if window.is_maximized() {
                                            "還原"
                                        } else {
                                            "最大化"
                                        },
                                    ),
                                    (
                                        "window-close",
                                        IconName::WindowClose,
                                        WindowControlArea::Close,
                                        "關閉",
                                    ),
                                ]
                                .into_iter()
                                .map(|(id, icon, area, label)| {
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
                                                WindowControlArea::Close => window.remove_window(),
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
            && let Ok(data) = &self.data
            && !data.config.offline
            && !data.lib.songs[i].id().is_empty()
            && !self.unlocks.contains_key(data.lib.songs[i].id())
            && self.waiting.is_none()
            && data.states[i] != crate::catalog::Status::Local
            && self
                .session
                .as_ref()
                .is_some_and(|s| s.scopes().is_none_or(|v| v.contains("download")))
        {
            cx.on_next_frame(window, move |s, w, cx| {
                if !s.busy
                    && matches!(s.page,Page::Song(_,j) if i==j)
                    && s.tools.panel == Panel::Closed
                {
                    s.request(remote::Job::Check(i), w, cx);
                }
            });
        }
        let content = match &self.data {
            Ok(data) if self.tools.panel != Panel::Closed => v_flex()
                .flex_1()
                .min_h_0()
                .pt(CONTENT_TOP)
                .child(self.tools_page(data, cx))
                .into_any_element(),
            Ok(data) => self.content(data, window, cx),
            Err(error) => div()
                .p_5()
                .mt(CONTENT_TOP)
                .child(error.clone())
                .into_any_element(),
        };
        v_flex()
            .size_full()
            .relative()
            .bg(rgb(0x0c0c0c))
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
