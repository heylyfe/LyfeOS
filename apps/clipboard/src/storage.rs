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

const MAGIC: &[u8; 8] = b"CLIPHST1";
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
pub struct Storage {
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
    EncryptionRequired,
    InvalidPassphrase(&'static str),
    EncryptionFailed,
    DecryptionFailed,
    InvalidFormat(&'static str),
}

impl Display for StorageError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io { operation, source } => {
                write!(formatter, "could not {operation}: {source}")
            }
            Self::Json(source) => write!(formatter, "could not decode history JSON: {source}"),
            Self::History(source) => write!(formatter, "{source}"),
            Self::EncryptionRequired => write!(formatter, "an encryption passphrase is required"),
            Self::InvalidPassphrase(message) => write!(formatter, "invalid passphrase: {message}"),
            Self::EncryptionFailed => write!(formatter, "could not encrypt history"),
            Self::DecryptionFailed => {
                write!(
                    formatter,
                    "could not decrypt history; check the passphrase and file integrity"
                )
            }
            Self::InvalidFormat(message) => write!(formatter, "invalid history file: {message}"),
        }
    }
}

impl Error for StorageError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Json(source) => Some(source),
            Self::History(source) => Some(source),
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

impl Storage {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_encrypted(&self) -> Result<bool, StorageError> {
        let mut file = match fs::File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(source) => {
                return Err(StorageError::Io {
                    operation: "open history file",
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
                        operation: "read history file",
                        source,
                    })
                }
            }
        }
        Ok(read == prefix.len() && &prefix == MAGIC)
    }

    pub fn load(&self, passphrase: Option<&str>) -> Result<LoadedHistory, StorageError> {
        let bytes = Zeroizing::new(fs::read(&self.path).map_err(|source| StorageError::Io {
            operation: "read history file",
            source,
        })?);
        if bytes.starts_with(MAGIC) {
            let passphrase = passphrase.ok_or(StorageError::EncryptionRequired)?;
            let plaintext = Zeroizing::new(decrypt(&bytes, passphrase)?);
            let history = serde_json::from_slice::<History>(&plaintext)?;
            history.validate()?;
            Ok(LoadedHistory {
                history,
                encrypted: true,
            })
        } else {
            let history = serde_json::from_slice::<History>(&bytes)?;
            history.validate()?;
            Ok(LoadedHistory {
                history,
                encrypted: false,
            })
        }
    }

    pub fn save(&self, history: &History, passphrase: Option<&str>) -> Result<(), StorageError> {
        history.validate()?;
        let plaintext = Zeroizing::new(serde_json::to_vec(history)?);
        match passphrase {
            Some(passphrase) => {
                let output = Zeroizing::new(encrypt(&plaintext, passphrase)?);
                self.atomic_write(&output)
            }
            None => self.atomic_write(&plaintext),
        }
    }

    pub fn clear(&self) -> Result<bool, StorageError> {
        match fs::remove_file(&self.path) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(source) => Err(StorageError::Io {
                operation: "remove history file",
                source,
            }),
        }
    }

    fn atomic_write(&self, bytes: &[u8]) -> Result<(), StorageError> {
        let parent = self
            .path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(|source| StorageError::Io {
            operation: "create history directory",
            source,
        })?;
        let mut temporary = NamedTempFile::new_in(parent).map_err(|source| StorageError::Io {
            operation: "create temporary history file",
            source,
        })?;
        temporary
            .write_all(bytes)
            .and_then(|()| temporary.as_file().sync_all())
            .map_err(|source| StorageError::Io {
                operation: "write temporary history file",
                source,
            })?;
        temporary
            .persist(&self.path)
            .map_err(|error| StorageError::Io {
                operation: "replace history file",
                source: error.error,
            })?;
        #[cfg(unix)]
        fs::File::open(parent)
            .and_then(|directory| directory.sync_all())
            .map_err(|source| StorageError::Io {
                operation: "sync history directory",
                source,
            })?;
        Ok(())
    }
}

pub fn default_history_path() -> PathBuf {
    if let Some(path) = std::env::var_os("CLIPBOARD_HISTORY_FILE").filter(|path| !path.is_empty()) {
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
        .join("history.json")
}

fn encrypt(plaintext: &[u8], passphrase: &str) -> Result<Vec<u8>, StorageError> {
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
                aad: MAGIC,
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

fn decrypt(bytes: &[u8], passphrase: &str) -> Result<Vec<u8>, StorageError> {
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
                aad: MAGIC,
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
