//! Only explicit local edits are accepted. The Suno source snapshot stays immutable.
use crate::library::{Library, Song};
use std::{fs, io::Write, path::Path};
use uuid::Uuid;
pub const FIELDS: [&str; 8] = [
    "歌名",
    "建立日期",
    "Suno ID",
    "說明",
    "Style",
    "負向 Style",
    "完整歌詞",
    "Note",
];
type Values = [String; 8];
pub fn candidates<'a>(
    lib: &'a Library,
    incoming: &Song,
) -> impl Iterator<Item = (usize, &'a Song)> {
    let normalize = |s: &str| {
        s.trim()
            .chars()
            .map(|c| match c {
                '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap(),
                '　' => ' ',
                _ => c,
            })
            .collect::<String>()
            .to_lowercase()
    };
    let title = normalize(&incoming.title);
    lib.songs.iter().enumerate().filter(move |(_, s)| {
        !title.is_empty() && s.local() && s.id().is_empty() && normalize(&s.title) == title
    })
}
fn values(s: &Song) -> Values {
    [
        s.title.clone(),
        s.date().into(),
        s.id().into(),
        s.display_caption().to_owned(),
        s.style.clone(),
        s.negative_style.clone(),
        s.lyric.clone(),
        s.note.clone(),
    ]
}
#[derive(Default)]
pub struct Draft {
    pub uid: String,
    pub original: Values,
    pub values: Values,
    pub note: bool,
    pub review: bool,
    pub discard: bool,
}
impl Draft {
    pub fn start(s: &Song, note: bool) -> Self {
        let original = values(s);
        Self {
            uid: s.uid.clone(),
            values: original.clone(),
            original,
            note,
            ..Default::default()
        }
    }
    pub fn editable(&self, j: usize) -> bool {
        self.note == (j == 7) && (j != 2 || self.original[j].trim().is_empty())
    }
    pub fn save(&self, root: &Path) -> Result<(String, String), String> {
        if !self.review {
            return Err("請先確認變更".into());
        }
        let mut v = self.values.clone();
        for i in [0, 1, 2] {
            if v[i] != self.original[i] {
                v[i] = v[i].trim().to_owned()
            }
        }
        if !v[2].is_empty() && v[2] != self.original[2] {
            v[2] = Uuid::parse_str(&v[2])
                .map_err(|_| "請填入有效的 Suno ID")?
                .to_string();
        }
        if (0..8).any(|i| !self.editable(i) && v[i] != self.original[i]) {
            return Err("來源識別或非編輯欄位不可改寫".into());
        }
        let songs = root.join(crate::paths::SONGS);
        fs::create_dir_all(&songs).map_err(|_| "無法開啟作品庫")?;
        let _lock = crate::paths::write_lock(root)?;
        let lib = Library::load(root).map_err(|_| "無法核對作品庫")?;
        if !v[2].is_empty()
            && let Some(s) = lib
                .songs
                .iter()
                .find(|s| s.uid != self.uid && s.id().eq_ignore_ascii_case(&v[2]))
        {
            return Ok((s.key(), "已有相同 Suno ID，已開啟原作品，未寫入變更".into()));
        }
        if lib.warnings > 0 && (self.uid.is_empty() || v[2] != self.original[2]) {
            return Err("作品庫有讀取警告，無法確認是否重複".into());
        }
        if self.uid.is_empty() {
            let uid = Uuid::now_v7().to_string();
            let stage = tempfile::Builder::new()
                .prefix(".new-")
                .tempdir_in(&songs)
                .map_err(|_| "無法建立暫存作品")?;
            let data = serde_json::json!({"uid":uid,"title":v[0],"suno":{"created_at":v[1],"id":v[2]},"caption":v[3],"style":v[4],"negative_style":v[5],"lyric":v[6]});
            let text = serde_saphyr::to_string(&data).map_err(|_| "資料格式無效")?;
            let create = || -> std::io::Result<()> {
                for name in ["audio", "covers", "source"] {
                    fs::create_dir(stage.path().join(name))?
                }
                fs::write(stage.path().join("song.yaml"), text)?;
                fs::write(stage.path().join("note.md"), "")?;
                fs::rename(stage.path(), songs.join(&uid))
            };
            create().map_err(|_| "新增本機作品失敗")?;
            return Ok((
                if v[2].is_empty() {
                    uid
                } else {
                    format!("suno:{}", v[2])
                },
                "已新增本機作品".into(),
            ));
        }
        let s = lib
            .songs
            .iter()
            .find(|s| s.uid == self.uid)
            .ok_or("找不到原作品")?;
        let before = values(s);
        let conflict = "檔案已由其他工作修改，保留磁碟內容，請重新開啟編輯";
        if (0..8).any(|j| v[j] != self.original[j] && before[j] != self.original[j]) {
            return Err(conflict.into());
        }
        if self.note {
            let target = s.dir.join("note.md");
            if target.is_symlink() {
                return Err("不支援連結的筆記".into());
            }
            let mut file =
                tempfile::NamedTempFile::new_in(&s.dir).map_err(|_| "無法建立筆記暫存")?;
            file.write_all(v[7].as_bytes())
                .and_then(|_| file.as_file().sync_all())
                .map_err(|_| "暫存筆記失敗")?;
            if target.try_exists().map_err(|_| conflict)? {
                if fs::read_to_string(&target).map_err(|_| conflict)? != self.original[7] {
                    return Err(conflict.into());
                }
                file.persist(target).map_err(|_| "筆記寫入失敗")?;
            } else {
                if !self.original[7].is_empty() {
                    return Err(conflict.into());
                }
                file.persist_noclobber(target).map_err(|_| conflict)?;
            }
        } else {
            let target = s.dir.join("song.yaml");
            if target.is_symlink() || !target.is_file() {
                return Err(conflict.into());
            }
            let fields: [&[&str]; 7] = [
                &["title"],
                &["suno", "created_at"],
                &["suno", "id"],
                &["caption"],
                &["style"],
                &["negative_style"],
                &["lyric"],
            ];
            let ok = shared_yaml::open(target)
                .and_then(|f| {
                    f.transaction(|tx| {
                        for (n, path) in fields.iter().enumerate() {
                            if v[n] == self.original[n] {
                                continue;
                            }
                            let disk = tx
                                .get::<Option<String>>(path)?
                                .flatten()
                                .unwrap_or_default();
                            if n == 3
                                && disk == s.caption
                                && s.display_caption() == self.original[n]
                            {
                                continue;
                            }
                            if disk != self.original[n]
                                && !(n == 6
                                    && disk.trim().is_empty()
                                    && s.lyric == self.original[n])
                            {
                                return Ok(false);
                            }
                        }
                        for (n, path) in fields.iter().enumerate() {
                            if v[n] != self.original[n] {
                                tx.set(path, &v[n])?
                            }
                        }
                        Ok(true)
                    })
                })
                .map_err(|_| "無法保存作品欄位，已保留原檔")?;
            if !ok {
                return Err(conflict.into());
            }
        }
        Ok((
            if v[2].is_empty() {
                s.uid.clone()
            } else {
                format!("suno:{}", v[2].to_ascii_lowercase())
            },
            "已保存本機變更".into(),
        ))
    }
}
