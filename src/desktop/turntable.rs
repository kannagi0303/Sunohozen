//! A 56-point record deck. Only the centre label rotates. Cache the small
//! sampled labels for one revolution, never full-size copies of the cover.
use gpui::{prelude::*, *};
use std::{f32::consts::TAU, sync::Arc, time::Instant};

const STEPS: usize = 240;
const SPEED: f32 = 0.34; // turns per second
const SWAP: f32 = 0.72;

#[derive(Default)]
pub(super) struct Deck {
    track: Option<String>,
    last: Option<Instant>,
    label: Option<Arc<RenderImage>>,
    frames: Vec<Option<Arc<RenderImage>>>,
    outgoing: Option<Arc<RenderImage>>,
    exchange: f32,
    turn: f32,
    arm: f32,
    speed: f32,
    brake: Option<(f32, f32, f32)>,
}

fn ease(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Deck {
    fn release(&mut self, w: &mut Window) {
        for frame in self.frames.drain(..).flatten() {
            let _ = w.drop_image(frame);
        }
    }
    pub(super) fn clear(&mut self, w: &mut Window) {
        self.release(w);
        if let Some(pic) = self.outgoing.take() {
            let _ = w.drop_image(pic);
        }
        *self = Self::default();
    }

    fn frame(&mut self) -> Option<Arc<RenderImage>> {
        let source = self.label.as_ref()?;
        let n = (self.turn * STEPS as f32).round() as usize % STEPS;
        self.frames.resize_with(STEPS, || None);
        let slot = &mut self.frames[n];
        if slot.is_none() {
            let size = source.size(0);
            let (width, height) = (i32::from(size.width), i32::from(size.height));
            let pixels = source.as_bytes(0)?;
            let (s, c) = (TAU * n as f32 / STEPS as f32).sin_cos();
            const SIDE: u32 = 64;
            let scale = width.min(height) as f32 / SIDE as f32;
            let pic = image::RgbaImage::from_fn(SIDE, SIDE, |x, y| {
                let x = (x as f32 - 31.5) * scale;
                let y = (y as f32 - 31.5) * scale;
                let u = (width as f32 * 0.5 + c * x + s * y).floor() as i32;
                let v = (height as f32 * 0.5 - s * x + c * y).floor() as i32;
                let i = ((v.clamp(0, height - 1) * width + u.clamp(0, width - 1)) * 4) as usize;
                image::Rgba([pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]])
            });
            *slot = Some(Arc::new(RenderImage::new([image::Frame::new(pic)])));
        }
        slot.clone()
    }

    pub(super) fn render(
        &mut self,
        id: &str,
        cover: Option<Arc<RenderImage>>,
        playing: bool,
        progress: f32,
        w: &mut Window,
    ) -> impl IntoElement {
        let now = Instant::now();
        let mut dt = self
            .last
            .replace(now)
            .map_or(0., |last| now.duration_since(last).as_secs_f32());
        if self.track.as_deref() != Some(id) {
            dt = 0.;
            if self.track.is_some() {
                if let Some(pic) = self.outgoing.take() {
                    let _ = w.drop_image(pic);
                }
                let index = (self.turn * STEPS as f32).round() as usize % STEPS;
                self.outgoing = self.frames.get_mut(index).and_then(Option::take);
                self.exchange = SWAP;
            }
            self.track = Some(id.to_owned());
            self.turn = 0.;
            self.speed = 0.;
            self.brake = None;
            self.release(w);
            self.label = None;
        }
        if let Some(pic) = cover
            && self.label.as_ref() != Some(&pic)
        {
            self.release(w);
            self.label = Some(pic);
        }
        self.exchange = (self.exchange - dt).max(0.);
        let phase = 1. - self.exchange / SWAP;
        if self.exchange == 0.
            && let Some(pic) = self.outgoing.take()
        {
            let _ = w.drop_image(pic);
        }
        let running = playing && phase >= 0.9;
        let target = if running {
            0.19 + progress.clamp(0., 1.) * 0.205
        } else {
            0.
        };
        self.arm += (target - self.arm) * (1. - (-dt * if phase < 0.9 { 23. } else { 11. }).exp());
        if (self.arm - target).abs() < 0.0005 {
            self.arm = target;
        }
        if running {
            self.brake = None;
            self.speed += (SPEED - self.speed) * (1. - (-dt * 9.).exp());
            self.turn = (self.turn + dt * self.speed).fract();
        } else if self.turn > 0. || self.brake.is_some() {
            // Hermite stop: match the current speed and reach the upright
            // label with zero velocity. Avoid a full turn just after starting.
            let (start, elapsed, speed) = self.brake.get_or_insert((self.turn, 0., self.speed));
            *elapsed += dt;
            let distance = if *start < 0.35 { -*start } else { 1. - *start };
            let duration = 0.42 + distance.abs() * 0.95;
            let t = (*elapsed / duration).min(1.);
            self.turn = (*start + distance * ease(t) + *speed * duration * t * (1. - t).powi(2))
                .rem_euclid(1.);
            if t >= 1. {
                self.turn = 0.;
                self.speed = 0.;
                self.brake = None;
            }
        }
        if w.is_visible()
            && (running || self.exchange > 0. || self.brake.is_some() || self.arm != target)
        {
            w.request_animation_frame();
        } else {
            self.last = None;
        }
        let current = self.frame();
        let old = self.outgoing.clone();
        let arm = self.arm;
        let turn = self.turn;
        div()
            .size(px(56.))
            .flex_none()
            .overflow_hidden()
            .rounded(px(7.))
            .bg(rgb(0x161c26))
            .border_1()
            .border_color(rgba(0xffffff35))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, w, _| {
                        let at = |x: f32, y: f32| bounds.origin + point(px(x), px(y));
                        if phase < 0.64 {
                            record(w, at(24. - 52. * ease((phase - 0.23) / 0.41), 27.), old, 0.);
                        }
                        if phase > 0.51 {
                            record(
                                w,
                                at(24. + 58. * (1. - ease((phase - 0.51) / 0.43)), 27.),
                                current,
                                turn,
                            );
                        }
                        let pivot = at(47., 7.);
                        let tip = at(47. - 33. * arm.sin(), 7. + 33. * arm.cos());
                        let elbow = at(47. - 28. * arm.sin() + 1., 7. + 28. * arm.cos());
                        for (a, b, width, color) in [
                            (pivot, elbow, 3., 0x060913),
                            (pivot, elbow, 1.5, 0xdce5f2),
                            (elbow, tip, 3.8, 0x78c5ff),
                        ] {
                            let mut p = PathBuilder::stroke(px(width));
                            p.move_to(a);
                            p.line_to(b);
                            if let Ok(path) = p.build() {
                                w.paint_path(path, rgb(color));
                            }
                        }
                        circle(w, pivot, 4., 0x8999ad);
                        circle(w, pivot, 2.6, 0x344252);
                        circle(w, pivot, 1., 0xe0ecff);
                    },
                )
                .size_full(),
            )
    }
}

fn circle(w: &mut Window, center: Point<Pixels>, r: f32, color: u32) {
    let bounds = Bounds::new(center - point(px(r), px(r)), size(px(2. * r), px(2. * r)));
    w.paint_quad(quad(
        bounds,
        px(r),
        rgb(color),
        px(0.),
        transparent_black(),
        BorderStyle::Solid,
    ));
}

fn record(w: &mut Window, center: Point<Pixels>, label: Option<Arc<RenderImage>>, turn: f32) {
    circle(w, center, 23., 0x546071);
    circle(w, center, 22.4, 0x080a10);
    for i in 0..6 {
        let r = 21. - i as f32 * 1.25;
        circle(w, center, r, 0x2b303a);
        circle(w, center, r - 0.45, 0x101219);
    }
    circle(w, center, 13.8, 0x8596ad);
    if let Some(pic) = label {
        let bounds = Bounds::new(center - point(px(13.), px(13.)), size(px(26.), px(26.)));
        let _ = w.paint_image(bounds, bounds, px(13.).into(), pic, 0, false);
    }
    let (s, c) = (TAU * turn).sin_cos();
    circle(w, center + point(px(17. * s), px(-17. * c)), 0.85, 0xd0e3ff);
    circle(w, center, 1.7, 0x10131c);
    circle(w, center, 0.9, 0xe5eeff);
}
