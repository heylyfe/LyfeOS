use std::path::{Component, Path};

use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

use crate::error::UpdateError;

pub const MANIFEST_FORMAT: &str = "app-release-v1";
pub const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
const MAX_FILES: usize = 4096;
const MAX_PATH_BYTES: usize = 1024;
const MAX_URL_BYTES: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedRelease {
    pub manifest: ReleaseManifest,
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseManifest {
    pub format: String,
    pub application: String,
    pub version: Version,
    pub files: Vec<ReleaseFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseFile {
    pub path: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone)]
pub struct VerifiedRelease {
    signed: SignedRelease,
    release_id: String,
}

impl VerifiedRelease {
    pub fn manifest(&self) -> &ReleaseManifest {
        &self.signed.manifest
    }

    pub fn signed(&self) -> &SignedRelease {
        &self.signed
    }

    pub fn release_id(&self) -> &str {
        &self.release_id
    }

    pub(crate) fn encode(&self) -> Result<Vec<u8>, UpdateError> {
        serde_json::to_vec(&self.signed)
            .map_err(|error| UpdateError::InvalidManifest(error.to_string()))
    }
}

pub fn verify_release(
    bytes: &[u8],
    verifying_key: &VerifyingKey,
    expected_application: &str,
) -> Result<VerifiedRelease, UpdateError> {
    if bytes.is_empty() || bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(UpdateError::InvalidManifest(format!(
            "envelope size must be between 1 and {MAX_MANIFEST_BYTES} bytes"
        )));
    }
    if expected_application.trim().is_empty() {
        return Err(UpdateError::InvalidManifest(
            "expected application name is empty".to_string(),
        ));
    }

    let signed: SignedRelease = serde_json::from_slice(bytes)
        .map_err(|error| UpdateError::InvalidManifest(error.to_string()))?;
    let canonical_envelope = serde_json::to_vec(&signed)
        .map_err(|error| UpdateError::InvalidManifest(error.to_string()))?;
    if canonical_envelope != bytes {
        return Err(UpdateError::InvalidManifest(
            "envelope is not canonical JSON".to_string(),
        ));
    }

    validate_manifest(&signed.manifest, expected_application)?;
    let signature_bytes =
        decode_hex::<64>(&signed.signature).map_err(|_| UpdateError::InvalidSignature)?;
    let signature =
        Signature::from_slice(&signature_bytes).map_err(|_| UpdateError::InvalidSignature)?;
    let canonical_manifest = serde_json::to_vec(&signed.manifest)
        .map_err(|error| UpdateError::InvalidManifest(error.to_string()))?;
    verifying_key
        .verify_strict(&canonical_manifest, &signature)
        .map_err(|_| UpdateError::InvalidSignature)?;

    let release_id = hex::encode(Sha256::digest(&canonical_manifest));
    Ok(VerifiedRelease { signed, release_id })
}

pub(crate) fn decode_sha256(value: &str) -> Result<[u8; 32], UpdateError> {
    decode_hex(value).map_err(UpdateError::InvalidManifest)
}

pub(crate) fn validate_https_url(value: &str) -> Result<(), String> {
    if value.is_empty() || value.len() > MAX_URL_BYTES || value.chars().any(char::is_control) {
        return Err("URL is empty, too long, or contains control characters".to_string());
    }
    let parsed = Url::parse(value).map_err(|error| error.to_string())?;
    if parsed.scheme() != "https" {
        return Err("URL scheme must be https".to_string());
    }
    if parsed.host_str().is_none() {
        return Err("URL has no host".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("URL credentials are not allowed".to_string());
    }
    Ok(())
}

fn validate_manifest(
    manifest: &ReleaseManifest,
    expected_application: &str,
) -> Result<(), UpdateError> {
    if manifest.format != MANIFEST_FORMAT {
        return Err(UpdateError::InvalidManifest(format!(
            "unsupported format {}",
            manifest.format
        )));
    }
    if manifest.application.trim().is_empty() || manifest.application != expected_application {
        return Err(UpdateError::InvalidManifest(
            "application name does not match the pinned application".to_string(),
        ));
    }
    if manifest.files.is_empty() || manifest.files.len() > MAX_FILES {
        return Err(UpdateError::InvalidManifest(format!(
            "file count must be between 1 and {MAX_FILES}"
        )));
    }

    let mut total_bytes = 0u64;
    for (index, file) in manifest.files.iter().enumerate() {
        validate_payload_path(&file.path)?;
        validate_https_url(&file.url).map_err(|error| {
            UpdateError::InvalidManifest(format!("invalid URL for {}: {error}", file.path))
        })?;
        decode_sha256(&file.sha256)?;
        total_bytes = total_bytes.checked_add(file.size).ok_or_else(|| {
            UpdateError::InvalidManifest("aggregate payload size overflows u64".to_string())
        })?;
        if index > 0 && manifest.files[index - 1].path >= file.path {
            return Err(UpdateError::InvalidManifest(
                "file paths must be unique and strictly sorted".to_string(),
            ));
        }
    }
    Ok(())
}

pub(crate) fn validate_payload_path(value: &str) -> Result<(), UpdateError> {
    let invalid = |reason: &str| {
        UpdateError::InvalidManifest(format!("invalid payload path {value:?}: {reason}"))
    };
    if value.is_empty() || value.len() > MAX_PATH_BYTES {
        return Err(invalid("path is empty or too long"));
    }
    if value.contains('\\') || value.contains('\0') || value.chars().any(char::is_control) {
        return Err(invalid(
            "backslashes and control characters are not allowed",
        ));
    }

    let path = Path::new(value);
    if path.is_absolute() {
        return Err(invalid("absolute paths are not allowed"));
    }
    for component in path.components() {
        if !matches!(component, Component::Normal(_)) {
            return Err(invalid("only normal relative components are allowed"));
        }
    }
    for segment in value.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(invalid("empty and parent components are not allowed"));
        }
        if segment.contains(':') || segment.ends_with(' ') || segment.ends_with('.') {
            return Err(invalid("Windows path normalization is ambiguous"));
        }
        let base = segment
            .split('.')
            .next()
            .unwrap_or(segment)
            .to_ascii_uppercase();
        if matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (base.len() == 4
                && (base.starts_with("COM") || base.starts_with("LPT"))
                && matches!(base.as_bytes()[3], b'1'..=b'9'))
        {
            return Err(invalid("Windows device names are not allowed"));
        }
    }
    Ok(())
}

fn decode_hex<const N: usize>(value: &str) -> Result<[u8; N], String> {
    if value.len() != N * 2
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(format!("expected {} lowercase hex characters", N * 2));
    }
    let decoded = hex::decode(value).map_err(|error| error.to_string())?;
    decoded
        .try_into()
        .map_err(|_| format!("expected {N} decoded bytes"))
}
