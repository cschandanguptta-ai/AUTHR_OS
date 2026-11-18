// AUTHR_OS — Persistent editorial memory (contract v1.7 §4.20).
//
// The intelligence layer that prevents conflicting outputs: every stage
// records its decisions and requirements in `intel_decisions`, and
// `intel_context` assembles the full project context (creative direction,
// voice, world facts, open threads, quality state) that drafting and
// editing consume. `intel_directive_set` stores standing creative rules
// ("series voice stays first-person", "no on-page gore") that every
// generation prompt must honor.

use super::{ensure_intel_schema, require_book};
use crate::error::AppError;
use crate::ipc::Ctx;
use serde_json::{json, Value};

/// #84 intel_context — assemble the full persistent context for a book
/// (read-only). This is what stage-to-stage consistency is measured against.
pub fn intel_context(ctx: &mut Ctx, a: &Value) -> crate::error::IpcResult {
    let book_id = crate::ipc::args::req_i64(a, "book_id")?;
    let title = require_book(&ctx.conn, book_id)?;
    ensure_intel_schema(&ctx.conn)?;
    let book = crate::storage::books::get(&ctx.conn, book_id)?;

    // Creative direction: craft state + selected concept + market snapshot.
    let craft = crate::craft::engine::get_state(&ctx.conn, book_id)?;
    let selected_concept: Option<Value> = ctx
        .conn
        .query_row(
            "SELECT id, premise, logline, usp FROM intel_concepts
             WHERE book_id = ?1 AND status = 'SELECTED'",
            rusqlite::params![book_id],
            |r| {
                Ok(json!({
                    "concept_id": r.get::<_, i64>(0)?,
                    "premise": r.get::<_, String>(1)?,
                    "logline": r.get::<_, String>(2)?,
                    "usp": r.get::<_, String>(3)?,
                }))
            },
        )
        .ok();
    let market: Option<Value> = ctx
        .conn
        .query_row(
            "SELECT genre_id, audience_json, positioning_json, updated_at
             FROM intel_market WHERE book_id = ?1",
            rusqlite::params![book_id],
            |r| {
                Ok(json!({
                    "genre": r.get::<_, String>(0)?,
                    "audience": serde_json::from_str::<Value>(&r.get::<_, String>(1)?)
                        .unwrap_or_else(|_| json!({})),
                    "positioning": serde_json::from_str::<Value>(&r.get::<_, String>(2)?)
                        .unwrap_or_else(|_| json!({})),
                    "updated_at": r.get::<_, Option<i64>>(3)?,
                }))
            },
        )
        .ok();

    // Voice profile: persona directive + cast voices.
    let persona_id = craft["style_persona_id"].as_str().unwrap_or("EDGE_THRILLER");
    let persona = crate::craft::catalog::persona_by_id(persona_id);
    let cast: Vec<Value> = crate::storage::characters::list(&ctx.conn)?["characters"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|c| {
            json!({
                "character_key": c["character_key"],
                "display_name": c["display_name"],
                "role": c["role"],
                "bio": c["bio"],
            })
        })
        .collect();

    // World facts: lore snapshot (keys + categories + content).
    let lore: Vec<Value> = crate::storage::lorebook::list(&ctx.conn)?["lore"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|l| {
            json!({
                "key": l["key"],
                "category": l["category"],
                "content": l["content"],
            })
        })
        .collect();

    // Open threads (unresolved narrative issues).
    let mut open_threads: Vec<Value> = Vec::new();
    for status_filter in ["INTRODUCED", "ESCALATED"] {
        let rows = crate::storage::threads::list(&ctx.conn, Some(status_filter))?;
        open_threads.extend(
            rows["threads"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|t| {
                    json!({
                        "id": t["id"],
                        "title": t["thread_title"],
                        "type": t["thread_type"],
                        "status": t["status"],
                        "introduced_in_chapter": t["introduced_in_chapter"],
                        "payoff_requirement": t["payoff_requirement"],
                    })
                }),
        );
    }

    // Standing directives (creative rules with scope).
    let mut stmt = ctx
        .conn
        .prepare(
            "SELECT stage, decision, rationale, decided_by, created_at
             FROM intel_decisions WHERE book_id = ?1 ORDER BY id DESC LIMIT 50",
        )
        .map_err(AppError::from)?;
    let decisions: Vec<Value> = stmt
        .query_map(rusqlite::params![book_id], |r| {
            Ok(json!({
                "stage": r.get::<_, String>(0)?,
                "decision": r.get::<_, String>(1)?,
                "rationale": r.get::<_, String>(2)?,
                "decided_by": r.get::<_, String>(3)?,
                "created_at": r.get::<_, i64>(4)?,
            }))
        })
        .map_err(AppError::from)?
        .filter_map(|r| r.ok())
        .collect();
    drop(stmt);

    // Quality state: latest QC + editorial summaries.
    let chapters = crate::storage::chapters::list(&ctx.conn, Some(book_id))?["chapters"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let drafted = chapters
        .iter()
        .filter(|c| c["actual_word_count"].as_i64().unwrap_or(0) > 0)
        .count();

    Ok(json!({
        "book_id": book_id,
        "book_title": title,
        "creative_direction": {
            "format": craft["format_id"],
            "plot_arc": craft["plot_arc_id"],
            "style_persona": persona_id,
            "persona_directive": persona
                .as_ref()
                .map(|p| p["directive"].clone())
                .unwrap_or(json!(null)),
            "target_word_count": book["target_word_count"],
            "target_chapters": book["target_chapters"],
            "selected_concept": selected_concept,
            "market": market,
        },
        "voice_and_cast": {
            "persona": persona_id,
            "pov": persona.as_ref().map(|p| p["pov"].clone()).unwrap_or(json!(null)),
            "tense": persona.as_ref().map(|p| p["tense"].clone()).unwrap_or(json!(null)),
            "rhythm": persona.as_ref().map(|p| p["rhythm"].clone()).unwrap_or(json!(null)),
            "cast": cast,
        },
        "world": {"lore_facts": lore.len(), "lore": lore},
        "open_threads": open_threads,
        "editorial_decisions": decisions,
        "quality_state": {
            "chapters_total": chapters.len(),
            "chapters_drafted": drafted,
            "beats": craft["plan"].as_array().map(|p| p.len()).unwrap_or(0),
        },
    }))
}

/// #85 intel_directive_set — record a standing creative rule (writer).
/// Directives are the "requirements and creative direction" the memory
/// layer must never lose between stages.
pub fn intel_directive_set(ctx: &mut Ctx, a: &Value) -> crate::error::IpcResult {
    let book_id = crate::ipc::args::req_i64(a, "book_id")?;
    let directive = crate::ipc::args::req_str(a, "directive")?;
    if directive.trim().is_empty() {
        return Err(AppError::craft("directive must not be empty"));
    }
    if directive.chars().count() > 500 {
        return Err(AppError::craft("directive limited to 500 characters"));
    }
    let title = require_book(&ctx.conn, book_id)?;
    ensure_intel_schema(&ctx.conn)?;
    let stage = crate::ipc::args::get_str(a, "stage").unwrap_or_else(|| "global".into());
    let rationale = crate::ipc::args::get_str(a, "rationale").unwrap_or_default();

    ctx.conn.execute(
        "INSERT INTO intel_decisions(book_id, stage, decision, rationale, decided_by)
         VALUES (?1, ?2, ?3, ?4, 'AUTHOR')",
        rusqlite::params![book_id, stage, format!("DIRECTIVE: {directive}"), rationale],
    )?;
    ctx.after_commit()?;

    Ok(json!({
        "book_id": book_id,
        "book_title": title,
        "stage": stage,
        "directive": directive,
        "recorded": true,
    }))
}

/// #86 intel_decisions_list — the full editorial decision log (read-only).
pub fn intel_decisions_list(ctx: &mut Ctx, a: &Value) -> crate::error::IpcResult {
    let book_id = crate::ipc::args::req_i64(a, "book_id")?;
    let title = require_book(&ctx.conn, book_id)?;
    ensure_intel_schema(&ctx.conn)?;
    let limit = crate::ipc::args::get_i64(a, "limit").unwrap_or(50).clamp(1, 500);

    let mut stmt = ctx
        .conn
        .prepare(
            "SELECT id, stage, decision, rationale, decided_by, created_at
             FROM intel_decisions WHERE book_id = ?1 ORDER BY id DESC LIMIT ?2",
        )
        .map_err(AppError::from)?;
    let rows: Vec<Value> = stmt
        .query_map(rusqlite::params![book_id, limit], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "stage": r.get::<_, String>(1)?,
                "decision": r.get::<_, String>(2)?,
                "rationale": r.get::<_, String>(3)?,
                "decided_by": r.get::<_, String>(4)?,
                "created_at": r.get::<_, i64>(5)?,
            }))
        })
        .map_err(AppError::from)?
        .filter_map(|r| r.ok())
        .collect();
    drop(stmt);

    Ok(json!({
        "book_id": book_id,
        "book_title": title,
        "count": rows.len(),
        "decisions": rows,
    }))
}
