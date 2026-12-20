use crate::model::{Operation, PackageDetails};
use std::fmt;

pub const LARGE_DOWNLOAD_BYTES: u64 = 500_000_000;
pub const LARGE_INSTALL_BYTES: u64 = 1_000_000_000;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConsentPrompt {
    pub operation: Operation,
    pub package_id: String,
    pub package_name: String,
    pub publisher: String,
    pub source: String,
    pub version: String,
    pub dependencies: Vec<String>,
    pub installer_type: Option<String>,
    pub installer_sha256: Option<String>,
    pub download_size_bytes: Option<u64>,
    pub installed_size_bytes: Option<u64>,
    pub requires_elevation: Option<bool>,
}

impl ConsentPrompt {
    pub fn for_install(details: &PackageDetails) -> Result<Self, ConsentError> {
        let version = details
            .package
            .available_version
            .as_ref()
            .or(details.package.version.as_ref())
            .ok_or(ConsentError::MissingVersion)?;
        Self::new(Operation::Install, details, version)
    }

    pub fn for_uninstall(details: &PackageDetails) -> Result<Self, ConsentError> {
        let version = details
            .package
            .version
            .as_ref()
            .ok_or(ConsentError::MissingVersion)?;
        Self::new(Operation::Uninstall, details, version)
    }

    pub fn for_update(
        details: &PackageDetails,
        available_version: &str,
    ) -> Result<Self, ConsentError> {
        Self::new(Operation::Update, details, available_version)
    }

    fn new(
        operation: Operation,
        details: &PackageDetails,
        version: &str,
    ) -> Result<Self, ConsentError> {
        let package_id = details.package.id.trim();
        let version = version.trim();
        if package_id.is_empty() {
            return Err(ConsentError::MissingPackageId);
        }
        if version.is_empty() {
            return Err(ConsentError::MissingVersion);
        }
        Ok(Self {
            operation,
            package_id: package_id.to_owned(),
            package_name: details.package.name.clone(),
            publisher: metadata(details.package.publisher.as_ref()),
            source: metadata(Some(&details.package.source)),
            version: version.to_owned(),
            dependencies: details.dependencies.clone(),
            installer_type: details.installer_type.clone(),
            installer_sha256: details.installer_sha256.clone(),
            download_size_bytes: details.download_size_bytes,
            installed_size_bytes: details.installed_size_bytes,
            requires_elevation: details.requires_elevation,
        })
    }

    pub fn requires_large_consent(&self) -> bool {
        if !matches!(self.operation, Operation::Install | Operation::Update) {
            return false;
        }
        match (self.download_size_bytes, self.installed_size_bytes) {
            (Some(download), Some(installed)) => {
                download >= LARGE_DOWNLOAD_BYTES || installed >= LARGE_INSTALL_BYTES
            }
            _ => true,
        }
    }

    pub fn requires_privileged_consent(&self) -> bool {
        self.requires_elevation != Some(false)
    }
}

fn metadata(value: Option<&String>) -> String {
    value
        .map(String::as_str)
        .filter(|value| !value.trim().is_empty())
        .unwrap_or("Not reported")
        .to_owned()
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConsentApproval {
    pub prompt: Box<ConsentPrompt>,
    pub large_install_acknowledged: bool,
    pub privileged_acknowledged: bool,
}

impl ConsentApproval {
    pub fn new(
        prompt: ConsentPrompt,
        large_install_acknowledged: bool,
        privileged_acknowledged: bool,
    ) -> Self {
        Self {
            prompt: Box::new(prompt),
            large_install_acknowledged,
            privileged_acknowledged,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConsentDecision {
    Approved(ConsentApproval),
    Denied,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConsentError {
    Denied,
    PromptMismatch,
    MissingLargeAcknowledgement,
    MissingPrivilegedAcknowledgement,
    MissingPackageId,
    MissingVersion,
    MissingDecision(String),
    PinBlocked(String),
}

impl fmt::Display for ConsentError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Denied => formatter.write_str("the operation was denied"),
            Self::PromptMismatch => {
                formatter.write_str("approval does not match the current operation plan")
            }
            Self::MissingLargeAcknowledgement => {
                formatter.write_str("large-install acknowledgement is required")
            }
            Self::MissingPrivilegedAcknowledgement => {
                formatter.write_str("privileged-install acknowledgement is required")
            }
            Self::MissingPackageId => formatter.write_str("package ID is required"),
            Self::MissingVersion => formatter.write_str("an exact package version is required"),
            Self::MissingDecision(key) => {
                write!(formatter, "consent decision is missing for {key}")
            }
            Self::PinBlocked(key) => write!(formatter, "update is blocked by a pin for {key}"),
        }
    }
}

impl std::error::Error for ConsentError {}

pub fn verify_consent(
    expected: &ConsentPrompt,
    decision: &ConsentDecision,
) -> Result<(), ConsentError> {
    match decision {
        ConsentDecision::Denied => Err(ConsentError::Denied),
        ConsentDecision::Approved(approval) => {
            if approval.prompt.as_ref() != expected {
                return Err(ConsentError::PromptMismatch);
            }
            if expected.requires_large_consent() && !approval.large_install_acknowledged {
                return Err(ConsentError::MissingLargeAcknowledgement);
            }
            if expected.requires_privileged_consent() && !approval.privileged_acknowledged {
                return Err(ConsentError::MissingPrivilegedAcknowledgement);
            }
            Ok(())
        }
    }
}
