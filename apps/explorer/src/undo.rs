//! Single worker, single writer. Use trusted state and absolute operation paths.
//! Journal lines are [unix_seconds,"operation","path1","path2",size,mtime] with
//! paths encoded as four hex digits per UTF-16 unit (unused second path is
//! empty; size/mtime empty when no identity was recorded). Version-1 lines
//! without identity still parse but destructive undo refuses them.
//! Recycle Bin restoration is unavailable. Delete remains a history barrier.
//! Undo validates the destination identity before any destructive step:
//! records that have become permanently unusable (modified/replaced target,
//! missing parent, cross-volume restore) are discarded with an explanation
//! instead of blocking older history; transient I/O errors keep the record.
#![allow(dead_code)]

use std::{
    ffi::OsString,
    fs, io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use OpRecord::*;

/// (size, modified-unix-nanos) of the destination when the operation
/// completed; None for version-1 records. Full precision is required: with
/// seconds granularity a same-size replacement written within one second
/// would pass validation and be destroyed by undo. Identities recorded by
/// older versions (seconds) simply fail validation and are discarded safely.
pub type Identity = Option<(u64, i64)>;

#[derive(Debug)]
pub enum OpRecord {
    Copy { src: PathBuf, dst: PathBuf, identity: Identity },
    Move { src: PathBuf, dst: PathBuf, identity: Identity },
    Rename { from: PathBuf, to: PathBuf, identity: Identity },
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
/// Current (size, mtime) identity of a path, for validation and recording.
pub fn identity_of(p: &Path) -> Identity {
    let m = fs::symlink_metadata(p).ok()?;
    let nanos = m
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos() as i64;
    Some((m.len(), nanos))
}
impl OpRecord {
    fn fields(&self) -> (&str, &Path, &Path) {
        match self {
            Copy { src, dst, .. } => ("Copy", src, dst),
            Move { src, dst, .. } => ("Move", src, dst),
            Rename { from, to, .. } => ("Rename", from, to),
            NewFolder { path } => ("NewFolder", path, Path::new("")),
            Delete { path } => ("Delete", path, Path::new("")),
        }
    }
    fn identity(&self) -> Identity {
        match self {
            Copy { identity, .. } | Move { identity, .. } | Rename { identity, .. } => *identity,
            _ => None,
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
        // Optional version-2 identity fields.
        let size_s = parts.next();
        let mtime_s = parts.next();
        if parts.next().is_some() || !src.is_absolute() {
            return None;
        }
        let identity = match (size_s, mtime_s) {
            (None, None) => None,
            (Some(""), Some("")) => None,
            (Some(s), Some(m)) => Some((s.parse().ok()?, m.parse().ok()?)),
            _ => return None,
        };
        // Version-2 lines carry quoted identity fields; version-1 lines have
        // only the three operation fields.
        let record = match op {
            "Copy" if dst.is_absolute() => Copy { src, dst, identity },
            "Move" if dst.is_absolute() => Move { src, dst, identity },
            "Rename" if dst.is_absolute() => Rename { from: src, to: dst, identity },
            "NewFolder" if dst.as_os_str().is_empty() && identity.is_none() => NewFolder { path: src },
            "Delete" if dst.as_os_str().is_empty() && identity.is_none() => Delete { path: src },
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
            let (size, mtime) = match r.identity() {
                Some((s, m)) => (s.to_string(), m.to_string()),
                None => (String::new(), String::new()),
            };
            data.push_str(&format!(
                "[{ts},\"{op}\",\"{}\",\"{}\",\"{size}\",\"{mtime}\"]\n",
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
    /// Drops the last record (permanently unusable) and persists.
    fn discard_last(&mut self, why: String) -> Result<String, String> {
        self.records.pop();
        self.save()
            .map_err(|e| format!("{why}; journal update also failed: {e}"))?;
        Err(format!("{why}; record discarded"))
    }
    pub fn undo_last(&mut self) -> Result<String, String> {
        let (_, record) = self.records.last().ok_or("Nothing to undo")?;
        let description = record.description();
        let identity = record.identity();
        match record {
            Delete { .. } => {
                return Err("cannot undo recycle: Recycle Bin restore is unavailable".into())
            }
            NewFolder { path } => match fs::remove_dir(path) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    self.records.pop();
                    self.save().map_err(|e| e.to_string())?;
                    return Ok(format!("Undid {description} (folder already gone)"));
                }
                Err(e) => return Err(format!("Cannot remove folder (must be empty): {e}")),
            },
            Copy { dst, .. } => {
                match fs::symlink_metadata(dst) {
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        self.records.pop();
                        self.save().map_err(|e| e.to_string())?;
                        return Ok(format!("Undid {description} (copy already gone)"));
                    }
                    Err(e) => return Err(format!("Cannot inspect {}: {e}", dst.display())),
                    Ok(_) => {}
                }
                match identity {
                    None => {
                        return self.discard_last(format!(
                            "No identity recorded for {}",
                            dst.display()
                        ))
                    }
                    Some(want) => {
                        if identity_of(dst) != Some(want) {
                            return self.discard_last(format!(
                                "{} was modified or replaced after the copy",
                                dst.display()
                            ));
                        }
                    }
                }
                fs::remove_file(dst).map_err(|e| format!("Cannot remove copied file: {e}"))?;
            }
            Move { src, dst, .. } | Rename { from: src, to: dst, .. } => {
                match fs::symlink_metadata(src) {
                    Ok(_) => {
                        return Err(format!("Destination already exists: {}", src.display()))
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                    Err(e) => return Err(e.to_string()),
                }
                if !src.parent().map(|p| p.is_dir()).unwrap_or(false) {
                    return self.discard_last(format!(
                        "Original folder of {} no longer exists",
                        src.display()
                    ));
                }
                match fs::symlink_metadata(dst) {
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        return self.discard_last(format!(
                            "{} is no longer at the destination",
                            dst.display()
                        ))
                    }
                    Err(e) => return Err(format!("Cannot inspect {}: {e}", dst.display())),
                    Ok(_) => {}
                }
                match identity {
                    None => {
                        return self.discard_last(format!(
                            "No identity recorded for {}",
                            dst.display()
                        ))
                    }
                    Some(want) => {
                        if identity_of(dst) != Some(want) {
                            return self.discard_last(format!(
                                "{} was modified or replaced after the operation",
                                dst.display()
                            ));
                        }
                    }
                }
                match fs::rename(dst, src) {
                    Ok(()) => {}
                    Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
                        return self.discard_last(
                            "Cross-volume undo is unsupported".to_string(),
                        )
                    }
                    Err(e) => return Err(format!("Cannot restore {}: {e}", src.display())),
                }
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
    fn ident(p: &Path) -> Identity {
        identity_of(p)
    }
    #[test]
    fn move_rename_reload_collision() {
        let d = fixture("move");
        let src = d.join("a,猫");
        let dst = d.join("b");
        for make in [
            (|s: PathBuf, t: PathBuf, i: Identity| Move { src: s, dst: t, identity: i })
                as fn(PathBuf, PathBuf, Identity) -> OpRecord,
            |s, t, i| Rename { from: s, to: t, identity: i },
        ] {
            fs::write(&src, b"abc").unwrap();
            fs::rename(&src, &dst).unwrap();
            let record = make(src.clone(), dst.clone(), ident(&dst));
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
            dst: dst.clone(),
            identity: ident(&dst),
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
    #[test]
    fn modified_target_is_never_deleted() {
        let d = fixture("identity");
        let src = d.join("src");
        let dst = d.join("dst");
        fs::write(&src, b"original").unwrap();
        fs::write(&dst, b"original").unwrap();
        let mut j = UndoJournal::new(&d).unwrap();
        j.push(Copy {
            src: src.clone(),
            dst: dst.clone(),
            identity: ident(&dst),
        })
        .unwrap();
        // The user replaces the copied file after the operation.
        fs::write(&dst, b"REPLACED-BY-USER").unwrap();
        let err = j.undo_last().unwrap_err();
        assert!(err.contains("modified or replaced"), "{err}");
        assert!(err.contains("discarded"), "{err}");
        // The replacement survives and the unusable record no longer blocks.
        assert_eq!(fs::read(&dst).unwrap(), b"REPLACED-BY-USER");
        assert!(!j.can_undo());
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn missing_parent_and_v1_records_are_refused() {
        let d = fixture("refuse");
        let src = d.join("gone").join("f");
        let dst = d.join("dst");
        fs::create_dir(d.join("gone")).unwrap();
        fs::write(&src, b"x").unwrap();
        fs::rename(&src, &dst).unwrap();
        fs::remove_dir(d.join("gone")).unwrap();
        let mut j = UndoJournal::new(&d).unwrap();
        j.push(Move {
            src: src.clone(),
            dst: dst.clone(),
            identity: ident(&dst),
        })
        .unwrap();
        let err = j.undo_last().unwrap_err();
        assert!(err.contains("no longer exists"), "{err}");
        assert_eq!(fs::read(&dst).unwrap(), b"x");
        // A version-1 line (no identity) parses but destructive undo refuses it.
        let v1 = format!(
            "[1,\"Copy\",\"{}\",\"{}\"]\n",
            encode(&d.join("a")),
            encode(&dst)
        );
        fs::write(d.join("undo.jsonl"), v1).unwrap();
        let mut j = UndoJournal::new(&d).unwrap();
        assert!(j.can_undo());
        let err = j.undo_last().unwrap_err();
        assert!(err.contains("No identity"), "{err}");
        assert!(dst.exists());
        fs::remove_dir_all(d).unwrap();
    }
}
