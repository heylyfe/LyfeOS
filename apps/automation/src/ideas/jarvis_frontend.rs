use crate::engine::Approval;
use crate::jarvis::JarvisCoreAdapter;
use crate::model::{DryRunReport, Plan};
use crate::recipe::RiskLabel;
use crate::summary::JarvisRecipeSummary;

use super::IdeaError;

#[derive(Clone, Debug)]
pub struct JarvisProposal {
    pub dry_run: DryRunReport,
    pub summary: JarvisRecipeSummary,
    approval_required: bool,
}

impl JarvisProposal {
    pub fn approval_required(&self) -> bool {
        self.approval_required
    }
}

#[derive(Clone)]
pub struct JarvisFrontEnd {
    adapter: JarvisCoreAdapter,
}

impl JarvisFrontEnd {
    pub fn new(adapter: JarvisCoreAdapter) -> Self {
        Self { adapter }
    }

    pub fn propose(
        &self,
        recipe_name: &str,
        description: &str,
        risk: RiskLabel,
        plan: &Plan,
    ) -> Result<JarvisProposal, IdeaError> {
        let dry_run = self.adapter.propose_plan(plan)?;
        let summary = JarvisRecipeSummary::new(recipe_name, description, risk, &dry_run, None);
        Ok(JarvisProposal {
            dry_run,
            summary,
            approval_required: true,
        })
    }
}

pub trait ApprovalUiPort: Send + Sync {
    fn approve(&self, plan: &Plan, report: &DryRunReport) -> Result<Approval, IdeaError>;
}
