use super::docx::{handle_start, StartState};
use super::package::Package;
use super::xml::{local_name, XmlCursor};
use super::{relationship_id, DocumentBuilder};
use crate::{DocumentPage, PreviewError};
use quick_xml::events::Event;

const PRESENTATION_PART: &str = "ppt/presentation.xml";

pub(super) fn render(
    package: &mut Package<'_>,
    builder: &mut DocumentBuilder<'_>,
) -> Result<Vec<DocumentPage>, PreviewError> {
    let presentation_relationships = package.relationships(PRESENTATION_PART)?;
    let presentation = package.read_xml(PRESENTATION_PART)?;
    let mut cursor = XmlCursor::new(&presentation, builder.options, builder.deadline);
    let mut slide_parts = Vec::new();
    loop {
        match cursor.next()? {
            Event::Start(start) | Event::Empty(start)
                if local_name(start.name().as_ref()) == b"sldId" =>
            {
                let Some(id) = relationship_id(&cursor, &start)? else {
                    continue;
                };
                let Some(relationship) = presentation_relationships.get(&id) else {
                    continue;
                };
                if let Some(target) =
                    package.resolve_relationship(PRESENTATION_PART, relationship, "/slide")?
                {
                    if slide_parts.len() >= builder.options.max_office_pages {
                        builder.truncated = true;
                        break;
                    }
                    slide_parts.push(target);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if slide_parts.is_empty() {
        return Err(PreviewError::InvalidData(
            "PPTX presentation contains no readable slides".to_string(),
        ));
    }

    let mut pages = Vec::new();
    for (index, slide_part) in slide_parts.into_iter().enumerate() {
        if pages.len() >= builder.options.max_office_pages {
            builder.truncated = true;
            break;
        }
        let relationships = package.relationships(&slide_part)?;
        let bytes = package.read_xml(&slide_part)?;
        let mut cursor = XmlCursor::new(&bytes, builder.options, builder.deadline);
        let mut page = builder.page(&format!("Slide {}", index + 1));
        let mut paragraph = String::new();
        let mut in_paragraph = false;
        let mut in_text = false;
        let mut state = StartState {
            package: &mut *package,
            page: &mut page,
            relationships: &relationships,
            paragraph: &mut paragraph,
            in_paragraph: &mut in_paragraph,
            in_text: &mut in_text,
        };
        loop {
            match cursor.next()? {
                Event::Start(start) => {
                    handle_start(&cursor, &start, &slide_part, false, &mut state)?
                }
                Event::Empty(start) => {
                    handle_start(&cursor, &start, &slide_part, true, &mut state)?
                }
                Event::Text(text) => {
                    if *state.in_text {
                        state.paragraph.push_str(&cursor.text(&text)?);
                    }
                }
                Event::End(end) => match local_name(end.name().as_ref()) {
                    b"t" => *state.in_text = false,
                    b"p" if *state.in_paragraph => {
                        state.page.push_paragraph(state.paragraph)?;
                        state.paragraph.clear();
                        *state.in_paragraph = false;
                        *state.in_text = false;
                    }
                    _ => {}
                },
                Event::Eof => break,
                _ => {}
            }
        }
        if in_paragraph && !paragraph.is_empty() {
            page.push_paragraph(&paragraph)?;
        }
        pages.push(page.finish());
    }
    Ok(pages)
}
