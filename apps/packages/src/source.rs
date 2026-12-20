use crate::consent::ConsentDecision;
use crate::error::SourceError;
use crate::model::{OperationReport, Package, PackageDetails};

pub trait SourceAdapter {
    fn source(&self) -> &'static str;
    fn list(&mut self) -> Result<Vec<Package>, SourceError>;
    fn search(&mut self, query: &str) -> Result<Vec<Package>, SourceError>;
    fn show(&mut self, id: &str) -> Result<PackageDetails, SourceError>;
    fn install(
        &mut self,
        package: PackageDetails,
        decision: ConsentDecision,
    ) -> Result<OperationReport, SourceError>;
    fn uninstall(
        &mut self,
        package: PackageDetails,
        decision: ConsentDecision,
    ) -> Result<OperationReport, SourceError>;
}
