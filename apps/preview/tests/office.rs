use image::{DynamicImage, ImageBuffer, Rgba};
use preview::{
    preview_bytes, DocumentBlock, DocumentFormat, DocumentPreview, Preview, PreviewError,
    PreviewKind, PreviewOptions,
};
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;

fn text(value: &str) -> Vec<u8> {
    value.as_bytes().to_vec()
}

fn png() -> Vec<u8> {
    let mut bytes = Vec::new();
    DynamicImage::ImageRgba8(ImageBuffer::from_pixel(2, 2, Rgba([20, 40, 60, 255])))
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .unwrap();
    bytes
}

fn zip_parts(parts: Vec<(&str, Vec<u8>)>) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in parts {
        writer.start_file(name, options).unwrap();
        writer.write_all(&data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn document(preview: Preview) -> DocumentPreview {
    let Preview::Document(document) = preview else {
        panic!("wrong preview kind");
    };
    document
}

fn all_text(document: &DocumentPreview) -> String {
    document
        .pages
        .iter()
        .flat_map(|page| &page.blocks)
        .filter_map(|block| match block {
            DocumentBlock::Text(text) => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn image_count(document: &DocumentPreview) -> usize {
    document
        .pages
        .iter()
        .flat_map(|page| &page.blocks)
        .filter(|block| matches!(block, DocumentBlock::Image(_)))
        .count()
}

fn docx_parts(document_xml: &str, relationships: Option<&str>) -> Vec<(&'static str, Vec<u8>)> {
    let mut parts = vec![("word/document.xml", text(document_xml))];
    if let Some(relationships) = relationships {
        parts.push(("word/_rels/document.xml.rels", text(relationships)));
    }
    parts
}

#[test]
fn docx_extracts_text_and_images_but_not_macro_content() {
    let document_xml = r#"<w:document><w:body><w:p><w:r><w:t>Hello </w:t></w:r><w:r><w:t>DOCX</w:t></w:r></w:p><w:p><w:r><a:blip r:embed="rIdImg"/></w:r></w:p><w:p><w:r><w:instrText>MACRO_SHOULD_NOT_RUN</w:instrText></w:r></w:p></w:body></w:document>"#;
    let relationships = r#"<Relationships><Relationship Id="rIdImg" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/></Relationships>"#;
    let mut parts = docx_parts(document_xml, Some(relationships));
    parts.push(("word/media/image1.png", png()));
    parts.push(("word/vbaProject.bin", text("MACRO_SHOULD_NOT_RUN")));
    let preview = preview_bytes(
        PreviewKind::Docx,
        &zip_parts(parts),
        &PreviewOptions::default(),
    )
    .unwrap();
    let document = document(preview);
    assert_eq!(document.format, DocumentFormat::Docx);
    assert_eq!(document.pages.len(), 1);
    assert!(all_text(&document).contains("Hello DOCX"));
    assert!(!all_text(&document).contains("MACRO_SHOULD_NOT_RUN"));
    assert_eq!(image_count(&document), 1);
}

#[test]
fn pptx_uses_presentation_order_and_extracts_slide_images() {
    let parts = vec![
        (
            "ppt/presentation.xml",
            text(
                r#"<p:presentation><p:sldIdLst><p:sldId r:id="rId2"/><p:sldId r:id="rId1"/></p:sldIdLst></p:presentation>"#,
            ),
        ),
        (
            "ppt/_rels/presentation.xml.rels",
            text(
                r#"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide2.xml"/></Relationships>"#,
            ),
        ),
        (
            "ppt/slides/slide1.xml",
            text(r#"<p:sld><p:cSld><a:p><a:r><a:t>First</a:t></a:r></a:p></p:cSld></p:sld>"#),
        ),
        (
            "ppt/slides/slide2.xml",
            text(
                r#"<p:sld><p:cSld><a:p><a:r><a:t>Second</a:t></a:r></a:p><a:blip r:embed="rIdImg"/></p:cSld></p:sld>"#,
            ),
        ),
        (
            "ppt/slides/_rels/slide2.xml.rels",
            text(
                r#"<Relationships><Relationship Id="rIdImg" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image1.png"/></Relationships>"#,
            ),
        ),
        ("ppt/media/image1.png", png()),
    ];
    let preview = preview_bytes(
        PreviewKind::Pptx,
        &zip_parts(parts),
        &PreviewOptions::default(),
    )
    .unwrap();
    let document = document(preview);
    assert_eq!(document.format, DocumentFormat::Pptx);
    assert_eq!(document.pages.len(), 2);
    assert_eq!(document.pages[0].label, "Slide 1");
    assert!(document.pages[0]
        .blocks
        .iter()
        .any(|block| { matches!(block, DocumentBlock::Text(text) if text.contains("Second")) }));
    assert!(document.pages[1]
        .blocks
        .iter()
        .any(|block| { matches!(block, DocumentBlock::Text(text) if text.contains("First")) }));
    assert_eq!(image_count(&document), 1);
}

#[test]
fn xlsx_reads_every_sheet_with_cached_values_and_drawing_images() {
    let parts = vec![
        (
            "xl/workbook.xml",
            text(
                r#"<workbook><sheets><sheet name="First" r:id="rId1"/><sheet name="Second" r:id="rId2"/></sheets></workbook>"#,
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            text(
                r#"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/></Relationships>"#,
            ),
        ),
        (
            "xl/sharedStrings.xml",
            text(
                r#"<sst><si><t>Shared</t></si><si><r><t>Rich</t></r><r><t>Text</t></r></si></sst>"#,
            ),
        ),
        (
            "xl/worksheets/sheet1.xml",
            text(
                r#"<worksheet><sheetData><row><c t="s"><v>0</v></c><c t="inlineStr"><is><t>Inline</t></is></c><c><f>1+1</f><v>2</v></c><c t="s"><v>1</v></c></row></sheetData><drawing r:id="rIdDraw"/></worksheet>"#,
            ),
        ),
        (
            "xl/worksheets/_rels/sheet1.xml.rels",
            text(
                r#"<Relationships><Relationship Id="rIdDraw" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing" Target="../drawings/drawing1.xml"/></Relationships>"#,
            ),
        ),
        (
            "xl/drawings/drawing1.xml",
            text(
                r#"<xdr:wsDr><xdr:twoCellAnchor><a:blip r:embed="rIdImg"/></xdr:twoCellAnchor></xdr:wsDr>"#,
            ),
        ),
        (
            "xl/drawings/_rels/drawing1.xml.rels",
            text(
                r#"<Relationships><Relationship Id="rIdImg" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image1.png"/></Relationships>"#,
            ),
        ),
        ("xl/media/image1.png", png()),
        (
            "xl/worksheets/sheet2.xml",
            text(
                r#"<worksheet><sheetData><row><c t="inlineStr"><is><t>OtherSheet</t></is></c></row></sheetData></worksheet>"#,
            ),
        ),
    ];
    let preview = preview_bytes(
        PreviewKind::Xlsx,
        &zip_parts(parts),
        &PreviewOptions::default(),
    )
    .unwrap();
    let document = document(preview);
    assert_eq!(document.format, DocumentFormat::Xlsx);
    let labels: Vec<_> = document.pages.iter().map(|page| &*page.label).collect();
    assert_eq!(labels, ["First", "Second"]);
    let text = all_text(&document);
    assert!(text.contains("Shared"));
    assert!(text.contains("Inline"));
    assert!(text.contains("RichText"));
    assert!(text.contains('2'));
    assert!(!text.contains("1+1"));
    assert_eq!(
        document.pages[1].blocks,
        [DocumentBlock::Text("OtherSheet\n".to_string())]
    );
    assert_eq!(image_count(&document), 1);
}

#[test]
fn malformed_office_zips_and_xml_are_rejected() {
    for kind in [PreviewKind::Docx, PreviewKind::Pptx, PreviewKind::Xlsx] {
        assert!(preview_bytes(kind, b"PK\x03\x04broken", &PreviewOptions::default()).is_err());
    }
    let parts = docx_parts("<w:document><w:body></w:document>", None);
    assert!(preview_bytes(
        PreviewKind::Docx,
        &zip_parts(parts),
        &PreviewOptions::default()
    )
    .is_err());
}

#[test]
fn office_decompression_bombs_hit_ratio_and_part_caps() {
    let document_xml = format!("<w:document>{}</w:document>", " ".repeat(2 * 1024 * 1024));
    let bytes = zip_parts(docx_parts(&document_xml, None));
    assert!(bytes.len() < 100_000);
    assert!(matches!(
        preview_bytes(PreviewKind::Docx, &bytes, &PreviewOptions::default()),
        Err(PreviewError::LimitExceeded("office compression ratio cap"))
    ));
    let options = PreviewOptions {
        max_office_xml_bytes: 1024,
        ..PreviewOptions::default()
    };
    assert!(matches!(
        preview_bytes(PreviewKind::Docx, &bytes, &options),
        Err(PreviewError::LimitExceeded("office XML part cap"))
    ));
}

#[test]
fn office_dtd_depth_and_relationship_escape_are_rejected() {
    let dtd = docx_parts(
        r#"<!DOCTYPE w:document [<!ENTITY xxe SYSTEM "file:///etc/passwd">]><w:document>&xxe;</w:document>"#,
        None,
    );
    assert!(preview_bytes(
        PreviewKind::Docx,
        &zip_parts(dtd),
        &PreviewOptions::default()
    )
    .is_err());

    let options = PreviewOptions {
        max_office_xml_depth: 2,
        ..PreviewOptions::default()
    };
    let deep = docx_parts(
        "<w:document><w:body><w:p></w:p></w:body></w:document>",
        None,
    );
    assert!(matches!(
        preview_bytes(PreviewKind::Docx, &zip_parts(deep), &options),
        Err(PreviewError::LimitExceeded("OOXML XML depth cap"))
    ));

    let relationships = r#"<Relationships><Relationship Id="rIdImg" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../../../outside.png"/></Relationships>"#;
    let escaping = docx_parts(
        r#"<w:document><w:body><a:blip r:embed="rIdImg"/></w:body></w:document>"#,
        Some(relationships),
    );
    assert!(preview_bytes(
        PreviewKind::Docx,
        &zip_parts(escaping),
        &PreviewOptions::default()
    )
    .is_err());
}

#[test]
fn duplicate_office_part_names_are_rejected() {
    let parts = vec![
        ("word/a.xml", text("<w:document/>")),
        ("word/b.xml", text("<w:document/>")),
    ];
    let mut bytes = zip_parts(parts);
    for from in [b"word/a.xml", b"word/b.xml"] {
        for index in 0..=bytes.len() - from.len() {
            if &bytes[index..index + from.len()] == from {
                bytes[index..index + from.len()].copy_from_slice(b"word/c.xml");
            }
        }
    }
    let error = preview_bytes(PreviewKind::Docx, &bytes, &PreviewOptions::default()).unwrap_err();
    assert!(error.to_string().contains("duplicate"), "{error:?}");
}

#[test]
fn pptx_slide_discovery_stops_at_the_page_cap() {
    let mut presentation = String::from("<p:presentation><p:sldIdLst>");
    let mut relationships = String::from("<Relationships>");
    let mut parts = Vec::new();
    for index in 0..3 {
        presentation.push_str(&format!("<p:sldId r:id=\"rId{index}\"/>"));
        relationships.push_str(&format!(
            "<Relationship Id=\"rId{index}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{index}.xml\"/>"
        ));
        let slide_name = match index {
            0 => "ppt/slides/slide0.xml",
            1 => "ppt/slides/slide1.xml",
            _ => "ppt/slides/slide2.xml",
        };
        parts.push((
            slide_name,
            text(&format!(
                "<p:sld><a:p><a:r><a:t>Slide {index}</a:t></a:r></a:p></p:sld>"
            )),
        ));
    }
    presentation.push_str("</p:sldIdLst></p:presentation>");
    relationships.push_str("</Relationships>");
    parts.push(("ppt/presentation.xml", text(&presentation)));
    parts.push(("ppt/_rels/presentation.xml.rels", text(&relationships)));
    let options = PreviewOptions {
        max_office_pages: 2,
        ..PreviewOptions::default()
    };
    let preview = preview_bytes(PreviewKind::Pptx, &zip_parts(parts), &options).unwrap();
    let document = document(preview);
    assert_eq!(document.pages.len(), 2);
    assert!(document.truncated);
}

#[test]
fn external_relationships_are_ignored_and_text_cap_is_marked() {
    let relationships = r#"<Relationships><Relationship Id="rIdImg" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="file:///etc/passwd" TargetMode="External"/></Relationships>"#;
    let parts = docx_parts(
        r#"<w:document><w:body><w:p><w:r><w:t>Hello</w:t></w:r></w:p><a:blip r:embed="rIdImg"/></w:body></w:document>"#,
        Some(relationships),
    );
    let options = PreviewOptions {
        max_office_text_bytes: 4,
        ..PreviewOptions::default()
    };
    let preview = preview_bytes(PreviewKind::Docx, &zip_parts(parts), &options).unwrap();
    let document = document(preview);
    assert!(document.truncated);
    assert!(all_text(&document).len() <= 4);
    assert_eq!(image_count(&document), 0);
}

#[test]
fn docx_entities_and_character_references_become_text() {
    // quick-xml 0.38+ reports references as separate events; Preview must still
    // join them into the same paragraph and refuse unknown entities.
    let document_xml = r#"<w:document><w:body><w:p><w:r><w:t>Tom &amp; Jerry &lt;3 &#65;&#x42;C</w:t></w:r></w:p></w:body></w:document>"#;
    let preview = preview_bytes(
        PreviewKind::Docx,
        &zip_parts(docx_parts(document_xml, None)),
        &PreviewOptions::default(),
    )
    .unwrap();
    assert_eq!(
        all_text(&document(preview)).trim_end(),
        "Tom & Jerry <3 ABC"
    );

    let unknown = r#"<w:document><w:body><w:p><w:r><w:t>bad &nbsp; entity</w:t></w:r></w:p></w:body></w:document>"#;
    let error = preview_bytes(
        PreviewKind::Docx,
        &zip_parts(docx_parts(unknown, None)),
        &PreviewOptions::default(),
    )
    .unwrap_err();
    assert!(matches!(error, PreviewError::InvalidData(_)), "{error:?}");
}
