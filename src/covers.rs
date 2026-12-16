use eframe::egui::{self, Color32, ColorImage, Rect, TextureHandle};

pub enum CoverFit {
    Card(Rect),
    Square,
    Contain,
}
use std::{collections::HashMap, path::PathBuf, sync::mpsc};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
};

// Match the original thumbnail identity, including file length and modification time.
fn thumbnail(path: &Path) -> Option<PathBuf> {
    let dir = path.parent()?.parent()?;
    let uid = dir.file_name()?.to_str()?;
    let file = path.file_name()?.to_str()?;
    let meta = path.metadata().ok()?;
    let mut hash = DefaultHasher::new();
    uid.hash(&mut hash);
    file.hash(&mut hash);
    meta.len().hash(&mut hash);
    meta.modified().ok().hash(&mut hash);
    (360u32, 360u32).hash(&mut hash);
    let cached = dir
        .parent()?
        .parent()?
        .join("Data/Cache/cover-thumbnails")
        .join(uid)
        .join(format!("{:016x}.png", hash.finish()));
    cached.is_file().then_some(cached)
}
fn decode(path: &Path) -> Option<ColorImage> {
    let image = thumbnail(path)
        .and_then(|p| image::open(p).ok())
        .or_else(|| image::open(path).ok())?;
    Some(pixels(image))
}
fn pixels(image: image::DynamicImage) -> ColorImage {
    let rgba = if image.width().max(image.height()) <= 420 {
        image.into_rgba8()
    } else {
        image.thumbnail(420, 420).into_rgba8()
    };
    ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], &rgba)
}
#[derive(Clone, Eq, PartialEq, Hash)]
enum Key {
    File(PathBuf),
    Cloud(String),
}
struct Avatar {
    url: String,
    texture: Option<TextureHandle>,
    pending: mpsc::Receiver<Option<ColorImage>>,
    retry: std::time::Instant,
}
pub struct Covers {
    avatar: Option<Avatar>,
    queue: mpsc::Sender<Key>,
    remote: mpsc::Sender<Key>,
    ready: mpsc::Receiver<(Key, Option<ColorImage>)>,
    cache: HashMap<Key, Option<TextureHandle>>,
}
impl Covers {
    pub fn new(ctx: egui::Context) -> Self {
        let (queue, work) = mpsc::channel::<Key>();
        let (remote, images) = mpsc::channel::<Key>();
        let (done, ready) = mpsc::channel();
        let work = std::sync::Arc::new(std::sync::Mutex::new(work));
        let images = std::sync::Arc::new(std::sync::Mutex::new(images));
        for j in 0..7 {
            let work = if j < 4 { &work } else { &images };
            let (work, done, ctx) = (work.clone(), done.clone(), ctx.clone());
            std::thread::spawn(move || {
                let mut client = None;
                loop {
                    let Ok(path) = work.lock().unwrap().recv() else {
                        break;
                    };
                    let image = match &path {
                        Key::File(path) => decode(path),
                        Key::Cloud(url) => {
                            let c = client.get_or_insert_with(crate::suno::media::image_client);
                            c.as_ref()
                                .and_then(|c| crate::suno::media::cover(c, url))
                                .map(pixels)
                        }
                    };
                    if done.send((path, image)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
        }
        Self {
            avatar: None,
            queue,
            remote,
            ready,
            cache: HashMap::new(),
        }
    }
    pub fn prime(&mut self, ctx: &egui::Context, lib: &crate::library::Library, cols: u8) {
        self.cache.retain(|_, v| v.is_some());
        let limit = if cols == 0 { 15 } else { usize::from(cols) * 3 };
        for path in lib
            .families
            .iter()
            .take(limit)
            .filter_map(|f| lib.songs[f[0].0].cover_path())
            .filter(|path| path.is_file())
        {
            let path = Key::File(path);
            if self.cache.contains_key(&path) {
                continue;
            }
            self.cache.insert(path.clone(), None);
            let _ = self.queue.send(path);
        }
        // First paint waits only for the visible batch, with a bounded startup budget.
        let until = std::time::Instant::now() + std::time::Duration::from_millis(180);
        while self
            .cache
            .iter()
            .any(|(k, v)| matches!(k, Key::File(_)) && v.is_none())
        {
            let Ok((path, pixels)) = self
                .ready
                .recv_timeout(until.saturating_duration_since(std::time::Instant::now()))
            else {
                break;
            };
            self.receive(ctx, path, pixels);
        }
    }
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((path, pixels)) = self.ready.try_recv() {
            self.receive(ctx, path, pixels);
        }
    }
    fn receive(&mut self, ctx: &egui::Context, key: Key, pixels: Option<ColorImage>) {
        if let Some(texture) = self.cache.get_mut(&key) {
            *texture = pixels.map(|p| ctx.load_texture("cover", p, Default::default()));
        }
    }
    pub fn paint_avatar(&mut self, p: &egui::Painter, r: Rect, url: &str, online: bool) -> bool {
        if !crate::suno::media::trusted(url) {
            return false;
        }
        if self.avatar.as_ref().is_some_and(|a| a.url != url) {
            self.avatar = None;
        }
        if online
            && self
                .avatar
                .as_ref()
                .is_none_or(|a| a.texture.is_none() && std::time::Instant::now() >= a.retry)
        {
            let (send, pending) = mpsc::channel();
            let ctx = p.ctx().clone();
            let source = url.to_owned();
            std::thread::spawn(move || {
                let result = crate::suno::media::image_client()
                    .and_then(|client| crate::suno::media::avatar(&client, &source))
                    .map(|img| pixels(img.thumbnail(160, 160)));
                let _ = send.send(result);
                ctx.request_repaint();
            });
            self.avatar = Some(Avatar {
                url: url.to_owned(),
                texture: None,
                pending,
                retry: std::time::Instant::now() + std::time::Duration::from_secs(60),
            });
        }
        let Some(a) = &mut self.avatar else {
            return false;
        };
        if let Ok(Some(image)) = a.pending.try_recv() {
            a.texture = Some(p.ctx().load_texture(
                "profile-avatar",
                image,
                egui::TextureOptions::LINEAR,
            ));
        }
        let Some(tex) = &a.texture else { return false };
        let size = tex.size_vec2();
        let uv = Rect::from_center_size(
            egui::pos2(0.5, 0.5),
            egui::Vec2::splat(size.min_elem()) / size,
        );
        p.add(
            egui::epaint::RectShape::filled(r, crate::style::capsule(r), Color32::WHITE)
                .with_texture(tex.id(), uv),
        );
        true
    }
    pub fn clear_remote(&mut self) {
        self.avatar = None;
        self.cache.retain(|key, _| matches!(key, Key::File(_)))
    }
    pub fn paint(
        &mut self,
        p: &egui::Painter,
        r: Rect,
        path: Option<PathBuf>,
        remote: Option<&str>,
        fit: CoverFit,
    ) -> Option<crate::glass::Source> {
        if !p.clip_rect().intersects(r) {
            return None;
        }
        p.rect_filled(r, 7., Color32::from_gray(42));
        let key = remote
            .map(|u| Key::Cloud(u.to_owned()))
            .or_else(|| path.map(Key::File));
        let texture = key.and_then(|k| {
            self.cache
                .entry(k.clone())
                .or_insert_with(|| {
                    let q = match k {
                        Key::File(_) => &self.queue,
                        Key::Cloud(_) => &self.remote,
                    };
                    let _ = q.send(k);
                    None
                })
                .as_ref()
        });
        if let Some(tex) = texture {
            let size = tex.size_vec2();
            let r = if matches!(fit, CoverFit::Contain) {
                Rect::from_center_size(r.center(), size * (r.size() / size).min_elem())
            } else {
                r
            };
            let uv = (size / r.size()).min_elem() * r.size() / size;
            let uv = Rect::from_center_size(egui::pos2(0.5, 0.5), uv);
            let source = crate::glass::Source {
                texture: tex.id(),
                bounds: r,
                uv,
            };
            if let CoverFit::Card(card) = fit {
                source.card(&p.with_clip_rect(p.clip_rect().intersect(r)), card);
            } else {
                let radius = if matches!(fit, CoverFit::Square) {
                    8
                } else {
                    0
                };
                p.add(
                    egui::epaint::RectShape::filled(r, radius, Color32::WHITE)
                        .with_texture(tex.id(), uv),
                );
            }
            Some(source)
        } else {
            p.text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                "♪",
                egui::FontId::proportional(28.),
                Color32::GRAY,
            );
            None
        }
    }
}
