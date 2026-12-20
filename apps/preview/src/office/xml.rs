use crate::budget::Deadline;
use crate::{PreviewError, PreviewOptions};
use quick_xml::events::{BytesStart, BytesText, Event};
use quick_xml::Reader;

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
        if self.events % 128 == 0 {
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
                    .decode_and_unescape_value(self.reader.decoder())
                    .map(|value| Some(value.into_owned()))
                    .map_err(|error| {
                        PreviewError::InvalidData(format!("invalid OOXML attribute: {error}"))
                    });
            }
        }
        Ok(None)
    }

    pub(crate) fn text(&self, text: &BytesText<'_>) -> Result<String, PreviewError> {
        text.unescape()
            .map(|value| value.into_owned())
            .map_err(|error| PreviewError::InvalidData(format!("invalid OOXML text: {error}")))
    }
}

pub(crate) fn local_name(name: &[u8]) -> &[u8] {
    name.rsplit(|byte| *byte == b':').next().unwrap_or(name)
}
