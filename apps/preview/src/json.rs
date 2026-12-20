use crate::budget::Deadline;
use crate::text::bounded_text;
use crate::{JsonPreview, JsonRoot, PreviewError};
use serde_json::Value;

pub(crate) fn preview(
    bytes: &[u8],
    max_bytes: usize,
    max_output_bytes: usize,
    deadline: &Deadline,
) -> Result<JsonPreview, PreviewError> {
    if bytes.len() > max_bytes {
        return Err(PreviewError::InputTooLarge { limit: max_bytes });
    }
    deadline.check()?;
    let source = std::str::from_utf8(bytes)
        .map_err(|error| PreviewError::InvalidData(format!("JSON is not UTF-8: {error}")))?;
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let value: Value = serde_json::from_str(source)
        .map_err(|error| PreviewError::InvalidData(format!("invalid JSON: {error}")))?;
    deadline.check()?;
    let root = match value {
        Value::Null => JsonRoot::Null,
        Value::Bool(_) => JsonRoot::Boolean,
        Value::Number(_) => JsonRoot::Number,
        Value::String(_) => JsonRoot::String,
        Value::Array(_) => JsonRoot::Array,
        Value::Object(_) => JsonRoot::Object,
    };
    let pretty = serde_json::to_string_pretty(&value)
        .map_err(|error| PreviewError::InvalidData(format!("cannot format JSON: {error}")))?;
    deadline.check()?;
    let (text, truncated) = bounded_text(&pretty, max_output_bytes, false, deadline)?;
    Ok(JsonPreview {
        text,
        truncated,
        root,
    })
}
