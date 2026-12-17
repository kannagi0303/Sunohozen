use super::*;
use std::collections::BTreeSet;

pub(in crate::desktop) struct Report {
    songs: usize,
    families: usize,
    findings: Vec<(&'static str, String)>,
    page: usize,
    verified: Option<usize>,
}

impl Report {
    fn read(
        root: &Path,
        deep: bool,
        progress: smol::channel::Sender<(usize, usize)>,
    ) -> std::io::Result<Self> {
        let mut files = Vec::new();
        let lib = Library::load(root)?;
        let mut findings = BTreeSet::new();
        let relative = |p: &Path| p.strip_prefix(root).unwrap_or(p).display().to_string();
        for path in &lib.issues {
            findings.insert(("Read or relationship error", relative(path)));
        }
        let mut ids = HashMap::new();
        for song in &lib.songs {
            if progress.is_closed() {
                return Err(std::io::ErrorKind::Interrupted.into());
            }
            let path = format!("{}  ·  {}", song.display_name(), relative(&song.dir));
            if !song.id().is_empty()
                && let Some(other) = ids.insert(song.id().to_ascii_lowercase(), path.clone())
            {
                findings.insert(("Duplicate Suno ID", other));
                findings.insert(("Duplicate Suno ID", path.clone()));
            }
            if !song.cover_path().is_some_and(|p| p.is_file()) {
                findings.insert(("Missing cover", path.clone()));
            }
            if !song.id().is_empty() && !song.lyric.trim().is_empty() && song.timeline.0.is_empty()
            {
                findings.insert(("No synced lyrics", path.clone()));
            }
            let audio_label = |p: &Path| format!("{}  ·  {}", song.display_name(), relative(p));
            let folder = song.dir.join("audio");
            let mut found = false;
            match std::fs::read_dir(&folder) {
                Ok(entries) => {
                    for entry in entries {
                        let Ok(e) = entry else {
                            findings.insert(("Unreadable audio", audio_label(&folder)));
                            continue;
                        };
                        let audio = e.path();
                        if !audio
                            .extension()
                            .and_then(|v| v.to_str())
                            .is_some_and(|ext| {
                                matches!(
                                    ext.to_ascii_lowercase().as_str(),
                                    "mp3" | "wav" | "flac" | "m4a"
                                )
                            })
                        {
                            continue;
                        }
                        found = true;
                        if !e.file_type().is_ok_and(|v| v.is_file())
                            || !std::fs::File::open(&audio)
                                .and_then(|f| f.metadata())
                                .is_ok_and(|m| m.len() > 0)
                        {
                            findings.insert(("Unreadable audio", audio_label(&audio)));
                        } else if deep {
                            files.push((audio_label(&audio), audio))
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => {
                    findings.insert(("Unreadable audio", audio_label(&folder)));
                    continue;
                }
            }
            if !found {
                findings.insert(("No local audio", path));
            }
        }
        let mut passed = 0;
        for (i, (label, audio)) in files.iter().enumerate() {
            let _ = progress.try_send((i + 1, files.len()));
            if audio_check::verify(audio, &|| progress.is_closed()).is_ok() {
                passed += 1;
            } else if progress.is_closed() {
                return Err(std::io::ErrorKind::Interrupted.into());
            } else {
                findings.insert(("Audio verification failed", label.clone()));
            }
        }
        Ok(Self {
            songs: lib.songs.len(),
            families: lib.families.iter().filter(|g| g.len() > 1).count(),
            findings: findings.into_iter().collect(),
            page: 0,
            verified: deep.then_some(passed),
        })
    }
}
impl Desktop {
    pub(in crate::desktop) fn check_library(&mut self, cx: &mut Context<Self>) {
        self.scan_library(false, cx)
    }
    fn scan_library(&mut self, deep: bool, cx: &mut Context<Self>) {
        if self.busy
            || !matches!(self.tools.panel, Panel::Closed | Panel::Health)
            || self.tools.scan.is_some()
        {
            return;
        }
        let Ok(d) = &self.data else { return };
        let root = d.root.clone();
        self.panel(Panel::Health, cx);
        self.tools.health = None;
        self.tools.scan = Some(cx.spawn(async move |view, cx| {
            let (tx, rx) = smol::channel::bounded(1);
            let worker = smol::unblock(move || Report::read(&root, deep, tx).map_err(|_| ()));
            let updates = async {
                while let Ok(pair) = rx.recv().await {
                    if view
                        .update(cx, |s, cx| {
                            s.tools.audio_progress = Some(pair);
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            };
            let (result, ()) = smol::future::zip(worker, updates).await;
            let _ = view.update(cx, |s, cx| {
                s.tools.health = Some(result);
                s.tools.scan = None;
                s.tools.audio_progress = None;
                cx.notify();
            });
        }));
    }
    pub(super) fn health_page(
        &self,
        mut body: Div,
        t: localeyaml::Scope<'_>,
        cx: &Context<Self>,
    ) -> Div {
        body = body.child(
            h_flex()
                .gap_3()
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t.text("Library health")),
                )
                .child(material::control(
                    Button::new("verify-audio")
                        .label(t.text("Verify audio"))
                        .disabled(self.tools.scan.is_some())
                        .on_click(cx.listener(|s, _, _, cx| s.scan_library(true, cx))),
                ))
                .child(material::control(
                    Button::new("rescan")
                        .label(t.text("Scan again"))
                        .disabled(self.tools.scan.is_some())
                        .on_click(cx.listener(|s, _, _, cx| s.check_library(cx))),
                )),
        );
        let Some(result) = &self.tools.health else {
            let label = self.tools.audio_progress.map_or_else(
                || t.text("Scanning…"),
                |(n, total)| format!("{} {n} / {total}", t.text("Scanning…")),
            );
            return body.child(
                h_flex().gap_2().child(label).child(material::control(
                    Button::new("stop-scan")
                        .label(t.text("Cancel"))
                        .on_click(cx.listener(|s, _, _, cx| s.close_panel(cx))),
                )),
            );
        };
        let Ok(r) = result else {
            return body.child(language::notice(cx, "ReadLibraryFailed"));
        };
        let summary = t.format(
            "Summary",
            "{songs} local songs · {families} families · {count} findings",
            &[
                ("songs", &r.songs.to_string()),
                ("families", &r.families.to_string()),
                ("count", &r.findings.len().to_string()),
            ],
        );
        let scope=match r.verified{
            Some(count)=>t.format("Verified","{count} audio files decoded successfully. Audio and timing are optional.",&[("count",&count.to_string())]),
            None=>t.key("Scope","Read-only check. Audio and timing are optional. Audio is checked for access and size only."),
        };
        body = body.child(summary).child(div().text_sm().child(scope));
        const PAGE: usize = 40;
        let pages = r.findings.len().div_ceil(PAGE);
        if pages > 1 {
            let turn = |id: &'static str, label: &str, page: usize| {
                material::control(
                    Button::new(id)
                        .label(t.text(label))
                        .disabled(page == r.page)
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if let Some(Ok(report)) = &mut s.tools.health {
                                report.page = page;
                                cx.notify();
                            }
                        })),
                )
            };
            body = body.child(
                h_flex()
                    .gap_3()
                    .child(turn("prior-health", "Previous", r.page.saturating_sub(1)))
                    .child(format!("{} / {pages}", r.page + 1))
                    .child(turn("next-health", "Next", (r.page + 1).min(pages - 1))),
            );
        }
        let mut last = "";
        for (n, (kind, path)) in r.findings.iter().enumerate().skip(PAGE * r.page).take(PAGE) {
            if last != *kind {
                last = kind;
                body = body.child(div().text_color(rgb(0x99ccff)).child(t.text(kind)));
            }
            body = body.child(gpui_base::SelectableText::new(("health", n), path.clone()));
        }
        body
    }
}
