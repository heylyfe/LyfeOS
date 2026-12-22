use super::package::{Package, Relationship};
use super::xml::{local_name, XmlCursor};
use super::{add_image, relationship_id, DocumentBuilder, PageBuilder};
use crate::budget::Deadline;
use crate::{DocumentPage, PreviewError, PreviewOptions};
use quick_xml::events::{BytesStart, Event};
use std::collections::HashMap;

const WORKBOOK_PART: &str = "xl/workbook.xml";
const SHARED_STRINGS_PART: &str = "xl/sharedStrings.xml";

#[derive(Default)]
struct CellState {
    kind: String,
    value: String,
    inline: String,
    in_value: bool,
    in_inline: bool,
    in_inline_text: bool,
}

pub(super) fn render(
    package: &mut Package<'_>,
    builder: &mut DocumentBuilder<'_>,
) -> Result<Vec<DocumentPage>, PreviewError> {
    let workbook_relationships = package.relationships(WORKBOOK_PART)?;
    let workbook = package.read_xml(WORKBOOK_PART)?;
    let mut cursor = XmlCursor::new(&workbook, builder.options, builder.deadline);
    let mut sheets = Vec::new();
    loop {
        match cursor.next()? {
            Event::Start(start) | Event::Empty(start)
                if local_name(start.name().as_ref()) == b"sheet" =>
            {
                if sheets.len() >= builder.options.max_office_pages {
                    builder.truncated = true;
                    break;
                }
                let name = cursor
                    .attribute(&start, b"name")?
                    .unwrap_or_else(|| format!("Sheet {}", sheets.len() + 1));
                let id = relationship_id(&cursor, &start)?.ok_or_else(|| {
                    PreviewError::InvalidData("worksheet has no relationship ID".to_string())
                })?;
                sheets.push((name, id));
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let shared_strings = read_shared_strings(package, builder.options, builder.deadline)?;

    let mut pages = Vec::new();
    for (sheet_name, relationship_id) in sheets {
        let relationship = workbook_relationships
            .get(&relationship_id)
            .ok_or_else(|| {
                PreviewError::InvalidData("worksheet relationship is missing".to_string())
            })?;
        // Chart sheets have no cells to show.
        let Some(part) = package.resolve_relationship(WORKBOOK_PART, relationship, "/worksheet")?
        else {
            continue;
        };
        match read_sheet(package, builder, &sheet_name, &part, &shared_strings) {
            Ok(page) => pages.push(page),
            // A later sheet that is too big must not hide the ones before it.
            Err(PreviewError::LimitExceeded(_) | PreviewError::Timeout) if !pages.is_empty() => {
                builder.truncated = true;
                break;
            }
            Err(error) => return Err(error),
        }
    }
    if pages.is_empty() {
        return Err(PreviewError::InvalidData(
            "XLSX workbook contains no worksheets".to_string(),
        ));
    }
    Ok(pages)
}

fn read_sheet(
    package: &mut Package<'_>,
    builder: &mut DocumentBuilder<'_>,
    sheet_name: &str,
    sheet_part: &str,
    shared_strings: &[String],
) -> Result<DocumentPage, PreviewError> {
    let sheet_relationships = package.relationships(sheet_part)?;
    let sheet = package.read_xml(sheet_part)?;
    let mut cursor = XmlCursor::new(&sheet, builder.options, builder.deadline);
    let mut page = builder.page(sheet_name);
    let mut row: Option<Vec<String>> = None;
    let mut cell: Option<CellState> = None;
    let mut drawing_part = None;

    loop {
        match cursor.next()? {
            Event::Start(start) => match local_name(start.name().as_ref()) {
                b"row" => row = Some(Vec::new()),
                b"c" => {
                    cell = Some(CellState {
                        kind: cursor.attribute(&start, b"t")?.unwrap_or_default(),
                        ..CellState::default()
                    });
                }
                b"v" => {
                    if let Some(cell) = &mut cell {
                        cell.in_value = true;
                    }
                }
                b"is" => {
                    if let Some(cell) = &mut cell {
                        cell.in_inline = true;
                    }
                }
                b"t" => {
                    if let Some(cell) = &mut cell {
                        if cell.in_inline {
                            cell.in_inline_text = true;
                        }
                    }
                }
                b"drawing" => {
                    drawing_part = resolve_drawing(
                        &cursor,
                        &start,
                        package,
                        &sheet_relationships,
                        sheet_part,
                    )?;
                }
                _ => {}
            },
            Event::Empty(start) if local_name(start.name().as_ref()) == b"drawing" => {
                drawing_part =
                    resolve_drawing(&cursor, &start, package, &sheet_relationships, sheet_part)?;
            }
            Event::Text(text) => {
                if let Some(cell) = &mut cell {
                    let value = cursor.text(&text)?;
                    if cell.in_value {
                        cell.value.push_str(&value);
                    } else if cell.in_inline_text {
                        cell.inline.push_str(&value);
                    }
                }
            }
            Event::End(end) => match local_name(end.name().as_ref()) {
                b"v" => {
                    if let Some(cell) = &mut cell {
                        cell.in_value = false;
                    }
                }
                b"t" => {
                    if let Some(cell) = &mut cell {
                        cell.in_inline_text = false;
                    }
                }
                b"is" => {
                    if let Some(cell) = &mut cell {
                        cell.in_inline = false;
                        cell.in_inline_text = false;
                    }
                }
                b"c" => {
                    if let Some(cell) = cell.take() {
                        let value = cell_value(cell, shared_strings)?;
                        row.get_or_insert_with(Vec::new).push(value);
                    }
                }
                b"row" => {
                    if let Some(row) = row.take() {
                        if !row.is_empty() {
                            page.push_text(&row.join("\t"))?;
                            page.push_text("\n")?;
                        }
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }

    if let Some(drawing_part) = drawing_part {
        add_drawing_images(package, &mut page, &drawing_part)?;
    }
    Ok(page.finish())
}

fn resolve_drawing(
    cursor: &XmlCursor<'_>,
    start: &BytesStart<'_>,
    package: &Package<'_>,
    relationships: &HashMap<String, Relationship>,
    sheet_part: &str,
) -> Result<Option<String>, PreviewError> {
    let Some(id) = relationship_id(cursor, start)? else {
        return Ok(None);
    };
    let Some(relationship) = relationships.get(&id) else {
        return Ok(None);
    };
    package.resolve_relationship(sheet_part, relationship, "/drawing")
}

fn cell_value(cell: CellState, shared_strings: &[String]) -> Result<String, PreviewError> {
    match cell.kind.as_str() {
        "s" => {
            let index = cell.value.trim().parse::<usize>().map_err(|_| {
                PreviewError::InvalidData("invalid shared-string index".to_string())
            })?;
            shared_strings.get(index).cloned().ok_or_else(|| {
                PreviewError::InvalidData("shared-string index is out of bounds".to_string())
            })
        }
        "inlineStr" => Ok(cell.inline),
        "b" => match cell.value.trim() {
            "1" => Ok("TRUE".to_string()),
            "0" => Ok("FALSE".to_string()),
            _ => Ok(cell.value),
        },
        _ => Ok(cell.value),
    }
}

fn read_shared_strings(
    package: &mut Package<'_>,
    options: &PreviewOptions,
    deadline: &Deadline,
) -> Result<Vec<String>, PreviewError> {
    let Some(bytes) = package.read_optional_xml(SHARED_STRINGS_PART)? else {
        return Ok(Vec::new());
    };
    let mut cursor = XmlCursor::new(&bytes, options, deadline);
    let mut strings = Vec::new();
    let mut current = String::new();
    let mut in_item = false;
    let mut in_text = false;
    let mut in_phonetic = false;
    let mut total_bytes = 0_usize;
    loop {
        match cursor.next()? {
            Event::Start(start) => match local_name(start.name().as_ref()) {
                b"si" => {
                    current.clear();
                    in_item = true;
                }
                b"rPh" => in_phonetic = true,
                b"t" if in_item && !in_phonetic => in_text = true,
                _ => {}
            },
            Event::Text(text) => {
                if in_text {
                    current.push_str(&cursor.text(&text)?);
                }
            }
            Event::End(end) => match local_name(end.name().as_ref()) {
                b"t" => in_text = false,
                b"rPh" => in_phonetic = false,
                b"si" => {
                    total_bytes = total_bytes.saturating_add(current.len());
                    if strings.len() >= 100_000 || total_bytes > options.max_office_text_bytes {
                        return Err(PreviewError::LimitExceeded("office shared-string cap"));
                    }
                    strings.push(std::mem::take(&mut current));
                    in_item = false;
                    in_text = false;
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(strings)
}

fn add_drawing_images(
    package: &mut Package<'_>,
    page: &mut PageBuilder<'_>,
    drawing_part: &str,
) -> Result<(), PreviewError> {
    let relationships = package.relationships(drawing_part)?;
    let bytes = package.read_xml(drawing_part)?;
    let mut cursor = XmlCursor::new(&bytes, page.options, page.deadline);
    loop {
        match cursor.next()? {
            Event::Start(start) | Event::Empty(start)
                if matches!(local_name(start.name().as_ref()), b"blip" | b"imagedata") =>
            {
                let Some(id) = relationship_id(&cursor, &start)? else {
                    continue;
                };
                let Some(relationship) = relationships.get(&id) else {
                    continue;
                };
                let Some(target) =
                    package.resolve_relationship(drawing_part, relationship, "/image")?
                else {
                    continue;
                };
                add_image(package, page, &target)?;
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(())
}
