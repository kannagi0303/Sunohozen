mod insights;
use super::*;
pub(super) fn song(ctx: &eframe::egui::Context, app: &App, i: usize, w: f32) -> Vec<Node> {
    let s = &app.lib.songs[i];
    let key = s.key();
    let mut commands = vec![btn(app.back_label(), Back, 146.), space()];
    if s.local() {
        commands.push(btn("編輯資料", EditLocal(Some(i), false), 100.));
    }
    if app.states[i] == Status::Changed {
        commands.push(btn("查看差異", Open(Page::Diff(key.clone())), 110.))
    }
    if !s.id().is_empty() && (app.linked || app.connected()) && app.states[i] != Status::Local {
        if s.local() {
            commands.push(btn("比對更新", Compare(i), 90.));
        }
        commands.push(button("備份", Backup(i), true).width(Pixel(92.)))
    }
    let side = (w * 0.20).clamp(192., 226.);
    let mut out = vec![bar(commands, 34.)];
    let mut actions = Vec::new();
    let primary = Pixel(112.);
    if s.audio.is_some() {
        let playing = app
            .playback
            .as_ref()
            .is_some_and(|p| p.song == i && !p.player.is_paused() && !p.ended());
        let label = if playing { "暫停" } else { "播放" };
        actions.push(button(label, Play(i), true).width(primary));
    } else if !s.id().is_empty() {
        if let Some(stage) = app.download_stage(&key) {
            actions.push(
                block(DownloadStage(stage.to_owned()))
                    .width(primary)
                    .decorate(Frost),
            );
        } else {
            actions.push(button("下載", Download(i, false), true).width(primary));
        }
    }
    let cover = block(HeroCover(i)).width(Pixel(side)).height(Pixel(side));
    let copy = |value: &str| {
        if value.is_empty() {
            block(Blank).width(Pixel(0.))
        } else {
            btn("複製", Copy(value.to_owned()), 30.)
        }
    };
    let details = s.detail_text(&app.cloud);
    let description = details.caption;
    let prompt = details.prompt;
    let caption = plain(if description.trim().is_empty() {
        details.placeholder
    } else {
        description
    });
    let h = measure(ctx, &caption, w - side - 54.);
    let hero_height = side.max(135. + h);
    let meta = rows([
        bar(
            [
                rows([text(s.display_name(), 21.), text(s.date(), 14.)]).width(Star(1.)),
                block(SyncStatus(i)).width(Pixel(250.)),
            ],
            60.,
        ),
        bar(
            [
                text("說明", 14.).width(Pixel(36.)),
                copy(description),
                space(),
            ],
            28.,
        ),
        block(Markdown(caption)).height(Pixel(h)),
        block(Blank).height(Star(1.)),
        {
            actions.push(space());
            bar(actions, 34.)
        },
    ])
    .gap(3.)
    .width(Star(1.));
    let pad = Insets {
        left: 14.,
        right: 14.,
        top: 14.,
        bottom: 14.,
    };
    out.push(
        cols([cover, meta])
            .gap(20.)
            .padding(pad)
            .height(Pixel(hero_height + 28.))
            .decorate(Frost),
    );
    out.push(bar(
        [
            button("風格", Toggle("style"), app.flags.contains("style")).width(Pixel(85.)),
            copy(&s.style),
            button(
                "反向風格",
                Toggle("negative"),
                app.flags.contains("negative"),
            )
            .width(Pixel(104.)),
            copy(&s.negative_style),
            space(),
        ],
        32.,
    ));
    for (flag, value) in [("style", &s.style), ("negative", &s.negative_style)] {
        if app.flags.contains(flag) {
            out.push(prose(
                ctx,
                plain(if value.is_empty() {
                    "尚無資料"
                } else {
                    value
                }),
                w,
            ))
        }
    }
    if !prompt.trim().is_empty() {
        out.push(bar(
            [
                section("生曲提示詞").width(Pixel(100.)),
                copy(prompt),
                space(),
            ],
            30.,
        ));
        out.push(prose(ctx, plain(prompt), w));
    }
    let sections = insights::panel(ctx, app, i, w, &mut out);
    let synced = !s.timeline.0.is_empty() && !app.flags.contains("raw");
    let mut tools = vec![section("歌詞").width(Pixel(52.))];
    tools.push(if synced && s.audio.is_some() {
        text("拖曳選取 · 雙擊跳播", 14.).width(Star(1.))
    } else {
        space()
    });
    if !s.timeline.0.is_empty() {
        tools.push(btn(
            if synced {
                "查看原始歌詞"
            } else {
                "查看同步歌詞"
            },
            Toggle("raw"),
            132.,
        ))
    }
    if !s.lyric.is_empty() {
        tools.extend([
            btn("複製完整歌詞", Copy(s.lyric.clone()), 32.),
            btn("複製乾淨歌詞", Copy(crate::lyrics::clean(&s.lyric)), 32.),
        ])
    }
    if synced && s.local() && !s.id().is_empty() {
        tools.push(btn("更新時間軸", Align(i), 112.));
    }
    let tools = bar(tools, 38.);
    out.push(if app.flags.contains("show_lyrics") {
        tools.scroll_into_view(Align::Min)
    } else {
        tools
    });
    if s.timeline.0.is_empty() && s.local() {
        let mut notice = vec![
            text(
                if s.id().is_empty() {
                    "缺少 Suno ID，無法取得時間軸"
                } else if s.legacy_timing {
                    "只有舊版時間軸。更新後即可逐字同步，雙擊歌詞跳轉。"
                } else {
                    "尚無官方時間軸。更新後即可逐字同步，雙擊歌詞跳轉。"
                },
                15.,
            )
            .width(Star(1.)),
        ];
        if !s.id().is_empty() {
            notice.push(button("更新時間軸", Align(i), true).width(Pixel(130.)))
        }
        out.push(
            bar(notice, 46.)
                .padding(Insets {
                    left: 12.,
                    right: 6.,
                    top: 6.,
                    bottom: 6.,
                })
                .decorate(Frost),
        )
    }
    if synced {
        let mut height = 0.;
        let mut previous = None;
        let lines = s
            .timeline
            .0
            .iter()
            .enumerate()
            .map(|(j, _)| {
                let h = measure(ctx, &crate::views::line(app, i, j, 0., false, 16.), w);
                let gap = section_gap(&sections, &mut previous, s.timeline.start(j));
                height += h + gap;
                let line = rows([block(Words(i, j))])
                    .decorate(Line(i, j))
                    .height(Pixel(h));
                if gap > 0. {
                    rows([block(Blank).height(Pixel(gap)), line])
                        .gap(0.)
                        .height(Pixel(h + gap))
                } else {
                    line
                }
            })
            .collect::<Vec<_>>();
        out.push(rows(lines).gap(0.).height(Pixel(height)))
    } else if s.lyric.is_empty() {
        out.push(text("尚無已保存的歌詞", 18.));
    } else {
        out.push(prose(ctx, plain(&s.lyric), w));
    }
    if !s.local() {
        return out;
    }
    out.push(bar(
        [
            section("Note").width(Pixel(56.)),
            copy(&s.note),
            space(),
            btn("編輯 Note", EditLocal(Some(i), true), 112.),
        ],
        36.,
    ));
    if s.note.is_empty() {
        out.push(text("尚無筆記", 16.))
    } else {
        out.push(prose(ctx, crate::note::preview(&s.note), w))
    }
    out
}
use eframe::egui::{self, text::LayoutJob};
fn plain(t: &str) -> LayoutJob {
    LayoutJob::simple(
        t.trim().to_owned(),
        egui::FontId::proportional(16.),
        crate::style::INK,
        f32::INFINITY,
    )
}
fn measure(ctx: &egui::Context, job: &LayoutJob, w: f32) -> f32 {
    let mut job = job.clone();
    crate::views::body_format(&mut job, w);
    ctx.fonts_mut(|f| f.layout_job(job)).size().y.ceil()
}
fn prose(ctx: &egui::Context, job: LayoutJob, w: f32) -> Node {
    let h = measure(ctx, &job, w);
    block(Markdown(job)).height(Pixel(h))
}
pub(super) fn edit_page(ctx: &egui::Context, app: &App, w: f32) -> Vec<Node> {
    let d = &app.draft;
    let heading = if d.review {
        "確認本機變更"
    } else if d.note {
        "編輯 Note"
    } else if d.uid.is_empty() {
        "新增本機歌曲"
    } else {
        "編輯本機資料"
    };
    let mut out = vec![bar(
        [
            btn(if d.discard { "確認放棄" } else { "取消" }, Back, 100.),
            text(heading, 24.).width(Star(1.)),
        ],
        42.,
    )];
    if d.discard {
        out.push(text("仍有未保存內容，再按一次確認放棄。", 16.))
    }
    if !d.note {
        out.push(text(
            "僅保存至本機。備份只補空白欄位，手動修改須確認後才會保存。",
            15.,
        ))
    }
    for (n, name) in crate::local_edit::FIELDS.iter().enumerate() {
        if (n == 7) != d.note {
            continue;
        }
        if d.review {
            if d.original[n] != d.values[n] {
                out.push(section(name));
                if !d.original[n].is_empty() {
                    out.push(paragraph(&format!("原內容\n{}", d.original[n]), w))
                }
                out.push(paragraph(
                    &format!(
                        "變更後\n{}",
                        if d.values[n].is_empty() {
                            "（清空）"
                        } else {
                            &d.values[n]
                        }
                    ),
                    w,
                ));
            }
        } else if d.editable(n) {
            out.push(text(*name, 16.));
            let lines = d.values[n]
                .split('\n')
                .map(|l| {
                    l.chars()
                        .count()
                        .div_ceil(((w - 50.) / 17.) as usize)
                        .max(1)
                })
                .sum::<usize>();
            let h = if n < 3 {
                36.
            } else {
                (26. * lines as f32 + 36.).max(if n >= 6 { 280. } else { 96. })
            };
            if d.note {
                out.push(bar(
                    [
                        text("Markdown", 15.).width(Star(1.)),
                        text("即時預覽", 15.).width(Star(1.)),
                    ],
                    28.,
                ));
                out.push(
                    cols([
                        block(Field(n)).width(Star(1.)),
                        prose(ctx, crate::note::preview(&d.values[n]), w / 2. - 16.)
                            .height(Star(1.))
                            .width(Star(1.)),
                    ])
                    .gap(18.)
                    .height(Pixel((h * 2.).max(360.))),
                );
            } else {
                out.push(block(Field(n)).height(Pixel(h)));
            }
        } else {
            out.push(text(format!("Suno ID    {}", d.values[n]), 15.))
        }
    }
    let mut actions = vec![space()];
    if d.review {
        actions.push(btn("返回編輯", Review(false), 115.));
        actions.push(button("確認保存", SaveDraft, true).width(Pixel(124.)));
    } else if d.values != d.original || d.uid.is_empty() {
        actions.push(button("檢視變更", Review(true), true).width(Pixel(130.)));
    }
    out.push(bar(actions, 40.));
    out
}
fn section_gap(
    sections: &[(f64, String)],
    previous: &mut Option<usize>,
    start: Option<f64>,
) -> f32 {
    let Some(t) = start else {
        return 0.;
    };
    let section = sections.partition_point(|(time, _)| *time <= t);
    if previous.replace(section).is_some_and(|old| section > old) {
        16.
    } else {
        0.
    }
}
