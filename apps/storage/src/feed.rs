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
    let tree = crate::cache::load_file(&mut input, &check)?;
    check()?;
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid snapshot root or incomplete scan",
        )
    };
    let now = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let root = tree.root().to_str().ok_or_else(invalid)?;
    if tree.cancelled()
        || tree.skipped() != 0
        || tree.len() < 2
        || !tree.is_accessible(0)
        || !tree.is_dir(0)
        || generation > now
        || !tree.root().is_absolute()
        || root.chars().any(char::is_control)
        || root.len() + 5 > 65536
        || tree
            .root()
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(invalid());
    }
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let temp = output.with_file_name(format!(
        ".storage-feed-{}-{}.tmp",
        std::process::id(),
        SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    if temp == output {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let file = private_file(&temp)?;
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
                return Err(invalid());
            };
            if !valid[parent as usize] || !tree.is_accessible(id) || !tree.is_dir(parent) {
                return Err(invalid());
            }
            let name = tree.name_os(id);
            let Some(name) = name.to_str() else {
                return Err(invalid());
            };
            if name.trim_end_matches([' ', '.']).is_empty()
                || name.ends_with([' ', '.'])
                || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
                || name.chars().any(char::is_control)
            {
                return Err(invalid());
            }
            let kind = if tree.is_dir(id) { "d" } else { "f" };
            let mtime = (tree.modified(id) / 10_000_000 - 11_644_473_600).max(0);
            if mtime as u64 > now {
                return Err(invalid());
            }
            let line = format!(
                "entry {kind}\t{}\t{mtime}\t{}",
                tree.own_size(id),
                tree.path(id).display()
            );
            if line.len() > 65536 {
                return Err(invalid());
            } else {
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

// Protected DACL with one OWNER RIGHTS ACE. Never write sensitive data to a
// filesystem that silently ignores security descriptors (including exFAT).
fn private_file(path: &Path) -> io::Result<fs::File> {
    use std::{
        ffi::c_void,
        os::windows::{ffi::OsStrExt, io::FromRawHandle},
        ptr::null_mut,
    };
    #[repr(C)]
    struct Attributes {
        size: u32,
        descriptor: *mut c_void,
        inherit: i32,
    }
    #[link(name = "advapi32")]
    extern "system" {
        fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
            s: *const u16,
            revision: u32,
            descriptor: *mut *mut c_void,
            size: *mut u32,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            path: *const u16,
            access: u32,
            share: u32,
            attrs: *mut c_void,
            creation: u32,
            flags: u32,
            template: isize,
        ) -> isize;
        fn LocalFree(ptr: *mut c_void) -> *mut c_void;
        fn GetVolumeInformationByHandleW(
            file: *mut c_void,
            name: *mut u16,
            len: u32,
            serial: *mut u32,
            max: *mut u32,
            flags: *mut u32,
            fs: *mut u16,
            fslen: u32,
        ) -> i32;
    }
    let path = std::path::absolute(path)?;
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    if wide[..wide.len() - 1].contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let sddl: Vec<_> = "D:P(A;;FA;;;OW)\0".encode_utf16().collect();
    let mut attrs = Attributes {
        size: std::mem::size_of::<Attributes>() as u32,
        descriptor: null_mut(),
        inherit: 0,
    };
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &mut attrs.descriptor,
            null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let handle = CreateFileW(
            wide.as_ptr(),
            0x40000000,
            0,
            (&mut attrs as *mut Attributes).cast(),
            1,
            0x80,
            0,
        ) as *mut c_void;
        let err = io::Error::last_os_error();
        LocalFree(attrs.descriptor);
        if handle as isize == -1 {
            return Err(err);
        }
        let file = fs::File::from_raw_handle(handle);
        let mut flags = 0;
        if GetVolumeInformationByHandleW(
            handle,
            null_mut(),
            0,
            null_mut(),
            null_mut(),
            &mut flags,
            null_mut(),
            0,
        ) == 0
            || flags & 8 == 0
        {
            drop(file);
            let _ = fs::remove_file(path);
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "private feed requires persistent ACLs",
            ));
        }
        Ok(file)
    }
}
