use crate::budget::Deadline;
use crate::text::bounded_text;
use crate::{PreviewError, TextPreview};
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

pub(crate) fn preview(
    bytes: &[u8],
    max_bytes: usize,
    deadline: &Deadline,
) -> Result<TextPreview, PreviewError> {
    let source = std::str::from_utf8(bytes)
        .map_err(|error| PreviewError::InvalidData(format!("Markdown is not UTF-8: {error}")))?;
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);

    let mut rendered = String::new();
    // The next number of each open list, or none for bullets.
    let mut lists: Vec<Option<u64>> = Vec::new();
    let mut item_starts = false;
    for (index, event) in Parser::new_ext(source, options).enumerate() {
        if index % 128 == 0 {
            deadline.check()?;
        }
        let after_marker = std::mem::take(&mut item_starts);
        match event {
            Event::Start(Tag::List(first)) => lists.push(first),
            Event::End(TagEnd::List(_)) => {
                lists.pop();
            }
            Event::Start(Tag::Item) => {
                push_newline(&mut rendered);
                rendered.push_str(&"    ".repeat(lists.len().saturating_sub(1)));
                match lists.last_mut() {
                    Some(Some(number)) => {
                        rendered.push_str(&format!("{number}. "));
                        *number = number.saturating_add(1);
                    }
                    _ => rendered.push_str("• "),
                }
                item_starts = true;
            }
            Event::Start(Tag::Paragraph) if after_marker => {}
            Event::Start(Tag::Heading { level, .. }) => {
                push_newline(&mut rendered);
                rendered.push_str(&"#".repeat(level as usize));
                rendered.push(' ');
            }
            Event::End(TagEnd::Heading(_)) => push_newline(&mut rendered),
            Event::Start(Tag::CodeBlock(kind)) => {
                push_newline(&mut rendered);
                rendered.push_str("```");
                if let CodeBlockKind::Fenced(language) = kind {
                    rendered.push_str(&language);
                }
                rendered.push('\n');
            }
            Event::End(TagEnd::CodeBlock) => {
                push_newline(&mut rendered);
                rendered.push_str("```\n");
            }
            Event::Text(text) | Event::Code(text) => rendered.push_str(&text),
            Event::SoftBreak | Event::HardBreak => rendered.push('\n'),
            Event::Rule => rendered.push_str("\n---\n"),
            Event::TaskListMarker(checked) => {
                rendered.push_str(if checked { "[x] " } else { "[ ] " });
            }
            Event::Html(_) | Event::InlineHtml(_) => {}
            Event::Start(tag) if is_block_start(&tag) => push_newline(&mut rendered),
            Event::End(tag) if is_block_end(&tag) => push_newline(&mut rendered),
            _ => {}
        }
    }

    deadline.check()?;
    let (text, truncated) = bounded_text(&rendered, max_bytes, true, deadline)?;
    Ok(TextPreview { text, truncated })
}

fn is_block_start(tag: &Tag<'_>) -> bool {
    matches!(
        tag,
        Tag::Paragraph
            | Tag::BlockQuote(_)
            | Tag::FootnoteDefinition(_)
            | Tag::Table(_)
            | Tag::TableHead
            | Tag::TableRow
            | Tag::TableCell
    )
}

fn is_block_end(tag: &TagEnd) -> bool {
    matches!(
        tag,
        TagEnd::Paragraph
            | TagEnd::BlockQuote(_)
            | TagEnd::Item
            | TagEnd::FootnoteDefinition
            | TagEnd::Table
            | TagEnd::TableHead
            | TagEnd::TableRow
            | TagEnd::TableCell
    )
}

fn push_newline(output: &mut String) {
    if !output.is_empty() && !output.ends_with('\n') {
        output.push('\n');
    }
}
