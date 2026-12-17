use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use ratatui::prelude::*;

// Keep one display line per source line, including paragraph breaks and
// incomplete fences. This keeps the viewport stable while tokens arrive.
pub(super) fn render(source: &str) -> Vec<Line<'static>> {
    let offsets: Vec<_> = source
        .split_inclusive('\n')
        .scan(0, |offset, line| {
            let start = *offset;
            *offset += line.len();
            Some(start)
        })
        .collect();
    let mut lines = vec![Line::default(); offsets.len()];
    if lines.is_empty() {
        return lines;
    }
    let mut style = Style::default();
    let mut stack = vec![];
    let mut lists = vec![];
    let mut links = vec![];
    let accent = Color::Rgb(90, 222, 192);
    let opts = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS;
    for (event, range) in Parser::new_ext(source, opts).into_offset_iter() {
        let row = offsets
            .partition_point(|&offset| offset <= range.start)
            .saturating_sub(1);
        let line = &mut lines[row];
        match event {
            Event::Start(tag) => {
                stack.push(style);
                match tag {
                    Tag::Heading { .. } => style = style.fg(accent).bold(),
                    Tag::Emphasis => style = style.italic(),
                    Tag::Strong | Tag::TableHead => style = style.bold(),
                    Tag::Strikethrough => style = style.crossed_out(),
                    Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } => {
                        links.push(dest_url);
                        style = style.light_blue().underlined();
                    }
                    Tag::BlockQuote(_) => {
                        line.push_span("│ ".fg(accent));
                        style = style.italic().gray();
                    }
                    Tag::List(start) => lists.push(start),
                    Tag::Item => {
                        let indent = "  ".repeat(lists.len().saturating_sub(1));
                        let marker = if let Some(Some(n)) = lists.last_mut() {
                            let label = format!("{n}.");
                            *n += 1;
                            label
                        } else {
                            "•".into()
                        };
                        line.push_span(format!("{indent}{marker} ").fg(accent));
                    }
                    Tag::CodeBlock(kind) => {
                        style = style.light_yellow().bg(Color::Rgb(27, 36, 53));
                        if let CodeBlockKind::Fenced(lang) = kind {
                            line.push_span(format!("╭─ {}", lang).fg(accent));
                            let end = offsets
                                .partition_point(|&o| o < range.end)
                                .saturating_sub(1);
                            if end > row
                                && source[offsets[end]..range.end].trim_start().starts_with(
                                    if source[range.start..].starts_with('~') {
                                        "~~~"
                                    } else {
                                        "```"
                                    },
                                )
                            {
                                lines[end].push_span("╰─".fg(accent));
                            }
                        }
                    }
                    Tag::TableCell => {
                        if !line.spans.is_empty() {
                            line.push_span(" │ ".fg(accent));
                        }
                    }
                    _ => {}
                }
            }
            Event::End(tag) => {
                style = stack.pop().unwrap_or_default();
                match tag {
                    TagEnd::List(_) => {
                        lists.pop();
                    }
                    TagEnd::Link | TagEnd::Image => {
                        if let Some(url) = links.pop() {
                            if !line.spans.last().is_some_and(|s| s.content == url.as_ref()) {
                                line.push_span(format!(" ({url})").light_blue());
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(s) | Event::Html(s) | Event::InlineHtml(s) => {
                for (line, text) in lines[row..].iter_mut().zip(s.lines()) {
                    line.push_span(Span::styled(text.replace('\t', "    "), style));
                }
            }
            Event::Code(s) => {
                line.push_span(s.into_string().light_yellow().bg(Color::Rgb(27, 36, 53)))
            }
            Event::Rule => line.push_span("────────────────────".fg(accent)),
            Event::TaskListMarker(checked) => line.push_span(if checked { "☑ " } else { "☐ " }),
            _ => {}
        }
    }
    lines
}
