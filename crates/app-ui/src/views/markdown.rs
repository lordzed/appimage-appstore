//! A small, dependency-free Markdown renderer for app descriptions and
//! release notes.
//!
//! It intentionally supports only the constructs the metadata cleaner keeps:
//! headings, paragraphs, bullet and numbered lists, block quotes, fenced code
//! blocks, horizontal rules, bold, inline code, and web links. Links are shown
//! both inline and as explicit buttons so they are easy to activate with a
//! mouse or keyboard; only `http(s)` targets become buttons.

use egui::text::{LayoutJob, TextFormat};
use egui::{
    vec2, Align, Color32, FontId, Frame, Label, Layout, Margin, RichText, Rounding, Stroke, Ui,
};

use crate::components::{divider, link_button, mix};
use crate::state::Action;
use crate::theme::Palette;

enum Inline {
    Text(String),
    Strong(String),
    Code(String),
    Link { label: String, url: String },
}

fn flush(plain: &mut String, out: &mut Vec<Inline>) {
    if !plain.is_empty() {
        out.push(Inline::Text(std::mem::take(plain)));
    }
}

fn is_web_url(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    matches!(rest, Some(after) if !after.is_empty() && !after.starts_with('/'))
}

fn parse_inline(input: &str) -> Vec<Inline> {
    let mut out = Vec::new();
    let mut plain = String::new();
    let mut rest = input;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("**") {
            if let Some(end) = after.find("**") {
                if end > 0 {
                    flush(&mut plain, &mut out);
                    out.push(Inline::Strong(after[..end].to_string()));
                    rest = &after[end + 2..];
                    continue;
                }
            }
        }
        if let Some(after) = rest.strip_prefix('`') {
            if let Some(end) = after.find('`') {
                if end > 0 {
                    flush(&mut plain, &mut out);
                    out.push(Inline::Code(after[..end].to_string()));
                    rest = &after[end + 1..];
                    continue;
                }
            }
        }
        if let Some(after_open) = rest.strip_prefix('[') {
            if let Some(close) = after_open.find("](") {
                let label = &after_open[..close];
                let after = &after_open[close + 2..];
                if let Some(paren) = after.find(')') {
                    let url = &after[..paren];
                    if !label.is_empty() && is_web_url(url) {
                        flush(&mut plain, &mut out);
                        out.push(Inline::Link {
                            label: label.to_string(),
                            url: url.to_string(),
                        });
                        rest = &after[paren + 1..];
                        continue;
                    }
                }
            }
        }
        let ch = rest.chars().next().unwrap_or(' ');
        plain.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    flush(&mut plain, &mut out);
    out
}

fn push_segment(job: &mut LayoutJob, text: &str, format: TextFormat) {
    if !text.is_empty() {
        job.append(text, 0.0, format);
    }
}

fn inline_job(
    input: &str,
    pal: &Palette,
    size: f32,
    strong_color: Color32,
    body_color: Color32,
    max_width: f32,
) -> (LayoutJob, Vec<(String, String)>) {
    let mut job = LayoutJob::default();
    job.wrap.max_width = max_width.max(40.0);
    let mut links = Vec::new();
    for segment in parse_inline(input) {
        match segment {
            Inline::Text(text) => {
                let format = TextFormat {
                    font_id: FontId::proportional(size),
                    color: body_color,
                    ..Default::default()
                };
                push_segment(&mut job, &text, format);
            }
            Inline::Strong(text) => {
                let format = TextFormat {
                    font_id: FontId::proportional(size),
                    color: strong_color,
                    ..Default::default()
                };
                push_segment(&mut job, &text, format);
            }
            Inline::Code(text) => {
                let format = TextFormat {
                    font_id: FontId::monospace((size - 1.0).max(10.0)),
                    color: pal.accent,
                    background: pal.bg_alt,
                    ..Default::default()
                };
                push_segment(&mut job, &format!(" {text} "), format);
            }
            Inline::Link { label, url } => {
                let format = TextFormat {
                    font_id: FontId::proportional(size),
                    color: pal.accent,
                    underline: Stroke::new(1.0_f32, pal.accent),
                    ..Default::default()
                };
                push_segment(&mut job, &label, format);
                links.push((label, url));
            }
        }
    }
    (job, links)
}

fn render_inline(
    ui: &mut Ui,
    pal: &Palette,
    input: &str,
    size: f32,
    body_color: Color32,
    links_out: &mut Vec<Action>,
) {
    let width = ui.available_width().max(60.0);
    let (job, links) = inline_job(input, pal, size, pal.text, body_color, width);
    if job.text.trim().is_empty() {
        return;
    }
    ui.add(Label::new(job));
    if !links.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 2.0);
            for (label, url) in links {
                let text = if label.chars().count() > 46 {
                    format!(
                        "↗ {}…",
                        crate::util::truncate_chars(&label, 44).trim_end_matches('…')
                    )
                } else {
                    format!("↗ {label}")
                };
                link_button(ui, pal, &text, &url, links_out);
            }
        });
    }
}

fn is_block_start(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.starts_with("```")
        || trimmed.starts_with('#')
        || trimmed.starts_with("> ")
        || trimmed == ">"
        || matches!(trimmed, "---" | "***" | "___" | "- - -")
    {
        return true;
    }
    bullet_content(trimmed).is_some() || ordered_content(trimmed).is_some()
}

fn bullet_content(line: &str) -> Option<&str> {
    for marker in ["- ", "* ", "+ ", "• "] {
        if let Some(rest) = line.strip_prefix(marker) {
            return Some(rest.trim());
        }
    }
    None
}

fn ordered_content(line: &str) -> Option<(&str, &str)> {
    let digits_end = line
        .char_indices()
        .take_while(|(_, ch)| ch.is_ascii_digit())
        .map(|(idx, ch)| idx + ch.len_utf8())
        .last()?;
    if digits_end == 0 || digits_end > 3 {
        return None;
    }
    let rest = line[digits_end..].strip_prefix(". ")?.trim();
    Some((&line[..digits_end], rest))
}

fn render_bullet(
    ui: &mut Ui,
    pal: &Palette,
    marker: &str,
    content: &str,
    body_color: Color32,
    actions: &mut Vec<Action>,
) {
    let width = (ui.available_width() - 34.0).max(80.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.add_space(4.0);
        ui.allocate_ui_with_layout(vec2(14.0, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(14.0);
            ui.add_space(1.0);
            ui.label(RichText::new(marker).size(13.0).color(pal.muted));
        });
        ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(width);
            render_inline(ui, pal, content, 13.5, body_color, actions);
        });
    });
    ui.add_space(3.0);
}

fn render_code_block(ui: &mut Ui, pal: &Palette, lines: &[&str]) {
    Frame::none()
        .fill(pal.bg_alt)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::symmetric(10.0, 8.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            for line in lines {
                let text = if line.trim_end().is_empty() {
                    " "
                } else {
                    line.trim_end()
                };
                ui.add(
                    Label::new(RichText::new(text).monospace().size(12.0).color(pal.text)).wrap(),
                );
            }
        });
    ui.add_space(6.0);
}

/// Render Markdown into `ui`.
pub fn render_markdown(ui: &mut Ui, pal: &Palette, source: &str, actions: &mut Vec<Action>) {
    let body_color = mix(pal.text, pal.muted, 0.26);
    let normalised = source.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalised.lines().collect();
    let mut i = 0usize;
    let mut in_code = false;
    let mut code_lines: Vec<&str> = Vec::new();

    while i < lines.len() {
        let raw = lines[i];
        let trimmed = raw.trim();

        if trimmed.starts_with("```") {
            if in_code {
                render_code_block(ui, pal, &code_lines);
                code_lines.clear();
                in_code = false;
            } else {
                in_code = true;
            }
            i += 1;
            continue;
        }
        if in_code {
            code_lines.push(raw);
            i += 1;
            continue;
        }
        if trimmed.is_empty() {
            ui.add_space(6.0);
            i += 1;
            continue;
        }

        // Headings.
        if let Some(rest) = trimmed.strip_prefix("#### ") {
            render_inline(ui, pal, rest, 13.5, pal.text, actions);
            ui.add_space(2.0);
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("### ") {
            render_inline(ui, pal, rest, 15.0, pal.text, actions);
            ui.add_space(3.0);
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("## ") {
            render_inline(ui, pal, rest, 17.5, pal.text, actions);
            ui.add_space(3.0);
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("# ") {
            ui.add_space(4.0);
            render_inline(ui, pal, rest, 20.0, pal.text, actions);
            ui.add_space(3.0);
            i += 1;
            continue;
        }

        // Horizontal rules.
        if matches!(trimmed, "---" | "***" | "___" | "- - -") {
            divider(ui, pal);
            i += 1;
            continue;
        }

        // Block quotes: gather consecutive `>` lines.
        if trimmed.starts_with('>') {
            let mut quote = Vec::new();
            while i < lines.len() {
                let line = lines[i].trim();
                if let Some(rest) = line.strip_prefix('>') {
                    quote.push(rest.trim().to_string());
                    i += 1;
                } else {
                    break;
                }
            }
            Frame::none()
                .fill(pal.bg_alt)
                .rounding(Rounding::same(9.0))
                .inner_margin(Margin::symmetric(12.0, 8.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 3.0;
                    for line in quote {
                        if line.is_empty() {
                            ui.add_space(4.0);
                        } else {
                            let width = ui.available_width();
                            let (job, links) =
                                inline_job(&line, pal, 13.0, pal.text, pal.muted, width);
                            if !job.text.trim().is_empty() {
                                ui.add(Label::new(job));
                            }
                            for (label, url) in links {
                                link_button(ui, pal, &format!("↗ {label}"), &url, actions);
                            }
                        }
                    }
                });
            ui.add_space(6.0);
            continue;
        }

        // Bullet lists.
        if let Some(rest) = bullet_content(trimmed) {
            render_bullet(ui, pal, "•", rest, body_color, actions);
            i += 1;
            continue;
        }

        // Numbered lists.
        if let Some((number, rest)) = ordered_content(trimmed) {
            let marker = format!("{number}.");
            render_bullet(ui, pal, &marker, rest, body_color, actions);
            i += 1;
            continue;
        }

        // Paragraph: join soft-wrapped lines until the next block starts.
        let mut paragraph = trimmed.to_string();
        i += 1;
        while i < lines.len() {
            let next = lines[i].trim();
            if is_block_start(next) {
                break;
            }
            paragraph.push(' ');
            paragraph.push_str(next);
            i += 1;
        }
        render_inline(ui, pal, &paragraph, 13.5, body_color, actions);
        ui.add_space(5.0);
    }

    if in_code && !code_lines.is_empty() {
        render_code_block(ui, pal, &code_lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(input: &str) -> Vec<String> {
        parse_inline(input)
            .into_iter()
            .map(|seg| match seg {
                Inline::Text(t) => format!("T:{t}"),
                Inline::Strong(t) => format!("B:{t}"),
                Inline::Code(t) => format!("C:{t}"),
                Inline::Link { label, url } => format!("L:{label}:{url}"),
            })
            .collect()
    }

    #[test]
    fn parses_inline_markup() {
        assert_eq!(
            texts("Use **bold** and `code` here"),
            vec!["T:Use ", "B:bold", "T: and ", "C:code", "T: here"]
        );
        assert_eq!(
            texts("See [the docs](https://example.com/docs) now"),
            vec!["T:See ", "L:the docs:https://example.com/docs", "T: now"]
        );
    }

    #[test]
    fn ignores_unsafe_or_incomplete_markup() {
        assert_eq!(
            texts("Bad [link](javascript:alert(1)) ok"),
            vec!["T:Bad [link](javascript:alert(1)) ok"]
        );
        assert_eq!(texts("**unclosed bold"), vec!["T:**unclosed bold"]);
        assert_eq!(texts("`unclosed code"), vec!["T:`unclosed code"]);
    }

    #[test]
    fn detects_list_and_heading_markers() {
        assert_eq!(bullet_content("- item"), Some("item"));
        assert_eq!(bullet_content("* item"), Some("item"));
        assert_eq!(bullet_content("plain"), None);
        assert_eq!(ordered_content("12. step"), Some(("12", "step")));
        assert_eq!(ordered_content("no. step"), None);
        assert!(is_block_start("## Heading"));
        assert!(is_block_start("- bullet"));
        assert!(!is_block_start("regular text"));
    }
}
