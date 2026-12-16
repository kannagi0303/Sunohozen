//! Render Markdown locally without resolving images, hyperlinks or raw HTML.
use eframe::egui::{Color32, FontId, TextFormat, text::LayoutJob};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};

pub fn preview(raw: &str) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut size = 16.;
    let mut strong = false;
    let mut italic = false;
    let mut code = false;
    let mut link = false;
    let mut lists = Vec::new();
    let mut line = false;
    for event in Parser::new(raw) {
        let (text, mono) = match event {
            Event::Start(Tag::Heading { level, .. }) => {
                size = 26. - (level as u8 as f32 - 1.) * 1.5;
                continue;
            }
            Event::Start(Tag::Strong) => {
                strong = true;
                continue;
            }
            Event::End(TagEnd::Strong) => {
                strong = false;
                continue;
            }
            Event::Start(Tag::Emphasis) => {
                italic = true;
                continue;
            }
            Event::End(TagEnd::Emphasis) => {
                italic = false;
                continue;
            }
            Event::Start(Tag::Link { .. }) => {
                link = true;
                continue;
            }
            Event::End(TagEnd::Link) => {
                link = false;
                continue;
            }
            Event::Start(Tag::CodeBlock(_)) => {
                code = true;
                continue;
            }
            Event::Start(Tag::List(start)) => {
                lists.push(start);
                continue;
            }
            Event::End(TagEnd::List(_)) => {
                lists.pop();
                continue;
            }
            Event::Start(Tag::Item) => {
                let indent = "    ".repeat(lists.len().saturating_sub(1));
                let marker = match lists.last_mut() {
                    Some(Some(num)) => {
                        let value = format!("{num}. ");
                        *num = num.saturating_add(1);
                        value
                    }
                    _ => "• ".to_string(),
                };
                (format!("{indent}{marker}"), false)
            }
            Event::Start(Tag::BlockQuote(_)) => ("▏ ".into(), false),
            Event::End(
                TagEnd::Paragraph
                | TagEnd::Heading(_)
                | TagEnd::Item
                | TagEnd::CodeBlock
                | TagEnd::BlockQuote(_),
            )
            | Event::HardBreak
            | Event::SoftBreak => {
                size = 16.;
                code = false;
                line = true;
                continue;
            }
            Event::Rule => ("────────────".into(), false),
            Event::Code(t) => (t.into_string(), true),
            Event::Text(t) => (t.into_string(), code),
            _ => continue,
        };
        if line && !job.text.is_empty() && !job.text.ends_with('\n') {
            job.append("\n", 0., TextFormat::default())
        }
        line = false;
        let color = if link || mono {
            Color32::from_rgb(142, 201, 255)
        } else if strong || size > 16. {
            Color32::WHITE
        } else {
            Color32::from_gray(213)
        };
        job.append(
            &text,
            0.,
            TextFormat {
                font_id: if mono {
                    FontId::monospace(15.)
                } else {
                    FontId::proportional(if strong { size + 1. } else { size })
                },
                color,
                italics: italic,
                background: if mono {
                    Color32::from_gray(44)
                } else {
                    Color32::TRANSPARENT
                },
                ..Default::default()
            },
        );
    }
    job
}
