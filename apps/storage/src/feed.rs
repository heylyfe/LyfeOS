use std::{
    fs::{self, OpenOptions},
    io::{self, BufWriter, Write},
    os::windows::fs::OpenOptionsExt,
    path::Path,
    time::UNIX_EPOCH,
};

/// Export an existing snapshot. The caller owns the destination directory.
pub fn export(snapshot: &Path, output: &Path, cancelled: impl Fn() -> bool) -> io::Result<()> {
    let check = || {
        if cancelled() {
            Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "export cancelled",
            ))
        } else {
            Ok(())
        }
    };
    check()?;
    // Deny writes and deletion (including replacement through aliases) until publication.
    let mut input = OpenOptions::new().read(true).share_mode(1).open(snapshot)?;
    let generation = input
        .metadata()?
        .modified()?
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let tree = crate::cache::load_file(&mut input)?;
    check()?;
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid snapshot root or incomplete scan",
        )
    };
    let root = tree.root().to_str().ok_or_else(invalid)?;
    if tree.cancelled()
        || !tree.root().is_absolute()
        || root.chars().any(char::is_control)
        || root.len() + 6 > 65536
        || tree
            .root()
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(invalid());
    }
    let temp = output.with_file_name(format!(".storage-feed-{}.tmp", std::process::id()));
    if temp == output {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)?;
    let result = (|| {
        let mut out = BufWriter::new(file);
        writeln!(
            out,
            "LYFE-STORAGE-FEED 1\ngeneration {generation}\nroot {root}"
        )?;
        let mut valid = vec![false; tree.len()];
        valid[0] = tree.is_accessible(0);
        for id in 1..tree.len() as u32 {
            check()?;
            let Some(parent) = tree.parent(id) else {
                continue;
            };
            if !valid[parent as usize] || !tree.is_accessible(id) || !tree.is_dir(parent) {
                continue;
            }
            let name = tree.name_os(id);
            let Some(name) = name.to_str() else { continue };
            if name.trim_end_matches([' ', '.']).is_empty()
                || name.ends_with([' ', '.'])
                || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
                || name.chars().any(char::is_control)
            {
                continue;
            }
            let kind = if tree.is_dir(id) { "d" } else { "f" };
            let mtime = (tree.modified(id) / 10_000_000 - 11_644_473_600).max(0);
            let line = format!(
                "entry {kind}\t{}\t{mtime}\t{}",
                tree.own_size(id),
                tree.path(id).display()
            );
            if line.len() + 1 <= 65536 {
                writeln!(out, "{line}")?;
                valid[id as usize] = true;
            }
        }
        out.flush()?;
        out.get_ref().sync_all()?;
        drop(out);
        check()?;
        fs::rename(&temp, output)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
