use serde::{Deserialize, Serialize};

use crate::model::{ActionDecision, DryRunReport};
use crate::recipe::RiskLabel;
use crate::signature::UNSIGNED_RECIPE_WARNING;

pub const NO_ACTIONS_RAN: &str =
    "No action has run. Approval is required in the UI; JARVIS cannot approve or execute this plan.";

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RecipeSignatureStatus {
    Unsigned,
    Verified { key_id: String, recipe_id: String },
}

impl RecipeSignatureStatus {
    pub fn warning(&self) -> String {
        match self {
            Self::Unsigned => UNSIGNED_RECIPE_WARNING.to_owned(),
            Self::Verified { key_id, recipe_id } => format!(
                "Signature verified for key {key_id}, recipe {recipe_id}. This establishes signer identity only, not safety or approval."
            ),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct JarvisRecipeSummary {
    pub recipe_name: String,
    pub risk: RiskLabel,
    pub headline: String,
    pub action_lines: Vec<String>,
    pub warnings: Vec<String>,
    pub read_aloud: String,
}

impl JarvisRecipeSummary {
    pub fn new(
        recipe_name: &str,
        description: &str,
        risk: RiskLabel,
        report: &DryRunReport,
        signature: Option<&RecipeSignatureStatus>,
    ) -> Self {
        let status = if report.is_executable() {
            format!(
                "Recipe '{}' is {} risk and its dry run allows {} actions. {}",
                recipe_name,
                risk.as_str(),
                report.actions.len(),
                description
            )
        } else {
            format!(
                "Recipe '{}' is {} risk and cannot run because its dry run found problems. {}",
                recipe_name,
                risk.as_str(),
                description
            )
        };
        let headline = format!("{status} {NO_ACTIONS_RAN}");
        let action_lines: Vec<String> = report
            .actions
            .iter()
            .map(|planned| {
                let decision = match &planned.decision {
                    ActionDecision::Allowed => "allowed by the dry run".to_owned(),
                    ActionDecision::Denied(issue) => {
                        format!("blocked: {}", issue.message)
                    }
                };
                let preview = planned.preview.as_ref();
                let summary = preview
                    .map(|preview| preview.summary.as_str())
                    .unwrap_or("No action preview is available");
                let undo = preview
                    .map(|preview| preview.undo_notes.as_str())
                    .unwrap_or("No undo notes are available");
                format!(
                    "Action {}: {}. Reason: {}. Permission: {} on {}. Decision: {}. Undo: {}",
                    planned.index + 1,
                    summary,
                    planned.action.reason,
                    planned.action.permission.capability,
                    planned.action.permission.resource,
                    decision,
                    undo
                )
            })
            .collect();
        let mut warnings = vec![NO_ACTIONS_RAN.to_owned()];
        if let Some(signature) = signature {
            warnings.insert(0, signature.warning());
        }
        warnings.extend(report.issues.iter().map(|issue| issue.message.clone()));
        let mut read_aloud = vec![headline.clone()];
        read_aloud.extend(action_lines.iter().cloned());
        read_aloud.extend(warnings.iter().cloned());
        Self {
            recipe_name: recipe_name.to_owned(),
            risk,
            headline,
            action_lines,
            warnings,
            read_aloud: read_aloud.join(" "),
        }
    }
}
