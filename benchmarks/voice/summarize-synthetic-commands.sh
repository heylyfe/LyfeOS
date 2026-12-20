#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"
corpus="synthetic-commands.corpus.json"
report="results/linux-synthetic-commands.json"
output="results/linux-synthetic-commands-summary.json"

jq -n --slurpfile corpus "$corpus" --slurpfile report "$report" '
  def empty_final_error:
    .status == "error"
    and ((.error // "") | contains("provider produced an empty final transcript"));
  def summarize($rows):
    [$rows[] | select(.wer != null) | .wer] as $wer
    | [$rows[] | select(.exact_match != null) | if .exact_match then 1 else 0 end] as $exact
    | {
        clips: ($rows | length),
        provider_measured: ([$rows[] | select(.provider_status == "measured")] | length),
        provider_errors: ([$rows[] | select(.provider_status == "error")] | length),
        empty_final_errors_scored_as_empty: ([$rows[] | select(.score_kind == "empty_final_error_scored_as_empty_hypothesis")] | length),
        scored_quality_trials: ($wer | length),
        exact_matches: ([$rows[] | select(.exact_match == true)] | length),
        exact_match_rate: (if ($exact | length) == 0 then null else ($exact | add) / ($exact | length) end),
        mean_wer: (if ($wer | length) == 0 then null else ($wer | add) / ($wer | length) end)
      };
  [
    $report[0].providers[0].trials[] as $trial
    | $corpus[0].samples[]
    | select(.id == $trial.sample_id)
    | ($trial | empty_final_error) as $empty
    | {
        id: .id,
        language: .language,
        intent: .intent,
        reference: .reference,
        provider_status: $trial.status,
        provider_error: $trial.error,
        hypothesis: (
          if $trial.status == "measured" then ($trial.transcript // "")
          elif $empty then ""
          else null
          end
        ),
        score_kind: (
          if $trial.status == "measured" then "measured_hypothesis"
          elif $empty then "empty_final_error_scored_as_empty_hypothesis"
          else "unscored_error"
          end
        ),
        wer: (
          if $trial.status == "measured" then $trial.wer
          elif $empty then 1
          else null
          end
        ),
        exact_match: (
          if $trial.status == "measured" then $trial.exact_match
          elif $empty then false
          else null
          end
        )
      }
  ] as $rows
  | {
      schema_version: "1.0.0",
      evaluation_label: "synthetic_espeak_to_tinyasr_not_independent_accuracy",
      source_report: "results/linux-synthetic-commands.json",
      source_report_created_at_unix_ms: $report[0].created_at_unix_ms,
      corpus_sha256: $report[0].corpus_sha256,
      quality_convention: "Provider errors remain errors. Only the explicit empty-final-transcript provider error is additionally scored as an empty hypothesis for synthetic intelligibility WER (all reference words deleted) and exact match (false). Other errors remain unscored. Latency and resource aggregates in the raw report include measured provider calls only.",
      warning: "SYNTHETIC ENGINE ROUND TRIP ONLY. No human speakers; not independent, natural-speech, intent-execution, wake-word, Windows, or owner-hardware accuracy evidence.",
      overall: summarize($rows),
      by_language: {
        en: summarize([$rows[] | select(.language == "en")]),
        fr: summarize([$rows[] | select(.language == "fr")])
      },
      trials: $rows
    }
' > "$output"
