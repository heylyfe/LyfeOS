use std::error::Error;
use std::fmt;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const CHUNK_ALGORITHM: &str = "updater-cdc-v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChunkParams {
    pub min_size: usize,
    pub avg_size: usize,
    pub max_size: usize,
}

impl ChunkParams {
    pub fn validate(self) -> Result<(), ChunkError> {
        if self.min_size == 0
            || self.avg_size < self.min_size
            || self.max_size < self.avg_size
            || !self.avg_size.is_power_of_two()
            || self.max_size > 16 * 1024 * 1024
        {
            return Err(ChunkError::new(
                "chunk sizes require 0 < min <= avg <= max <= 16 MiB and a power-of-two avg",
            ));
        }
        Ok(())
    }
}

impl Default for ChunkParams {
    fn default() -> Self {
        Self {
            min_size: 64 * 1024,
            avg_size: 256 * 1024,
            max_size: 1024 * 1024,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChunkDescriptor {
    pub offset: u64,
    pub length: u64,
    pub sha256: String,
}

pub fn chunk_bytes(bytes: &[u8], params: ChunkParams) -> Result<Vec<ChunkDescriptor>, ChunkError> {
    params.validate()?;
    let mut chunks = Vec::new();
    let mut start = 0usize;
    let mut hash = 0u64;
    let mask = (params.avg_size - 1) as u64;
    for (index, byte) in bytes.iter().enumerate() {
        hash = hash.wrapping_shl(1).wrapping_add(GEAR[*byte as usize]);
        let length = index + 1 - start;
        if length >= params.max_size || (length >= params.min_size && hash & mask == 0) {
            push_chunk(&mut chunks, bytes, start, index + 1);
            start = index + 1;
            hash = 0;
        }
    }
    if start < bytes.len() {
        push_chunk(&mut chunks, bytes, start, bytes.len());
    }
    Ok(chunks)
}

fn push_chunk(chunks: &mut Vec<ChunkDescriptor>, bytes: &[u8], start: usize, end: usize) {
    chunks.push(ChunkDescriptor {
        offset: start as u64,
        length: (end - start) as u64,
        sha256: hex::encode(Sha256::digest(&bytes[start..end])),
    });
}

const fn gear_table() -> [u64; 256] {
    let mut table = [0u64; 256];
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut index = 0usize;
    while index < table.len() {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        table[index] = state.wrapping_mul(0x2545_f491_4f6c_dd1d);
        index += 1;
    }
    table
}

const GEAR: [u64; 256] = gear_table();

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkError {
    message: String,
}

impl ChunkError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for ChunkError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for ChunkError {}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn params() -> ChunkParams {
        ChunkParams {
            min_size: 64,
            avg_size: 256,
            max_size: 1024,
        }
    }

    fn sample() -> Vec<u8> {
        (0..8192)
            .map(|index| ((index * 31 + index / 7) % 251) as u8)
            .collect()
    }

    #[test]
    fn chunking_is_deterministic_and_bounded() {
        let bytes = sample();
        let first = chunk_bytes(&bytes, params()).unwrap();
        let second = chunk_bytes(&bytes, params()).unwrap();
        assert_eq!(first, second);
        assert!(first.len() > 1);
        let mut offset = 0;
        for chunk in first {
            assert_eq!(chunk.offset, offset);
            assert!(chunk.length <= 1024);
            assert_eq!(
                chunk.sha256,
                hex::encode(Sha256::digest(
                    &bytes[chunk.offset as usize..(chunk.offset + chunk.length) as usize]
                ))
            );
            offset += chunk.length;
        }
        assert_eq!(offset, bytes.len() as u64);
    }

    #[test]
    fn inserted_bytes_preserve_some_content_defined_chunks() {
        let original = sample();
        let mut changed = original.clone();
        changed.splice(1000..1000, [9; 17]);
        let before = chunk_bytes(&original, params()).unwrap();
        let after = chunk_bytes(&changed, params()).unwrap();
        let before_hashes: BTreeSet<&str> =
            before.iter().map(|chunk| chunk.sha256.as_str()).collect();
        let reused = after
            .iter()
            .filter(|chunk| before_hashes.contains(chunk.sha256.as_str()))
            .count();
        assert!(reused > 0, "no chunks were reused");
        assert!(reused < after.len());
    }

    #[test]
    fn invalid_params_and_empty_input_are_explicit() {
        assert!(chunk_bytes(&[], params()).unwrap().is_empty());
        assert!(chunk_bytes(
            &[1],
            ChunkParams {
                min_size: 0,
                avg_size: 0,
                max_size: 0,
            },
        )
        .is_err());
    }
}
