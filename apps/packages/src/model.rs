use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operation {
    Install,
    Uninstall,
    Update,
}

impl fmt::Display for Operation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Install => formatter.write_str("install"),
            Self::Uninstall => formatter.write_str("uninstall"),
            Self::Update => formatter.write_str("update"),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Package {
    pub id: String,
    pub name: String,
    pub publisher: Option<String>,
    pub source: String,
    pub version: Option<String>,
    pub available_version: Option<String>,
}

impl Package {
    pub fn new(id: String, name: String, source: String) -> Self {
        Self {
            id,
            name,
            publisher: None,
            source,
            version: None,
            available_version: None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PackageDetails {
    pub package: Package,
    pub description: Option<String>,
    pub homepage: Option<String>,
    pub license: Option<String>,
    pub installer_type: Option<String>,
    pub installer_sha256: Option<String>,
    pub dependencies: Vec<String>,
    pub download_size_bytes: Option<u64>,
    pub installed_size_bytes: Option<u64>,
    pub requires_elevation: Option<bool>,
}

impl PackageDetails {
    pub fn new(package: Package) -> Self {
        Self {
            package,
            description: None,
            homepage: None,
            license: None,
            installer_type: None,
            installer_sha256: None,
            dependencies: Vec::new(),
            download_size_bytes: None,
            installed_size_bytes: None,
            requires_elevation: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OperationStatus {
    ReportedSuccess,
    ReportedFailure,
    Unknown,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OperationReport {
    pub operation: Operation,
    pub package_id: String,
    pub version: String,
    pub status: OperationStatus,
    pub message: String,
    pub exit_code: Option<i32>,
}
