use std::error::Error;
use std::fmt;

use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use serde::{Deserialize, Serialize};
use settings::{
    ApplyReport, Consent, Persistence, SettingValue, SettingsBackend, SettingsError, SettingsStore,
    UPDATES_CHANNEL, UPDATES_PINNED_VERSION,
};

use crate::manifest::validate_https_url;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelKind {
    Stable,
    Beta,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateChannel {
    Stable,
    Beta,
    Pinned(Version),
}

impl UpdateChannel {
    pub fn parse(choice: &str, pinned_version: &str) -> Result<Self, ChannelError> {
        match choice {
            "stable" => Ok(Self::Stable),
            "beta" => Ok(Self::Beta),
            "pinned" => {
                if pinned_version.trim().is_empty() {
                    return Err(ChannelError::new(
                        "pinned channel requires an exact semantic version",
                    ));
                }
                let version = Version::parse(pinned_version).map_err(|error| {
                    ChannelError::new(format!("invalid pinned version: {error}"))
                })?;
                Ok(Self::Pinned(version))
            }
            _ => Err(ChannelError::new(format!(
                "unknown update channel {choice:?}"
            ))),
        }
    }

    pub fn setting_value(&self) -> (&'static str, String) {
        match self {
            Self::Stable => ("stable", String::new()),
            Self::Beta => ("beta", String::new()),
            Self::Pinned(version) => ("pinned", version.to_string()),
        }
    }

    pub fn select(&self, index: &VerifiedReleaseIndex) -> Result<ReleaseCandidate, ChannelError> {
        let candidates = index.candidates();
        let selected = match self {
            Self::Stable => candidates
                .iter()
                .filter(|candidate| {
                    candidate.channel == ChannelKind::Stable && candidate.version.pre.is_empty()
                })
                .max_by(|left, right| left.version.cmp(&right.version)),
            Self::Beta => candidates
                .iter()
                .max_by(|left, right| left.version.cmp(&right.version)),
            Self::Pinned(version) => {
                let mut matches = candidates
                    .iter()
                    .filter(|candidate| &candidate.version == version);
                let first = matches.next();
                if matches.next().is_some() {
                    return Err(ChannelError::new(format!(
                        "pinned version {version} has multiple candidates"
                    )));
                }
                first
            }
        };
        let candidate = selected.ok_or_else(|| {
            ChannelError::new(format!("no signed release candidate matches {self:?}"))
        })?;
        validate_https_url(&candidate.manifest_url)
            .map_err(|error| ChannelError::new(format!("invalid candidate URL: {error}")))?;
        Ok(candidate.clone())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseCandidate {
    pub version: Version,
    pub channel: ChannelKind,
    pub manifest_url: String,
}

impl ReleaseCandidate {
    pub fn new(version: Version, channel: ChannelKind, manifest_url: impl Into<String>) -> Self {
        Self {
            version,
            channel,
            manifest_url: manifest_url.into(),
        }
    }
}

pub const RELEASE_INDEX_FORMAT: &str = "app-release-index-v1";
pub const MAX_RELEASE_INDEX_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseIndex {
    pub format: String,
    pub application: String,
    pub sequence: u64,
    pub candidates: Vec<ReleaseCandidate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedReleaseIndex {
    pub index: ReleaseIndex,
    pub signature: String,
}

#[derive(Clone, Debug)]
pub struct VerifiedReleaseIndex {
    index: ReleaseIndex,
}

impl VerifiedReleaseIndex {
    pub fn sequence(&self) -> u64 {
        self.index.sequence
    }

    pub fn candidates(&self) -> &[ReleaseCandidate] {
        &self.index.candidates
    }
}

pub fn verify_release_index(
    bytes: &[u8],
    verifying_key: &VerifyingKey,
    expected_application: &str,
) -> Result<VerifiedReleaseIndex, ChannelError> {
    if bytes.is_empty() || bytes.len() > MAX_RELEASE_INDEX_BYTES {
        return Err(ChannelError::new("invalid release-index size"));
    }
    let signed: SignedReleaseIndex =
        serde_json::from_slice(bytes).map_err(|error| ChannelError::new(error.to_string()))?;
    if serde_json::to_vec(&signed).map_err(|error| ChannelError::new(error.to_string()))? != bytes {
        return Err(ChannelError::new("release index is not canonical JSON"));
    }
    let canonical =
        serde_json::to_vec(&signed.index).map_err(|error| ChannelError::new(error.to_string()))?;
    let signature_bytes = decode_signature(&signed.signature)?;
    let signature = Signature::from_slice(&signature_bytes)
        .map_err(|error| ChannelError::new(error.to_string()))?;
    verifying_key
        .verify_strict(&canonical, &signature)
        .map_err(|_| ChannelError::new("release-index signature verification failed"))?;
    let index = signed.index;
    if index.format != RELEASE_INDEX_FORMAT
        || index.application != expected_application
        || index.sequence == 0
        || index.candidates.is_empty()
        || index.candidates.len() > 4096
    {
        return Err(ChannelError::new("invalid release-index metadata"));
    }
    if index.candidates.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(ChannelError::new(
            "release candidates must be unique and strictly sorted",
        ));
    }
    for candidate in &index.candidates {
        validate_https_url(&candidate.manifest_url)
            .map_err(|error| ChannelError::new(format!("invalid candidate URL: {error}")))?;
    }
    Ok(VerifiedReleaseIndex { index })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelMenuEntry {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
}

pub const CHANNEL_MENU: [ChannelMenuEntry; 3] = [
    ChannelMenuEntry {
        id: "stable",
        label: "Stable",
        description: "Tested releases only; recommended for daily use.",
    },
    ChannelMenuEntry {
        id: "beta",
        label: "Beta",
        description: "Newer preview and stable releases; expect rougher edges.",
    },
    ChannelMenuEntry {
        id: "pinned",
        label: "Pinned version",
        description: "Use one exact semantic version; never substitute a newer release.",
    },
];

pub fn render_channel_menu(selected: &UpdateChannel) -> String {
    let selected_id = match selected {
        UpdateChannel::Stable => "stable",
        UpdateChannel::Beta => "beta",
        UpdateChannel::Pinned(_) => "pinned",
    };
    let mut output = String::new();
    for entry in CHANNEL_MENU {
        let marker = if entry.id == selected_id {
            "[x]"
        } else {
            "[ ]"
        };
        output.push_str(&format!(
            "{marker} {} — {}\n",
            entry.label, entry.description
        ));
    }
    if let UpdateChannel::Pinned(version) = selected {
        output.push_str(&format!("    Exact version: {version}\n"));
    }
    output
}

pub trait ChannelSettings {
    fn preferred_channel(&mut self) -> Result<UpdateChannel, ChannelError>;
}

pub struct SettingsChannel<'a, B, P> {
    store: &'a mut SettingsStore<B, P>,
}

impl<'a, B, P> SettingsChannel<'a, B, P> {
    pub fn new(store: &'a mut SettingsStore<B, P>) -> Self {
        Self { store }
    }
}

impl<B: SettingsBackend, P: Persistence> ChannelSettings for SettingsChannel<'_, B, P> {
    fn preferred_channel(&mut self) -> Result<UpdateChannel, ChannelError> {
        let choice = self
            .store
            .get(UPDATES_CHANNEL)
            .map_err(channel_settings_error)?;
        let pinned = self
            .store
            .get(UPDATES_PINNED_VERSION)
            .map_err(channel_settings_error)?;
        let choice = choice
            .as_str()
            .ok_or_else(|| ChannelError::new("update channel is not a string"))?;
        let pinned = pinned
            .as_str()
            .ok_or_else(|| ChannelError::new("pinned version is not a string"))?;
        UpdateChannel::parse(choice, pinned)
    }
}

pub fn save_channel_preference<B: SettingsBackend, P: Persistence>(
    store: &mut SettingsStore<B, P>,
    channel: &UpdateChannel,
) -> Result<Vec<ApplyReport>, ChannelError> {
    let (choice, pinned) = channel.setting_value();
    let mut reports = Vec::new();
    if matches!(channel, UpdateChannel::Pinned(_)) {
        reports.push(
            store
                .set(
                    UPDATES_PINNED_VERSION,
                    SettingValue::from(pinned),
                    Consent::Granted,
                )
                .map_err(channel_settings_error)?,
        );
        reports.push(
            store
                .set(
                    UPDATES_CHANNEL,
                    SettingValue::from(choice),
                    Consent::Granted,
                )
                .map_err(channel_settings_error)?,
        );
    } else {
        reports.push(
            store
                .set(
                    UPDATES_CHANNEL,
                    SettingValue::from(choice),
                    Consent::Granted,
                )
                .map_err(channel_settings_error)?,
        );
        reports.push(
            store
                .set(
                    UPDATES_PINNED_VERSION,
                    SettingValue::from(pinned),
                    Consent::Granted,
                )
                .map_err(channel_settings_error)?,
        );
    }
    Ok(reports)
}

fn decode_signature(value: &str) -> Result<[u8; 64], ChannelError> {
    if value.len() != 128
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(ChannelError::new("invalid release-index signature hex"));
    }
    let bytes = hex::decode(value).map_err(|error| ChannelError::new(error.to_string()))?;
    bytes
        .try_into()
        .map_err(|_| ChannelError::new("invalid release-index signature length"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelError {
    message: String,
}

impl ChannelError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for ChannelError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for ChannelError {}

fn channel_settings_error(error: SettingsError) -> ChannelError {
    ChannelError::new(error.to_string())
}

#[cfg(test)]
mod tests {
    use ed25519_dalek::{Signer, SigningKey};
    use rand_core::{OsRng, RngCore};
    use settings::{
        register_providers, MemoryPersistence, PerUserConfigBackend, Registry, SettingsStore,
        UPDATES_AUTOMATIC, UPDATES_CHANNEL, UPDATES_PINNED_VERSION,
    };

    use super::*;

    fn candidate(version: &str, channel: ChannelKind) -> ReleaseCandidate {
        ReleaseCandidate::new(
            Version::parse(version).unwrap(),
            channel,
            format!("https://releases.test/{version}/manifest.json"),
        )
    }

    fn verified_index(candidates: Vec<ReleaseCandidate>) -> VerifiedReleaseIndex {
        index_fixture(candidates).0
    }

    fn index_fixture(
        mut candidates: Vec<ReleaseCandidate>,
    ) -> (VerifiedReleaseIndex, SigningKey, Vec<u8>) {
        candidates.sort();
        let mut secret = [0u8; 32];
        OsRng.fill_bytes(&mut secret);
        let signing = SigningKey::from_bytes(&secret);
        let index = ReleaseIndex {
            format: RELEASE_INDEX_FORMAT.to_string(),
            application: "Example".to_string(),
            sequence: 1,
            candidates,
        };
        let canonical = serde_json::to_vec(&index).unwrap();
        let signature: Signature = signing.sign(&canonical);
        let envelope = SignedReleaseIndex {
            index,
            signature: hex::encode(signature.to_bytes()),
        };
        let bytes = serde_json::to_vec(&envelope).unwrap();
        let verified = verify_release_index(&bytes, &signing.verifying_key(), "Example").unwrap();
        (verified, signing, bytes)
    }

    #[test]
    fn stable_beta_and_pinned_select_deterministically() {
        let index = verified_index(vec![
            candidate("1.0.0", ChannelKind::Stable),
            candidate("2.0.0-beta.1", ChannelKind::Beta),
            candidate("1.5.0", ChannelKind::Stable),
        ]);
        assert_eq!(
            UpdateChannel::Stable.select(&index).unwrap().version,
            Version::new(1, 5, 0)
        );
        assert_eq!(
            UpdateChannel::Beta.select(&index).unwrap().version,
            Version::parse("2.0.0-beta.1").unwrap()
        );
        assert_eq!(
            UpdateChannel::Pinned(Version::new(1, 0, 0))
                .select(&index)
                .unwrap()
                .version,
            Version::new(1, 0, 0)
        );
        assert!(UpdateChannel::Pinned(Version::new(9, 0, 0))
            .select(&index)
            .is_err());
    }

    #[test]
    fn release_index_rejects_tampering() {
        let (_index, signing, bytes) = index_fixture(vec![candidate("1.0.0", ChannelKind::Stable)]);
        let mut envelope: SignedReleaseIndex = serde_json::from_slice(&bytes).unwrap();
        envelope.index.sequence = 2;
        let tampered = serde_json::to_vec(&envelope).unwrap();
        assert!(verify_release_index(&tampered, &signing.verifying_key(), "Example").is_err());
    }

    #[test]
    fn menu_marks_the_choice_and_exact_pin() {
        let rendered = render_channel_menu(&UpdateChannel::Pinned(Version::new(1, 2, 3)));
        assert!(rendered.contains("[x] Pinned version"));
        assert!(rendered.contains("Exact version: 1.2.3"));
        assert!(rendered.contains("Stable"));
        assert!(rendered.contains("Beta"));
    }

    #[test]
    fn settings_round_trip_preserves_channel_and_safe_automatic_default() {
        let temporary = tempfile::tempdir().unwrap();
        let mut registry = Registry::new();
        register_providers(&mut registry).unwrap();
        let backend = PerUserConfigBackend::new(temporary.path().join("config.json"));
        let mut store = SettingsStore::open(registry, backend, MemoryPersistence::new()).unwrap();
        assert_eq!(
            store.get(UPDATES_CHANNEL).unwrap(),
            SettingValue::from("stable")
        );
        assert_eq!(
            store.get(UPDATES_AUTOMATIC).unwrap(),
            SettingValue::Bool(false)
        );

        let pinned = UpdateChannel::Pinned(Version::new(1, 2, 3));
        save_channel_preference(&mut store, &pinned).unwrap();
        let mut adapter = SettingsChannel::new(&mut store);
        assert_eq!(adapter.preferred_channel().unwrap(), pinned);
        assert_eq!(
            store_get(&mut adapter, UPDATES_PINNED_VERSION),
            SettingValue::from("1.2.3")
        );
    }

    fn store_get<B: SettingsBackend, P: Persistence>(
        adapter: &mut SettingsChannel<'_, B, P>,
        key: &str,
    ) -> SettingValue {
        adapter.store.get(key).unwrap()
    }
}
