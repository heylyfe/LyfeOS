mod common;

use common::TestDir;
use flate2::write::GzEncoder;
use flate2::Compression;
use preview::{
    preview_bytes, ArchiveEntryKind, ArchiveFormat, Preview, PreviewError, PreviewKind,
    PreviewOptions,
};
use sevenz_rust2::{ArchiveEntry as SevenZArchiveEntry, ArchiveWriter as SevenZWriter};
use std::io::{Cursor, Write};
use std::time::Duration;
use zip::write::SimpleFileOptions;

fn zip_archive() -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .start_file("safe.txt", SimpleFileOptions::default())
        .unwrap();
    writer.write_all(b"safe").unwrap();
    writer
        .start_file("../escape.txt", SimpleFileOptions::default())
        .unwrap();
    writer.write_all(b"escape").unwrap();
    writer
        .add_directory("folder/", SimpleFileOptions::default())
        .unwrap();
    writer
        .start_file("link", SimpleFileOptions::default())
        .unwrap();
    writer.write_all(b"safe.txt").unwrap();
    let mut bytes = writer.finish().unwrap().into_inner();
    patch_zip_mode(&mut bytes, b"link", 0o120777);
    bytes
}

fn patch_zip_mode(bytes: &mut [u8], entry_name: &[u8], mode: u32) {
    let mut offset = 0;
    while offset + 46 <= bytes.len() {
        if bytes[offset..offset + 4] == [0x50, 0x4b, 0x01, 0x02] {
            let name_length =
                u16::from_le_bytes(bytes[offset + 28..offset + 30].try_into().unwrap()) as usize;
            let extra_length =
                u16::from_le_bytes(bytes[offset + 30..offset + 32].try_into().unwrap()) as usize;
            let comment_length =
                u16::from_le_bytes(bytes[offset + 32..offset + 34].try_into().unwrap()) as usize;
            let name_start = offset + 46;
            let name_end = name_start + name_length;
            if &bytes[name_start..name_end] == entry_name {
                bytes[offset + 5] = 3;
                bytes[offset + 40..offset + 42].copy_from_slice(&(mode as u16).to_le_bytes());
                return;
            }
            offset = name_end + extra_length + comment_length;
        } else {
            offset += 1;
        }
    }
    panic!("ZIP entry not found");
}

fn tar_archive() -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    append_tar_file(&mut builder, "safe.txt", b"safe", tar::EntryType::Regular);
    append_tar_file(
        &mut builder,
        "../escape.txt",
        b"escape",
        tar::EntryType::Regular,
    );
    append_tar_file(&mut builder, "link", b"safe.txt", tar::EntryType::Symlink);
    builder.into_inner().unwrap()
}

fn append_tar_file<W: Write>(
    builder: &mut tar::Builder<W>,
    name: &str,
    data: &[u8],
    entry_type: tar::EntryType,
) {
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(entry_type);
    header.set_mode(0o644);
    header.set_size(if entry_type.is_symlink() {
        0
    } else {
        data.len() as u64
    });
    set_raw_tar_name(&mut header, name);
    if entry_type.is_symlink() {
        header
            .set_link_name(String::from_utf8_lossy(data).as_ref())
            .unwrap();
    }
    header.set_cksum();
    let contents = if entry_type.is_symlink() { b"" } else { data };
    builder.append(&header, contents).unwrap();
}

fn set_raw_tar_name(header: &mut tar::Header, name: &str) {
    assert!(name.len() <= 100);
    let bytes = header.as_mut_bytes();
    bytes[..100].fill(0);
    bytes[..name.len()].copy_from_slice(name.as_bytes());
}

fn tar_gz_archive() -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&tar_archive()).unwrap();
    encoder.finish().unwrap()
}

fn seven_zip_archive() -> Vec<u8> {
    let mut writer = SevenZWriter::new(Cursor::new(Vec::new())).unwrap();
    writer.set_encrypt_header(false);
    for (name, data) in [
        ("safe.txt", &b"safe"[..]),
        ("../escape.txt", &b"escape"[..]),
    ] {
        let entry = SevenZArchiveEntry {
            name: name.to_string(),
            has_stream: true,
            ..Default::default()
        };
        writer.push_archive_entry(entry, Some(data)).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn archive(preview: Preview) -> preview::ArchivePreview {
    let Preview::Archive(archive) = preview else {
        panic!("wrong preview kind");
    };
    archive
}

#[test]
fn zip_lists_metadata_and_marks_unsafe_paths_and_links() {
    let preview =
        preview_bytes(PreviewKind::Zip, &zip_archive(), &PreviewOptions::default()).unwrap();
    let archive = archive(preview);
    assert_eq!(archive.format, ArchiveFormat::Zip);
    assert_eq!(archive.total_entries, Some(4));
    assert!(!archive.truncated);
    assert_eq!(archive.entries.len(), 4);
    assert_eq!(archive.entries[0].name, "safe.txt");
    assert_eq!(archive.entries[0].size, 4);
    assert_eq!(archive.entries[0].encrypted, Some(false));
    assert!(!archive.entries[0].unsafe_path);
    assert!(archive.entries[1].unsafe_path);
    assert_eq!(archive.entries[2].kind, ArchiveEntryKind::Directory);
    assert_eq!(archive.entries[3].kind, ArchiveEntryKind::Link);
}

#[test]
fn tar_and_tar_gz_list_without_extracting() {
    for (kind, expected, bytes) in [
        (PreviewKind::Tar, ArchiveFormat::Tar, tar_archive()),
        (PreviewKind::TarGz, ArchiveFormat::TarGz, tar_gz_archive()),
    ] {
        let preview = preview_bytes(kind, &bytes, &PreviewOptions::default()).unwrap();
        let archive = archive(preview);
        assert_eq!(archive.format, expected);
        assert_eq!(archive.total_entries, None);
        assert_eq!(archive.entries.len(), 3);
        assert_eq!(archive.entries[0].name, "safe.txt");
        assert!(archive.entries[1].unsafe_path);
        assert_eq!(archive.entries[2].kind, ArchiveEntryKind::Link);
    }
}

#[test]
fn seven_zip_lists_metadata_only() {
    let preview = preview_bytes(
        PreviewKind::SevenZip,
        &seven_zip_archive(),
        &PreviewOptions::default(),
    )
    .unwrap();
    let archive = archive(preview);
    assert_eq!(archive.format, ArchiveFormat::SevenZip);
    assert_eq!(archive.total_entries, Some(2));
    assert_eq!(archive.entries.len(), 2);
    assert_eq!(archive.entries[0].name, "safe.txt");
    assert_eq!(archive.entries[0].size, 4);
    assert_eq!(archive.entries[0].encrypted, None);
    assert!(archive.entries[1].unsafe_path);
}

#[test]
fn archive_entry_caps_are_enforced_for_every_format() {
    let options = PreviewOptions {
        max_archive_entries: 1,
        ..PreviewOptions::default()
    };
    for (kind, bytes, total) in [
        (PreviewKind::Zip, zip_archive(), Some(4)),
        (PreviewKind::Tar, tar_archive(), None),
        (PreviewKind::TarGz, tar_gz_archive(), None),
        (PreviewKind::SevenZip, seven_zip_archive(), Some(2)),
    ] {
        let preview = preview_bytes(kind, &bytes, &options).unwrap();
        let archive = archive(preview);
        assert_eq!(archive.entries.len(), 1);
        assert!(archive.truncated);
        assert_eq!(archive.total_entries, total);
    }
}

#[test]
fn archive_names_are_sanitized_and_bounded() {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .start_file("bad\u{1b}.txt", SimpleFileOptions::default())
        .unwrap();
    writer.write_all(b"x").unwrap();
    writer
        .start_file("abcdef.txt", SimpleFileOptions::default())
        .unwrap();
    writer.write_all(b"x").unwrap();
    let bytes = writer.finish().unwrap().into_inner();
    let options = PreviewOptions {
        max_archive_entry_name_bytes: 5,
        ..PreviewOptions::default()
    };
    let preview = preview_bytes(PreviewKind::Zip, &bytes, &options).unwrap();
    let archive = archive(preview);
    assert!(archive.entries.iter().all(|entry| entry.name.len() <= 5));
    assert!(archive.entries.iter().all(|entry| entry.name_truncated));
    assert!(!archive.entries[0].name.contains('\u{1b}'));
}

#[test]
fn absolute_drive_ads_and_backslash_traversal_are_flagged() {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for name in [
        "/absolute",
        "C:\\evil",
        "safe:ads",
        "safe\\..\\evil",
        "\\\\server\\share",
    ] {
        writer
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"x").unwrap();
    }
    let bytes = writer.finish().unwrap().into_inner();
    let preview = preview_bytes(PreviewKind::Zip, &bytes, &PreviewOptions::default()).unwrap();
    let archive = archive(preview);
    assert_eq!(archive.entries.len(), 5);
    assert!(archive.entries.iter().all(|entry| entry.unsafe_path));
}

#[test]
fn tar_gz_uncompressed_cap_stops_expanding_input() {
    let mut builder = tar::Builder::new(Vec::new());
    append_tar_file(
        &mut builder,
        "bomb.bin",
        &vec![0_u8; 16 * 1024],
        tar::EntryType::Regular,
    );
    let tar = builder.into_inner().unwrap();
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&tar).unwrap();
    let bytes = encoder.finish().unwrap();
    let options = PreviewOptions {
        max_archive_uncompressed_bytes: 1024,
        ..PreviewOptions::default()
    };
    assert!(bytes.len() < 1024);
    assert!(matches!(
        preview_bytes(PreviewKind::TarGz, &bytes, &options),
        Err(PreviewError::LimitExceeded("archive uncompressed byte cap"))
    ));
}

#[test]
fn zip_special_file_modes_are_not_reported_as_regular_files() {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .start_file("device", SimpleFileOptions::default())
        .unwrap();
    writer.write_all(b"x").unwrap();
    let mut bytes = writer.finish().unwrap().into_inner();
    patch_zip_mode(&mut bytes, b"device", 0o020666);
    let preview = preview_bytes(PreviewKind::Zip, &bytes, &PreviewOptions::default()).unwrap();
    let archive = archive(preview);
    assert_eq!(archive.entries[0].kind, ArchiveEntryKind::Other);
}

#[test]
fn archive_listing_never_creates_entry_paths() {
    let directory = TestDir::new();
    let marker = directory.path().join("created-by-preview");
    let name = marker.to_string_lossy().into_owned();
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .start_file(&name, SimpleFileOptions::default())
        .unwrap();
    writer.write_all(b"not executed").unwrap();
    let bytes = writer.finish().unwrap().into_inner();
    let preview = preview_bytes(PreviewKind::Zip, &bytes, &PreviewOptions::default()).unwrap();
    let archive = archive(preview);
    assert!(archive.entries[0].unsafe_path);
    assert!(!marker.exists());
}

#[test]
fn corrupt_archives_and_expired_deadlines_are_errors() {
    for kind in [
        PreviewKind::Zip,
        PreviewKind::Tar,
        PreviewKind::TarGz,
        PreviewKind::SevenZip,
    ] {
        assert!(preview_bytes(kind, b"not an archive", &PreviewOptions::default()).is_err());
    }
    let options = PreviewOptions {
        timeout: Duration::ZERO,
        ..PreviewOptions::default()
    };
    for (kind, bytes) in [
        (PreviewKind::Zip, zip_archive()),
        (PreviewKind::Tar, tar_archive()),
        (PreviewKind::TarGz, tar_gz_archive()),
        (PreviewKind::SevenZip, seven_zip_archive()),
    ] {
        assert!(matches!(
            preview_bytes(kind, &bytes, &options),
            Err(PreviewError::Timeout)
        ));
    }
}
