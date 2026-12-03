// SPDX-License-Identifier: MIT OR Apache-2.0
//! A small Markdown reader and painter for text shown inside Torno: the About window's
//! attributions and any release-notes-shaped text. Only what those need is read: headings,
//! paragraphs, lists, pipe tables, bold, code and web links (#2943).

use crate::ui_kit::BackingTooltipExt as _;
use egui::{FontId, RichText, text::LayoutJob};
use torno_theme::Tokens;

/// A span of inline Markdown.
#[derive(Clone, Debug, PartialEq)]
pub enum Span {
    Text(String),
    Strong(String),
    Code(String),
    /// A link's text and, for a web address (`https://`, `http://`), where it goes (#2943).
    Link {
        text: String,
        url: Option<String>,
    },
}

/// A link target the notes may open: web addresses only.
fn web_url(url: &str) -> Option<String> {
    let url = url.trim();
    (url.starts_with("https://") || url.starts_with("http://")).then(|| url.to_string())
}

/// A block of the release notes.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading(Vec<Span>),
    Paragraph(Vec<Span>),
    /// A list item, at a nesting depth.
    Item(usize, Vec<Span>),
    /// A row of a `|` table, its cells in order; `header` for the row above the `|---|` line.
    Row {
        header: bool,
        cells: Vec<Vec<Span>>,
    },
}

/// The Markdown GitHub release notes use, enough to read them: headings, paragraphs (soft line
/// breaks joined), `-`/`*` lists, `|` tables, `**strong**`, `` `code` ``, `[links](…)` and bare
/// pull-request URLs (shown as `#123`, linking to them). Anything else shows as written.
pub fn parse_markdown(src: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut para = String::new();
    let mut item: Option<(usize, String)> = None;
    let flush = |blocks: &mut Vec<Block>, para: &mut String, item: &mut Option<(usize, String)>| {
        if !para.trim().is_empty() {
            blocks.push(Block::Paragraph(inline(para.trim())));
        }
        para.clear();
        if let Some((depth, text)) = item.take() {
            blocks.push(Block::Item(depth, inline(text.trim())));
        }
    };
    for line in src.lines() {
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        if trimmed.is_empty() {
            flush(&mut blocks, &mut para, &mut item);
        } else if let Some(row) = trimmed.strip_prefix('|') {
            flush(&mut blocks, &mut para, &mut item);
            let row = row.trim_end().strip_suffix('|').unwrap_or(row);
            if row.contains('-') && row.chars().all(|c| matches!(c, '-' | ':' | '|' | ' ')) {
                // The `|---|` line under a header row.
                if let Some(Block::Row { header, .. }) = blocks.last_mut() {
                    *header = true;
                }
            } else {
                blocks.push(Block::Row { header: false, cells: row.split('|').map(|cell| inline(cell.trim())).collect() });
            }
        } else if let Some(h) = trimmed.strip_prefix('#') {
            flush(&mut blocks, &mut para, &mut item);
            blocks.push(Block::Heading(inline(h.trim_start_matches('#').trim())));
        } else if let Some(rest) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")).or_else(|| trimmed.strip_prefix("+ ")) {
            flush(&mut blocks, &mut para, &mut item);
            item = Some((indent / 2, rest.to_string()));
        } else if let Some((_, text)) = &mut item {
            text.push(' ');
            text.push_str(trimmed);
        } else {
            if !para.is_empty() {
                para.push(' ');
            }
            para.push_str(trimmed);
        }
    }
    flush(&mut blocks, &mut para, &mut item);
    blocks
}

/// Inline spans of one block's text.
pub fn inline(text: &str) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    let push_plain = |out: &mut Vec<Span>, plain: &mut String| {
        if !plain.is_empty() {
            out.push(Span::Text(std::mem::take(plain)));
        }
    };
    while let Some(c) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("**")
            && let Some(end) = after.find("**")
            && end > 0
        {
            push_plain(&mut out, &mut plain);
            let inner = after.get(..end).unwrap_or_default();
            out.push(Span::Strong(strip_links(inner)));
            rest = after.get(end + 2..).unwrap_or_default();
        } else if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`')
        {
            push_plain(&mut out, &mut plain);
            out.push(Span::Code(after.get(..end).unwrap_or_default().to_string()));
            rest = after.get(end + 1..).unwrap_or_default();
        } else if let Some(after) = rest.strip_prefix('[')
            && let Some(close) = after.find("](")
            && let Some(end) = after.get(close + 2..).and_then(|s| s.find(')'))
        {
            push_plain(&mut out, &mut plain);
            let url = after.get(close + 2..close + 2 + end).and_then(web_url);
            out.push(Span::Link { text: strip_links(after.get(..close).unwrap_or_default()), url });
            rest = after.get(close + 2 + end + 1..).unwrap_or_default();
        } else if rest.starts_with("https://github.com/") {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let url = rest.get(..end).unwrap_or_default();
            let tail = url.trim_end_matches(['.', ',', ')', ';']);
            let number = tail.rsplit('/').next().filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
            let kind = tail.rsplit('/').nth(1);
            match (number, kind) {
                (Some(n), Some("pull" | "issues")) => {
                    push_plain(&mut out, &mut plain);
                    out.push(Span::Link { text: format!("#{n}"), url: web_url(tail) });
                    rest = rest.get(tail.len()..).unwrap_or_default();
                }
                _ => {
                    plain.push_str(url);
                    rest = rest.get(end..).unwrap_or_default();
                }
            }
        } else {
            plain.push(c);
            rest = rest.get(c.len_utf8()..).unwrap_or_default();
        }
    }
    push_plain(&mut out, &mut plain);
    out
}

/// Link text inside bold: `**[x](y)**` → `x`.
fn strip_links(s: &str) -> String {
    inline(s)
        .into_iter()
        .map(|span| match span {
            Span::Text(t) | Span::Strong(t) | Span::Code(t) | Span::Link { text: t, .. } => t,
        })
        .collect()
}

/// One table row as a line of text: the cells in order, between ` · `, empty ones left out. A
/// row of a long table reads as an entry led by its first cell (bold), so it wraps to a narrow
/// window instead of widening it (#7776).
pub fn row_spans(cells: &[Vec<Span>], header: bool) -> Vec<Span> {
    let mut out = Vec::new();
    for (i, cell) in cells.iter().filter(|cell| !cell.is_empty()).enumerate() {
        if i > 0 {
            out.push(Span::Text(" · ".into()));
        }
        out.extend(cell.iter().cloned().map(|span| match span {
            Span::Text(s) if i == 0 && !header => Span::Strong(s),
            span => span,
        }));
    }
    out
}

/// Parsed Markdown, for a text shown every frame that is parsed once (the About dialog's
/// attributions, #7776).
pub fn markdown_blocks(ui: &mut egui::Ui, blocks: &[Block], t: &Tokens) {
    let body = ui.visuals().text_color();
    let job = |spans: &[Span], size: f32, strong: bool, wrap: f32| {
        let mut job = LayoutJob::default();
        job.wrap.max_width = wrap;
        for span in spans {
            let (text, font, color) = match span {
                Span::Text(s) => (s.as_str(), FontId::proportional(size), if strong { t.text } else { body }),
                Span::Strong(s) => (s.as_str(), FontId::proportional(size), t.text),
                Span::Code(s) => (s.as_str(), FontId::monospace(size - (t.font_body - t.font_small)), body),
                Span::Link { text, .. } => (text.as_str(), FontId::proportional(size), t.accent),
            };
            job.append(text, 0.0, egui::TextFormat { font_id: font, color, ..Default::default() });
        }
        job
    };
    // A laid-out text can't be clicked in parts: a block's web links follow it as buttons that
    // open them in the browser (#2943), as the agent chat shows its links.
    let links = |ui: &mut egui::Ui, spans: &[Span], indent: f32| {
        let targets: Vec<(&str, &str)> = spans
            .iter()
            .filter_map(|s| match s {
                Span::Link { text, url: Some(url) } => Some((text.as_str(), url.as_str())),
                _ => None,
            })
            .collect();
        if targets.is_empty() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.add_space(indent);
            for (text, url) in targets {
                ui.hyperlink_to(RichText::new(text).size(t.font_caption), url).backing_on_hover_text(url);
            }
        });
    };
    // The notes wrap to the card; they never widen it, whatever their lines.
    let width = (ui.available_width() - 2.0 * t.space_8).max(60.0);
    for block in blocks {
        match block {
            Block::Heading(spans) => {
                ui.add_space(4.0);
                ui.add(egui::Label::new(job(spans, t.font_heading, true, width)).wrap());
            }
            Block::Paragraph(spans) => {
                ui.add(egui::Label::new(job(spans, t.font_label, false, width)).wrap());
                links(ui, spans, 0.0);
                ui.add_space(3.0);
            }
            Block::Row { header, cells } => {
                let spans = row_spans(cells, *header);
                let size = if *header { t.font_caption } else { t.font_label };
                ui.add(egui::Label::new(job(&spans, size, false, width)).wrap());
                links(ui, &spans, 0.0);
                ui.add_space(2.0);
            }
            Block::Item(depth, spans) => {
                let indent = 6.0 + 12.0 * (*depth).min(4) as f32;
                ui.horizontal_top(|ui| {
                    ui.add_space(indent);
                    ui.label(RichText::new("•").size(torno_theme::Tokens::get().font_label));
                    ui.add(egui::Label::new(job(spans, t.font_label, false, width - indent - 14.0)).wrap());
                });
                links(ui, spans, indent + 14.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_notes_read_as_markdown() {
        let md = "## What's new\n\n**Why 0.10:** a minor\nbump.\n\n- **Surface tools.** Revolve and `torno-cli mcp`\n  continued ([#925](https://x/925)).\n  - nested\n* Fix by @a in https://github.com/danielmigueltejedor/torno/pull/1064\n\nSee https://example.com/x.";
        let b = parse_markdown(md);
        assert_eq!(b.first(), Some(&Block::Heading(vec![Span::Text("What's new".into())])));
        assert_eq!(b.get(1), Some(&Block::Paragraph(vec![Span::Strong("Why 0.10:".into()), Span::Text(" a minor bump.".into())])));
        assert_eq!(
            b.get(2),
            Some(&Block::Item(
                0,
                vec![
                    Span::Strong("Surface tools.".into()),
                    Span::Text(" Revolve and ".into()),
                    Span::Code("torno-cli mcp".into()),
                    Span::Text(" continued (".into()),
                    Span::Link { text: "#925".into(), url: Some("https://x/925".into()) },
                    Span::Text(").".into()),
                ]
            ))
        );
        assert_eq!(b.get(3), Some(&Block::Item(1, vec![Span::Text("nested".into())])));
        assert_eq!(
            b.get(4),
            Some(&Block::Item(
                0,
                vec![
                    Span::Text("Fix by @a in ".into()),
                    Span::Link { text: "#1064".into(), url: Some("https://github.com/danielmigueltejedor/torno/pull/1064".into()) }
                ]
            ))
        );
        assert_eq!(b.get(5), Some(&Block::Paragraph(vec![Span::Text("See https://example.com/x.".into())])));
        // Unclosed markers and odd input show as written, without panicking.
        for s in ["**open", "`tick", "[a](b", "[a]", "#", "- ", "é**", "https://github.com/", "**[x](y)**"] {
            let _ = parse_markdown(s);
        }
        assert_eq!(inline("**[x](y)**"), vec![Span::Strong("x".into())]);
    }

    #[test]
    fn a_pipe_table_reads_as_one_entry_per_row() {
        let md =
            "## Files\n\n| File | Author | Licence |\n|---|---|---|\n| a.png | `cargo xtask` | MIT |\n| b.svg | | [CC0](https://x/cc0) |\n\nAfter.";
        let b = parse_markdown(md);
        let text = |s: &str| vec![Span::Text(s.into())];
        assert_eq!(b.len(), 5, "{b:?}");
        assert_eq!(b.get(1), Some(&Block::Row { header: true, cells: vec![text("File"), text("Author"), text("Licence")] }));
        assert_eq!(b.get(2), Some(&Block::Row { header: false, cells: vec![text("a.png"), vec![Span::Code("cargo xtask".into())], text("MIT")] }));
        assert_eq!(b.get(4), Some(&Block::Paragraph(text("After."))));
        // A row reads as its first cell in bold, then the others between dots; an empty cell drops out.
        let Some(Block::Row { header, cells }) = b.get(3) else { panic!("{b:?}") };
        assert_eq!(
            row_spans(cells, *header),
            vec![Span::Strong("b.svg".into()), Span::Text(" · ".into()), Span::Link { text: "CC0".into(), url: Some("https://x/cc0".into()) }]
        );
        let Some(Block::Row { header, cells }) = b.get(1) else { panic!("{b:?}") };
        assert_eq!(
            row_spans(cells, *header),
            vec![
                Span::Text("File".into()),
                Span::Text(" · ".into()),
                Span::Text("Author".into()),
                Span::Text(" · ".into()),
                Span::Text("Licence".into())
            ]
        );
        for s in ["|", "||", "|---|", "| a", "|-|-", "| é |"] {
            let _ = parse_markdown(s);
        }
    }

    /// #2943: a release note's links keep where they go, so the window can open them; only web
    /// addresses are kept (a relative or other link shows as text that opens nothing).
    #[test]
    fn release_note_links_keep_their_web_targets() {
        let spans = inline("[guide](https://getnodalia.github.io/torno/guide) and [file](file:///etc/passwd) and [rel](../x)");
        let links: Vec<(String, Option<String>)> =
            spans.into_iter().filter_map(|s| if let Span::Link { text, url } = s { Some((text, url)) } else { None }).collect();
        assert_eq!(
            links,
            vec![("guide".into(), Some("https://getnodalia.github.io/torno/guide".into())), ("file".into(), None), ("rel".into(), None)]
        );
    }
}
