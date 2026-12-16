//! Latest safe fields alongside the immutable first audio-retrieve snapshot.
use super::{Library, safe_payload};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub fn fields(song: &Value) -> Value {
    let mut out = json!({"observed":crate::suno::account::now()});
    for name in [
        "model",
        "type",
        "max_mode",
        "vocal_gender",
        "controls",
        "duration",
        "instrumental",
        "play_count",
        "like_count",
        "comment_count",
        "cover_audio_id",
        "extend_audio_id",
        "mashup_clip_ids",
        "reference_audio_ids",
        "visibility",
        "can_remix",
        "publish_pending",
        "liked",
        "downloaded",
        "origin",
        "workspace_id",
        "status",
    ] {
        let key = if name == "status" {
            "clip_status"
        } else {
            name
        };
        let v = if song[name].is_null() {
            &song["metadata"][name]
        } else {
            &song[name]
        };
        if !v.is_null() && safe_payload(v) && !v.to_string().contains("://") {
            out[key] = v.clone();
        }
    }
    out
}
fn merge(to: &mut Value, from: &Value) {
    if let Some(map) = from.as_object() {
        for (k, v) in map {
            if !v.is_null() {
                to[k] = v.clone();
            }
        }
    }
}
fn read(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}
pub fn load(dir: &Path, id: &str) -> Value {
    let mut data = json!({});
    if id.is_empty() {
        return data;
    }
    let source = dir.join("source");
    if let Some(v) = read(&source.join("audio-retrieve.json"))
        && v["id"] == id
    {
        data = fields(&v);
        if crate::suno::caption(&v).is_none()
            && let Some(prompt) = crate::suno::generation_prompt(&v)
        {
            data["legacy_prompt"] = json!(prompt);
        }
        data["observed"] = json!(0);
    }
    if let Some(mut v) = read(&source.join("insights.json"))
        && v["id"] == id
    {
        if let Some(a) = v["analysis"].as_object_mut() {
            a.remove("beats");
        }
        merge(&mut data, &v);
    }
    data
}
pub fn combined(song: &crate::library::Song, items: &[crate::suno::Item]) -> Value {
    let mut data = song.insights.clone();
    if !song.id().is_empty()
        && let Some(item) = items
            .iter()
            .find(|item| item.id.eq_ignore_ascii_case(song.id()))
    {
        if item.details["observed"].as_u64().unwrap_or(0) > data["observed"].as_u64().unwrap_or(0) {
            merge(&mut data, &item.details);
        } else if let Some(map) = item.details.as_object() {
            for (k, v) in map {
                if data[k].is_null() {
                    data[k] = v.clone();
                }
            }
        }
    }
    data
}
fn update(path: &Path, id: &str, song: &Value, analysis: Option<&Value>) -> Result<String, String> {
    if song["id"] != id || id.is_empty() || path.is_symlink() {
        return Err("作品來源不符".into());
    }
    let mut data = if path.try_exists().map_err(|_| "無法核對分析資料")? {
        let old = read(path).ok_or("既有分析無法讀取，已保留原檔")?;
        if old["id"] != id {
            return Err("分析來源不符，已保留原檔".into());
        }
        old
    } else {
        json!({"id":id})
    };
    if !data["analysis"].is_null() && !data["analysis"].is_object() {
        return Err("既有分析格式不符，保留原檔".into());
    }
    merge(&mut data, &fields(song));
    let mut status = "未取得";
    if let Some(a) = analysis
        && a["audio_id"] == id
        && safe_payload(a)
        && !a.to_string().contains("://")
    {
        status = match a["status"].as_str() {
            Some("processing") => "處理中",
            Some("complete") => "已完成",
            Some("unavailable") => "無法分析",
            _ => "未取得",
        };
        if matches!(a["status"].as_str(), Some("processing" | "complete")) {
            for name in [
                "bpm",
                "key",
                "time_signature",
                "duration_s",
                "beats",
                "sections",
                "terms",
                "labels",
            ] {
                let v = &a[name];
                if !v.is_null()
                    && !v.as_array().is_some_and(Vec::is_empty)
                    && !v.as_object().is_some_and(serde_json::Map::is_empty)
                {
                    data["analysis"][name] = v.clone();
                }
            }
        }
    }
    if let Some(beats) = data["analysis"]["beats"].as_array() {
        data["beat_count"] = json!(beats.len());
    }
    data["analysis_status"] = json!(status);
    if !safe_payload(&data) {
        return Err("分析資料不適合保存".into());
    }
    let save = || -> std::io::Result<()> {
        let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
        serde_json::to_writer(&mut tmp, &data)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    };
    save().map_err(|_| "分析資料寫入失敗")?;
    Ok(format!(
        "作品資訊已更新，音樂分析{status}{}",
        if status == "處理中" {
            "，稍後可再次備份補齊"
        } else {
            ""
        }
    ))
}
pub fn save(
    root: &Path,
    id: &str,
    song: &Value,
    analysis: Option<&Value>,
) -> Result<String, String> {
    let _lock = crate::paths::write_lock(root)?;
    let lib = Library::load(root).map_err(|_| "無法核對備份")?;
    let dir = lib
        .songs
        .iter()
        .find(|s| s.id() == id)
        .ok_or("找不到對應的本機作品")?
        .dir
        .join("source");
    if dir.is_symlink() {
        return Err("無法寫入連結資料夾".into());
    }
    fs::create_dir_all(&dir).map_err(|_| "無法建立來源目錄")?;
    update(&dir.join("insights.json"), id, song, analysis)
}
pub fn sections(data: &Value) -> Vec<(f64, String)> {
    let mut parts: Vec<_> = data["analysis"]["sections"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let start = ["start_s", "start", "time_s"]
                .iter()
                .find_map(|k| s[*k].as_f64())?;
            (start >= 0.).then(|| (start, s["label"].as_str().unwrap_or("段落").to_owned()))
        })
        .collect();
    parts.sort_by(|a, b| a.0.total_cmp(&b.0));
    parts.dedup_by(|a, b| a.0 == b.0);
    parts
}
