pub mod cache;
pub mod consent;
pub mod error;
pub mod fake;
pub mod model;
pub mod pins;
pub mod process;
pub mod source;
pub mod update;
pub mod winget;

pub use cache::{
    CachePolicy, CacheStatus, CachedSource, RefreshReport, DEFAULT_CACHE_FRESH_FOR,
    DEFAULT_CACHE_MAX_ENTRIES, DEFAULT_REFRESH_BUDGET,
};
pub use consent::{ConsentApproval, ConsentDecision, ConsentError, ConsentPrompt};
pub use error::SourceError;
pub use fake::{FakeReadFailure, FakeSource};
pub use model::{Operation, OperationReport, OperationStatus, Package, PackageDetails};
pub use pins::{PinStore, VersionPin};
pub use process::{
    CallControl, CancellationToken, CommandOutput, CommandRunner, SystemCommandRunner,
};
pub use source::SourceAdapter;
pub use update::{
    authorize_batch_update, check_updates, plan_batch_update, plan_updates, AuthorizedBatchUpdate,
    AuthorizedUpdateCommand, BatchUpdatePlan, CommandPlan, PinStatus, PlannedUpdate, SkipReason,
    SkippedUpdate, UpdateCandidate, UpdateCommandPlanner, UpdateRisk,
};
pub use winget::WingetAdapter;
