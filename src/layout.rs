mod detail;
mod gallery;
use crate::{
    App,
    catalog::Status,
    chrome::Control,
    ui::{
        Action::{self, *},
        Page,
    },
};
use detail::{edit_page, song};
use eframe::egui::{Align, Id};
use egui_rell::{Insets, LayoutLength::*, UiElement, block, cols, rows};
use gallery::gallery;
use std::path::PathBuf;

pub enum Part {
    SyncStatus(usize),
    Social([String; 3]),
    DownloadStage(String),
    Markdown(eframe::egui::text::LayoutJob),
    Field(usize),
    Chrome(Control),
    Frost,
    VersionName(usize),
    Text(String, f32),
    Button(String, Action, bool),
    Blank,
    Card(usize, usize, usize),
    VersionRow(usize, String),
    Cover(usize, Option<PathBuf>),
    HeroCover(usize),
    GalleryCover(usize, bool, bool),
    Line(usize, usize),
    Words(usize, usize),

    Player(crate::player_panel::Control),
}
use Part::*;
type Node = UiElement<Part>;
fn text(s: impl Into<String>, size: f32) -> Node {
    block(Text(s.into(), size)).height(Pixel(size + 12.))
}
fn button(s: impl Into<String>, action: Action, on: bool) -> Node {
    block(Button(s.into(), action, on))
}
fn btn(s: impl Into<String>, action: Action, w: f32) -> Node {
    button(s, action, false).width(Pixel(w))
}
fn space() -> Node {
    block(Blank).width(Star(1.))
}
fn bar(items: impl IntoIterator<Item = Node>, h: f32) -> Node {
    cols(items).gap(9.).height(Pixel(h))
}
fn section(t: &str) -> Node {
    text(t, 20.)
}
fn paragraph(t: &str, w: f32) -> Node {
    let lines = t
        .lines()
        .map(|l| {
            l.chars()
                .count()
                .div_ceil((w / 17.).max(1.) as usize)
                .max(1)
        })
        .sum::<usize>();
    text(t, 16.).height(Pixel(24. * lines.max(1) as f32 + 8.))
}
fn play(app: &App, i: usize) -> Node {
    if app.lib.songs[i].audio.is_none() || app.selecting && app.page == Page::Shelf {
        return block(Blank).width(Pixel(1.));
    }
    let running = app
        .playback
        .as_ref()
        .is_some_and(|p| p.song == i && !p.ended() && !p.player.is_paused());
    btn(if running { "Ⅱ" } else { "▶" }, Play(i), 39.)
}
fn version(app: &App, i: usize, label: &str) -> Node {
    bar(
        [
            block(VersionRow(i, label.to_string())).width(Star(1.)),
            play(app, i),
        ],
        38.,
    )
}
fn columns(app: &App, w: f32) -> usize {
    if app.settings.columns == 0 {
        ((w + 24.) / 214.) as usize
    } else {
        app.settings.columns as usize
    }
    .clamp(2, 8)
}
fn shelf(app: &App, w: f32) -> Vec<Node> {
    let visible = app.visible();
    let mut header = vec![
        block(Chrome(Control::Filter)).width(Pixel(96.)),
        text(format!("{} 組", visible.len()), 14.).width(Pixel(62.)),
        btn(
            if app.oldest {
                "舊到新 ↑"
            } else {
                "新到舊 ↓"
            },
            Sort,
            88.,
        ),
        space(),
    ];
    if app.waiting.is_some() {
        header.push(btn("套用新清單", Apply, 106.));
    }
    if app.selecting {
        header.push(btn(
            format!("查看已選（{}）", app.selected.len()),
            Open(Page::Selected),
            150.,
        ));
        header.push(btn("取消選取", SelectMode, 96.))
    } else {
        header.extend([
            btn("選取作品", SelectMode, 94.),
            btn("版本管理", Open(Page::Versions), 94.),
            button("新增歌曲", EditLocal(None, false), true).width(Pixel(100.)),
        ]);
    }
    let mut out = vec![bar(header, 34.)];
    if !app.linked && !app.connected() && !app.settings.offline && !app.busy() {
        out.push(bar(
            [
                text("連結 Suno，即可在書架查看尚未備份的作品。", 15.).width(Star(1.)),
                btn("先離線使用", Skip, 110.),
                button("連結 Suno", Connect, true).width(Pixel(110.)),
            ],
            38.,
        ))
    }

    let n = columns(app, w);
    let gap = 12.;
    let side = ((w - gap * (n - 1) as f32) / n as f32).floor();
    for chunk in visible.chunks(n) {
        let mut cards = vec![];
        let mut height = 0f32;
        for &f in chunk {
            let family = &app.lib.families[f];
            let i = family[0].0;
            let card = block(Card(i, f, family.len()));
            let mut parts = vec![card.height(Pixel(side + 34.))];
            if app.selecting {
                for (child, label) in family.iter().skip(1) {
                    parts.push(version(app, *child, label))
                }
            }
            let h = side + 34. + (parts.len() - 1) as f32 * 42.;
            height = height.max(h);
            cards.push(rows(parts).gap(4.).height(Pixel(h)).width(Star(1.)));
        }
        cards.extend((chunk.len()..n).map(|_| space()));
        out.push(cols(cards).gap(gap).height(Pixel(height)))
    }
    if visible.is_empty() {
        out.push(text("沒有符合條件的作品", 18.))
    }
    out
}
pub fn scroll_id(app: &App) -> Id {
    if let Page::Gallery(key) = &app.page {
        return Id::unique(("cover-grid", key, app.cloud_tab));
    }
    if app.page == Page::Shelf {
        return Id::unique(("shelf", app.filter, app.oldest));
    }
    if app.page == Page::Edit {
        return Id::unique(("edit", &app.draft.uid, app.draft.note, app.draft.review));
    }
    Id::unique(("page", &app.page, app.filter, app.oldest))
}
pub fn page(ctx: &eframe::egui::Context, app: &App, width: f32, current: Option<usize>) -> Node {
    let w = width - 56.;
    let mut body = vec![bar([btn("← 返回", Back, 88.), space()], 36.)];
    match &app.page {
        Page::Shelf => body = shelf(app, w),
        Page::About => {
            body.push(section("關於 SunoLibrary"));
            body.push(text(
                concat!("SunoLibrary  v", env!("CARGO_PKG_VERSION")),
                21.,
            ));
            body.push(text("非官方 Suno 作品備份、整理與播放工具", 15.));
            let n = app.lib.songs.iter().filter(|s| s.local()).count();
            body.push(text(
                format!(
                    "共 {} 首歌曲　　本機 {n}　　僅雲端 {}",
                    app.lib.songs.len(),
                    app.lib.songs.len() - n
                ),
                14.,
            ));
        }
        Page::Settings => {
            body.push(text("設定", 32.));
            body.push(section("作品書架 · 每列數量"));
            body.push(bar(
                [0, 3, 4, 5, 6, 7, 8].map(|n| {
                    button(
                        if n == 0 {
                            "自動".to_owned()
                        } else {
                            n.to_string()
                        },
                        Columns(n),
                        app.settings.columns == n,
                    )
                    .width(Pixel(72.))
                }),
                38.,
            ));
            body.push(btn("Suno 個人檔案", Open(Page::Profile), 180.).height(Pixel(36.)));
        }
        Page::Profile => {
            use crate::suno::account::count;
            let u = &app.usage;
            body.push(section("Suno 個人檔案"));
            let (name, handle) = u.profile.as_ref().map_or(
                ("尚未取得個人檔案".to_owned(), String::new()),
                |p| {
                    (
                        p.display_name.clone(),
                        format!("@{}", p.handle.trim_start_matches('@')),
                    )
                },
            );
            body.push(
                cols([
                    block(Chrome(Control::Avatar)).width(Pixel(72.)),
                    rows([text(name, 21.), text(handle, 15.)]).width(Star(1.)),
                ])
                .gap(16.)
                .padding(Insets {
                    top: 12.,
                    bottom: 12.,
                    left: 12.,
                    right: 12.,
                })
                .height(Pixel(96.))
                .decorate(Frost),
            );
            body.push(section("剩餘額度"));
            body.push(bar(
                [
                    ("音樂生成", u.credits),
                    ("音樂下載", u.downloads),
                    ("視覺生成", u.visuals),
                ]
                .map(|(title, value)| {
                    text(format!("{title}　{}", count(value)), 17.).width(Star(1.))
                }),
                36.,
            ));
            if !u.plan.is_empty() {
                body.push(text(
                    format!(
                        "{}　　續訂日期　{}",
                        u.plan,
                        if u.renewal.is_empty() {
                            "—"
                        } else {
                            &u.renewal
                        }
                    ),
                    15.,
                ));
            }
            body.push(text(crate::chrome::freshness(app), 14.));
            body.push(section("帳號連結"));
            body.push(text(
                "登入會開啟系統瀏覽器。續期授權由 Windows 認證管理員保存。",
                16.,
            ));
            let mut buttons = vec![btn(
                if app.linked {
                    "重新連結或切換帳號"
                } else {
                    "連結 Suno"
                },
                Connect,
                192.,
            )];
            if app.linked {
                buttons.push(btn(
                    if app.account_action.is_some() {
                        "確認解除本機連結"
                    } else {
                        "解除連結"
                    },
                    Disconnect,
                    166.,
                ))
            }
            body.push(bar(buttons, 38.));
            let permissions = crate::suno::PERMISSIONS.map(|(key, description)| {
                let state = match &app.granted_scopes {
                    Some(granted) if granted.contains(key) => "已授權",
                    Some(_) => "未授權",
                    None if app.linked || app.connected() => "待確認",
                    None => "未連結",
                };
                bar(
                    [
                        text(key, 15.).width(Pixel(156.)),
                        text(format!("{description}　·　{state}"), 15.).width(Star(1.)),
                    ],
                    30.,
                )
            });
            body.push(rows(permissions).gap(0.).height(Pixel(180.)));
        }
        Page::Edit => body = edit_page(ctx, app, w),
        Page::Publish => body = output_page(app),
        Page::CreateFamily => {
            body.push(text("編輯作品家族", 32.));
            body.push(text(
                "指定一首根作品，其他作品可設定語言或風格與版本名稱。",
                16.,
            ));
            for (j, entry) in app.editor.entries.iter().enumerate() {
                let Some(i) = app.index(&entry.key) else {
                    continue;
                };
                let root = entry.key == app.editor.primary;
                let mut controls = vec![
                    button(if root { "根作品" } else { "設為根作品" }, Primary(j), root)
                        .width(Pixel(110.)),
                    text(app.lib.songs[i].display_name(), 17.).width(Star(1.)),
                ];
                if !root {
                    controls.push(btn(
                        if entry.language { "語言" } else { "風格" },
                        Kind(j),
                        84.,
                    ));
                    let parent = app
                        .index(&app.editor.entries[entry.parent].key)
                        .map_or("找不到作品", |p| app.lib.songs[p].display_name());
                    controls.push(block(VersionName(j)).width(Pixel(166.)));
                    controls.push(btn(format!("上層 · {parent}"), ChooseParent(j), 210.));
                }
                body.push(bar(controls, 42.));
                if app.editor.choosing == Some(j) {
                    for (n, e) in app.editor.entries.iter().enumerate() {
                        if n != j
                            && let Some(index) = app.index(&e.key)
                        {
                            body.push(
                                button(
                                    format!("直接上層    {}", app.lib.songs[index].display_name()),
                                    Parent(j, n),
                                    n == entry.parent,
                                )
                                .height(Pixel(34.)),
                            );
                        }
                    }
                }
            }
            body.push(section("版本樹預覽"));
            match app.editor.tree() {
                Err(e) => body.push(text(e, 16.)),
                Ok(tree) => {
                    for (n, depth) in tree {
                        let e = &app.editor.entries[n];
                        if let Some(i) = app.index(&e.key) {
                            let label = if depth == 0 { "根作品" } else { &e.label };
                            body.push(text(
                                format!(
                                    "{}{}    ·    {}",
                                    "　".repeat(depth),
                                    app.lib.songs[i].display_name(),
                                    label
                                ),
                                16.,
                            ))
                        }
                    }
                }
            }
            body.push(bar(
                [
                    space(),
                    button("確認保存家族", SaveFamily, true).width(Pixel(162.)),
                ],
                42.,
            ));
        }
        Page::Unlock(key) => {
            if let Some(i) = app.index(key) {
                body.push(section("確認扣除下載額度"));
                body.push(text(app.lib.songs[i].display_name(), 21.));
                body.push(text("Suno 要求扣除 1 次下載額度才能解鎖這首歌。解鎖後若傳輸或轉檔失敗，仍可能已扣額度。",16.));
                body.push(bar(
                    [
                        btn("取消", Back, 96.),
                        button("確認扣 1 次並下載 WAV", Download(i, true), true).width(Pixel(228.)),
                        space(),
                    ],
                    40.,
                ));
            }
        }
        Page::Family(key) => {
            if let Some(i) = app.index(key)
                && let Some(f) = app.family(i)
            {
                let family = &app.lib.families[f];
                body = vec![bar(
                    [
                        btn("← 回到書架", Back, 140.),
                        space(),
                        btn("編輯家族", EditFamily(f), 110.),
                    ],
                    34.,
                )];
                let n = columns(app, w);
                let side = ((w - 12. * (n - 1) as f32) / n as f32).floor();
                for chunk in family.chunks(n) {
                    let cards = chunk
                        .iter()
                        .map(|(i, _)| block(Card(*i, f, 1)).width(Star(1.)))
                        .chain((chunk.len()..n).map(|_| space()));
                    body.push(cols(cards).gap(12.).height(Pixel(side + 34.)));
                }
            }
        }
        Page::Versions | Page::Selected => {
            body.push(text(
                match app.page {
                    Page::Versions => "版本管理",
                    Page::Selected => "已選作品",
                    _ => "作品家族",
                },
                32.,
            ));
            if app.page == Page::Selected && !app.selected.is_empty() {
                let mut actions = vec![
                    btn("佈署網站", Output(true), 120.),
                    btn("另存 Markdown", Output(false), 148.),
                ];
                if app.selected.len() > 1 {
                    actions.push(btn("編輯作品家族", BeginFamily, 150.))
                }
                body.push(bar(actions, 38.))
            }
            for (group_index, f) in app.lib.families.iter().enumerate() {
                let root = &app.lib.songs[f[0].0];
                if app.page == Page::Versions && f.len() < 2 {
                    continue;
                }
                if app.page != Page::Selected {
                    body.push(bar(
                        [
                            section(&format!("{}  ·  {} 首", root.display_name(), f.len()))
                                .width(Star(1.)),
                            btn("查看家族", Open(Page::Family(root.key())), 110.),
                            btn("編輯家族", EditFamily(group_index), 110.),
                        ],
                        42.,
                    ))
                }
                for (i, label) in f {
                    if app.page != Page::Selected || app.selected.contains(&app.lib.songs[*i].key())
                    {
                        body.push(version(app, *i, label))
                    }
                }
            }
            if body.len() == 2 {
                body.push(text("目前沒有作品", 16.))
            }
        }
        Page::Gallery(_) => {}
        Page::Song(key) => {
            if let Some(i) = app.index(key) {
                body = song(ctx, app, i, w)
            }
        }
        Page::MatchBackup(key) => {
            if let Some(i) = app.index(key) {
                let incoming = &app.lib.songs[i];
                body.push(section("有同名的本機作品"));
                body.push(text(
                    format!("Suno    {}    {}", incoming.display_name(), incoming.date()),
                    17.,
                ));
                body.push(paragraph(
                    "連結只會填入 Suno ID，確認保存後可再按「備份」。若是不同作品，請另建備份。",
                    w,
                ));
                for (j, s) in crate::local_edit::candidates(&app.lib, incoming) {
                    body.push(bar(
                        [
                            text(format!("{}    {}", s.display_name(), s.date()), 17.)
                                .width(Star(1.)),
                            btn("檢視作品", Open(Page::Song(s.key())), 108.),
                            btn("核對連結", LinkBackup(i, j), 108.),
                        ],
                        38.,
                    ));
                    body.push(text(
                        format!(
                            "{}    {}",
                            s.uid,
                            s.lyric.lines().next().unwrap_or_default()
                        ),
                        14.,
                    ));
                }
                body.push(bar(
                    [space(), btn("另建備份", SeparateBackup(i), 136.)],
                    38.,
                ));
            }
        }
        Page::Diff(key) => {
            if let Some(i) = app.index(key) {
                let s = &app.lib.songs[i];
                body.push(section("資料差異"));
                if let Some(item) = app
                    .cloud
                    .iter()
                    .find(|item| item.id.eq_ignore_ascii_case(s.id()))
                {
                    for (n, (label, local, remote)) in item.differences(s).into_iter().enumerate() {
                        body.push(bar(
                            [
                                text(label, 18.).width(Star(1.)),
                                btn("檢視並採用此欄", Adopt(i, n), 154.),
                            ],
                            34.,
                        ));
                        body.push(paragraph(&format!("本機    {local}\nSuno    {remote}"), w));
                    }
                }
                body.push(text("只比對清單提供的欄位，確認後才會變更本機資料。", 15.))
            }
        }
    }
    let player = current.filter(|_| app.player_visible());
    let tail = if player.is_some() {
        crate::player_panel::HEIGHT + crate::player_panel::INSET
    } else {
        0.
    };
    let saved = app.offsets.get(&app.page).copied().unwrap_or_default();
    let content = if let Page::Gallery(key) = &app.page
        && let Some(i) = app.index(key)
    {
        gallery(app, i, w, tail).height(Star(1.))
    } else {
        UiElement::vertical_scroll(
            scroll_id(app),
            rows(body)
                .gap(if app.page == Page::Shelf { 10. } else { 14. })
                .padding(Insets {
                    left: 20.,
                    right: 28.,
                    top: 15.,
                    bottom: 28. + tail,
                }),
        )
        .initial_scroll_offset(saved)
        .height(Star(1.))
    };
    let menu_slot = |control, width| {
        rows([block(Chrome(control)).height(Star(1.))])
            .padding(Insets {
                top: 4.,
                bottom: 4.,
                left: 0.,
                right: 0.,
            })
            .width(Pixel(width))
    };
    let screen = vec![
        cols([
            block(Chrome(Control::Title)).width(Star(1.)),
            menu_slot(Control::State, crate::chrome::account_width(ctx, app)),
            menu_slot(Control::Menu, 38.),
            block(Blank).width(Pixel(10.)),
            block(Chrome(Control::Min)).width(Pixel(44.)),
            block(Chrome(Control::Max)).width(Pixel(44.)),
            block(Chrome(Control::Close)).width(Pixel(44.)),
        ])
        .height(Pixel(38.))
        .decorate(Chrome(Control::Strip)),
        content,
    ];
    let layers = player.map(|i| {
        use crate::player_panel::{HEIGHT, INSET};
        rows([crate::player_panel::layout(app, i, width)])
            .padding(Insets {
                left: INSET,
                right: INSET,
                top: 0.,
                bottom: INSET,
            })
            .with_layout(egui_rell::ElementLayoutContract {
                vertical_alignment: egui_rell::VerticalAlignment::Bottom,
                height: Pixel(HEIGHT + INSET),
                ..Default::default()
            })
    });
    UiElement::overlay(rows(screen).gap(6.).height(Star(1.)), layers).height(Star(1.))
}
fn output_page(app: &App) -> Vec<Node> {
    use crate::publish::OPTIONS;
    let plan = &app.plan;
    let mut rows_out = vec![bar(
        [
            btn("← 回到選取", Back, 128.),
            section(if plan.site {
                "佈署靜態網站"
            } else {
                "另存 Markdown"
            })
            .width(Star(1.)),
        ],
        40.,
    )];
    if plan.site {
        rows_out.push(text(
            "建立獨立網站資料夾，保留原有網站。只公開下列勾選項目，含作品識別與版本關係。",
            15.,
        ));
        rows_out.push(text(
            "音訊會原樣複製，可能含內嵌標籤。Note、Suno ID、原始資料均排除。",
            15.,
        ));
    }
    let fields: Vec<_> = OPTIONS
        .iter()
        .enumerate()
        .filter(|(n, _)| plan.allowed(*n))
        .collect();
    for chunk in fields.chunks(4) {
        rows_out.push(bar(
            chunk.iter().map(|&(i, t)| {
                button(
                    format!("{}  {}", if plan.options[i] { "✓" } else { "　" }, t),
                    OptionField(i),
                    plan.options[i],
                )
                .width(Pixel(154.))
            }),
            36.,
        ));
    }
    rows_out.push(section(&format!(
        "確認作品清單（{} 首）",
        app.selected.len()
    )));
    for song in app
        .lib
        .songs
        .iter()
        .filter(|s| app.selected.contains(&s.key()))
    {
        rows_out.push(text(
            format!(
                "{}    {}",
                song.display_name(),
                if song.local() {
                    song.date()
                } else {
                    "尚未備份，請取消選取"
                }
            ),
            16.,
        ))
    }
    let controls = if plan.confirm {
        vec![
            btn("返回調整", OutputConfirm(false), 108.),
            button("確認內容並選擇輸出位置", BuildOutput, true).width(Pixel(245.)),
        ]
    } else {
        vec![button("核對輸出內容", OutputConfirm(true), true).width(Pixel(155.))]
    };
    rows_out.push(bar(controls, 42.));
    rows_out
}
