//! Single worker, single writer. Use trusted state and absolute operation paths.
//! Each JSON line is [unix_seconds,"operation","path1","path2"] with paths
//! encoded as four hex digits per UTF-16 unit (unused second path is empty).
//! Recycle Bin restoration is unavailable. Delete remains a history barrier.
#![allow(dead_code)]

use std::{
    ffi::OsString,
    fs, io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use OpRecord::*;

#[derive(Debug)]
pub enum OpRecord {
    Copy { src: PathBuf, dst: PathBuf },
    Move { src: PathBuf, dst: PathBuf },
    Rename { from: PathBuf, to: PathBuf },
    NewFolder { path: PathBuf },
    Delete { path: PathBuf },
}
fn encode(p: &Path) -> String {
    p.as_os_str()
        .encode_wide()
        .map(|u| format!("{u:04x}"))
        .collect()
}
fn decode(s: &str) -> Option<PathBuf> {
    if !s.is_ascii() || s.len() % 4 != 0 {
        return None;
    }
    let units = (0..s.len())
        .step_by(4)
        .map(|i| u16::from_str_radix(&s[i..i + 4], 16).ok())
        .collect::<Option<Vec<_>>>()?;
    Some(OsString::from_wide(&units).into())
}
impl OpRecord {
    fn fields(&self) -> (&str, &Path, &Path) {
        match self {
            Copy { src, dst } => ("Copy", src, dst),
            Move { src, dst } => ("Move", src, dst),
            Rename { from, to } => ("Rename", from, to),
            NewFolder { path } => ("NewFolder", path, Path::new("")),
            Delete { path } => ("Delete", path, Path::new("")),
        }
    }
    fn description(&self) -> String {
        let (op, a, b) = self.fields();
        if b.as_os_str().is_empty() {
            format!("{op} {}", a.display())
        } else {
            format!("{op} {} -> {}", a.display(), b.display())
        }
    }
    fn parse(line: &str) -> Option<(u64, Self)> {
        let (ts, rest) = line
            .strip_prefix('[')?
            .strip_suffix("\"]")?
            .split_once(",\"")?;
        let mut parts = rest.split("\",\"");
        let op = parts.next()?;
        let src = decode(parts.next()?)?;
        let dst = decode(parts.next()?)?;
        if parts.next().is_some() || !src.is_absolute() {
            return None;
        }
        let record = match op {
            "Copy" if dst.is_absolute() => Copy { src, dst },
            "Move" if dst.is_absolute() => Move { src, dst },
            "Rename" if dst.is_absolute() => Rename { from: src, to: dst },
            "NewFolder" if dst.as_os_str().is_empty() => NewFolder { path: src },
            "Delete" if dst.as_os_str().is_empty() => Delete { path: src },
            _ => return None,
        };
        Some((ts.parse().ok()?, record))
    }
}

pub struct UndoJournal {
    file: PathBuf,
    records: Vec<(u64, OpRecord)>,
}
impl UndoJournal {
    pub fn new(state_dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(state_dir)?;
        let file = state_dir.join("undo.jsonl");
        let mut records = Vec::new();
        match fs::read_to_string(&file) {
            Ok(data) => {
                for line in data.lines() {
                    records.push(OpRecord::parse(line).ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidData, "Invalid undo journal")
                    })?);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
        Ok(Self { file, records })
    }
    fn save(&self) -> io::Result<()> {
        let mut data = String::new();
        for (ts, r) in &self.records {
            let (op, a, b) = r.fields();
            data.push_str(&format!(
                "[{ts},\"{op}\",\"{}\",\"{}\"]\n",
                encode(a),
                encode(b)
            ));
        }
        super::thumbs::replace(&self.file, data.as_bytes())
    }
    pub fn push(&mut self, record: OpRecord) -> io::Result<()> {
        let (_, a, b) = record.fields();
        if !a.is_absolute()
            || (!b.is_absolute() && matches!(record, Copy { .. } | Move { .. } | Rename { .. }))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Expected absolute operation paths",
            ));
        }
        self.records.push((
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            record,
        ));
        if let Err(e) = self.save() {
            self.records.pop();
            return Err(e);
        }
        Ok(())
    }
    pub fn can_undo(&self) -> bool {
        !matches!(self.records.last(), None | Some((_, Delete { .. })))
    }
    pub fn history(&self) -> Vec<String> {
        self.records
            .iter()
            .map(|(t, r)| format!("{t} {}", r.description()))
            .collect()
    }
    pub fn undo_last(&mut self) -> Result<String, String> {
        let (_, record) = self.records.last().ok_or("Nothing to undo")?;
        let description = record.description();
        match record {
            Delete { .. } => {
                return Err("cannot undo recycle: Recycle Bin restore is unavailable".into())
            }
            NewFolder { path } => fs::remove_dir(path)
                .map_err(|e| format!("Cannot remove folder (must be empty): {e}"))?,
            Copy { dst, .. } => {
                fs::remove_file(dst).map_err(|e| format!("Cannot remove copied file: {e}"))?
            }
            Move { src, dst } | Rename { from: src, to: dst } => {
                match fs::symlink_metadata(src) {
                    Ok(_) => return Err(format!("Destination already exists: {}", src.display())),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                    Err(e) => return Err(e.to_string()),
                }
                fs::rename(dst, src)
                    .map_err(|e| format!("Cannot restore {}: {e}", src.display()))?;
            }
        }
        self.records.pop();
        self.save()
            .map_err(|e| format!("Undo completed but journal update failed: {e}"))?;
        Ok(format!("Undid {description}"))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::thumbs::fixture;
    #[test]
    fn move_rename_reload_collision() {
        let d = fixture("move");
        let src = d.join("a,猫");
        let dst = d.join("b");
        for record in [
            Move {
                src: src.clone(),
                dst: dst.clone(),
            },
            Rename {
                from: src.clone(),
                to: dst.clone(),
            },
        ] {
            fs::write(&src, b"abc").unwrap();
            fs::rename(&src, &dst).unwrap();
            UndoJournal::new(&d).unwrap().push(record).unwrap();
            let mut j = UndoJournal::new(&d).unwrap();
            assert!(j.can_undo());
            fs::write(&src, b"collision").unwrap();
            assert!(j.undo_last().unwrap_err().contains("exists"));
            assert_eq!(fs::read(&src).unwrap(), b"collision");
            fs::remove_file(&src).unwrap();
            j.undo_last().unwrap();
            assert_eq!(fs::read(&src).unwrap(), b"abc");
            assert!(!dst.exists());
            assert!(!UndoJournal::new(&d).unwrap().can_undo());
        }
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn folder_copy_delete() {
        let d = fixture("folder");
        let path = d.join("sub");
        fs::create_dir(&path).unwrap();
        let mut j = UndoJournal::new(&d).unwrap();
        j.push(NewFolder { path: path.clone() }).unwrap();
        let dst = path.join("file");
        fs::write(&dst, b"x").unwrap();
        assert!(j.undo_last().unwrap_err().contains("empty"));
        assert!(dst.exists());
        j.push(Copy {
            src: d.join("original"),
            dst,
        })
        .unwrap();
        j.undo_last().unwrap();
        j.undo_last().unwrap();
        assert!(!path.exists());
        j.push(Delete { path }).unwrap();
        assert!(j.undo_last().unwrap_err().contains("cannot undo recycle"));
        assert_eq!(j.history().len(), 1);
        fs::remove_dir_all(d).unwrap();
    }
}
