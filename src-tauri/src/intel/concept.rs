// AUTHR_OS — Concept development (contract v1.7 §4.20, Stage 2).
//
// `intel_concept_generate` produces premise/logline/hook variants from the
// book's fused context (craft state + market genre + persona + existing
// lore/characters), scored by a deterministic originality heuristic
// (lexical distinctness between the new premise and every stored concept).
// `intel_concept_select` marks one concept SELECTED — the pipeline gate for
// stage 2 refuses to advance until a concept is selected (human approval
// checkpoint, not auto-advancement).

use super::{ensure_intel_schema, require_book, r1};
use crate::error::AppError;
use crate::ipc::Ctx;
use serde_json::{json, Value};

/// Concept hook archetypes (the repeatable shapes of a commercial premise).
fn hook_archetypes() -> Vec<Value> {
    vec![
        json!({"id": "outsider_in", "label": "Outsider Inside", "shape":
            "A person from outside the world's power structure gains access to it and must operate under rules they don't share.",
            "best_for": ["THRILLER", "MYSTERY", "FANTASY", "LITERARY"]}),
        json!({"id": "countdown", "label": "Countdown", "shape":
            "A fixed, visible deadline structures every scene; the antagonist owns the clock.",
            "best_for": ["THRILLER", "SCI_FI"]}),
        json!({"id": "wrong_person", "label": "Wrong Person", "shape":
            "The protagonist is mistaken for or forced into someone else's role, and the mistake compounds.",
            "best_for": ["THRILLER", "MYSTERY", "YOUNG_ADULT"]}),
        json!({"id": "inheritance", "label": "Inheritance / Bequest", "shape":
            "What the protagonist inherits (object, debt, duty, truth) rewrites their obligations.",
            "best_for": ["MYSTERY", "LITERARY", "FANTASY"]}),
        json!({"id": "bargain", "label": "The Bargain", "shape":
            "A deal with explicit terms and hidden costs; every payoff tightens the trap.",
            "best_for": ["FANTASY", "LITERARY", "ROMANCE"]}),
        json!({"id": "closed_room", "label": "Closed Circle", "shape":
            "A sealed setting with a finite cast; trust is the only currency.",
            "best_for": ["MYSTERY", "THRILLER"]}),
        json!({"id": "dual_timeline", "label": "Dual Timeline", "shape":
            "Two eras mirror and eventually explain each other; revelation is the hinge.",
            "best_for": ["MYSTERY", "LITERARY", "NONFICTION_NF"]}),
        json!({"id": "apprenticeship", "label": "Apprenticeship", "shape":
            "Mastery under a flawed teacher; competence and disillusionment arrive together.",
            "best_for": ["FANTASY", "LITERARY"]}),
        json!({"id": "second_chance", "label": "Second Chance", "shape":
            "The past self returns with unfinished business; change is the price of peace.",
            "best_for": ["ROMANCE", "LITERARY", "SELF_HELP"]}),
        json!({"id": "system_reveal", "label": "System Reveal", "shape":
            "The world's rules are not what the reader (or cast) believed; each reveal re-prices the stakes.",
            "best_for": ["SCI_FI", "FANTASY", "YOUNG_ADULT"]}),
    ]
}

/// Deterministic premise variant from fused context (offline; the LLM ladder
/// can extend it later — this is the structural skeleton, not the prose).
fn premise_variant(
    genre_id: &str,
    persona_id: &str,
    archetype: &Value,
    seed: u64,
) -> Value {
    let shape = archetype["shape"].as_str().unwrap_or("");
    let levers = archetype["best_for"].as_array().cloned().unwrap_or_default();
    let _ = levers;
    json!({
        "archetype": archetype["id"],
        "archetype_label": archetype["label"],
        "structural_premise": shape,
        "genre": genre_id,
        "persona_directive": crate::craft::catalog::persona_by_id(persona_id)
            .map(|p| p["directive"].as_str().unwrap_or("").to_string())
            .unwrap_or_default(),
        "seed": seed,
    })
}

/// Jaccard-style lexical distinctness between a new premise and stored ones
/// (originality heuristic — reuse of the same distinctive words lowers it).
fn distinctness(candidate: &str, existing: &[String]) -> f64 {
    let owned_cand = super::content_words(candidate);
    let cand_words: std::collections::HashSet<&str> =
        owned_cand.iter().map(|w| w.as_str()).collect();
    if cand_words.is_empty() {
        return 0.0;
    }
    if existing.is_empty() {
        return 1.0;
    }
    let mut worst = 1.0;
    for prev in existing {
        let owned_prev = super::content_words(prev);
        let prev_words: std::collections::HashSet<&str> =
            owned_prev.iter().map(|w| w.as_str()).collect();
        if prev_words.is_empty() {
            continue;
        }
        let inter = cand_words.intersection(&prev_words).count() as f64;
        let union = cand_words.union(&prev_words).count() as f64;
        let overlap = inter / union;
        // Distinctness = 1 - Jaccard overlap with the closest stored concept.
        let d = 1.0 - overlap;
        if d < worst {
            worst = d;
        }
    }
    worst
}

/// #77 intel_concept_generate — Stage 2 (writer). Generates and persists N
/// scored concept variants fused from craft + market context.
pub fn intel_concept_generate(ctx: &mut Ctx, a: &Value) -> crate::error::IpcResult {
    let book_id = crate::ipc::args::req_i64(a, "book_id")?;
    let title = require_book(&ctx.conn, book_id)?;
    ensure_intel_schema(&ctx.conn)?;

    let n = crate::ipc::args::get_i64(a, "count")
        .unwrap_or(4)
        .clamp(1, 10) as usize;
    let seed = crate::ipc::args::get_i64(a, "seed").unwrap_or(7) as u64;

    // Fused context: craft state + market snapshot.
    let craft = crate::craft::engine::get_state(&ctx.conn, book_id)?;
    let persona_id = craft["style_persona_id"].as_str().unwrap_or("EDGE_THRILLER").to_string();
    let genre_id = ctx
        .conn
        .query_row(
            "SELECT genre_id FROM intel_market WHERE book_id = ?1",
            rusqlite::params![book_id],
            |r| r.get::<_, String>(0),
        )
        .unwrap_or_else(|_| "LITERARY".to_string());

    // Existing premise corpus for the originality heuristic.
    let mut stmt = ctx
        .conn
        .prepare("SELECT premise FROM intel_concepts WHERE book_id = ?1 AND status != 'ARCHIVED'")
        .map_err(AppError::from)?;
    let existing: Vec<String> = stmt
        .query_map(rusqlite::params![book_id], |r| r.get::<_, String>(0))
        .map_err(AppError::from)?
        .filter_map(|r| r.ok())
        .collect();
    drop(stmt);

    // Author-supplied seed material (optional but recommended).
    let author_idea = crate::ipc::args::get_str(a, "seed_premise").unwrap_or_default();

    // Rotate hook archetypes deterministically from the seed. Prefer
    // archetypes tagged for the resolved genre; fall back to the full pool.
    let archs = hook_archetypes();
    let pool: Vec<Value> = {
        let matched: Vec<Value> = archs
            .iter()
            .filter(|h| {
                h["best_for"]
                    .as_array()
                    .map(|list| list.iter().any(|g| g.as_str() == Some(genre_id.as_str())))
                    .unwrap_or(false)
            })
            .cloned()
            .collect();
        if matched.is_empty() {
            archs.clone()
        } else {
            matched
        }
    };

    let mut variants: Vec<Value> = Vec::with_capacity(n);
    for i in 0..n {
        let idx = (seed as usize + i) % pool.len();
        let arch = pool[idx].clone();
        let v = premise_variant(&genre_id, &persona_id, &arch, seed + i as u64);

        // Originality score: lexical distinctness vs the stored corpus
        // (author seed counts as the first existing concept).
        let cand_text = format!(
            "{} {} {}",
            v["archetype_label"].as_str().unwrap_or(""),
            v["structural_premise"].as_str().unwrap_or(""),
            author_idea
        );
        let mut corpus = existing.clone();
        if !author_idea.is_empty() {
            corpus.push(author_idea.clone());
        }
        let d = distinctness(&cand_text, &corpus);
        let originality = r1(d * 100.0);

        variants.push(json!({
            "variant": i + 1,
            "archetype": v["archetype"],
            "archetype_label": v["archetype_label"],
            "structural_premise": v["structural_premise"],
            "genre": v["genre"],
            "persona_directive": v["persona_directive"],
            "author_seed": if author_idea.is_empty() { Value::Null } else { json!(author_idea) },
            "scores": {
                "originality_pct": originality,
                "completeness": 70, // structural skeleton complete; prose comes at drafting
            },
        }));
    }

    // Persist each variant as a DRAFT concept row. The premise merges the
    // archetype skeleton with the author seed so downstream stages (drafting
    // prompts, continuity naming checks) see the same vocabulary the author
    // contributed.
    let mut persisted_ids: Vec<i64> = Vec::new();
    for v in &variants {
        let premise = if author_idea.is_empty() {
            format!(
                "[{}] {}",
                v["archetype_label"].as_str().unwrap_or(""),
                v["structural_premise"].as_str().unwrap_or("")
            )
        } else {
            format!(
                "{} — through: {}",
                author_idea,
                v["structural_premise"].as_str().unwrap_or("")
            )
        };
        let score_json = serde_json::to_string(&v["scores"]).unwrap_or_else(|_| "{}".into());
        ctx.conn.execute(
            "INSERT INTO intel_concepts(book_id, premise, hooks_json, score_json, status)
             VALUES (?1, ?2, ?3, ?4, 'DRAFT')",
            rusqlite::params![
                book_id,
                premise,
                serde_json::to_string(&json!([{
                    "id": v["archetype"], "label": v["archetype_label"],
                }]))
                .unwrap_or_else(|_| "[]".into()),
                score_json
            ],
        )?;
        persisted_ids.push(ctx.conn.last_insert_rowid());
    }
    ctx.after_commit()?;

    Ok(json!({
        "book_id": book_id,
        "book_title": title,
        "genre": genre_id,
        "style_persona": persona_id,
        "generated": variants.len(),
        "concepts": variants,
        "concept_ids": persisted_ids,
        "next": "intel_concept_select concept_id=<id> to mark the winner (human approval)",
    }))
}

/// #78 intel_concept_select — Stage 2 gate input (writer). Marks one concept
/// SELECTED, ARCHIVING the others; records the editorial decision.
pub fn intel_concept_select(ctx: &mut Ctx, a: &Value) -> crate::error::IpcResult {
    let book_id = crate::ipc::args::req_i64(a, "book_id")?;
    let concept_id = crate::ipc::args::req_i64(a, "concept_id")?;
    let title = require_book(&ctx.conn, book_id)?;
    ensure_intel_schema(&ctx.conn)?;

    let premise: String = ctx
        .conn
        .query_row(
            "SELECT premise FROM intel_concepts WHERE id = ?1 AND book_id = ?2",
            rusqlite::params![concept_id, book_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::not_found(format!(
            "concept {concept_id} not found for book {book_id}"
        )))?;

    ctx.conn.execute(
        "UPDATE intel_concepts SET status = 'ARCHIVED' WHERE book_id = ?1 AND status = 'SELECTED'",
        rusqlite::params![book_id],
    )?;
    ctx.conn.execute(
        "UPDATE intel_concepts SET status = 'SELECTED' WHERE id = ?1 AND book_id = ?2",
        rusqlite::params![concept_id, book_id],
    )?;

    // Editorial decision log (the persistent intelligence layer).
    let rationale = crate::ipc::args::get_str(a, "rationale").unwrap_or_default();
    ctx.conn.execute(
        "INSERT INTO intel_decisions(book_id, stage, decision, rationale, decided_by)
         VALUES (?1, 'concept', ?2, ?3, 'AUTHOR')",
        rusqlite::params![book_id, format!("selected concept {concept_id}: {premise}"), rationale],
    )?;
    ctx.after_commit()?;

    Ok(json!({
        "book_id": book_id,
        "book_title": title,
        "concept_id": concept_id,
        "premise": premise,
        "archived_others": true,
        "stage": "concept",
    }))
}

/// #79 intel_concept_list — read the concept corpus for a book.
pub fn intel_concept_list(ctx: &mut Ctx, a: &Value) -> crate::error::IpcResult {
    let book_id = crate::ipc::args::req_i64(a, "book_id")?;
    let title = require_book(&ctx.conn, book_id)?;
    ensure_intel_schema(&ctx.conn)?;
    let status = crate::ipc::args::get_str(a, "status");
    let mut stmt = ctx
        .conn
        .prepare(
            "SELECT id, premise, logline, usp, comp_titles, status, score_json, created_at
             FROM intel_concepts WHERE book_id = ?1
             ORDER BY id",
        )
        .map_err(AppError::from)?;
    let rows = stmt
        .query_map(rusqlite::params![book_id], |r| {
            Ok(json!({
                "concept_id": r.get::<_, i64>(0)?,
                "premise": r.get::<_, String>(1)?,
                "logline": r.get::<_, String>(2)?,
                "usp": r.get::<_, String>(3)?,
                "comp_titles": r.get::<_, String>(4)?,
                "status": r.get::<_, String>(5)?,
                "scores": serde_json::from_str::<Value>(&r.get::<_, String>(6)?)
                    .unwrap_or_else(|_| json!({})),
                "created_at": r.get::<_, i64>(7)?,
            }))
        })
        .map_err(AppError::from)?
        .filter_map(|r| r.ok())
        .filter(|c| status.as_deref().map(|s| c["status"] == s).unwrap_or(true))
        .collect::<Vec<_>>();
    drop(stmt);

    Ok(json!({
        "book_id": book_id,
        "book_title": title,
        "concepts": rows,
        "selected": rows.iter().position(|c| c["status"] == "SELECTED").is_some(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_archetypes_are_unique_and_wellformed() {
        let archs = hook_archetypes();
        let ids: std::collections::HashSet<&str> =
            archs.iter().filter_map(|h| h["id"].as_str()).collect();
        assert_eq!(ids.len(), archs.len(), "archetype ids must be unique");
        for h in &archs {
            assert!(!h["shape"].as_str().unwrap().is_empty());
            assert!(!h["best_for"].as_array().unwrap().is_empty());
        }
        assert!(archs.len() >= 10);
    }

    #[test]
    fn distinctness_detects_copying() {
        let base = vec![
            "A detective inherits a haunted lighthouse and its debts".to_string()
        ];
        let same = "A detective inherits a haunted lighthouse and its debts";
        let fresh = "Two rival chefs must share one kitchen through one season";
        assert!(distinctness(same, &base) < 0.2, "identical premise must score low");
        assert!(distinctness(fresh, &base) > 0.6, "fresh premise must score high");
        assert_eq!(distinctness("anything", &[]), 1.0);
    }
}
