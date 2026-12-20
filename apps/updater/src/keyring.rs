use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const KEY_RING_FORMAT: &str = "app-key-ring-v1";
pub const MAX_KEY_RING_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyRing {
    pub format: String,
    pub sequence: u64,
    pub recovery_required: bool,
    pub rotation_public_key: String,
    pub release_keys: Vec<KeyRecord>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyRecord {
    pub key_id: String,
    pub public_key: String,
    pub status: KeyStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyStatus {
    Active,
    Revoked,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedKeyRing {
    pub ring: KeyRing,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation_signature: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovery_signature: Option<String>,
}

pub struct KeyRingVerifier {
    sequence: u64,
    rotation_key: VerifyingKey,
    recovery_key: VerifyingKey,
    release_keys: BTreeMap<String, KeyRecord>,
}

impl KeyRingVerifier {
    pub fn new(rotation_key: VerifyingKey, recovery_key: VerifyingKey) -> Self {
        Self {
            sequence: 0,
            rotation_key,
            recovery_key,
            release_keys: BTreeMap::new(),
        }
    }

    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    pub fn rotation_key(&self) -> &VerifyingKey {
        &self.rotation_key
    }

    pub fn accept(&mut self, bytes: &[u8]) -> Result<(), KeyRingError> {
        if bytes.is_empty() || bytes.len() > MAX_KEY_RING_BYTES {
            return Err(KeyRingError::new("invalid key-ring size"));
        }
        let signed: SignedKeyRing =
            serde_json::from_slice(bytes).map_err(|error| KeyRingError::new(error.to_string()))?;
        if serde_json::to_vec(&signed).map_err(|error| KeyRingError::new(error.to_string()))?
            != bytes
        {
            return Err(KeyRingError::new("key ring is not canonical JSON"));
        }
        let ring = &signed.ring;
        if ring.format != KEY_RING_FORMAT {
            return Err(KeyRingError::new("unsupported key-ring format"));
        }
        if ring.sequence <= self.sequence {
            return Err(KeyRingError::new("key-ring sequence is not newer"));
        }
        let canonical =
            serde_json::to_vec(ring).map_err(|error| KeyRingError::new(error.to_string()))?;
        if ring.recovery_required {
            if signed.rotation_signature.is_some() {
                return Err(KeyRingError::new(
                    "recovery ring must not carry a rotation signature",
                ));
            }
            let signature = signed
                .recovery_signature
                .as_deref()
                .ok_or_else(|| KeyRingError::new("recovery signature is required"))?;
            verify_signature(&self.recovery_key, &canonical, signature)?;
        } else {
            if signed.recovery_signature.is_some() {
                return Err(KeyRingError::new(
                    "normal ring must not carry a recovery signature",
                ));
            }
            let signature = signed
                .rotation_signature
                .as_deref()
                .ok_or_else(|| KeyRingError::new("rotation signature is required"))?;
            verify_signature(&self.rotation_key, &canonical, signature)?;
        }

        let rotation_key = parse_public_key(&ring.rotation_public_key)?;
        let mut release_keys = BTreeMap::new();
        let mut previous_id: Option<&str> = None;
        for record in &ring.release_keys {
            let public_key = parse_public_key(&record.public_key)?;
            if record.key_id != key_id(&public_key) {
                return Err(KeyRingError::new(
                    "release key ID does not match its public key",
                ));
            }
            if previous_id.is_some_and(|previous| previous >= record.key_id.as_str()) {
                return Err(KeyRingError::new(
                    "release keys must be unique and strictly sorted",
                ));
            }
            previous_id = Some(&record.key_id);
            release_keys.insert(record.key_id.clone(), record.clone());
        }

        self.sequence = ring.sequence;
        self.rotation_key = rotation_key;
        self.release_keys = release_keys;
        Ok(())
    }

    pub fn verifying_key(&self, key_id: &str) -> Result<VerifyingKey, KeyRingError> {
        let record = self
            .release_keys
            .get(key_id)
            .ok_or_else(|| KeyRingError::new("unknown release key"))?;
        if record.status != KeyStatus::Active {
            return Err(KeyRingError::new("release key is revoked"));
        }
        parse_public_key(&record.public_key)
    }
}

pub fn key_id(key: &VerifyingKey) -> String {
    format!("ed25519-{}", hex::encode(Sha256::digest(key.to_bytes())))
}

fn parse_public_key(value: &str) -> Result<VerifyingKey, KeyRingError> {
    let bytes = decode_hex::<32>(value)?;
    VerifyingKey::from_bytes(&bytes).map_err(|error| KeyRingError::new(error.to_string()))
}

fn verify_signature(key: &VerifyingKey, canonical: &[u8], value: &str) -> Result<(), KeyRingError> {
    let bytes = decode_hex::<64>(value)?;
    let signature =
        Signature::from_slice(&bytes).map_err(|error| KeyRingError::new(error.to_string()))?;
    key.verify_strict(canonical, &signature)
        .map_err(|_| KeyRingError::new("key-ring signature verification failed"))
}

fn decode_hex<const N: usize>(value: &str) -> Result<[u8; N], KeyRingError> {
    if value.len() != N * 2
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(KeyRingError::new(format!(
            "expected {} lowercase hex characters",
            N * 2
        )));
    }
    let bytes = hex::decode(value).map_err(|error| KeyRingError::new(error.to_string()))?;
    bytes
        .try_into()
        .map_err(|_| KeyRingError::new("invalid hex length"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyRingError {
    message: String,
}

impl KeyRingError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for KeyRingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for KeyRingError {}

#[cfg(test)]
mod tests {
    use ed25519_dalek::{Signer, SigningKey};
    use rand_core::{OsRng, RngCore};

    use super::*;

    fn signing_key() -> SigningKey {
        let mut secret = [0u8; 32];
        OsRng.fill_bytes(&mut secret);
        SigningKey::from_bytes(&secret)
    }

    fn record(key: &SigningKey, status: KeyStatus) -> KeyRecord {
        let public_key = key.verifying_key();
        KeyRecord {
            key_id: key_id(&public_key),
            public_key: hex::encode(public_key.to_bytes()),
            status,
        }
    }

    fn ring(
        sequence: u64,
        recovery_required: bool,
        rotation_key: &SigningKey,
        release_keys: Vec<KeyRecord>,
    ) -> KeyRing {
        let mut release_keys = release_keys;
        release_keys.sort_by(|left, right| left.key_id.cmp(&right.key_id));
        KeyRing {
            format: KEY_RING_FORMAT.to_string(),
            sequence,
            recovery_required,
            rotation_public_key: hex::encode(rotation_key.verifying_key().to_bytes()),
            release_keys,
        }
    }

    fn signed(
        ring: &KeyRing,
        rotation_key: Option<&SigningKey>,
        recovery_key: Option<&SigningKey>,
    ) -> Vec<u8> {
        let canonical = serde_json::to_vec(ring).unwrap();
        let envelope = SignedKeyRing {
            ring: ring.clone(),
            rotation_signature: rotation_key
                .map(|key| hex::encode(key.sign(&canonical).to_bytes())),
            recovery_signature: recovery_key
                .map(|key| hex::encode(key.sign(&canonical).to_bytes())),
        };
        serde_json::to_vec(&envelope).unwrap()
    }

    #[test]
    fn rotation_revocation_replay_and_offline_recovery_are_enforced() {
        let old_release = signing_key();
        let new_release = signing_key();
        let rotation = signing_key();
        let new_rotation = signing_key();
        let recovery = signing_key();
        let mut verifier = KeyRingVerifier::new(rotation.verifying_key(), recovery.verifying_key());
        let old_id = key_id(&old_release.verifying_key());
        let new_id = key_id(&new_release.verifying_key());

        let initial = ring(
            1,
            false,
            &rotation,
            vec![
                record(&old_release, KeyStatus::Active),
                record(&new_release, KeyStatus::Active),
            ],
        );
        verifier
            .accept(&signed(&initial, Some(&rotation), None))
            .unwrap();
        assert!(verifier.verifying_key(&old_id).is_ok());
        assert!(verifier.verifying_key(&new_id).is_ok());

        let revoked = ring(
            2,
            false,
            &rotation,
            vec![
                record(&old_release, KeyStatus::Revoked),
                record(&new_release, KeyStatus::Active),
            ],
        );
        let revoked_bytes = signed(&revoked, Some(&rotation), None);
        verifier.accept(&revoked_bytes).unwrap();
        assert!(verifier.verifying_key(&old_id).is_err());
        assert!(verifier.verifying_key(&new_id).is_ok());
        assert!(verifier.accept(&revoked_bytes).is_err());
        assert_eq!(verifier.sequence(), 2);

        let forged = ring(
            3,
            false,
            &rotation,
            vec![record(&old_release, KeyStatus::Active)],
        );
        assert!(verifier
            .accept(&signed(&forged, Some(&old_release), None))
            .is_err());
        assert_eq!(verifier.sequence(), 2);

        let emergency = ring(
            3,
            true,
            &new_rotation,
            vec![
                record(&old_release, KeyStatus::Revoked),
                record(&new_release, KeyStatus::Active),
            ],
        );
        assert!(verifier
            .accept(&signed(&emergency, Some(&rotation), None))
            .is_err());
        verifier
            .accept(&signed(&emergency, None, Some(&recovery)))
            .unwrap();
        assert_eq!(verifier.rotation_key(), &new_rotation.verifying_key());
        assert!(verifier.verifying_key(&old_id).is_err());
        assert!(verifier.verifying_key(&new_id).is_ok());

        let next = ring(
            4,
            false,
            &new_rotation,
            vec![record(&new_release, KeyStatus::Active)],
        );
        verifier
            .accept(&signed(&next, Some(&new_rotation), None))
            .unwrap();
        assert_eq!(verifier.sequence(), 4);
    }
}
