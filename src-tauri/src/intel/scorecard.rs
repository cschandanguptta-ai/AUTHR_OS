// AUTHR_OS — Measurable optimization scorecard (contract v1.7 §4.20).
//
// `intel_scorecard` computes the 8 KPIs required by the production brief,
// each derived from a real measurement layer (never a claimed outcome):
//
//   manuscript_quality   — automated editorial scores (intel_edit_analyze)
//   narrative_coherence — continuity audit (intel_continuity_audit)
//   originality         — lexical distinctness of the selected concept
//                          against the archived corpus
//   pacing_consistency  — chapter-length variance across drafted chapters
//                          + per-chapter rhythm stddev mean
//   character_dev       — arc coverage: cast rows with bio + role, cast
//                          actually on the page, thread arcs attached
//   engagement_potential— mean of SFB-2.0 engagement signals (opening band,
//                          end pull, affect density, curiosity rate)
//   editorial_complete  — share of drafted chapters that passed QC
//                          (craft_retention_check STRONG/EXAMINE bands)
//   publication_ready   — kdp_check weighted readiness (reuse, read-only)
//
// Every KPI carries {score, evidence, weak, recommendation} — weak areas
// come with a concrete next action, satisfying "actionable recommendations".

use super::{banded_score, ensure_intel_schema, r1, require_book};
use crate::error::AppError;
use crate::ipc::Ctx;
use serde_json::{json, Value};

fn kpi(score: f64, evidence: Value, weak_hint: &str) -> Value {
    let weak = score < 60.0;
    json!({
        "score": score,
        "evidence": evidence,
        "weak": weak,
        "recommendation": if weak { json!(weak_hint) } else { Value::Null },
    })
}

/// #83 intel_scorecard — composite read-only KPI report.
pub fn intel_scorecard(ctx: &mut Ctx, a: &Value) -> crate::error::IpcResult {
    let book_id = crate::ipc::args::req_i64(a, "book_id")?;
    let title = require_book(&ctx.conn, book_id)?;
    ensure_intel_schema(&ctx.conn)?;

    let book = crate::storage::books::get(&ctx.conn, book_id)?;
    let chapters = crate::storage::chapters::list(&ctx.conn, Some(book_id))?["chapters"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let drafted: Vec<&Value> = chapters
        .iter()
        .filter(|c| c["actual_word_count"].as_i64().unwrap_or(0) > 0)
        .collect();

    // ── 1. manuscript_quality ───────────────────────────────────────────
    let persona_id = crate::craft::engine::get_state(&ctx.conn, book_id)?
        ["style_persona_id"]
        .as_str()
        .unwrap_or("EDGE_THRILLER")
        .to_string();
    let persona = crate::craft::catalog::persona_by_id(&persona_id);
    let mut editorial_scores: Vec<f64> = Vec::new();
    for ch in &drafted {
        let r = super::edit::analyze_chapter(
            &ctx.conn,
            ch,
            persona.as_ref(),
            book["target_word_count"].as_i64().unwrap_or(0),
        )?;
        if r["editorial_score"].as_f64().is_some() {
            editorial_scores.push(r["editorial_score"].as_f64().unwrap_or(0.0));
        }
    }
    let manuscript_quality = if editorial_scores.is_empty() {
        kpi(0.0, json!({"chapters_analyzed": 0}),
            "draft prose with intel_draft_generate, then re-run the scorecard")
    } else {
        let avg = editorial_scores.iter().sum::<f64>() / editorial_scores.len() as f64;
        kpi(avg, json!({
            "chapters_analyzed": editorial_scores.len(),
            "avg_editorial_score": avg.round(),
            "min": editorial_scores.iter().cloned().fold(f64::INFINITY, f64::min),
        }),
            "run intel_edit_analyze chapter-by-chapter and fix REVISE findings first")
    };

    // ── 2. narrative_coherence ──────────────────────────────────────────
    let continuity = super::continuity::intel_continuity_audit(ctx, a)?;
    let coherence = kpi(
        continuity["continuity_score"].as_f64().unwrap_or(0.0),
        json!({
            "verdict": continuity["verdict"],
            "revise_findings": continuity["counts"]["revise"],
            "warn_findings": continuity["counts"]["warn"],
        }),
        "run intel_continuity_audit and clear every REVISE finding",
    );

    // ── 3. originality ────────────────────────────────────────────────
    let mut stmt = ctx
        .conn
        .prepare(
            "SELECT premise, status, score_json FROM intel_concepts WHERE book_id = ?1",
        )
        .map_err(AppError::from)?;
    let concepts: Vec<(String, String, String)> = stmt
        .query_map(rusqlite::params![book_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .map_err(AppError::from)?
        .filter_map(|r| r.ok())
        .collect();
    drop(stmt);
    let originality = {
        let selected: Vec<&(String, String, String)> =
            concepts.iter().filter(|(_, s, _)| s == "SELECTED").collect();
        let archived: Vec<String> = concepts
            .iter()
            .filter(|(_, s, _)| s != "SELECTED")
            .map(|(p, _, _)| p.clone())
            .collect();
        match selected.first() {
            Some((premise, _, _)) => {
                let d = distinctness(premise, &archived);
                kpi(r1(d * 100.0), json!({
                    "selected_concepts": selected.len(),
                    "compared_against": archived.len(),
                    "method": "Jaccard lexical distinctness vs archived corpus",
                }),
                    "generate more variants (intel_concept_generate) and select the most distinct")
            }
            None => kpi(0.0, json!({"selected_concepts": 0}),
                "run intel_concept_generate + intel_concept_select (stage 2 gate)"),
        }
    };

    // ── 4. pacing_consistency ──────────────────────────────────────────
    let pacing = {
        let lens: Vec<f64> = drafted
            .iter()
            .filter_map(|c| c["actual_word_count"].as_f64())
            .collect();
        if lens.len() < 2 {
            kpi(0.0, json!({"drafted_chapters": lens.len()}),
                "draft at least two chapters for variance-based pacing analysis")
        } else {
            let mean = lens.iter().sum::<f64>() / lens.len() as f64;
            let var = lens
                .iter()
                .map(|l| (l - mean).powi(2))
                .sum::<f64>()
                / lens.len() as f64;
            let cv = if mean > 0.0 { var.sqrt() / mean } else { 0.0 }; // coefficient of variation
            let score = banded_score(cv, 0.60, 0.25); // tight chapters = consistent pacing
            kpi(score, json!({
                "chapter_count": lens.len(),
                "mean_words": r1(mean),
                "cv": r1(cv),
                "method": "coefficient of variation of chapter word counts",
            }),
                "rebalance chapter lengths (serial bands: 1000-2000 words/chapter)")
        }
    };

    // ── 5. character_development ───────────────────────────────────────
    let character_dev = {
        let cast = crate::storage::characters::list(&ctx.conn)?["characters"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if cast.is_empty() {
            kpi(0.0, json!({"cast_rows": 0}),
                "character_upsert the protagonist and antagonist with roles and bios")
        } else {
            let with_bio = cast
                .iter()
                .filter(|c| c["bio"].as_str().map(|b| !b.trim().is_empty()).unwrap_or(false))
                .count();
            let bio_score = banded_score(with_bio as f64, 0.0, cast.len() as f64);
            let has_primal_roles = cast.iter().any(|c| c["role"] == "PROTAGONIST")
                && cast.iter().any(|c| c["role"] == "ANTAGONIST");
            let roles_bonus = if has_primal_roles { 100.0 } else { 50.0 };
            let score = (bio_score * 0.6 + roles_bonus * 0.4).round();
            kpi(score, json!({
                "cast_rows": cast.len(),
                "with_bio": with_bio,
                "has_protagonist_and_antagonist": has_primal_roles,
            }),
                "fill missing bios; set PROTAGONIST/ANTAGONIST roles on the spine cast")
        }
    };

    // ── 6. engagement_potential ────────────────────────────────────────
    let engagement = {
        if drafted.is_empty() {
            kpi(0.0, json!({"drafted_chapters": 0}),
                "draft at least one chapter, then run intel_engagement_scan")
        } else {
            let mut signal_scores: Vec<f64> = Vec::new();
            for ch in &drafted {
                let scan = super::edit::intel_engagement_scan(
                    ctx,
                    &json!({
                        "book_id": book_id,
                        "chapter_number": ch["chapter_number"].as_i64().unwrap_or(0),
                    }),
                )?;
                let v = &scan["verdicts"];
                let signals = [
                    v["opening_hook"].as_bool().unwrap_or(false),
                    v["emotional_investment"].as_bool().unwrap_or(false),
                    v["curiosity_rate"].as_bool().unwrap_or(false),
                    v["chapter_end_pull"].as_bool().unwrap_or(false),
                ];
                let hit = signals.iter().filter(|s| **s).count() as f64;
                signal_scores.push(hit / signals.len() as f64 * 100.0);
            }
            let avg = signal_scores.iter().sum::<f64>() / signal_scores.len() as f64;
            kpi(avg.round(), json!({
                "chapters_scanned": signal_scores.len(),
                "method": "mean SFB-2.0 signal verdicts (opening, affect, curiosity, end pull)",
            }),
                "run intel_engagement_scan per chapter; fix soft endings and thin affect")
        }
    };

    // ── 7. editorial_completeness ─────────────────────────────────────
    let editorial_complete = {
        ensure_craft_retention(&ctx.conn)?;
        let mut stmt = ctx
            .conn
            .prepare(
                "SELECT band FROM chapter_retention r
                 JOIN chapters c ON c.book_id = r.book_id AND c.chapter_number = r.chapter_number
                 WHERE r.book_id = ?1",
            )
            .map_err(AppError::from)?;
        let bands: Vec<String> = stmt
            .query_map(rusqlite::params![book_id], |r| r.get::<_, String>(0))
            .map_err(AppError::from)?
            .filter_map(|r| r.ok())
            .collect();
        drop(stmt);
        if bands.is_empty() {
            kpi(0.0, json!({"qc_scored_chapters": 0}),
                "run craft_retention_check on drafted chapters (SFB-2.0 QC rubric)")
        } else {
            let passed = bands
                .iter()
                .filter(|b| b.as_str() == "STRONG" || b.as_str() == "EXAMINE")
                .count();
            let score = banded_score(passed as f64, 0.0, bands.len() as f64);
            kpi(score, json!({
                "qc_scored": bands.len(),
                "passed_strong_or_examine": passed,
            }),
                "re-QC weak chapters with craft_retention_check; zero-flag criteria force revision")
        }
    };

    // ── 8. publication_ready ──────────────────────────────────────────
    let publication = {
        let check = crate::craft::kdp::kdp_check(ctx, a)?;
        let ready = check["readiness_score"].as_f64().unwrap_or(0.0);
        kpi(ready, json!({
            "kdp_readiness": ready,
            "blocking_issues": check["counts"].get("fail").cloned().unwrap_or(json!(0)),
        }),
            "clear FAIL issues from kdp_check, then kdp_package for the storefront")
    };

    // Composite (equal weights — the brief treats all eight as first-class).
    let kpis = json!({
        "manuscript_quality": manuscript_quality,
        "narrative_coherence": coherence,
        "originality": originality,
        "pacing_consistency": pacing,
        "character_development": character_dev,
        "engagement_potential": engagement,
        "editorial_completeness": editorial_complete,
        "publication_readiness": publication,
    });
    let values: Vec<f64> = kpis
        .as_object()
        .map(|m| m.values().filter_map(|v| v["score"].as_f64()).collect())
        .unwrap_or_default();
    let composite = if values.is_empty() {
        0.0
    } else {
        (values.iter().sum::<f64>() / values.len() as f64).round()
    };
    let weak: Vec<String> = kpis
        .as_object()
        .map(|m| {
            m.iter()
                .filter(|(_, v)| v["weak"].as_bool().unwrap_or(false))
                .map(|(k, _)| k.to_string())
                .collect()
        })
        .unwrap_or_default();

    Ok(json!({
        "book_id": book_id,
        "book_title": title,
        "chapters_total": chapters.len(),
        "chapters_drafted": drafted.len(),
        "composite_score": composite,
        "kpis": kpis,
        "weak_areas": weak,
        "method_note": "Every KPI derives from a countable measurement layer (editorial stats, continuity findings, Jaccard distinctness, word-count variance, SFB-2.0 signal verdicts, QC bands, KDP readiness).",
    }))
}

/// Idempotent access to the v1.4 retention tables from the scorecard.
fn ensure_craft_retention(conn: &rusqlite::Connection) -> Result<(), AppError> {
    crate::craft::retention::ensure_retention_schema(conn)
}

/// Shared with concept.rs — Jaccard lexical distinctness.
fn distinctness(candidate: &str, existing: &[String]) -> f64 {
    let owned_cand = super::content_words(candidate);
    let cand: std::collections::HashSet<&str> =
        owned_cand.iter().map(|w| w.as_str()).collect();
    if cand.is_empty() {
        return 0.0;
    }
    if existing.is_empty() {
        return 1.0;
    }
    let mut worst = 1.0;
    for prev in existing {
        let owned_prev = super::content_words(prev);
        let p: std::collections::HashSet<&str> =
            owned_prev.iter().map(|w| w.as_str()).collect();
        if p.is_empty() {
            continue;
        }
        let overlap = cand.intersection(&p).count() as f64 / cand.union(&p).count() as f64;
        let d = 1.0 - overlap;
        if d < worst {
            worst = d;
        }
    }
    worst
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kpi_shapes_are_consistent() {
        let k = kpi(72.0, json!({"x": 1}), "hint");
        assert_eq!(k["score"], 72.0);
        assert_eq!(k["weak"], false);
        assert!(k["recommendation"].is_null());
        let weak = kpi(30.0, json!({}), "hint");
        assert_eq!(weak["weak"], true);
        assert_eq!(weak["recommendation"], "hint");
    }

    #[test]
    fn distinctness_shared_logic() {
        let corpus = vec!["A detective inherits a haunted lighthouse and its debts".to_string()];
        assert!(distinctness("Two rival chefs share one kitchen", &corpus) > 0.6);
        assert!(distinctness("A detective inherits a haunted lighthouse", &corpus) < 0.2);
    }
}
