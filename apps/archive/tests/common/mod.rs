//! Helpers for building archive fixtures, including hostile ones.
//!
//! Hostile zip entry names are produced by writing a valid zip with a
//! placeholder name and then patching the name bytes (which appear in both
//! the local header and the central directory) to the hostile name. This
//! guarantees the fixture is genuinely hostile even if the zip writer
//! validates names. Hostile tar names are written directly into the raw
//! header bytes because `tar::Header::set_path` refuses them.

#![allow(dead_code)]

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use flate2::write::GzEncoder;
use flate2::Compression;
use tar::{EntryType, Header};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub struct Fixture {
    pub _dir: tempfile::TempDir,
    pub archive: PathBuf,
    pub dest: PathBuf,
}

pub fn fixture(file_name: &str) -> Fixture {
    let dir = tempfile::tempdir().expect("tempdir");
    let archive = dir.path().join(file_name);
    let dest = dir.path().join("dest");
    std::fs::create_dir(&dest).expect("create dest");
    Fixture {
        _dir: dir,
        archive,
        dest,
    }
}

pub struct ZipSpec {
    pub name: String,
    pub data: Vec<u8>,
    pub mode: u32,
    pub method: CompressionMethod,
    pub is_dir: bool,
}

impl ZipSpec {
    pub fn file(name: &str, data: &[u8]) -> Self {
        ZipSpec {
            name: name.to_string(),
            data: data.to_vec(),
            mode: 0o100644,
            method: CompressionMethod::Deflated,
            is_dir: false,
        }
    }

    pub fn stored(name: &str, data: &[u8]) -> Self {
        ZipSpec {
            method: CompressionMethod::Stored,
            ..ZipSpec::file(name, data)
        }
    }

    pub fn dir(name: &str) -> Self {
        ZipSpec {
            name: name.to_string(),
            data: Vec::new(),
            mode: 0o040755,
            method: CompressionMethod::Stored,
            is_dir: true,
        }
    }
}

pub fn write_zip(path: &Path, specs: &[ZipSpec]) {
    let file = File::create(path).expect("create zip");
    let mut writer = ZipWriter::new(file);
    for spec in specs {
        let options = SimpleFileOptions::default()
            .compression_method(spec.method)
            .unix_permissions(spec.mode);
        if spec.is_dir {
            writer.add_directory(&spec.name, options).expect("add dir");
        } else {
            writer.start_file(&spec.name, options).expect("start file");
            writer.write_all(&spec.data).expect("write data");
        }
    }
    writer.finish().expect("finish zip");
}

/// Replaces every occurrence of `placeholder` in the zip bytes with
/// `hostile` (must be the same length) and writes the result to `path`.
pub fn write_zip_with_patched_name(path: &Path, specs: &[ZipSpec], placeholder: &str, hostile: &str) {
    assert_eq!(placeholder.len(), hostile.len());
    let tmp = path.with_extension("tmp");
    write_zip(&tmp, specs);
    let bytes = std::fs::read(&tmp).expect("read zip");
    std::fs::remove_file(&tmp).ok();
    let patched = replace_all(&bytes, placeholder.as_bytes(), hostile.as_bytes());
    assert_ne!(patched, bytes, "placeholder not found in zip");
    std::fs::write(path, patched).expect("write patched zip");
}

fn replace_all(haystack: &[u8], needle: &[u8], replacement: &[u8]) -> Vec<u8> {
    assert_eq!(needle.len(), replacement.len());
    let mut out = Vec::with_capacity(haystack.len());
    let mut i = 0;
    while i < haystack.len() {
        if i + needle.len() <= haystack.len() && &haystack[i..i + needle.len()] == needle {
            out.extend_from_slice(replacement);
            i += needle.len();
        } else {
            out.push(haystack[i]);
            i += 1;
        }
    }
    out
}

/// Patches the central directory entry for `entry_name` to carry a full Unix
/// mode (including file-type bits, e.g. S_IFLNK for a symlink). The zip
/// writer's `unix_permissions` masks those bits off, so hostile fixtures are
/// produced by patching the bytes directly.
pub fn patch_zip_entry_unix_mode(path: &Path, entry_name: &str, mode: u32) {
    let mut bytes = std::fs::read(path).expect("read zip");
    let mut i = 0;
    while i + 46 <= bytes.len() {
        if &bytes[i..i + 4] == b"PK\x01\x02" {
            let name_len = u16::from_le_bytes([bytes[i + 28], bytes[i + 29]]) as usize;
            let extra_len = u16::from_le_bytes([bytes[i + 30], bytes[i + 31]]) as usize;
            let comment_len = u16::from_le_bytes([bytes[i + 32], bytes[i + 33]]) as usize;
            let name_start = i + 46;
            if &bytes[name_start..name_start + name_len] == entry_name.as_bytes() {
                bytes[i + 5] = 3; // version-made-by host system: Unix
                let ext = (mode << 16).to_le_bytes();
                bytes[i + 38..i + 42].copy_from_slice(&ext);
                std::fs::write(path, &bytes).expect("write patched zip");
                return;
            }
            i = name_start + name_len + extra_len + comment_len;
        } else {
            i += 1;
        }
    }
    panic!("central directory entry {entry_name:?} not found");
}

pub enum TarKind {
    File,
    Dir,
    Symlink(String),
    Hardlink(String),
    Fifo,
}

pub struct TarSpec {
    pub name: String,
    pub data: Vec<u8>,
    pub kind: TarKind,
}

impl TarSpec {
    pub fn file(name: &str, data: &[u8]) -> Self {
        TarSpec {
            name: name.to_string(),
            data: data.to_vec(),
            kind: TarKind::File,
        }
    }

    pub fn dir(name: &str) -> Self {
        TarSpec {
            name: name.to_string(),
            data: Vec::new(),
            kind: TarKind::Dir,
        }
    }

    pub fn symlink(name: &str, target: &str) -> Self {
        TarSpec {
            name: name.to_string(),
            data: Vec::new(),
            kind: TarKind::Symlink(target.to_string()),
        }
    }
}

/// Builds a tar header with the name (and link target) written as raw bytes,
/// bypassing `set_path`'s validation so hostile names can be represented.
fn raw_header(spec: &TarSpec) -> Header {
    let (entry_type, size, link) = match &spec.kind {
        TarKind::File => (EntryType::Regular, spec.data.len() as u64, None),
        TarKind::Dir => (EntryType::Directory, 0, None),
        TarKind::Symlink(t) => (EntryType::Symlink, 0, Some(t.as_str())),
        TarKind::Hardlink(t) => (EntryType::Link, 0, Some(t.as_str())),
        TarKind::Fifo => (EntryType::Fifo, 0, None),
    };
    assert!(spec.name.len() <= 100, "name too long for raw header");
    let mut header = Header::new_gnu();
    {
        let bytes = header.as_mut_bytes();
        bytes[0..spec.name.len()].copy_from_slice(spec.name.as_bytes());
        if let Some(target) = link {
            assert!(target.len() <= 100);
            bytes[157..157 + target.len()].copy_from_slice(target.as_bytes());
        }
    }
    header.set_entry_type(entry_type);
    header.set_size(size);
    header.set_mode(0o644);
    header.set_uid(0);
    header.set_gid(0);
    header.set_mtime(0);
    header.set_cksum();
    header
}

pub fn tar_bytes(specs: &[TarSpec]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for spec in specs {
        let header = raw_header(spec);
        match &spec.kind {
            TarKind::File => {
                builder
                    .append(&header, spec.data.as_slice())
                    .expect("append file");
            }
            _ => {
                builder
                    .append(&header, std::io::empty())
                    .expect("append special");
            }
        }
    }
    builder.finish().expect("finish tar");
    builder.into_inner().expect("into inner")
}

pub fn write_tar(path: &Path, specs: &[TarSpec]) {
    std::fs::write(path, tar_bytes(specs)).expect("write tar");
}

pub fn write_tar_gz(path: &Path, specs: &[TarSpec]) {
    let file = File::create(path).expect("create tar.gz");
    let mut encoder = GzEncoder::new(file, Compression::default());
    encoder.write_all(&tar_bytes(specs)).expect("write tar.gz");
    encoder.finish().expect("finish tar.gz");
}

pub fn write_7z(path: &Path, entries: &[(&str, &[u8])]) {
    let mut writer = sevenz_rust::SevenZWriter::create(path).expect("create 7z");
    for (name, data) in entries {
        let mut entry = sevenz_rust::SevenZArchiveEntry::default();
        entry.name = name.to_string();
        entry.has_stream = true;
        writer
            .push_archive_entry(entry, Some(*data))
            .expect("push 7z entry");
    }
    writer.finish().expect("finish 7z");
}

pub fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).expect("read file")
}
