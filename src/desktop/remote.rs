use super::*;
use crate::suno;
use gpui_component::{WindowExt, notification::Notification};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Job {
    Connect,
    Refresh,
    Backup(usize),
    Compare(usize),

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
        let Ok(d) = &self.data else { return };
        let Some((items, summary)) = self.waiting.take() else {
            return;
        };
        let root = d.root.clone();
        self.busy = true;
        cx.spawn_in(w, async move |view, cx| {
            let result =
                smol::unblock(move || Collection::from_items(&root, items, summary, true)).await;
            let _ = view.update_in(cx, move |s, w, cx| {
                s.busy = false;
                match result {
                    Ok(data) => s.replace(data, cx),
                    Err(e) => s.report(Err(e), w, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn request(&mut self, job: Job, window: &mut Window, cx: &mut Context<Self>) {
        if self.refreshing {
            return;
        }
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
        let initial = Rc::downgrade(data);
        let root = data.root.clone();
        let mut session = self.session.take();
        match job {
            Job::Connect | Job::Refresh => (),
            Job::Backup(i) | Job::Compare(i) | Job::Check(i) | Job::Download(i, _) => {
                self.session = session;
                self.song_request(i, job, window, cx);
                return;
            }
        }
        if self.tools.panel != Panel::Closed {
            self.session = session;
            return;
        }
        if job == Job::Refresh {
            self.refreshing = true;
        } else {
            self.busy = true;
        }
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let (session, result) = smol::unblock(move || {
                let result = (|| -> Result<(Collection, Option<String>), String> {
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
                    let mut data =
                        Collection::from_items(&root, snapshot.items.into(), summary, true)?;
                    if job == Job::Connect && data.config.offline {
                        data.config.offline = false;
                        data.config.save("skip_connection")?;
                    }
                    let error =
                        account::cache(key, &data.items, &data.summary.borrow(), now, checked)
                            .err();
                    Ok((data, error))
                })();
                (session, result)
            })
            .await;
            let _ = view.update_in(cx, move |this, window, cx| {
                if job == Job::Refresh {
                    this.refreshing = false;
                } else {
                    this.busy = false;
                }
                this.session = session;
                let notice = match result {
                    Ok((data, error)) => {
                        let t = lang(cx, "Notification.Library");
                        let msg = match error {
                            Some(e) => t.format(
                                "CacheFailed",
                                "Library updated. Could not save cache. {error}",
                                &[("error", &language::notice(cx, &e))],
                            ),
                            None => t.format(
                                "Updated",
                                "Library updated · Cloud songs: {count}",
                                &[("count", &data.items.len().to_string())],
                            ),
                        };
                        this.unlocks.clear();
                        this.comparisons.clear();
                        this.checked_songs.clear();
                        if job == Job::Refresh
                            && (this.tools.panel != Panel::Closed
                                || this.busy
                                || this
                                    .data
                                    .as_ref()
                                    .is_ok_and(|current| !initial.ptr_eq(&Rc::downgrade(current))))
                        {
                            this.waiting = Some((data.items, data.summary.into_inner()));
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
                    Err(e) => Notification::error(language::notice(cx, &e)),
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
        if self.data.is_err() {
            self.tools.audio_format = data.config.audio_format;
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
            self.report(Err("ApplyListFirst".into()), window, cx);
            return;
        }
        if self.session.is_none() && (data.config.offline || account::load().is_none()) {
            self.report(Err("ReconnectAndRetry".into()), window, cx);
            self.navigate(Page::Profile, cx);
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
            self.report(Err("BackupFirst".into()), window, cx);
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
        let format = self.tools.audio_format;
        let signature = check_signature(data, song.id());
        let mut session = self.session.take();
        if matches!(job, Job::Compare(_)) {
            self.refreshing = true;
        } else {
            self.busy = true;
        }
        if matches!(job, Job::Download(..)) {
            self.transfer = Some((id.clone(), "準備中".into()));
        }
        let (tx, rx) = smol::channel::unbounded::<String>();
        let (usage_tx, usage_rx) = smol::channel::bounded(1);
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
            let download = smol::unblock(move || {
                let mut unlock = None;
                let mut comparison = None;
                let result = (|| -> Result<String, String> {
                    if session.is_none() {
                        session = Some(suno::resume()?);
                    }
                    let api = session.as_mut().ok_or("ConnectFirst")?;
                    match job {
                        Job::Backup(_) => {
                            let (msg, c) = api.backup(&root, &dir, &id, listed.as_ref())?;
                            if let Some(value) = c {
                                cache_check(&root, &local_signature(&dir, &signature), value);
                            }
                            comparison = c;
                            Ok(msg)
                        }

                        Job::Compare(_) => {
                            let signature = local_signature(&dir, &signature);
                            comparison = Some(match recent_check(&root, &signature) {
                                Some(c) => c,
                                None => {
                                    let c = api.compare(&dir, &id)?;
                                    cache_check(&root, &signature, c);
                                    c
                                }
                            });
                            Ok(String::new())
                        }
                        Job::Check(_) => {
                            unlock = Some(api.check_unlock(&id)?);
                            Ok(String::new())
                        }
                        Job::Download(_, confirm) => {
                            api.download(
                                &dir,
                                &id,
                                format,
                                confirm,
                                &mut unlock,
                                |usage| {
                                    let _ = usage_tx.try_send(usage);
                                },
                                |stage| {
                                    let _ = tx.try_send(stage);
                                },
                            )?;
                            if unlock == Some(false) {
                                return Ok(String::new());
                            }
                            Ok(if format == crate::settings::AudioFormat::Flac {
                                "FlacSaved"
                            } else {
                                "AudioSaved"
                            }
                            .into())
                        }
                        _ => Err("InvalidOperation".into()),
                    }
                })();
                (session, id, unlock, comparison, result)
            });
            let receive = async {
                if let Ok(usage) = usage_rx.recv().await {
                    let _ = view.update(cx, |s, cx| {
                        if let Ok(d) = &s.data {
                            d.summary.borrow_mut().merge_usage(&usage);
                        }
                        if let Some((_, waiting)) = &mut s.waiting {
                            waiting.merge_usage(&usage);
                        }
                        cx.notify();
                    });
                }
            };
            let ((session, id, unlock, comparison, result), ()) =
                smol::future::zip(download, receive).await;

            let _ = view.update_in(cx, move |s, w, cx| {
                s.session = session;
                if matches!(job, Job::Compare(_)) {
                    s.refreshing = false;
                } else {
                    s.busy = false;
                }
                s.checking = None;
                s.transfer = None;
                if unlock.is_some() || matches!(job, Job::Check(_)) {
                    s.unlocks.insert(id.clone(), unlock);
                }
                if let Some(c) = comparison {
                    s.checked_songs.insert(id.clone());
                    s.comparisons.insert(id, c);
                }
                let same = matches!(s.page,Page::Song(_,n) if n==i);
                match result {
                    Ok(_) if matches!(job, Job::Download(..)) && unlock == Some(false) => {
                        if same {
                            s.panel(Panel::Unlock(i), cx)
                        }
                    }
                    Ok(_) if matches!(job, Job::Compare(_)) => {}
                    Ok(msg) if !msg.is_empty() => {
                        s.reload(w, cx, move |_, _| Ok((None, Some(msg))))
                    }
                    Err(e) if !matches!(job, Job::Check(_) | Job::Compare(_)) => {
                        s.report(Err(e), w, cx)
                    }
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
// Only cache a fingerprint and status codes, never the cover URL or song text.
fn check_signature(data: &Collection, id: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(id);
    if let Some(item) = data.items.iter().find(|it| it.id == id) {
        let cover = item
            .cover_url()
            .unwrap_or_default()
            .split(['?', '#'])
            .next();
        hash.update(
            serde_json::json!([
                item.title,
                item.metadata,
                cover,
                item.details["model"],
                item.details["controls"]
            ])
            .to_string(),
        );
    }
    format!("{:x}", hash.finalize())
}
fn local_signature(dir: &Path, remote: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(remote);
    let source = dir.join("source");
    let cover = std::fs::read(source.join("cloud-cover.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<String>(&bytes).ok())
        .filter(|name| name.starts_with("suno-") && !name.contains(['/', '\\', ':']));
    // Only the background worker reads these files. Keep the cache content-free.
    for path in [
        Some(source.join("alignment.json")),
        cover.map(|c| dir.join("covers").join(c)),
    ] {
        match path.and_then(|p| std::fs::read(p).ok()) {
            Some(bytes) => {
                hash.update([1]);
                hash.update(Sha256::digest(bytes));
            }
            None => hash.update([0]),
        }
    }
    format!("{:x}", hash.finalize())
}
const CHECK_STATES: [&str; 4] = ["已備份", "待備份", "可更新", "無法比對"];
fn recent_check(root: &Path, key: &str) -> Option<crate::backup::Comparison> {
    let raw = std::fs::read(root.join("Data/Cache/Checks").join(key)).ok()?;
    let (time, cover, lyrics): (u64, usize, usize) = serde_json::from_slice(&raw).ok()?;
    let ttl = if cover == 3 || lyrics == 3 {
        86400
    } else {
        7 * 86400
    };
    if account::now().checked_sub(time)? >= ttl {
        return None;
    }
    Some(crate::backup::Comparison {
        cover: CHECK_STATES.get(cover)?,
        lyrics: CHECK_STATES.get(lyrics)?,
    })
}
fn cache_check(root: &Path, key: &str, c: crate::backup::Comparison) {
    let dir = root.join("Data/Cache/Checks");
    let code = |s: &str| CHECK_STATES.iter().position(|&v| v == s).unwrap_or(3);
    if std::fs::create_dir_all(&dir).is_ok()
        && let Ok(mut file) = tempfile::NamedTempFile::new_in(&dir)
        && serde_json::to_writer(&mut file, &(account::now(), code(c.cover), code(c.lyrics)))
            .is_ok()
    {
        let _ = file.persist(dir.join(key));
    }
}
