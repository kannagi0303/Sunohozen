use super::*;
use crate::player::Playback;
use crate::queue::{Mode, Queue, Repeat};
use gpui_component::Selectable;
use gpui_component::popover::Popover;
use gpui_component::{
    Icon, WindowExt,
    notification::Notification,
    slider::{Slider, SliderEvent, SliderState},
};
use std::time::Duration;

pub(super) fn clock(seconds: f64) -> String {
    let seconds = seconds as u64;
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

pub(super) struct Player {
    pub(super) turntable: bool,
    deck: super::turntable::Deck,
    queue: Queue,
    data: Option<Rc<Collection>>,
    audio: Option<Playback>,
    volume: Entity<SliderState>,
    progress: Entity<SliderState>,
    seeking: bool,
    timer: Option<Task<()>>,
    paused_at: Option<std::time::Instant>,
    hidden: bool,
}
pub(super) enum PlayerEvent {
    Changed,
    Tick(usize),
    Open(usize),
    Lyrics(usize),
}
impl EventEmitter<PlayerEvent> for Player {}
impl Player {
    pub(super) fn position(&self, i: usize) -> Option<f64> {
        self.audio
            .as_ref()
            .filter(|a| a.song == i)
            .map(|a| a.position())
    }
    pub(super) fn jump(&mut self, i: usize, n: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(time) = self
            .data
            .as_ref()
            .and_then(|d| d.lib.songs[i].timeline.start(n))
        else {
            return;
        };
        if self
            .audio
            .as_ref()
            .is_some_and(|a| a.song == i && a.disconnected())
        {
            self.start_at(i, false, Some(time), w, cx);
            return;
        }
        if !self
            .audio
            .as_ref()
            .is_some_and(|a| a.song == i && !a.ended())
        {
            self.start(i, true, w, cx);
        }
        if let Some(a) = &self.audio
            && a.song == i
        {
            match a.seek(time) {
                Ok(()) => {
                    self.hidden = false;
                    self.paused_at = None;
                    a.player.play()
                }
                Err(e) => w.push_notification(Notification::error(language::notice(cx, &e)), cx),
            }
            cx.emit(PlayerEvent::Changed);
            cx.notify();
        }
    }
    pub(super) fn replace_data(&mut self, data: Rc<Collection>, cx: &mut Context<Self>) {
        if let Some(a) = &mut self.audio
            && let Some(old) = &self.data
        {
            let uid = &old.lib.songs[a.song].uid;
            if let Some(index) = data
                .lib
                .songs
                .iter()
                .position(|s| s.local() && &s.uid == uid && s.audio.is_some())
            {
                a.song = index;
            } else {
                self.audio = None;
                self.timer = None;
                self.queue.reset();
                cx.emit(PlayerEvent::Changed);
            }
        }
        self.data = Some(data);
        cx.notify();
    }
    pub(super) fn playing(&self, i: usize) -> bool {
        self.audio
            .as_ref()
            .is_some_and(|a| a.song == i && !a.ended() && !a.player.is_paused())
    }
    pub(super) fn visible(&self) -> bool {
        self.audio.is_some() && !self.hidden
    }
    pub(super) fn new(window: &Window, cx: &mut Context<Self>) -> Self {
        let volume = cx.new(|_| SliderState::new().default_value(70.));
        let progress = cx.new(|_| SliderState::new().step(0.01));
        cx.subscribe_in(
            &volume,
            window,
            |this, _, event: &SliderEvent, window, cx| {
                if let (Some(audio), SliderEvent::Change(v)) = (&this.audio, event) {
                    audio.player.set_volume(v.start() / 100.);
                }
                if let SliderEvent::Release(v) = event
                    && let Some(data) = &this.data
                {
                    let mut settings = Settings::fallback(&data.root);
                    settings.volume = v.start().round() as u32;
                    if let Err(e) = settings.save("volume") {
                        window.push_notification(Notification::error(language::notice(cx, &e)), cx);
                    }
                }
                cx.notify();
            },
        )
        .detach();
        cx.subscribe_in(
            &progress,
            window,
            |this, _, event: &SliderEvent, window, cx| {
                this.seeking = matches!(event, SliderEvent::Change(_));
                if let (Some(audio), SliderEvent::Release(v)) = (&this.audio, event)
                    && let Err(e) = audio.seek(audio.duration * v.start() as f64 / 100.)
                {
                    window.push_notification(Notification::error(language::notice(cx, &e)), cx);
                }
                cx.notify();
            },
        )
        .detach();
        Self {
            turntable: false,
            deck: Default::default(),
            queue: Queue::default(),
            data: None,
            audio: None,
            volume,
            progress,
            seeking: false,
            timer: None,
            paused_at: None,
            hidden: false,
        }
    }
    pub(super) fn initial_settings(
        &mut self,
        settings: &Settings,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.turntable = settings.turntable;
        self.volume.update(cx, |s, cx| {
            s.set_value(settings.volume.min(100) as f32, w, cx)
        });
    }
    pub(super) fn toggle_current(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(a) = &self.audio {
            self.toggle(a.song, w, cx)
        }
    }
    pub(super) fn toggle(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(a) = &self.audio
            && a.song == i
            && a.disconnected()
        {
            let resume = a.position();
            self.start_at(i, false, Some(resume), window, cx);
            return;
        }
        if let Some(a) = &self.audio
            && a.song == i
            && !a.ended()
        {
            if a.player.is_paused() {
                self.hidden = false;
                self.paused_at = None;
                a.player.play()
            } else {
                self.paused_at = Some(std::time::Instant::now());
                a.player.pause()
            }
            cx.emit(PlayerEvent::Changed);
            cx.notify();
            return;
        }
        self.start(i, true, window, cx)
    }
    fn start(&mut self, i: usize, remember: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.start_at(i, remember, None, window, cx)
    }
    fn start_at(
        &mut self,
        i: usize,
        remember: bool,
        seek: Option<f64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = self
            .data
            .as_ref()
            .and_then(|d| d.lib.songs[i].audio.as_deref())
        else {
            return;
        };
        match Playback::start(i, path, self.volume.read(cx).value().start() / 100., seek) {
            Ok(audio) => {
                if let Some(data) = &self.data {
                    self.queue
                        .started(&data.lib, self.audio.as_ref().map(|a| a.song), i, remember);
                }
                self.audio = Some(audio);
                self.hidden = false;
                self.paused_at = None;
                cx.emit(PlayerEvent::Changed);
            }
            Err(e) => {
                window.push_notification(Notification::error(language::notice(cx, &e)), cx);
                return;
            }
        }
        self.seeking = false;
        self.progress
            .update(cx, |s, cx| s.set_value(0., window, cx));
        self.timer = Some(cx.spawn_in(window, async move |view, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                if view
                    .update_in(cx, |this, window, cx| {
                        let Some(a) = &this.audio else { return false };
                        if a.disconnected() {
                            a.player.pause();
                            this.paused_at = None;
                            window.push_notification(
                                Notification::error(language::notice(cx, "OutputLost")),
                                cx,
                            );
                            cx.emit(PlayerEvent::Changed);
                            cx.notify();
                            return false;
                        }
                        if a.ended() {
                            this.skip(false, true, window, cx);
                            cx.emit(PlayerEvent::Changed);
                            cx.notify();
                            return false;
                        }
                        if !this.hidden
                            && this
                                .paused_at
                                .is_some_and(|t| t.elapsed() >= Duration::from_secs(5))
                        {
                            this.hidden = true;
                            cx.emit(PlayerEvent::Changed);
                            cx.notify();
                        }
                        if window.is_visible()
                            && !this.seeking
                            && !a.player.is_paused()
                            && a.duration > 0.
                        {
                            let pct = (100. * a.position() / a.duration).clamp(0., 100.) as f32;
                            this.progress
                                .update(cx, |s, cx| s.set_value(pct, window, cx));
                            cx.emit(PlayerEvent::Tick(a.song));
                            cx.notify();
                        }
                        true
                    })
                    .ok()
                    != Some(true)
                {
                    break;
                }
            }
        }));
        cx.notify();
    }
    fn skip(&mut self, previous: bool, ended: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(data), Some(a)) = (&self.data, &self.audio) else {
            return;
        };
        if previous && !a.ended() && a.position() > 3. {
            if let Err(e) = a.seek(0.) {
                window.push_notification(Notification::error(language::notice(cx, &e)), cx);
            }
            return;
        }
        if let Some(i) = self.queue.target(&data.lib, a.song, previous, ended) {
            self.start(i, !previous, window, cx)
        } else if ended {
            self.audio = None;
            self.queue.reset();
        }
    }
}
impl Render for Player {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.turntable || self.audio.is_none() {
            self.deck.clear(window);
        }
        if self.hidden {
            return div();
        }
        let (Some(data), Some(a)) = (&self.data, &self.audio) else {
            return div();
        };
        let i = a.song;
        let song = &data.lib.songs[i];
        let pos = a.position();
        let icon = if a.player.is_paused() || a.ended() {
            IconName::Play
        } else {
            IconName::Pause
        };
        let width = f32::from(window.viewport_size().width);
        let subtitles = super::subtitles::render(&song.timeline, i, pos)
            .unwrap_or_else(|| div().w_full().h(px(40.)));
        let toggle_style = gpui_component::button::ButtonCustomVariant::new(cx)
            .color(rgba(0x00000000).into())
            .foreground(rgb(0x041a30).into())
            .hover(rgba(0x00000000).into())
            .active(rgba(0x00000000).into());
        let volume = self.volume.clone();
        let view = cx.weak_entity();
        let random = self.queue.mode == Mode::Shuffle;
        let repeat = self.queue.repeat;
        div()
            .rounded(px(8.))
            .border_1()
            .border_color(rgba(0xffffff2a))
            .glass(Glass::Player)
            .shadow_lg()
            .absolute()
            .left_3()
            .right_3()
            .bottom_3()
            .h(px(80.))
            .p(px(11.))
            .occlude()
            .child(
                h_flex()
                    .gap(px(((width - 850.) / 40. + 8.).clamp(8., 12.)))
                    .child(if self.turntable {
                        let cover = data.art(song, px(56.)).image(window, cx);
                        let progress = if a.duration > 0. {
                            (pos / a.duration) as f32
                        } else {
                            0.
                        };
                        self.deck
                            .render(
                                &song.uid,
                                cover,
                                !a.player.is_paused() && !a.ended(),
                                progress,
                                window,
                            )
                            .into_any_element()
                    } else {
                        data.art(song, px(56.)).into_any_element()
                    })
                    .child(
                        v_flex()
                            .id("open-title")
                            .cursor_default()
                            .hover(|s| s.text_color(rgb(0x83c7ff)))
                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(PlayerEvent::Open(i))))
                            .w(px((width * 0.17).clamp(140., 240.)))
                            .h(px(56.))
                            .justify_center()
                            .line_height(px(20.))
                            .flex_shrink_0()
                            .min_w_0()
                            .child(shelf::clipped_title(
                                song.display_name().to_owned(),
                                px((width * 0.17).clamp(140., 240.)),
                                px(16.),
                                window,
                            ))
                            .child(
                                div().truncate().text_xs().child(
                                    song.date()
                                        .chars()
                                        .take(16)
                                        .collect::<String>()
                                        .replace('T', " "),
                                ),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(px(6.))
                            .flex_none()
                            .child(
                                material::action("prev", 36., 56., 34., false, cx)
                                    .accessibility_label(
                                        lang(cx, "Player.Playback").text("Previous"),
                                    )
                                    .icon(Icon::new(IconName::SkipBack))
                                    .on_click(
                                        cx.listener(|this, _, w, cx| this.skip(true, false, w, cx)),
                                    ),
                            )
                            .child(
                                div()
                                    .relative()
                                    .group("transport")
                                    .w(px(44.))
                                    .h(px(56.))
                                    .child(
                                        div()
                                            .absolute()
                                            .left(px(2.))
                                            .top(px(8.))
                                            .size(px(40.))
                                            .rounded_full()
                                            .bg(rgb(0x96cfff))
                                            .id("toggle-light")
                                            .group_hover("transport", |el| el.bg(rgb(0xffffff)))
                                            .group_active("transport", |el| {
                                                el.left(px(3.))
                                                    .top(px(9.))
                                                    .size(px(38.))
                                                    .bg(rgb(0xc4e7ff))
                                                    .border_1()
                                                    .border_color(rgb(0xffffff))
                                            }),
                                    )
                                    .child(
                                        Button::new("toggle")
                                            .custom(toggle_style)
                                            .rounded(px(20.))
                                            .w(px(44.))
                                            .h(px(56.))
                                            .accessibility_label(
                                                lang(cx, "Player.Playback").text("Play or pause"),
                                            )
                                            .child(
                                                Icon::new(icon)
                                                    .with_size(px(20.))
                                                    .text_color(rgb(0x0b1a2b)),
                                            )
                                            .on_click(cx.listener(move |this, _, w, cx| {
                                                this.toggle(i, w, cx)
                                            })),
                                    ),
                            )
                            .child(
                                material::action("next", 36., 56., 34., false, cx)
                                    .accessibility_label(lang(cx, "Player.Playback").text("Next"))
                                    .icon(Icon::new(IconName::SkipForward))
                                    .on_click(
                                        cx.listener(|this, _, w, cx| {
                                            this.skip(false, false, w, cx)
                                        }),
                                    ),
                            ),
                    )
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .text_sm()
                            .child(subtitles.id("open-lyrics").cursor_default().on_click(
                                cx.listener(move |_, _, _, cx| cx.emit(PlayerEvent::Lyrics(i))),
                            ))
                            .child(
                                h_flex()
                                    .h(px(16.))
                                    .text_size(px(13.))
                                    .text_color(rgb(0xdcdcdc))
                                    .child(div().w(px(40.)).child(clock(pos)))
                                    .child(
                                        div().flex_1().child(CompactSlider(
                                            Slider::new(&self.progress)
                                                .bg(rgb(0x76bdff))
                                                .text_color(rgb(0xe6e6e6))
                                                .accessibility_label(
                                                    lang(cx, "Player.Playback")
                                                        .text("Playback position"),
                                                )
                                                .into_any_element(),
                                        )),
                                    )
                                    .child(div().w(px(40.)).text_right().child(clock(a.duration))),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_none()
                            .child(
                                material::action("order", 36., 56., 34., random, cx)
                                    .selected(random)
                                    .accessibility_label(
                                        lang(cx, "Player.Order")
                                            .text(language::source(self.queue.mode.label())),
                                    )
                                    .icon(Icon::new(if random {
                                        IconName::Shuffle
                                    } else {
                                        IconName::ListMusic
                                    }))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.queue.cycle_mode();
                                        cx.notify()
                                    })),
                            )
                            .child(
                                material::action(
                                    "repeat",
                                    36.,
                                    56.,
                                    34.,
                                    repeat != Repeat::Off,
                                    cx,
                                )
                                .selected(repeat != Repeat::Off)
                                .accessibility_label(
                                    lang(cx, "Player.Repeat")
                                        .text(language::source(repeat.label())),
                                )
                                .icon(Icon::new(if repeat == Repeat::One {
                                    IconName::Repeat1
                                } else {
                                    IconName::Repeat
                                }))
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.queue.repeat = this.queue.repeat.cycle();
                                        cx.notify()
                                    },
                                )),
                            )
                            .child(
                                Popover::new("volume")
                                    .appearance(false)
                                    .anchor(Anchor::BottomCenter)
                                    .offset(px(4.))
                                    .trigger(
                                        material::action("speaker", 36., 56., 34., false, cx)
                                            .accessibility_label(
                                                lang(cx, "Player.Volume").text("Volume"),
                                            )
                                            .icon(Icon::new(IconName::Volume2)),
                                    )
                                    .content(move |_, _, cx| {
                                        let value = volume.read(cx).value().start();
                                        v_flex()
                                            .relative()
                                            .rounded(px(14.))
                                            .glass(Glass::Popup)
                                            .w(px(52.))
                                            .pt(px(9.))
                                            .pb(px(16.))
                                            .border_1()
                                            .border_color(rgba(0xffffff2a))
                                            .items_center()
                                            .gap(px(10.))
                                            .text_size(px(13.))
                                            .line_height(px(16.))
                                            .child(format!("{value:.0}%"))
                                            .child(
                                                // Let the vertical Slider determine the track height.
                                                div().child(CompactSlider(
                                                    Slider::new(&volume)
                                                        .vertical()
                                                        .bg(rgb(0x76bdff))
                                                        .text_color(rgb(0xe6e6e6))
                                                        .accessibility_label(
                                                            lang(cx, "Player.VolumeSlider")
                                                                .text("Volume"),
                                                        )
                                                        .into_any_element(),
                                                )),
                                            )
                                    }),
                            )
                            .child(
                                material::action("player-menu", 36., 56., 34., false, cx)
                                    .icon(Icon::new(IconName::Ellipsis))
                                    .accessibility_label(lang(cx, "Player.Menu").text("More"))
                                    .dropdown_menu_with_anchor(
                                        Anchor::BottomRight,
                                        move |menu, _, cx| {
                                            let view = view.clone();
                                            menu.item(
                                                PopupMenuItem::new(
                                                    lang(cx, "Player.Track").text("Open song"),
                                                )
                                                .on_click(move |_, _, cx| {
                                                    let _ = view.update(cx, |_, cx| {
                                                        cx.emit(PlayerEvent::Open(i))
                                                    });
                                                }),
                                            )
                                        },
                                    ),
                            ),
                    ),
            )
    }
}

pub(super) struct TrackDuration;
impl Asset for TrackDuration {
    type Source = std::path::PathBuf;
    type Output = Option<f64>;
    fn load(
        path: Self::Source,
        _: &mut App,
    ) -> impl Future<Output = Self::Output> + Send + 'static {
        smol::unblock(move || {
            use rodio::Source;
            let source = rodio::Decoder::try_from(std::fs::File::open(path).ok()?).ok()?;
            Some(source.total_duration()?.as_secs_f64())
        })
    }
}

// Only scope the rem unit to Component's Slider. Its 1.5/4/6 spacing units
// become a 4px track, 10.7px thumb and 16px interaction strip.
struct CompactSlider(AnyElement);

impl CompactSlider {
    const REM: Option<Pixels> = Some(px(16. * 2. / 3.));
}
impl Element for CompactSlider {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (
            window.with_rem_size(Self::REM, |w| self.0.request_layout(w, cx)),
            (),
        )
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_rem_size(Self::REM, |w| {
            self.0.prepaint(w, cx);
        })
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_rem_size(Self::REM, |w| self.0.paint(w, cx))
    }
}
