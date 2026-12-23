//! Encrypted downloads through Windows' own WinHTTP, and the files that are
//! kept on this PC.
#![allow(unsafe_code)]

use design_tokens::ui::win32::wide;
use sha2::{Digest, Sha256};
use std::ffi::c_void;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use windows_sys::Win32::Networking::WinHttp as http;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath};

/// Wikipedia's picture server refuses a bare name.
const AGENT: &str = "Packages/0.1 (desktop app)";
/// The answer of a download that was stopped on purpose.
pub const STOPPED: &str = "You stopped it";
const TIMEOUT: i32 = 20_000;
/// For a list or a picture.
const MOST: u64 = 64 << 20;

struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { http::WinHttpCloseHandle(self.0) };
    }
}

fn opened(handle: *mut c_void) -> Result<Handle, String> {
    worked(i32::from(!handle.is_null()))?;
    Ok(Handle(handle))
}

fn worked(result: i32) -> Result<(), String> {
    if result == 0 {
        return Err("No connection".into());
    }
    Ok(())
}

/// Takes a part of an answer, and the size of the whole if it is known.
type Give<'a> = &'a mut dyn FnMut(&[u8], Option<u64>) -> Result<(), String>;

/// Hands the answer over in parts. An error from `give` stops it.
pub fn fetch(address: &str, give: Give) -> Result<(), String> {
    // Windows itself refuses to be sent on to an address without encryption.
    let rest = address.strip_prefix("https://").ok_or("Not encrypted")?;
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let (agent, host, path) = (wide(AGENT), wide(host), wide(path));
    unsafe {
        let session = opened(http::WinHttpOpen(
            agent.as_ptr(),
            http::WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        let wait = TIMEOUT;
        worked(http::WinHttpSetTimeouts(session.0, wait, wait, wait, wait))?;
        let port = http::INTERNET_DEFAULT_HTTPS_PORT;
        let server = opened(http::WinHttpConnect(session.0, host.as_ptr(), port, 0))?;
        let request = opened(http::WinHttpOpenRequest(
            server.0,
            null(),
            path.as_ptr(),
            null(),
            null(),
            null(),
            http::WINHTTP_FLAG_SECURE,
        ))?;
        worked(http::WinHttpSendRequest(
            request.0,
            null(),
            0,
            null(),
            0,
            0,
            0,
        ))?;
        worked(http::WinHttpReceiveResponse(request.0, null_mut()))?;
        match header(&request, http::WINHTTP_QUERY_STATUS_CODE) {
            Some(200) => {}
            Some(403 | 429) => return Err("Too many questions for now".into()),
            Some(404) => return Err("Not found".into()),
            code => return Err(format!("Server error {}", code.unwrap_or(0))),
        }
        let whole = header(&request, http::WINHTTP_QUERY_CONTENT_LENGTH);
        let mut part = vec![0u8; 64 << 10];
        let mut got = 0;
        loop {
            let mut read = 0;
            worked(http::WinHttpReadData(
                request.0,
                part.as_mut_ptr().cast(),
                part.len() as u32,
                &mut read,
            ))?;
            if read == 0 {
                break;
            }
            got += u64::from(read);
            give(&part[..read as usize], whole)?;
        }
        if whole.is_some_and(|whole| whole != got) {
            return Err("The connection was cut".into());
        }
        Ok(())
    }
}

fn header(request: &Handle, what: u32) -> Option<u64> {
    let mut text = [0u16; 32];
    let mut size = size_of_val(&text) as u32;
    let found = unsafe {
        let text = text.as_mut_ptr().cast();
        http::WinHttpQueryHeaders(request.0, what, null(), text, &mut size, null_mut())
    };
    let text = String::from_utf16_lossy(&text[..size as usize / 2]);
    (found != 0).then(|| text.trim().parse().ok())?
}

pub fn get(address: &str) -> Result<Vec<u8>, String> {
    let mut all = Vec::new();
    fetch(address, &mut |part, _| {
        all.extend_from_slice(part);
        if all.len() as u64 > MOST {
            return Err("Too large".into());
        }
        Ok(())
    })?;
    Ok(all)
}

/// Where Packages keeps its lists and pictures. All of it can be downloaded
/// again.
pub fn folder() -> Option<PathBuf> {
    let folder = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(folder).join(r"LyfeOS\Packages"))
}

pub fn age(file: &Path) -> Option<Duration> {
    let changed = std::fs::metadata(file).ok()?.modified().ok()?;
    // A clock that was set back must not keep a file forever.
    Some(changed.elapsed().unwrap_or(Duration::MAX))
}

/// Writes all of a file or nothing.
pub fn keep(file: &Path, bytes: &[u8]) -> Option<()> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let new = file.with_extension(format!("{}-{count}.new", std::process::id()));
    std::fs::create_dir_all(file.parent()?).ok()?;
    let written = std::fs::write(&new, bytes).and_then(|()| std::fs::rename(&new, file));
    if written.is_err() {
        let _ = std::fs::remove_file(new);
    }
    written.ok()
}

/// A picture from this PC, or from the internet the first time.
pub fn picture(address: &str) -> Option<Vec<u8>> {
    let name = Sha256::digest(address);
    let name: String = name[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let file = folder()?.join("pictures").join(name);
    if let Ok(bytes) = std::fs::read(&file) {
        return Some(bytes);
    }
    let bytes = get(address).ok()?;
    // Some servers answer with a page that says no.
    if !bytes.starts_with(b"<") {
        keep(&file, &bytes);
    }
    Some(bytes)
}

/// Pictures that nobody asked for in two months. They would only pile up.
pub fn clean() {
    const OLD: Duration = Duration::from_secs(60 * 86_400);
    let folder = folder().map(|folder| folder.join("pictures"));
    let files = folder.and_then(|folder| std::fs::read_dir(folder).ok());
    for file in files.into_iter().flatten().flatten() {
        if age(&file.path()).is_some_and(|age| age > OLD) {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

pub fn downloads() -> Option<PathBuf> {
    unsafe {
        let mut path = null_mut();
        if SHGetKnownFolderPath(&FOLDERID_Downloads, 0, null_mut(), &mut path) != 0 {
            return None;
        }
        let length = (0..).take_while(|at| *path.add(*at) != 0).count();
        let found = String::from_utf16_lossy(std::slice::from_raw_parts(path, length));
        CoTaskMemFree(path.cast());
        Some(found.into())
    }
}

/// A name in `folder` that is still free: `app.exe`, then `app (1).exe`.
fn free_name(folder: &Path, name: &str) -> PathBuf {
    let (base, end) = match name.rsplit_once('.') {
        Some((base, end)) => (base, format!(".{end}")),
        None => (name, String::new()),
    };
    let names = (1..).map(|count| format!("{base} ({count}){end}"));
    let mut names = std::iter::once(name.to_string()).chain(names);
    let free = names.find(|name| !folder.join(name).exists());
    folder.join(free.unwrap_or_else(|| name.to_string()))
}

/// Saves a file in Downloads, marked as coming from the internet, so that
/// Windows' own checks run when it is opened. `sha256` is what it must be.
pub fn download(
    address: &str,
    name: &str,
    sha256: Option<&str>,
    told: &mut dyn FnMut(u64, Option<u64>) -> bool,
) -> Result<PathBuf, String> {
    let folder = downloads().ok_or("Windows has no Downloads folder")?;
    let new = free_name(&folder, &format!("{name}.part"));
    let saved = (|| {
        let error = |error: std::io::Error| format!("Could not save it: {error}");
        let mut file = std::fs::File::create_new(&new).map_err(error)?;
        let (mut sum, mut got) = (Sha256::new(), 0);
        fetch(address, &mut |part, whole| {
            file.write_all(part).map_err(error)?;
            sum.update(part);
            got += part.len() as u64;
            if told(got, whole) {
                Ok(())
            } else {
                Err(STOPPED.into())
            }
        })?;
        file.sync_all().map_err(error)?;
        drop(file);
        let sum: String = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if sha256.is_some_and(|right| right != sum) {
            return Err("The file is not the one GitHub promised, so it was deleted".into());
        }
        let mut mark = new.clone().into_os_string();
        mark.push(":Zone.Identifier");
        std::fs::write(
            mark,
            format!("[ZoneTransfer]\r\nZoneId=3\r\nHostUrl={address}\r\n"),
        )
        .map_err(error)?;
        let file = free_name(&folder, name);
        std::fs::rename(&new, &file).map_err(error)?;
        Ok(file)
    })();
    if saved.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    saved
}
