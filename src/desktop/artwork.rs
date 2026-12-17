use super::*;
use crate::{library::Song, suno::media};
use gpui_component::{Icon, avatar::Avatar};
use std::sync::{Arc, LazyLock};

#[derive(Clone, Hash)]
enum Preview {
    Local(std::path::PathBuf),
    Avatar(String),
    Cover(String),
}

// Keep requests in the existing Suno transport. The GPUI asset cache owns only
// the decoded preview for this session, never a file in the collection.
impl Asset for Preview {
    type Source = Self;
    type Output = Option<Arc<RenderImage>>;
    fn load(source: Self, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        static LIMIT: smol::lock::Semaphore = smol::lock::Semaphore::new(4);
        static CLIENT: LazyLock<Option<reqwest::blocking::Client>> =
            LazyLock::new(media::image_client);
        async move {
            let _permit = LIMIT.acquire().await;
            smol::unblock(move || {
                let (original, size) = match source {
                    Self::Local(path) => (image::open(path).ok()?, 512),
                    Self::Avatar(url) => (media::avatar(CLIENT.as_ref()?, &url)?, 128),
                    Self::Cover(url) => (media::cover(CLIENT.as_ref()?, &url)?, 512),
                };
                let mut pixels = original.thumbnail(size, size).into_rgba8();
                for pixel in pixels.pixels_mut() {
                    pixel.0.swap(0, 2);
                }
                Some(Arc::new(RenderImage::new([image::Frame::new(pixels)])))
            })
            .await
        }
    }
}

impl Collection {
    pub(super) fn avatar(&self, window: &mut Window, cx: &mut App) -> Avatar {
        let summary = self.summary.borrow();
        let profile = summary.profile.as_ref();
        let image = profile
            .and_then(|p| p.avatar_url.as_ref())
            .filter(|_| !self.config.offline)
            .and_then(|url| window.use_asset::<Preview>(&Preview::Avatar(url.clone()), cx))
            .flatten();
        Avatar::new()
            .placeholder(Icon::new(IconName::User))
            .when_some(profile, |el, p| el.name(p.display_name.clone()))
            .when_some(image, |el, pic| el.src(pic))
    }

    pub(super) fn art(&self, song: &Song, side: Pixels) -> Artwork {
        Artwork {
            path: song.cover_path(),
            remote: song
                .preview_cover()
                .filter(|_| !self.config.offline)
                .map(str::to_owned),
            side,
            card: false,
        }
    }
}

#[derive(IntoElement)]
pub(super) struct Artwork {
    path: Option<std::path::PathBuf>,
    remote: Option<String>,
    side: Pixels,
    card: bool,
}
impl Artwork {
    pub(super) fn card(mut self) -> Self {
        self.card = true;
        self
    }
    pub(super) fn image(&self, window: &mut Window, cx: &mut App) -> Option<Arc<RenderImage>> {
        if let Some(path) = &self.path
            && let Some(pic) = window.use_asset::<Preview>(&Preview::Local(path.clone()), cx)?
        {
            return Some(pic);
        }
        window.use_asset::<Preview>(&Preview::Cover(self.remote.clone()?), cx)?
    }
}
impl RenderOnce for Artwork {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let source = self.image(window, cx).map(ImageSource::from);

        div()
            .relative()
            .size(self.side)
            .flex_shrink_0()
            .rounded_md()
            .when(self.card, |el| el.rounded_t(px(10.)).rounded_b_none())
            .overflow_hidden()
            .bg(rgb(0x192430))
            .flex()
            .items_center()
            .justify_center()
            .map(|el| match source {
                Some(image) => el.child(
                    img(image)
                        .size_full()
                        .rounded_md()
                        .when(self.card, |el| el.rounded_t(px(10.)).rounded_b_none())
                        .object_fit(ObjectFit::Cover),
                ),
                None => el.child(Icon::new(IconName::Music).large()),
            })
    }
}
