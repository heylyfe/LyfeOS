use crate::PreviewError;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const EXPLORER_IPC_VERSION: u32 = 1;
pub const MAX_EXPLORER_MESSAGE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileIdentity {
    pub path: PathBuf,
    pub size: u64,
    pub modified_unix_ms: i64,
}

impl FileIdentity {
    pub fn capture(path: impl AsRef<Path>) -> Result<Self, PreviewError> {
        let path = path.as_ref();
        if !path.is_absolute() {
            return Err(PreviewError::InvalidData(
                "Explorer file paths must be absolute".to_string(),
            ));
        }
        let metadata = std::fs::symlink_metadata(path)?;
        if !metadata.file_type().is_file() {
            return Err(PreviewError::InvalidData(
                "Explorer selection is not a regular file".to_string(),
            ));
        }
        Ok(Self {
            path: path.to_path_buf(),
            size: metadata.len(),
            modified_unix_ms: system_time_millis(metadata.modified()?)?,
        })
    }

    pub fn matches_current_file(&self) -> Result<bool, PreviewError> {
        Ok(Self::capture(&self.path)? == *self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavigationDirection {
    Previous,
    Next,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ExplorerRequest {
    Open {
        request_id: u64,
        generation: u64,
        file: FileIdentity,
    },
    Navigate {
        request_id: u64,
        generation: u64,
        direction: NavigationDirection,
        file: FileIdentity,
    },
    Empty {
        request_id: u64,
        generation: u64,
    },
    Cancel {
        request_id: u64,
        generation: u64,
    },
    Close {
        request_id: u64,
        generation: u64,
    },
    Error {
        request_id: u64,
        generation: u64,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExplorerEnvelope {
    pub version: u32,
    pub request: ExplorerRequest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PreviewEvent {
    Open {
        request_id: u64,
        generation: u64,
    },
    Navigate {
        request_id: u64,
        generation: u64,
        direction: NavigationDirection,
    },
    Cancel {
        request_id: u64,
        generation: u64,
    },
    Close {
        request_id: u64,
        generation: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewEnvelope {
    pub version: u32,
    pub event: PreviewEvent,
}

impl PreviewEnvelope {
    pub fn new(event: PreviewEvent) -> Self {
        Self {
            version: EXPLORER_IPC_VERSION,
            event,
        }
    }

    pub fn to_json(&self) -> Result<String, PreviewError> {
        serde_json::to_string(self).map_err(|error| PreviewError::InvalidData(error.to_string()))
    }
}

pub fn parse_explorer_message(input: &str) -> Result<ExplorerEnvelope, PreviewError> {
    let message = input
        .strip_suffix("\r\n")
        .or_else(|| input.strip_suffix('\n'))
        .or_else(|| input.strip_suffix('\r'))
        .unwrap_or(input);
    if message.len() > MAX_EXPLORER_MESSAGE_BYTES {
        return Err(PreviewError::LimitExceeded("Explorer message cap"));
    }
    let envelope: ExplorerEnvelope = serde_json::from_str(message.trim())
        .map_err(|error| PreviewError::InvalidData(format!("Explorer IPC: {error}")))?;
    validate_envelope(&envelope)?;
    Ok(envelope)
}

fn validate_envelope(envelope: &ExplorerEnvelope) -> Result<(), PreviewError> {
    if envelope.version != EXPLORER_IPC_VERSION {
        return Err(PreviewError::InvalidData(format!(
            "unsupported Explorer IPC version {}",
            envelope.version
        )));
    }
    let (request_id, generation) = match &envelope.request {
        ExplorerRequest::Open {
            request_id,
            generation,
            ..
        }
        | ExplorerRequest::Navigate {
            request_id,
            generation,
            ..
        }
        | ExplorerRequest::Empty {
            request_id,
            generation,
        }
        | ExplorerRequest::Cancel {
            request_id,
            generation,
        }
        | ExplorerRequest::Close {
            request_id,
            generation,
        }
        | ExplorerRequest::Error {
            request_id,
            generation,
            ..
        } => (*request_id, *generation),
    };
    if request_id == 0 || generation == 0 {
        return Err(PreviewError::InvalidData(
            "Explorer request IDs and generations must be positive".to_string(),
        ));
    }
    match &envelope.request {
        ExplorerRequest::Open { file, .. } | ExplorerRequest::Navigate { file, .. }
            if !file.path.is_absolute() =>
        {
            Err(PreviewError::InvalidData(
                "Explorer file paths must be absolute".to_string(),
            ))
        }
        ExplorerRequest::Error { message, .. } if message.len() > 512 => Err(
            PreviewError::InvalidData("Explorer error message exceeds 512 bytes".to_string()),
        ),
        _ => Ok(()),
    }
}

fn system_time_millis(time: std::time::SystemTime) -> Result<i64, PreviewError> {
    let nanos = match time.duration_since(UNIX_EPOCH) {
        Ok(duration) => i128::try_from(duration.as_nanos()),
        Err(error) => i128::try_from(error.duration().as_nanos()).map(i128::saturating_neg),
    }
    .map_err(|_| PreviewError::InvalidData("file timestamp is out of range".to_string()))?;
    i64::try_from(nanos.div_euclid(1_000_000))
        .map_err(|_| PreviewError::InvalidData("file timestamp is out of range".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open_json(version: u32) -> String {
        serde_json::to_string(&ExplorerEnvelope {
            version,
            request: ExplorerRequest::Open {
                request_id: 1,
                generation: 2,
                file: FileIdentity {
                    path: std::env::temp_dir().join("a.txt"),
                    size: 3,
                    modified_unix_ms: 4,
                },
            },
        })
        .unwrap()
    }

    #[test]
    fn versioned_open_round_trip_and_validation() {
        let envelope = parse_explorer_message(&open_json(1)).unwrap();
        assert_eq!(envelope.version, 1);
        assert!(matches!(
            envelope.request,
            ExplorerRequest::Open { generation: 2, .. }
        ));
        assert!(parse_explorer_message(&open_json(2)).is_err());
        assert!(parse_explorer_message("{}").is_err());
        assert!(parse_explorer_message(
            &open_json(1).replace("\"request_id\":1", "\"request_id\":0")
        )
        .is_err());
    }

    #[test]
    fn message_cap_and_unknown_fields_fail_closed() {
        let oversized = format!("\"{}\"", "x".repeat(MAX_EXPLORER_MESSAGE_BYTES));
        assert!(matches!(
            parse_explorer_message(&oversized),
            Err(PreviewError::LimitExceeded("Explorer message cap"))
        ));
        let padded = format!("{}{}", " ".repeat(MAX_EXPLORER_MESSAGE_BYTES), open_json(1));
        assert!(matches!(
            parse_explorer_message(&padded),
            Err(PreviewError::LimitExceeded("Explorer message cap"))
        ));
        let unknown = open_json(1).replace("\"version\":1", "\"version\":1,\"extra\":true");
        assert!(parse_explorer_message(&unknown).is_err());
    }

    #[test]
    fn preview_events_use_the_same_version() {
        let envelope = PreviewEnvelope::new(PreviewEvent::Navigate {
            request_id: 7,
            generation: 8,
            direction: NavigationDirection::Next,
        });
        let json = envelope.to_json().unwrap();
        assert!(json.contains("\"version\":1"));
        assert!(json.contains("\"type\":\"navigate\""));
        assert!(json.contains("\"direction\":\"next\""));
    }
}
