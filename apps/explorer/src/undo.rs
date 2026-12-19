//! Single worker, single writer. Use trusted state and absolute operation paths.
//! Journal lines are [unix_seconds,"operation","path1","path2",size,mtime,
//! created,manifest] with paths encoded as four hex digits per UTF-16 unit
//! (unused second path is empty; identity fields empty when not recorded).
//! Version-1/2 lines without a file index still parse but destructive undo
//! refuses them. The manifest field holds ';'-joined
//! encode(relpath)~size~mtime~created entries for directories moved as one
//! unit, validated before any restore.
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

/// (size, mtime-nanos, created-nanos) of the destination when the operation
/// completed; None for version-1 records. Full mtime precision is required
/// (seconds granularity let a same-size replacement written within one
/// second pass validation). Creation time is immutable for an object's
/// lifetime, so it catches delete+recreate replacements that preserve size
/// and mtime, and it identifies directories whose mtime changes whenever
/// children come and go. Records without these fields (older versions) fail
/// validation and are discarded safely. Residual limitation: deliberate
/// timestamp forging (SetFileTime) can defeat validation; undo is a
/// convenience feature, not a security boundary.
pub type Identity = Option<(u64, i64, Option<i64>)>;

#[derive(Debug)]
pub enum OpRecord {
    Copy { src: PathBuf, dst: PathBuf, identity: Identity },
    Move {
        src: PathBuf,
        dst: PathBuf,
        identity: Identity,
        manifest: Option<Vec<(PathBuf, Identity)>>,
    },
    Rename {
        from: PathBuf,
        to: PathBuf,
        identity: Identity,
        manifest: Option<Vec<(PathBuf, Identity)>>,
    },
    NewFolder { path: PathBuf, identity: Identity },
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
/// Current (size, mtime, created) identity of a path, for validation and
/// recording.
pub fn identity_of(p: &Path) -> Identity {
    let m = fs::symlink_metadata(p).ok()?;
    let nanos = |t: io::Result<SystemTime>| {
        t.ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX))
    };
    Some((
        m.len(),
        nanos(m.modified()).unwrap_or(0),
        nanos(m.created()),
    ))
}

/// Identities of every descendant of `root`, as (relative path, identity).
/// Captured at commit time for directories moved as one unit so undo can
/// verify the whole tree before restoring it.
pub fn manifest_of(root: &Path) -> Vec<(PathBuf, Identity)> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(root) else {
        return out;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        let rel = p
            .strip_prefix(root)
            .map(|r| r.to_owned())
            .unwrap_or_else(|_| p.clone());
        out.push((rel.clone(), identity_of(&p)));
        if ent.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            for (r, i) in manifest_of(&p) {
                out.push((rel.join(r), i));
            }
        }
    }
    out
}

/// Whether a recorded identity still matches the current object. Files must
/// match size and mtime; directories match on creation time instead of
/// mtime, which changes whenever children come and go (their contents are
/// covered by the manifest). When both sides record a creation time it must
/// match (it catches delete+recreate replacements that preserve size and
/// mtime); a directory without a creation time cannot be validated and is
/// refused.
fn identity_matches(recorded: &Identity, current: &Identity, is_dir: bool) -> bool {
    match (recorded, current) {
        (Some((ws, wm, wc)), Some((cs, cm, cc))) => {
            let created_ok = match (wc, cc) {
                (Some(w), Some(c)) => w == c,
                _ => !is_dir,
            };
            if is_dir {
                created_ok
            } else {
                ws == cs && wm == cm && created_ok
            }
        }
        _ => false,
    }
}

/// Whether the current tree under `root` still matches a commit-time
/// manifest (same relative paths, same identities).
fn manifest_matches(root: &Path, want: &[(PathBuf, Identity)]) -> bool {
    let current = manifest_of(root);
    if current.len() != want.len() {
        return false;
    }
    let mut w = want.to_vec();
    let mut c = current;
    w.sort_by(|a, b| a.0.cmp(&b.0));
    c.sort_by(|a, b| a.0.cmp(&b.0));
    w.iter().zip(c.iter()).all(|((wp, wi), (cp, ci))| {
        if wp != cp {
            return false;
        }
        let is_dir = fs::symlink_metadata(root.join(cp))
            .map(|m| m.is_dir())
            .unwrap_or(false);
        identity_matches(wi, ci, is_dir)
    })
}

fn parse_manifest(s: &str) -> Option<Vec<(PathBuf, Identity)>> {
    let mut out = Vec::new();
    for entry in s.split(';') {
        let mut fields = entry.split('~');
        let rel = decode(fields.next()?)?;
        let size = fields.next()?;
        let mtime = fields.next()?;
        let created = fields.next()?;
        if fields.next().is_some() {
            return None;
        }
        let identity = if size.is_empty() && mtime.is_empty() && created.is_empty() {
            None
        } else {
            Some((
                size.parse().ok()?,
                mtime.parse().ok()?,
                if created.is_empty() {
                    None
                } else {
                    Some(created.parse().ok()?)
                },
            ))
        };
        out.push((rel, identity));
    }
    Some(out)
}

fn encode_manifest(m: &[(PathBuf, Identity)]) -> String {
    m.iter()
        .map(|(rel, id)| {
            let (size, mtime, created) = match id {
                Some((s, m, c)) => (
                    s.to_string(),
                    m.to_string(),
                    c.map(|v| v.to_string()).unwrap_or_default(),
                ),
                None => (String::new(), String::new(), String::new()),
            };
            format!("{}~{size}~{mtime}~{created}", encode(rel))
        })
        .collect::<Vec<_>>()
        .join(";")
}
impl OpRecord {
    fn fields(&self) -> (&str, &Path, &Path) {
        match self {
            Copy { src, dst, .. } => ("Copy", src, dst),
            Move { src, dst, .. } => ("Move", src, dst),
            Rename { from, to, .. } => ("Rename", from, to),
            NewFolder { path, .. } => ("NewFolder", path, Path::new("")),
            Delete { path } => ("Delete", path, Path::new("")),
        }
    }
    fn identity(&self) -> Identity {
        match self {
            Copy { identity, .. }
            | Move { identity, .. }
            | Rename { identity, .. }
            | NewFolder { identity, .. } => *identity,
            _ => None,
        }
    }
    fn manifest(&self) -> Option<&Vec<(PathBuf, Identity)>> {
        match self {
            Move {
                manifest: Some(m), ..
            }
            | Rename {
                manifest: Some(m), ..
            } => Some(m),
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
        // Optional identity fields: v2 added size+mtime, v3 added the file
        // index and the directory manifest.
        let size_s = parts.next();
        let mtime_s = parts.next();
        let created_s = parts.next();
        let manifest_s = parts.next();
        if parts.next().is_some() || !src.is_absolute() {
            return None;
        }
        let identity = match (size_s, mtime_s) {
            (None, None) => None,
            (Some(""), Some("")) => None,
            (Some(s), Some(m)) => {
                let created = match created_s {
                    None | Some("") => None,
                    Some(c) => Some(c.parse().ok()?),
                };
                Some((s.parse().ok()?, m.parse().ok()?, created))
            }
            _ => return None,
        };
        let manifest = match manifest_s {
            None | Some("") => None,
            Some(m) => Some(parse_manifest(m)?),
        };
        let record = match op {
            "Copy" if dst.is_absolute() && manifest.is_none() => Copy { src, dst, identity },
            "Move" if dst.is_absolute() => Move { src, dst, identity, manifest },
            "Rename" if dst.is_absolute() => Rename {
                from: src,
                to: dst,
                identity,
                manifest,
            },
            "NewFolder" if dst.as_os_str().is_empty() && manifest.is_none() => {
                NewFolder { path: src, identity }
            }
            "Delete"
                if dst.as_os_str().is_empty() && identity.is_none() && manifest.is_none() =>
            {
                Delete { path: src }
            }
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
            let (size, mtime, created) = match r.identity() {
                Some((s, m, c)) => (
                    s.to_string(),
                    m.to_string(),
                    c.map(|v| v.to_string()).unwrap_or_default(),
                ),
                None => (String::new(), String::new(), String::new()),
            };
            let manifest = r.manifest().map(|m| encode_manifest(m)).unwrap_or_default();
            data.push_str(&format!(
                "[{ts},\"{op}\",\"{}\",\"{}\",\"{size}\",\"{mtime}\",\"{created}\",\"{manifest}\"]\n",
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
            NewFolder { path, identity } => {
                match fs::symlink_metadata(path) {
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        self.records.pop();
                        self.save().map_err(|e| e.to_string())?;
                        return Ok(format!("Undid {description} (folder already gone)"));
                    }
                    Err(e) => return Err(format!("Cannot inspect {}: {e}", path.display())),
                    Ok(_) => {}
                }
                // Never remove a folder that was deleted and recreated after
                // the operation: only the same object (file index) may go.
                if !identity_matches(identity, &identity_of(path), true) {
                    return self.discard_last(format!(
                        "{} was deleted and recreated after the operation",
                        path.display()
                    ));
                }
                match fs::remove_dir(path) {
                    Ok(()) => {}
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        self.records.pop();
                        self.save().map_err(|e| e.to_string())?;
                        return Ok(format!("Undid {description} (folder already gone)"));
                    }
                    Err(e) => return Err(format!("Cannot remove folder (must be empty): {e}")),
                }
            }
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
                if identity.is_none() {
                    return self.discard_last(format!(
                        "No identity recorded for {}",
                        dst.display()
                    ));
                }
                if !identity_matches(&identity, &identity_of(dst), false) {
                    return self.discard_last(format!(
                        "{} was modified or replaced after the copy",
                        dst.display()
                    ));
                }
                fs::remove_file(dst).map_err(|e| format!("Cannot remove copied file: {e}"))?;
            }
            Move {
                src,
                dst,
                manifest,
                ..
            }
            | Rename {
                from: src,
                to: dst,
                manifest,
                ..
            } => {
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
                if identity.is_none() {
                    return self.discard_last(format!(
                        "No identity recorded for {}",
                        dst.display()
                    ));
                }
                let dst_is_dir = fs::symlink_metadata(dst).map(|m| m.is_dir()).unwrap_or(false);
                if !identity_matches(&identity, &identity_of(dst), dst_is_dir) {
                    return self.discard_last(format!(
                        "{} was modified or replaced after the operation",
                        dst.display()
                    ));
                }
                if let Some(want) = manifest {
                    if !manifest_matches(dst, want) {
                        return self.discard_last(format!(
                            "{} or its contents changed after the operation",
                            dst.display()
                        ));
                    }
                }
                // Non-overwriting restore: reserve the source path first so a
                // file created between the absence check and the rename is
                // never overwritten. Directories keep check-then-rename (the
                // residual race is documented); a failed rename removes the
                // reserve again.
                if !dst_is_dir && fs::File::create_new(src).is_err() {
                    return Err(format!("Destination already exists: {}", src.display()));
                }
                let result = fs::rename(dst, src);
                if result.is_err() && !dst_is_dir {
                    let _ = fs::remove_file(src);
                }
                match result {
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
            (|s: PathBuf, t: PathBuf, i: Identity| Move {
                src: s,
                dst: t,
                identity: i,
                manifest: None,
            }) as fn(PathBuf, PathBuf, Identity) -> OpRecord,
            |s, t, i| Rename {
                from: s,
                to: t,
                identity: i,
                manifest: None,
            },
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
        j.push(NewFolder {
            path: path.clone(),
            identity: ident(&path),
        })
        .unwrap();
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
            manifest: None,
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
