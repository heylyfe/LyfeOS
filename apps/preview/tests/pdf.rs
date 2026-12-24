use preview::{
    preview_bytes, preview_bytes_page, PdfPreview, Preview, PreviewError, PreviewKind,
    PreviewOptions,
};

fn pdf(contents: &[&str]) -> Vec<u8> {
    pdf_with_extras(contents, "[0 0 200 200]", "", "")
}

fn pdf_with_extras(
    contents: &[&str],
    media_box: &str,
    catalog_extra: &str,
    page_extra: &str,
) -> Vec<u8> {
    let object_count = 3 + contents.len() * 2;
    let kids = (0..contents.len())
        .map(|index| format!("{} 0 R", 4 + index * 2))
        .collect::<Vec<_>>()
        .join(" ");
    let mut objects = vec![Vec::new(); object_count];
    objects[0] = format!("<< /Type /Catalog /Pages 2 0 R{catalog_extra} >>").into_bytes();
    objects[1] = format!(
        "<< /Type /Pages /Kids [{kids}] /Count {} >>",
        contents.len()
    )
    .into_bytes();
    objects[2] =
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_vec();
    for (index, content) in contents.iter().enumerate() {
        let page_object = 3 + index * 2;
        let content_object = page_object + 1;
        objects[page_object] = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox {media_box} /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R{page_extra} >>",
            content_object + 1
        )
        .into_bytes();
        objects[content_object] = format!(
            "<< /Length {} >>\nstream\n{}\nendstream",
            content.len(),
            content
        )
        .into_bytes();
    }

    let mut bytes = b"%PDF-1.7\n".to_vec();
    let mut offsets = vec![0_usize; object_count + 1];
    for (index, object) in objects.iter().enumerate() {
        let id = index + 1;
        offsets[id] = bytes.len();
        bytes.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        bytes.extend_from_slice(object);
        bytes.extend_from_slice(b"\nendobj\n");
    }
    let xref = bytes.len();
    bytes.extend_from_slice(format!("xref\n0 {}\n", object_count + 1).as_bytes());
    bytes.extend_from_slice(b"0000000000 65535 f \n");
    for offset in offsets.iter().skip(1) {
        bytes.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            object_count + 1
        )
        .as_bytes(),
    );
    bytes
}

fn render_page(bytes: &[u8], page: u32, options: &PreviewOptions) -> PdfPreview {
    let preview = preview_bytes_page(PreviewKind::Pdf, bytes, page, options).unwrap();
    let Preview::Pdf(preview) = preview else {
        panic!("wrong preview kind");
    };
    preview
}

#[test]
fn renders_first_and_adjacent_pages_with_bounded_rgba() {
    let bytes = pdf(&[
        "BT /F1 18 Tf 20 100 Td (Page one) Tj ET",
        "0 0 1 rg 0 0 200 200 re f",
        "BT /F1 18 Tf 20 100 Td (Page three) Tj ET",
    ]);
    let options = PreviewOptions {
        max_thumbnail_dimension: 64,
        ..PreviewOptions::default()
    };
    let first = render_page(&bytes, 0, &options);
    let second = render_page(&bytes, 1, &options);
    let third = render_page(&bytes, 2, &options);
    assert_eq!(first.total_pages, 3);
    assert_eq!((first.page, second.page, third.page), (0, 1, 2));
    for preview in [&first, &second, &third] {
        assert!(preview.thumbnail.width <= 64);
        assert!(preview.thumbnail.height <= 64);
        assert_eq!(
            preview.thumbnail.rgba.len(),
            preview.thumbnail.width as usize * preview.thumbnail.height as usize * 4
        );
    }
    assert_ne!(first.thumbnail.rgba, second.thumbnail.rgba);
    assert_ne!(second.thumbnail.rgba, third.thumbnail.rgba);
}

#[test]
fn extracts_accented_text_and_leaves_scanned_pages_empty() {
    let bytes = pdf(&[
        "BT /F1 18 Tf 20 100 Td (Caf\\351 \\340 fran\\347ais) Tj ET",
        "BT /F1 18 Tf 20 100 Td (Second page) Tj ET",
        "0 0 1 rg 0 0 200 200 re f",
    ]);
    let preview = render_page(&bytes, 0, &PreviewOptions::default());
    assert_eq!(preview.text, ["Café à français\n", "Second page\n", ""]);
    assert!(!preview.text_truncated);
}

#[test]
fn split_words_are_joined_and_missing_spaces_restored() {
    let bytes = pdf(&[concat!(
        "BT /F1 18 Tf 20 100 Td (The of) Tj (fice ) Tj [(two) -300 (w) 40 (ords)] TJ ",
        "0 -20 Td (below) Tj ET"
    )]);
    let preview = render_page(&bytes, 0, &PreviewOptions::default());
    assert_eq!(preview.text, ["The office two words\nbelow\n"]);
}

#[test]
fn the_page_on_screen_gets_its_text_first() {
    let bytes = pdf(&[
        "BT /F1 18 Tf 20 100 Td (First) Tj ET",
        "BT /F1 18 Tf 20 100 Td (Second) Tj ET",
    ]);
    let options = PreviewOptions {
        max_text_bytes: 6,
        ..PreviewOptions::default()
    };
    let preview = render_page(&bytes, 1, &options);
    assert_eq!(preview.text, ["", "Second"]);
    assert!(preview.text_truncated);
}

#[test]
fn pdf_text_cap_preserves_utf8_boundaries() {
    let bytes = pdf(&["BT /F1 18 Tf 20 100 Td (Caf\\351) Tj ET"]);
    let options = PreviewOptions {
        max_text_bytes: 4,
        ..PreviewOptions::default()
    };
    let preview = render_page(&bytes, 0, &options);
    assert_eq!(preview.text, ["Caf"]);
    assert!(preview.text_truncated);
    assert!(preview.text.iter().map(String::len).sum::<usize>() <= 4);
}

#[test]
fn javascript_links_and_annotations_are_not_rendered_or_opened() {
    let content = "0 0 1 rg 10 10 50 50 re f";
    let plain = pdf(&[content]);
    let active = pdf_with_extras(
        &[content],
        "[0 0 200 200]",
        " /OpenAction << /S /JavaScript /JS (app.alert({preview});) >>",
        " /Annots [<< /Type /Annot /Subtype /Link /Rect [0 0 100 100] /A << /S /URI /URI (https://example.invalid/) >> >>]",
    );
    let options = PreviewOptions::default();
    assert_eq!(
        render_page(&plain, 0, &options),
        render_page(&active, 0, &options)
    );
}

#[test]
fn malformed_huge_and_out_of_range_pdfs_fail_closed() {
    let options = PreviewOptions::default();
    for bytes in [
        b"".as_slice(),
        b"%PDF-1.7".as_slice(),
        b"not a pdf".as_slice(),
        &pdf(&["BT /F1 12 Tf (truncated) Tj ET"])[..40],
    ] {
        assert!(preview_bytes(PreviewKind::Pdf, bytes, &options).is_err());
    }

    let huge = pdf_with_extras(
        &["0 0 1 rg 0 0 10 10 re f"],
        "[0 0 1000000 1000000]",
        "",
        "",
    );
    assert!(matches!(
        preview_bytes(PreviewKind::Pdf, &huge, &options),
        Err(PreviewError::LimitExceeded("PDF page dimension cap"))
    ));

    let wide = pdf_with_extras(&["0 0 1 rg 0 0 10 10 re f"], "[0 0 16384 1]", "", "");
    assert!(matches!(
        preview_bytes(PreviewKind::Pdf, &wide, &options),
        Err(PreviewError::LimitExceeded(
            "PDF page aspect ratio exceeds thumbnail budget"
        ))
    ));

    let three_pages = pdf(&["0 0 0 rg", "0 0 0 rg", "0 0 0 rg"]);
    let limited = PreviewOptions {
        max_pdf_pages: 2,
        ..PreviewOptions::default()
    };
    assert!(matches!(
        preview_bytes(PreviewKind::Pdf, &three_pages, &limited),
        Err(PreviewError::LimitExceeded("PDF page count cap"))
    ));
    assert!(matches!(
        preview_bytes_page(PreviewKind::Pdf, &three_pages, 3, &options),
        Err(PreviewError::InvalidData(_))
    ));
    assert!(matches!(
        preview_bytes_page(PreviewKind::Text, b"text", 1, &options),
        Err(PreviewError::InvalidData(_))
    ));
}

#[test]
fn pixel_and_allocation_caps_bound_the_returned_page() {
    let bytes = pdf(&["0 0 1 rg 0 0 200 200 re f"]);
    let options = PreviewOptions {
        max_image_pixels: 1,
        max_image_alloc_bytes: 4,
        ..PreviewOptions::default()
    };
    let preview = render_page(&bytes, 0, &options);
    assert_eq!((preview.thumbnail.width, preview.thumbnail.height), (1, 1));
    assert_eq!(preview.thumbnail.rgba.len(), 4);
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
mod worker_tests {
    use super::*;
    use preview::{ProcessRenderer, Renderer};
    use std::time::{Duration, Instant};

    fn worker() -> ProcessRenderer {
        ProcessRenderer::new(env!("CARGO_BIN_EXE_preview-worker"))
    }

    #[test]
    fn worker_protocol_v4_renders_requested_pages_and_text() {
        let bytes = pdf(&[
            "BT /F1 18 Tf 20 100 Td (First page) Tj ET",
            "BT /F1 18 Tf 20 100 Td (Caf\\351) Tj ET",
        ]);
        let preview = worker()
            .render_page(PreviewKind::Pdf, &bytes, 1, &PreviewOptions::default())
            .unwrap();
        let Preview::Pdf(preview) = preview else {
            panic!("wrong preview kind");
        };
        assert_eq!((preview.page, preview.total_pages), (1, 2));
        assert_eq!(preview.text, ["First page\n", "Café\n"]);
    }

    #[test]
    fn worker_survives_negative_dash_with_locked_kurbo() {
        let bytes = pdf(&["[-3 2] 0 d 0 0 m 100 100 l S"]);
        let started = Instant::now();
        let preview = worker()
            .render(PreviewKind::Pdf, &bytes, &PreviewOptions::default())
            .unwrap();
        let Preview::Pdf(preview) = preview else {
            panic!("wrong preview kind");
        };
        assert_eq!(preview.total_pages, 1);
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn worker_contains_inline_image_stack_exhaustion() {
        let repeated = "q BI /W 1 /H 1 /BPC 8 /CS /G ID x EI Q %EI\n".repeat(12_000);
        let bytes = pdf(&[&repeated]);
        let options = PreviewOptions {
            worker_cpu_seconds: 1,
            worker_timeout: Duration::from_secs(1),
            ..PreviewOptions::default()
        };
        let started = Instant::now();
        let result = worker().render(PreviewKind::Pdf, &bytes, &options);
        assert!(
            matches!(
                result,
                Err(PreviewError::WorkerCrashed | PreviewError::WorkerTimeout)
            ),
            "{:?}",
            result.err()
        );
        assert!(started.elapsed() < Duration::from_secs(4));
    }

    #[test]
    fn huge_inline_image_is_rejected_or_bounded() {
        let bytes = pdf(&["q BI /W 100000 /H 100000 /BPC 8 /CS /RGB ID x EI Q"]);
        let options = PreviewOptions {
            worker_cpu_seconds: 1,
            worker_timeout: Duration::from_secs(1),
            ..PreviewOptions::default()
        };
        let started = Instant::now();
        let result = worker().render(PreviewKind::Pdf, &bytes, &options);
        if let Ok(Preview::Pdf(preview)) = result {
            assert!(preview.thumbnail.width <= options.max_thumbnail_dimension);
            assert!(preview.thumbnail.height <= options.max_thumbnail_dimension);
            assert!(preview.thumbnail.rgba.len() as u64 <= options.max_image_alloc_bytes);
        }
        assert!(started.elapsed() < Duration::from_secs(4));
    }
}
