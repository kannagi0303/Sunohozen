use super::*;
use crate::settings::AudioFormat;
use std::path::Path;
use tempfile::NamedTempFile;
mod flac;

fn request(id: &str, format: AudioFormat, confirm: bool) -> Value {
    let mut a = json!({"id":id,"format":format.source()});
    if confirm {
        a["confirm"] = json!(true);
    }
    a
}
impl Session {
    pub fn check_unlock(&mut self, id: &str) -> Result<bool, String> {
        // A format-independent entitlement check. Never confirm or fetch media.
        if !self.available.contains("audio-download") {
            return Err("帳號未提供下載".into());
        }
        let reply = self.invoke("audio-download", json!({"id":id,"format":"mp3"}))?;
        check_reply(&reply)
    }
    fn audio_url(
        &mut self,
        id: &str,
        format: AudioFormat,
        confirm: bool,
    ) -> Result<Option<String>, String> {
        if !self.available.contains("audio-download") {
            return Err("帳號未提供下載，請至設定重新連結 Suno 並確認下載權限".into());
        }
        if format == AudioFormat::M4a && !self.m4a_download {
            return Err("M4aUnavailable".into());
        }
        for attempt in 0..4 {
            let reply = self
                .invoke(
                    "audio-download",
                    request(id, format, confirm && attempt == 0),
                )
                .map_err(|message| {
                    if confirm {
                        format!("{message}。解鎖結果未確認，請先檢查額度，不會自動重送")
                    } else {
                        message
                    }
                })?;
            if reply["status"] == "requires_credit" || reply["requires_credit"] == true {
                if confirm {
                    return Err("尚未確認解鎖，請檢查額度".into());
                }
                return Ok(None);
            }
            if reply["status"] == "processing" {
                std::thread::sleep(Duration::from_secs(2));
                continue;
            }
            let url = reply["url"]
                .as_str()
                .ok_or("官方未提供音訊，請確認下載權限")?;
            return Ok(Some(url.to_owned()));
        }
        Err("官方仍在準備音訊，稍後請重新查詢下載".into())
    }
    pub fn download(
        &mut self,
        dir: &Path,
        id: &str,
        format: AudioFormat,
        confirm: bool,
        unlocked: &mut Option<bool>,
        usage_changed: impl FnOnce(super::account::Summary),
        progress: impl Fn(String),
    ) -> Result<(), String> {
        let audio = dir.join("audio");
        if !dir.join("song.yaml").is_file() {
            return Err("請先備份作品資料".into());
        }
        std::fs::create_dir_all(&audio).map_err(|_| "無法建立音訊資料夾")?;
        let target = audio.join(format!("suno.{}", format.label().to_ascii_lowercase()));
        if target.exists() {
            return Err("ExistingAudio".into());
        }
        let mut temp = NamedTempFile::new_in(&audio).map_err(|_| "無法建立音訊暫存")?;
        let client = Client::builder()
            .timeout(Duration::from_secs(300))
            .redirect(Policy::none())
            .build()
            .map_err(|_| "無法建立下載連線")?;
        let url = self.audio_url(id, format, confirm);
        // A confirmation can consume credit even when audio preparation or transfer fails.
        if confirm && let Some(usage) = self.refresh_download_usage() {
            usage_changed(usage);
        }
        let url = url?;
        *unlocked = Some(url.is_some());
        let Some(url) = url else { return Ok(()) };
        progress("連線中".into());
        let mut response = media::get(&client, url.parse().map_err(|_| "下載網址無效")?, true)?;
        let total = response.content_length();
        let limit = 1024 * 1024 * 1024;
        use std::io::Write;
        if total.is_some_and(|n| n > limit) {
            return Err("音訊過大".into());
        }
        let mut buf = vec![0; 128 * 1024];
        let mut len = 0u64;
        let mut last = None;
        loop {
            let n = response
                .read(&mut buf)
                .map_err(|_| "下載中斷，請先確認解鎖狀態")?;
            if n == 0 {
                break;
            }
            len += n as u64;
            if len > limit {
                return Err("音訊過大".into());
            }
            temp.write_all(&buf[..n]).map_err(|_| "寫入音訊失敗")?;
            if last.is_none_or(|t: std::time::Instant| t.elapsed() >= Duration::from_millis(100)) {
                progress(match total.filter(|t| *t > 0) {
                    Some(t) => format!("下載 {}%", (len * 100 / t).min(100)),
                    None => format!("{:.1} MiB", len as f64 / 1048576.),
                });
                last = Some(std::time::Instant::now());
            }
        }
        if total.is_some_and(|n| n != len) {
            return Err("音訊傳輸不完整".into());
        }
        if !(45..=limit).contains(&len) {
            return Err("音訊大小異常".into());
        }
        save_audio(temp, &target, format, &progress)
    }
}

fn save_audio(
    temp: NamedTempFile,
    target: &Path,
    format: AudioFormat,
    progress: &impl Fn(String),
) -> Result<(), String> {
    if format == AudioFormat::Flac {
        progress("轉檔中".into());
        return flac::convert(temp.path(), target, progress);
    }
    progress("驗證中".into());
    let mut head = [0; 12];
    std::fs::File::open(temp.path())
        .and_then(|mut file| file.read_exact(&mut head))
        .map_err(|_| "InvalidAudio")?;
    let valid = match format {
        AudioFormat::Wav => head.starts_with(b"RIFF") && &head[8..] == b"WAVE",
        AudioFormat::M4a => &head[4..8] == b"ftyp",
        AudioFormat::Mp3 => head.starts_with(b"ID3") || (head[0] == 0xff && head[1] & 0xe6 == 0xe2),
        AudioFormat::Flac => unreachable!(),
    };
    if !valid || crate::audio_check::verify(temp.path(), &|| false).is_err() {
        return Err("InvalidAudio".into());
    }
    temp.as_file().sync_all().map_err(|_| "寫入音訊失敗")?;
    temp.persist_noclobber(target)
        .map_err(|_| "無法保存音訊，既有檔案保留")?;
    Ok(())
}

const NEED_DOWNLOAD: &str =
    "目前連結缺少 download 權限。請至設定按「重新連結或切換帳號」，用原帳號授權下載後再查詢";
pub(super) fn failure(result: &Value) -> &'static str {
    // Never forward server text or signed URLs to the UI.
    let body = result.to_string().to_ascii_lowercase();
    if body.contains("download scope")
        || (body.contains("insufficient_scope") && body.contains("download"))
    {
        return NEED_DOWNLOAD;
    }
    for (code, hint) in [
        ("quota_exhausted", "下載額度已用完"),
        ("plan_required", "目前方案不支援此下載功能"),
        ("daily_limit_exceeded", "已達今日下載上限"),
        ("rate_limited", "查詢過於頻繁，請稍後再試"),
        ("invalid_asset", "Suno 找不到可下載的作品"),
        ("format_unsupported", "FormatUnavailable"),
        ("invalid_format", "FormatUnavailable"),
        ("no_permission", "目前帳號無權下載這首作品"),
        (
            "insufficient_scope",
            "目前授權範圍不足，請在設定中重新連結 Suno",
        ),
    ] {
        if body.contains(code) {
            return hint;
        }
    }
    "Suno 拒絕下載查詢，未提供可辨識的原因"
}
fn check_reply(reply: &Value) -> Result<bool, String> {
    if reply["status"] == "requires_credit" || reply["requires_credit"] == true {
        return Ok(false);
    }
    if reply["url"].as_str().is_some_and(|u| !u.is_empty()) {
        return Ok(true);
    }
    Err("無法確認下載權限".into())
}
