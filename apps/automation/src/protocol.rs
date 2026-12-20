use crate::{Action, ActionError, ActionOutput};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

pub const WORKER_PROTOCOL_VERSION: u32 = 1;
pub const MAX_WORKER_MESSAGE_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct WorkerRequest {
    pub version: u32,
    pub action: Action,
}

impl WorkerRequest {
    pub fn new(action: Action) -> Self {
        Self {
            version: WORKER_PROTOCOL_VERSION,
            action,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum WorkerResponse {
    Succeeded(ActionOutput),
    Failed(String),
}

impl WorkerResponse {
    pub fn into_result(self) -> Result<ActionOutput, ActionError> {
        match self {
            Self::Succeeded(output) => Ok(output),
            Self::Failed(message) => Err(ActionError::new(message)),
        }
    }
}

pub fn read_request(reader: impl Read) -> Result<WorkerRequest, ActionError> {
    let request: WorkerRequest =
        serde_json::from_reader(reader.take((MAX_WORKER_MESSAGE_BYTES + 1) as u64))?;
    if request.version != WORKER_PROTOCOL_VERSION {
        return Err(ActionError::new(format!(
            "Unsupported worker protocol version {}",
            request.version
        )));
    }
    Ok(request)
}

pub fn write_request(mut writer: impl Write, request: &WorkerRequest) -> Result<(), ActionError> {
    serde_json::to_writer(&mut writer, request)?;
    writer.write_all(b"\n")?;
    writer.flush()?;
    Ok(())
}

pub fn write_response(
    mut writer: impl Write,
    response: &WorkerResponse,
) -> Result<(), ActionError> {
    serde_json::to_writer(&mut writer, response)?;
    writer.write_all(b"\n")?;
    writer.flush()?;
    Ok(())
}

pub fn read_response(mut reader: impl Read) -> Result<WorkerResponse, ActionError> {
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 1024];
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        for byte in &buffer[..count] {
            if *byte == b'\n' {
                return serde_json::from_slice(&bytes).map_err(ActionError::from);
            }
            bytes.push(*byte);
            if bytes.len() > MAX_WORKER_MESSAGE_BYTES {
                return Err(ActionError::new(
                    "Worker response exceeds the protocol limit",
                ));
            }
        }
    }
    serde_json::from_slice(&bytes).map_err(ActionError::from)
}
