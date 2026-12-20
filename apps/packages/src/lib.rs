pub mod consent;
pub mod error;
pub mod fake;
pub mod model;
pub mod pins;
pub mod process;
pub mod source;
pub mod winget;

pub use consent::{ConsentApproval, ConsentDecision, ConsentError, ConsentPrompt};
pub use error::SourceError;
pub use fake::FakeSource;
pub use model::{Operation, OperationReport, OperationStatus, Package, PackageDetails};
pub use pins::{PinStore, VersionPin};
pub use process::{CommandOutput, CommandRunner, SystemCommandRunner};
pub use source::SourceAdapter;
pub use winget::WingetAdapter;
