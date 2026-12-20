use crate::consent::ConsentError;
use std::fmt;
use std::io;

#[derive(Debug)]
pub enum SourceError {
    InvalidInput(String),
    PackageNotFound(String),
    Parse(String),
    CommandFailed {
        operation: &'static str,
        code: Option<i32>,
        message: String,
    },
    Timeout {
        operation: &'static str,
    },
    Cancelled {
        operation: &'static str,
    },
    Unavailable(String),
    Consent(ConsentError),
    Io(io::Error),
}

impl fmt::Display for SourceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(message) => write!(formatter, "invalid input: {message}"),
            Self::PackageNotFound(id) => write!(formatter, "package not found: {id}"),
            Self::Parse(message) => write!(formatter, "could not parse source output: {message}"),
            Self::CommandFailed {
                operation,
                code,
                message,
            } => write!(
                formatter,
                "WinGet {operation} failed with exit code {code:?}: {message}"
            ),
            Self::Timeout { operation } => {
                write!(formatter, "source operation {operation} timed out")
            }
            Self::Cancelled { operation } => {
                write!(formatter, "source operation {operation} was cancelled")
            }
            Self::Unavailable(message) => write!(formatter, "source unavailable: {message}"),
            Self::Consent(error) => error.fmt(formatter),
            Self::Io(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for SourceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Consent(error) => Some(error),
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<ConsentError> for SourceError {
    fn from(error: ConsentError) -> Self {
        Self::Consent(error)
    }
}

impl From<io::Error> for SourceError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
