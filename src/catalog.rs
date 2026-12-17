use crate::{
    library::{Library, Song, Source},
    suno::Item,
};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Status {
    Cloud,
    Partial,
    Ready,
    Changed,
    Local,
}
impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cloud => "雲端",
            Self::Ready => "已備份",
            Self::Partial => "部分備份",
            Self::Local => "僅本機",
            Self::Changed => "有異動",
        }
    }
}
pub struct Preview {
    pub cover: Option<String>,
    pub duration: f64,
}
pub struct DetailText<'a> {
    pub caption: &'a str,
    pub placeholder: &'static str,
    pub prompt: &'a str,
}
impl Song {
    pub fn detail_text<'a>(&'a self, items: &'a [Item]) -> DetailText<'a> {
        let metadata = items
            .iter()
            .find(|v| !self.id().is_empty() && v.id.eq_ignore_ascii_case(self.id()))
            .and_then(|v| v.metadata.as_ref());
        let remote = metadata.and_then(|v| v.caption.as_deref());
        let caption = self.display_caption();
        DetailText {
            caption: if caption.trim().is_empty() {
                remote.unwrap_or_default()
            } else {
                caption
            },
            placeholder: if remote.is_none() && !self.id().is_empty() {
                "未取得說明"
            } else {
                "尚無說明"
            },
            prompt: if self.generation_prompt.trim().is_empty() {
                metadata
                    .and_then(|m| m.generation_prompt())
                    .unwrap_or_default()
            } else {
                &self.generation_prompt
            },
        }
    }
    pub fn preview_cover(&self) -> Option<&str> {
        self.preview.as_ref()?.cover.as_deref()
    }
    pub fn key(&self) -> String {
        if self.id().is_empty() {
            self.uid.clone()
        } else {
            format!("suno:{}", self.id().to_ascii_lowercase())
        }
    }
    pub fn local(&self) -> bool {
        !self.dir.as_os_str().is_empty()
    }
    pub fn display_name(&self) -> &str {
        if self.title.trim().is_empty() {
            "未命名作品"
        } else {
            &self.title
        }
    }
}
impl Library {
    pub fn merge(&mut self, items: &[Item], complete: bool) -> Vec<Status> {
        for song in &mut self.songs {
            song.preview = None;
        }
        let mut states: Vec<_> = self
            .songs
            .iter()
            .map(|s| {
                if s.id().is_empty() || complete {
                    Status::Local
                } else {
                    coverage(s)
                }
            })
            .collect();
        let mut index: HashMap<String, usize> = self
            .songs
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.id().is_empty())
            .map(|(i, s)| (s.id().to_ascii_lowercase(), i))
            .collect();
        for item in items {
            let id = item.id.to_ascii_lowercase();
            if id.is_empty() {
                continue;
            }
            let preview = |local_cover: bool| Preview {
                cover: if local_cover {
                    None
                } else {
                    item.cover_url().map(str::to_owned)
                },
                duration: item
                    .metadata
                    .as_ref()
                    .and_then(|m| m.duration)
                    .filter(|v| v.is_finite() && *v > 0.)
                    .unwrap_or_default(),
            };
            if let Some(&i) = index.get(&id) {
                let s = &mut self.songs[i];
                if s.local() {
                    let local_cover = s.cover_path().is_some_and(|p| p.is_file());
                    if s.audio.is_none() || !local_cover {
                        s.preview = Some(preview(local_cover));
                    }
                    states[i] = if s.caption.trim().is_empty()
                        && item
                            .metadata
                            .as_ref()
                            .and_then(|m| m.caption.as_deref())
                            .is_some_and(|c| !c.trim().is_empty())
                    {
                        Status::Changed
                    } else {
                        coverage(s)
                    };
                }
            } else {
                let i = self.songs.len();
                index.insert(id, i);
                let m = item.metadata.as_ref();
                self.songs.push(Song {
                    preview: Some(preview(false)),
                    caption: m.and_then(|m| m.caption.clone()).unwrap_or_default(),
                    generation_prompt: m
                        .and_then(|m| m.generation_prompt())
                        .unwrap_or_default()
                        .to_owned(),
                    style: m.and_then(|m| m.style.clone()).unwrap_or_default(),
                    negative_style: m.and_then(|m| m.negative_style.clone()).unwrap_or_default(),
                    title: item.title.clone(),
                    suno: Some(Source {
                        id: item.id.clone(),
                        created_at: item.created_at.clone(),
                    }),
                    ..Default::default()
                });
                self.families.push(vec![(i, String::new())]);
                states.push(Status::Cloud);
            }
        }
        self.families
            .sort_by(|a, b| self.songs[b[0].0].date().cmp(self.songs[a[0].0].date()));
        states
    }
}
fn coverage(s: &Song) -> Status {
    if s.audio.is_some()
        && s.cover_path().is_some_and(|p| p.is_file())
        && !s.lyric.trim().is_empty()
    {
        Status::Ready
    } else {
        Status::Partial
    }
}
