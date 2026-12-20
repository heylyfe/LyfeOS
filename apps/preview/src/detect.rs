use crate::PreviewKind;
use std::path::Path;

pub fn detect_format(path: impl AsRef<Path>, bytes: &[u8]) -> PreviewKind {
    let path = path.as_ref();
    let extension_kind = PreviewKind::from_path(path).unwrap_or(PreviewKind::Unsupported);

    if bytes.starts_with(b"%PDF-") {
        return PreviewKind::Pdf;
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(b"\xff\xd8\xff")
        || bytes.starts_with(b"GIF87a")
        || bytes.starts_with(b"GIF89a")
        || (bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
    {
        return PreviewKind::Image;
    }
    if bytes.starts_with(b"7z\xbc\xaf\x27\x1c") {
        return PreviewKind::SevenZip;
    }
    if bytes.starts_with(b"PK\x03\x04")
        || bytes.starts_with(b"PK\x05\x06")
        || bytes.starts_with(b"PK\x07\x08")
    {
        return match extension_kind {
            PreviewKind::Docx | PreviewKind::Pptx | PreviewKind::Xlsx => extension_kind,
            _ => PreviewKind::Zip,
        };
    }
    if bytes.starts_with(b"\x1f\x8b") {
        return match extension_kind {
            PreviewKind::TarGz => PreviewKind::TarGz,
            _ => PreviewKind::Unsupported,
        };
    }
    if bytes.starts_with(b"MZ") || bytes.starts_with(b"\x7fELF") {
        return PreviewKind::Unsupported;
    }
    if matches!(extension_kind, PreviewKind::Svg | PreviewKind::Unsupported)
        && looks_like_svg(bytes)
    {
        return PreviewKind::Svg;
    }

    extension_kind
}

fn looks_like_svg(bytes: &[u8]) -> bool {
    let prefix = &bytes[..bytes.len().min(4096)];
    let Ok(text) = std::str::from_utf8(prefix) else {
        return false;
    };
    let text = text.trim_start_matches('\u{feff}').trim_start();
    text.starts_with("<svg") || (text.starts_with("<?xml") && text.contains("<svg"))
}
