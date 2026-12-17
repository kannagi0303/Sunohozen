//! The application owns the path and the GPUI event loop. No disk reads during render.
use gpui::{App, Global};
use localeyaml::{Event, I18n, Scope};

struct Languages(I18n);
impl Global for Languages {}

pub(super) fn lang<'a>(cx: &'a App, section: &'static str) -> Scope<'a> {
    cx.global::<Languages>().0.scope(section)
}

pub(super) fn init(cx: &mut App) {
    let mut i18n = I18n::system(&[
        ("zh-TW", include_str!("locales/zh-TW.yaml")),
        ("ja-JP", include_str!("locales/ja-JP.yaml")),
    ])
    .expect("Invalid embedded translations");
    if let Ok(root) = crate::paths::root() {
        let path = root.join(concat!(env!("CARGO_BIN_NAME"), ".lang"));
        let (tx, rx) = smol::channel::bounded(1);
        if i18n
            .watch(path, move |event| match event {
                Event::Updated => {
                    let _ = tx.try_send(());
                }
                Event::Stopped => eprintln!("Language watcher stopped"),
                Event::Invalid => eprintln!("Invalid language file, keeping previous translations"),
            })
            .is_ok()
        {
            cx.spawn(async move |cx| {
                while rx.recv().await.is_ok() {
                    cx.update(|cx| cx.refresh_windows());
                }
            })
            .detach();
        } else {
            eprintln!("Could not open language file");
        }
    }
    cx.set_global(Languages(i18n));
}

pub(super) fn download_stage(cx: &App, stage: &str) -> String {
    let t = lang(cx, "Song.Download");
    if let Some(percent) = stage
        .strip_prefix("下載 ")
        .and_then(|s| s.strip_suffix('%'))
    {
        t.format("Downloading", "Get {percent}%", &[("percent", percent)])
    } else {
        t.text(source(stage))
    }
}

// Translate display labels at the boundary. Keep stored values and comparison tokens intact.
pub(super) fn source(value: &str) -> &str {
    match value {
        "歌名" => "Title",
        "建立日期" => "Created",
        "簡介" => "Caption",
        "說明" => "Description",
        "歌詞" => "Lyrics",
        "完整歌詞" => "Full lyrics",
        "乾淨歌詞" => "Clean lyrics",
        "負向 Style" => "Excluded styles",
        "目前封面" => "Current cover",
        "備選封面" => "Other covers",
        "音訊" => "Audio",
        "同步時間軸" => "Lyric timing",
        "可更新" => "Update available",
        "無法比對" => "Unavailable",
        "相同" => "Unchanged",
        "已備份" => "Backed up",
        "待備份" => "Not backed up",
        "順序" => "In order",
        "亂序" => "Shuffle",
        "不循環" => "Repeat off",
        "全部循環" => "Repeat all",
        "單曲循環" => "Repeat one",
        "雲端" => "Cloud",
        "部分備份" => "Partial backup",
        "僅本機" => "Local only",
        "有異動" => "Changed",
        "處理中" => "Processing",
        "已完成" => "Complete",
        "無法分析" => "Unavailable",
        "未取得" => "No data",
        "未取得說明" => "Caption unavailable",
        "尚無說明" => "No caption",
        "準備中" => "Preparing",
        "連線中" => "Connecting",
        "轉檔中" => "Encoding",
        "驗證中" => "Verifying",
        _ => value,
    }
}

pub(super) fn permission(words: Scope<'_>, scope: &str, fallback: &str) -> String {
    match scope {
        "api:v0" => words.key("ApiAccess", "Access the Suno API"),
        "library:read" => words.key("ReadLibrary", "Read your library, song details and lyrics"),
        "library:search" => words.key("SearchLibrary", "Search your library"),
        "profile:read" => words.key("ReadProfile", "Read account information"),
        "offline_access" => words.key("RenewAccess", "Stay signed in and renew access"),
        "download" => words.key(
            "DownloadPermission",
            "Download songs after confirming each credit charge",
        ),
        _ => fallback.to_owned(),
    }
}

// Keep backend messages and user data outside the translation key space.
pub(super) fn notice(cx: &App, message: &str) -> String {
    match message {
        "AudioSaved" => lang(cx, "Notification.Download").key("AudioSaved", "Audio saved."),
        "ExistingAudio" => lang(cx, "Notification.Download")
            .key("ExistingAudio", "Audio already exists. Download skipped."),
        "M4aUnavailable" => lang(cx, "Notification.Download").key(
            "M4aUnavailable",
            "Suno does not offer M4A through this connection. Choose another format in Settings.",
        ),
        "FormatUnavailable" => lang(cx, "Notification.Download").key(
            "FormatUnavailable",
            "This format is unavailable for this song.",
        ),
        "InvalidAudio" => lang(cx, "Notification.Download").key(
            "InvalidAudio",
            "Audio verification failed. The file was not saved.",
        ),
        "ApplyListFirst" | "請先套用新清單，再進行作品操作" => {
            lang(cx, "Notification.Library").key("ApplyListFirst", "Apply the new list first.")
        }
        "ReconnectAndRetry" | "請先連結 Suno，再回到作品重試" => {
            lang(cx, "Notification.Account")
                .key("ReconnectAndRetry", "Connect to Suno, then try again.")
        }
        "BackupFirst" | "請先備份作品資料" => {
            lang(cx, "Notification.Backup").key("BackupFirst", "Back up the song details first.")
        }
        "ConnectFirst" | "請先連結 Suno" => {
            lang(cx, "Notification.Account").key("ConnectFirst", "Connect to Suno first.")
        }
        "OpenLibraryFailed" | "無法開啟作品庫" => {
            lang(cx, "Notification.Library").key("OpenLibraryFailed", "Cannot open the library.")
        }
        "AlreadyRunning" => lang(cx, "Notification.Library").key(
            "AlreadyRunning",
            "Sunohozen is already running in this folder.",
        ),
        "SavedReloadFailed" => lang(cx, "Notification.Library").key(
            "SavedReloadFailed",
            "Saved, but the library could not be reloaded. Reopen the app before editing again.",
        ),
        "ReadLibraryFailed" | "無法讀取作品庫" => {
            lang(cx, "Notification.Library").key("ReadLibraryFailed", "Cannot read the library.")
        }
        "Disconnected" | "已解除本機連結" => {
            lang(cx, "Notification.Account").key("Disconnected", "Disconnected from this device.")
        }
        "FamilySaved" | "已保存家族" => {
            lang(cx, "Notification.Family").key("FamilySaved", "Family saved.")
        }
        "ReselectSongs" | "請重新選取本機作品" => {
            lang(cx, "Notification.Family").key("ReselectSongs", "Select local songs again.")
        }
        "FlacSaved" | "已保存 FLAC，解碼後音訊與 WAV 一致" => {
            lang(cx, "Notification.Download")
                .key("FlacSaved", "FLAC saved. Decoded audio matches the WAV.")
        }
        "ChangesSaved" | "已保存本機變更" => {
            lang(cx, "Notification.Library").key("ChangesSaved", "Changes saved locally.")
        }
        "SongAdded" | "已新增本機作品" => {
            lang(cx, "Notification.Library").key("SongAdded", "Song added locally.")
        }
        "ExistingFlac" | "已有官方 FLAC，未重複下載" => lang(cx, "Notification.Download")
            .key("ExistingFlac", "FLAC already exists. Download skipped."),
        "MetadataSaved" | "已備份作品資料，尚未下載音訊" => {
            lang(cx, "Notification.Backup").key(
                "MetadataSaved",
                "Song details saved. Audio has not been downloaded.",
            )
        }
        "DuplicateSong" | "已有相同 Suno ID，已開啟原作品，未寫入變更" => {
            lang(cx, "Notification.Library").key(
                "DuplicateSong",
                "This Suno ID already exists. Opened the existing song without changes.",
            )
        }
        "SaveSettingsFailed" | "設定儲存失敗" => {
            lang(cx, "Notification.Settings").key("SaveSettingsFailed", "Could not save settings.")
        }
        "SeekFailed" | "此音訊無法跳轉" => {
            lang(cx, "Notification.Playback").key("SeekFailed", "Cannot seek in this audio.")
        }
        "OutputLost" => lang(cx, "Notification.Playback").key(
            "OutputLost",
            "Audio output stopped. Press Play to retry from this position.",
        ),
        "NoAudioDevice" | "找不到可用的音訊裝置" => {
            lang(cx, "Notification.Playback").key("NoAudioDevice", "No audio device available.")
        }
        "PlaybackFailed" | "無法播放音訊" => {
            lang(cx, "Notification.Playback").key("PlaybackFailed", "Cannot play audio.")
        }
        "SongNotFound" | "找不到作品" => {
            lang(cx, "Notification.Library").key("SongNotFound", "Song not found.")
        }
        "NoCredits" | "下載額度已用完" => {
            lang(cx, "Notification.Download").key("NoCredits", "No download credits left.")
        }
        "DailyLimit" | "已達今日下載上限" => {
            lang(cx, "Notification.Download").key("DailyLimit", "Daily download limit reached.")
        }
        "CheckUnlock" | "尚未確認解鎖，請檢查額度" => lang(cx, "Notification.Download")
            .key("CheckUnlock", "Unlock not confirmed. Check your credits."),
        "WavUnavailable" | "此作品不支援 WAV 下載" => lang(cx, "Notification.Download")
            .key(
                "WavUnavailable",
                "WAV download is unavailable for this song.",
            ),
        "AuthorizationExpired" | "授權已失效，請從設定重新連結" => {
            lang(cx, "Notification.Account").key(
                "AuthorizationExpired",
                "Authorization expired. Reconnect in Settings.",
            )
        }
        "RateLimited" | "查詢過於頻繁，請稍後再試" => lang(cx, "Notification.Account")
            .key("RateLimited", "Too many requests. Try again later."),
        "SignInFailed" | "無法完成 Suno 登入" => {
            lang(cx, "Notification.Account").key("SignInFailed", "Could not sign in to Suno.")
        }
        "InvalidSettings" | "設定無效" => {
            lang(cx, "Notification.Settings").key("InvalidSettings", "Invalid settings.")
        }
        "DownloadInterrupted" | "下載中斷，請先確認解鎖狀態" => {
            lang(cx, "Notification.Download").key(
                "DownloadInterrupted",
                "Download interrupted. Check the unlock status first.",
            )
        }
        "InvalidOperation" | "無效操作" => {
            lang(cx, "Notification.Operation").key("InvalidOperation", "Invalid operation.")
        }
        "ReadAudioFailed" | "無法讀取音訊" => {
            lang(cx, "Notification.Playback").key("ReadAudioFailed", "Cannot read audio.")
        }
        "DecodeAudioFailed" | "無法解碼音訊" => {
            lang(cx, "Notification.Playback").key("DecodeAudioFailed", "Cannot decode audio.")
        }
        "InvalidTime" | "無效時間" => {
            lang(cx, "Notification.Playback").key("InvalidTime", "Invalid time.")
        }
        _ => message.to_owned(),
    }
}
