use crate::model::{Sample, SampleStatus, Stats};

pub fn summarize(samples: &[Sample]) -> Stats {
    let mut stats = Stats {
        samples: samples.len() as u64,
        ..Stats::default()
    };
    let mut latencies = Vec::new();
    let mut parse_times = Vec::new();
    for sample in samples {
        match sample.status {
            SampleStatus::Success => {
                stats.successes += 1;
                if let Some(elapsed) = sample.elapsed_ms.filter(|value| value.is_finite()) {
                    latencies.push(elapsed);
                }
                if let Some(parse) = sample.parse_ms.filter(|value| value.is_finite()) {
                    parse_times.push(parse);
                }
                stats.rows = stats.rows.saturating_add(sample.rows);
            }
            SampleStatus::Failed => stats.failures += 1,
            SampleStatus::Unsupported => stats.unsupported += 1,
            SampleStatus::Skipped => stats.skipped += 1,
        }
        stats.bytes = stats.bytes.saturating_add(sample.bytes);
    }
    stats.min_ms = latencies.iter().copied().reduce(f64::min);
    stats.max_ms = latencies.iter().copied().reduce(f64::max);
    stats.median_ms = median(&latencies);
    stats.p95_ms = percentile(&latencies, 0.95);
    stats.mean_ms =
        (!latencies.is_empty()).then(|| latencies.iter().sum::<f64>() / latencies.len() as f64);
    stats.parse_median_ms = median(&parse_times);
    stats.parse_p95_ms = percentile(&parse_times, 0.95);
    stats
}

pub fn median(values: &[f64]) -> Option<f64> {
    let sorted = finite_sorted(values);
    if sorted.is_empty() {
        return None;
    }
    let middle = sorted.len() / 2;
    if sorted.len().is_multiple_of(2) {
        Some((sorted[middle - 1] + sorted[middle]) / 2.0)
    } else {
        Some(sorted[middle])
    }
}

pub fn percentile(values: &[f64], percentile: f64) -> Option<f64> {
    let sorted = finite_sorted(values);
    if sorted.is_empty() || !percentile.is_finite() || !(0.0..=1.0).contains(&percentile) {
        return None;
    }
    if percentile == 0.0 {
        return sorted.first().copied();
    }
    let rank = (percentile * sorted.len() as f64).ceil() as usize;
    sorted
        .get(rank.saturating_sub(1).min(sorted.len() - 1))
        .copied()
}

fn finite_sorted(values: &[f64]) -> Vec<f64> {
    let mut sorted: Vec<f64> = values
        .iter()
        .copied()
        .filter(|value| value.is_finite())
        .collect();
    sorted.sort_by(f64::total_cmp);
    sorted
}
