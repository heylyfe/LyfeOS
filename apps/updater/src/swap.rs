#[cfg(unix)]
use std::fs;
use std::io;
use std::path::Path;

pub trait AtomicSwap: Send + Sync {
    fn replace(&self, replacement: &Path, target: &Path) -> io::Result<()>;
}

#[derive(Debug, Default)]
pub struct OsAtomicSwap;

impl AtomicSwap for OsAtomicSwap {
    #[cfg(unix)]
    fn replace(&self, replacement: &Path, target: &Path) -> io::Result<()> {
        fs::rename(replacement, target)
    }

    #[cfg(windows)]
    fn replace(&self, replacement: &Path, target: &Path) -> io::Result<()> {
        windows_replace(replacement, target)
    }
}

#[cfg(windows)]
fn windows_replace(replacement: &Path, target: &Path) -> io::Result<()> {
    use std::iter;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, ReplaceFileW, MOVEFILE_WRITE_THROUGH, REPLACEFILE_WRITE_THROUGH,
    };

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str()
            .encode_wide()
            .chain(iter::once(0))
            .collect()
    }

    let replacement = wide(replacement);
    let target = wide(target);
    let result = unsafe {
        ReplaceFileW(
            target.as_ptr(),
            replacement.as_ptr(),
            ptr::null(),
            REPLACEFILE_WRITE_THROUGH,
            ptr::null(),
            ptr::null_mut(),
        )
    };
    if result != 0 {
        return Ok(());
    }

    let error = io::Error::last_os_error();
    if error.raw_os_error() != Some(ERROR_FILE_NOT_FOUND as i32) {
        return Err(error);
    }

    let result = unsafe {
        MoveFileExW(
            replacement.as_ptr(),
            target.as_ptr(),
            MOVEFILE_WRITE_THROUGH,
        )
    };
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(any(unix, windows)))]
compile_error!("updater-core supports Unix and Windows targets");

#[cfg(unix)]
pub(crate) fn sync_directory(path: &Path) -> io::Result<()> {
    fs::File::open(path)?.sync_all()
}

#[cfg(windows)]
pub(crate) fn sync_directory(_path: &Path) -> io::Result<()> {
    Ok(())
}
