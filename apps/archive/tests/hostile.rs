//! Hostile-archive tests: zip-slip, absolute paths, symlinks, zip bombs,
//! corrupt archives, overwrite behaviour, and destination validation.

mod common;

use std::path::Path;

use archive::{
    extract_archive, ArchiveError, ExtractionLimits, ExtractionOptions, OverwriteBehavior,
    SkipReason, SymlinkPolicy,
};
use common::*;

fn default_options() -> ExtractionOptions {
    ExtractionOptions::default()
}

fn assert_nothing_extracted(dest: &Path) {
    let count = std::fs::read_dir(dest).expect("read dest").count();
    assert_eq!(count, 0, "nothing may be extracted from a hostile archive");
}

#[test]
fn zip_slip_rejected_before_any_write() {
    let f = fixture("slip.zip");
    // The hostile entry comes second: validation of the whole archive must
    // happen before the first file is written.
    write_zip_with_patched_name(
        &f.archive,
        &[
            ZipSpec::file("ok.txt", b"fine"),
            ZipSpec::file("AAAAAAAAAAA", b"evil"),
        ],
        "AAAAAAAAAAA",
        "../evil.txt",
    );
    let err = extract_archive(&f.archive, &f.dest, &default_options()).unwrap_err();
    assert!(
        matches!(err, ArchiveError::InvalidEntryPath { .. }),
        "unexpected error: {err}"
    );
    assert_nothing_extracted(&f.dest);
    assert!(!f.dest.parent().unwrap().join("evil.txt").exists());
}

#[test]
fn zip_absolute_paths_rejected() {
    for (placeholder, hostile) in [
        ("BBBBBBBBBBBBB", "/tmp/evil.txt"),
        ("CCCCCCCCCCC", "C:\\evil.txt"),
        ("DDDDDDDDDDDDDDDDDDD", "\\\\server\\share\\evil"),
    ] {
        let f = fixture("abs.zip");
        write_zip_with_patched_name(
            &f.archive,
            &[ZipSpec::file(placeholder, b"evil")],
            placeholder,
            hostile,
        );
        let err = extract_archive(&f.archive, &f.dest, &default_options()).unwrap_err();
        assert!(
            matches!(err, ArchiveError::InvalidEntryPath { .. }),
            "expected rejection of {hostile:?}, got: {err}"
        );
        assert_nothing_extracted(&f.dest);
    }
}

#[test]
fn zip_alternate_data_stream_name_rejected() {
    let f = fixture("ads.zip");
    write_zip_with_patched_name(
        &f.archive,
        &[ZipSpec::file("EEEEEEEEEEEEEEE", b"evil")],
        "EEEEEEEEEEEEEEE",
        "file.txt:stream",
    );
    let err = extract_archive(&f.archive, &f.dest, &default_options()).unwrap_err();
    assert!(matches!(err, ArchiveError::InvalidEntryPath { .. }));
    assert_nothing_extracted(&f.dest);
}

#[test]
fn tar_slip_and_absolute_rejected() {
    for hostile in ["../evil.txt", "a/../../evil.txt", "/etc/evil.txt", "\\evil.txt"] {
        let f = fixture("slip.tar");
        write_tar(
            &f.archive,
            &[
                TarSpec::file("ok.txt", b"fine"),
                TarSpec::file(hostile, b"evil"),
            ],
        );
        let err = extract_archive(&f.archive, &f.dest, &default_options()).unwrap_err();
        assert!(
            matches!(err, ArchiveError::InvalidEntryPath { .. }),
            "expected rejection of {hostile:?}, got: {err}"
        );
        assert_nothing_extracted(&f.dest);
    }
}

#[test]
fn tar_gz_slip_rejected() {
    let f = fixture("slip.tar.gz");
    write_tar_gz(&f.archive, &[TarSpec::file("../evil.txt", b"evil")]);
    let err = extract_archive(&f.archive, &f.dest, &default_options()).unwrap_err();
    assert!(matches!(err, ArchiveError::InvalidEntryPath { .. }));
    assert_nothing_extracted(&f.dest);
}

#[test]
fn sevenz_slip_and_absolute_rejected() {
    for hostile in ["../evil.txt", "/etc/evil.txt"] {
        let f = fixture("slip.7z");
        write_7z(&f.archive, &[("ok.txt", b"fine"), (hostile, b"evil")]);
        let err = extract_archive(&f.archive, &f.dest, &default_options()).unwrap_err();
        assert!(
            matches!(err, ArchiveError::InvalidEntryPath { .. }),
            "expected rejection of {hostile:?}, got: {err}"
        );
        assert_nothing_extracted(&f.dest);
    }
}

#[test]
fn tar_symlink_skipped_by_default() {
    let f = fixture("link.tar");
    write_tar(
        &f.archive,
        &[
            TarSpec::file("ok.txt", b"fine"),
            TarSpec::symlink("link", "../../etc/passwd"),
        ],
    );
    let report = extract_archive(&f.archive, &f.dest, &default_options()).expect("extract");
    assert_eq!(read(&f.dest.join("ok.txt")), b"fine");
    assert!(
        report
            .skipped
            .iter()
            .any(|s| s.name == "link" && s.reason == SkipReason::Link),
        "symlink must be reported as skipped: {:?}",
        report.skipped
    );
    // No link may be created on disk.
    assert!(std::fs::symlink_metadata(f.dest.join("link")).is_err());
}

#[test]
fn tar_symlink_error_policy_aborts_before_writes() {
    let f = fixture("link.tar");
    write_tar(
        &f.archive,
        &[
            TarSpec::file("ok.txt", b"fine"),
            TarSpec::symlink("link", "../../etc/passwd"),
        ],
    );
    let options = ExtractionOptions {
        symlinks: SymlinkPolicy::Error,
        ..Default::default()
    };
    let err = extract_archive(&f.archive, &f.dest, &options).unwrap_err();
    assert!(matches!(err, ArchiveError::SymlinkEntry { .. }));
    assert_nothing_extracted(&f.dest);
}

#[test]
fn tar_hardlink_and_special_files_skipped() {
    let f = fixture("special.tar");
    write_tar(
        &f.archive,
        &[
            TarSpec::file("ok.txt", b"fine"),
            TarSpec {
                name: "hard".to_string(),
                data: Vec::new(),
                kind: TarKind::Hardlink("ok.txt".to_string()),
            },
            TarSpec {
                name: "pipe".to_string(),
                data: Vec::new(),
                kind: TarKind::Fifo,
            },
        ],
    );
    let report = extract_archive(&f.archive, &f.dest, &default_options()).expect("extract");
    assert_eq!(read(&f.dest.join("ok.txt")), b"fine");
    assert!(report
        .skipped
        .iter()
        .any(|s| s.name == "hard" && s.reason == SkipReason::Link));
    assert!(report
        .skipped
        .iter()
        .any(|s| s.name == "pipe" && s.reason == SkipReason::SpecialFile));
    assert!(std::fs::symlink_metadata(f.dest.join("hard")).is_err());
    assert!(std::fs::symlink_metadata(f.dest.join("pipe")).is_err());
}

#[test]
fn zip_symlink_entry_skipped_or_rejected() {
    let f = fixture("link.zip");
    write_zip(
        &f.archive,
        &[
            ZipSpec::file("ok.txt", b"fine"),
            ZipSpec::stored("link", b"../../etc/passwd"),
        ],
    );
    // Mark the entry as a symlink (S_IFLNK) in the central directory.
    patch_zip_entry_unix_mode(&f.archive, "link", 0o120777);
    let report = extract_archive(&f.archive, &f.dest, &default_options()).expect("extract");
    assert!(report
        .skipped
        .iter()
        .any(|s| s.name == "link" && s.reason == SkipReason::Link));
    assert!(std::fs::symlink_metadata(f.dest.join("link")).is_err());

    let f2 = fixture("link2.zip");
    write_zip(&f2.archive, &[ZipSpec::stored("link", b"../../etc/passwd")]);
    patch_zip_entry_unix_mode(&f2.archive, "link", 0o120777);
    let options = ExtractionOptions {
        symlinks: SymlinkPolicy::Error,
        ..Default::default()
    };
    let err = extract_archive(&f2.archive, &f2.dest, &options).unwrap_err();
    assert!(matches!(err, ArchiveError::SymlinkEntry { .. }));
}

#[cfg(unix)]
#[test]
fn preexisting_symlink_in_destination_blocks_escape() {
    use std::os::unix::fs::symlink;

    let f = fixture("escape.zip");
    let outside = f.dest.parent().unwrap().join("outside");
    std::fs::create_dir(&outside).unwrap();
    // Attacker pre-places a symlink inside the destination pointing outside.
    symlink(&outside, f.dest.join("sub")).unwrap();
    write_zip(&f.archive, &[ZipSpec::file("sub/evil.txt", b"evil")]);

    let err = extract_archive(&f.archive, &f.dest, &default_options()).unwrap_err();
    assert!(
        matches!(err, ArchiveError::EscapesDestination { .. }),
        "unexpected error: {err}"
    );
    assert!(!outside.join("evil.txt").exists());
}

#[cfg(unix)]
#[test]
fn destination_symlink_refused() {
    use std::os::unix::fs::symlink;

    let f = fixture("dest.tar");
    write_tar(&f.archive, &[TarSpec::file("ok.txt", b"fine")]);
    let real = f.dest.parent().unwrap().join("real");
    std::fs::create_dir(&real).unwrap();
    let link = f.dest.parent().unwrap().join("linkdest");
    symlink(&real, &link).unwrap();

    let err = extract_archive(&f.archive, &link, &default_options()).unwrap_err();
    assert!(matches!(err, ArchiveError::DestinationSymlink(_)));
    assert_eq!(std::fs::read_dir(&real).unwrap().count(), 0);
}

#[test]
fn destination_must_be_directory() {
    let f = fixture("dest.tar");
    write_tar(&f.archive, &[TarSpec::file("ok.txt", b"fine")]);
    let file_dest = f.dest.parent().unwrap().join("afile");
    std::fs::write(&file_dest, b"x").unwrap();
    let err = extract_archive(&f.archive, &file_dest, &default_options()).unwrap_err();
    assert!(matches!(err, ArchiveError::DestinationNotDirectory(_)));
}

fn bomb_zip(path: &Path, size: usize) {
    // Highly compressible payload: ~8 MiB of zeros deflates to a few KiB.
    write_zip(path, &[ZipSpec::file("bomb.bin", &vec![0u8; size])]);
}

#[test]
fn zip_bomb_hit_streaming_size_cap() {
    let f = fixture("bomb.zip");
    bomb_zip(&f.archive, 8 << 20);
    let options = ExtractionOptions {
        limits: ExtractionLimits {
            max_entry_size_bytes: 1 << 20,
            max_total_size_bytes: 1 << 20,
            // Disable the ratio cap so the streaming cap is what fires.
            max_compression_ratio: u64::MAX,
            ..Default::default()
        },
        ..Default::default()
    };
    let err = extract_archive(&f.archive, &f.dest, &options).unwrap_err();
    assert!(
        matches!(err, ArchiveError::LimitExceeded { limit: "max_entry_size_bytes" | "max_total_size_bytes", .. }),
        "unexpected error: {err}"
    );
    // The partially written bomb file must be cleaned up.
    assert_nothing_extracted(&f.dest);
}

#[test]
fn zip_bomb_hit_declared_ratio_cap_before_writes() {
    let f = fixture("bomb.zip");
    bomb_zip(&f.archive, 8 << 20);
    let options = ExtractionOptions {
        limits: ExtractionLimits {
            max_entry_size_bytes: 1 << 40,
            max_total_size_bytes: 1 << 40,
            max_compression_ratio: 100,
            ..Default::default()
        },
        ..Default::default()
    };
    let err = extract_archive(&f.archive, &f.dest, &options).unwrap_err();
    assert!(
        matches!(err, ArchiveError::LimitExceeded { limit: "max_compression_ratio", .. }),
        "unexpected error: {err}"
    );
    assert_nothing_extracted(&f.dest);
}

#[test]
fn tar_gz_bomb_hit_streaming_total_cap() {
    // tar.gz has no declared sizes, so only the streaming caps apply.
    let f = fixture("bomb.tar.gz");
    write_tar_gz(&f.archive, &[TarSpec::file("bomb.bin", &vec![0u8; 8 << 20])]);
    let options = ExtractionOptions {
        limits: ExtractionLimits {
            max_entry_size_bytes: 1 << 40,
            max_total_size_bytes: 1 << 20,
            max_compression_ratio: u64::MAX,
            ..Default::default()
        },
        ..Default::default()
    };
    let err = extract_archive(&f.archive, &f.dest, &options).unwrap_err();
    assert!(
        matches!(err, ArchiveError::LimitExceeded { limit: "max_total_size_bytes", .. }),
        "unexpected error: {err}"
    );
    assert_nothing_extracted(&f.dest);
}

#[test]
fn max_entries_cap_enforced() {
    let f = fixture("many.zip");
    let specs: Vec<ZipSpec> = (0..5)
        .map(|i| ZipSpec::file(&format!("f{i}.txt"), b"x"))
        .collect();
    write_zip(&f.archive, &specs);
    let options = ExtractionOptions {
        limits: ExtractionLimits {
            max_entries: 3,
            ..Default::default()
        },
        ..Default::default()
    };
    let err = extract_archive(&f.archive, &f.dest, &options).unwrap_err();
    assert!(matches!(err, ArchiveError::TooManyEntries { max: 3, .. }));
    assert_nothing_extracted(&f.dest);
}

#[test]
fn corrupt_archives_return_errors_not_panics() {
    // Garbage bytes: unknown format.
    let f = fixture("garbage.bin");
    std::fs::write(&f.archive, b"this is not an archive at all").unwrap();
    assert!(matches!(
        extract_archive(&f.archive, &f.dest, &default_options()).unwrap_err(),
        ArchiveError::UnknownFormat(_)
    ));

    // Truncated zip.
    let f = fixture("truncated.zip");
    write_zip(&f.archive, &[ZipSpec::file("a.txt", b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")]);
    let bytes = std::fs::read(&f.archive).unwrap();
    std::fs::write(&f.archive, &bytes[..bytes.len() / 2]).unwrap();
    assert!(extract_archive(&f.archive, &f.dest, &default_options()).is_err());
    assert_nothing_extracted(&f.dest);

    // Gzip stream that does not contain a tar.
    let f = fixture("notatar.tar.gz");
    {
        use flate2::write::GzEncoder;
        use flate2::Compression;
        use std::io::Write;
        let file = std::fs::File::create(&f.archive).unwrap();
        let mut enc = GzEncoder::new(file, Compression::default());
        enc.write_all(b"definitely not a tar file").unwrap();
        enc.finish().unwrap();
    }
    assert!(extract_archive(&f.archive, &f.dest, &default_options()).is_err());
    assert_nothing_extracted(&f.dest);

    // Tar with a bad header checksum.
    let f = fixture("badcksum.tar");
    let mut bytes = tar_bytes(&[TarSpec::file("a.txt", b"data")]);
    bytes[0] = b'X'; // corrupt the name, checksum now wrong
    std::fs::write(&f.archive, &bytes).unwrap();
    assert!(extract_archive(&f.archive, &f.dest, &default_options()).is_err());
    assert_nothing_extracted(&f.dest);

    // Truncated 7z.
    let f = fixture("truncated.7z");
    write_7z(&f.archive, &[("a.txt", b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")]);
    let bytes = std::fs::read(&f.archive).unwrap();
    std::fs::write(&f.archive, &bytes[..bytes.len() / 2]).unwrap();
    assert!(extract_archive(&f.archive, &f.dest, &default_options()).is_err());
    assert_nothing_extracted(&f.dest);
}

#[test]
fn zip_crc_corruption_detected() {
    let f = fixture("crc.zip");
    let marker = b"UNIQUE-MARKER-0123456789abcdef";
    let mut data = marker.to_vec();
    data.extend_from_slice(&[0x41u8; 1000]);
    write_zip(&f.archive, &[ZipSpec::stored("data.bin", &data)]);

    // Flip one byte inside the stored payload; the central directory CRC no
    // longer matches and extraction must fail with a checksum error.
    let mut bytes = std::fs::read(&f.archive).unwrap();
    let pos = bytes
        .windows(marker.len())
        .position(|w| w == marker)
        .expect("marker in zip");
    bytes[pos + marker.len() + 10] ^= 0xFF;
    std::fs::write(&f.archive, &bytes).unwrap();

    let err = extract_archive(&f.archive, &f.dest, &default_options()).unwrap_err();
    assert!(
        matches!(err, ArchiveError::ChecksumMismatch { .. } | ArchiveError::CorruptArchive { .. }),
        "unexpected error: {err}"
    );
    // The corrupt file must not remain on disk.
    assert!(!f.dest.join("data.bin").exists());
}

#[test]
fn overwrite_error_is_default_and_preserves_existing() {
    let f = fixture("overwrite.zip");
    write_zip(&f.archive, &[ZipSpec::file("a.txt", b"new")]);
    std::fs::write(f.dest.join("a.txt"), b"original").unwrap();

    let err = extract_archive(&f.archive, &f.dest, &default_options()).unwrap_err();
    assert!(matches!(err, ArchiveError::AlreadyExists(_)));
    assert_eq!(read(&f.dest.join("a.txt")), b"original");
}

#[test]
fn overwrite_skip_keeps_existing_and_reports() {
    let f = fixture("overwrite.zip");
    write_zip(&f.archive, &[ZipSpec::file("a.txt", b"new")]);
    std::fs::write(f.dest.join("a.txt"), b"original").unwrap();

    let options = ExtractionOptions {
        overwrite: OverwriteBehavior::Skip,
        ..Default::default()
    };
    let report = extract_archive(&f.archive, &f.dest, &options).expect("extract");
    assert_eq!(read(&f.dest.join("a.txt")), b"original");
    assert!(report
        .skipped
        .iter()
        .any(|s| s.name == "a.txt" && s.reason == SkipReason::AlreadyExists));
}

#[test]
fn overwrite_replace_requires_confirmation_and_preserves_existing() {
    let f = fixture("overwrite.zip");
    write_zip(&f.archive, &[ZipSpec::file("a.txt", b"new")]);
    std::fs::write(f.dest.join("a.txt"), b"original").unwrap();

    let options = ExtractionOptions {
        overwrite: OverwriteBehavior::Replace,
        ..Default::default()
    };
    let err = extract_archive(&f.archive, &f.dest, &options).unwrap_err();
    assert!(matches!(
        err,
        ArchiveError::OverwriteConfirmationRequired(_)
    ));
    assert_eq!(read(&f.dest.join("a.txt")), b"original");
}

#[cfg(unix)]
#[test]
fn overwrite_replace_still_refuses_symlinks() {
    use std::os::unix::fs::symlink;

    let f = fixture("overwrite.zip");
    write_zip(&f.archive, &[ZipSpec::file("a.txt", b"new")]);
    let target = f.dest.parent().unwrap().join("target.txt");
    std::fs::write(&target, b"original").unwrap();
    symlink(&target, f.dest.join("a.txt")).unwrap();

    let options = ExtractionOptions {
        overwrite: OverwriteBehavior::Replace,
        ..Default::default()
    };
    let err = extract_archive(&f.archive, &f.dest, &options).unwrap_err();
    assert!(matches!(err, ArchiveError::UnsafeOverwrite(_)));
    assert_eq!(read(&target), b"original");
}
