use crate::budget::Deadline;
use crate::{PreviewError, PreviewOptions};
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesRef, BytesStart, BytesText, Event};
use quick_xml::Reader;
use quick_xml::XmlVersion;

pub(crate) struct XmlCursor<'a> {
    reader: Reader<&'a [u8]>,
    deadline: &'a Deadline,
    max_depth: usize,
    depth: usize,
    events: usize,
}

impl<'a> XmlCursor<'a> {
    pub(crate) fn new(bytes: &'a [u8], options: &PreviewOptions, deadline: &'a Deadline) -> Self {
        let mut reader = Reader::from_reader(bytes);
        reader.config_mut().trim_text(false);
        reader.config_mut().check_end_names = true;
        reader.config_mut().allow_unmatched_ends = false;
        Self {
            reader,
            deadline,
            max_depth: options.max_office_xml_depth,
            depth: 0,
            events: 0,
        }
    }

    pub(crate) fn next(&mut self) -> Result<Event<'a>, PreviewError> {
        let event = self
            .reader
            .read_event()
            .map_err(|error| PreviewError::InvalidData(format!("invalid OOXML XML: {error}")))?;
        self.events += 1;
        if self.events.is_multiple_of(128) {
            self.deadline.check()?;
        }
        match &event {
            Event::Start(_) => {
                self.depth += 1;
                if self.depth > self.max_depth {
                    return Err(PreviewError::LimitExceeded("OOXML XML depth cap"));
                }
            }
            Event::Empty(_) => {
                if self.depth + 1 > self.max_depth {
                    return Err(PreviewError::LimitExceeded("OOXML XML depth cap"));
                }
            }
            Event::End(_) => {
                self.depth = self.depth.saturating_sub(1);
            }
            Event::DocType(_) => {
                return Err(PreviewError::InvalidData(
                    "OOXML DTD declarations are forbidden".to_string(),
                ));
            }
            Event::GeneralRef(reference) => {
                // quick-xml 0.38+ reports `&amp;` and `&#65;` as separate events
                // instead of unescaping text. Turn them back into text so the
                // callers keep seeing one text stream, as with older versions.
                return resolve_reference(reference)
                    .map(|text| Event::Text(BytesText::from_escaped(text)));
            }
            _ => {}
        }
        Ok(event)
    }

    pub(crate) fn attribute(
        &self,
        start: &BytesStart<'_>,
        wanted: &[u8],
    ) -> Result<Option<String>, PreviewError> {
        for attribute in start.attributes().with_checks(false) {
            let attribute = attribute.map_err(|error| {
                PreviewError::InvalidData(format!("invalid OOXML attribute: {error}"))
            })?;
            if local_name(attribute.key.as_ref()) == wanted {
                return attribute
                    .decoded_and_normalized_value(XmlVersion::Implicit1_0, self.reader.decoder())
                    .map(|value| Some(value.into_owned()))
                    .map_err(|error| {
                        PreviewError::InvalidData(format!("invalid OOXML attribute: {error}"))
                    });
            }
        }
        Ok(None)
    }

    pub(crate) fn text(&self, text: &BytesText<'_>) -> Result<String, PreviewError> {
        text.xml10_content()
            .map(|value| value.into_owned())
            .map_err(|error| PreviewError::InvalidData(format!("invalid OOXML text: {error}")))
    }
}

/// Resolves a character reference (`&#65;`, `&#x41;`) or one of the five
/// predefined XML entities. Anything else is an error, as before: OOXML has
/// no DTD (those are refused), so no other entity can be declared.
fn resolve_reference(reference: &BytesRef<'_>) -> Result<String, PreviewError> {
    let invalid =
        |detail: String| PreviewError::InvalidData(format!("invalid OOXML text: {detail}"));
    if let Some(ch) = reference
        .resolve_char_ref()
        .map_err(|error| invalid(error.to_string()))?
    {
        return Ok(ch.to_string());
    }
    let name = reference
        .decode()
        .map_err(|error| invalid(error.to_string()))?;
    resolve_predefined_entity(&name)
        .map(str::to_string)
        .ok_or_else(|| invalid(format!("unknown entity &{name};")))
}

pub(crate) fn local_name(name: &[u8]) -> &[u8] {
    name.rsplit(|byte| *byte == b':').next().unwrap_or(name)
}
