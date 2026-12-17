use crate::lyrics::Timeline;
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Song {
    pub uid: String,
    pub title: String,
    pub suno: Option<Source>,
    pub caption: String,
    pub generation_prompt: String,
    pub lyric: String,
    pub style: String,
    pub negative_style: String,
    pub cover: Option<String>,
    #[serde(skip)]
    pub cloud_cover: Option<String>,
    #[serde(skip)]
    pub dir: PathBuf,
    #[serde(skip)]
    pub audio: Option<PathBuf>,
    #[serde(skip)]
    pub official_audio: bool,
    #[serde(skip)]
    pub local_duration: Option<f64>,
    #[serde(skip)]
    pub note: String,
    #[serde(skip)]
    pub timeline: Timeline,
    #[serde(skip)]
    pub insights: serde_json::Value,
    #[serde(skip)]
    pub legacy_timing: bool,
    #[serde(skip)]
    pub preview: Option<crate::catalog::Preview>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Source {
    pub id: String,
    pub created_at: String,
}

impl Song {
    pub fn display_caption(&self) -> &str {
        if !self.caption.is_empty()
            && self.insights["legacy_prompt"].as_str() == Some(&self.caption)
        {
            ""
        } else {
            &self.caption
        }
    }
    pub fn date(&self) -> &str {
        self.suno.as_ref().map_or("", |s| &s.created_at)
    }
    pub fn id(&self) -> &str {
        self.suno.as_ref().map_or("", |s| &s.id)
    }
    pub fn cover_path(&self) -> Option<PathBuf> {
        let name = self.cover.as_ref().or(self.cloud_cover.as_ref())?.as_str();
        (Path::new(name).file_name()?.to_str()? == name && !name.contains(':'))
            .then(|| self.dir.join("covers").join(name))
    }
}
#[derive(Deserialize, serde::Serialize, Clone, PartialEq, Default)]
pub struct Group {
    pub uid: String,
    pub primary_uid: String,
    pub members: Vec<Member>,
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, serde_json::Value>,
}
#[derive(Deserialize, serde::Serialize, Clone, PartialEq, Default)]
pub struct Member {
    pub uid: String,
    pub kind: String,
    #[serde(default)]
    pub label: String,
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, serde_json::Value>,
}
#[derive(Default)]
pub struct Library {
    pub songs: Vec<Song>,
    pub families: Vec<Vec<(usize, String)>>,
    pub warnings: usize,
    pub(crate) issues: Vec<PathBuf>,
    pub groups: Vec<Group>,
}

fn folders(path: &Path) -> io::Result<Vec<PathBuf>> {
    let mut paths = vec![];
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        if entry.file_type()?.is_dir()
            && uuid::Uuid::parse_str(&entry.file_name().to_string_lossy()).is_ok()
        {
            paths.push(entry.path());
        }
    }
    paths.sort();
    Ok(paths)
}

fn audio(dir: &Path, id: &str) -> (Option<PathBuf>, bool) {
    let mut official = false;
    let path = fs::read_dir(dir.join("audio"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let kind = match p.extension()?.to_str()?.to_ascii_lowercase().as_str() {
                "flac" if p.ends_with("suno.flac") => 3,
                "flac" => 2,
                "mp3" | "m4a" => 1,
                "wav" => 1,
                _ => return None,
            };
            if !e.file_type().ok()?.is_file() {
                return None;
            }
            let meta = e.metadata().ok()?;
            if meta.len() == 0 {
                return None;
            }
            if !id.is_empty()
                && p.file_stem().and_then(|v| v.to_str()).is_some_and(|name| {
                    name.eq_ignore_ascii_case(id) || name.eq_ignore_ascii_case("suno")
                })
            {
                official = true
            }
            Some((kind, meta.modified().ok(), p))
        })
        .max()
        .map(|(_, _, p)| p);
    (path, official)
}

fn yaml<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_saphyr::from_str(&fs::read_to_string(path).ok()?).ok()
}

impl Library {
    pub fn load(root: &Path) -> io::Result<Self> {
        let mut lib = Self::default();
        for dir in folders(&root.join(crate::paths::SONGS))? {
            let Some(mut s) = yaml::<Song>(&dir.join("song.yaml")) else {
                lib.issues.push(dir.join("song.yaml"));
                continue;
            };
            let uid = dir.file_name().unwrap().to_string_lossy();
            if !s.uid.is_empty() && s.uid != uid {
                lib.issues.push(dir.join("song.yaml"));
                continue;
            }
            s.uid = uid.into_owned();
            (s.audio, s.official_audio) = audio(&dir, s.id());
            s.cloud_cover = fs::read(dir.join("source/cloud-cover.json"))
                .ok()
                .and_then(|b| serde_json::from_slice::<String>(&b).ok())
                .filter(|name| {
                    name.starts_with("suno-")
                        && !name.contains(['/', '\\', ':'])
                        && dir.join("covers").join(name).is_file()
                });
            s.legacy_timing = dir.join("lyrics-timing.json").is_file();
            s.note = fs::read_to_string(dir.join("note.md")).unwrap_or_default();
            if s.lyric.trim().is_empty()
                && let Ok(raw) = fs::read(dir.join("source/first-lyrics.json"))
            {
                match serde_json::from_slice::<serde_json::Value>(&raw) {
                    Ok(v) if v["id"] == s.id() && v["metadata"]["lyrics"].is_string() => {
                        s.lyric = v["metadata"]["lyrics"].as_str().unwrap_or_default().into()
                    }
                    _ => lib.issues.push(dir.join("source/first-lyrics.json")),
                }
            }
            if let Ok(raw) = fs::read(dir.join("source/alignment.json")) {
                match Timeline::parse(&raw, s.id()) {
                    Some(t) => s.timeline = t,
                    None => lib.issues.push(dir.join("source/alignment.json")),
                }
            }
            s.insights = crate::backup::insights::load(&dir, s.id());
            if s.generation_prompt.is_empty()
                && let Some(prompt) = s.insights["legacy_prompt"].as_str()
            {
                s.generation_prompt = prompt.to_owned();
            }
            s.dir = dir;
            lib.songs.push(s);
        }
        lib.songs
            .sort_by(|a, b| b.date().cmp(a.date()).then(b.uid.cmp(&a.uid)));
        let ids: HashMap<_, _> = lib
            .songs
            .iter()
            .enumerate()
            .map(|(i, s)| (s.uid.as_str(), i))
            .collect();
        let mut edges = vec![vec![]; ids.len()];
        let mut children = HashSet::new();
        if root.join(crate::paths::GROUPS).try_exists()? {
            for dir in folders(&root.join(crate::paths::GROUPS))? {
                let Some(g) = yaml::<Group>(&dir.join("group.yaml")) else {
                    lib.issues.push(dir.join("group.yaml"));
                    continue;
                };
                let Some(&parent) = ids.get(g.primary_uid.as_str()) else {
                    lib.issues.push(dir.join("group.yaml"));
                    continue;
                };
                if dir.file_name().and_then(|n| n.to_str()) != Some(g.uid.as_str()) {
                    lib.issues.push(dir.join("group.yaml"));
                    continue;
                }
                lib.groups.push(g.clone());
                for m in g.members {
                    if let Some(&child) = ids.get(m.uid.as_str()) {
                        if !children.insert(child) {
                            lib.issues.push(dir.join("group.yaml"));
                            continue;
                        }
                        let kind = if m.kind == "language" {
                            "語言"
                        } else {
                            "風格"
                        };
                        edges[parent].push((child, format!("{kind} {}", m.label)));
                    } else {
                        lib.issues.push(dir.join("group.yaml"))
                    }
                }
            }
        }
        let mut seen = HashSet::new();
        for root in (0..ids.len())
            .filter(|i| !children.contains(i))
            .chain(0..ids.len())
        {
            if seen.contains(&root) {
                continue;
            }
            if children.contains(&root) {
                lib.issues.push(lib.songs[root].dir.join("song.yaml"))
            }
            let mut stack = vec![(root, String::new(), 0)];
            let mut family = vec![];
            while let Some((i, label, depth)) = stack.pop() {
                if !seen.insert(i) {
                    continue;
                }
                family.push((i, format!("{}{label}", "  ".repeat(depth))));
                stack.extend(
                    edges[i]
                        .iter()
                        .rev()
                        .map(|(j, l)| (*j, l.clone(), depth + 1)),
                );
            }
            lib.families.push(family);
        }
        lib.warnings = lib.issues.len();
        Ok(lib)
    }
}
