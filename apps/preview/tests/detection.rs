mod common;

use common::TestDir;
use preview::{
    detect_format, preview_bytes, render_path, LocalRenderer, Preview, PreviewKind, PreviewOptions,
};

#[test]
fn extensions_cover_all_core_document_kinds() {
    for (path, expected) in [
        ("note.txt", PreviewKind::Text),
        ("main.rs", PreviewKind::Code),
        ("table.csv", PreviewKind::Csv),
        ("vector.svg", PreviewKind::Svg),
        ("document.pdf", PreviewKind::Pdf),
        ("document.docx", PreviewKind::Docx),
        ("slides.pptx", PreviewKind::Pptx),
        ("book.xlsx", PreviewKind::Xlsx),
    ] {
        assert_eq!(PreviewKind::from_path(path).unwrap(), expected);
    }
}

#[test]
fn magic_and_office_extensions_drive_detection() {
    assert_eq!(
        detect_format("image.txt", b"\x89PNG\r\n\x1a\nrest"),
        PreviewKind::Image
    );
    assert_eq!(
        detect_format("document.bin", b"%PDF-1.7\n"),
        PreviewKind::Pdf
    );
    assert_eq!(
        detect_format("document.docx", b"PK\x03\x04rest"),
        PreviewKind::Docx
    );
    assert_eq!(
        detect_format("archive.bin", b"PK\x03\x04rest"),
        PreviewKind::Zip
    );
    assert_eq!(
        detect_format("program.png", b"MZrest"),
        PreviewKind::Unsupported
    );
    assert_eq!(
        detect_format("unknown.bin", b"plain bytes"),
        PreviewKind::Unsupported
    );
}

#[test]
fn unsupported_and_pdf_return_explicit_fallbacks() {
    for kind in [PreviewKind::Unsupported, PreviewKind::Pdf] {
        let preview = preview_bytes(kind, b"data", &PreviewOptions::default()).unwrap();
        assert!(matches!(preview, Preview::Unsupported(_)));
    }
}

#[test]
fn renderer_trait_receives_detected_csv() {
    let directory = TestDir::new();
    let path = directory.path().join("table.csv");
    std::fs::write(&path, b"a,b\n1,2\n").unwrap();
    let preview = render_path(&LocalRenderer, &path, &PreviewOptions::default()).unwrap();
    let Preview::Csv(csv) = preview else {
        panic!("wrong preview kind");
    };
    assert_eq!(csv.text, "a,b\n1,2\n");
}
