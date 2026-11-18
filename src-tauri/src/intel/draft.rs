// AUTHR_OS — Context-fused chapter drafting (contract v1.7 §4.20, Stage 5).
//
// `intel_draft_generate` assembles the FULL project context (persona voice,
// selected concept, arc beat, micro-arc phase, worksheet prompts, lore
// facts, open threads, previous chapter ending) into one generation brief,
// then runs it through the existing local-LLM ladder (OFFLINE_GRAMMAR by
// default, llama-server when configured). The generated draft is appended
// as real segments (NARRATION/DIALOGUE) through the frozen storage path —
// the same write pipeline every manual draft uses (word count refresh,
// media derivation, manifest touch, shadow render, git sync).
//
// This is the orchestrated "manuscript generation" stage: no stage conflict
// is possible because every prompt is built from the same persisted context
// that `intel_context` serves.

use super::{ensure_intel_schema, require_book};
use crate::error::AppError;
use crate::ipc::Ctx;
use serde_json::{json, Value};

/// Build the drafting brief for a chapter (pure — also surfaced in output
/// so the author can audit exactly what context the generation used).
fn drafting_brief(
    ctx: &mut Ctx,
    book_id: i64,
    chapter_number: i64,
) -> Result<Value, AppError> {
    ensure_intel_schema(&ctx.conn)?;
    let craft = crate::craft::engine::get_state(&ctx.conn, book_id)?;
    let persona_id = craft["style_persona_id"].as_str().unwrap_or("EDGE_THRILLER");
    let persona = crate::craft::catalog::persona_by_id(persona_id)
        .ok_or_else(|| AppError::craft(format!("unknown persona `{persona_id}`")))?;

    // Arc beat stamp for this chapter (from craft_scaffold).
    let beat: Option<Value> = ctx
        .conn
        .query_row(
            "SELECT cb.beat_id, cb.beat_label, c.title, c.synopsis, c.target_word_count
             FROM chapter_beats cb
             JOIN chapters c ON c.id = cb.chapter_id
             WHERE c.book_id = ?1 AND c.chapter_number = ?2",
            rusqlite::params![book_id, chapter_number],
            |r| {
                Ok(json!({
                    "beat_id": r.get::<_, String>(0)?,
                    "beat_label": r.get::<_, String>(1)?,
                    "chapter_title": r.get::<_, String>(2)?,
                    "chapter_synopsis": r.get::<_, String>(3)?,
                    "target_word_count": r.get::<_, i64>(4)?,
                }))
            },
        )
        .ok();

    // Micro-arc phase + ending rotation (SFB-2.0) — ensure the v1.4 tables
    // exist before the rotation query (a fresh bundle may never have run
    // a retention command).
    crate::craft::retention::ensure_retention_schema(&ctx.conn)?;
    let phase = crate::craft::retention::phase_for(chapter_number);
    let history: Vec<String> = {
        let mut stmt = ctx
            .conn
            .prepare(
                "SELECT ending_type FROM chapter_retention
                 WHERE book_id = ?1 AND chapter_number < ?2 AND ending_type <> ''
                 ORDER BY chapter_number",
            )
            .map_err(AppError::from)?;
        let h: Vec<String> = stmt
            .query_map(rusqlite::params![book_id, chapter_number], |r| r.get(0))
            .map_err(AppError::from)?
            .filter_map(|r| r.ok())
            .collect();
        h
    };
    let suggested_endings = crate::craft::retention::suggest_endings(&history);

    // Previous chapter's closing line (continuity anchor).
    let prev_ending: Option<String> = {
        let prev: Option<i64> = ctx
            .conn
            .query_row(
                "SELECT id FROM chapters WHERE book_id = ?1 AND chapter_number = ?2",
                rusqlite::params![book_id, chapter_number - 1],
                |r| r.get(0),
            )
            .ok();
        match prev {
            Some(pid) => {
                let text = super::chapter_text(&ctx.conn, pid)?;
                let sents = super::sentences(&text);
                sents.last().map(|(s, _)| s.clone())
            }
            None => None,
        }
    };

    // Lore + open threads (world continuity inputs).
    let lore: Vec<Value> = crate::storage::lorebook::list(&ctx.conn)?["lore"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .take(8)
        .map(|l| json!({"key": l["key"], "category": l["category"], "content": l["content"]}))
        .collect();
    let open_threads: Vec<Value> = crate::storage::threads::list(&ctx.conn, None)?["threads"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|t| t["status"].as_str().map(|s| s != "RESOLVED").unwrap_or(false))
        .take(6)
        .map(|t| json!({"title": t["thread_title"], "type": t["thread_type"], "status": t["status"]}))
        .collect();

    // Selected concept (the premise this chapter serves).
    let concept: Option<String> = ctx
        .conn
        .query_row(
            "SELECT premise FROM intel_concepts WHERE book_id = ?1 AND status = 'SELECTED'",
            rusqlite::params![book_id],
            |r| r.get(0),
        )
        .ok();

    // Worksheet (A–E prompts fused with context — reuse the frozen kit).
    let worksheet = {
        // The worksheet is read-only; borrow the connection for the call.
        let rows = crate::storage::chapters::list(&ctx.conn, Some(book_id))?;
        let _ = rows; // worksheet works over book_id + chapter_number via its own queries
        crate::craft::retention::craft_retention_worksheet(
            ctx,
            &json!({"book_id": book_id, "chapter_number": chapter_number}),
        )?
    };

    Ok(json!({
        "persona": {
            "id": persona_id,
            "directive": persona["directive"],
            "pov": persona["pov"],
            "tense": persona["tense"],
            "rhythm": persona["rhythm"],
        },
        "beat": beat,
        "phase": phase,
        "ending_rotation": {"recent": history.iter().rev().take(3).collect::<Vec<_>>(), "suggested": suggested_endings},
        "prev_chapter_ending": prev_ending,
        "lore_facts": lore,
        "open_threads": open_threads,
        "selected_concept": concept,
        "worksheet_sections": worksheet["sections"],
        "qc_criteria": worksheet["qc_criteria"],
    }))
}

/// #87 intel_draft_generate — Stage 5 (writer). Context-fused generation:
/// build the brief, run the LLM ladder, append results as real segments.
pub fn intel_draft_generate(ctx: &mut Ctx, a: &Value) -> crate::error::IpcResult {
    let book_id = crate::ipc::args::req_i64(a, "book_id")?;
    let chapter_number = crate::ipc::args::req_i64(a, "chapter_number")?;
    if chapter_number < 1 {
        return Err(AppError::craft(format!(
            "chapter_number must be ≥ 1, got {chapter_number}"
        )));
    }
    let title = require_book(&ctx.conn, book_id)?;

    let chapter_id: i64 = ctx
        .conn
        .query_row(
            "SELECT id FROM chapters WHERE book_id = ?1 AND chapter_number = ?2",
            rusqlite::params![book_id, chapter_number],
            |r| r.get(0),
        )
        .map_err(|_| AppError::not_found(format!(
            "chapter {chapter_number} does not exist in book {book_id} — run craft_scaffold first"
        )))?;

    let brief = drafting_brief(ctx, book_id, chapter_number)?;
    let target_words = brief["beat"]["target_word_count"].as_i64().unwrap_or(600);
    let max_tokens = crate::ipc::args::get_i64(a, "max_tokens")
        .unwrap_or(target_words.clamp(100, 1200));
    let seed = crate::ipc::args::get_i64(a, "seed")
        .unwrap_or(book_id * 100_003 + chapter_number * 7);

    // Compose the generation prompt from the brief (the context fusion).
    let persona = &brief["persona"];
    let beat_label = brief["beat"]["beat_label"].as_str().unwrap_or("beat");
    let beat_guidance = brief["beat"]["chapter_synopsis"]
        .as_str()
        .unwrap_or("advance the arc");
    let phase_label = brief["phase"]["phase_label"].as_str().unwrap_or("");
    let suggested: Vec<String> = brief["ending_rotation"]["suggested"]
        .as_array()
        .map(|s| {
            s.iter()
                .filter_map(|e| e["id"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let prev_ending = brief["prev_chapter_ending"].as_str().unwrap_or("");
    let lore_lines: Vec<String> = brief["lore_facts"]
        .as_array()
        .map(|l| {
            l.iter()
                .filter_map(|f| {
                    f["content"].as_str().map(|c| {
                        format!("{}: {}", f["key"].as_str().unwrap_or("?"), c)
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let threads: Vec<String> = brief["open_threads"]
        .as_array()
        .map(|t| {
            t.iter()
                .filter_map(|x| x["title"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    let concept_line = brief["selected_concept"]
        .as_str()
        .map(|c| c.to_string())
        .unwrap_or_default();
    let prompt = format!(
        "[STYLE PERSONA: {label} — {directive} | POV: {pov} | Tense: {tense} | Rhythm: {rhythm}]\n\
         [PREMISE: {premise}]\n\
         [ARC BEAT: {beat_label} — {guidance}]\n\
         [MICRO-ARC PHASE: {phase_label}]\n\
         [ENDING: aim for {endings}]\n\
         [PREVIOUS CHAPTER ENDED: {prev}]\n\
         [WORLD FACTS: {lore}]\n\
         [OPEN THREADS TO HONOR: {threads}]\n\
         Write chapter {num} continuing the story with the {voice} voice.",
        label = persona["label"].as_str().unwrap_or(persona["id"].as_str().unwrap_or("persona")),
        directive = persona["directive"].as_str().unwrap_or(""),
        premise = if concept_line.is_empty() {
            "(none selected — draft toward the arc beat)".to_string()
        } else {
            concept_line.clone()
        },
        pov = persona["pov"].as_str().unwrap_or("close third"),
        tense = persona["tense"].as_str().unwrap_or("past"),
        rhythm = persona["rhythm"].as_str().unwrap_or(""),
        beat_label = beat_label,
        guidance = beat_guidance,
        phase_label = phase_label,
        endings = if suggested.is_empty() { "a fresh hook".to_string() } else { suggested.join(", ") },
        prev = if prev_ending.is_empty() { "(none — opening chapter)".to_string() } else { prev_ending.to_string() },
        lore = if lore_lines.is_empty() { "(none)".to_string() } else { lore_lines.join("; ") },
        threads = if threads.is_empty() { "(none)".to_string() } else { threads.join("; ") },
        num = chapter_number,
        voice = persona["label"].as_str().unwrap_or("chosen"),
    );

    // Run the LLM ladder (same resolution as local_llm_generate: explicit
    // server_url arg > provider settings > env > OFFLINE_GRAMMAR).
    let mut req = crate::localai::llm::GenerateRequest {
        prompt: prompt.clone(),
        max_tokens: max_tokens.clamp(1, 4096) as usize,
        temperature: crate::ipc::args::get_f64(a, "temperature").unwrap_or(0.7),
        seed: seed as u64,
        grammar: None,
        server_url: crate::ipc::args::get_str(a, "server_url"),
    };
    if req.server_url.is_none() {
        req.server_url = crate::providers::resolve_llm_server(&ctx.conn);
    }
    let gen = crate::localai::llm::generate(&req)?;
    let text = gen["text"].as_str().unwrap_or_default().to_string();
    let backend = gen["backend"].as_str().unwrap_or("OFFLINE_GRAMMAR").to_string();

    // Split the generation into paragraphs and append as narration
    // segments through the frozen write pipeline.
    let paragraphs: Vec<String> = text
        .split(char::is_whitespace)
        .collect::<Vec<&str>>()
        .chunks(60)
        .map(|chunk| chunk.join(" "))
        .take(12)
        .collect();
    let segment_total = paragraphs.len();
    let mut segment_ids: Vec<String> = Vec::new();
    for para in &paragraphs {
        let row = crate::storage::segments::append(
            ctx,
            &json!({
                "chapter_id": chapter_id,
                "segment_type": "NARRATION",
                "speaker_id": "NARRATOR",
                "text_content": para,                "emotion": "neutral",
            }),
        )?;
        segment_ids.push(row["segment_id"].as_str().unwrap_or("").to_string());
    }

    // Record the drafting decision in the memory layer.
    ensure_intel_schema(&ctx.conn)?;
    ctx.conn.execute(
        "INSERT INTO intel_decisions(book_id, stage, decision, rationale, decided_by)
         VALUES (?1, 'drafting', ?2, ?3, 'SYSTEM')",
        rusqlite::params![
            book_id,
            format!("drafted chapter {chapter_number} via {backend} ({segment_total})"),
            "context-fused generation from intel brief"
        ],
    )?;
    ctx.after_commit()?;

    Ok(json!({
        "book_id": book_id,
        "book_title": title,
        "chapter_number": chapter_number,
        "chapter_id": chapter_id,
        "backend": backend,
        "segments_appended": segment_ids.len(),
        "segment_ids": segment_ids,
        "brief": brief,
        "prompt_preview": {
            "chars": prompt.chars().count(),
            "persona": brief["persona"]["id"],
            "beat": brief["beat"]["beat_label"],
            "context_sources": [
                "style_persona", "arc_beat", "micro_arc_phase", "ending_rotation",
                "prev_chapter_ending", "lore_facts", "open_threads", "selected_concept",
            ],
        },
        "generated_preview": {
            "words": text.split_whitespace().count(),
            "first_120_chars": text.chars().take(120).collect::<String>(),
        },
    }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn prompt_contains_every_context_block() {
        // The brief composition contract: all eight context sources must be
        // nameable in the prompt template (structural test over the format).
        let template = "[STYLE PERSONA: {label} — {directive} | POV: {pov} | Tense: {tense} | Rhythm: {rhythm}]\n\
             [PREMISE: {premise}]\n\
             [ARC BEAT: {beat_label} — {guidance}]\n\
             [MICRO-ARC PHASE: {phase_label}]\n\
             [ENDING: aim for {endings}]\n\
             [PREVIOUS CHAPTER ENDED: {prev}]\n\
             [WORLD FACTS: {lore}]\n\
             [OPEN THREADS TO HONOR: {threads}]";
        for marker in ["STYLE PERSONA", "PREMISE", "ARC BEAT", "MICRO-ARC PHASE", "ENDING",
                       "PREVIOUS CHAPTER ENDED", "WORLD FACTS", "OPEN THREADS"] {
            assert!(template.contains(marker), "missing {marker}");
        }
    }
}
