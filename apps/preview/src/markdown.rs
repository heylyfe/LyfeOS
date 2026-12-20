use crate::budget::Deadline;
use crate::text::bounded_text;
use crate::{PreviewError, TextPreview};
use pulldown_cmark::{Event, Options, Parser, Tag};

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
    for (index, event) in Parser::new_ext(source, options).enumerate() {
        if index % 128 == 0 {
            deadline.check()?;
        }
        match event {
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
            | Tag::Heading { .. }
            | Tag::BlockQuote(_)
            | Tag::CodeBlock(_)
            | Tag::Item
            | Tag::FootnoteDefinition(_)
            | Tag::Table(_)
            | Tag::TableHead
            | Tag::TableRow
            | Tag::TableCell
    )
}

fn is_block_end(tag: &pulldown_cmark::TagEnd) -> bool {
    matches!(
        tag,
        pulldown_cmark::TagEnd::Paragraph
            | pulldown_cmark::TagEnd::Heading(_)
            | pulldown_cmark::TagEnd::BlockQuote(_)
            | pulldown_cmark::TagEnd::CodeBlock
            | pulldown_cmark::TagEnd::Item
            | pulldown_cmark::TagEnd::FootnoteDefinition
            | pulldown_cmark::TagEnd::Table
            | pulldown_cmark::TagEnd::TableHead
            | pulldown_cmark::TagEnd::TableRow
            | pulldown_cmark::TagEnd::TableCell
    )
}

fn push_newline(output: &mut String) {
    if !output.is_empty() && !output.ends_with('\n') {
        output.push('\n');
    }
}
