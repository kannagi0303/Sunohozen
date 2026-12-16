//! User-initiated cover operations. Previewing never edits the song.
use crate::library::Song;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
const TYPES: &[&str] = &["jpg", "jpeg", "png", "webp", "gif"];
fn valid_name(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| TYPES.contains(&e.to_ascii_lowercase().as_str()))
        && path
            .file_name()
            .and_then(|v| v.to_str())
            .is_some_and(|v| !v.contains(':'))
}
// Recognize the native content-addressed filenames and the legacy Suno ID format.
pub fn from_suno(song: &Song, path: &Path) -> bool {
    if song
        .cloud_cover
        .as_deref()
        .is_some_and(|name| path.file_name() == Some(name.as_ref()))
    {
        return true;
    }
    let Some(stem) = path
        .file_stem()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix("suno-"))
    else {
        return false;
    };
    (stem.len() == 64 && stem.bytes().all(|b| b.is_ascii_hexdigit()))
        || (!song.id().is_empty() && stem.eq_ignore_ascii_case(song.id()))
        || stem == "suno-cover"
}
pub fn list(s: &Song) -> Vec<PathBuf> {
    if !s.local() {
        return vec![];
    }
    let mut paths: Vec<_> = fs::read_dir(s.dir.join("covers"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|kind| kind.is_file()) && valid_name(&e.path()))
        .map(|e| e.path())
        .collect();
    paths.sort_by_cached_key(|p| std::cmp::Reverse(p.metadata().and_then(|m| m.modified()).ok()));
    paths
}
fn checked(s: &Song, path: &Path) -> Result<(), String> {
    if !s.local()
        || path.parent() != Some(s.dir.join("covers").as_path())
        || !valid_name(path)
        || !path.symlink_metadata().is_ok_and(|m| m.is_file())
    {
        return Err("找不到作品內的封面檔案".into());
    }
    Ok(())
}
pub fn open_file(s: &Song, path: &Path, folder: bool) -> Result<(), String> {
    checked(s, path)?;
    open::that(if folder { path.parent().unwrap() } else { path })
        .map_err(|_| "無法開啟檔案或資料夾".into())
}
pub fn select(s: &Song, path: &Path) -> Result<(), String> {
    checked(s, path)?;
    let photo = path
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or("檔名無效")?;
    let yaml = s.dir.join("song.yaml");
    if !yaml.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err("找不到歌曲資料".into());
    }
    let changed = shared_yaml::open(yaml)
        .and_then(|f| {
            f.transaction(|tx| {
                if tx.get::<Option<String>>(&["cover"])?.flatten() != s.cover {
                    return Ok(false);
                }
                tx.set(&["cover"], photo)?;
                Ok(true)
            })
        })
        .map_err(|_| "封面設定儲存失敗，已保留原資料")?;
    if !changed {
        return Err("目前封面已由其他程式修改，請重新載入".into());
    }
    Ok(())
}
fn import(s: &Song, path: &Path) -> Result<PathBuf, String> {
    if !s.local()
        || !valid_name(path)
        || !path
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() > 0 && m.len() <= 25 * 1024 * 1024)
    {
        return Err("圖片格式無效或檔案超過 25 MB".into());
    }
    let bytes = fs::read(path).map_err(|_| "無法讀取圖片")?;
    let mut reader = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|_| "無法辨識圖片")?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map_err(|_| "無法解碼圖片")?;
    let dir = s.dir.join("covers");
    fs::create_dir_all(&dir).map_err(|_| "無法建立封面資料夾")?;
    if dir.is_symlink() {
        return Err("無法寫入連結資料夾".into());
    }
    let mut file = tempfile::NamedTempFile::new_in(&dir).map_err(|_| "無法建立暫存檔")?;
    file.write_all(&bytes).map_err(|_| "無法保存封面")?;
    let dest = dir.join(path.file_name().unwrap());
    let dest = if dest.exists() || from_suno(s, &dest) {
        dir.join(format!(
            "{}-{}.{}",
            path.file_stem().unwrap().to_string_lossy(),
            uuid::Uuid::now_v7(),
            path.extension().unwrap().to_string_lossy()
        ))
    } else {
        dest
    };
    file.persist_noclobber(&dest)
        .map_err(|_| "無法加入封面，未覆寫既有檔案")?;
    Ok(dest)
}
pub fn add(s: &Song) -> Result<Option<PathBuf>, String> {
    let Some(files) = rfd::FileDialog::new()
        .set_title("選擇封面圖片")
        .add_filter("圖片", TYPES)
        .pick_files()
    else {
        return Ok(None);
    };
    if files.len() > 50 {
        return Err("一次最多加入 50 張圖片".into());
    }
    let mut first = None;
    for (n, path) in files.iter().enumerate() {
        let dest = import(s, path).map_err(|e| format!("已加入 {n} 張，{e}"))?;
        first.get_or_insert(dest);
    }
    if let Some(p) = &first
        && s.cover_path().is_none()
    {
        select(s, p)?;
    }
    Ok(first)
}
