use super::*;

pub(super) fn gallery(app: &App, i: usize, w: f32, tail: f32) -> Node {
    let song = &app.lib.songs[i];
    let current = song.cover_path();
    let count = |cloud| {
        if app.cloud_tab == cloud {
            app.gallery.len()
        } else {
            app.other_covers.len()
        }
    };
    let header = bar(
        [
            btn(app.back_label(), Back, 146.),
            text(song.display_name(), 17.).width(Star(1.)),
            button(
                format!("本機封面  {}", count(false)),
                CoverSource(i, false),
                !app.cloud_tab,
            )
            .width(Pixel(126.)),
            button(
                format!("Suno 封面  {}", count(true)),
                CoverSource(i, true),
                app.cloud_tab,
            )
            .width(Pixel(126.)),
            btn("新增封面", AddCovers(i), 104.),
        ],
        36.,
    );
    let left = (w * 0.39).clamp(370., 540.);
    let preview = if let Some(path) = app.gallery.get(app.preview) {
        let selected = Some(path) == current.as_ref();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let origin = if song.cloud_cover.as_deref() == Some(name.as_ref()) {
            "Suno 使用封面 · 上次備份"
        } else if app.cloud_tab {
            "Suno 封面備份"
        } else {
            "本機封面"
        };
        let action = if selected {
            text("目前使用中", 14.).width(Pixel(116.))
        } else {
            button("設為目前封面", UseCover(i), true).width(Pixel(116.))
        };
        rows([
            block(GalleryCover(app.preview, true, selected)).height(Star(1.)),
            text(origin, 14.),
            text(name, 15.).height(Pixel(46.)),
            bar(
                [
                    btn("檢視原圖", ViewCover(i, false), 88.),
                    btn("開啟資料夾", ViewCover(i, true), 106.),
                    space(),
                    action,
                ],
                34.,
            ),
        ])
        .gap(8.)
    } else {
        rows([
            text(
                if app.cloud_tab {
                    "尚未備份 Suno 封面"
                } else {
                    "尚無本機封面"
                },
                17.,
            ),
            space(),
        ])
    }
    .padding(Insets {
        left: 14.,
        right: 14.,
        top: 14.,
        bottom: 14.,
    })
    .decorate(Frost)
    .width(Pixel(left));
    let right = w - left - 32.;
    let n = ((right + 12.) / 154.).floor().clamp(2., 8.) as usize;
    let mut grid = Vec::new();
    for (row, chunk) in app.gallery.chunks(n).enumerate() {
        let mut cells: Vec<_> = chunk
            .iter()
            .enumerate()
            .map(|(j, path)| {
                block(GalleryCover(
                    row * n + j,
                    false,
                    Some(path) == current.as_ref(),
                ))
                .width(Star(1.))
            })
            .collect();
        cells.extend((chunk.len()..n).map(|_| space()));
        grid.push(
            cols(cells)
                .gap(12.)
                .height(Pixel((right - 12. * (n - 1) as f32) / n as f32 + 36.)),
        );
    }
    if grid.is_empty() {
        grid.push(text(
            if app.cloud_tab {
                "回到歌曲頁備份封面後，即可在這裡查看。"
            } else {
                "按「新增封面」加入自己的圖片。"
            },
            15.,
        ));
    }
    if tail > 0. {
        grid.push(block(Blank).height(Pixel(tail)));
    }
    let preview = rows([preview.height(Star(1.))])
        .width(Pixel(left))
        .padding(Insets {
            bottom: tail,
            ..Default::default()
        });
    let thumbnails =
        UiElement::vertical_scroll(scroll_id(app), rows(grid).gap(12.)).width(Star(1.));
    rows([
        header,
        cols([preview, thumbnails]).gap(16.).height(Star(1.)),
    ])
    .gap(14.)
    .padding(Insets {
        left: 20.,
        right: 20.,
        top: 12.,
        bottom: 16.,
    })
}
