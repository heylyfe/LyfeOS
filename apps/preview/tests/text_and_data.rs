mod common;

use common::TestDir;
use preview::{
    preview_bytes, preview_file, preview_reader, JsonRoot, Preview, PreviewError, PreviewKind,
    PreviewOptions,
};
use std::io::{Cursor, Read};
use std::time::Duration;
use syntax_highlight::Scope;

#[test]
fn text_preserves_allowed_whitespace_and_strips_bom() {
    let options = PreviewOptions::default();
    let preview =
        preview_bytes(PreviewKind::Text, b"\xef\xbb\xbfhello\n\tworld\r", &options).unwrap();
    let Preview::Text(text) = preview else {
        panic!("wrong preview kind");
    };
    assert_eq!(text.text, "hello\n\tworld\r");
    assert!(!text.truncated);
}

#[test]
fn text_sanitizes_controls_and_truncates_on_character_boundaries() {
    let options = PreviewOptions {
        max_text_bytes: 5,
        ..PreviewOptions::default()
    };
    let preview =
        preview_bytes(PreviewKind::Text, "A\u{1b}B\u{20ac}C".as_bytes(), &options).unwrap();
    let Preview::Text(text) = preview else {
        panic!("wrong preview kind");
    };
    assert_eq!(text.text, "A\u{fffd}B");
    assert_eq!(text.text.len(), 5);
    assert!(text.truncated);
}

#[test]
fn invalid_utf8_is_rejected() {
    let error = preview_bytes(
        PreviewKind::Text,
        &[0xf0, 0x28, 0x8c, 0x28],
        &PreviewOptions::default(),
    )
    .unwrap_err();
    assert!(matches!(error, PreviewError::InvalidData(_)));
}

#[test]
fn byte_input_cap_is_enforced_for_slices_and_readers() {
    let options = PreviewOptions {
        max_input_bytes: 3,
        ..PreviewOptions::default()
    };
    assert!(matches!(
        preview_bytes(PreviewKind::Text, b"four", &options),
        Err(PreviewError::InputTooLarge { limit: 3 })
    ));
    assert!(matches!(
        preview_reader(PreviewKind::Text, Cursor::new(b"four"), &options),
        Err(PreviewError::InputTooLarge { limit: 3 })
    ));
    assert!(preview_reader(PreviewKind::Text, Cursor::new(b"tri"), &options).is_ok());
    assert!(preview_reader(PreviewKind::Text, Cursor::new(b""), &options).is_ok());
}

struct SlowReader {
    remaining: usize,
}

impl Read for SlowReader {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        std::thread::sleep(Duration::from_millis(5));
        if self.remaining == 0 || buffer.is_empty() {
            return Ok(0);
        }
        buffer[0] = b'a';
        self.remaining -= 1;
        Ok(1)
    }
}

#[test]
fn slow_reader_obeys_deadline() {
    let options = PreviewOptions {
        timeout: Duration::from_millis(1),
        ..PreviewOptions::default()
    };
    let result = preview_reader(PreviewKind::Text, SlowReader { remaining: 100 }, &options);
    assert!(matches!(result, Err(PreviewError::Timeout)));
}

#[test]
fn zero_deadline_expires_before_parsing() {
    let options = PreviewOptions {
        timeout: Duration::ZERO,
        ..PreviewOptions::default()
    };
    assert!(matches!(
        preview_bytes(PreviewKind::Json, b"{}", &options),
        Err(PreviewError::Timeout)
    ));
}

#[test]
fn json_is_pretty_printed_with_root_type() {
    let preview = preview_bytes(
        PreviewKind::Json,
        br#"{"message":"one\ntwo","items":[1,true,null]}"#,
        &PreviewOptions::default(),
    )
    .unwrap();
    let Preview::Json(json) = preview else {
        panic!("wrong preview kind");
    };
    assert_eq!(json.root, JsonRoot::Object);
    assert!(json.text.contains("\n  \"message\": \"one\\ntwo\""));
    assert!(!json.truncated);
}

#[test]
fn json_rejects_malformed_deep_and_oversized_input() {
    let options = PreviewOptions::default();
    assert!(matches!(
        preview_bytes(PreviewKind::Json, b"{broken", &options),
        Err(PreviewError::InvalidData(_))
    ));
    let deep = format!("{}0{}", "[".repeat(130), "]".repeat(130));
    assert!(matches!(
        preview_bytes(PreviewKind::Json, deep.as_bytes(), &options),
        Err(PreviewError::InvalidData(_))
    ));
    let limited = PreviewOptions {
        max_json_bytes: 4,
        ..PreviewOptions::default()
    };
    assert!(matches!(
        preview_bytes(PreviewKind::Json, b"[1,2]", &limited),
        Err(PreviewError::InputTooLarge { limit: 4 })
    ));
}

#[test]
fn json_output_is_bounded_and_marked() {
    let options = PreviewOptions {
        max_text_bytes: 8,
        ..PreviewOptions::default()
    };
    let preview = preview_bytes(PreviewKind::Json, b"[1,2,3,4]", &options).unwrap();
    let Preview::Json(json) = preview else {
        panic!("wrong preview kind");
    };
    assert_eq!(json.root, JsonRoot::Array);
    assert!(json.text.len() <= 8);
    assert!(json.truncated);
}

#[test]
fn markdown_is_highlighted_and_ignores_html_and_link_targets() {
    let directory = TestDir::new();
    let marker = directory.path().join("markdown-executed");
    let source = format!(
        "# Title\n\n<script>alert(1)</script>\n\n[Safe](javascript:alert(1)) ![Alt](https://invalid.example/image)\n\n```sh\ntouch {}\n```\n",
        marker.display()
    );
    let preview = preview_bytes(
        PreviewKind::Markdown,
        source.as_bytes(),
        &PreviewOptions::default(),
    )
    .unwrap();
    let Preview::Markdown(markdown) = preview else {
        panic!("wrong preview kind");
    };
    assert!(markdown.text.contains("# Title"));
    assert!(markdown.text.contains("```sh"));
    assert!(markdown.text.contains("Safe"));
    assert!(markdown.text.contains("Alt"));
    assert!(markdown.text.contains("touch"));
    assert!(!markdown.text.contains("<script>"));
    assert!(!markdown.text.contains("javascript:"));
    assert!(!markdown.text.contains("https://"));
    assert!(markdown
        .spans
        .iter()
        .any(|span| span.scope == Scope::Heading));
    assert!(!marker.exists());
}

#[test]
fn markdown_output_is_bounded() {
    let options = PreviewOptions {
        max_text_bytes: 4,
        ..PreviewOptions::default()
    };
    let preview = preview_bytes(PreviewKind::Markdown, b"#abcdefgh", &options).unwrap();
    let Preview::Markdown(markdown) = preview else {
        panic!("wrong preview kind");
    };
    assert!(markdown.text.len() <= 4);
    assert!(markdown.truncated);
    assert_eq!(
        markdown.spans.last().map(|span| span.end),
        Some(markdown.text.len())
    );
}

#[test]
fn code_uses_its_extension_language_without_executing_the_file() {
    let directory = TestDir::new();
    let marker = directory.path().join("code-executed");
    let path = directory.path().join("main.rs");
    let source = format!(
        "fn main() {{ std::fs::write({:?}, b\"x\").unwrap(); }}\n",
        marker.display().to_string()
    );
    std::fs::write(&path, &source).unwrap();
    let preview = preview_file(&path, &PreviewOptions::default()).unwrap();
    let Preview::Code(code) = preview else {
        panic!("wrong preview kind");
    };
    assert_eq!(code.text, source);
    assert!(code.spans.iter().any(|span| span.scope == Scope::Keyword));
    assert!(!marker.exists());
    assert_eq!(std::fs::read_to_string(path).unwrap(), source);

    let Preview::Code(plain) = preview_bytes(
        PreviewKind::Code,
        b"fn main() {}",
        &PreviewOptions::default(),
    )
    .unwrap() else {
        panic!("wrong preview kind");
    };
    assert!(plain.spans.iter().all(|span| span.scope == Scope::Text));
}

#[test]
fn path_detection_handles_compound_and_unknown_extensions() {
    assert_eq!(
        PreviewKind::from_path("ARCHIVE.TAR.GZ").unwrap(),
        PreviewKind::TarGz
    );
    assert_eq!(
        PreviewKind::from_path("archive.tgz").unwrap(),
        PreviewKind::TarGz
    );
    assert_eq!(
        PreviewKind::from_path("image.JPEG").unwrap(),
        PreviewKind::Image
    );
    assert!(matches!(
        PreviewKind::from_path("program.exe"),
        Err(PreviewError::UnsupportedFormat(_))
    ));
}

#[test]
fn file_preview_rejects_directories_and_enforces_metadata_cap() {
    let directory = TestDir::new();
    assert!(matches!(
        preview_file(directory.path(), &PreviewOptions::default()),
        Err(PreviewError::UnsupportedFormat(_)) | Err(PreviewError::InvalidData(_))
    ));
    let path = directory.path().join("large.txt");
    std::fs::write(&path, b"four").unwrap();
    let options = PreviewOptions {
        max_input_bytes: 3,
        ..PreviewOptions::default()
    };
    assert!(matches!(
        preview_file(&path, &options),
        Err(PreviewError::InputTooLarge { limit: 3 })
    ));
}

#[cfg(unix)]
#[test]
fn file_preview_rejects_symlinks() {
    let directory = TestDir::new();
    let target = directory.path().join("target.txt");
    let link = directory.path().join("link.txt");
    std::fs::write(&target, b"hello").unwrap();
    std::os::unix::fs::symlink(&target, &link).unwrap();
    assert!(matches!(
        preview_file(&link, &PreviewOptions::default()),
        Err(PreviewError::InvalidData(_))
    ));
}

#[test]
fn markdown_lists_keep_their_marks() {
    let source = "- one\n- two\n    1. a\n    2. b\n\n3. loose\n\n4. list\n";
    let options = PreviewOptions::default();
    let preview = preview_bytes(PreviewKind::Markdown, source.as_bytes(), &options).unwrap();
    let Preview::Markdown(markdown) = preview else {
        panic!("wrong preview kind");
    };
    let lines: Vec<_> = markdown.text.lines().collect();
    assert_eq!(
        lines,
        ["• one", "• two", "    1. a", "    2. b", "3. loose", "4. list"]
    );
}
