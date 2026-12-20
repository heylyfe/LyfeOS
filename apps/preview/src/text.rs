use crate::budget::Deadline;
use crate::{PreviewError, TextPreview};

pub(crate) fn preview(
    bytes: &[u8],
    max_bytes: usize,
    deadline: &Deadline,
) -> Result<TextPreview, PreviewError> {
    let source = std::str::from_utf8(bytes)
        .map_err(|error| PreviewError::InvalidData(format!("text is not UTF-8: {error}")))?;
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let (text, truncated) = bounded_text(source, max_bytes, true, deadline)?;
    Ok(TextPreview { text, truncated })
}

pub(crate) fn bounded_text(
    source: &str,
    max_bytes: usize,
    sanitize_controls: bool,
    deadline: &Deadline,
) -> Result<(String, bool), PreviewError> {
    let mut output = String::new();
    let mut truncated = false;

    for (index, character) in source.chars().enumerate() {
        if index % 2048 == 0 {
            deadline.check()?;
        }
        let mapped = if sanitize_controls
            && character.is_control()
            && !matches!(character, '\n' | '\r' | '\t')
        {
            '\u{fffd}'
        } else {
            character
        };
        let mut encoded = [0_u8; 4];
        let encoded = mapped.encode_utf8(&mut encoded);
        if output.len() + encoded.len() > max_bytes {
            truncated = true;
            break;
        }
        output.push(mapped);
    }

    deadline.check()?;
    Ok((output, truncated))
}
