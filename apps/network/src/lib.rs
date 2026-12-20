mod advice;
mod fake;
mod latency;
mod model;
mod summary;
mod usage;

#[cfg(windows)]
mod windows;

pub use advice::Advice;
pub use fake::FakeDiagnostics;
pub use latency::*;
pub use model::*;
pub use summary::*;
pub use usage::*;

#[cfg(windows)]
pub use windows::WindowsDiagnostics;

pub trait NetworkDiagnostics {
    fn sample(&mut self) -> Result<Snapshot, DiagnosticError>;
}
