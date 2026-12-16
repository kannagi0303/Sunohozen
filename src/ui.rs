use crate::{
    catalog::Status,
    covers::Covers,
    layout,
    library::Library,
    player::Playback,
    settings::Settings,
    suno::{self, account},
    views,
};
use eframe::egui;
mod notice;
pub(crate) mod transport;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::mpsc,
    time::Duration,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum Page {
    #[default]
    Shelf,
    Family(String),
    Song(String),
    Unlock(String),
    Settings,
    Profile,
    About,
    Versions,
    Selected,
    CreateFamily,
    Edit,
    Publish,
    Gallery(String),
    Diff(String),
    MatchBackup(String),
}
#[derive(Clone)]
pub enum Action {
    EditLocal(Option<usize>, bool),
    Adopt(usize, usize),
    Review(bool),
    SaveDraft,
    Output(bool),
    OptionField(usize),
    OutputConfirm(bool),
    BuildOutput,
    Download(usize, bool),
    Align(usize),
    Compare(usize),
    Jump(usize, usize),
    ShowLyrics(usize),
    PreviewCover(usize),
    CoverSource(usize, bool),
    AddCovers(usize),
    UseCover(usize),
    ViewCover(usize, bool),
    Previous,
    Next,
    Mode,
    Repeat,
    BeginFamily,
    EditFamily(usize),
    ChooseParent(usize),
    Parent(usize, usize),
    Primary(usize),
    Kind(usize),
    SaveFamily,
    SelectFamily(usize),
    Open(Page),
    Back,
    Choose(usize),
    Play(usize),
    Filter(usize),
    Sort,
    Columns(u8),
    SelectMode,
    Connect,
    Refresh,
    ReviewDisconnect,
    Disconnect,
    Skip,
    Backup(usize),
    SeparateBackup(usize),
    LinkBackup(usize, usize),
    Copy(String),
    Toggle(&'static str),
    Apply,
}
#[derive(Clone, Copy, PartialEq)]
enum Job {
    CheckUnlock,
    Download(bool),
    Backup,
    Alignment,
    Compare,
}
type BackupResult = (
    suno::Session,
    String,
    Job,
    Option<bool>,
    Result<(String, Option<crate::backup::Comparison>), String>,
);
// Scan headers away from the UI thread. A reload drops the previous receiver.
fn scan_lengths(lib: &Library, ctx: &egui::Context) -> mpsc::Receiver<(usize, f64)> {
    use rodio::Source;
    let files: Vec<_> = lib
        .songs
        .iter()
        .enumerate()
        .filter_map(|(i, s)| Some((i, s.audio.clone()?)))
        .collect();
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    if !files.is_empty() {
        std::thread::spawn(move || {
            for (i, path) in files {
                if let Ok(file) = std::fs::File::open(path)
                    && let Ok(decoder) = rodio::Decoder::try_from(file)
                    && let Some(time) = decoder.total_duration()
                {
                    if tx.send((i, time.as_secs_f64())).is_err() {
                        break;
                    }
                    ctx.request_repaint_after(Duration::from_millis(60));
                }
            }
        });
    }
    rx
}
pub struct App {
    lengths: mpsc::Receiver<(usize, f64)>,
    pub queue: crate::queue::Queue,
    pub paused_at: Option<std::time::Instant>,
    pub reconnecting: bool,
    pub editor: crate::family::Editor,
    pub gallery: Vec<PathBuf>,
    pub other_covers: Vec<PathBuf>,
    pub cloud_tab: bool,
    pub preview: usize,
    root: PathBuf,
    session: Option<suno::Session>,
    pub granted_scopes: Option<HashSet<String>>,
    login: Option<mpsc::Receiver<Result<suno::Snapshot, String>>>,
    pending: Option<mpsc::Receiver<Result<BackupResult, String>>>,
    pub waiting: Option<Vec<suno::Item>>,
    pub lib: Library,
    pub states: Vec<Status>,
    pub comparisons: HashMap<String, crate::backup::Comparison>,
    pub cloud: Vec<suno::Item>,
    pub full: bool,
    pub settings: Settings,
    pub linked: bool,
    account_key: Option<String>,
    pub usage: account::Summary,
    pub message: String,
    config_ok: bool,
    pub covers: Covers,
    pub player_glass: crate::glass::FloatingGlass,
    pub backdrop: egui::TextureHandle,
    pub playback: Option<Playback>,
    pub page: Page,
    stack: Vec<Page>,
    pub offsets: HashMap<Page, f32>,
    unlock_attempts: HashSet<String>,
    checking_unlock: bool,
    notice: notice::Notice,
    transfer: Option<(String, String, mpsc::Receiver<String>)>,
    queued_job: Option<(String, Job)>,
    pub unlocks: HashMap<String, bool>,
    pub selected: HashSet<String>,
    pub selecting: bool,
    pub plan: crate::publish::Plan,
    publishing: Option<mpsc::Receiver<Result<String, String>>>,
    pub draft: crate::local_edit::Draft,
    pub filter: usize,
    pub oldest: bool,
    pub flags: HashSet<&'static str>,
    pub last_line: Option<usize>,
    pub account_action: Option<&'static str>,
    pub active_task: String,
    pub checked: u64,
    pub usage_checked: u64,
}
impl App {
    pub fn back_label(&self) -> &'static str {
        match self.stack.last() {
            Some(Page::Family(_)) => "← 回到作品家族",
            Some(Page::Versions) => "← 回到版本管理",
            Some(Page::Selected) => "← 回到已選作品",
            Some(Page::Song(_)) => "← 回到歌曲",
            _ => "← 回到書架",
        }
    }
    pub fn new(ctx: &egui::Context, root: &Path) -> Self {
        let mut message = String::new();
        let mut lib = Library::load(root).unwrap_or_else(|_| {
            message = "尚未找到 Songs 目錄".into();
            Library::default()
        });
        if lib.warnings > 0 {
            message = format!("{} 筆資料無法完整讀取", lib.warnings)
        }
        let settings = Settings::load(root);
        let config_ok = settings.is_ok();
        let settings = settings.unwrap_or_else(|e| {
            message = e;
            Settings::fallback(root)
        });
        let account = account::load().map(|(id, _)| account::key(&id));
        let cache = account::cached(account.as_deref().unwrap_or(account::SESSION));
        let usage_checked = cache.as_ref().map_or(0, |c| {
            if c.summary.credits.is_none()
                && c.summary.downloads.is_none()
                && c.summary.visuals.is_none()
            {
                0
            } else {
                c.usage_checked
            }
        });
        let checked = cache.as_ref().map_or(0, |c| c.checked);
        let usage = cache
            .as_ref()
            .map(|c| c.summary.clone())
            .unwrap_or_default();
        let cloud = cache.map(|c| c.items).unwrap_or_default();
        let states = lib.merge(&cloud, false);
        let mut app = Self {
            lengths: scan_lengths(&lib, ctx),
            queue: Default::default(),
            paused_at: None,
            reconnecting: false,
            editor: Default::default(),
            gallery: vec![],
            other_covers: vec![],
            cloud_tab: false,
            preview: 0,
            root: root.into(),
            session: None,
            granted_scopes: None,
            login: None,
            pending: None,
            waiting: None,
            lib,
            states,
            comparisons: Default::default(),
            cloud,
            full: false,
            settings,
            linked: account.is_some(),
            account_key: account,
            usage,
            message,
            config_ok,
            covers: Covers::new(ctx.clone()),
            player_glass: crate::glass::FloatingGlass::new(ctx),
            backdrop: crate::glass::backdrop(ctx),
            playback: None,
            page: Page::Shelf,
            stack: vec![],
            offsets: HashMap::new(),
            unlock_attempts: HashSet::new(),
            checking_unlock: false,
            notice: Default::default(),
            transfer: None,
            queued_job: None,
            unlocks: HashMap::new(),
            selected: HashSet::new(),
            selecting: false,
            plan: Default::default(),
            publishing: None,
            draft: Default::default(),
            filter: 0,
            oldest: false,
            flags: HashSet::new(),
            last_line: None,
            account_action: None,
            active_task: String::new(),
            checked,
            usage_checked,
        };
        app.covers.prime(ctx, &app.lib, app.settings.columns);
        if app.account_key.is_some() {
            app.connect(ctx, false)
        }
        app
    }
    pub fn index(&self, key: &str) -> Option<usize> {
        self.lib.songs.iter().position(|s| s.key() == key)
    }
    pub fn family(&self, i: usize) -> Option<usize> {
        self.lib
            .families
            .iter()
            .position(|f| f.iter().any(|v| v.0 == i))
    }
    pub fn visible(&self) -> Vec<usize> {
        let mut out: Vec<_> = self
            .lib
            .families
            .iter()
            .enumerate()
            .filter(|(_, f)| {
                f.iter().any(|(i, _)| match self.filter {
                    1 => !self.lib.songs[*i].local(),
                    2 => self.lib.songs[*i].local(),
                    _ => true,
                })
            })
            .map(|(i, _)| i)
            .collect();
        if self.oldest {
            out.reverse()
        }
        out
    }
    pub fn busy(&self) -> bool {
        self.login.is_some() || self.pending.is_some() || self.publishing.is_some()
    }
    pub fn connected(&self) -> bool {
        self.session.is_some() || self.pending.is_some()
    }
    pub fn save(&mut self, key: &str) {
        if self.config_ok
            && let Err(e) = self.settings.save(key)
        {
            self.message = e
        }
    }
    fn toggle(&mut self, i: usize) {
        if let Some(p) = &self.playback
            && p.song == i
            && !p.ended()
        {
            if p.player.is_paused() {
                p.player.play()
            } else {
                p.player.pause()
            }
            return;
        }
        self.start_song(i, None, true);
    }
    fn connect(&mut self, ctx: &egui::Context, interactive: bool) {
        if self.busy() || self.waiting.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.login = Some(rx);
        self.reconnecting = true;
        self.active_task = if interactive {
            "等待瀏覽器授權…"
        } else {
            "檢查作品清單…"
        }
        .into();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(suno::read_library(interactive));
            ctx.request_repaint()
        });
    }
    pub fn player_visible(&self) -> bool {
        !self.paused_at.is_some_and(|t| t.elapsed().as_secs() >= 5)
    }
    pub fn download_stage(&self, key: &str) -> Option<&str> {
        if let Some((song, stage, _)) = &self.transfer {
            return Some(if key == song {
                stage.as_str()
            } else {
                "下載忙碌中"
            });
        }
        if let Some((song, Job::Download(_))) = &self.queued_job {
            return Some(if key == song {
                "等待中"
            } else {
                "下載忙碌中"
            });
        }
        None
    }
    fn auto_check_unlock(&mut self, ctx: &egui::Context) {
        let Page::Song(key) = &self.page else { return };
        if self.busy()
            || self.waiting.is_some()
            || self.session.is_none()
            || self
                .granted_scopes
                .as_ref()
                .is_some_and(|v| !v.contains("download"))
        {
            return;
        }
        let Some(i) = self.index(key) else { return };
        let id = self.lib.songs[i].id();
        if id.is_empty()
            || self.states.get(i) == Some(&Status::Local)
            || self.unlocks.contains_key(id)
            || !self.unlock_attempts.insert(id.to_owned())
        {
            return;
        }
        self.backup(ctx, i, Job::CheckUnlock);
    }
    fn backup(&mut self, ctx: &egui::Context, i: usize, job: Job) {
        if self.checking_unlock
            && self.queued_job.is_none()
            && !matches!(job, Job::Download(true) | Job::CheckUnlock)
        {
            self.queued_job = Some((self.lib.songs[i].key(), job));
            return;
        }
        if self.busy() || self.waiting.is_some() {
            self.message = if self.waiting.is_some() {
                "請先套用新清單"
            } else {
                "請待目前工作完成後重試"
            }
            .into();
            return;
        }
        let id = self.lib.songs[i].id().to_owned();
        if id.is_empty() {
            return;
        }
        let root = self.root.clone();
        let dir = self.lib.songs[i].dir.clone();
        let listed = self
            .cloud
            .iter()
            .find(|item| item.id.eq_ignore_ascii_case(&id))
            .and_then(|item| item.metadata.clone());
        if !matches!(job, Job::Backup | Job::CheckUnlock) && !self.lib.songs[i].local() {
            return;
        }
        if !self.linked && !self.connected() {
            self.go(Page::Settings);
            self.message = "請先連結 Suno，再回到歌曲重試".into();
            return;
        }
        let session = self.session.take();
        let (tx, rx) = mpsc::channel();
        let (report, updates) = mpsc::channel();
        if matches!(job, Job::Download(_)) {
            self.message.clear();
            self.transfer = Some((self.lib.songs[i].key(), "準備中".into(), updates));
        }
        self.checking_unlock = job == Job::CheckUnlock;
        self.pending = Some(rx);
        self.active_task = format!(
            "{}  ·  {}",
            if job == Job::CheckUnlock {
                "查詢解鎖狀態中"
            } else if matches!(job, Job::Download(_)) {
                "正在取得 WAV 並驗證 FLAC"
            } else if job == Job::Compare {
                "比對雲端封面與動態歌詞中"
            } else if job == Job::Alignment {
                "取得官方時間軸中"
            } else {
                "備份作品資料、歌詞、封面與分析中"
            },
            self.lib.songs[i].display_name()
        );
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = (|| {
                let mut session = match session {
                    Some(s) => s,
                    None => suno::resume()?,
                };
                let mut unlocked = None;
                let result = match job {
                    Job::CheckUnlock => session.check_unlock(&id).map(|yes| {
                        unlocked = Some(yes);
                        (
                            if yes {
                                "已解鎖"
                            } else {
                                "未解鎖，下載需扣 1 次額度"
                            }
                            .into(),
                            None,
                        )
                    }),
                    Job::Download(confirm) => session
                        .download(&dir, &id, confirm, &mut unlocked, |stage| {
                            let _ = report.send(stage);
                            ctx.request_repaint();
                        })
                        .map(|()| ("已保存 FLAC，解碼後音訊與 WAV 一致".into(), None)),
                    Job::Compare => session.compare(&dir, &id).map(|c| {
                        (
                            format!("雲端封面 {}　動態歌詞 {}", c.cover, c.lyrics),
                            Some(c),
                        )
                    }),
                    Job::Alignment => session.alignment(&dir, &id).map(|m| (m, None)),
                    Job::Backup => session.backup(&root, &dir, &id, listed.as_ref()),
                };
                Ok((session, id, job, unlocked, result))
            })();
            let _ = tx.send(result);
            ctx.request_repaint()
        });
    }
    fn reload(&mut self, ctx: &egui::Context) {
        let mut lib = match Library::load(&self.root) {
            Ok(lib) => lib,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Library::default(),
            Err(_) => {
                self.message = "無法重新載入作品庫".into();
                return;
            }
        };
        self.states = lib.merge(&self.cloud, self.full);
        if let Some(p) = &mut self.playback {
            let key = self.lib.songs[p.song].key();
            let uid = &self.lib.songs[p.song].uid;
            if let Some(i) = lib.songs.iter().position(|s| {
                (s.key() == key || !uid.is_empty() && s.uid == *uid) && s.audio.is_some()
            }) {
                p.song = i
            } else {
                self.playback = None
            }
        }
        self.lengths = scan_lengths(&lib, ctx);
        self.lib = lib;
        self.covers.prime(ctx, &self.lib, self.settings.columns);
    }
    fn set_session(&mut self, session: Option<suno::Session>) {
        self.granted_scopes = session.as_ref().and_then(|s| s.scopes()).cloned();
        self.session = session;
    }
    fn accept(&mut self, ctx: &egui::Context, s: suno::Snapshot) {
        self.linked = s.account.is_some();
        let changed_account = self.account_key != s.account || s.account.is_none();
        if changed_account {
            self.usage = Default::default();
            self.usage_checked = 0;
        }
        if s.usage.is_some() {
            self.usage_checked = account::now();
        }
        self.usage.update(s.profile, s.usage);
        if changed_account {
            self.clear_preview();
            self.waiting = None;
            self.selected.clear();
        }
        self.account_key = s.account.clone();
        self.set_session(Some(s.session));
        self.checked = account::now();
        self.message = account::cache(
            s.account.as_deref().unwrap_or(account::SESSION),
            &s.items,
            &self.usage,
            self.checked,
            self.usage_checked,
        )
        .err()
        .unwrap_or_else(|| {
            if s.account.is_none() {
                "已保存清單，Suno 未提供續期授權，下次連線需重新登入".into()
            } else {
                String::new()
            }
        });
        if !changed_account
            && self.page == Page::Shelf
            && self.offsets.get(&self.page).copied().unwrap_or_default() > 2.
        {
            self.waiting = Some(s.items)
        } else {
            self.apply_list(ctx, s.items)
        }
    }
    fn clear_preview(&mut self) {
        self.unlocks.clear();
        self.unlock_attempts.clear();
        self.comparisons.clear();
        self.covers.clear_remote();
        self.queue.reset();
    }
    fn apply_list(&mut self, ctx: &egui::Context, items: Vec<suno::Item>) {
        self.comparisons.clear();
        self.unlocks.clear();
        self.unlock_attempts.clear();
        self.cloud = items;
        self.full = true;
        self.reload(ctx)
    }
    fn poll(&mut self, ctx: &egui::Context) {
        use mpsc::TryRecvError::*;
        if let Some(rx) = &self.publishing {
            self.message = match rx.try_recv() {
                Err(Empty) => return,
                Err(Disconnected) => "輸出中斷".into(),
                Ok(Ok(msg)) | Ok(Err(msg)) => msg,
            };
            self.publishing = None;
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(Empty) => return,
                Err(Disconnected) => self.message = "備份中斷".into(),
                Ok(Err(e)) => self.message = e,
                Ok(Ok((session, id, job, unlocked, result))) => {
                    self.set_session(Some(session));
                    if matches!(job, Job::CheckUnlock | Job::Download(_)) {
                        self.unlocks.remove(&id);
                        if let Some(value) = unlocked {
                            self.unlocks.insert(id.clone(), value);
                        }
                    }
                    match result {
                        _ if job == Job::CheckUnlock => {}
                        Ok((msg, Some(comparison))) => {
                            self.comparisons.insert(id, comparison);
                            self.message = msg;
                            if job == Job::Backup {
                                self.flags.remove("raw");
                                self.last_line = None;
                                self.reload(ctx);
                            }
                        }
                        Ok((msg, None)) if matches!(job, Job::Download(_)) => {
                            if unlocked == Some(false) {
                                let key = format!("suno:{}", id.to_ascii_lowercase());
                                if self.page == Page::Song(key.clone()) {
                                    self.go(Page::Unlock(key));
                                    self.message.clear();
                                } else {
                                    self.message =
                                        "下載需扣額度，已取消。請回到歌曲重新操作".into();
                                }
                            } else {
                                self.message = msg;
                                self.reload(ctx);
                            }
                        }
                        Ok((msg, None)) => {
                            if job == Job::Alignment {
                                if let Some(c) = self.comparisons.get_mut(&id) {
                                    c.lyrics = "已備份";
                                }
                            } else {
                                self.comparisons.remove(&id);
                            }
                            self.flags.remove("raw");
                            self.last_line = None;
                            self.message = msg;
                            self.reload(ctx)
                        }
                        Err(e) => self.message = e,
                    }
                }
            }
            self.transfer = None;
            self.pending = None;
            self.checking_unlock = false;
            if let Some((key, job)) = self.queued_job.take()
                && self.page == Page::Song(key.clone())
                && let Some(i) = self.index(&key)
            {
                self.backup(ctx, i, job);
            }
        }
        if let Some(rx) = &self.login {
            match rx.try_recv() {
                Err(Empty) => return,
                Err(Disconnected) => self.message = "連線中斷".into(),
                Ok(Err(e)) => self.message = e,
                Ok(Ok(s)) => self.accept(ctx, s),
            }
            self.login = None;
            self.reconnecting = false
        }
    }
    fn load_gallery(&mut self, i: usize, focus: Option<PathBuf>) {
        let song = &self.lib.songs[i];
        (self.other_covers, self.gallery) = crate::gallery::list(song)
            .into_iter()
            .partition(|p| crate::gallery::from_suno(song, p));
        self.cloud_tab = false;
        let cloud = self.gallery.is_empty() && !self.other_covers.is_empty();
        self.choose_source(i, cloud);
        if let Some(n) = self
            .gallery
            .iter()
            .position(|path| Some(path) == focus.as_ref())
        {
            self.preview = n;
        }
    }
    fn choose_source(&mut self, i: usize, cloud: bool) {
        if self.cloud_tab != cloud {
            std::mem::swap(&mut self.gallery, &mut self.other_covers);
            self.cloud_tab = cloud;
        }
        let song = &self.lib.songs[i];
        let selected = song.cover_path();
        self.preview = self
            .gallery
            .iter()
            .position(|p| Some(p) == selected.as_ref())
            .or_else(|| {
                self.gallery.iter().position(|p| {
                    song.cloud_cover
                        .as_deref()
                        .is_some_and(|name| p.file_name() == Some(name.as_ref()))
                })
            })
            .unwrap_or(0);
    }
    fn go(&mut self, page: Page) {
        if page == self.page {
            return;
        }
        if let Page::Gallery(key) = &page
            && let Some(i) = self.index(key)
        {
            self.load_gallery(i, None);
            self.stack.push(std::mem::replace(&mut self.page, page));
            return;
        }
        self.stack.push(std::mem::replace(&mut self.page, page));
        self.flags.clear();
        self.last_line = None;
        self.account_action = None;
    }
    fn act(&mut self, ctx: &egui::Context, action: Action) {
        use Action::*;
        match action {
            Output(site) => {
                self.plan = crate::publish::Plan::new(site);
                self.go(Page::Publish)
            }
            OptionField(n) => self.plan.toggle(n),
            OutputConfirm(confirm) => self.plan.confirm = confirm,
            BuildOutput => {
                if self.busy() || !self.plan.confirm {
                    return;
                }
                let ids: HashSet<_> = self
                    .lib
                    .songs
                    .iter()
                    .filter(|s| s.local() && self.selected.contains(&s.key()))
                    .map(|s| s.uid.clone())
                    .collect();
                if ids.is_empty() || ids.len() != self.selected.len() {
                    self.message = "只能輸出已保存的本機作品，請重新核對選取清單".into();
                    return;
                }
                let Some(folder) = rfd::FileDialog::new()
                    .set_title("選擇輸出位置，另建新檔或網站資料夾")
                    .pick_folder()
                else {
                    return;
                };
                let plan = self.plan.clone();
                self.plan.confirm = false;
                let root = self.root.clone();
                let ctx = ctx.clone();
                let (tx, rx) = mpsc::channel();
                self.publishing = Some(rx);
                self.active_task = "正在產生選取作品的輸出檔案…".into();
                std::thread::spawn(move || {
                    let _ = tx.send(plan.build(&root, &ids, &folder));
                    ctx.request_repaint()
                });
            }
            EditLocal(i, note) => {
                self.draft = if let Some(i) = i {
                    let s = &self.lib.songs[i];
                    if !s.local() {
                        return;
                    }
                    crate::local_edit::Draft::start(s, note)
                } else {
                    Default::default()
                };
                self.go(Page::Edit)
            }
            Adopt(i, n) => {
                let s = &self.lib.songs[i];
                if let Some(item) = self
                    .cloud
                    .iter()
                    .find(|c| c.id.eq_ignore_ascii_case(s.id()))
                    && let Some(&(label, _, value)) = item.differences(s).get(n)
                    && let Some(j) = crate::local_edit::FIELDS.iter().position(|f| *f == label)
                {
                    self.draft = crate::local_edit::Draft::start(s, false);
                    self.draft.values[j] = value.into();
                    self.draft.review = true;
                    self.go(Page::Edit)
                }
            }
            Review(on) => {
                self.draft.review = on;
                self.draft.discard = false;
            }
            SaveDraft => {
                if self.busy() {
                    self.message = "請等待目前工作完成再儲存".into();
                    return;
                }
                match self.draft.save(&self.root) {
                    Err(e) => self.message = e,
                    Ok((key, msg)) => {
                        self.reload(ctx);
                        self.draft = Default::default();
                        self.page = self.stack.pop().unwrap_or_default();
                        if matches!(self.page, Page::Diff(_) | Page::MatchBackup(_)) {
                            self.page = self.stack.pop().unwrap_or_default();
                        }
                        if matches!(self.page, Page::Family(_)) {
                            self.page = Page::Family(key)
                        } else if matches!(self.page, Page::Song(_)) {
                            self.page = Page::Song(key)
                        } else {
                            self.go(Page::Song(key))
                        }
                        self.message = msg;
                    }
                }
            }
            BeginFamily => match crate::family::Editor::new(&self.lib, &self.selected) {
                Err(e) => self.message = e,
                Ok(editor) => {
                    self.editor = editor;
                    self.go(Page::CreateFamily)
                }
            },
            EditFamily(f) => {
                let selected = self.lib.families[f]
                    .iter()
                    .map(|(i, _)| self.lib.songs[*i].key())
                    .collect();
                match crate::family::Editor::new(&self.lib, &selected) {
                    Ok(editor) => {
                        self.editor = editor;
                        self.go(Page::CreateFamily)
                    }
                    Err(e) => self.message = e,
                }
            }
            Primary(i) => self.editor.reroot(i),
            ChooseParent(i) => {
                self.editor.choosing = if self.editor.choosing == Some(i) {
                    None
                } else {
                    Some(i)
                }
            }
            Parent(i, p) => {
                self.editor.entries[i].parent = p;
                self.editor.choosing = None
            }
            Kind(i) => self.editor.entries[i].language = !self.editor.entries[i].language,
            SaveFamily => match self.editor.save(&self.root) {
                Err(e) => self.message = e,
                Ok(()) => {
                    self.reload(ctx);
                    self.stack.clear();
                    self.selected.clear();
                    self.selecting = false;
                    self.page = Page::Shelf;
                    self.go(Page::Family(self.editor.primary.clone()));
                    self.editor = Default::default();
                    self.message = "已保存作品家族".into()
                }
            },
            SelectFamily(f) => {
                let keys: Vec<_> = self.lib.families[f]
                    .iter()
                    .map(|(i, _)| self.lib.songs[*i].key())
                    .collect();
                if keys.iter().all(|key| self.selected.contains(key)) {
                    for key in keys {
                        self.selected.remove(&key);
                    }
                } else {
                    self.selected.extend(keys)
                }
            }
            Back => {
                if self.page == Page::Edit
                    && self.draft.values != self.draft.original
                    && !self.draft.discard
                {
                    self.draft.discard = true;
                    return;
                }
                if self.page == Page::Edit {
                    self.draft = Default::default();
                }
                self.page = self.stack.pop().unwrap_or_default();
                self.last_line = None;
                self.account_action = None
            }
            Open(p) => self.go(p),
            Choose(i) => {
                let key = self.lib.songs[i].key();
                if self.selecting && self.page == Page::Shelf {
                    if !self.selected.insert(key.clone()) {
                        self.selected.remove(&key);
                    }
                } else if self.page == Page::Shelf
                    && self.family(i).is_some_and(|f| {
                        self.lib.families[f][0].0 == i && self.lib.families[f].len() > 1
                    })
                {
                    self.go(Page::Family(key))
                } else {
                    self.go(Page::Song(key))
                }
            }

            Play(i) => self.toggle(i),
            Filter(i) => {
                self.filter = i;
                self.offsets.remove(&Page::Shelf);
            }
            Sort => {
                self.oldest = !self.oldest;
                self.offsets.remove(&Page::Shelf);
            }
            Columns(n) => {
                self.settings.columns = n;
                self.save("grid_columns")
            }
            SelectMode => {
                self.selecting = !self.selecting;
                self.selected.clear()
            }
            Skip => {
                self.settings.offline = true;
                self.save("skip_connection")
            }
            Connect => {
                self.account_action = None;
                self.connect(ctx, true)
            }
            Refresh => self.connect(ctx, false),
            ReviewDisconnect => {
                self.go(Page::Profile);
                self.account_action = Some("disconnect");
            }
            Disconnect => {
                if self.account_action != Some("disconnect") {
                    self.account_action = Some("disconnect")
                } else if !self.busy() {
                    match account::disconnect() {
                        Err(e) => self.message = e,
                        Ok(()) => {
                            self.set_session(None);
                            self.linked = false;
                            self.full = false;
                            self.clear_preview();
                            self.cloud.clear();
                            self.waiting = None;
                            self.usage = Default::default();
                            self.checked = 0;
                            self.usage_checked = 0;
                            self.account_key = None;
                            self.account_action = None;
                            self.reload(ctx);
                            self.stack.clear();
                            self.selected.clear();
                        }
                    }
                }
            }
            Backup(i) => {
                let incoming = &self.lib.songs[i];
                if !incoming.local()
                    && crate::local_edit::candidates(&self.lib, incoming)
                        .next()
                        .is_some()
                {
                    self.go(Page::MatchBackup(incoming.key()));
                } else {
                    self.backup(ctx, i, Job::Backup)
                }
            }
            SeparateBackup(i) => {
                self.act(ctx, Back);
                self.backup(ctx, i, Job::Backup);
            }
            LinkBackup(i, j) => {
                let incoming = &self.lib.songs[i];
                if incoming.local()
                    || incoming.id().is_empty()
                    || !crate::local_edit::candidates(&self.lib, incoming).any(|(n, _)| n == j)
                {
                    return;
                }
                self.draft = crate::local_edit::Draft::start(&self.lib.songs[j], false);
                self.draft.values[2] = incoming.id().to_owned();
                self.draft.review = true;
                self.go(Page::Edit);
            }
            Download(i, confirm) => {
                if self.download_stage(&self.lib.songs[i].key()).is_some() {
                    return;
                }
                if !self.lib.songs[i].local() {
                    self.message = "請先按右上角「備份」建立本機作品，再下載音樂。".into();
                    return;
                }
                let key = self.lib.songs[i].key();
                if confirm {
                    if self.page != Page::Unlock(key.clone())
                        || self.stack.last() != Some(&Page::Song(key.clone()))
                    {
                        return;
                    }
                    self.act(ctx, Back);
                }
                if self.page == Page::Song(key) {
                    self.backup(ctx, i, Job::Download(confirm));
                }
            }
            Align(i) => self.backup(ctx, i, Job::Alignment),
            Compare(i) => self.backup(ctx, i, Job::Compare),
            Jump(i, j) => self.jump(i, j),
            ShowLyrics(i) => {
                self.go(Page::Song(self.lib.songs[i].key()));
                self.flags.remove("raw");
                self.last_line = None;
                self.flags.insert("show_lyrics");
            }
            CoverSource(i, cloud) => self.choose_source(i, cloud),
            PreviewCover(j) => self.preview = j,
            ViewCover(i, folder) => {
                if let Some(p) = self.gallery.get(self.preview)
                    && let Err(e) = crate::gallery::open_file(&self.lib.songs[i], p, folder)
                {
                    self.message = e;
                }
            }
            UseCover(i) => {
                if self.busy() {
                    self.message = "請等待目前工作完成".into();
                    return;
                }
                if let Some(p) = self.gallery.get(self.preview) {
                    match crate::gallery::select(&self.lib.songs[i], p) {
                        Ok(()) => {
                            self.message = "目前封面已更新".into();
                            self.reload(ctx)
                        }
                        Err(e) => self.message = e,
                    }
                }
            }
            AddCovers(i) => {
                if self.busy() {
                    self.message = "請等待目前工作完成".into();
                    return;
                }
                let key = self.lib.songs[i].key();
                let focus = match crate::gallery::add(&self.lib.songs[i]) {
                    Ok(None) => return,
                    Ok(p) => {
                        self.message = "封面已加入".into();
                        p
                    }
                    Err(e) => {
                        self.message = e;
                        None
                    }
                };
                self.reload(ctx);
                if let Some(i) = self.index(&key) {
                    self.load_gallery(i, focus)
                }
            }
            Previous => self.advance(true, false),
            Next => self.advance(false, false),
            Mode => self.queue.cycle_mode(),
            Repeat => self.queue.repeat = self.queue.repeat.cycle(),
            Copy(value) => {
                ctx.copy_text(value);
                self.message = "已複製文字".into()
            }
            Toggle(id) => {
                if id == "raw" {
                    self.last_line = None;
                }
                if !self.flags.insert(id) {
                    self.flags.remove(id);
                }
            }
            Apply => {
                if let Some(s) = self.waiting.take() {
                    self.apply_list(ctx, s)
                }
            }
        }
    }
    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if let Some((_, stage, rx)) = &mut self.transfer
            && let Some(update) = rx.try_iter().last()
        {
            *stage = update;
        }
        self.poll(&ctx);
        self.auto_check_unlock(&ctx);
        self.covers.poll(&ctx);
        for (i, t) in self.lengths.try_iter() {
            if let Some(song) = self.lib.songs.get_mut(i) {
                song.local_duration = Some(t)
            }
        }

        ui.painter()
            .rect_filled(ui.max_rect(), 0., ui.visuals().panel_fill);
        crate::glass::background(&self.backdrop, ui.painter()).paint_background(ui.painter());

        let playing = self.playback.as_ref().filter(|p| !p.ended());
        let pos = playing.map_or(0., |p| p.position());
        let current = playing.map(|p| p.song);
        if playing.is_some_and(|p| !p.player.is_paused()) {
            ctx.request_repaint_after(Duration::from_millis(40))
        }
        if playing.is_some_and(|p| p.player.is_paused()) {
            let elapsed = self
                .paused_at
                .get_or_insert_with(std::time::Instant::now)
                .elapsed();
            if elapsed < Duration::from_secs(5) {
                ctx.request_repaint_after(Duration::from_secs(5) - elapsed);
            }
        } else {
            self.paused_at = None;
        }
        let active = current.and_then(|i| self.lib.songs[i].timeline.active(pos));
        let tree = layout::page(ui.ctx(), self, ui.available_width(), current);
        self.flags.remove("show_lyrics");
        self.last_line = active;
        let mut action = None;
        let shelf = matches!(
            self.page,
            Page::Shelf | Page::Song(_) | Page::Family(_) | Page::Gallery(_)
        );
        if shelf {
            ctx.input_mut(|i| i.smooth_scroll_delta.y *= 3.);
        }
        let result = egui_rell::show(
            ui,
            &tree,
            |_, _| egui::vec2(80., 24.),
            |part, slot| {
                if let Some(a) = views::render(self, part, slot, pos, current, active) {
                    action = Some(a)
                }
            },
        );
        if shelf {
            ctx.input_mut(|i| i.smooth_scroll_delta.y /= 3.);
        }
        if let Err(e) = result {
            self.message = e.to_string()
        }
        let player = current.is_some() && self.player_visible();
        let task = (self.busy() && !self.checking_unlock && self.transfer.is_none())
            .then_some(self.active_task.as_str());
        self.notice.show(&ctx, &mut self.message, task, player);
        crate::chrome::resize(ui);
        if let Some(y) = egui_rell::scroll_offset(&ctx, layout::scroll_id(self)) {
            self.offsets.insert(self.page.clone(), y);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            action = Some(Action::Back)
        }
        if let Some(a) = action {
            self.act(&ctx, a);
            ctx.request_repaint()
        }
    }
}
impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if self.playback.as_ref().is_some_and(|p| p.ended()) {
            self.advance(false, true)
        }
        if let Some(p) = &self.playback
            && !p.player.is_paused()
        {
            ctx.request_repaint_after(Duration::from_millis(40));
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.playback = None;
    }
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.draw(ui)
    }
}
