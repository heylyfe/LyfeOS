use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::chunk::{chunk_bytes, ChunkParams, CHUNK_ALGORITHM};
use crate::error::DownloadError;
use crate::manifest::{decode_sha256, validate_https_url, validate_payload_path, VerifiedRelease};
use crate::ReleaseSource;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeltaChunk {
    pub offset: u64,
    pub length: u64,
    pub sha256: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeltaFile {
    pub path: String,
    pub algorithm: String,
    pub params: ChunkParams,
    pub size: u64,
    pub sha256: String,
    pub full_url: String,
    pub chunks: Vec<DeltaChunk>,
}

impl DeltaFile {
    #[cfg(test)]
    pub fn from_bytes(path: &str, bytes: &[u8], params: ChunkParams) -> Result<Self, DeltaError> {
        params
            .validate()
            .map_err(|error| DeltaError::new(error.to_string()))?;
        let url = format!("https://releases.test/{path}");
        let chunks = chunk_bytes(bytes, params)
            .map_err(|error| DeltaError::new(error.to_string()))?
            .into_iter()
            .map(|chunk| DeltaChunk {
                offset: chunk.offset,
                length: chunk.length,
                sha256: chunk.sha256,
                url: url.clone(),
            })
            .collect();
        Ok(Self {
            path: path.to_string(),
            algorithm: CHUNK_ALGORITHM.to_string(),
            params,
            size: bytes.len() as u64,
            sha256: hex::encode(Sha256::digest(bytes)),
            full_url: url,
            chunks,
        })
    }
}

pub const DELTA_FORMAT: &str = "app-delta-v1";
pub const MAX_DELTA_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_DELTA_CHUNKS: usize = 65_536;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeltaManifest {
    pub format: String,
    pub release_id: String,
    pub application: String,
    pub version: Version,
    pub files: Vec<DeltaFile>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedDelta {
    pub delta: DeltaManifest,
    pub signature: String,
}

#[derive(Clone, Debug)]
pub struct VerifiedDelta {
    manifest: DeltaManifest,
}

impl VerifiedDelta {
    pub fn manifest(&self) -> &DeltaManifest {
        &self.manifest
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OldFile {
    pub path: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedChunk {
    pub offset: u64,
    pub length: u64,
    pub sha256: String,
    pub url: String,
    pub old_offset: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilePlan {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    pub full_url: String,
    pub reuse_whole: bool,
    pub fallback_full: bool,
    pub chunks: Vec<PlannedChunk>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeltaPlan {
    pub files: Vec<FilePlan>,
}

pub fn plan_delta(old_files: &[OldFile], delta: &VerifiedDelta) -> Result<DeltaPlan, DeltaError> {
    let new_files = &delta.manifest.files;
    let mut old_paths = BTreeSet::new();
    for file in old_files {
        validate_payload_path(&file.path).map_err(|error| DeltaError::new(error.to_string()))?;
        if !old_paths.insert(file.path.as_str()) {
            return Err(DeltaError::new(format!("duplicate old path {}", file.path)));
        }
    }
    let mut new_paths = BTreeSet::new();
    for file in new_files {
        validate_delta_file(file)?;
        if !new_paths.insert(file.path.as_str()) {
            return Err(DeltaError::new(format!("duplicate new path {}", file.path)));
        }
    }
    let old: BTreeMap<&str, &OldFile> = old_files
        .iter()
        .map(|file| (file.path.as_str(), file))
        .collect();
    let mut files = Vec::new();
    for new_file in new_files {
        let old_file = old.get(new_file.path.as_str()).copied();
        if let Some(old_file) = old_file {
            if old_file.bytes.len() as u64 == new_file.size
                && hex::encode(Sha256::digest(&old_file.bytes)) == new_file.sha256
            {
                files.push(FilePlan {
                    path: new_file.path.clone(),
                    size: new_file.size,
                    sha256: new_file.sha256.clone(),
                    full_url: new_file.full_url.clone(),
                    reuse_whole: true,
                    fallback_full: false,
                    chunks: Vec::new(),
                });
                continue;
            }
        }

        let old_chunks = match old_file {
            Some(old_file) => chunk_bytes(&old_file.bytes, new_file.params)
                .map_err(|error| DeltaError::new(error.to_string()))?,
            None => Vec::new(),
        };
        let old_offsets: BTreeMap<(&str, u64), u64> = old_chunks
            .iter()
            .map(|chunk| ((chunk.sha256.as_str(), chunk.length), chunk.offset))
            .collect();
        let mut chunks = Vec::new();
        let mut download_bytes = 0u64;
        for chunk in &new_file.chunks {
            let old_offset = old_offsets
                .get(&(chunk.sha256.as_str(), chunk.length))
                .copied();
            if old_offset.is_none() {
                download_bytes = download_bytes.saturating_add(chunk.length);
            }
            chunks.push(PlannedChunk {
                offset: chunk.offset,
                length: chunk.length,
                sha256: chunk.sha256.clone(),
                url: chunk.url.clone(),
                old_offset,
            });
        }
        let fallback_full =
            new_file.size > 0 && (new_file.chunks.is_empty() || download_bytes >= new_file.size);
        files.push(FilePlan {
            path: new_file.path.clone(),
            size: new_file.size,
            sha256: new_file.sha256.clone(),
            full_url: new_file.full_url.clone(),
            reuse_whole: false,
            fallback_full,
            chunks: if fallback_full { Vec::new() } else { chunks },
        });
    }
    Ok(DeltaPlan { files })
}

fn validate_delta_file(file: &DeltaFile) -> Result<(), DeltaError> {
    validate_payload_path(&file.path).map_err(|error| DeltaError::new(error.to_string()))?;
    if file.algorithm != CHUNK_ALGORITHM {
        return Err(DeltaError::new("unsupported delta chunk algorithm"));
    }
    file.params
        .validate()
        .map_err(|error| DeltaError::new(error.to_string()))?;
    decode_sha256(&file.sha256).map_err(|error| DeltaError::new(error.to_string()))?;
    validate_https_url(&file.full_url).map_err(DeltaError::new)?;
    let mut expected_offset = 0u64;
    for chunk in &file.chunks {
        if chunk.offset != expected_offset
            || chunk.length == 0
            || chunk.length > file.params.max_size as u64
        {
            return Err(DeltaError::new(format!(
                "invalid chunk boundaries for {}",
                file.path
            )));
        }
        decode_sha256(&chunk.sha256).map_err(|error| DeltaError::new(error.to_string()))?;
        validate_https_url(&chunk.url).map_err(DeltaError::new)?;
        expected_offset = expected_offset
            .checked_add(chunk.length)
            .ok_or_else(|| DeltaError::new("chunk offset overflow"))?;
    }
    if expected_offset != file.size {
        return Err(DeltaError::new(format!(
            "chunks do not cover the signed size of {}",
            file.path
        )));
    }
    Ok(())
}

pub fn verify_delta(
    bytes: &[u8],
    verifying_key: &VerifyingKey,
    full_release: &VerifiedRelease,
) -> Result<VerifiedDelta, DeltaError> {
    if bytes.is_empty() || bytes.len() > MAX_DELTA_BYTES {
        return Err(DeltaError::new("invalid delta sidecar size"));
    }
    let signed: SignedDelta =
        serde_json::from_slice(bytes).map_err(|error| DeltaError::new(error.to_string()))?;
    if serde_json::to_vec(&signed).map_err(|error| DeltaError::new(error.to_string()))? != bytes {
        return Err(DeltaError::new("delta sidecar is not canonical JSON"));
    }
    let canonical =
        serde_json::to_vec(&signed.delta).map_err(|error| DeltaError::new(error.to_string()))?;
    let signature_bytes = decode_hex::<64>(&signed.signature)?;
    let signature = Signature::from_slice(&signature_bytes)
        .map_err(|error| DeltaError::new(error.to_string()))?;
    verifying_key
        .verify_strict(&canonical, &signature)
        .map_err(|_| DeltaError::new("delta signature verification failed"))?;

    let delta = signed.delta;
    let full = full_release.manifest();
    if delta.format != DELTA_FORMAT {
        return Err(DeltaError::new("unsupported delta format"));
    }
    if delta.release_id != full_release.release_id()
        || delta.application != full.application
        || delta.version != full.version
    {
        return Err(DeltaError::new(
            "delta sidecar is not bound to the full release",
        ));
    }
    if delta.files.is_empty() || delta.files.len() != full.files.len() {
        return Err(DeltaError::new(
            "delta file set does not match the full release",
        ));
    }
    let mut total_chunks = 0usize;
    let mut previous_path: Option<&str> = None;
    for (delta_file, full_file) in delta.files.iter().zip(&full.files) {
        validate_delta_file(delta_file)?;
        if previous_path.is_some_and(|previous| previous >= delta_file.path.as_str()) {
            return Err(DeltaError::new(
                "delta files must be unique and strictly sorted",
            ));
        }
        previous_path = Some(&delta_file.path);
        if delta_file.path != full_file.path
            || delta_file.size != full_file.size
            || delta_file.sha256 != full_file.sha256
            || delta_file.full_url != full_file.url
        {
            return Err(DeltaError::new(format!(
                "delta metadata differs for {}",
                full_file.path
            )));
        }
        total_chunks = total_chunks
            .checked_add(delta_file.chunks.len())
            .ok_or_else(|| DeltaError::new("delta chunk count overflow"))?;
        if total_chunks > MAX_DELTA_CHUNKS {
            return Err(DeltaError::new("delta sidecar has too many chunks"));
        }
    }
    Ok(VerifiedDelta { manifest: delta })
}

fn validate_file_plan(file: &FilePlan) -> Result<(), DeltaError> {
    validate_payload_path(&file.path).map_err(|error| DeltaError::new(error.to_string()))?;
    decode_sha256(&file.sha256).map_err(|error| DeltaError::new(error.to_string()))?;
    validate_https_url(&file.full_url).map_err(DeltaError::new)?;
    let mut expected_offset = 0u64;
    for chunk in &file.chunks {
        if chunk.offset != expected_offset || chunk.length == 0 {
            return Err(DeltaError::new("invalid planned chunk boundaries"));
        }
        decode_sha256(&chunk.sha256).map_err(|error| DeltaError::new(error.to_string()))?;
        validate_https_url(&chunk.url).map_err(DeltaError::new)?;
        expected_offset = expected_offset
            .checked_add(chunk.length)
            .ok_or_else(|| DeltaError::new("planned chunk offset overflow"))?;
    }
    if !file.reuse_whole && !file.fallback_full && expected_offset != file.size {
        return Err(DeltaError::new("planned chunks do not cover the file"));
    }
    Ok(())
}

pub trait RangeSource {
    fn fetch_range(
        &mut self,
        url: &str,
        offset: u64,
        length: u64,
        output: &mut dyn Write,
    ) -> Result<(), DownloadError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DownloadOptions {
    fallback_on_error: bool,
    attempts: u32,
}

impl DownloadOptions {
    pub fn new(fallback_on_error: bool, attempts: u32) -> Self {
        Self {
            fallback_on_error,
            attempts: attempts.clamp(1, 4),
        }
    }
}

impl Default for DownloadOptions {
    fn default() -> Self {
        Self {
            fallback_on_error: true,
            attempts: 2,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DownloadReport {
    pub downloaded_bytes: u64,
    pub reused_bytes: u64,
    pub full_fallbacks: Vec<String>,
}

pub fn download_files(
    plan: &DeltaPlan,
    old_files: &[OldFile],
    output_root: &Path,
    cache_root: &Path,
    range: &mut dyn RangeSource,
    full: &mut dyn ReleaseSource,
    options: DownloadOptions,
) -> Result<DownloadReport, DeltaError> {
    ensure_real_dir(output_root)?;
    ensure_real_dir(cache_root)?;
    let mut old_paths = BTreeSet::new();
    for file in old_files {
        if !old_paths.insert(file.path.as_str()) {
            return Err(DeltaError::new(format!("duplicate old path {}", file.path)));
        }
    }
    let mut planned_paths = BTreeSet::new();
    for file in &plan.files {
        validate_file_plan(file)?;
        if !planned_paths.insert(file.path.as_str()) {
            return Err(DeltaError::new(format!(
                "duplicate planned path {}",
                file.path
            )));
        }
    }
    let old: BTreeMap<&str, &OldFile> = old_files
        .iter()
        .map(|file| (file.path.as_str(), file))
        .collect();
    let mut report = DownloadReport::default();
    for file in &plan.files {
        if reuse_verified_output(file, output_root, &mut report)? {
            continue;
        }
        let result = if file.reuse_whole {
            reuse_whole_file(file, &old, output_root, &mut report)
        } else if file.fallback_full {
            let result = download_full_file(file, output_root, full, &mut report);
            if result.is_ok() {
                report.full_fallbacks.push(file.path.clone());
            }
            result
        } else {
            download_chunked_file(
                file,
                &old,
                output_root,
                cache_root,
                range,
                options,
                &mut report,
            )
        };
        if let Err(error) = result {
            if options.fallback_on_error && !file.fallback_full && !file.reuse_whole {
                download_full_file(file, output_root, full, &mut report)?;
                report.full_fallbacks.push(file.path.clone());
            } else {
                return Err(error);
            }
        }
    }
    Ok(report)
}

fn reuse_verified_output(
    file: &FilePlan,
    output_root: &Path,
    report: &mut DownloadReport,
) -> Result<bool, DeltaError> {
    let output = output_path(output_root, &file.path);
    let metadata = match fs::symlink_metadata(&output) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(DeltaError::new(error.to_string())),
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(DeltaError::new("existing output is not a regular file"));
    }
    let mut input = fs::File::open(&output).map_err(|error| DeltaError::new(error.to_string()))?;
    let mut hasher = Sha256::new();
    let mut size = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = input
            .read(&mut buffer)
            .map_err(|error| DeltaError::new(error.to_string()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        size = size
            .checked_add(read as u64)
            .ok_or_else(|| DeltaError::new("existing output size overflow"))?;
    }
    if size != file.size || hex::encode(hasher.finalize()) != file.sha256 {
        return Err(DeltaError::new(format!(
            "existing output failed verification for {}",
            file.path
        )));
    }
    report.reused_bytes = report.reused_bytes.saturating_add(size);
    Ok(true)
}

fn reuse_whole_file(
    file: &FilePlan,
    old: &BTreeMap<&str, &OldFile>,
    output_root: &Path,
    report: &mut DownloadReport,
) -> Result<(), DeltaError> {
    let old_file = old
        .get(file.path.as_str())
        .ok_or_else(|| DeltaError::new("whole-file reuse source is missing"))?;
    if old_file.bytes.len() as u64 != file.size
        || hex::encode(Sha256::digest(&old_file.bytes)) != file.sha256
    {
        return Err(DeltaError::new("whole-file reuse hash mismatch"));
    }
    let output = output_path(output_root, &file.path);
    write_atomic(&output, &old_file.bytes)?;
    report.reused_bytes = report.reused_bytes.saturating_add(file.size);
    Ok(())
}

fn download_chunked_file(
    file: &FilePlan,
    old: &BTreeMap<&str, &OldFile>,
    output_root: &Path,
    cache_root: &Path,
    range: &mut dyn RangeSource,
    options: DownloadOptions,
    report: &mut DownloadReport,
) -> Result<(), DeltaError> {
    for chunk in &file.chunks {
        let cache = cache_root.join(format!("{}.chunk", chunk.sha256));
        if read_cache(&cache, chunk.length, &chunk.sha256)?.is_some() {
            report.reused_bytes = report.reused_bytes.saturating_add(chunk.length);
            continue;
        }
        if let Some(old_offset) = chunk.old_offset {
            let old_file = old
                .get(file.path.as_str())
                .ok_or_else(|| DeltaError::new("old chunk source is missing"))?;
            let start = usize::try_from(old_offset)
                .map_err(|_| DeltaError::new("old chunk offset is too large"))?;
            let length = usize::try_from(chunk.length)
                .map_err(|_| DeltaError::new("chunk length is too large"))?;
            let bytes = old_file
                .bytes
                .get(start..start.saturating_add(length))
                .ok_or_else(|| DeltaError::new("old chunk range is out of bounds"))?;
            if hex::encode(Sha256::digest(bytes)) != chunk.sha256 {
                return Err(DeltaError::new("old chunk hash mismatch"));
            }
            write_atomic(&cache, bytes)?;
            report.reused_bytes = report.reused_bytes.saturating_add(chunk.length);
            continue;
        }
        download_chunk(chunk, cache_root, range, options, report)?;
    }
    assemble_file(file, output_root, cache_root)
}

fn download_chunk(
    chunk: &PlannedChunk,
    cache_root: &Path,
    range: &mut dyn RangeSource,
    options: DownloadOptions,
    report: &mut DownloadReport,
) -> Result<(), DeltaError> {
    let cache = cache_root.join(format!("{}.chunk", chunk.sha256));
    let part = cache_root.join(format!("{}.part", chunk.sha256));
    let mut last_error = None;
    for _ in 0..options.attempts {
        let _ = fs::remove_file(&part);
        let result = (|| {
            let output = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&part)
                .map_err(|error| DeltaError::new(error.to_string()))?;
            let mut writer = VerifiedWriter::new(output, chunk.length);
            range
                .fetch_range(&chunk.url, chunk.offset, chunk.length, &mut writer)
                .map_err(|error| DeltaError::new(error.to_string()))?;
            writer
                .inner
                .sync_all()
                .map_err(|error| DeltaError::new(error.to_string()))?;
            if writer.written != chunk.length {
                return Err(DeltaError::new(format!(
                    "chunk size mismatch: expected {}, found {}",
                    chunk.length, writer.written
                )));
            }
            let actual = hex::encode(writer.hasher.clone().finalize());
            if actual != chunk.sha256 {
                return Err(DeltaError::new(format!(
                    "chunk hash mismatch: expected {}, found {actual}",
                    chunk.sha256
                )));
            }
            drop(writer);
            if cache.exists() {
                fs::remove_file(&cache).map_err(|error| DeltaError::new(error.to_string()))?;
            }
            fs::rename(&part, &cache).map_err(|error| DeltaError::new(error.to_string()))?;
            Ok(())
        })();
        match result {
            Ok(()) => {
                report.downloaded_bytes = report.downloaded_bytes.saturating_add(chunk.length);
                return Ok(());
            }
            Err(error) => {
                let _ = fs::remove_file(&part);
                last_error = Some(error);
            }
        }
    }
    Err(last_error.unwrap_or_else(|| DeltaError::new("chunk download failed")))
}

fn assemble_file(file: &FilePlan, output_root: &Path, cache_root: &Path) -> Result<(), DeltaError> {
    let output = output_path(output_root, &file.path);
    if let Some(parent) = output.parent() {
        ensure_real_dir(parent)?;
    }
    let temporary = output.with_file_name(format!(".{}.assembling", file.sha256));
    let _ = fs::remove_file(&temporary);
    let result = (|| {
        let output_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|error| DeltaError::new(error.to_string()))?;
        let mut writer = VerifiedWriter::new(output_file, file.size);
        for chunk in &file.chunks {
            let cache = cache_root.join(format!("{}.chunk", chunk.sha256));
            let bytes = read_cache(&cache, chunk.length, &chunk.sha256)?
                .ok_or_else(|| DeltaError::new("verified chunk cache is missing"))?;
            writer
                .write_all(&bytes)
                .map_err(|error| DeltaError::new(error.to_string()))?;
        }
        if writer.written != file.size {
            return Err(DeltaError::new("assembled file size mismatch"));
        }
        let actual = hex::encode(writer.hasher.clone().finalize());
        if actual != file.sha256 {
            return Err(DeltaError::new(format!(
                "assembled file hash mismatch: expected {}, found {actual}",
                file.sha256
            )));
        }
        writer
            .inner
            .sync_all()
            .map_err(|error| DeltaError::new(error.to_string()))?;
        drop(writer);
        if output.exists() {
            return Err(DeltaError::new("refusing to overwrite an existing output"));
        }
        fs::rename(&temporary, &output).map_err(|error| DeltaError::new(error.to_string()))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn download_full_file(
    file: &FilePlan,
    output_root: &Path,
    full: &mut dyn ReleaseSource,
    report: &mut DownloadReport,
) -> Result<(), DeltaError> {
    let output = output_path(output_root, &file.path);
    if let Some(parent) = output.parent() {
        ensure_real_dir(parent)?;
    }
    let temporary = output.with_file_name(format!(".{}.full-part", file.sha256));
    let _ = fs::remove_file(&temporary);
    let result = (|| {
        let output_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|error| DeltaError::new(error.to_string()))?;
        let mut writer = VerifiedWriter::new(output_file, file.size);
        full.fetch(&file.full_url, &mut writer)
            .map_err(|error| DeltaError::new(error.to_string()))?;
        if writer.written != file.size {
            return Err(DeltaError::new("full download size mismatch"));
        }
        let actual = hex::encode(writer.hasher.clone().finalize());
        if actual != file.sha256 {
            return Err(DeltaError::new("full download hash mismatch"));
        }
        writer
            .inner
            .sync_all()
            .map_err(|error| DeltaError::new(error.to_string()))?;
        drop(writer);
        if output.exists() {
            return Err(DeltaError::new("refusing to overwrite an existing output"));
        }
        fs::rename(&temporary, &output).map_err(|error| DeltaError::new(error.to_string()))?;
        report.downloaded_bytes = report.downloaded_bytes.saturating_add(file.size);
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn read_cache(path: &Path, length: u64, sha256: &str) -> Result<Option<Vec<u8>>, DeltaError> {
    match fs::read(path) {
        Ok(bytes) => {
            if bytes.len() as u64 == length && hex::encode(Sha256::digest(&bytes)) == sha256 {
                Ok(Some(bytes))
            } else {
                fs::remove_file(path).map_err(|error| DeltaError::new(error.to_string()))?;
                Ok(None)
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(DeltaError::new(error.to_string())),
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), DeltaError> {
    if let Some(parent) = path.parent() {
        ensure_real_dir(parent)?;
    }
    if path.exists() {
        return Err(DeltaError::new("refusing to overwrite an existing file"));
    }
    let temporary = path.with_extension("tmp");
    let _ = fs::remove_file(&temporary);
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|error| DeltaError::new(error.to_string()))?;
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|error| DeltaError::new(error.to_string()))?;
        fs::rename(&temporary, path).map_err(|error| DeltaError::new(error.to_string()))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn output_path(root: &Path, relative: &str) -> PathBuf {
    relative
        .split('/')
        .fold(root.to_path_buf(), |path, segment| path.join(segment))
}

fn ensure_real_dir(path: &Path) -> Result<(), DeltaError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => Err(
            DeltaError::new("download directory is not a real directory"),
        ),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            fs::create_dir_all(path).map_err(|error| DeltaError::new(error.to_string()))?;
            ensure_real_dir(path)
        }
        Err(error) => Err(DeltaError::new(error.to_string())),
    }
}

struct VerifiedWriter<W> {
    inner: W,
    written: u64,
    limit: u64,
    hasher: Sha256,
}

impl<W> VerifiedWriter<W> {
    fn new(inner: W, limit: u64) -> Self {
        Self {
            inner,
            written: 0,
            limit,
            hasher: Sha256::new(),
        }
    }
}

impl<W: Write> Write for VerifiedWriter<W> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        if buffer.len() as u64 > self.limit.saturating_sub(self.written) {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "download exceeds the signed size",
            ));
        }
        let written = self.inner.write(buffer)?;
        self.hasher.update(&buffer[..written]);
        self.written += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn decode_hex<const N: usize>(value: &str) -> Result<[u8; N], DeltaError> {
    if value.len() != N * 2
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(DeltaError::new("invalid lowercase hex value"));
    }
    let bytes = hex::decode(value).map_err(|error| DeltaError::new(error.to_string()))?;
    bytes
        .try_into()
        .map_err(|_| DeltaError::new("invalid hex length"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeltaError {
    message: String,
}

impl DeltaError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for DeltaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for DeltaError {}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use ed25519_dalek::{Signature, Signer, SigningKey};
    use rand_core::{OsRng, RngCore};

    use super::*;
    use crate::manifest::{
        verify_release, ReleaseFile, ReleaseManifest, SignedRelease, MANIFEST_FORMAT,
    };

    #[derive(Clone, Default)]
    struct FakeRange {
        bytes: Arc<Mutex<Vec<u8>>>,
        calls: Arc<Mutex<Vec<(String, u64, u64)>>>,
        fail_call: Arc<Mutex<Option<usize>>>,
    }

    impl FakeRange {
        fn new(bytes: Vec<u8>) -> Self {
            Self {
                bytes: Arc::new(Mutex::new(bytes)),
                ..Self::default()
            }
        }

        fn fail_at(&self, call: usize) {
            *self.fail_call.lock().unwrap() = Some(call);
        }

        fn calls(&self) -> Vec<(String, u64, u64)> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl RangeSource for FakeRange {
        fn fetch_range(
            &mut self,
            url: &str,
            offset: u64,
            length: u64,
            output: &mut dyn Write,
        ) -> Result<(), DownloadError> {
            let mut calls = self.calls.lock().unwrap();
            calls.push((url.to_string(), offset, length));
            if self.fail_call.lock().unwrap().as_ref() == Some(&calls.len()) {
                return Err(DownloadError::new("injected interrupted range"));
            }
            drop(calls);
            let bytes = self.bytes.lock().unwrap();
            let start = offset as usize;
            let end = start + length as usize;
            output
                .write_all(
                    bytes
                        .get(start..end)
                        .ok_or_else(|| DownloadError::new("bad range"))?,
                )
                .map_err(DownloadError::from)
        }
    }

    #[derive(Clone, Default)]
    struct FakeFull {
        bytes: Arc<Mutex<Vec<u8>>>,
        calls: Arc<Mutex<usize>>,
    }

    impl FakeFull {
        fn new(bytes: Vec<u8>) -> Self {
            Self {
                bytes: Arc::new(Mutex::new(bytes)),
                calls: Arc::new(Mutex::new(0)),
            }
        }

        fn calls(&self) -> usize {
            *self.calls.lock().unwrap()
        }
    }

    impl ReleaseSource for FakeFull {
        fn fetch(&mut self, _url: &str, output: &mut dyn Write) -> Result<(), DownloadError> {
            *self.calls.lock().unwrap() += 1;
            output
                .write_all(&self.bytes.lock().unwrap())
                .map_err(DownloadError::from)
        }
    }

    fn verified_delta(file: DeltaFile) -> VerifiedDelta {
        delta_fixture(file).0
    }

    fn delta_fixture(file: DeltaFile) -> (VerifiedDelta, VerifiedRelease, SigningKey, Vec<u8>) {
        delta_fixture_for_files(vec![file])
    }

    fn delta_fixture_for_files(
        mut files: Vec<DeltaFile>,
    ) -> (VerifiedDelta, VerifiedRelease, SigningKey, Vec<u8>) {
        files.sort_by(|left, right| left.path.cmp(&right.path));
        let mut secret = [0u8; 32];
        OsRng.fill_bytes(&mut secret);
        let signing = SigningKey::from_bytes(&secret);
        let full_manifest = ReleaseManifest {
            format: MANIFEST_FORMAT.to_string(),
            application: "Example".to_string(),
            version: Version::new(2, 0, 0),
            files: files
                .iter()
                .map(|file| ReleaseFile {
                    path: file.path.clone(),
                    url: file.full_url.clone(),
                    size: file.size,
                    sha256: file.sha256.clone(),
                })
                .collect(),
        };
        let full_canonical = serde_json::to_vec(&full_manifest).unwrap();
        let full_signature: Signature = signing.sign(&full_canonical);
        let full_signed = SignedRelease {
            manifest: full_manifest,
            signature: hex::encode(full_signature.to_bytes()),
        };
        let full_bytes = serde_json::to_vec(&full_signed).unwrap();
        let full = verify_release(&full_bytes, &signing.verifying_key(), "Example").unwrap();
        let delta = DeltaManifest {
            format: DELTA_FORMAT.to_string(),
            release_id: full.release_id().to_string(),
            application: full.manifest().application.clone(),
            version: full.manifest().version.clone(),
            files,
        };
        let canonical = serde_json::to_vec(&delta).unwrap();
        let signature: Signature = signing.sign(&canonical);
        let envelope = SignedDelta {
            delta,
            signature: hex::encode(signature.to_bytes()),
        };
        let bytes = serde_json::to_vec(&envelope).unwrap();
        let verified = verify_delta(&bytes, &signing.verifying_key(), &full).unwrap();
        (verified, full, signing, bytes)
    }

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

    fn changed_sample() -> Vec<u8> {
        let mut bytes = sample();
        bytes.splice(1000..1000, [9; 17]);
        bytes.splice(5000..5000, [7; 23]);
        bytes
    }

    fn missing_chunks(plan: &DeltaPlan) -> usize {
        plan.files
            .iter()
            .flat_map(|file| &file.chunks)
            .filter(|chunk| chunk.old_offset.is_none())
            .count()
    }

    #[test]
    fn download_options_are_bounded() {
        assert_eq!(DownloadOptions::new(true, 0).attempts, 1);
        assert_eq!(DownloadOptions::new(true, u32::MAX).attempts, 4);
        let defaults = DownloadOptions::default();
        assert!(defaults.fallback_on_error);
        assert_eq!(defaults.attempts, 2);
    }

    #[test]
    fn delta_sidecar_rejects_tampering_and_unsigned_metadata() {
        let file = DeltaFile::from_bytes("app.bin", &changed_sample(), params()).unwrap();
        let (_verified, full, signing, bytes) = delta_fixture(file);
        let mut envelope: SignedDelta = serde_json::from_slice(&bytes).unwrap();
        envelope.delta.files[0].chunks[0].sha256 = "0".repeat(64);
        let tampered = serde_json::to_vec(&envelope).unwrap();
        assert!(verify_delta(&tampered, &signing.verifying_key(), &full).is_err());
        let unsigned = serde_json::to_vec(&envelope.delta).unwrap();
        assert!(verify_delta(&unsigned, &signing.verifying_key(), &full).is_err());
    }

    #[test]
    fn interrupted_delta_resumes_from_verified_completed_chunks() {
        let old = OldFile {
            path: "app.bin".to_string(),
            bytes: sample(),
        };
        let new_bytes = changed_sample();
        let new_file = DeltaFile::from_bytes("app.bin", &new_bytes, params()).unwrap();
        let plan = plan_delta(std::slice::from_ref(&old), &verified_delta(new_file)).unwrap();
        let missing = missing_chunks(&plan);
        assert!(missing >= 2);
        assert!(missing < plan.files[0].chunks.len());
        let temporary = tempfile::tempdir().unwrap();
        let output = temporary.path().join("output");
        let cache = temporary.path().join("cache");
        let mut range = FakeRange::new(new_bytes.clone());
        range.fail_at(2);
        let mut full = FakeFull::new(new_bytes.clone());
        let options = DownloadOptions::new(false, 1);

        assert!(download_files(
            &plan,
            std::slice::from_ref(&old),
            &output,
            &cache,
            &mut range,
            &mut full,
            options,
        )
        .is_err());
        let calls_after_failure = range.calls().len();
        assert_eq!(calls_after_failure, 2);
        *range.fail_call.lock().unwrap() = None;

        download_files(
            &plan,
            &[old],
            &output,
            &cache,
            &mut range,
            &mut full,
            options,
        )
        .unwrap();

        assert_eq!(range.calls().len(), missing + 1);
        assert_eq!(fs::read(output.join("app.bin")).unwrap(), new_bytes);
        assert_eq!(full.calls(), 0);
    }

    #[test]
    fn corrupt_cache_is_discarded_and_downloaded_again() {
        let old = OldFile {
            path: "app.bin".to_string(),
            bytes: sample(),
        };
        let new_bytes = changed_sample();
        let new_file = DeltaFile::from_bytes("app.bin", &new_bytes, params()).unwrap();
        let plan = plan_delta(std::slice::from_ref(&old), &verified_delta(new_file)).unwrap();
        let temporary = tempfile::tempdir().unwrap();
        let output = temporary.path().join("output");
        let cache = temporary.path().join("cache");
        let mut range = FakeRange::new(new_bytes.clone());
        let mut full = FakeFull::new(new_bytes.clone());
        let options = DownloadOptions::new(false, 1);
        download_files(
            &plan,
            std::slice::from_ref(&old),
            &output,
            &cache,
            &mut range,
            &mut full,
            options,
        )
        .unwrap();
        let downloaded = plan.files[0]
            .chunks
            .iter()
            .find(|chunk| chunk.old_offset.is_none())
            .unwrap();
        fs::write(
            cache.join(format!("{}.chunk", downloaded.sha256)),
            b"corrupt",
        )
        .unwrap();
        fs::remove_file(output.join("app.bin")).unwrap();
        let calls_before = range.calls().len();

        download_files(
            &plan,
            &[old],
            &output,
            &cache,
            &mut range,
            &mut full,
            options,
        )
        .unwrap();

        assert_eq!(range.calls().len(), calls_before + 1);
        assert_eq!(range.calls().last().unwrap().1, downloaded.offset);
        assert_eq!(fs::read(output.join("app.bin")).unwrap(), new_bytes);
    }

    #[test]
    fn retry_and_full_fallback_never_accept_bad_hashes() {
        let old = OldFile {
            path: "app.bin".to_string(),
            bytes: sample(),
        };
        let new_bytes = changed_sample();
        let new_file = DeltaFile::from_bytes("app.bin", &new_bytes, params()).unwrap();
        let plan = plan_delta(std::slice::from_ref(&old), &verified_delta(new_file)).unwrap();
        let temporary = tempfile::tempdir().unwrap();
        let output = temporary.path().join("output");
        let cache = temporary.path().join("cache");
        let mut range = FakeRange::new(new_bytes.clone());
        range.fail_at(1);
        let mut full = FakeFull::new(new_bytes.clone());

        download_files(
            &plan,
            std::slice::from_ref(&old),
            &output,
            &cache,
            &mut range,
            &mut full,
            DownloadOptions::new(false, 2),
        )
        .unwrap();
        assert_eq!(range.calls().len(), missing_chunks(&plan) + 1);
        assert_eq!(fs::read(output.join("app.bin")).unwrap(), new_bytes);

        let fallback_output = temporary.path().join("fallback");
        let fallback_cache = temporary.path().join("fallback-cache");
        let mut failing_range = FakeRange::new(new_bytes.clone());
        failing_range.fail_at(1);
        let mut full = FakeFull::new(new_bytes.clone());
        let report = download_files(
            &plan,
            std::slice::from_ref(&old),
            &fallback_output,
            &fallback_cache,
            &mut failing_range,
            &mut full,
            DownloadOptions::new(true, 1),
        )
        .unwrap();
        assert_eq!(report.full_fallbacks, vec!["app.bin"]);
        assert_eq!(full.calls(), 1);
        assert_eq!(
            fs::read(fallback_output.join("app.bin")).unwrap(),
            new_bytes
        );

        let bad_output = temporary.path().join("bad");
        let bad_cache = temporary.path().join("bad-cache");
        let mut failing_range = FakeRange::new(new_bytes.clone());
        failing_range.fail_at(1);
        let mut bad_full = FakeFull::new(vec![0; new_bytes.len()]);
        assert!(download_files(
            &plan,
            &[old],
            &bad_output,
            &bad_cache,
            &mut failing_range,
            &mut bad_full,
            DownloadOptions::new(true, 1),
        )
        .is_err());
        assert!(!bad_output.join("app.bin").exists());
    }

    #[test]
    fn resume_skips_a_verified_output_completed_before_interruption() {
        let old = OldFile {
            path: "b.bin".to_string(),
            bytes: sample(),
        };
        let new_bytes = changed_sample();
        let files = vec![
            DeltaFile::from_bytes("a.bin", &new_bytes, params()).unwrap(),
            DeltaFile::from_bytes("b.bin", &new_bytes, params()).unwrap(),
        ];
        let verified = delta_fixture_for_files(files).0;
        let plan = plan_delta(std::slice::from_ref(&old), &verified).unwrap();
        assert!(plan.files[0].fallback_full);
        assert!(!plan.files[1].fallback_full);
        let missing = missing_chunks(&plan);
        assert!(missing > 0);
        let temporary = tempfile::tempdir().unwrap();
        let output = temporary.path().join("output");
        let cache = temporary.path().join("cache");
        let mut range = FakeRange::new(new_bytes.clone());
        range.fail_at(1);
        let mut full = FakeFull::new(new_bytes.clone());
        let options = DownloadOptions::new(false, 1);

        assert!(download_files(
            &plan,
            std::slice::from_ref(&old),
            &output,
            &cache,
            &mut range,
            &mut full,
            options,
        )
        .is_err());
        assert_eq!(fs::read(output.join("a.bin")).unwrap(), new_bytes);
        assert!(!output.join("b.bin").exists());
        *range.fail_call.lock().unwrap() = None;

        let report = download_files(
            &plan,
            std::slice::from_ref(&old),
            &output,
            &cache,
            &mut range,
            &mut full,
            options,
        )
        .unwrap();

        assert_eq!(full.calls(), 1);
        assert_eq!(range.calls().len(), missing + 1);
        assert!(report.reused_bytes >= plan.files[0].size);
        assert_eq!(fs::read(output.join("a.bin")).unwrap(), new_bytes);
        assert_eq!(fs::read(output.join("b.bin")).unwrap(), new_bytes);
    }

    #[test]
    fn unchanged_file_reuses_old_bytes_without_network() {
        let bytes = sample();
        let old = OldFile {
            path: "app.bin".to_string(),
            bytes: bytes.clone(),
        };
        let new_file = DeltaFile::from_bytes("app.bin", &bytes, params()).unwrap();
        let plan = plan_delta(std::slice::from_ref(&old), &verified_delta(new_file)).unwrap();
        assert!(plan.files[0].reuse_whole);
        let temporary = tempfile::tempdir().unwrap();
        let mut range = FakeRange::new(bytes.clone());
        let mut full = FakeFull::new(bytes.clone());

        let report = download_files(
            &plan,
            &[old],
            &temporary.path().join("output"),
            &temporary.path().join("cache"),
            &mut range,
            &mut full,
            DownloadOptions::default(),
        )
        .unwrap();

        assert_eq!(report.reused_bytes, bytes.len() as u64);
        assert_eq!(report.downloaded_bytes, 0);
        assert!(range.calls().is_empty());
        assert_eq!(full.calls(), 0);
        assert_eq!(
            fs::read(temporary.path().join("output/app.bin")).unwrap(),
            bytes
        );
    }
}
