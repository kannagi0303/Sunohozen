use super::playback::clock;
use super::*;
use serde_json::Value;
fn show(v: &Value) -> String {
    match v {
        Value::Null => "—".into(),
        Value::Bool(b) => if *b { "是" } else { "否" }.into(),
        Value::String(s) => s.clone(),
        Value::Array(list) => list.iter().map(show).collect::<Vec<_>>().join("、"),
        Value::Object(_) if v["label"].is_string() && v["probability"].is_number() => format!(
            "{} ({:.0}%)",
            show(&v["label"]),
            v["probability"].as_f64().unwrap_or_default() * 100.
        ),
        Value::Object(map) => map
            .iter()
            .map(|(k, v)| format!("{k} {}", show(v)))
            .collect::<Vec<_>>()
            .join(" · "),
        _ => v.to_string(),
    }
}
fn relations(app: &Collection, i: usize, data: &Value) -> String {
    let s = &app.lib.songs[i];
    let parent = app
        .lib
        .groups
        .iter()
        .find(|g| g.members.iter().any(|m| m.uid == s.uid))
        .map(|g| g.primary_uid.as_str());
    let mut lines = vec![];
    for (name, kind) in [
        ("cover_audio_id", "翻唱"),
        ("extend_audio_id", "延伸"),
        ("mashup_clip_ids", "混搭"),
        ("reference_audio_ids", "參考"),
    ] {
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
                lines.push(format!("{kind}　{id}（作品庫未收錄）"));
                continue;
            };
            let check = if !s.local() || !source.local() {
                "尚未核對"
            } else if parent == Some(source.uid.as_str()) {
                "與手動上層一致"
            } else if app.family(i).is_some_and(|f| Some(f) == app.family(j)) {
                "同家族，非直接上層"
            } else {
                "未在同一家族"
            };
            lines.push(format!("{kind}　{}（{check}）", source.display_name()));
        }
    }
    if lines.is_empty() {
        lines.push("未提供來源關係".into());
    }
    if let Some(f) = app
        .family(i)
        .map(|k| &app.lib.families[k])
        .filter(|x| x.len() > 1)
    {
        lines.push(format!(
            "手動家族　{}　共 {} 首",
            app.lib.songs[f[0].0].display_name(),
            f.len()
        ));
    }
    lines.join("\n")
}
pub(super) fn information(app: &Collection, i: usize, d: &Value, expanded: bool) -> Div {
    let s = &app.lib.songs[i];
    let a = &d["analysis"];
    let sections = crate::backup::insights::sections(d);
    let mut lines = vec![];
    let status = d["analysis_status"].as_str().unwrap_or(if s.local() {
        "尚未查詢"
    } else {
        "備份後可查詢"
    });
    lines.push((
        "音樂分析",
        format!(
            "{} BPM    ·    調性 {}    ·    拍號 {}    ·    {}",
            show(&a["bpm"]),
            show(&a["key"]),
            show(&a["time_signature"]),
            status
        ),
    ));
    let visibility = match d["visibility"].as_str() {
        Some("public") => "公開",
        Some("private") => "私人",
        _ => "未知",
    };
    lines.push((
        "作品庫",
        format!(
            "{}    ·    {visibility}    ·    已喜歡 {}    ·    曾下載或匯出 {}    ·    允許重混 {}",
            app.states[i].label(),
            show(&d["liked"]),
            show(&d["downloaded"]),
            show(&d["can_remix"])
        ),
    ));
    lines.push((
        "生成設定",
        format!(
            "模型 {}    ·    Max {}    ·    人聲 {}    ·    類型 {}",
            show(&d["model"]),
            show(&d["max_mode"]),
            show(&d["vocal_gender"]),
            show(&d["type"])
        ),
    ));
    if expanded {
        let c = &d["controls"];
        lines.push((
            "生成參數",
            format!(
                "發散度 {}    ·    風格影響 {}    ·    音訊影響 {}    ·    多樣性 {}",
                show(&c["weirdness"]),
                show(&c["style_influence"]),
                show(&c["audio_influence"]),
                show(&c["variety"])
            ),
        ));
        lines.push((
            "作品狀態",
            format!(
                "生成 {}    ·    來源類別 {}    ·    純音樂 {}    ·    待發布 {}",
                show(&d["clip_status"]),
                show(&d["origin"]),
                show(&d["instrumental"]),
                show(&d["publish_pending"])
            ),
        ));
        lines.push(("官方來源", relations(app, i, d)));
        if !a.is_null() {
            let duration = a["duration_s"]
                .as_f64()
                .map(clock)
                .unwrap_or_else(|| "—".into());
            lines.push((
                "結構摘要",
                format!(
                    "長度 {duration}    ·    節拍 {}    ·    段落 {}",
                    show(&d["beat_count"]),
                    if sections.is_empty() {
                        "—".to_owned()
                    } else {
                        sections.len().to_string()
                    }
                ),
            ));
        }
        for (k, label) in [("terms", "特徵"), ("labels", "標籤")] {
            if let Some(list) = a[k].as_array()
                && !list.is_empty()
            {
                let mut summary = list
                    .iter()
                    .take(12)
                    .map(show)
                    .collect::<Vec<_>>()
                    .join("、");
                if list.len() > 12 {
                    summary.push_str(&format!(" … 共 {} 項", list.len()));
                }
                lines.push((label, summary));
            }
        }
        if !sections.is_empty() {
            lines.push((
                "樂曲段落",
                sections
                    .iter()
                    .map(|(t, label)| format!("{}  {}", clock(*t), label))
                    .collect::<Vec<_>>()
                    .join("    ·    "),
            ));
        }
        lines.push((
            "資料說明",
            "— 表示未提供。生成參數採官方原值，官方來源只供核對。".into(),
        ));
    }
    glass()
        .p_3()
        .child(v_flex().gap_2().children(lines.into_iter().enumerate().map(
            |(n, (label, value))| {
                h_flex()
                    .gap_2()
                    .child(div().w(px(95.)).text_color(rgb(0xb2bdc7)).child(label))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(gpui_base::SelectableText::new(("info", n), value)),
                    )
            },
        )))
}
