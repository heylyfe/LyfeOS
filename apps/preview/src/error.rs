use std::fmt;
use std::io;

#[derive(Debug)]
pub enum PreviewError {
    Io(io::Error),
    InvalidOptions(&'static str),
    UnsupportedFormat(String),
    InputTooLarge { limit: usize },
    LimitExceeded(&'static str),
    Timeout,
    Cancelled,
    InvalidData(String),
    Worker(String),
    WorkerTimeout,
    WorkerCrashed,
    WorkerProtocol(String),
    SandboxUnavailable(String),
}

impl fmt::Display for PreviewError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "I/O error: {error}"),
            Self::InvalidOptions(message) => {
                write!(formatter, "invalid preview options: {message}")
            }
            Self::UnsupportedFormat(format) => {
                write!(formatter, "unsupported preview format: {format}")
            }
            Self::InputTooLarge { limit } => {
                write!(formatter, "input exceeds the {limit}-byte limit")
            }
            Self::LimitExceeded(limit) => write!(formatter, "preview limit exceeded: {limit}"),
            Self::Timeout => formatter.write_str("preview deadline exceeded"),
            Self::Cancelled => formatter.write_str("preview cancelled"),
            Self::InvalidData(message) => write!(formatter, "invalid preview data: {message}"),
            Self::Worker(message) => write!(formatter, "worker error: {message}"),
            Self::WorkerTimeout => formatter.write_str("worker wall-clock deadline exceeded"),
            Self::WorkerCrashed => formatter.write_str("worker exited without a valid response"),
            Self::WorkerProtocol(message) => write!(formatter, "worker protocol error: {message}"),
            Self::SandboxUnavailable(message) => {
                write!(formatter, "sandbox unavailable: {message}")
            }
        }
    }
}

impl std::error::Error for PreviewError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for PreviewError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
