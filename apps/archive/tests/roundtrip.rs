//! Roundtrip, integrity, streaming, and format-detection tests.

mod common;

use archive::{
    detect_format, extract_archive, sha256_file, verify_archive_digest, ArchiveError,
    ArchiveFormat, ExtractionOptions,
};
use common::*;

#[test]
fn zip_roundtrip_with_nested_dirs_and_unicode() {
    let f = fixture("round.zip");
    write_zip(
        &f.archive,
        &[
            ZipSpec::dir("nested/"),
            ZipSpec::file("nested/deep/file.txt", b"hello world"),
            ZipSpec::stored("empty.bin", b""),
            ZipSpec::file("héllo-wörld.txt", "unicode ✓".as_bytes()),
        ],
    );
    assert_eq!(detect_format(&f.archive).unwrap(), ArchiveFormat::Zip);

    let report = extract_archive(&f.archive, &f.dest, &ExtractionOptions::default())
        .expect("extract zip");
    assert_eq!(read(&f.dest.join("nested/deep/file.txt")), b"hello world");
    assert_eq!(read(&f.dest.join("empty.bin")), b"");
    assert_eq!(
        read(&f.dest.join("héllo-wörld.txt")),
        "unicode ✓".as_bytes()
    );
    assert_eq!(report.entries.len(), 3);
    assert_eq!(
        report.archive_sha256,
        sha256_file(&f.archive).expect("archive digest")
    );
    // Per-entry digests match the extracted files.
    for entry in &report.entries {
        let on_disk = sha256_file(&f.dest.join(&entry.path)).expect("entry digest");
        assert_eq!(entry.sha256, on_disk, "digest mismatch for {:?}", entry.path);
    }
}

#[test]
fn tar_roundtrip() {
    let f = fixture("round.tar");
    write_tar(
        &f.archive,
        &[
            TarSpec::dir("nested"),
            TarSpec::file("nested/file.txt", b"tar content"),
            TarSpec::file("top.txt", b"top"),
        ],
    );
    assert_eq!(detect_format(&f.archive).unwrap(), ArchiveFormat::Tar);
    extract_archive(&f.archive, &f.dest, &ExtractionOptions::default()).expect("extract tar");
    assert_eq!(read(&f.dest.join("nested/file.txt")), b"tar content");
    assert_eq!(read(&f.dest.join("top.txt")), b"top");
}

#[test]
fn tar_gz_roundtrip() {
    let f = fixture("round.tar.gz");
    write_tar_gz(
        &f.archive,
        &[TarSpec::file("nested/file.txt", b"gzipped tar content")],
    );
    assert_eq!(detect_format(&f.archive).unwrap(), ArchiveFormat::TarGz);
    extract_archive(&f.archive, &f.dest, &ExtractionOptions::default()).expect("extract tar.gz");
    assert_eq!(
        read(&f.dest.join("nested/file.txt")),
        b"gzipped tar content"
    );
}

#[test]
fn sevenz_roundtrip() {
    let f = fixture("round.7z");
    write_7z(
        &f.archive,
        &[
            ("nested/file.txt", b"7z content".as_slice()),
            ("top.txt", b"top".as_slice()),
        ],
    );
    assert_eq!(detect_format(&f.archive).unwrap(), ArchiveFormat::SevenZ);
    extract_archive(&f.archive, &f.dest, &ExtractionOptions::default()).expect("extract 7z");
    assert_eq!(read(&f.dest.join("nested/file.txt")), b"7z content");
    assert_eq!(read(&f.dest.join("top.txt")), b"top");
}

#[test]
fn sha256_known_vector_and_verify() {
    let f = fixture("abc.bin");
    std::fs::write(&f.archive, b"abc").unwrap();
    // Well-known SHA-256 test vector for "abc".
    let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    assert_eq!(sha256_file(&f.archive).unwrap(), expected);
    verify_archive_digest(&f.archive, expected).expect("digest verifies");
    verify_archive_digest(&f.archive, &expected.to_uppercase()).expect("case-insensitive");

    let err = verify_archive_digest(
        &f.archive,
        "0000000000000000000000000000000000000000000000000000000000000000",
    )
    .unwrap_err();
    assert!(matches!(err, ArchiveError::DigestMismatch { .. }));
}

#[test]
fn large_entry_streams_correctly() {
    // 32 MiB pseudo-random payload (xorshift), stored uncompressed. Extraction
    // must stream it in chunks and produce the exact same bytes.
    let size = 32 << 20;
    let mut data = vec![0u8; size];
    let mut state = 0x1234_5678_9abc_def0u64;
    for chunk in data.chunks_mut(8) {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        chunk.copy_from_slice(&state.to_le_bytes());
    }
    let expected_digest = {
        use sha2::Digest;
        let mut h = sha2::Sha256::new();
        h.update(&data);
        h.finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };

    let f = fixture("large.zip");
    write_zip(&f.archive, &[ZipSpec::stored("large.bin", &data)]);
    let report = extract_archive(&f.archive, &f.dest, &ExtractionOptions::default())
        .expect("extract large entry");
    assert_eq!(report.total_bytes_written, size as u64);
    assert_eq!(report.entries[0].sha256, expected_digest);
    assert_eq!(sha256_file(&f.dest.join("large.bin")).unwrap(), expected_digest);
}

#[cfg(unix)]
#[test]
fn extracted_files_are_never_executable() {
    use std::os::unix::fs::PermissionsExt;

    let f = fixture("exec.zip");
    let mut spec = ZipSpec::file("script.sh", b"#!/bin/sh\necho hi\n");
    spec.mode = 0o100755; // archived as executable
    write_zip(&f.archive, &[spec]);
    extract_archive(&f.archive, &f.dest, &ExtractionOptions::default()).expect("extract");

    let mode = std::fs::metadata(f.dest.join("script.sh"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o111, 0, "extracted file must not keep exec bits");
}

#[test]
fn detect_format_rejects_unknown() {
    let f = fixture("unknown.bin");
    std::fs::write(&f.archive, b"\x00\x01\x02\x03").unwrap();
    assert!(matches!(
        detect_format(&f.archive).unwrap_err(),
        ArchiveError::UnknownFormat(_)
    ));
}

#[test]
fn one_gzipped_file_opens_and_the_dot_folder_of_a_tar_is_fine() {
    use std::io::Write;
    let f = fixture("notes.txt.gz");
    let gzip = |bytes: &[u8]| {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), Default::default());
        encoder.write_all(bytes).unwrap();
        encoder.finish().unwrap()
    };
    // Two gzip members in a row are one file, as `cat a.gz b.gz` makes.
    let packed = [gzip(b"first, "), gzip(b"second")].concat();
    std::fs::write(&f.archive, packed).unwrap();
    assert_eq!(detect_format(&f.archive).unwrap(), ArchiveFormat::Gz);
    let listed = archive::list_archive(&f.archive, &ExtractionOptions::default()).unwrap();
    assert_eq!(listed[0].name, "notes.txt");
    extract_archive(&f.archive, &f.dest, &ExtractionOptions::default()).expect("extract gz");
    assert_eq!(read(&f.dest.join("notes.txt")), b"first, second");

    let f = fixture("dot.tar.gz");
    write_tar_gz(
        &f.archive,
        &[TarSpec::dir("./"), TarSpec::file("./file.txt", b"in the dot")],
    );
    extract_archive(&f.archive, &f.dest, &ExtractionOptions::default()).expect("extract dot tar");
    assert_eq!(read(&f.dest.join("file.txt")), b"in the dot");
}
