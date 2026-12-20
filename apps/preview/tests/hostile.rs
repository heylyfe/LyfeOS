use preview::{preview_bytes, PreviewKind, PreviewOptions};

#[test]
fn arbitrary_and_truncated_inputs_do_not_panic() {
    let options = PreviewOptions {
        max_input_bytes: 4096,
        ..PreviewOptions::default()
    };
    let kinds = [
        PreviewKind::Text,
        PreviewKind::Code,
        PreviewKind::Markdown,
        PreviewKind::Json,
        PreviewKind::Csv,
        PreviewKind::Image,
        PreviewKind::Svg,
        PreviewKind::Pdf,
        PreviewKind::Docx,
        PreviewKind::Pptx,
        PreviewKind::Xlsx,
        PreviewKind::Unsupported,
        PreviewKind::Zip,
        PreviewKind::Tar,
        PreviewKind::TarGz,
        PreviewKind::SevenZip,
    ];

    for kind in kinds {
        for length in [0, 1, 2, 6, 31, 32, 33, 255, 4096] {
            let bytes = vec![0xff; length];
            let result = std::panic::catch_unwind(|| preview_bytes(kind, &bytes, &options));
            assert!(
                result.is_ok(),
                "parser panicked for {kind:?} at {length} bytes"
            );
        }
    }
}

#[test]
fn invalid_options_are_rejected() {
    let options = PreviewOptions {
        max_input_bytes: 0,
        ..PreviewOptions::default()
    };
    assert!(preview_bytes(PreviewKind::Text, b"text", &options).is_err());
    let options = PreviewOptions {
        max_archive_entries: 0,
        ..PreviewOptions::default()
    };
    assert!(preview_bytes(PreviewKind::Zip, b"zip", &options).is_err());
}
