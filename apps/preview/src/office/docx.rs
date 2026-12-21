use super::package::{Package, Relationship};
use super::xml::{local_name, XmlCursor};
use super::{add_image, relationship_id, DocumentBuilder, PageBuilder};
use crate::{DocumentPage, PreviewError};
use quick_xml::events::{BytesStart, Event};
use std::collections::HashMap;

const DOCUMENT_PART: &str = "word/document.xml";

pub(super) struct StartState<'a, 'b: 'a, 'c: 'a> {
    pub(super) package: &'a mut Package<'b>,
    pub(super) page: &'a mut PageBuilder<'c>,
    pub(super) relationships: &'a HashMap<String, Relationship>,
    pub(super) paragraph: &'a mut String,
    pub(super) in_paragraph: &'a mut bool,
    pub(super) in_text: &'a mut bool,
}

pub(super) fn render(
    package: &mut Package<'_>,
    builder: &mut DocumentBuilder<'_>,
) -> Result<Vec<DocumentPage>, PreviewError> {
    let relationships = package.relationships(DOCUMENT_PART)?;
    let bytes = package.read_xml(DOCUMENT_PART)?;
    let mut cursor = XmlCursor::new(&bytes, builder.options, builder.deadline);
    let mut page = builder.page("Document");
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
            Event::Start(start) => handle_start(&cursor, &start, DOCUMENT_PART, false, &mut state)?,
            Event::Empty(start) => handle_start(&cursor, &start, DOCUMENT_PART, true, &mut state)?,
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
    Ok(vec![page.finish()])
}

pub(super) fn handle_start(
    cursor: &XmlCursor<'_>,
    start: &BytesStart<'_>,
    source_part: &str,
    empty: bool,
    state: &mut StartState<'_, '_, '_>,
) -> Result<(), PreviewError> {
    match local_name(start.name().as_ref()) {
        b"p" if !empty => {
            state.paragraph.clear();
            *state.in_paragraph = true;
        }
        b"t" if !empty && *state.in_paragraph => *state.in_text = true,
        b"tab" if *state.in_paragraph => state.paragraph.push('\t'),
        b"br" if *state.in_paragraph => state.paragraph.push('\n'),
        b"blip" | b"imagedata" => {
            let Some(id) = relationship_id(cursor, start)? else {
                return Ok(());
            };
            let Some(relationship) = state.relationships.get(&id) else {
                return Ok(());
            };
            let Some(target) =
                state
                    .package
                    .resolve_relationship(source_part, relationship, "/image")?
            else {
                return Ok(());
            };
            if !state.paragraph.is_empty() {
                state.page.push_paragraph(state.paragraph)?;
                state.paragraph.clear();
            }
            add_image(&mut *state.package, &mut *state.page, &target)?;
        }
        _ => {}
    }
    Ok(())
}
