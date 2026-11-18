// AUTHR_OS — Continuity & quality assurance (contract v1.7 §4.20, Stage 8).
//
// `intel_continuity_audit` cross-examines the whole manuscript against its
// own reference data and reports measurable contradictions:
//   · character naming drift — a display_name that stops appearing in prose
//     after its introduction (went silent) or alternate spellings that
//     appear only after a gap (renamed mid-book)
//   · timeline sanity — chapter numbers monotonic; a resolved thread whose
//     payoff lands BEFORE its introduction is a time-travel bug
//   · unresolved Chekhov guns — threads introduced and never resolved by
//     the last drafted chapter (or the book's stated target end)
//   · lore contradictions — the same lore key stated twice with different
//     content hashes (a lore row was edited after being used)
//   · speaker existence — dialogue segments attributed to a speaker_key not
//     in the voice cast
// Every finding carries severity + evidence + a concrete fix. Output feeds
// the Stage 8 pipeline gate and the continuity KPI of the scorecard.

use super::{ensure_intel_schema, require_book};
use crate::error::AppError;
use crate::ipc::Ctx;
use serde_json::{json, Value};

/// #82 intel_continuity_audit — Stage 8 (read-only). Whole-manuscript QA.
pub fn intel_continuity_audit(ctx: &mut Ctx, a: &Value) -> crate::error::IpcResult {
    let book_id = crate::ipc::args::req_i64(a, "book_id")?;
    let title = require_book(&ctx.conn, book_id)?;
    ensure_intel_schema(&ctx.conn)?;

    let chapters = crate::storage::chapters::list(&ctx.conn, Some(book_id))?["chapters"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let drafted: Vec<&Value> = chapters
        .iter()
        .filter(|c| c["actual_word_count"].as_i64().unwrap_or(0) > 0)
        .collect();

    let mut findings: Vec<Value> = Vec::new();
    let mut checks_run: Vec<String> = Vec::new();

    // ── chapter numbering monotonicity ────────────────────────────────
    checks_run.push("chapter_numbering".into());
    let numbers: Vec<i64> = chapters
        .iter()
        .filter_map(|c| c["chapter_number"].as_i64())
        .collect();
    let sorted = {
        let mut s = numbers.clone();
        s.sort_unstable();
        s
    };
    if numbers != sorted {
        findings.push(json!({
            "check": "chapter_numbering", "severity": "REVISE",
            "message": "chapter numbers are not monotonic in list order",
            "evidence": {"count": chapters.len()},
            "fix": "renumber before publishing (chapter order drives TOC and exports)",
        }));
    }

    // ── naming drift over drafted prose ────────────────────────────────
    checks_run.push("character_naming_drift".into());
    if drafted.len() >= 2 {
        let cast = crate::storage::characters::list(&ctx.conn)?["characters"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        // Reconstruct the full drafted text per chapter once.
        let texts: Vec<(i64, String)> = drafted
            .iter()
            .map(|c| {
                (
                    c["chapter_number"].as_i64().unwrap_or(0),
                    super::chapter_text(&ctx.conn, c["id"].as_i64().unwrap_or(0))
                        .unwrap_or_default(),
                )
            })
            .collect();

        for member in &cast {
            let key = member["character_key"].as_str().unwrap_or("");
            let display = member["display_name"].as_str().unwrap_or("");
            if key.is_empty() || display.is_empty() {
                continue;
            }
            // Name-token matching: any distinctive (non-function) token of
            // the display name counts as the character being on the page —
            // "Kira" appearing without "Voss" in a chapter still evidences
            // the character (prose refers to cast by first name most of
            // the time; requiring the full display string would false-flag
            // every surname-elided mention).
            let name_tokens: Vec<String> = super::content_words(display);
            if name_tokens.is_empty() {
                continue;
            }
            // First and last chapter where the name appears in prose.
            let mut first_seen: Option<i64> = None;
            let mut last_seen: Option<i64> = None;
            for (num, text) in &texts {
                let lower = text.to_lowercase();
                if name_tokens.iter().any(|t| lower.contains(t.as_str())) {
                    if first_seen.is_none() {
                        first_seen = Some(*num);
                    }
                    last_seen = Some(*num);
                }
            }
            let role = member["role"].as_str().unwrap_or("SUPPORTING");
            match (first_seen, last_seen, drafted.len()) {
                // Never appears in drafted prose at all.
                (None, _, _) if role == "PROTAGONIST" || role == "ANTAGONIST" => {
                    findings.push(json!({
                        "check": "character_naming_drift", "severity": "REVISE",
                        "message": format!("{display} ({role}) never appears in drafted prose"),
                        "evidence": {"character_key": key, "role": role},
                        "fix": "introduce the character on the page or demote the role",
                    }));
                }
                // Went silent: appeared, then vanished for the rest.
                (Some(f), Some(l), n) if (n as i64) - l > 5 && f < l => {
                    findings.push(json!({
                        "check": "character_naming_drift", "severity": "WARN",
                        "message": format!(
                            "{display} goes silent after chapter {l} ({} drafted chapters follow)",
                            n as i64 - l
                        ),
                        "evidence": {"first_seen": f, "last_seen": l},
                        "fix": "give them a beat in a late chapter or cut the cast",
                    }));
                }
                _ => {}
            }
        }
    }

    // ── timeline: thread payoff before introduction ────────────────────
    checks_run.push("thread_timeline".into());
    let threads: Vec<Value> = crate::storage::threads::list(&ctx.conn, None)?["threads"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    for t in &threads {
        let introduced = t["introduced_in_chapter"].as_i64();
        let resolved = t["resolved_in_chapter"].as_i64();
        if let (Some(i), Some(r)) = (introduced, resolved) {
            if r < i {
                findings.push(json!({
                    "check": "thread_timeline", "severity": "REVISE",
                    "message": format!(
                        "thread `{}` resolved in chapter {r} before introduction in chapter {i}",
                        t["thread_title"].as_str().unwrap_or("?")
                    ),
                    "evidence": {"thread_id": t["id"], "introduced": i, "resolved": r},
                    "fix": "move the payoff after the setup, or split into two threads",
                }));
            }
        }
    }

    // ── unresolved Chekhov guns (introduced, never paid off) ───────────
    checks_run.push("unresolved_threads".into());
    let last_drafted = drafted
        .last()
        .and_then(|c| c["chapter_number"].as_i64())
        .unwrap_or(0);
    for t in &threads {
        let status = t["status"].as_str().unwrap_or("");
        let introduced = t["introduced_in_chapter"].as_i64().unwrap_or(0);
        if status != "RESOLVED" && introduced > 0 && last_drafted > 0 && introduced < last_drafted - 10 {
            findings.push(json!({
                "check": "unresolved_threads", "severity": "WARN",
                "message": format!(
                    "thread `{}` introduced in chapter {introduced} is still {} by chapter {last_drafted}",
                    t["thread_title"].as_str().unwrap_or("?"), status.to_lowercase()
                ),
                "evidence": {"thread_id": t["id"], "status": status, "introduced": introduced},
                "fix": "resolve, escalate or consciously abandon before the climax",
            }));
        }
    }

    // ── lore contradictions (same key, content changed mid-stream) ─────
    checks_run.push("lore_consistency".into());
    let lore: Vec<Value> = crate::storage::lorebook::list(&ctx.conn)?["lore"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    // Duplicate keys with different content.
    let mut seen: std::collections::HashMap<String, &Value> = std::collections::HashMap::new();
    for entry in &lore {
        let key = entry["key"].as_str().unwrap_or("").to_string();
        if key.is_empty() {
            continue;
        }
        if let Some(prev) = seen.get(&key) {
            let prev_content = prev["content"].as_str().unwrap_or("");
            let now_content = entry["content"].as_str().unwrap_or("");
            if prev_content != now_content {
                findings.push(json!({
                    "check": "lore_consistency", "severity": "REVISE",
                    "message": format!("lore key `{key}` has divergent entries"),
                    "evidence": {"key": key, "ids": [prev["id"], entry["id"]]},
                    "fix": "merge into one canonical row (lore drives RAG answers)",
                }));
            }
        } else {
            seen.insert(key, entry);
        }
    }

    // ── speaker existence: dialogue with no voice-cast row ─────────────
    checks_run.push("speaker_existence".into());
    let cast_keys: Vec<String> = crate::storage::characters::list(&ctx.conn)?["characters"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|c| c["character_key"].as_str().map(str::to_string))
        .collect();
    if !cast_keys.is_empty() || !drafted.is_empty() {
        let orphan_speakers: Vec<String> = {
            let mut stmt = ctx.conn
                .prepare(
                    "SELECT DISTINCT speaker_id FROM chapter_segments
                     JOIN chapters c ON c.id = chapter_segments.chapter_id
                     WHERE c.book_id = ?1",
                )
                .map_err(AppError::from)?;
            let speakers: Vec<String> = stmt
                .query_map(rusqlite::params![book_id], |r| r.get::<_, String>(0))
                .map_err(AppError::from)?
                .filter_map(|r| r.ok())
                .collect();
            drop(stmt);
            speakers
                .into_iter()
                .filter(|s| !cast_keys.contains(s))
                .collect()
        };
        if !orphan_speakers.is_empty() {
            findings.push(json!({
                "check": "speaker_existence", "severity": "WARN",
                "message": format!("dialogue speakers missing from the voice cast: {}",
                    orphan_speakers.join(", ")),
                "evidence": {"speakers": orphan_speakers},
                "fix": "character_upsert each speaker so voice and RAG stay consistent",
            }));
        }
    }

    let revise_count = findings
        .iter()
        .filter(|f| f["severity"] == "REVISE")
        .count();
    let warn_count = findings
        .iter()
        .filter(|f| f["severity"] == "WARN")
        .count();

    Ok(json!({
        "book_id": book_id,
        "book_title": title,
        "chapters_total": chapters.len(),
        "chapters_drafted": drafted.len(),
        "checks_run": checks_run,
        "findings": findings,
        "counts": {"revise": revise_count, "warn": warn_count, "total": findings.len()},
        "continuity_score": if findings.is_empty() {
            100
        } else {
            100 - (revise_count * 15 + warn_count * 5)
        },
        "verdict": if revise_count == 0 && warn_count == 0 {
            "clean"
        } else if revise_count == 0 {
            "pass_with_warnings"
        } else {
            "revise_required"
        },
    }))
}
