use super::*;
use std::{path::Path, process::Command};
use tempfile::NamedTempFile;

fn ffmpeg(bin: &Path) -> Command {
    let mut c = Command::new(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c.args([
        "-nostdin",
        "-v",
        "error",
        "-xerror",
        "-protocol_whitelist",
        "file,pipe",
    ]);
    c
}
fn convert(
    bin: &Path,
    wav: &Path,
    target: &Path,
    progress: &impl Fn(String),
) -> Result<(), String> {
    let tmp = NamedTempFile::new_in(target.parent().ok_or("找不到音訊資料夾")?)
        .map_err(|_| "無法建立轉檔暫存")?;
    let run = ffmpeg(bin)
        .args(["-f", "wav", "-i"])
        .arg(wav)
        .args([
            "-map",
            "0:a:0",
            "-map_metadata",
            "-1",
            "-c:a",
            "flac",
            "-compression_level",
            "12",
            "-f",
            "flac",
            "-y",
        ])
        .arg(tmp.path())
        .output()
        .map_err(|_| "無法啟動 FFmpeg")?;
    if !run.status.success() {
        return Err("WAV 轉檔失敗".into());
    }
    progress("驗證中".into());
    let hash = |file: &Path, fmt: &str| -> Result<Vec<u8>, String> {
        let r = ffmpeg(bin)
            .args(["-f", fmt, "-i"])
            .arg(file)
            .args([
                "-map",
                "0:a:0",
                "-c:a",
                "pcm_s32le",
                "-f",
                "hash",
                "-hash",
                "sha256",
                "pipe:1",
            ])
            .output()
            .map_err(|_| "音訊驗證失敗")?;
        if !r.status.success() || !r.stdout.starts_with(b"SHA256=") {
            return Err("音訊驗證失敗".into());
        }
        Ok(r.stdout)
    };
    if hash(wav, "wav")? != hash(tmp.path(), "flac")? {
        return Err("無法無損保存此 WAV，已中止".into());
    }
    tmp.as_file().sync_all().map_err(|_| "寫入失敗")?;
    tmp.persist_noclobber(target)
        .map_err(|_| "無法保存 FLAC，既有檔案保留")?;
    Ok(())
}
fn request(id: &str, confirm: bool) -> Value {
    let mut a = json!({"id":id,"format":"wav"});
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
    fn wav_url(&mut self, id: &str, confirm: bool) -> Result<Option<String>, String> {
        if !self.available.contains("audio-download") {
            return Err("帳號未提供下載，請至設定重新連結 Suno 並確認下載權限".into());
        }
        for attempt in 0..4 {
            let reply = self
                .invoke("audio-download", request(id, confirm && attempt == 0))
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
                .ok_or("官方未提供 WAV，請確認下載權限")?;
            return Ok(Some(url.to_owned()));
        }
        Err("官方仍在準備 WAV，稍後請重新查詢下載".into())
    }
    pub fn download(
        &mut self,
        dir: &Path,
        id: &str,
        confirm: bool,
        unlocked: &mut Option<bool>,
        progress: impl Fn(String),
    ) -> Result<(), String> {
        let bin = crate::paths::root()
            .map_err(|_| "找不到程式目錄")?
            .join("Data/Tools/ffmpeg/ffmpeg.exe");
        if !ffmpeg(&bin)
            .arg("-version")
            .output()
            .is_ok_and(|o| o.status.success())
        {
            return Err("缺少 Data/Tools/ffmpeg/ffmpeg.exe，未送出下載".into());
        }
        let audio = dir.join("audio");
        if !dir.join("song.yaml").is_file() {
            return Err("請先備份作品資料".into());
        }
        std::fs::create_dir_all(&audio).map_err(|_| "無法建立音訊資料夾")?;
        let target = audio.join("suno.flac");
        if target.exists() {
            return Err("已有官方 FLAC，未重複下載".into());
        }
        let mut wav = NamedTempFile::new_in(&audio).map_err(|_| "無法建立音訊暫存")?;
        let client = Client::builder()
            .timeout(Duration::from_secs(300))
            .redirect(Policy::none())
            .build()
            .map_err(|_| "無法建立下載連線")?;
        let url = self.wav_url(id, confirm)?;
        *unlocked = Some(url.is_some());
        let Some(url) = url else { return Ok(()) };
        progress("連線中".into());
        let mut response = media::get(&client, url.parse().map_err(|_| "下載網址無效")?, true)?;
        let total = response.content_length();
        let limit = 1024 * 1024 * 1024;
        use std::io::Write;
        if total.is_some_and(|n| n > limit) {
            return Err("WAV 過大".into());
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
                return Err("WAV 過大".into());
            }
            wav.write_all(&buf[..n]).map_err(|_| "寫入 WAV 失敗")?;
            if last.is_none_or(|t: std::time::Instant| t.elapsed() >= Duration::from_millis(100)) {
                progress(match total.filter(|t| *t > 0) {
                    Some(t) => format!("下載 {}%", (len * 100 / t).min(100)),
                    None => format!("{:.1} MiB", len as f64 / 1048576.),
                });
                last = Some(std::time::Instant::now());
            }
        }
        if total.is_some_and(|n| n != len) {
            return Err("WAV 傳輸不完整".into());
        }
        if !(45..=limit).contains(&len) {
            return Err("WAV 大小異常".into());
        }
        progress("轉檔中".into());
        convert(&bin, wav.path(), &target, &progress)?;
        Ok(())
    }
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
        ("format_unsupported", "此作品不支援 WAV 下載"),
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
