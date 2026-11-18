// AUTHR_OS — aggregate run-usage ledger (audit scorecard: run-cost governance).
//
// One JSON line per billable AI surface call (LLM generation, TTS synthesis)
// appended to `<bundle>/run_usage.jsonl` inside the bundle jail — the ledger
// travels with project_export. Before each billable call the projected token
// cost is checked against the per-book aggregate budget; over budget fails
// CLOSED with `AI_ERROR` before any spend happens. Per-call clamps
// (max_tokens 1–4096) still apply on top.
//
// Additive-only by design: no DB schema change, no new contract command —
// the ledger is plain JSONL that tests and the ops layer can read directly.
// Coverage note: LLM + TTS are the dominant spend surfaces; embedding calls
// are priced orders of magnitude lower and are not metered yet.

use crate::error::AppError;
use serde_json::json;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;

/// Default aggregate budget per book: a runaway-run stop, not a usage limit.
/// A full book is O(10^5) tokens; 20M is roughly 100x that.
const DEFAULT_BUDGET_TOKENS: u64 = 20_000_000;

/// ~4 chars/token heuristic for English prose — right scale for a meter.
pub fn estimate_tokens(text: &str) -> u64 {
    (text.chars().count() as u64).div_ceil(4)
}

/// Optional per-call override: `budget_tokens` > 0 wins over the default.
pub fn resolve_budget(args: &serde_json::Value) -> u64 {
    args.get("budget_tokens")
        .and_then(|v| v.as_i64())
        .filter(|b| *b > 0)
        .map(|b| b as u64)
        .unwrap_or(DEFAULT_BUDGET_TOKENS)
}

fn ledger_path(root: &Path) -> std::path::PathBuf {
    root.join("run_usage.jsonl")
}

/// Append one usage record. Create-on-append keeps concurrent dispatches
/// (fresh connection per call) writing one line each without clobbering.
pub fn append(root: &Path, command: &str, tokens_in: u64, tokens_out: u64) -> Result<(), AppError> {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = json!({
        "command": command,
        "tokens_in": tokens_in,
        "tokens_out": tokens_out,
        "recorded_at": secs,
    })
    .to_string();
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(ledger_path(root))
        .map_err(|e| AppError::storage(format!("open usage ledger: {e}")))?;
    writeln!(f, "{line}").map_err(|e| AppError::storage(format!("append usage ledger: {e}")))?;
    Ok(())
}

/// Aggregate tokens (in + out) recorded so far for this book.
pub fn total_tokens(root: &Path) -> Result<u64, AppError> {
    let p = ledger_path(root);
    if !p.exists() {
        return Ok(0);
    }
    let f = std::fs::File::open(&p).map_err(|e| AppError::storage(format!("read usage ledger: {e}")))?;
    let mut total = 0u64;
    for line in BufReader::new(f).lines() {
        let line = line.map_err(|e| AppError::storage(format!("read usage ledger: {e}")))?;
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
            total += v["tokens_in"].as_u64().unwrap_or(0) + v["tokens_out"].as_u64().unwrap_or(0);
        }
    }
    Ok(total)
}

/// Fail-closed budget check: projected spend must fit the remaining budget.
/// `projected` is the caller's estimate for the call about to be made.
pub fn enforce(root: &Path, budget_tokens: u64, projected: u64) -> Result<(), AppError> {
    let used = total_tokens(root)?;
    if used.saturating_add(projected) > budget_tokens {
        return Err(AppError::ai(format!(
            "aggregate run budget exceeded: {used} tokens used + {projected} projected \
             > {budget_tokens} budget — trim the run or pass a higher budget_tokens"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp_root(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "authr_usage_{tag}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn estimate_tokens_is_chars_over_four() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("abcdefgh"), 2); // 8 chars → 2 tokens
        assert_eq!(estimate_tokens("abc"), 1); // ceil(3/4)
    }

    #[test]
    fn ledger_append_read_sum_roundtrip() {
        let root = tmp_root("roundtrip");
        append(&root, "local_llm_generate", 100, 50).unwrap();
        append(&root, "audio_synthesize", 40, 0).unwrap();
        assert_eq!(total_tokens(&root).unwrap(), 190);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn total_tokens_on_missing_ledger_is_zero() {
        let root = tmp_root("empty");
        assert_eq!(total_tokens(&root).unwrap(), 0);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn budget_enforcement_fails_closed_at_threshold() {
        let root = tmp_root("enforce");
        append(&root, "local_llm_generate", 900, 90).unwrap();
        // 990 used + 20 projected <= 1010 budget → pass (boundary)
        enforce(&root, 1010, 20).unwrap();
        // 990 used + 20 projected > 1009 budget → AI_ERROR
        let err = enforce(&root, 1009, 20).unwrap_err();
        assert_eq!(err.code, "AI_ERROR");
        assert!(err.message.contains("budget"), "{}", err.message);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn resolve_budget_prefers_positive_override() {
        let mut a = serde_json::json!({ "budget_tokens": 500 });
        assert_eq!(resolve_budget(&a), 500);
        a = serde_json::json!({ "budget_tokens": 0 }); // 0 → not an override
        assert_eq!(resolve_budget(&a), DEFAULT_BUDGET_TOKENS);
        a = serde_json::json!({ "budget_tokens": -3 });
        assert_eq!(resolve_budget(&a), DEFAULT_BUDGET_TOKENS);
        a = serde_json::json!({});
        assert_eq!(resolve_budget(&a), DEFAULT_BUDGET_TOKENS);
    }
}
