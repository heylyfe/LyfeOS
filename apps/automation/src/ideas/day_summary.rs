use crate::audit::{AuditEntry, AuditEvent};
use crate::model::{ActionId, IdeaUndoReceipt};

use super::IdeaError;

#[derive(Clone, Debug)]
pub struct EndOfDaySummary {
    pub headline: String,
    pub lines: Vec<String>,
    pub whimsical_note: String,
    pub read_aloud: String,
    pub receipt: IdeaUndoReceipt,
    pub completed_actions: usize,
    pub failed_actions: usize,
    pub indeterminate_actions: usize,
    pub cancelled_runs: usize,
    pub emergency_stops: usize,
}

impl EndOfDaySummary {
    pub fn from_audit(
        entries: &[AuditEntry],
        day_start_unix_ms: u128,
        day_end_unix_ms: u128,
    ) -> Result<Self, IdeaError> {
        if day_start_unix_ms >= day_end_unix_ms {
            return Err(IdeaError::new(
                "end-of-day range must have positive duration",
            ));
        }
        let mut completed_actions = 0;
        let mut failed_actions = 0;
        let mut indeterminate_actions = 0;
        let mut cancelled_runs = 0;
        let mut emergency_stops = 0;
        let mut lines = Vec::new();
        for entry in entries.iter().filter(|entry| {
            entry.timestamp_unix_ms >= day_start_unix_ms
                && entry.timestamp_unix_ms < day_end_unix_ms
        }) {
            match entry.event {
                AuditEvent::ActionSucceeded => {
                    completed_actions += 1;
                    push_line(&mut lines, format!("Completed {}.", audit_subject(entry)));
                }
                AuditEvent::ActionFailed => {
                    failed_actions += 1;
                    push_line(
                        &mut lines,
                        format!("Needs attention: {}.", audit_subject(entry)),
                    );
                }
                AuditEvent::ActionIndeterminate => {
                    indeterminate_actions += 1;
                    push_line(
                        &mut lines,
                        format!("Outcome needs review: {}.", audit_subject(entry)),
                    );
                }
                AuditEvent::RunCancelled => {
                    cancelled_runs += 1;
                    push_line(
                        &mut lines,
                        "A run was cancelled before completion.".to_owned(),
                    );
                }
                AuditEvent::EmergencyStopped => {
                    emergency_stops += 1;
                    push_line(&mut lines, "Emergency stop halted everything.".to_owned());
                }
                _ => {}
            }
        }
        let headline = format!(
            "Today: {completed_actions} actions completed, {} need attention, {cancelled_runs} runs cancelled, and {emergency_stops} emergency stops.",
            failed_actions + indeterminate_actions
        );
        let whimsical_note = if emergency_stops > 0 {
            "The little paper crane stays folded while the emergency stop is latched."
        } else {
            "One small paper crane for the finished work; the audit trail keeps the receipts."
        }
        .to_owned();
        let mut read_aloud = vec![headline.clone()];
        read_aloud.extend(lines.iter().cloned());
        read_aloud.push(whimsical_note.clone());
        let receipt = IdeaUndoReceipt::new(
            ActionId::from("end-of-day-summary"),
            "read_only.end_of_day_summary",
            headline.clone(),
            "Regenerate this read-only summary from retained audit entries; no automation state changes.",
        )
        .with_state("day_start_unix_ms", day_start_unix_ms.to_string())
        .with_state("day_end_unix_ms", day_end_unix_ms.to_string());
        Ok(Self {
            headline,
            lines,
            whimsical_note,
            read_aloud: read_aloud.join(" "),
            receipt,
            completed_actions,
            failed_actions,
            indeterminate_actions,
            cancelled_runs,
            emergency_stops,
        })
    }
}

fn push_line(lines: &mut Vec<String>, line: String) {
    if lines.len() < 8 {
        lines.push(line);
    }
}

fn audit_subject(entry: &AuditEntry) -> String {
    if !entry.detail.trim().is_empty() {
        return entry.detail.clone();
    }
    entry
        .action_id
        .as_ref()
        .map(ToString::to_string)
        .or_else(|| entry.plan_id.as_ref().map(ToString::to_string))
        .unwrap_or_else(|| "an automation action".to_owned())
}
