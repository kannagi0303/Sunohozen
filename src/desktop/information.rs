use super::playback::clock;
use super::*;
use serde_json::Value;
fn show(t: localeyaml::Scope<'_>, v: &Value) -> String {
    match v {
        Value::Null => "—".into(),
        Value::String(s) if s.trim().is_empty() => "—".into(),
        Value::Bool(b) => t.text(if *b { "Yes" } else { "No" }),
        Value::String(s) => s.clone(),
        Value::Array(list) => list
            .iter()
            .map(|v| show(t, v))
            .collect::<Vec<_>>()
            .join("、"),
        Value::Object(_) if v["label"].is_string() && v["probability"].is_number() => format!(
            "{} ({:.0}%)",
            show(t, &v["label"]),
            v["probability"].as_f64().unwrap_or_default() * 100.
        ),
        Value::Object(map) => map
            .iter()
            .map(|(k, v)| format!("{k} {}", show(t, v)))
            .collect::<Vec<_>>()
            .join(" · "),
        _ => v.to_string(),
    }
}
pub(super) fn source_links(
    t: localeyaml::Scope<'_>,
    app: &Collection,
    i: usize,
    data: &Value,
) -> Vec<String> {
    let s = &app.lib.songs[i];
    let parent = app
        .lib
        .groups
        .iter()
        .find(|g| g.members.iter().any(|m| m.uid == s.uid))
        .map(|g| g.primary_uid.as_str());
    let mut lines = vec![];
    for (name, kind) in [
        ("cover_audio_id", "Cover"),
        ("extend_audio_id", "Extension"),
        ("mashup_clip_ids", "Mashup"),
        ("reference_audio_ids", "Reference"),
    ] {
        let kind = t.text(kind);
        let v = &data[name];
        for id in v
            .as_str()
            .into_iter()
            .chain(v.as_array().into_iter().flatten().filter_map(Value::as_str))
            .filter(|id| !id.is_empty())
        {
            let Some((j, source)) = app
                .lib
                .songs
                .iter()
                .enumerate()
                .find(|(_, x)| x.id().eq_ignore_ascii_case(id))
            else {
                lines.push(format!("{kind}（{}）", t.text("Not in library")));
                continue;
            };
            let check = if !s.local() || !source.local() {
                t.text("Not checked")
            } else if parent == Some(source.uid.as_str()) {
                t.text("Matches parent")
            } else if app.family(i).is_some_and(|f| Some(f) == app.family(j)) {
                t.key("IndirectRelation", "Same family, indirect")
            } else {
                t.text("Different family")
            };
            lines.push(format!("{kind}　{}（{}）", source.display_name(), check));
        }
    }
    if lines.is_empty() {
        lines.push(t.key("NoSources", "No source links"));
    }
    lines
}
fn relations(t: localeyaml::Scope<'_>, app: &Collection, i: usize, data: &Value) -> String {
    let mut lines = source_links(t, app, i, data);
    lines.retain(|s| s != &t.key("NoSources", "No source links"));
    if let Some(f) = app
        .family(i)
        .map(|k| &app.lib.families[k])
        .filter(|x| x.len() > 1)
    {
        lines.push(t.format(
            "Family",
            "Family: {title} · Songs: {count}",
            &[
                ("title", app.lib.songs[f[0].0].display_name()),
                ("count", &f.len().to_string()),
            ],
        ));
    }
    lines.join("\n")
}
fn heading(label: String) -> Div {
    div()
        .text_color(rgb(0x9fd2ff))
        .font_weight(FontWeight::SEMIBOLD)
        .pt_2()
        .pb_1()
        .border_b_1()
        .border_color(rgba(0xffffff20))
        .child(label)
}
pub(super) fn information(cx: &App, app: &Collection, i: usize, d: &Value) -> Div {
    let a = &d["analysis"];
    let mut lines = Vec::new();
    let field = |t: localeyaml::Scope<'_>, label: &str, v: &Value| {
        if v.is_null() || v.as_str().is_some_and(|v| v.trim().is_empty()) {
            return String::new();
        }
        format!("{} {}", t.text(label), show(t, v))
    };
    let row = |parts: &[String]| {
        parts
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty() && !s.ends_with('—') && !s.starts_with('—'))
            .collect::<Vec<_>>()
            .join("  ·  ")
    };

    let t = lang(cx, "Song.Information.Library");
    lines.push((
        t.text("Library"),
        row(&[
            format!(
                "{} {}",
                t.text("Liked"),
                show(lang(cx, "Song.Information.Library.LikedValue"), &d["liked"])
            ),
            format!(
                "{} {}",
                t.key("ExportHistory", "Downloaded or exported"),
                show(
                    lang(cx, "Song.Information.Library.ExportValue"),
                    &d["downloaded"]
                )
            ),
            format!(
                "{} {}",
                t.text("Remix allowed"),
                show(
                    lang(cx, "Song.Information.Library.RemixValue"),
                    &d["can_remix"]
                )
            ),
        ]),
    ));
    let t = lang(cx, "Song.Information.Settings");
    lines.push((
        t.text("Settings"),
        row(&[
            field(t, "Model", &d["model"]),
            format!(
                "{} {}",
                t.text("Max"),
                show(
                    lang(cx, "Song.Information.Settings.MaxValue"),
                    &d["max_mode"]
                )
            ),
            field(t, "Vocals", &d["vocal_gender"]),
            field(t, "Type", &d["type"]),
        ]),
    ));
    let c = &d["controls"];
    let t = lang(cx, "Song.Information.Parameters");
    lines.push((
        t.text("Parameters"),
        row(&[
            field(t, "Weirdness", &c["weirdness"]),
            field(t, "Style influence", &c["style_influence"]),
            field(t, "Audio influence", &c["audio_influence"]),
            field(t, "Variety", &c["variety"]),
        ]),
    ));
    let t = lang(cx, "Song.Information.Status");
    lines.push((
        t.text("Status"),
        row(&[
            field(t, "Origin", &d["origin"]),
            format!(
                "{} {}",
                t.text("Instrumental"),
                show(
                    lang(cx, "Song.Information.Status.InstrumentalValue"),
                    &d["instrumental"]
                )
            ),
            format!(
                "{} {}",
                t.text("Pending release"),
                show(
                    lang(cx, "Song.Information.Status.ReleaseValue"),
                    &d["publish_pending"]
                )
            ),
        ]),
    ));
    let t = lang(cx, "Song.Information.Sources");
    lines.push((t.text("Source links"), relations(t, app, i, d)));
    let t = lang(cx, "Song.Information.Analysis");
    lines.push((
        t.text("Analysis"),
        row(&[
            a["bpm"]
                .as_f64()
                .map(|_| format!("♩ = {}", show(t, &a["bpm"])))
                .unwrap_or_default(),
            a["key"]
                .as_str()
                .map(|key| {
                    let key = match key.as_bytes() {
                        [note @ b'A'..=b'G', accidental @ (b'b' | b'#'), ..] => format!(
                            "{}{}{}",
                            *note as char,
                            if *accidental == b'b' { '♭' } else { '♯' },
                            &key[2..]
                        ),
                        _ => key.to_owned(),
                    };
                    format!("{} {}", t.text("Key"), key)
                })
                .unwrap_or_default(),
            field(t, "Meter", &a["time_signature"]),
        ]),
    ));
    if !a.is_null() {
        let duration = a["duration_s"]
            .as_f64()
            .map(clock)
            .unwrap_or_else(|| "—".into());
        let t = lang(cx, "Song.Information.Structure");
        lines.push((
            t.text("Structure"),
            row(&[
                format!("{} {duration}", t.text("Duration")),
                field(t, "Beats", &d["beat_count"]),
            ]),
        ));
    }
    let mut panel = glass()
        .flex()
        .flex_col()
        .flex_none()
        .p_4()
        .gap_2()
        .text_size(px(14.))
        .line_height(px(21.));
    for (n, (label, value)) in lines.into_iter().enumerate() {
        if !value.trim().is_empty() {
            panel = panel.child(heading(label)).child(
                div()
                    .pl(px(14.))
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .child(gpui_base::SelectableText::new(("metadata", n), value)),
            );
        }
    }
    let tags = a["labels"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    if !tags.is_empty() {
        let t = lang(cx, "Song.Information.Tags");
        panel = panel.child(heading(format!("{} ({})", t.text("Tags"), tags.len())));
        let mut groups = std::collections::BTreeMap::<&str, Vec<_>>::new();
        for (n, v) in tags.iter().enumerate() {
            let full = v["label"]
                .as_str()
                .or_else(|| v.as_str())
                .unwrap_or_default();
            let (group, name) = full.split_once(':').unwrap_or(("", full));
            let name = if name.is_empty() {
                show(t, v)
            } else {
                name.replace('_', " ")
            };
            groups
                .entry(group)
                .or_default()
                .push((n, name, v["probability"].as_f64()));
        }
        for (group, mut entries) in groups {
            entries.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
            if !group.is_empty() {
                panel = panel.child(
                    div()
                        .pl(px(14.))
                        .text_size(px(13.))
                        .line_height(px(20.))
                        .text_color(rgb(0xb6c9dc))
                        .child(gpui_base::SelectableText::new(
                            ("tag-group", entries[0].0),
                            t.text(group),
                        )),
                );
            }
            for (n, name, p) in entries {
                panel = panel.child(
                    h_flex()
                        .pl(px(28.))
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .w_full()
                        .gap_2()
                        .child(
                            div()
                                .w(relative(0.46))
                                .min_w_0()
                                .child(gpui_base::SelectableText::new(("tag", n), name)),
                        )
                        .when_some(p, |row, p| {
                            row.child(
                                div()
                                    .flex_1()
                                    .h(px(5.))
                                    .rounded_full()
                                    .bg(rgba(0x75bbff30))
                                    .child(
                                        div()
                                            .h_full()
                                            .rounded_full()
                                            .bg(rgb(0x76bdff))
                                            .w(relative(p.clamp(0., 1.) as f32)),
                                    ),
                            )
                            .child(
                                div().w(px(44.)).text_right().child(
                                    gpui_base::SelectableText::new(
                                        ("score", n),
                                        format!("{:.0}%", p * 100.),
                                    ),
                                ),
                            )
                        }),
                );
            }
        }
    }
    if let Some(terms) = a["terms"].as_array().filter(|v| !v.is_empty()) {
        let t = lang(cx, "Song.Information.Features");
        panel = panel
            .child(heading(format!("{} ({})", t.text("Features"), terms.len())))
            .child(
                h_flex()
                    .pl(px(28.))
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .flex_wrap()
                    .w_full()
                    .children(terms.iter().enumerate().map(|(n, v)| {
                        div()
                            .w(relative(0.5))
                            .pr_1()
                            .py_1()
                            .child(gpui_base::SelectableText::new(("feature", n), show(t, v)))
                    })),
            );
    }
    panel
}
