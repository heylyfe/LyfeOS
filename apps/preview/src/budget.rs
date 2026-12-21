use crate::PreviewError;
use std::io::Read;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub(crate) struct Deadline {
    start: Instant,
    timeout: Duration,
}

impl Deadline {
    pub(crate) fn new(timeout: Duration) -> Self {
        Self {
            start: Instant::now(),
            timeout,
        }
    }

    pub(crate) fn check(&self) -> Result<(), PreviewError> {
        if self.start.elapsed() >= self.timeout {
            Err(PreviewError::Timeout)
        } else {
            Ok(())
        }
    }

    pub(crate) fn remaining(&self) -> Duration {
        self.timeout.saturating_sub(self.start.elapsed())
    }
}

pub(crate) fn read_bounded(
    mut reader: impl Read,
    limit: usize,
    deadline: &Deadline,
) -> Result<Vec<u8>, PreviewError> {
    let mut output = Vec::new();
    let mut buffer = [0_u8; 8192];

    loop {
        deadline.check()?;
        if output.len() == limit {
            let mut extra = [0_u8; 1];
            let count = reader.read(&mut extra)?;
            deadline.check()?;
            if count == 0 {
                return Ok(output);
            }
            return Err(PreviewError::InputTooLarge { limit });
        }

        let remaining = limit - output.len();
        let requested = remaining.min(buffer.len());
        let count = reader.read(&mut buffer[..requested])?;
        deadline.check()?;
        if count == 0 {
            return Ok(output);
        }
        output.extend_from_slice(&buffer[..count]);
    }
}
