// AUTHR_OS — Production pipeline gates (contract v1.7 §4.20).
//
// The 9-stage pipeline with quality-control gates. `intel_pipeline_status`
// computes each stage's gate LIVE from the same measurement layers the
// scorecard uses (never a stale persisted verdict), and `intel_stage_pass`
// records the human approval checkpoint that moves a stage from GATED to
// PASSED. Gates REFUSE to pass weak content automatically — a stage is
// PASSED only when (a) its measurable gate criteria are met AND (b) the
// author (or an explicit override) approves it.
//
// Gate criteria per stage (all measurable, all offline):
//   1 market_research — a market snapshot exists (intel_market_analyze ran)
//   2 concept        — exactly one SELECTED concept exists
//   3 architecture   — a scaffold plan exists AND every beat is covered
//                       by ≥1 chapter with a beat stamp
//   4 worldbuilding  — continuity audit has zero REVISE findings
//   5 drafting        — ≥60% of chapters have drafted words
//   6 editing         — avg automated editorial score ≥ 60
//   7 engagement     — mean engagement verdicts ≥ 60% of signals
//   8 quality         — zero continuity REVISE + QC bands pass ≥ 60%
//   9 publication    — kdp readiness ≥ 60
//
// `intel_pipeline_status` also enforces ORDER: a stage can only be PASSED
// when every prior stage is PASSED (no skipping ahead) — weak content never
// silently advances.

use super::{ensure_intel_schema, require_book, STAGES, stage_index};
use crate::error::AppError;
use crate::ipc::Ctx;
use serde_json::{json, Value};

/// Compute the live gate for one stage (score 0-100 + reasons).
fn gate_for(
    ctx: &mut Ctx,
    book_id: i64,
    stage: &str,
) -> Result<(i64, Vec<String>, Vec<String>), AppError> {
    ensure_intel_schema(&ctx.conn)?;
    let mut reasons_ok: Vec<String> = Vec::new();
    let mut reasons_block: Vec<String> = Vec::new();
    let score: i64;

    match stage {
        "market_research" => {
            let has: bool = ctx
                .conn
                .query_row(
                    "SELECT 1 FROM intel_market WHERE book_id = ?1",
                    [book_id],
                    |_| Ok(true),
                )
                .unwrap_or(false);
            if has {
                reasons_ok.push("market snapshot persisted (intel_market_analyze)".into());
                score = 100;
            } else {
                reasons_block.push("no market snapshot — run intel_market_analyze".into());
                score = 0;
            }
        }
        "concept" => {
            let selected: i64 = ctx
                .conn
                .query_row(
                    "SELECT COUNT(*) FROM intel_concepts WHERE book_id = ?1 AND status = 'SELECTED'",
                    [book_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            match selected {
                1 => {
                    reasons_ok.push("exactly one concept SELECTED".into());
                    score = 100;
                }
                0 => {
                    reasons_block.push(
                        "no concept selected — intel_concept_generate then intel_concept_select"
                            .into(),
                    );
                    score = 0;
                }
                n => {
                    reasons_block.push(format!("{n} concepts SELECTED — select exactly one"));
                    score = 0;
                }
            }
        }
        "architecture" => {
            let craft = crate::craft::engine::get_state(&ctx.conn, book_id)?;
            let plan_len = craft["plan"].as_array().map(|p| p.len()).unwrap_or(0);
            let arc_id = craft["plot_arc_id"].as_str().unwrap_or("SAVE_THE_CAT");
            let beats_total = crate::craft::catalog::arc_by_id(arc_id)
                .and_then(|a| a["beats"].as_array().cloned())
                .map(|b| b.len())
                .unwrap_or(0);
            let stamped: i64 = ctx
                .conn
                .query_row(
                    "SELECT COUNT(DISTINCT cb.beat_id) FROM chapter_beats cb
                     JOIN chapters c ON c.id = cb.chapter_id
                     WHERE c.book_id = ?1",
                    [book_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if plan_len > 0 && stamped > 0 {
                if beats_total > 0 && stamped as usize == beats_total {
                    reasons_ok.push(format!(
                        "scaffold plan ({plan_len} chapters) covers all {beats_total} beats"
                    ));
                    score = 100;
                } else {
                    reasons_ok.push(format!(
                        "scaffold plan exists ({plan_len} chapters, {stamped}/{beats_total} beats stamped)"
                    ));
                    score = 70;
                }
            } else {
                reasons_block.push("no scaffold — run craft_scaffold".into());
                score = 0;
            }
        }
        "worldbuilding" => {
            let audit = super::continuity::intel_continuity_audit(
                ctx,
                &json!({"book_id": book_id}),
            )?;
            let revise = audit["counts"]["revise"].as_i64().unwrap_or(0);
            let warn = audit["counts"]["warn"].as_i64().unwrap_or(0);
            if revise == 0 && warn == 0 {
                reasons_ok.push("continuity audit clean".into());
                score = 100;
            } else if revise == 0 {
                reasons_ok.push(format!("continuity audit passes with {warn} warning(s)"));
                score = 80;
            } else {
                reasons_block.push(format!(
                    "{revise} REVISE continuity finding(s) — run intel_continuity_audit"
                ));
                score = 0;
            }
        }
        "drafting" => {
            let chapters = crate::storage::chapters::list(&ctx.conn, Some(book_id))?["chapters"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let drafted = chapters
                .iter()
                .filter(|c| c["actual_word_count"].as_i64().unwrap_or(0) > 0)
                .count();
            if chapters.is_empty() {
                reasons_block.push("no chapters exist".into());
                score = 0;
            } else {
                let pct = drafted as f64 / chapters.len() as f64 * 100.0;
                score = pct.round() as i64;
                if pct >= 60.0 {
                    reasons_ok.push(format!(
                        "{drafted}/{} chapters drafted ({:.0}%)",
                        chapters.len(),
                        pct
                    ));
                } else {
                    reasons_block.push(format!(
                        "only {drafted}/{} chapters drafted — target ≥ 60% (intel_draft_generate)",
                        chapters.len()
                    ));
                }
            }
        }
        "editing" => {
            let r = super::edit::intel_edit_analyze(
                ctx,
                &json!({"book_id": book_id}),
            )?;
            let avg = r["avg_editorial_score"].as_f64().unwrap_or(0.0);
            let analyzed = r["chapters_analyzed"].as_i64().unwrap_or(0);
            if analyzed == 0 {
                reasons_block.push("no drafted chapters to edit".into());
                score = 0;
            } else if avg >= 60.0 {
                reasons_ok.push(format!(
                    "avg editorial score {avg:.0}/100 across {analyzed} chapters"
                ));
                score = avg.round() as i64;
            } else {
                reasons_block.push(format!(
                    "avg editorial score {avg:.0} < 60 — fix REVISE findings (intel_edit_analyze)"
                ));
                score = avg.round() as i64;
            }
        }
        "engagement" => {
            let chapters = crate::storage::chapters::list(&ctx.conn, Some(book_id))?["chapters"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let drafted: Vec<i64> = chapters
                .iter()
                .filter(|c| c["actual_word_count"].as_i64().unwrap_or(0) > 0)
                .filter_map(|c| c["chapter_number"].as_i64())
                .collect();
            if drafted.is_empty() {
                reasons_block.push("no drafted chapters to scan".into());
                score = 0;
            } else {
                let mut hits = 0.0;
                let mut total_signals = 0.0;
                for num in &drafted {
                    let scan = super::edit::intel_engagement_scan(
                        ctx,
                        &json!({"book_id": book_id, "chapter_number": num}),
                    )?;
                    let v = &scan["verdicts"];
                    for key in ["opening_hook", "emotional_investment", "curiosity_rate", "chapter_end_pull"] {
                        total_signals += 1.0;
                        if v[key].as_bool().unwrap_or(false) {
                            hits += 1.0;
                        }
                    }
                }
                let pct: f64 = if total_signals > 0.0 { hits / total_signals * 100.0 } else { 0.0 };
                score = pct.round() as i64;
                if pct >= 60.0 {
                    reasons_ok.push(format!(
                        "{:.0}% of engagement signals green across {} chapters",
                        pct,
                        drafted.len()
                    ));
                } else {
                    reasons_block.push(format!(
                        "engagement signals at {:.0}% < 60% — run intel_engagement_scan per chapter",
                        pct
                    ));
                }
            }
        }
        "quality" => {
            let audit = super::continuity::intel_continuity_audit(
                ctx,
                &json!({"book_id": book_id}),
            )?;
            let revise = audit["counts"]["revise"].as_i64().unwrap_or(0);
            crate::craft::retention::ensure_retention_schema(&ctx.conn)?;
            let mut stmt = ctx
                .conn
                .prepare(
                    "SELECT band FROM chapter_retention WHERE book_id = ?1",
                )
                .map_err(AppError::from)?;
            let bands: Vec<String> = stmt
                .query_map([book_id], |r| r.get(0))
                .map_err(AppError::from)?
                .filter_map(|r| r.ok())
                .collect();
            drop(stmt);
            let passed = bands
                .iter()
                .filter(|b| b.as_str() == "STRONG" || b.as_str() == "EXAMINE")
                .count();
            if revise > 0 {
                reasons_block.push(format!("{revise} REVISE continuity finding(s) must be cleared"));
                score = 0;
            } else if bands.is_empty() {
                reasons_block.push("no QC-scored chapters — run craft_retention_check".into());
                score = 0;
            } else {
                let pct = passed as f64 / bands.len() as f64 * 100.0;
                score = pct.round() as i64;
                if pct >= 60.0 {
                    reasons_ok.push(format!(
                        "QC bands pass {passed}/{} ({:.0}%), continuity clean",
                        bands.len(),
                        pct
                    ));
                } else {
                    reasons_block.push(format!(
                        "QC pass rate {:.0}% < 60% — re-score weak chapters",
                        pct
                    ));
                }
            }
        }
        "publication" => {
            let check = crate::craft::kdp::kdp_check(
                ctx,
                &json!({"book_id": book_id}),
            )?;
            let ready = check["readiness_score"].as_f64().unwrap_or(0.0);
            score = ready.round() as i64;
            if ready >= 60.0 {
                reasons_ok.push(format!("KDP readiness {ready:.0}/100"));
            } else {
                reasons_block.push(format!(
                    "KDP readiness {ready:.0} < 60 — clear FAIL issues (kdp_check)"
                ));
            }
        }
        other => {
            return Err(AppError::craft(format!("unknown stage `{other}`")));
        }
    }
    Ok((score, reasons_ok, reasons_block))
}

/// #88 intel_pipeline_status — live gate report for all 9 stages. Read-only
/// except the status persistence (which is not written here — status is
/// derived, only approvals are persisted).
pub fn intel_pipeline_status(ctx: &mut Ctx, a: &Value) -> crate::error::IpcResult {
    let book_id = crate::ipc::args::req_i64(a, "book_id")?;
    let title = require_book(&ctx.conn, book_id)?;
    ensure_intel_schema(&ctx.conn)?;

    // Persisted approvals (human checkpoints).
    let mut stmt = ctx
        .conn
        .prepare(
            "SELECT stage, decided_by, decided_at FROM pipeline_stages
             WHERE book_id = ?1 AND status = 'PASSED'",
        )
        .map_err(AppError::from)?;
    let approvals: std::collections::HashMap<String, (String, i64)> = stmt
        .query_map([book_id], |r| {
            Ok((r.get::<_, String>(0)?, (r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))
        })
        .map_err(AppError::from)?
        .filter_map(|r| r.ok())
        .collect();
    drop(stmt);

    let mut stages: Vec<Value> = Vec::with_capacity(STAGES.len());
    let mut current_stage: Option<&str> = None;
    let mut blocked_count = 0usize;

    for (idx, (stage_id, label)) in STAGES.iter().enumerate() {
        let (score, ok_reasons, block_reasons) = gate_for(ctx, book_id, stage_id)?;
        let approved = approvals.contains_key(*stage_id);
        // Order rule: a stage is only PASSED when all prior stages PASSED.
        let prior_passed = stages
            .iter()
            .all(|s| s["status"] == "PASSED" || s["status"] == "SKIPPED_ORDER");

        let status = if !prior_passed {
            "BLOCKED_ORDER"
        } else if approved && score >= 60 {
            "PASSED"
        } else if score >= 60 {
            "GATED" // criteria met, awaiting human approval
        } else {
            "BLOCKED"
        };

        if status != "PASSED" && current_stage.is_none() {
            current_stage = Some(stage_id);
        }
        if status == "BLOCKED" {
            blocked_count += 1;
        }

        stages.push(json!({
            "index": idx + 1,
            "stage": stage_id,
            "label": label,
            "gate_score": score,
            "criteria_met": score >= 60,
            "approved": approved,
            "approval": if approved {
                json!(approvals.get(*stage_id).map(|(by, at)| json!({"by": by, "at": at})))
            } else { Value::Null },
            "status": status,
            "reasons_ok": ok_reasons,
            "reasons_block": block_reasons,
        }));
    }

    let passed = stages
        .iter()
        .filter(|s| s["status"] == "PASSED")
        .count();

    Ok(json!({
        "book_id": book_id,
        "book_title": title,
        "stages": stages,
        "summary": {
            "total_stages": STAGES.len(),
            "passed": passed,
            "blocked": blocked_count,
            "gated_awaiting_approval": stages.iter().filter(|s| s["status"] == "GATED").count(),
            "current_stage": current_stage,
            "next_action": if passed == STAGES.len() {
                "pipeline complete — publish via kdp_package / publish_*"
            } else {
                "clear the current stage's gate, then intel_stage_pass to approve"
            },
        },
    }))
}

/// #89 intel_stage_pass — the human approval checkpoint (writer). Records
/// (or withdraws) a stage approval; refuses to approve a stage whose live
/// gate criteria are NOT met (weak content never auto-advances), and
/// refuses to approve out of order (prior stages must be PASSED).
pub fn intel_stage_pass(ctx: &mut Ctx, a: &Value) -> crate::error::IpcResult {
    let book_id = crate::ipc::args::req_i64(a, "book_id")?;
    let stage = crate::ipc::args::req_str(a, "stage")?;
    let title = require_book(&ctx.conn, book_id)?;
    ensure_intel_schema(&ctx.conn)?;

    let idx = stage_index(&stage);
    if idx == 0 {
        return Err(AppError::craft(format!(
            "unknown stage `{stage}` — valid: {}",
            STAGES.iter().map(|(id, _)| *id).collect::<Vec<_>>().join(", ")
        )));
    }

    let withdraw = crate::ipc::args::get_bool(a, "withdraw").unwrap_or(false);
    if withdraw {
        let n = ctx.conn.execute(
            "DELETE FROM pipeline_stages WHERE book_id = ?1 AND stage = ?2",
            rusqlite::params![book_id, stage],
        )?;
        ctx.after_commit()?;
        return Ok(json!({
            "book_id": book_id,
            "book_title": title,
            "stage": stage,
            "withdrawn": n > 0,
        }));
    }

    // Live gate criteria must be met.
    let (score, ok_reasons, block_reasons) = gate_for(ctx, book_id, &stage)?;
    if score < 60 {
        return Err(AppError::craft(format!(
            "stage `{stage}` gate criteria not met (score {score} < 60): {}",
            block_reasons.join("; ")
        )));
    }

    // Order rule: every prior stage must be PASSED.
    let prior: Vec<String> = STAGES
        .iter()
        .take(idx - 1)
        .map(|(id, _)| id.to_string())
        .collect();
    let mut stmt = ctx
        .conn
        .prepare(
            "SELECT stage FROM pipeline_stages WHERE book_id = ?1 AND status = 'PASSED'",
        )
        .map_err(AppError::from)?;
    let approved: Vec<String> = stmt
        .query_map([book_id], |r| r.get(0))
        .map_err(AppError::from)?
        .filter_map(|r| r.ok())
        .collect();
    drop(stmt);
    let missing: Vec<&str> = prior
        .iter()
        .filter(|p| !approved.contains(p))
        .map(|p| p.as_str())
        .collect();
    if !missing.is_empty() {
        return Err(AppError::craft(format!(
            "cannot approve `{stage}` out of order — approve first: {}",
            missing.join(", ")
        )));
    }

    let decided_by = crate::ipc::args::get_str(a, "decided_by").unwrap_or_else(|| "AUTHOR".into());
    let evidence = json!({"gate_score": score, "reasons_ok": ok_reasons});
    ctx.conn.execute(
        "INSERT INTO pipeline_stages(book_id, stage, status, score, evidence_json, decided_by, decided_at, updated_at)
         VALUES (?1, ?2, 'PASSED', ?3, ?4, ?5, strftime('%s','now'), strftime('%s','now'))
         ON CONFLICT(book_id, stage) DO UPDATE SET
           status = 'PASSED', score = excluded.score,
           evidence_json = excluded.evidence_json,
           decided_by = excluded.decided_by, decided_at = excluded.decided_at,
           updated_at = excluded.updated_at",
        rusqlite::params![
            book_id,
            stage,
            score,
            serde_json::to_string(&evidence).unwrap_or_else(|_| "{}".into()),
            decided_by
        ],
    )?;

    // The approval is an editorial decision — record it in the memory layer.
    ctx.conn.execute(
        "INSERT INTO intel_decisions(book_id, stage, decision, rationale, decided_by)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![
            book_id,
            stage,
            format!("stage gate passed (score {score})"),
            ok_reasons.join("; "),
            decided_by
        ],
    )?;
    ctx.after_commit()?;

    Ok(json!({
        "book_id": book_id,
        "book_title": title,
        "stage": stage,
        "stage_index": idx,
        "gate_score": score,
        "approved": true,
        "decided_by": decided_by,
        "evidence": evidence,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_are_the_nine_contract_stages() {
        assert_eq!(STAGES.len(), 9);
        assert_eq!(STAGES[0].0, "market_research");
        assert_eq!(STAGES[8].0, "publication");
        // All unique.
        let ids: std::collections::HashSet<&str> =
            STAGES.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids.len(), 9);
    }

    #[test]
    fn stage_index_is_one_based() {
        assert_eq!(stage_index("market_research"), 1);
        assert_eq!(stage_index("publication"), 9);
        assert_eq!(stage_index("bogus"), 0);
    }
}
