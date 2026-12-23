mod common;

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use archive::*;
use common::*;
use zip::unstable::write::FileOptionsExt;
use zip::write::SimpleFileOptions;
use zip::{AesMode, ZipWriter};

struct Quiet;
impl ExtractionControl for Quiet {}

fn with_password(password: Option<&str>) -> ExtractionOptions {
    ExtractionOptions {
        password: password.map(|password| Password(password.into())),
        ..Default::default()
    }
}

/// One encrypted entry and one plain one, as real zips can mix them.
fn locked_zip(path: &Path, options: SimpleFileOptions) {
    let mut writer = ZipWriter::new(File::create(path).unwrap());
    writer.start_file("secret.txt", options).unwrap();
    writer.write_all(&b"hello ".repeat(500)).unwrap();
    let plain = SimpleFileOptions::default();
    writer.start_file("plain.txt", plain).unwrap();
    writer.write_all(b"open").unwrap();
    writer.finish().unwrap();
}

fn check_locked(archive: &Path, dest: &Path) {
    for path in [None, Some("wrong"), Some("Wrong2")] {
        let error = extract_archive(archive, dest, &with_password(path)).unwrap_err();
        match path {
            None => assert!(matches!(error, ArchiveError::Encrypted { .. }), "{error}"),
            Some(_) => assert!(
                matches!(error, ArchiveError::WrongPassword { .. }),
                "{error}"
            ),
        }
        assert!(fs::read_dir(dest).unwrap().next().is_none(), "left a file");
    }
    let report = extract_archive(archive, dest, &with_password(Some("opén sesame"))).unwrap();
    assert!(!report.entries.is_empty());
    assert_eq!(read(&dest.join("secret.txt")), b"hello ".repeat(500));
}

#[test]
fn zip_aes_and_old_cipher_open_with_the_password_only() {
    let f = fixture("aes.zip");
    let aes = SimpleFileOptions::default().with_aes_encryption(AesMode::Aes256, "opén sesame");
    locked_zip(&f.archive, aes);
    check_locked(&f.archive, &f.dest);
    assert_eq!(read(&f.dest.join("plain.txt")), b"open");

    let f = fixture("old.zip");
    let old = SimpleFileOptions::default()
        .with_deprecated_encryption("opén sesame".as_bytes())
        .unwrap();
    locked_zip(&f.archive, old);
    check_locked(&f.archive, &f.dest);
}

#[test]
fn sevenz_with_plain_or_hidden_names_opens_with_the_password_only() {
    use sevenz_rust2::encoder_options::AesEncoderOptions;
    use sevenz_rust2::{ArchiveEntry, ArchiveWriter, EncoderMethod};
    for hide_names in [false, true] {
        let f = fixture("locked.7z");
        let mut writer = ArchiveWriter::create(&f.archive).unwrap();
        writer.set_encrypt_header(hide_names);
        writer.set_content_methods(vec![
            AesEncoderOptions::new("opén sesame".into()).into(),
            EncoderMethod::LZMA2.into(),
        ]);
        let data = b"hello ".repeat(500);
        writer
            .push_archive_entry(ArchiveEntry::new_file("secret.txt"), Some(&data[..]))
            .unwrap();
        writer.finish().unwrap();
        check_locked(&f.archive, &f.dest);
    }
}

#[test]
fn a_password_never_reaches_debug_output() {
    assert!(!format!("{:?}", with_password(Some("sesame"))).contains("sesame"));
}

#[test]
fn a_created_zip_comes_back_the_same() {
    let f = fixture("new.zip");
    let folder = f.archive.with_file_name("Été photos");
    fs::create_dir_all(folder.join("empty")).unwrap();
    fs::create_dir_all(folder.join("deep/er")).unwrap();
    fs::write(folder.join("deep/er/ünï.txt"), "accents").unwrap();
    let big: Vec<u8> = (0..300_000u32).flat_map(|n| n.to_le_bytes()).collect();
    fs::write(folder.join("big.bin"), &big).unwrap();
    let loose = f.archive.with_file_name("loose.txt");
    fs::write(&loose, "").unwrap();

    let sources = [folder.clone(), loose];
    assert_eq!(
        create_zip(&f.archive, &sources, false, &mut Quiet).unwrap(),
        3
    );
    let listed = list_archive(&f.archive, &with_password(None)).unwrap();
    assert!(listed
        .iter()
        .any(|entry| entry.name == "Été photos/deep/er/ünï.txt"));
    // A password set for another archive does not get in the way.
    extract_archive(&f.archive, &f.dest, &with_password(Some("unused"))).unwrap();
    assert_eq!(read(&f.dest.join("Été photos/big.bin")), big);
    assert!(f.dest.join("Été photos/empty").is_dir());
    assert_eq!(read(&f.dest.join("loose.txt")), b"");

    let error = create_zip(&f.archive, &sources, false, &mut Quiet).unwrap_err();
    assert!(matches!(error, ArchiveError::AlreadyExists(_)));
    create_zip(&f.archive, &sources, true, &mut Quiet).unwrap();
}

#[test]
fn creating_skips_links_and_itself_and_cleans_up_when_stopped() {
    struct Stop;
    impl ExtractionControl for Stop {
        fn progress(&mut self, progress: ExtractionProgress<'_>) -> Result<(), ArchiveError> {
            if progress.phase == ExtractionPhase::Extracting {
                return Err(ArchiveError::Cancelled);
            }
            Ok(())
        }
    }
    let f = fixture("unused.zip");
    fs::write(f.dest.join("a.txt"), "a").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("/etc/passwd", f.dest.join("link")).unwrap();
    let output = f.dest.join("self.zip");
    let sources = [f.dest.clone()];
    let error = create_zip(&output, &sources, false, &mut Stop).unwrap_err();
    assert!(matches!(error, ArchiveError::Cancelled));
    assert!(!output.exists());
    for _ in 0..2 {
        assert_eq!(create_zip(&output, &sources, true, &mut Quiet).unwrap(), 1);
    }
    let names: Vec<_> = list_archive(&output, &with_password(None))
        .unwrap()
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert_eq!(names, ["dest/", "dest/a.txt"]);

    let twice = [f.dest.join("a.txt"), f.dest.join("a.txt")];
    let error = create_zip(&f.archive, &twice, false, &mut Quiet).unwrap_err();
    assert!(matches!(error, ArchiveError::DuplicateName(_)), "{error}");
    assert!(!f.archive.exists());
    let error = create_zip(&f.archive, &[], false, &mut Quiet).unwrap_err();
    assert!(matches!(error, ArchiveError::NothingToAdd));
}

#[test]
fn cli_asks_for_the_password_and_creates_zips() {
    let f = fixture("aes.zip");
    let aes = SimpleFileOptions::default().with_aes_encryption(AesMode::Aes256, "opén sesame");
    locked_zip(&f.archive, aes);
    let mut child = Command::new(env!("CARGO_BIN_EXE_archive"))
        .args([Path::new("extract"), &f.archive, &f.dest])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all("wrong\nopén sesame\n".as_bytes()).unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(read(&f.dest.join("plain.txt")), b"open");

    let made = f.archive.with_file_name("made.zip");
    let status = Command::new(env!("CARGO_BIN_EXE_archive"))
        .args([Path::new("create"), &made, &f.dest])
        .stdin(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(list_archive(&made, &with_password(None)).unwrap().len(), 3);
}

#[test]
fn errors_name_the_file_that_is_in_the_way() {
    let dir = tempfile::tempdir().unwrap();
    let note = dir.path().join("note.txt");
    fs::write(&note, "hi").unwrap();
    let zip = dir.path().join("x.zip");
    fs::write(dir.path().join("x.zip.part"), "left by a crash").unwrap();
    let error = create_zip(&zip, &[note], false, &mut Quiet).unwrap_err();
    assert!(error.to_string().contains("x.zip.part"), "{error}");
    let gone = dir.path().join("gone.txt");
    let error = create_zip(&zip, &[gone], false, &mut Quiet).unwrap_err();
    assert!(error.to_string().contains("gone.txt"), "{error}");
}

#[test]
fn files_keep_their_own_date() {
    use std::time::{Duration, UNIX_EPOCH};
    let dir = tempfile::tempdir().unwrap();
    let old = UNIX_EPOCH + Duration::from_secs(1_720_000_000);
    let source = dir.path().join("letter.txt");
    std::fs::write(&source, "dear").unwrap();
    let file = std::fs::File::options().write(true).open(&source).unwrap();
    file.set_modified(old).unwrap();
    drop(file);

    let zip = dir.path().join("letter.zip");
    create_zip(&zip, &[source], false, &mut Quiet).unwrap();
    let mut header = tar::Header::new_gnu();
    header.set_size(4);
    header.set_mtime(1_720_000_000);
    header.set_cksum();
    let tar = dir.path().join("letter.tar");
    let mut builder = tar::Builder::new(std::fs::File::create(&tar).unwrap());
    builder.append_data(&mut header, "letter.txt", &b"dear"[..]).unwrap();
    builder.finish().unwrap();

    for (archive, folder) in [(zip, "from-zip"), (tar, "from-tar")] {
        let folder = dir.path().join(folder);
        extract_archive(&archive, &folder, &ExtractionOptions::default()).unwrap();
        let modified = std::fs::metadata(folder.join("letter.txt")).unwrap().modified();
        assert_eq!(modified.unwrap(), old, "{}", folder.display());
    }
}
