use super::*;
use crate::suno;
use gpui_component::{WindowExt, notification::Notification};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Job {
    Connect,
    Refresh,
    Backup(usize),
    Compare(usize),
    Alignment(usize),
    Check(usize),
    Download(usize, bool),
}

impl Page {
    fn remap(self, old: &Library, new: &Library) -> Self {
        let index = match self {
            Self::Song(_, i) => i,
            Self::Family(f) => old.families[f][0].0,
            other => return other,
        };
        let key = old.songs[index].key();
        for (f, group) in new.families.iter().enumerate() {
            if let Some(&(i, _)) = group.iter().find(|(i, _)| {
                new.songs[*i].key() == key
                    || (old.songs[index].local() && new.songs[*i].uid == old.songs[index].uid)
            }) {
                return if matches!(self, Self::Family(_)) && group.len() > 1 {
                    Self::Family(f)
                } else {
                    Self::Song(f, i)
                };
            }
        }
        Self::Shelf
    }
}

impl Desktop {
    pub(super) fn apply_waiting(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let (Ok(d), Some((items, summary))) = (&self.data, &self.waiting) else {
            return;
        };
        match Collection::from_items(&d.root, items.clone(), summary.clone(), true) {
            Ok(data) => {
                self.waiting = None;
                self.shelf_grid.reset(0);
                self.replace(data, cx)
            }
            Err(e) => self.report(Err(e), w, cx),
        }
    }
    pub(super) fn request(&mut self, job: Job, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            if self.checking.is_some()
                && self.after_check.is_none()
                && !matches!(job, Job::Check(_) | Job::Download(_, true))
            {
                self.after_check = Some(job);
                cx.notify();
            }
            return;
        }
        let Ok(data) = &self.data else { return };
        let root = data.root.clone();
        let mut session = self.session.take();
        match job {
            Job::Connect | Job::Refresh => (),
            Job::Backup(i)
            | Job::Compare(i)
            | Job::Alignment(i)
            | Job::Check(i)
            | Job::Download(i, _) => {
                self.session = session;
                self.song_request(i, job, window, cx);
                return;
            }
        }
        if self.tools.panel != Panel::Closed {
            self.session = session;
            return;
        }
        self.busy = true;
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let (session, result) = smol::unblock(move || {
                let result = (|| -> Result<(Collection, String), String> {
                    let snapshot = suno::read_library(job == Job::Connect)?;
                    session = Some(snapshot.session);
                    let key = snapshot.account.as_deref().unwrap_or(account::SESSION);
                    let cache = account::cached(key).filter(|_| job != Job::Connect);
                    let now = account::now();
                    let checked = if snapshot.usage.is_some() {
                        now
                    } else {
                        cache.as_ref().map_or(0, |c| c.usage_checked)
                    };
                    let mut summary = cache.map(|c| c.summary).unwrap_or_default();
                    summary.update(snapshot.profile, snapshot.usage);
                    let mut data = Collection::from_items(&root, snapshot.items, summary, true)?;
                    if job == Job::Connect && data.config.offline {
                        data.config.offline = false;
                        data.config.save("skip_connection")?;
                    }
                    let msg = match account::cache(key, &data.items, &data.summary, now, checked) {
                        Ok(()) => format!("已更新清單，共 {} 首雲端作品", data.items.len()),
                        Err(e) => format!("已更新清單，快取未保存。{e}"),
                    };
                    Ok((data, msg))
                })();
                (session, result)
            })
            .await;
            let _ = view.update_in(cx, move |this, window, cx| {
                this.busy = false;
                this.session = session;
                let notice = match result {
                    Ok((data, msg)) => {
                        this.unlocks.clear();
                        this.comparisons.clear();
                        if job == Job::Refresh
                            && this.page == Page::Shelf
                            && this.shelf_grid.scroll_px_offset_for_scrollbar().y.abs() > px(2.)
                        {
                            this.waiting = Some((data.items, data.summary));
                        } else {
                            this.waiting = None;
                            if job == Job::Connect {
                                this.tools.selected.clear();
                                this.shelf_grid.reset(0);
                            }
                            this.replace(data, cx);
                        }
                        Notification::info(msg)
                    }
                    Err(e) => Notification::error(e),
                };
                window.push_notification(notice, cx);
                cx.notify();
            });
        })
        .detach();
    }
}
impl Desktop {
    pub(super) fn replace(&mut self, data: Collection, cx: &mut Context<Self>) {
        if let Ok(old) = &self.data {
            self.tools.selected = old
                .lib
                .songs
                .iter()
                .filter(|s| s.local() && self.tools.selected.contains(&s.key()))
                .filter_map(|s| {
                    data.lib
                        .songs
                        .iter()
                        .find(|n| n.uid == s.uid)
                        .map(|n| n.key())
                })
                .collect();
            self.page = self.page.remap(&old.lib, &data.lib);
            self.previous = self.previous.remap(&old.lib, &data.lib);
        }
        self.tools.columns = data.config.columns;
        let data = Rc::new(data);
        self.player
            .update(cx, |p, cx| p.replace_data(data.clone(), cx));
        self.data = Ok(data);
        cx.notify();
    }
    fn song_request(&mut self, i: usize, job: Job, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(data) = &self.data else { return };
        if self.waiting.is_some() {
            self.report(Err("請先套用新清單，再進行作品操作".into()), window, cx);
            return;
        }
        if self.session.is_none() && (data.config.offline || account::load().is_none()) {
            self.report(Err("請先連結 Suno，再回到作品重試".into()), window, cx);
            self.panel(Panel::Settings, cx);
            return;
        }
        let song = &data.lib.songs[i];
        if song.id().is_empty() || !matches!(self.page,Page::Song(_,n) if n==i) {
            return;
        }
        if matches!(job, Job::Download(_, true)) {
            if self.tools.panel != Panel::Unlock(i)
                || self.unlocks.get(song.id()) != Some(&Some(false))
            {
                return;
            }
            self.tools.panel = Panel::Closed;
        } else if self.tools.panel != Panel::Closed {
            return;
        }
        if !song.local() && !matches!(job, Job::Backup(_) | Job::Check(_)) {
            self.report(Err("請先備份作品資料".into()), window, cx);
            return;
        }
        let id = song.id().to_owned();
        if matches!(job, Job::Check(_)) {
            self.checking = Some(i);
        }
        let dir = song.dir.clone();
        let listed = data
            .items
            .iter()
            .find(|v| v.id.eq_ignore_ascii_case(&id))
            .and_then(|v| v.metadata.clone());
        let root = data.root.clone();
        let mut session = self.session.take();
        self.busy = true;
        if matches!(job, Job::Download(..)) {
            self.transfer = Some((id.clone(), "準備中".into()));
        }
        let (tx, rx) = smol::channel::unbounded::<String>();
        cx.spawn(async move |view, cx| {
            while let Ok(stage) = rx.recv().await {
                if view
                    .update(cx, |s, cx| {
                        if let Some((_, msg)) = &mut s.transfer {
                            *msg = stage;
                            cx.notify()
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let (session, id, unlock, comparison, result) = smol::unblock(move || {
                let mut unlock = None;
                let mut comparison = None;
                let result = (|| -> Result<String, String> {
                    if session.is_none() {
                        session = Some(suno::resume()?);
                    }
                    let api = session.as_mut().ok_or("請先連結 Suno")?;
                    match job {
                        Job::Backup(_) => {
                            let (msg, c) = api.backup(&root, &dir, &id, listed.as_ref())?;
                            comparison = c;
                            Ok(msg)
                        }
                        Job::Alignment(_) => api.alignment(&dir, &id),
                        Job::Compare(_) => {
                            comparison = Some(api.compare(&dir, &id)?);
                            Ok(String::new())
                        }
                        Job::Check(_) => {
                            unlock = Some(api.check_unlock(&id)?);
                            Ok(String::new())
                        }
                        Job::Download(_, confirm) => {
                            api.download(&dir, &id, confirm, &mut unlock, |stage| {
                                let _ = tx.try_send(stage);
                            })?;
                            if unlock == Some(false) {
                                return Ok(String::new());
                            }
                            Ok("已保存 FLAC，解碼後音訊與 WAV 一致".into())
                        }
                        _ => Err("無效操作".into()),
                    }
                })();
                (session, id, unlock, comparison, result)
            })
            .await;
            let _ = view.update_in(cx, move |s, w, cx| {
                s.session = session;
                s.busy = false;
                s.checking = None;
                s.transfer = None;
                if unlock.is_some() || matches!(job, Job::Check(_)) {
                    s.unlocks.insert(id.clone(), unlock);
                }
                if let Some(c) = comparison {
                    s.comparisons.insert(id, c);
                }
                let same = matches!(s.page,Page::Song(_,n) if n==i);
                match result {
                    Ok(_) if matches!(job, Job::Download(..)) && unlock == Some(false) => {
                        if same {
                            s.panel(Panel::Unlock(i), cx)
                        }
                    }
                    Ok(_) if matches!(job, Job::Compare(_)) => {
                        if same {
                            s.panel(Panel::Compare(i), cx)
                        }
                    }
                    Ok(msg) if !msg.is_empty() => {
                        s.reload(None, w, cx);
                        s.report(Ok(msg), w, cx)
                    }
                    Err(e) if !matches!(job, Job::Check(_)) => s.report(Err(e), w, cx),
                    _ => (),
                }
                if let Some(next) = s.after_check.take() {
                    s.request(next, w, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
}
