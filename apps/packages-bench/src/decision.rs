use crate::model::{Approach, Decision, GroupReport, Operation};

pub const MIN_WARM_SUCCESSES: u64 = 5;
pub const MAX_FAILURE_RATE: f64 = 0.05;
pub const MIN_RELATIVE_GAIN: f64 = 0.20;
pub const MIN_ABSOLUTE_GAIN_MS: f64 = 50.0;
pub const MAX_COLD_REGRESSION: f64 = 1.25;

pub fn decide(groups: &[GroupReport], index_approved: bool) -> Vec<Decision> {
    Operation::ALL
        .into_iter()
        .map(|operation| decide_operation(groups, operation, index_approved))
        .collect()
}

fn decide_operation(
    groups: &[GroupReport],
    operation: Operation,
    index_approved: bool,
) -> Decision {
    let cli = groups
        .iter()
        .find(|group| group.operation == operation && group.approach == Approach::Cli);
    let Some(cli) = cli else {
        return Decision {
            operation,
            selected: None,
            reasons: vec!["CLI baseline is missing; no alternative is selected".to_owned()],
        };
    };
    if let Some(reason) = eligibility_reason(cli, operation, false) {
        return Decision {
            operation,
            selected: None,
            reasons: vec![format!("CLI baseline is not eligible: {reason}")],
        };
    }
    let baseline_p95 = cli.warm.p95_ms.unwrap_or(f64::INFINITY);
    let mut candidates = Vec::new();
    let mut reasons = Vec::new();
    for approach in [Approach::Com, Approach::PowerShell, Approach::Index] {
        let Some(group) = groups
            .iter()
            .find(|group| group.operation == operation && group.approach == approach)
        else {
            continue;
        };
        if approach == Approach::Index && !index_approved {
            reasons.push(
                "index-direct is not eligible without owner schema/freshness/trust approval"
                    .to_owned(),
            );
            continue;
        }
        if let Some(reason) = eligibility_reason(group, operation, true) {
            reasons.push(format!("{approach} rejected: {reason}"));
            continue;
        }
        let candidate_p95 = group.warm.p95_ms.unwrap_or(f64::INFINITY);
        let absolute_gain = baseline_p95 - candidate_p95;
        let relative_gain = if baseline_p95 > 0.0 {
            absolute_gain / baseline_p95
        } else {
            0.0
        };
        if relative_gain < MIN_RELATIVE_GAIN || absolute_gain < MIN_ABSOLUTE_GAIN_MS {
            reasons.push(format!(
                "{approach} rejected: warm p95 gain {:.1} ms ({:.1}%) is below the 50 ms/20% threshold",
                absolute_gain,
                relative_gain * 100.0
            ));
            continue;
        }
        if let (Some(candidate_cold), Some(cli_cold)) = (group.cold.p95_ms, cli.cold.p95_ms) {
            if candidate_cold > cli_cold * MAX_COLD_REGRESSION {
                reasons.push(format!(
                    "{approach} rejected: cold p95 regression exceeds 25%"
                ));
                continue;
            }
        }
        candidates.push((approach, candidate_p95));
    }
    candidates.sort_by(|left, right| left.1.total_cmp(&right.1));
    if let Some((selected, p95)) = candidates.first() {
        reasons.push(format!(
            "selected {selected} with warm p95 {p95:.1} ms versus CLI {baseline_p95:.1} ms; retain per-operation consent and fallback"
        ));
        Decision {
            operation,
            selected: Some(*selected),
            reasons,
        }
    } else {
        reasons.push(
            "retained CLI: no alternative passed reliability, parity, cold-start, and gain gates"
                .to_owned(),
        );
        Decision {
            operation,
            selected: Some(Approach::Cli),
            reasons,
        }
    }
}

fn eligibility_reason(
    group: &GroupReport,
    operation: Operation,
    require_parity: bool,
) -> Option<String> {
    if group.all.unsupported > 0 || group.all.skipped > 0 {
        return Some("unsupported or skipped runs are present".to_owned());
    }
    if group.cold.successes == 0 {
        return Some("cold run did not succeed".to_owned());
    }
    if group.warm.successes < MIN_WARM_SUCCESSES {
        return Some(format!(
            "fewer than {MIN_WARM_SUCCESSES} successful warm runs"
        ));
    }
    let completed = group.all.successes + group.all.failures;
    if completed == 0 || group.all.failures as f64 / completed as f64 > MAX_FAILURE_RATE {
        return Some("failure rate exceeds 5% or no completed runs".to_owned());
    }
    if group.warm.p95_ms.is_none() {
        return Some("warm p95 is unavailable".to_owned());
    }
    if require_parity && !operation.is_startup_proxy() && group.parity_with_cli != Some(true) {
        return Some("core normalized result hash does not match CLI".to_owned());
    }
    if operation == Operation::Show
        && group.approach == Approach::PowerShell
        && group
            .note
            .as_deref()
            .is_some_and(|note| note.contains("find-metadata"))
    {
        return Some("PowerShell show is reduced metadata, not full CLI show parity".to_owned());
    }
    None
}
