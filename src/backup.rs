pub mod insights;
use crate::{library::Library, lyrics::Timeline};
use serde_json::{Value, json};
use std::{fs, io::Write, path::Path};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Comparison {
    pub cover: &'static str,
    pub lyrics: &'static str,
}
pub fn compare(dir: &Path, id: &str, image: Option<&[u8]>, words: Option<&Value>) -> Comparison {
    let source = dir.join("source");
    let selected = fs::read(source.join("cloud-cover.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<String>(&b).ok())
        .filter(|name| name.starts_with("suno-") && !name.contains(['/', '\\', ':']))
        .and_then(|name| fs::read(dir.join("covers").join(name)).ok());
    let cover = match (selected.as_deref(), image) {
        (_, None) => "無法比對",
        (None, _) => "待備份",
        (Some(a), Some(b)) if a == b => "已備份",
        _ => "可更新",
    };
    let local = fs::read(source.join("alignment.json"))
        .ok()
        .and_then(|b| Timeline::parse(&b, id))
        .filter(|t| !t.0.is_empty());
    let remote = words
        .and_then(|w| Timeline::parse(w.to_string().as_bytes(), id))
        .filter(|t| !t.0.is_empty());
    let lyrics = match (local, remote) {
        (_, None) => "無法比對",
        (None, _) => "待備份",
        (Some(a), Some(b)) if a.0 == b.0 => "已備份",
        _ => "可更新",
    };
    Comparison { cover, lyrics }
}

fn safe_payload(value: &Value) -> bool {
    match value {
        Value::Object(o) => o.iter().all(|(key, v)| {
            !matches!(
                key.to_ascii_lowercase().as_str(),
                "authorization"
                    | "access_token"
                    | "refresh_token"
                    | "token"
                    | "cookie"
                    | "client_secret"
                    | "signed_url"
                    | "download_url"
            ) && safe_payload(v)
        }),
        Value::Array(a) => a.iter().all(safe_payload),
        Value::String(s) => {
            !s.to_lowercase().starts_with("bearer ") && !(s.contains("://") && s.contains('?'))
        }
        _ => true,
    }
}
fn create(path: &Path, data: &Value) -> std::io::Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    serde_json::to_writer_pretty(&mut file, data)?;
    file.flush()?;
    file.as_file().sync_all()?;
    file.persist_noclobber(path)?;
    Ok(())
}
pub fn store_alignment(dir: &Path, id: &str, data: &Value) -> Result<String, String> {
    if data["audio_id"] != id || id.is_empty() || !safe_payload(data) {
        return Err("時間軸來源不符，未變更收藏".into());
    }
    match data["status"].as_str() {
        Some("processing") => return Err("Suno 正在處理時間軸，請稍後按「更新時間軸」重試".into()),
        Some("unavailable") => return Err("Suno 目前無法提供此曲的時間軸".into()),
        _ => {}
    }
    let timeline = Timeline::parse(data.to_string().as_bytes(), id)
        .ok_or("官方時間軸格式無效，已保留原資料")?;
    if timeline.0.is_empty() {
        return Err("官方已處理完成，但沒有可同步的歌詞片段".into());
    }
    let source = dir.join("source");
    let target = source.join("alignment.json");
    let previous = match fs::read(&target) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err("無法讀取原時間軸".into()),
    };
    if previous
        .as_deref()
        .and_then(|b| Timeline::parse(b, id))
        .is_some_and(|old| old.0 == timeline.0)
    {
        return Ok("動態歌詞已備份，內容相同".into());
    }
    let write = || -> std::io::Result<()> {
        fs::create_dir_all(&source)?;
        let Some(old) = previous else {
            return create(&target, data);
        };

        let mut archived = tempfile::NamedTempFile::new_in(&source)?;
        archived.write_all(&old)?;
        archived.persist_noclobber(source.join(format!("alignment-{}.json", Uuid::now_v7())))?;
        let mut file = tempfile::NamedTempFile::new_in(&source)?;
        serde_json::to_writer_pretty(&mut file, data)?;
        file.as_file().sync_all()?;
        if fs::read(&target)? != old {
            return Err(std::io::ErrorKind::AlreadyExists.into());
        }
        file.persist(&target)?;
        Ok(())
    };
    write().map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            "時間軸檔案已變更，未覆寫"
        } else {
            "無法保存時間軸"
        }
    })?;
    Ok(format!("已取得新版時間軸，共 {} 行", timeline.0.len()))
}
pub fn store_with_list(
    root: &Path,
    id: &str,
    raw: &Value,
    alignment: Option<&Value>,
    listed: Option<&crate::suno::Metadata>,
) -> Result<String, String> {
    let caption = crate::suno::caption(raw).or_else(|| listed?.caption.as_deref());
    let prompt = crate::suno::generation_prompt(raw)
        .filter(|v| !v.trim().is_empty())
        .or_else(|| listed?.generation_prompt());
    if Uuid::parse_str(id).is_err()
        || raw["id"] != id
        || !safe_payload(raw)
        || !safe_payload(&json!([caption, prompt]))
    {
        return Err("來源識別不符或含臨時授權資料，未寫入".into());
    }
    let songs = root.join(crate::paths::SONGS);
    fs::create_dir_all(&songs).map_err(|_| "無法建立作品庫")?;
    let _lock = crate::paths::write_lock(root)?;
    let lib = Library::load(root).map_err(|_| "無法核對作品庫")?;
    let existing = lib.songs.iter().find(|s| s.id().eq_ignore_ascii_case(id));
    let prompt = existing
        .map(|s| s.generation_prompt.as_str())
        .filter(|v| !v.trim().is_empty())
        .or(prompt);
    let folder = if let Some(song) = existing {
        song.dir.clone()
    } else {
        if lib.warnings != 0 {
            return Err("作品庫有讀取警告，為避免重複備份已停止新增".into());
        }
        let uid = Uuid::now_v7().to_string();
        let stage = tempfile::Builder::new()
            .prefix(".pending-")
            .tempdir_in(&songs)
            .map_err(|_| "無法建立暫存目錄")?;
        let dir = stage.path();
        let m = &raw["metadata"];
        let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
        let data = json!({"uid":uid,"title":text(&raw["title"]),"suno":{"id":id,"created_at":text(&raw["created_at"])},
            "lyric":text(&m["lyrics"]),"caption":caption.unwrap_or_default(),"generation_prompt":prompt.unwrap_or_default(),"style":text(&m["style"]),"negative_style":text(&m["negative_style"])});
        let dest = songs.join(&uid);
        let write = || -> std::io::Result<()> {
            for name in ["source", "covers", "audio"] {
                fs::create_dir(dir.join(name))?
            }
            create(&dir.join("source/audio-retrieve.json"), raw)?;
            fs::write(
                dir.join("song.yaml"),
                serde_saphyr::to_string(&data).map_err(std::io::Error::other)?,
            )?;
            fs::write(dir.join("note.md"), "")?;
            fs::rename(dir, &dest)
        };
        write().map_err(|_| "作品資料寫入失敗，未發佈暫存內容")?;
        dest
    };
    let source = folder.join("source");
    if existing.is_some() {
        let snapshot = source.join("audio-retrieve.json");
        if !snapshot.try_exists().map_err(|_| "無法核對來源快照")? {
            fs::create_dir_all(&source)
                .and_then(|_| create(&snapshot, raw))
                .map_err(|_| "無法新增來源快照，已保留舊資料")?;
        }
    }
    if let Some(song) = existing {
        let yaml = song.dir.join("song.yaml");
        if yaml.is_symlink() {
            return Err("無法補入連結檔案".into());
        }
        shared_yaml::open(yaml)
            .and_then(|file| {
                file.tx(|tx| {
                    for (field, key) in [
                        ("caption", caption),
                        ("generation_prompt", prompt),
                        ("style", raw["metadata"]["style"].as_str()),
                        ("negative_style", raw["metadata"]["negative_style"].as_str()),
                    ] {
                        if let Some(value) = key.filter(|v| !v.trim().is_empty())
                            && tx
                                .get::<Option<String>>(&[field])?
                                .flatten()
                                .is_none_or(|v| v.trim().is_empty())
                        {
                            tx.set(&[field], value)?;
                        }
                    }
                    Ok(())
                })
            })
            .map_err(|_| "無法補入缺少的作品文字")?;
    }
    let mut outcome = if existing.is_some() {
        "已保留既有收藏"
    } else {
        "已備份作品資料，尚未下載音訊"
    }
    .to_owned();
    if existing.is_some_and(|s| s.lyric.trim().is_empty())
        && raw["metadata"]["lyrics"]
            .as_str()
            .is_some_and(|l| !l.trim().is_empty())
    {
        fs::create_dir_all(&source)
            .and_then(|_| create(&source.join("first-lyrics.json"), raw))
            .map_err(|_| "無法新增首次歌詞快照，已保留舊資料")?;
        outcome.push_str("，已補入首次歌詞");
    }
    if let Some(a) = alignment
        .filter(|a| safe_payload(a) && Timeline::parse(a.to_string().as_bytes(), id).is_some())
    {
        match store_alignment(&folder, id, a) {
            Ok(msg) => {
                outcome.push('，');
                outcome.push_str(&msg)
            }
            Err(err) => {
                outcome.push('，');
                outcome.push_str(&err)
            }
        }
    }
    if !source.join("alignment.json").exists() {
        outcome.push_str("，尚無有效時間軸")
    }
    Ok(outcome)
}

pub fn save_images(
    root: &Path,
    id: &str,
    urls: &[String],
    mut fetch: impl FnMut(&str) -> Option<Vec<u8>>,
) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let lib = Library::load(root).map_err(|_| "無法核對作品")?;
    let s = lib
        .songs
        .iter()
        .find(|s| s.id().eq_ignore_ascii_case(id))
        .ok_or("找不到作品")?;
    let dir = s.dir.join("covers");
    if dir.is_symlink() {
        return Err("不支援連結資料夾".into());
    }
    fs::create_dir_all(&dir).map_err(|_| "無法建立封面資料夾")?;
    let mut files = vec![];
    let mut missed = 0;
    for url in urls {
        let Some(bytes) = fetch(url) else {
            missed += 1;
            continue;
        };
        let Some(ext) = image::guess_format(&bytes).ok().and_then(|fmt| match fmt {
            image::ImageFormat::Jpeg => Some("jpg"),
            image::ImageFormat::Png => Some("png"),
            image::ImageFormat::WebP => Some("webp"),
            image::ImageFormat::Gif => Some("gif"),
            _ => None,
        }) else {
            missed += 1;
            continue;
        };
        if crate::suno::media::decode_cover(&bytes).is_none() {
            missed += 1;
            continue;
        }
        let path = dir.join(format!("suno-{:x}.{ext}", Sha256::digest(&bytes)));
        if files.contains(&path) {
            continue;
        }
        if path.is_symlink() {
            missed += 1;
            continue;
        }
        if path.exists() {
            if fs::read(&path).ok().as_ref() != Some(&bytes) {
                missed += 1;
                continue;
            }
        } else {
            let mut file = tempfile::NamedTempFile::new_in(&dir).map_err(|_| "封面寫入失敗")?;
            file.write_all(&bytes)
                .and_then(|_| file.as_file().sync_all())
                .map_err(|_| "封面寫入失敗")?;
            file.persist_noclobber(&path).map_err(|_| "封面已異動")?;
        }
        files.push(path);
        // Suno lists the full-size cover first, then a smaller fallback.
        break;
    }
    if let Some(first) = files.first() {
        let source = s.dir.join("source");
        let save = || -> std::io::Result<()> {
            fs::create_dir_all(&source)?;
            let mut tmp = tempfile::NamedTempFile::new_in(&source)?;
            serde_json::to_writer(&mut tmp, &first.file_name().unwrap().to_string_lossy())?;
            tmp.as_file().sync_all()?;
            tmp.persist(source.join("cloud-cover.json"))?;
            Ok(())
        };
        save().map_err(|_| "無法記錄雲端使用封面")?;
    }
    Ok(format!(
        "。已保存 {} 張不同封面，未取得 {missed} 張",
        files.len()
    ))
}
