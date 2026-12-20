use std::fmt;

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::recipe::{Recipe, RecipeError, MAX_RECIPE_BYTES};

pub const UNSIGNED_RECIPE_WARNING: &str =
    "Warning: this recipe is unsigned. Review every action and exact permission before approval.";

#[derive(Debug)]
pub enum RecipeSignError {
    InvalidKey,
    InvalidSignature,
    VerificationFailed,
    Encoding(String),
}

impl fmt::Display for RecipeSignError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidKey => write!(f, "invalid Ed25519 key or key id"),
            Self::InvalidSignature => write!(f, "invalid Ed25519 signature encoding"),
            Self::VerificationFailed => write!(f, "recipe signature verification failed"),
            Self::Encoding(message) => write!(f, "recipe signature encoding failed: {message}"),
        }
    }
}

impl std::error::Error for RecipeSignError {}

impl From<RecipeError> for RecipeSignError {
    fn from(value: RecipeError) -> Self {
        Self::Encoding(value.to_string())
    }
}

impl From<serde_json::Error> for RecipeSignError {
    fn from(value: serde_json::Error) -> Self {
        Self::Encoding(value.to_string())
    }
}

pub trait RecipeSigner {
    fn key_id(&self) -> &str;
    fn sign(&self, canonical_recipe: &[u8]) -> Result<String, RecipeSignError>;
}

pub trait RecipeSignatureVerifier {
    fn verify(
        &self,
        key_id: &str,
        canonical_recipe: &[u8],
        signature: &str,
    ) -> Result<(), RecipeSignError>;
}

#[derive(Clone)]
pub struct Ed25519RecipeSigner {
    key_id: String,
    signing_key: SigningKey,
}

impl Ed25519RecipeSigner {
    pub fn new(
        key_id: impl Into<String>,
        signing_key: SigningKey,
    ) -> Result<Self, RecipeSignError> {
        let key_id = key_id.into();
        if key_id.trim().is_empty() {
            return Err(RecipeSignError::InvalidKey);
        }
        Ok(Self {
            key_id,
            signing_key,
        })
    }

    pub fn from_bytes(key_id: impl Into<String>, bytes: [u8; 32]) -> Result<Self, RecipeSignError> {
        Self::new(key_id, SigningKey::from_bytes(&bytes))
    }
}

impl RecipeSigner for Ed25519RecipeSigner {
    fn key_id(&self) -> &str {
        &self.key_id
    }

    fn sign(&self, canonical_recipe: &[u8]) -> Result<String, RecipeSignError> {
        Ok(encode_hex(
            &self.signing_key.sign(canonical_recipe).to_bytes(),
        ))
    }
}

#[derive(Clone)]
pub struct Ed25519RecipeVerifier {
    key_id: String,
    verifying_key: VerifyingKey,
}

impl Ed25519RecipeVerifier {
    pub fn new(
        key_id: impl Into<String>,
        verifying_key: VerifyingKey,
    ) -> Result<Self, RecipeSignError> {
        let key_id = key_id.into();
        if key_id.trim().is_empty() {
            return Err(RecipeSignError::InvalidKey);
        }
        Ok(Self {
            key_id,
            verifying_key,
        })
    }

    pub fn from_hex(key_id: impl Into<String>, public_key: &str) -> Result<Self, RecipeSignError> {
        let bytes: [u8; 32] = decode_hex(public_key).map_err(|_| RecipeSignError::InvalidKey)?;
        let verifying_key =
            VerifyingKey::from_bytes(&bytes).map_err(|_| RecipeSignError::InvalidKey)?;
        Self::new(key_id, verifying_key)
    }
}

impl RecipeSignatureVerifier for Ed25519RecipeVerifier {
    fn verify(
        &self,
        key_id: &str,
        canonical_recipe: &[u8],
        signature: &str,
    ) -> Result<(), RecipeSignError> {
        if key_id != self.key_id {
            return Err(RecipeSignError::InvalidKey);
        }
        let bytes: [u8; 64] = decode_hex(signature)?;
        let signature = Signature::from_bytes(&bytes);
        self.verifying_key
            .verify_strict(canonical_recipe, &signature)
            .map_err(|_| RecipeSignError::VerificationFailed)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeSignature {
    pub key_id: String,
    pub signature: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SignedRecipe {
    pub recipe: Recipe,
    pub key_id: String,
    pub signature: String,
}

impl SignedRecipe {
    pub fn new(recipe: Recipe, signature: RecipeSignature) -> Self {
        Self {
            recipe,
            key_id: signature.key_id,
            signature: signature.signature,
        }
    }

    pub fn from_json(json: &str) -> Result<Self, RecipeSignError> {
        if json.len() > MAX_RECIPE_BYTES {
            return Err(RecipeSignError::Encoding(
                "signed recipe is too large".into(),
            ));
        }
        Ok(serde_json::from_str(json)?)
    }

    pub fn to_json(&self) -> Result<String, RecipeSignError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn verify(
        &self,
        verifier: &dyn RecipeSignatureVerifier,
    ) -> Result<VerifiedRecipe, RecipeSignError> {
        let signature = RecipeSignature {
            key_id: self.key_id.clone(),
            signature: self.signature.clone(),
        };
        verify_recipe(&self.recipe, &signature, verifier)
    }
}

#[derive(Clone, Debug)]
pub struct VerifiedRecipe {
    pub recipe: Recipe,
    pub key_id: String,
    pub recipe_id: String,
}

pub fn verify_recipe(
    recipe: &Recipe,
    signature: &RecipeSignature,
    verifier: &dyn RecipeSignatureVerifier,
) -> Result<VerifiedRecipe, RecipeSignError> {
    if signature.key_id.trim().is_empty() {
        return Err(RecipeSignError::InvalidKey);
    }
    let canonical = recipe.canonical_bytes()?;
    verifier.verify(&signature.key_id, &canonical, &signature.signature)?;
    let recipe_id = encode_hex(&Sha256::digest(&canonical));
    Ok(VerifiedRecipe {
        recipe: recipe.clone(),
        key_id: signature.key_id.clone(),
        recipe_id,
    })
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}

fn decode_hex<const N: usize>(value: &str) -> Result<[u8; N], RecipeSignError> {
    if value.len() != N * 2 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(RecipeSignError::InvalidSignature);
    }
    let mut output = [0_u8; N];
    for (index, byte) in output.iter_mut().enumerate() {
        let high = hex_digit(value.as_bytes()[index * 2])?;
        let low = hex_digit(value.as_bytes()[index * 2 + 1])?;
        *byte = (high << 4) | low;
    }
    Ok(output)
}

fn hex_digit(byte: u8) -> Result<u8, RecipeSignError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(RecipeSignError::InvalidSignature),
    }
}
