mod fake;
mod model;
mod summary;

#[cfg(windows)]
mod windows;

pub use fake::FakeDiagnostics;
pub use model::*;
pub use summary::*;

#[cfg(windows)]
pub use windows::WindowsDiagnostics;

pub trait NetworkDiagnostics {
    fn sample(&mut self) -> Result<Snapshot, DiagnosticError>;
}
