use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::XChaCha20Poly1305;
use rand::rngs::OsRng;
use rand::RngCore;
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;
use zeroize::Zeroizing;

use crate::history::{History, HistoryError};
use crate::pins::{PinBundle, PinError, PinStore};

const MAGIC: &[u8; 8] = b"CLIPHST1";
const HISTORY_AAD: &[u8] = b"CLIPHST1\0HISTORY";
const PINS_AAD: &[u8] = b"CLIPHST1\0PINS";
const EXPORT_AAD: &[u8] = b"CLIPHST1\0EXPORT";
const SALT_BYTES: usize = 16;
const NONCE_BYTES: usize = 24;
const KEY_BYTES: usize = 32;
const TAG_BYTES: usize = 16;

#[derive(Debug)]
pub struct LoadedHistory {
    pub history: History,
    pub encrypted: bool,
}

#[derive(Debug)]
pub struct LoadedPins {
    pub pins: PinStore,
    pub encrypted: bool,
}

#[derive(Debug)]
pub struct Storage {
    path: PathBuf,
}

#[derive(Debug)]
pub struct PinStorage {
    path: PathBuf,
}

#[derive(Debug)]
pub enum StorageError {
    Io {
        operation: &'static str,
        source: std::io::Error,
    },
    Json(serde_json::Error),
    History(HistoryError),
    Pins(PinError),
    EncryptionRequired,
    InvalidPassphrase(&'static str),
    EncryptionFailed,
    DecryptionFailed,
    InvalidFormat(&'static str),
    InvalidPath(&'static str),
}

impl Display for StorageError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io { operation, source } => write!(formatter, "could not {operation}: {source}"),
            Self::Json(source) => write!(formatter, "could not decode JSON: {source}"),
            Self::History(source) => write!(formatter, "{source}"),
            Self::Pins(source) => write!(formatter, "{source}"),
            Self::EncryptionRequired => write!(formatter, "an encryption passphrase is required"),
            Self::InvalidPassphrase(message) => write!(formatter, "invalid passphrase: {message}"),
            Self::EncryptionFailed => write!(formatter, "could not encrypt data"),
            Self::DecryptionFailed => {
                write!(
                    formatter,
                    "could not decrypt data; check the passphrase and file integrity"
                )
            }
            Self::InvalidFormat(message) => write!(formatter, "invalid file: {message}"),
            Self::InvalidPath(message) => write!(formatter, "invalid local path: {message}"),
        }
    }
}

impl Error for StorageError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Json(source) => Some(source),
            Self::History(source) => Some(source),
            Self::Pins(source) => Some(source),
            _ => None,
        }
    }
}

impl From<serde_json::Error> for StorageError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

impl From<HistoryError> for StorageError {
    fn from(error: HistoryError) -> Self {
        Self::History(error)
    }
}

impl From<PinError> for StorageError {
    fn from(error: PinError) -> Self {
        Self::Pins(error)
    }
}

impl Storage {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_encrypted(&self) -> Result<bool, StorageError> {
        is_encrypted(&self.path)
    }

    pub fn load(&self, passphrase: Option<&str>) -> Result<LoadedHistory, StorageError> {
        let (bytes, encrypted) = read_encoded(&self.path, passphrase, HISTORY_AAD, Some(MAGIC))?;
        let history = serde_json::from_slice::<History>(&bytes)?;
        history.validate()?;
        Ok(LoadedHistory { history, encrypted })
    }

    pub fn save(&self, history: &History, passphrase: Option<&str>) -> Result<(), StorageError> {
        history.validate()?;
        let plaintext = Zeroizing::new(serde_json::to_vec(history)?);
        write_encoded(&self.path, &plaintext, passphrase, HISTORY_AAD)
    }

    pub fn clear(&self) -> Result<bool, StorageError> {
        clear_file(&self.path)
    }

    fn atomic_write(&self, bytes: &[u8]) -> Result<(), StorageError> {
        atomic_write(&self.path, bytes)
    }
}

impl PinStorage {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_encrypted(&self) -> Result<bool, StorageError> {
        is_encrypted(&self.path)
    }

    pub fn load(&self, passphrase: Option<&str>) -> Result<LoadedPins, StorageError> {
        let (bytes, encrypted) = read_encoded(&self.path, passphrase, PINS_AAD, None)?;
        let pins = serde_json::from_slice::<PinStore>(&bytes)?;
        pins.validate()?;
        Ok(LoadedPins { pins, encrypted })
    }

    pub fn save(&self, pins: &PinStore, passphrase: Option<&str>) -> Result<(), StorageError> {
        pins.validate()?;
        let plaintext = Zeroizing::new(serde_json::to_vec(pins)?);
        write_encoded(&self.path, &plaintext, passphrase, PINS_AAD)
    }

    pub fn clear(&self) -> Result<bool, StorageError> {
        clear_file(&self.path)
    }
}

pub fn export_pin_bundle(
    bundle: &PinBundle,
    path: &Path,
    passphrase: Option<&str>,
) -> Result<(), StorageError> {
    validate_exchange_path(path)?;
    let plaintext = Zeroizing::new(serde_json::to_vec(bundle)?);
    write_encoded(path, &plaintext, passphrase, EXPORT_AAD)
}

pub fn import_pin_bundle(path: &Path, passphrase: Option<&str>) -> Result<PinBundle, StorageError> {
    validate_exchange_path(path)?;
    let (bytes, _) = read_encoded(path, passphrase, EXPORT_AAD, None)?;
    let bundle = serde_json::from_slice::<PinBundle>(&bytes)?;
    if bundle.format_version != 1 {
        return Err(PinError::InvalidBundle("unsupported bundle version").into());
    }
    Ok(bundle)
}

pub fn default_history_path() -> PathBuf {
    default_data_file("CLIPBOARD_HISTORY_FILE", "history.json")
}

pub fn default_pins_path() -> PathBuf {
    default_data_file("CLIPBOARD_PINS_FILE", "pins.json")
}

fn default_data_file(environment_variable: &str, file_name: &str) -> PathBuf {
    if let Some(path) = std::env::var_os(environment_variable).filter(|path| !path.is_empty()) {
        return PathBuf::from(path);
    }
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")));
    base.unwrap_or_else(|| PathBuf::from("."))
        .join("Clipboard")
        .join(file_name)
}

fn is_encrypted(path: &Path) -> Result<bool, StorageError> {
    let mut file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(source) => {
            return Err(StorageError::Io {
                operation: "open file",
                source,
            })
        }
    };
    let mut prefix = [0_u8; MAGIC.len()];
    let mut read = 0;
    while read < prefix.len() {
        match std::io::Read::read(&mut file, &mut prefix[read..]) {
            Ok(0) => break,
            Ok(count) => read += count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(source) => {
                return Err(StorageError::Io {
                    operation: "read file",
                    source,
                })
            }
        }
    }
    Ok(read == prefix.len() && &prefix == MAGIC)
}

fn read_encoded(
    path: &Path,
    passphrase: Option<&str>,
    aad: &[u8],
    legacy_aad: Option<&[u8]>,
) -> Result<(Zeroizing<Vec<u8>>, bool), StorageError> {
    let bytes = Zeroizing::new(fs::read(path).map_err(|source| StorageError::Io {
        operation: "read file",
        source,
    })?);
    if !bytes.starts_with(MAGIC) {
        return Ok((bytes, false));
    }
    let passphrase = passphrase.ok_or(StorageError::EncryptionRequired)?;
    let plaintext = match decrypt(&bytes, passphrase, aad) {
        Ok(plaintext) => plaintext,
        Err(first_error) => {
            if let Some(legacy_aad) = legacy_aad {
                decrypt(&bytes, passphrase, legacy_aad).map_err(|_| first_error)?
            } else {
                return Err(first_error);
            }
        }
    };
    Ok((Zeroizing::new(plaintext), true))
}

fn write_encoded(
    path: &Path,
    plaintext: &[u8],
    passphrase: Option<&str>,
    aad: &[u8],
) -> Result<(), StorageError> {
    let storage = Storage::new(path);
    match passphrase {
        Some(passphrase) => {
            let output = Zeroizing::new(encrypt(plaintext, passphrase, aad)?);
            storage.atomic_write(&output)
        }
        None => storage.atomic_write(plaintext),
    }
}

fn clear_file(path: &Path) -> Result<bool, StorageError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(source) => Err(StorageError::Io {
            operation: "remove file",
            source,
        }),
    }
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), StorageError> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|source| StorageError::Io {
        operation: "create parent directory",
        source,
    })?;
    let mut temporary = NamedTempFile::new_in(parent).map_err(|source| StorageError::Io {
        operation: "create temporary file",
        source,
    })?;
    temporary
        .write_all(bytes)
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|source| StorageError::Io {
            operation: "write temporary file",
            source,
        })?;
    temporary.persist(path).map_err(|error| StorageError::Io {
        operation: "replace file",
        source: error.error,
    })?;
    #[cfg(unix)]
    fs::File::open(parent)
        .and_then(|directory| directory.sync_all())
        .map_err(|source| StorageError::Io {
            operation: "sync parent directory",
            source,
        })?;
    Ok(())
}

fn validate_exchange_path(path: &Path) -> Result<(), StorageError> {
    let path = path.to_string_lossy();
    if path.contains("://") || path.starts_with("\\\\") || path.starts_with("//") {
        return Err(StorageError::InvalidPath(
            "URLs, UNC paths, and device paths are not allowed",
        ));
    }
    Ok(())
}

fn encrypt(plaintext: &[u8], passphrase: &str, aad: &[u8]) -> Result<Vec<u8>, StorageError> {
    validate_passphrase(passphrase)?;
    let mut salt = [0_u8; SALT_BYTES];
    let mut nonce = [0_u8; NONCE_BYTES];
    OsRng
        .try_fill_bytes(&mut salt)
        .and_then(|()| OsRng.try_fill_bytes(&mut nonce))
        .map_err(|_| StorageError::EncryptionFailed)?;
    let mut key = Zeroizing::new([0_u8; KEY_BYTES]);
    derive_key(passphrase.as_bytes(), &salt, &mut key)
        .map_err(|_| StorageError::EncryptionFailed)?;
    let cipher = XChaCha20Poly1305::new((&*key).into());
    let ciphertext = cipher
        .encrypt(
            (&nonce).into(),
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| StorageError::EncryptionFailed)?;
    let mut output = Vec::with_capacity(MAGIC.len() + SALT_BYTES + NONCE_BYTES + ciphertext.len());
    output.extend_from_slice(MAGIC);
    output.extend_from_slice(&salt);
    output.extend_from_slice(&nonce);
    output.extend_from_slice(&ciphertext);
    Ok(output)
}

fn decrypt(bytes: &[u8], passphrase: &str, aad: &[u8]) -> Result<Vec<u8>, StorageError> {
    validate_passphrase(passphrase)?;
    let header_bytes = MAGIC.len() + SALT_BYTES + NONCE_BYTES;
    if bytes.len() < header_bytes + TAG_BYTES {
        return Err(StorageError::InvalidFormat("encrypted file is truncated"));
    }
    let salt_start = MAGIC.len();
    let nonce_start = salt_start + SALT_BYTES;
    let ciphertext_start = nonce_start + NONCE_BYTES;
    let salt = &bytes[salt_start..nonce_start];
    let nonce = &bytes[nonce_start..ciphertext_start];
    let mut key = Zeroizing::new([0_u8; KEY_BYTES]);
    derive_key(passphrase.as_bytes(), salt, &mut key)
        .map_err(|_| StorageError::DecryptionFailed)?;
    let cipher = XChaCha20Poly1305::new((&*key).into());
    cipher
        .decrypt(
            nonce.into(),
            Payload {
                msg: &bytes[ciphertext_start..],
                aad,
            },
        )
        .map_err(|_| StorageError::DecryptionFailed)
}

fn derive_key(
    passphrase: &[u8],
    salt: &[u8],
    key: &mut [u8; KEY_BYTES],
) -> Result<(), argon2::Error> {
    let params = Params::new(19 * 1024, 2, 1, Some(KEY_BYTES)).expect("valid Argon2 parameters");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(passphrase, salt, key)
}

fn validate_passphrase(passphrase: &str) -> Result<(), StorageError> {
    let length = passphrase.chars().count();
    if !(12..=1024).contains(&length) {
        return Err(StorageError::InvalidPassphrase(
            "use between 12 and 1024 characters",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_history_encryption_remains_readable() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("history.json");
        let mut history = History::default();
        history.capture("legacy".to_string(), None, 1_000).unwrap();
        let plaintext = Zeroizing::new(serde_json::to_vec(&history).unwrap());
        let encrypted = encrypt(&plaintext, "correct horse battery staple", MAGIC).unwrap();
        fs::write(&path, encrypted).unwrap();
        let loaded = Storage::new(&path)
            .load(Some("correct horse battery staple"))
            .unwrap();
        assert_eq!(loaded.history.entries()[0].text(), Some("legacy"));
    }
}
