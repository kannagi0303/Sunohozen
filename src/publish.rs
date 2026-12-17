//! Explicit selection only. Build into a fresh folder and never replace a live site.
use crate::library::{Library, Song};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Write,
    path::Path,
};
use uuid::Uuid;
pub const OPTIONS: [&str; 13] = [
    "歌名",
    "建立日期",
    "簡介",
    "歌詞",
    "乾淨歌詞",
    "Style",
    "負向 Style",
    "Note",
    "Suno ID",
    "目前封面",
    "備選封面",
    "音訊",
    "同步時間軸",
];
#[derive(Default, Clone)]
pub struct Plan {
    pub site: bool,
    pub options: [bool; 13],
    pub confirm: bool,
}
impl Plan {
    pub fn new(site: bool) -> Self {
        let mut plan = Self {
            site,
            ..Default::default()
        };
        plan.options[0] = true;
        plan
    }
    pub fn allowed(&self, n: usize) -> bool {
        if self.site {
            matches!(n,0..=3|9..=12)
        } else {
            n <= 8
        }
    }
    pub fn toggle(&mut self, n: usize) {
        if !self.allowed(n) || self.site && n == 0 {
            return;
        }
        self.confirm = false;
        self.options[n] = !self.options[n];
        match n {
            3 if !self.options[n] => {
                self.options[4] = false;
                self.options[12] = false
            }
            4 | 12 if self.options[n] => self.options[3] = true,
            9 if !self.options[n] => self.options[10] = false,
            10 if self.options[n] => self.options[9] = true,
            _ => {}
        }
    }
    pub fn build(
        &self,
        root: &Path,
        ids: &HashSet<String>,
        folder: &Path,
    ) -> Result<String, String> {
        if !self.confirm || ids.is_empty() || !self.options.iter().any(|v| *v) {
            return Err("請確認選取作品及欄位".into());
        }
        let root = root.canonicalize().map_err(|_| "無法核對作品庫")?;
        let folder = folder.canonicalize().map_err(|_| "無法開啟輸出位置")?;
        if folder.starts_with(&root) {
            return Err("請將輸出位置設於作品庫之外".into());
        }
        let lib = Library::load(&root).map_err(|_| "無法載入作品庫")?;
        let selected: Vec<_> = lib.songs.iter().filter(|s| ids.contains(&s.uid)).collect();
        if selected.len() != ids.len() {
            return Err("部分作品已變更，請重新選取".into());
        }
        let name = format!("Suno-{}", Uuid::now_v7());
        if !self.site {
            let md = selected
                .iter()
                .map(|s| self.markdown(s))
                .collect::<Vec<_>>()
                .join("\n\n---\n\n");
            let mut file =
                tempfile::NamedTempFile::new_in(&folder).map_err(|_| "無法建立 Markdown")?;
            file.write_all(md.as_bytes())
                .map_err(|_| "無法寫入 Markdown")?;
            file.persist_noclobber(folder.join(format!("{name}.md")))
                .map_err(|_| "無法保存 Markdown")?;
            return Ok(format!("已保存 {name}.md"));
        }
        let tmp = tempfile::Builder::new()
            .prefix(".site-")
            .tempdir_in(&folder)
            .map_err(|_| "無法建立網站暫存目錄")?;
        let dest = tmp.path();
        let mut songs = HashMap::new();
        for s in selected {
            songs.insert(
                s.uid.clone(),
                self.public_song(s, dest)
                    .map_err(|_| "無法準備公開媒體，已中止網站輸出")?,
            );
        }
        let mut children: HashMap<_, Vec<_>> = HashMap::new();
        let mut nested = HashSet::new();
        for g in &lib.groups {
            if !ids.contains(&g.primary_uid) {
                continue;
            }
            for m in &g.members {
                if ids.contains(&m.uid) {
                    children.entry(g.primary_uid.as_str()).or_default().push(m);
                    nested.insert(&m.uid);
                }
            }
        }
        fn branches(
            id: &str,
            children: &HashMap<&str, Vec<&crate::library::Member>>,
            songs: &mut HashMap<String, Value>,
            depth: usize,
        ) -> Result<Vec<Value>, String> {
            if depth > 40 {
                return Err("版本樹層級過深".into());
            }
            let mut result = vec![];
            for m in children.get(id).into_iter().flatten() {
                let song = songs.remove(&m.uid).ok_or("版本關係衝突")?;
                let variants = branches(&m.uid, children, songs, depth + 1)?;
                result.push(json!({"kind":m.kind,"label":m.label,"song":song,"variants":variants}));
            }
            Ok(result)
        }
        let mut works = vec![];
        for s in &lib.songs {
            if nested.contains(&s.uid) {
                continue;
            }
            if let Some(primary) = songs.remove(&s.uid) {
                let variants = branches(&s.uid, &children, &mut songs, 0)?;
                works.push(json!({"primary":primary,"variants":variants}))
            }
        }
        if !songs.is_empty() {
            return Err("家族資料異常，未輸出".into());
        }
        let save = || -> std::io::Result<()> {
            fs::create_dir(dest.join("assets"))?;
            fs::create_dir(dest.join("data"))?;
            fs::write(
                dest.join("index.html"),
                include_bytes!("../site/template/index.html"),
            )?;
            fs::write(
                dest.join("assets/app.js"),
                include_bytes!("../site/template/assets/app.js"),
            )?;
            fs::write(
                dest.join("assets/app.css"),
                include_bytes!("../site/template/assets/app.css"),
            )?;
            fs::write(
                dest.join("data/library.json"),
                serde_json::to_vec(&json!({"works":works}))?,
            )?;
            fs::rename(dest, folder.join(&name))
        };
        save().map_err(|_| "網站寫入失敗，既有網站未變更")?;
        Ok(format!("已產生網站資料夾 {name}"))
    }
    fn markdown(&self, s: &Song) -> String {
        let mut parts = vec![];
        let lyric = if self.options[4] {
            crate::lyrics::clean(&s.lyric)
        } else {
            s.lyric.clone()
        };
        for (n, value) in [
            s.display_name(),
            s.date(),
            s.display_caption(),
            &lyric,
            "",
            &s.style,
            &s.negative_style,
            &s.note,
            s.id(),
        ]
        .into_iter()
        .enumerate()
        {
            if !self.options[n] || value.is_empty() {
                continue;
            }
            parts.push(if n == 0 {
                format!("# {value}")
            } else {
                format!("## {}\n\n{value}", OPTIONS[n])
            })
        }
        parts.join("\n\n")
    }
    fn public_song(&self, s: &Song, dest: &Path) -> std::io::Result<Value> {
        let o = self.options;
        let dir = dest.join("media").join(&s.uid);
        let mut covers = vec![];
        let mut cover = None;
        let mut audio = None;
        let selected = s.cover_path();
        if o[9] {
            for path in crate::gallery::list(s) {
                let current = selected.as_ref() == Some(&path);
                if !current && !o[10] {
                    continue;
                }
                if !path.canonicalize()?.starts_with(s.dir.canonicalize()?) {
                    return Err(std::io::ErrorKind::InvalidInput.into());
                }
                fs::create_dir_all(&dir)?;
                let filename = format!("cover-{}.jpg", covers.len() + 1);
                let image = image::open(path).map_err(std::io::Error::other)?;
                image
                    .to_rgb8()
                    .save(dir.join(&filename))
                    .map_err(std::io::Error::other)?;
                let src = format!("media/{}/{filename}", s.uid);
                if current {
                    cover = Some(src.clone())
                }
                covers.push(json!({"src":src,"selected":current}));
            }
        }
        if o[11]
            && let Some(path) = &s.audio
        {
            if !path.canonicalize()?.starts_with(s.dir.canonicalize()?) {
                return Err(std::io::ErrorKind::InvalidInput.into());
            }
            fs::create_dir_all(&dir)?;
            let name = if path
                .extension()
                .unwrap_or_default()
                .eq_ignore_ascii_case("flac")
            {
                "audio.flac"
            } else if path
                .extension()
                .is_some_and(|v| v.eq_ignore_ascii_case("wav"))
            {
                "audio.wav"
            } else if path
                .extension()
                .is_some_and(|v| v.eq_ignore_ascii_case("m4a"))
            {
                "audio.m4a"
            } else {
                "audio.mp3"
            };
            fs::copy(path, dir.join(name))?;
            audio = Some(format!("media/{}/{name}", s.uid));
        }
        let mut lines = vec![];
        if o[3] && o[12] {
            for (n, pieces) in s.timeline.0.iter().enumerate() {
                let Some(start) = s.timeline.start(n) else {
                    continue;
                };
                let mut end = start;
                let mut words = vec![];
                for p in pieces.iter().filter(|p| p.start.is_finite()) {
                    end = end.max(p.end);
                    words.push(json!({"text":p.text,"start_s":p.start,"end_s":p.end}));
                }
                let text = pieces.iter().map(|p| p.text.as_str()).collect::<String>();
                lines.push(json!({"text":text,"words":words,"start_s":start,"end_s":end}));
            }
        }
        let timing = (!lines.is_empty()).then(|| json!({"lines":lines}));
        Ok(
            json!({"uid":s.uid,"title":s.display_name(),"created_at":if o[1]{s.date()}else{""},"caption":if o[2]{s.display_caption()}else{""},"lyric":if o[3]{&s.lyric}else{""},"lyrics_timing":timing,"cover":cover,"covers":covers,"audio":audio}),
        )
    }
}
