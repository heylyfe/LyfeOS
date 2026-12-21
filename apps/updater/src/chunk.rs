use std::error::Error;
use std::fmt;
use std::io::{self, Read};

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChunkedData {
    pub size: u64,
    pub sha256: String,
    pub chunks: Vec<ChunkDescriptor>,
}

pub fn chunk_bytes(bytes: &[u8], params: ChunkParams) -> Result<Vec<ChunkDescriptor>, ChunkError> {
    let mut chunker = Chunker::new(params)?;
    chunker.update(bytes);
    Ok(chunker.finish().chunks)
}

pub(crate) fn chunk_reader(
    mut reader: impl Read,
    params: ChunkParams,
) -> Result<ChunkedData, ChunkError> {
    let mut chunker = Chunker::new(params)?;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        chunker.update(&buffer[..read]);
    }
    Ok(chunker.finish())
}

struct Chunker {
    params: ChunkParams,
    mask: u64,
    gear_hash: u64,
    size: u64,
    chunk_start: u64,
    chunk_hasher: Sha256,
    whole_hasher: Sha256,
    chunks: Vec<ChunkDescriptor>,
}

impl Chunker {
    fn new(params: ChunkParams) -> Result<Self, ChunkError> {
        params.validate()?;
        Ok(Self {
            params,
            mask: (params.avg_size - 1) as u64,
            gear_hash: 0,
            size: 0,
            chunk_start: 0,
            chunk_hasher: Sha256::new(),
            whole_hasher: Sha256::new(),
            chunks: Vec::new(),
        })
    }

    fn update(&mut self, input: &[u8]) {
        self.whole_hasher.update(input);
        let mut consumed = 0usize;
        for (index, byte) in input.iter().enumerate() {
            self.gear_hash = self
                .gear_hash
                .wrapping_shl(1)
                .wrapping_add(GEAR[*byte as usize]);
            let end = self.size + index as u64 + 1;
            let length = end - self.chunk_start;
            if length >= self.params.max_size as u64
                || (length >= self.params.min_size as u64 && self.gear_hash & self.mask == 0)
            {
                self.chunk_hasher.update(&input[consumed..=index]);
                self.finish_chunk(end);
                consumed = index + 1;
            }
        }
        if consumed < input.len() {
            self.chunk_hasher.update(&input[consumed..]);
        }
        self.size += input.len() as u64;
    }

    fn finish_chunk(&mut self, end: u64) {
        self.chunks.push(ChunkDescriptor {
            offset: self.chunk_start,
            length: end - self.chunk_start,
            sha256: hex::encode(self.chunk_hasher.clone().finalize()),
        });
        self.chunk_start = end;
        self.gear_hash = 0;
        self.chunk_hasher = Sha256::new();
    }

    fn finish(mut self) -> ChunkedData {
        if self.chunk_start < self.size {
            self.finish_chunk(self.size);
        }
        ChunkedData {
            size: self.size,
            sha256: hex::encode(self.whole_hasher.finalize()),
            chunks: self.chunks,
        }
    }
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

impl From<io::Error> for ChunkError {
    fn from(error: io::Error) -> Self {
        Self::new(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::io;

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

    struct TinyReader<'a> {
        bytes: &'a [u8],
        offset: usize,
    }

    impl Read for TinyReader<'_> {
        fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
            let length = output.len().min(7).min(self.bytes.len() - self.offset);
            output[..length].copy_from_slice(&self.bytes[self.offset..self.offset + length]);
            self.offset += length;
            Ok(length)
        }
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
    fn streaming_matches_one_shot_chunking_and_hashing() {
        let bytes = sample();
        let streamed = chunk_reader(
            TinyReader {
                bytes: &bytes,
                offset: 0,
            },
            params(),
        )
        .unwrap();
        assert_eq!(streamed.chunks, chunk_bytes(&bytes, params()).unwrap());
        assert_eq!(streamed.size, bytes.len() as u64);
        assert_eq!(streamed.sha256, hex::encode(Sha256::digest(&bytes)));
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
