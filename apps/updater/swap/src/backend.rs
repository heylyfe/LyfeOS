use std::fmt;
use std::io;
use std::path::Path;
use std::time::Duration;

const ERROR_FILE_NOT_FOUND: i32 = 2;
const ERROR_PATH_NOT_FOUND: i32 = 3;
const ERROR_ACCESS_DENIED: i32 = 5;
const ERROR_SHARING_VIOLATION: i32 = 32;
const ERROR_LOCK_VIOLATION: i32 = 33;
const ERROR_ALREADY_EXISTS: i32 = 183;

pub trait ReplaceApi {
    fn replace_file(
        &self,
        target: &Path,
        replacement: &Path,
        write_through: bool,
    ) -> io::Result<()>;

    fn move_file(&self, replacement: &Path, target: &Path, write_through: bool) -> io::Result<()>;
}

pub trait Sleeper {
    fn sleep(&self, duration: Duration);
}

#[derive(Debug, Default)]
pub struct StdSleeper;

impl Sleeper for StdSleeper {
    fn sleep(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwapErrorKind {
    InvalidPath,
    SharingViolation,
    LockViolation,
    AccessDenied,
    NotFound,
    AlreadyExists,
    Other,
}

impl SwapErrorKind {
    fn from_error(error: &io::Error) -> Self {
        match error.raw_os_error() {
            Some(ERROR_FILE_NOT_FOUND) | Some(ERROR_PATH_NOT_FOUND) => Self::NotFound,
            Some(ERROR_ACCESS_DENIED) => Self::AccessDenied,
            Some(ERROR_SHARING_VIOLATION) => Self::SharingViolation,
            Some(ERROR_LOCK_VIOLATION) => Self::LockViolation,
            Some(ERROR_ALREADY_EXISTS) => Self::AlreadyExists,
            _ => Self::Other,
        }
    }

    fn is_transient(self) -> bool {
        matches!(self, Self::SharingViolation | Self::LockViolation)
    }

    fn description(self) -> &'static str {
        match self {
            Self::InvalidPath => "empty path or embedded null byte",
            Self::SharingViolation => "sharing violation",
            Self::LockViolation => "lock violation (possible antivirus or indexer)",
            Self::AccessDenied => "access denied",
            Self::NotFound => "file or path not found",
            Self::AlreadyExists => "target already exists",
            Self::Other => "Windows error",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwapOperation {
    Validate,
    ReplaceFile,
    MoveFile,
}

impl fmt::Display for SwapOperation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Validate => formatter.write_str("path validation"),
            Self::ReplaceFile => formatter.write_str("ReplaceFileW"),
            Self::MoveFile => formatter.write_str("MoveFileExW"),
        }
    }
}

#[derive(Debug)]
pub struct SwapError {
    pub kind: SwapErrorKind,
    pub operation: SwapOperation,
    pub attempts: u32,
    source: io::Error,
}

impl SwapError {
    fn new(
        kind: SwapErrorKind,
        operation: SwapOperation,
        attempts: u32,
        source: io::Error,
    ) -> Self {
        Self {
            kind,
            operation,
            attempts,
            source,
        }
    }

    pub fn io_error(&self) -> &io::Error {
        &self.source
    }
}

impl fmt::Display for SwapError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.attempts == 0 {
            write!(
                formatter,
                "{} failed: {}: {}",
                self.operation,
                self.kind.description(),
                self.source
            )
        } else {
            write!(
                formatter,
                "{} failed after {} attempt(s): {}: {}",
                self.operation,
                self.attempts,
                self.kind.description(),
                self.source
            )
        }
    }
}

impl std::error::Error for SwapError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RetryPolicy {
    max_attempts: u32,
    backoff: Duration,
}

impl RetryPolicy {
    pub fn new(max_attempts: u32, backoff: Duration) -> Self {
        Self {
            max_attempts: max_attempts.clamp(1, 8),
            backoff,
        }
    }

    pub fn max_attempts(self) -> u32 {
        self.max_attempts
    }

    pub fn backoff(self) -> Duration {
        self.backoff
    }
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            backoff: Duration::from_millis(50),
        }
    }
}

#[derive(Debug, Default)]
pub struct Win32Api;

pub struct WindowsSwap<A = Win32Api, S = StdSleeper> {
    api: A,
    sleeper: S,
    policy: RetryPolicy,
}

impl WindowsSwap<Win32Api, StdSleeper> {
    pub fn new() -> Self {
        Self::with_policy(Win32Api, StdSleeper, RetryPolicy::default())
    }
}

impl Default for WindowsSwap<Win32Api, StdSleeper> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A: ReplaceApi, S: Sleeper> WindowsSwap<A, S> {
    pub fn with_backend(api: A, sleeper: S) -> Self {
        Self::with_policy(api, sleeper, RetryPolicy::default())
    }

    pub fn with_policy(api: A, sleeper: S, policy: RetryPolicy) -> Self {
        Self {
            api,
            sleeper,
            policy,
        }
    }

    pub fn replace(&self, replacement: &Path, target: &Path) -> Result<(), SwapError> {
        if let Err(error) = validate_path(replacement).and_then(|_| validate_path(target)) {
            return Err(SwapError::new(
                SwapErrorKind::InvalidPath,
                SwapOperation::Validate,
                0,
                error,
            ));
        }
        let mut attempt = 1u32;
        loop {
            match self.api.replace_file(target, replacement, true) {
                Ok(()) => return Ok(()),
                Err(error) if error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND) => {
                    match self.api.move_file(replacement, target, true) {
                        Ok(()) => return Ok(()),
                        Err(move_error) => {
                            let kind = SwapErrorKind::from_error(&move_error);
                            if attempt < self.policy.max_attempts
                                && (kind.is_transient() || kind == SwapErrorKind::AlreadyExists)
                            {
                                self.pause(attempt);
                                attempt += 1;
                                continue;
                            }
                            return Err(SwapError::new(
                                kind,
                                SwapOperation::MoveFile,
                                attempt,
                                move_error,
                            ));
                        }
                    }
                }
                Err(error) => {
                    let kind = SwapErrorKind::from_error(&error);
                    if kind.is_transient() && attempt < self.policy.max_attempts {
                        self.pause(attempt);
                        attempt += 1;
                        continue;
                    }
                    return Err(SwapError::new(
                        kind,
                        SwapOperation::ReplaceFile,
                        attempt,
                        error,
                    ));
                }
            }
        }
    }

    fn pause(&self, attempt: u32) {
        self.sleeper
            .sleep(self.policy.backoff.saturating_mul(attempt));
    }
}

impl ReplaceApi for Win32Api {
    #[cfg(windows)]
    fn replace_file(
        &self,
        target: &Path,
        replacement: &Path,
        write_through: bool,
    ) -> io::Result<()> {
        windows_replace_file(target, replacement, write_through)
    }

    #[cfg(not(windows))]
    fn replace_file(
        &self,
        _target: &Path,
        _replacement: &Path,
        _write_through: bool,
    ) -> io::Result<()> {
        Err(unsupported())
    }

    #[cfg(windows)]
    fn move_file(&self, replacement: &Path, target: &Path, write_through: bool) -> io::Result<()> {
        windows_move_file(replacement, target, write_through)
    }

    #[cfg(not(windows))]
    fn move_file(
        &self,
        _replacement: &Path,
        _target: &Path,
        _write_through: bool,
    ) -> io::Result<()> {
        Err(unsupported())
    }
}

fn validate_path(path: &Path) -> io::Result<()> {
    let bytes = path.as_os_str().as_encoded_bytes();
    if bytes.is_empty() || bytes.contains(&0) {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "path is empty or contains an embedded null byte",
        ))
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn unsupported() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "Win32 replacement is only available on Windows",
    )
}

#[cfg(windows)]
fn wide(path: &Path) -> io::Result<Vec<u16>> {
    use std::iter;
    use std::os::windows::ffi::OsStrExt;

    validate_path(path)?;
    Ok(path
        .as_os_str()
        .encode_wide()
        .chain(iter::once(0))
        .collect())
}

#[cfg(windows)]
fn windows_replace_file(target: &Path, replacement: &Path, write_through: bool) -> io::Result<()> {
    use std::ptr;

    use windows_sys::Win32::Storage::FileSystem::{ReplaceFileW, REPLACEFILE_WRITE_THROUGH};

    let target = wide(target)?;
    let replacement = wide(replacement)?;
    let flags = if write_through {
        REPLACEFILE_WRITE_THROUGH
    } else {
        0
    };
    let result = unsafe {
        ReplaceFileW(
            target.as_ptr(),
            replacement.as_ptr(),
            ptr::null(),
            flags,
            ptr::null(),
            ptr::null_mut(),
        )
    };
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(windows)]
fn windows_move_file(replacement: &Path, target: &Path, write_through: bool) -> io::Result<()> {
    use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};

    let replacement = wide(replacement)?;
    let target = wide(target)?;
    let flags = if write_through {
        MOVEFILE_WRITE_THROUGH
    } else {
        0
    };
    let result = unsafe { MoveFileExW(replacement.as_ptr(), target.as_ptr(), flags) };
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
