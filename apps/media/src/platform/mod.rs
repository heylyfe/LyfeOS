use crate::UnsupportedBackend;

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::{run, WindowsMediaBackend};

pub fn unsupported_backend() -> UnsupportedBackend {
    UnsupportedBackend
}
