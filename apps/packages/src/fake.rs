use crate::consent::{verify_consent, ConsentDecision, ConsentPrompt};
use crate::error::SourceError;
use crate::model::{Operation, OperationReport, OperationStatus, Package, PackageDetails};
use crate::source::SourceAdapter;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FakeReadFailure {
    Offline,
    Cancelled,
    Parse,
}

type ReadHook = dyn FnMut(&str);

#[derive(Default)]
pub struct FakeSource {
    packages: BTreeMap<String, PackageDetails>,
    installed: BTreeSet<String>,
    operations: Vec<OperationReport>,
    read_counts: BTreeMap<String, usize>,
    read_failure: Option<FakeReadFailure>,
    read_hook: Option<Box<ReadHook>>,
}

impl FakeSource {
    pub fn new(packages: Vec<PackageDetails>) -> Self {
        let packages = packages
            .into_iter()
            .map(|details| (details.package.id.clone(), details))
            .collect();
        Self {
            packages,
            installed: BTreeSet::new(),
            operations: Vec::new(),
            read_counts: BTreeMap::new(),
            read_failure: None,
            read_hook: None,
        }
    }

    pub fn set_installed(&mut self, id: &str, installed: bool) {
        if installed {
            self.installed.insert(id.to_owned());
        } else {
            self.installed.remove(id);
        }
    }

    pub fn is_installed(&self, id: &str) -> bool {
        self.installed.contains(id)
    }

    pub fn operations(&self) -> &[OperationReport] {
        &self.operations
    }

    pub fn set_fail_reads(&mut self, fail_reads: bool) {
        self.read_failure = fail_reads.then_some(FakeReadFailure::Offline);
    }

    pub fn set_read_failure(&mut self, failure: Option<FakeReadFailure>) {
        self.read_failure = failure;
    }

    pub fn set_read_hook<F>(&mut self, hook: F)
    where
        F: FnMut(&str) + 'static,
    {
        self.read_hook = Some(Box::new(hook));
    }

    pub fn clear_read_hook(&mut self) {
        self.read_hook = None;
    }

    pub fn read_count(&self, operation: &str) -> usize {
        self.read_counts.get(operation).copied().unwrap_or(0)
    }

    fn before_read(&mut self, operation: &'static str) -> Result<(), SourceError> {
        *self.read_counts.entry(operation.to_owned()).or_insert(0) += 1;
        match self.read_failure {
            Some(FakeReadFailure::Offline) => {
                return Err(SourceError::Unavailable(
                    "fake source is offline".to_owned(),
                ));
            }
            Some(FakeReadFailure::Cancelled) => {
                return Err(SourceError::Cancelled { operation });
            }
            Some(FakeReadFailure::Parse) => {
                return Err(SourceError::Parse("fake parse error".to_owned()));
            }
            None => {}
        }
        if let Some(hook) = self.read_hook.as_mut() {
            hook(operation);
        }
        Ok(())
    }

    fn details(&self, id: &str) -> Result<&PackageDetails, SourceError> {
        self.packages
            .get(id)
            .ok_or_else(|| SourceError::PackageNotFound(id.to_owned()))
    }

    fn validate_details(details: &PackageDetails) -> Result<(), SourceError> {
        if details.package.source != Self::source_name() {
            return Err(SourceError::InvalidInput(
                "package source must be fake".to_owned(),
            ));
        }
        Ok(())
    }

    fn source_name() -> &'static str {
        "fake"
    }

    fn record(&mut self, report: OperationReport) -> OperationReport {
        self.operations.push(report.clone());
        report
    }
}

impl SourceAdapter for FakeSource {
    fn source(&self) -> &'static str {
        Self::source_name()
    }

    fn list(&mut self) -> Result<Vec<Package>, SourceError> {
        self.before_read("list")?;
        Ok(self
            .installed
            .iter()
            .filter_map(|id| self.packages.get(id))
            .map(|details| details.package.clone())
            .collect())
    }

    fn search(&mut self, query: &str) -> Result<Vec<Package>, SourceError> {
        if query.trim().is_empty() {
            return Err(SourceError::InvalidInput(
                "search query is required".to_owned(),
            ));
        }
        self.before_read("search")?;
        let query = query.to_lowercase();
        Ok(self
            .packages
            .values()
            .filter(|details| {
                details.package.id.to_lowercase().contains(&query)
                    || details.package.name.to_lowercase().contains(&query)
                    || details
                        .package
                        .publisher
                        .as_ref()
                        .is_some_and(|publisher| publisher.to_lowercase().contains(&query))
            })
            .map(|details| details.package.clone())
            .collect())
    }

    fn show(&mut self, id: &str) -> Result<PackageDetails, SourceError> {
        self.before_read("show")?;
        self.details(id).cloned()
    }

    fn install(
        &mut self,
        package: PackageDetails,
        decision: ConsentDecision,
    ) -> Result<OperationReport, SourceError> {
        Self::validate_details(&package)?;
        let prompt = ConsentPrompt::for_install(&package)?;
        verify_consent(&prompt, &decision)?;
        let id = package.package.id.clone();
        let report = if self.installed.contains(&id) {
            OperationReport {
                operation: Operation::Install,
                package_id: id,
                version: prompt.version,
                status: OperationStatus::Unknown,
                message: "Package is already installed; no update was attempted".to_owned(),
                exit_code: None,
            }
        } else {
            self.installed.insert(id.clone());
            OperationReport {
                operation: Operation::Install,
                package_id: id,
                version: prompt.version,
                status: OperationStatus::ReportedSuccess,
                message: "Fake install completed".to_owned(),
                exit_code: None,
            }
        };
        Ok(self.record(report))
    }

    fn uninstall(
        &mut self,
        package: PackageDetails,
        decision: ConsentDecision,
    ) -> Result<OperationReport, SourceError> {
        Self::validate_details(&package)?;
        let prompt = ConsentPrompt::for_uninstall(&package)?;
        verify_consent(&prompt, &decision)?;
        let id = package.package.id.clone();
        if !self.installed.contains(&id) {
            return Err(SourceError::PackageNotFound(id));
        }
        self.installed.remove(&id);
        let report = OperationReport {
            operation: Operation::Uninstall,
            package_id: id,
            version: prompt.version,
            status: OperationStatus::ReportedSuccess,
            message: "Fake uninstall completed".to_owned(),
            exit_code: None,
        };
        Ok(self.record(report))
    }
}
