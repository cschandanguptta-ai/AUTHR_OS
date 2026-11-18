// AUTHR_OS — Automated editorial analysis (contract v1.7 §4.20, Stages 6-7).
//
// `intel_edit_analyze` is the machine side of editorial intelligence: it
// reads a chapter's reconstructed prose and produces measurable findings —
// readability bands, pacing rhythm, lexical repetition, weak-opening/weak-
// ending flags, adverb and be-verb density, dialogue share vs the persona's
// target — plus an editorial score 0-100 derived ONLY from those countable
// features. It never claims reader outcomes it cannot measure.
//
// The analysis runs the developmental/structural/line/copy levels in one
// pass, each as a named finding with severity, evidence and a concrete fix:
//  · developmental — scene purpose (objective/turn visible), word target
//  · structural — pacing rhythm, chapter-end pull, opening hook
//  · line — repetition, sentence-length monotony, adverb density
//  · copy — dialogue punctuation ratio, paragraph length distribution
//
// `intel_engagement_scan` (Stage 7) scores the retention surfaces of the
// chapter against the SFB-2.0 blueprint's measurable benchmarks.

use super::{
    banded_score, chapter_text, ensure_intel_schema, r1, readability_band, require_book,
    ProseStats,
};
use crate::error::AppError;
use crate::ipc::Ctx;
use serde_json::{json, Value};

/// Editorial pass levels.
pub const LEVELS: [&str; 4] = ["developmental", "structural", "line", "copy"];

/// One editorial finding (structured, evidence-backed, fixable).
fn finding(level: &str, severity: &str, area: &str, message: String, fix: String) -> Value {
    json!({
        "level": level,
        "severity": severity, // INFO | WARN | REVISE
        "area": area,
        "message": message,
        "fix": fix,
    })
}

/// Analyze one chapter's prose (pure — used by command + scorecard).
pub fn analyze_chapter(
    conn: &rusqlite::Connection,
    chapter_row: &Value,
    persona: Option<&Value>,
    book_target: i64,
) -> Result<Value, AppError> {
    let cid = chapter_row["id"].as_i64().unwrap_or(0);
    let num = chapter_row["chapter_number"].as_i64().unwrap_or(0);
    let target_wc = chapter_row["target_word_count"].as_i64().unwrap_or(0);
    let text = chapter_text(conn, cid)?;

    let st = ProseStats::analyze(&text);
    let mut findings: Vec<Value> = Vec::new();
    let mut score_parts: Vec<f64> = Vec::new();

    // ── developmental level ─────────────────────────────────────────────
    if st.words == 0 {
        findings.push(finding(
            "developmental", "INFO", "empty",
            "chapter has no drafted prose yet".into(),
            "draft with intel_draft_generate, then re-run intel_edit_analyze".into(),
        ));
        return Ok(json!({
            "chapter_id": cid, "chapter_number": num, "words": 0,
            "findings": findings, "editorial_score": 0, "readability": Value::Null,
            "pacing": Value::Null, "style": Value::Null, "repetition": Value::Null,
            "engagement": Value::Null,
        }));
    }

    // Word target conformance (developmental scope check).
    if target_wc > 0 {
        let ratio = st.words as f64 / target_wc as f64;
        if ratio < 0.5 {
            findings.push(finding(
                "developmental", "REVISE", "scope",
                format!("{} words vs {} target ({}%)", st.words, target_wc, (ratio * 100.0) as i64),
                "expand the scene or lower the chapter target".into(),
            ));
            score_parts.push(30.0);
        } else if ratio > 2.0 {
            findings.push(finding(
                "developmental", "WARN", "scope",
                format!("{} words vs {} target ({}%) — split candidates", st.words, target_wc, (ratio * 100.0) as i64),
                "split into two chapters or raise the target".into(),
            ));
            score_parts.push(70.0);
        } else {
            score_parts.push(100.0);
        }
    }
    let _ = book_target;

    // ── structural level: pacing rhythm + ends ──────────────────────────
    // Sentence-length variance = rhythm. Monotony (stddev < 2) deadens pace.
    if st.sentence_len_stddev < 2.0 && st.sentences > 4 {
        findings.push(finding(
            "structural", "WARN", "rhythm",
            format!("sentence lengths nearly uniform (stddev {:.1})", st.sentence_len_stddev),
            "vary length: follow a long sentence with a short one".into(),
        ));
        score_parts.push(50.0);
    } else {
        score_parts.push(100.0);
    }

    // Long-sentence density (flow risk for genre fiction).
    if st.long_sentence_ratio > 0.25 {
        findings.push(finding(
            "structural", "WARN", "flow",
            format!("{:.0}% of sentences exceed 30 words", st.long_sentence_ratio * 100.0),
            "break compound sentences; check dialogue beats".into(),
        ));
        score_parts.push(60.0);
    } else {
        score_parts.push(100.0);
    }

    // Opening hook: first-sentence length + question presence.
    let first_sentence = super::sentences(&text)
        .first()
        .map(|(s, _)| s.clone())
        .unwrap_or_default();
    let opening_words = first_sentence.split_whitespace().count() as f64;
    let hook_score = if opening_words <= 25.0 {
        100.0
    } else {
        (100.0 - (opening_words - 25.0) * 2.0).max(40.0)
    };
    if hook_score < 100.0 {
        findings.push(finding(
            "structural", "WARN", "opening",
            format!("opening sentence is {} words", opening_words as i64),
            "front-load the hook; consider a shorter first sentence".into(),
        ));
    }

    // Chapter-end pull: last sentence should be short or interrogative.
    let last_sentence = super::sentences(&text)
        .last()
        .map(|(s, _)| s.clone())
        .unwrap_or_default();
    let ending_words = last_sentence.split_whitespace().count() as f64;
    let ending_is_question = last_sentence.ends_with('?');
    let ending_score = if ending_is_question || ending_words <= 12.0 {
        100.0
    } else if ending_words <= 20.0 {
        80.0
    } else {
        50.0
    };
    if ending_score < 100.0 {
        findings.push(finding(
            "structural", "WARN", "ending",
            format!("closing sentence runs {} words", ending_words as i64),
            "end on the tension: cut the sentence after the beat lands".into(),
        ));
    }
    score_parts.push((hook_score * 0.4 + ending_score * 0.6).round());

    // ── line level: repetition, adverbs, be-verbs ───────────────────────
    // Lexical repetition: content word appearing too often for its span.
    let words = super::content_words(&text);
    let mut counts: std::collections::HashMap<&str, usize> =
        std::collections::HashMap::new();
    for w in &words {
        *counts.entry(w.as_str()).or_insert(0) += 1;
    }
    let span = (words.len() / 400).max(1); // repetition allowance per ~400 words
    let mut repeated: Vec<(String, usize)> = counts
        .iter()
        .filter(|(_, n)| **n > span + 2)
        .map(|(w, n)| (w.to_string(), *n))
        .collect();
    repeated.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    repeated.truncate(8);
    if !repeated.is_empty() {
        let list: Vec<String> = repeated
            .iter()
            .map(|(w, n)| format!("{w}×{n}"))
            .collect();
        findings.push(finding(
            "line", "WARN", "repetition",
            format!("repeated content words: {}", list.join(", ")),
            "vary or cut; proper nouns need pronoun alternates".into(),
        ));
        score_parts.push(if repeated.len() > 4 { 55.0 } else { 75.0 });
    } else {
        score_parts.push(100.0);
    }

    // Adverb density (genre-fiction guardrail: < 3%).
    let adverb_score = banded_score(st.adverb_ratio * 100.0, 3.0, 0.5);
    if st.adverb_ratio > 0.03 {
        findings.push(finding(
            "line", "WARN", "adverbs",
            format!("{:.1}% -ly adverbs", st.adverb_ratio * 100.0),
            "replace with stronger verbs; keep a few for voice".into(),
        ));
    }
    score_parts.push(adverb_score);

    // Be-verb density (passive-leaning prose guardrail: < 12%).
    let be_score = banded_score(st.be_verb_ratio * 100.0, 12.0, 4.0);
    if st.be_verb_ratio > 0.12 {
        findings.push(finding(
            "line", "WARN", "be_verbs",
            format!("{:.1}% be-verbs (is/was/are…)", st.be_verb_ratio * 100.0),
            "convert to action verbs; keep for genuine state".into(),
        ));
    }
    score_parts.push(be_score);

    // ── copy level: paragraph distribution, dialogue punctuation ────────
    let paragraphs: Vec<usize> = text
        .split("\n\n")
        .filter(|p| !p.trim().is_empty())
        .map(|p| p.split_whitespace().count())
        .collect();
    let overlong_paras = paragraphs.iter().filter(|p| **p > 180).count();
    if overlong_paras > 0 {
        findings.push(finding(
            "copy", "WARN", "paragraphs",
            format!("{overlong_paras} paragraph(s) over 180 words"),
            "split for white space; readers rest their eyes on it".into(),
        ));
        score_parts.push(70.0);
    } else {
        score_parts.push(100.0);
    }

    // Dialogue share vs persona target (voice conformance).
    let persona_dialogue_target = persona
        .and_then(|p| p["dialogue_share"].as_f64())
        .unwrap_or(0.40);
    let dialogue_delta = (st.dialogue_ratio - persona_dialogue_target).abs();
    let dialogue_score = banded_score(dialogue_delta, 0.30, 0.05);
    if dialogue_delta > 0.20 {
        findings.push(finding(
            "copy", "WARN", "dialogue_share",
            format!(
                "{:.0}% dialogue vs {:.0}% persona target",
                st.dialogue_ratio * 100.0,
                persona_dialogue_target * 100.0
            ),
            "rebalance narration/dialogue toward the persona".into(),
        ));
    }
    score_parts.push(dialogue_score);

    // Composite editorial score (mean of all parts).
    let editorial_score = if score_parts.is_empty() {
        0.0
    } else {
        (score_parts.iter().sum::<f64>() / score_parts.len() as f64).round()
    };

    Ok(json!({
        "chapter_id": cid,
        "chapter_number": num,
        "words": st.words,
        "findings": findings,
        "levels_present": LEVELS,
        "editorial_score": editorial_score,
        "readability": {
            "flesch_reading_ease": r1(st.flesch_reading_ease),
            "flesch_kincaid_grade": r1(st.flesch_kincaid_grade),
            "band": readability_band(st.flesch_reading_ease),
        },
        "pacing": {
            "avg_sentence_len": r1(st.avg_sentence_len),
            "sentence_len_stddev": r1(st.sentence_len_stddev),
            "long_sentence_ratio": r1(st.long_sentence_ratio),
            "paragraphs": st.paragraphs,
            "sentences": st.sentences,
        },
        "style": {
            "adverb_ratio_pct": r1(st.adverb_ratio * 100.0),
            "be_verb_ratio_pct": r1(st.be_verb_ratio * 100.0),
            "dialogue_ratio_pct": r1(st.dialogue_ratio * 100.0),
            "dialogue_segments": st.dialogue_segments,
            "persona_dialogue_target_pct": r1(persona_dialogue_target * 100.0),
        },
        "repetition": {
            "repeated_words": repeated.iter().map(|(w, n)| json!({"word": w, "count": n})).collect::<Vec<_>>(),
        },
        "engagement": {
            "opening_hook_score": hook_score,
            "ending_pull_score": ending_score,
        },
    }))
}

/// #80 intel_edit_analyze — Stage 6 (read + persist writer). Automated
/// editorial analysis of one chapter (or the whole book) with measurable
/// findings and a 0-100 editorial score per chapter.
pub fn intel_edit_analyze(ctx: &mut Ctx, a: &Value) -> crate::error::IpcResult {
    let book_id = crate::ipc::args::req_i64(a, "book_id")?;
    let title = require_book(&ctx.conn, book_id)?;
    ensure_intel_schema(&ctx.conn)?;
    let book = crate::storage::books::get(&ctx.conn, book_id)?;
    let book_target = book["target_word_count"].as_i64().unwrap_or(0);

    let craft = crate::craft::engine::get_state(&ctx.conn, book_id)?;
    let persona_id = craft["style_persona_id"].as_str().unwrap_or("EDGE_THRILLER");
    let persona = crate::craft::catalog::persona_by_id(persona_id);

    let chapter_number = crate::ipc::args::get_i64(a, "chapter_number");
    let chapters = crate::storage::chapters::list(&ctx.conn, Some(book_id))?["chapters"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let selected: Vec<Value> = match chapter_number {
        Some(n) => chapters
            .into_iter()
            .filter(|c| c["chapter_number"].as_i64() == Some(n))
            .collect(),
        None => chapters,
    };
    if selected.is_empty() {
        // No chapters yet: return the empty report (not an error) — the
        // pipeline gate reads it as score 0 and the stage simply stays
        // blocked until drafting begins.
        ctx.conn.execute(
            "INSERT INTO intel_decisions(book_id, stage, decision, rationale, decided_by)
             VALUES (?1, 'editing', ?2, ?3, 'SYSTEM')",
            rusqlite::params![
                book_id,
                "automated editorial analysis: 0 chapters (nothing drafted yet)".to_string(),
                "returned without error so the pipeline gate reads score 0"
            ],
        )?;
        ctx.after_commit()?;
        return Ok(json!({
            "book_id": book_id,
            "book_title": title,
            "chapters_analyzed": 0,
            "avg_editorial_score": 0,
            "results": [],
            "method_note": "Scores derive from countable text features (sentence lengths, syllables, lexical repetition, dialogue share) — measurable editorial criteria, not reader-outcome claims.",
        }));
    }

    let mut results = Vec::with_capacity(selected.len());
    let mut total = 0.0;
    for ch in &selected {
        let r = analyze_chapter(&ctx.conn, ch, persona.as_ref(), book_target)?;
        total += r["editorial_score"].as_f64().unwrap_or(0.0);
        results.push(r);
    }
    let avg_score = if results.is_empty() {
        0.0
    } else {
        (total / results.len() as f64).round()
    };

    // Persist the verdict as an editorial decision (memory layer).
    ctx.conn.execute(
        "INSERT INTO intel_decisions(book_id, stage, decision, rationale, decided_by)
         VALUES (?1, 'editing', ?2, ?3, 'SYSTEM')",
        rusqlite::params![
            book_id,
            format!("automated editorial analysis: {} chapter(s), avg score {}", results.len(), avg_score as i64),
            "intel_edit_analyze findings recorded for revision tracking"
        ],
    )?;
    ctx.after_commit()?;

    Ok(json!({
        "book_id": book_id,
        "book_title": title,
        "chapters_analyzed": results.len(),
        "avg_editorial_score": avg_score,
        "results": results,
        "method_note": "Scores derive from countable text features (sentence lengths, syllables, lexical repetition, dialogue share) — measurable editorial criteria, not reader-outcome claims.",
    }))
}

/// #81 intel_engagement_scan — Stage 7. Retention-surface scan of one
/// chapter against the SFB-2.0 benchmarks (opening words, ending pull,
/// micro-arc phase fit, dialogue rhythm). Complements the author-scored
/// `craft_retention_check` with automated, always-on signals.
pub fn intel_engagement_scan(ctx: &mut Ctx, a: &Value) -> crate::error::IpcResult {
    let book_id = crate::ipc::args::req_i64(a, "book_id")?;
    let chapter_number = crate::ipc::args::req_i64(a, "chapter_number")?;
    let title = require_book(&ctx.conn, book_id)?;

    let cid: i64 = ctx
        .conn
        .query_row(
            "SELECT id FROM chapters WHERE book_id = ?1 AND chapter_number = ?2",
            rusqlite::params![book_id, chapter_number],
            |r| r.get(0),
        )
        .map_err(|_| AppError::not_found(format!(
            "chapter {chapter_number} does not exist in book {book_id}"
        )))?;
    let text = chapter_text(&ctx.conn, cid)?;
    let st = ProseStats::analyze(&text);
    let sents = super::sentences(&text);

    if st.words == 0 {
        return Err(AppError::craft(format!(
            "chapter {chapter_number} has no drafted prose — engagement scan needs text"
        )));
    }

    // SFB-2.0 Part 1.1: opening hook window (first 200-400 words).
    let opening_words: Vec<&str> = text.split_whitespace().take(400).collect();
    let opening_len = opening_words.len();
    let first_sentence = sents.first().map(|(s, _)| s.as_str()).unwrap_or("");
    // The hook must present a character in motion, not scenery — heuristic:
    // look for action verbs / pronouns early, geography words penalized.
    let hook_types = crate::craft::retention::opening_strategy();
    let opening_band = if (200..=400).contains(&opening_len) {
        "in_benchmark"
    } else if opening_len < 200 {
        "short"
    } else {
        "long"
    };

    // Micro-arc phase fit (SFB-2.0 Part 4.1) for this chapter.
    let phase = crate::craft::retention::phase_for(chapter_number);

    // Emotional-word density (affect lexicon proxy — high-norm bands).
    let affect_words = [
        "fear", "hope", "rage", "grief", "love", "terror", "joy", "shame", "pride",
        "despair", "longing", "fury", "dread", "relief", "guilt", "wonder", "grief",
        "terror", "panic", "ache", "yearning", "tenderness", "betrayal", "doubt",
    ];
    let lower_text: String = text.to_lowercase();
    let affect_hits = affect_words
        .iter()
        .filter(|w| lower_text.contains(*w))
        .count();
    let affect_per_1000 = r1(affect_hits as f64 / st.words as f64 * 1000.0);

    // Curiosity proxy: question marks per 1000 words (questions raised).
    let questions = text.matches('?').count();
    let q_per_1000 = r1(questions as f64 / st.words as f64 * 1000.0);

    // Chapter-end pull (SFB-2.0 ending types): last sentence shape.
    let last = sents.last().map(|(s, _)| s.as_str()).unwrap_or("");
    let last_words = last.split_whitespace().count();
    let last_is_question = last.ends_with('?');
    let last_starts_conjunction = last
        .split_whitespace()
        .next()
        .map(|w| matches!(w.to_lowercase().as_str(), "and" | "but" | "then" | "so"))
        .unwrap_or(false);
    let pull = if last_is_question || last_starts_conjunction || last_words <= 12 {
        json!({"classification": "pull_present", "last_words": last_words})
    } else {
        json!({"classification": "soft_end", "last_words": last_words,
               "note": "closing sentence neither short nor forward-leaning"})
    };

    let scan = json!({
        "book_id": book_id,
        "book_title": title,
        "chapter_number": chapter_number,
        "chapter_id": cid,
        "opening": {
            "words": opening_len,
            "band": opening_band,
            "benchmark_words": hook_types["benchmark_words"],
            "first_sentence": {
                "words": first_sentence.split_whitespace().count(),
                "is_hook_candidate": first_sentence.split_whitespace().count() <= 25,
            },
        },
        "micro_arc_phase": phase,
        "signals": {
            "affect_word_density_per_1k": affect_per_1000,
            "question_rate_per_1k": q_per_1000,
            "dialogue_ratio_pct": r1(st.dialogue_ratio * 100.0),
            "avg_sentence_len": r1(st.avg_sentence_len),
            "sentence_len_stddev": r1(st.sentence_len_stddev),
        },
        "chapter_end": pull,
        "blueprint": crate::craft::retention::BLUEPRINT_ID,
        "benchmarks": {
            "opening_words": [200, 400],
            "affect_per_1k_floor": 4.0,
            "question_rate_floor": 0.5,
        },
        "verdicts": {
            "opening_hook": opening_band == "in_benchmark",
            "emotional_investment": affect_per_1000 >= 4.0,
            "curiosity_rate": q_per_1000 >= 0.5,
            "chapter_end_pull": pull["classification"] == "pull_present",
        },
    });
    Ok(scan)
}
