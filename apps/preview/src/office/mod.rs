mod docx;
mod package;
mod pptx;
mod xlsx;
mod xml;

use crate::budget::Deadline;
use crate::{
    DocumentBlock, DocumentFormat, DocumentPage, DocumentPreview, ImagePreview, PreviewError,
    PreviewKind, PreviewOptions,
};
use package::Package;
use quick_xml::events::BytesStart;
use xml::XmlCursor;

pub(crate) fn preview(
    kind: PreviewKind,
    bytes: &[u8],
    options: &PreviewOptions,
    deadline: &Deadline,
) -> Result<DocumentPreview, PreviewError> {
    let mut package = Package::new(bytes, options, deadline)?;
    let mut builder = DocumentBuilder::new(options, deadline);
    match kind {
        PreviewKind::Docx => {
            let pages = docx::render(&mut package, &mut builder)?;
            Ok(builder.finish(DocumentFormat::Docx, pages))
        }
        PreviewKind::Pptx => {
            let pages = pptx::render(&mut package, &mut builder)?;
            Ok(builder.finish(DocumentFormat::Pptx, pages))
        }
        PreviewKind::Xlsx => {
            let pages = xlsx::render(&mut package, &mut builder)?;
            Ok(builder.finish(DocumentFormat::Xlsx, pages))
        }
        _ => Err(PreviewError::UnsupportedFormat(
            "not an Office preview kind".to_string(),
        )),
    }
}

pub(crate) struct DocumentBuilder<'a> {
    options: &'a PreviewOptions,
    deadline: &'a Deadline,
    text_bytes: usize,
    truncated: bool,
    warnings: Vec<String>,
}

impl<'a> DocumentBuilder<'a> {
    fn new(options: &'a PreviewOptions, deadline: &'a Deadline) -> Self {
        Self {
            options,
            deadline,
            text_bytes: 0,
            truncated: false,
            warnings: Vec::new(),
        }
    }

    pub(crate) fn page<'b>(&'b mut self, label: &str) -> PageBuilder<'b>
    where
        'a: 'b,
    {
        PageBuilder {
            label: sanitize_label(label),
            blocks: Vec::new(),
            text: String::new(),
            options: self.options,
            deadline: self.deadline,
            text_bytes: &mut self.text_bytes,
            truncated: &mut self.truncated,
            warnings: &mut self.warnings,
        }
    }

    fn finish(self, format: DocumentFormat, pages: Vec<DocumentPage>) -> DocumentPreview {
        DocumentPreview {
            format,
            pages,
            truncated: self.truncated,
            warnings: self.warnings,
        }
    }
}

pub(crate) struct PageBuilder<'a> {
    label: String,
    blocks: Vec<DocumentBlock>,
    text: String,
    options: &'a PreviewOptions,
    deadline: &'a Deadline,
    text_bytes: &'a mut usize,
    truncated: &'a mut bool,
    warnings: &'a mut Vec<String>,
}

impl PageBuilder<'_> {
    pub(crate) fn push_text(&mut self, text: &str) -> Result<(), PreviewError> {
        for (index, character) in text.chars().enumerate() {
            if index % 2048 == 0 {
                self.deadline.check()?;
            }
            let character = if character.is_control() && !matches!(character, '\n' | '\r' | '\t') {
                '\u{fffd}'
            } else {
                character
            };
            let mut encoded = [0_u8; 4];
            let length = character.encode_utf8(&mut encoded).len();
            if *self.text_bytes + length > self.options.max_office_text_bytes {
                *self.truncated = true;
                return Ok(());
            }
            self.text.push(character);
            *self.text_bytes += length;
        }
        Ok(())
    }

    pub(crate) fn push_paragraph(&mut self, text: &str) -> Result<(), PreviewError> {
        self.push_text(text)?;
        self.push_text("\n")
    }

    pub(crate) fn push_image(&mut self, image: ImagePreview) {
        self.flush_text();
        self.blocks.push(DocumentBlock::Image(image));
    }

    pub(crate) fn warn(&mut self, message: &str) {
        if self.warnings.len() >= 32 {
            *self.truncated = true;
            return;
        }
        let message: String = message
            .chars()
            .map(|character| {
                if character.is_control() {
                    '\u{fffd}'
                } else {
                    character
                }
            })
            .take(256)
            .collect();
        self.warnings.push(message);
    }

    pub(crate) fn finish(mut self) -> DocumentPage {
        self.flush_text();
        DocumentPage {
            label: self.label,
            blocks: self.blocks,
        }
    }

    fn flush_text(&mut self) {
        if !self.text.is_empty() {
            self.blocks
                .push(DocumentBlock::Text(std::mem::take(&mut self.text)));
        }
    }
}

fn sanitize_label(label: &str) -> String {
    label
        .chars()
        .map(|character| {
            if character.is_control() {
                '\u{fffd}'
            } else {
                character
            }
        })
        .take(256)
        .collect()
}

pub(crate) fn relationship_id(
    cursor: &XmlCursor<'_>,
    start: &BytesStart<'_>,
) -> Result<Option<String>, PreviewError> {
    if let Some(id) = cursor.attribute(start, b"embed")? {
        return Ok(Some(id));
    }
    cursor.attribute(start, b"id")
}

pub(crate) fn add_image(
    package: &mut Package<'_>,
    page: &mut PageBuilder<'_>,
    target: &str,
) -> Result<(), PreviewError> {
    let bytes = package.read_image(target)?;
    match crate::image_preview::preview(&bytes, page.options, page.deadline) {
        Ok(image) => {
            page.push_image(image);
            Ok(())
        }
        Err(PreviewError::UnsupportedFormat(_)) => {
            page.warn(&format!("Unsupported embedded image: {target}"));
            Ok(())
        }
        Err(PreviewError::InvalidData(message)) => {
            page.warn(&format!("Invalid embedded image {target}: {message}"));
            Ok(())
        }
        Err(error) => Err(error),
    }
}
