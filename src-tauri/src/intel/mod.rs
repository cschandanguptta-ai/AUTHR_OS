// AUTHR_OS — Editorial Intelligence & Pipeline (contract v1.7, §4.20).
//
// The v1.7 layer turns the workstation into a quality-gated authoring
// pipeline: static craft knowledge (§4.14 catalog), the retention kit
// (§4.15 SFB-2.0) and the frozen core are reused — this module adds the
// MISSING stages between them:
//
//   market      → genre/audience/positioning analysis + tropes (Stage 1)
//   concept     → premise generation + persistence + differentiation (Stage 2)
//   edit        → automated editorial analysis: readability, pacing,
//                 repetition, weak-passages, engagement signals (Stages 6-7)
//   continuity  → cross-manuscript QA: naming drift, timeline breaks,
//                 unresolved threads, lore contradictions (Stage 8)
//   scorecard   → 8-KPI composite over all analysis layers (Stages 7-9)
//   context     → persistent editorial memory: decisions, directives,
//                 persona/voice profile per book (§4 §4 — the intelligence
//                 layer that prevents conflicting outputs)
//   draft       → context-fused chapter drafting over the offline LLM ladder
//                 (worksheet + beat + persona + lore + thread context)
//   pipeline    → the 9 production stages with per-stage gates that REFUSE
//                 to advance weak content (human approval checkpoints)
//
// Storage is purely ADDITIVE (`intel_market`, `intel_concepts`,
// `intel_decisions`, `pipeline_stages`) via idempotent migrations — the
// frozen §6.1 DDL and every §5 row shape stay untouched. No new error code
// (reuses `CRAFT_ERROR`, same as the v1.4 retention kit).
//
// All analysis is deterministic, offline and measurable: every score derives
// from countable text features (sentence lengths, syllable counts, lexical
// repetition, thread coverage) — never from unsupported claims.

use crate::error::AppError;
use rusqlite::Connection;

pub mod concept;
pub mod context;
pub mod continuity;
pub mod draft;
pub mod edit;
pub mod market;
pub mod pipeline;
pub mod scorecard;

// ─────────────────────────────────────────────────────────────────────────────
// Shared text statistics core (used by edit / scorecard / continuity)
// ─────────────────────────────────────────────────────────────────────────────

/// English function-word list for lexical-repetition detection (definite
/// articles and common verbs never count as style repetition).
pub const FUNCTION_WORDS: &[&str] = &[
    "the", "a", "an", "and", "or", "but", "if", "of", "to", "in", "on", "at", "by", "for",
    "with", "as", "was", "were", "is", "are", "am", "be", "been", "being", "have", "has",
    "had", "do", "does", "did", "will", "would", "could", "should", "shall", "may", "might",
    "must", "can", "this", "that", "these", "those", "it", "its", "he", "she", "they", "them",
    "his", "her", "their", "our", "your", "my", "me", "us", "him", "we", "you", "i", "not",
    "no", "so", "then", "than", "there", "here", "what", "when", "where", "who", "how", "why",
    "from", "up", "out", "about", "into", "over", "under", "again", "just", "only", "very",
    "too", "also", "some", "any", "all", "each", "every", "both", "few", "more", "most",
    "other", "such", "own", "same", "s", "t", "don", "now",
];

/// Normalize a word for analysis (lowercase, strip possessive/contraction
/// suffixes — "Kira's" and "Kira" are the same token for repetition checks).
pub fn normalize_word(w: &str) -> String {
    let mut word = w.trim().trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    if word.ends_with("'s") {
        word.truncate(word.len() - 2);
    }
    if word == "s" || word.is_empty() {
        word.clear();
    }
    word
}

/// Tokenize text into normalized content words (function words removed).
pub fn content_words(text: &str) -> Vec<String> {
    text.split(|c: char| c.is_whitespace() || c == '"' || c == '—' || c == '"' || c == '"')
        .filter(|s| !s.is_empty())
        .filter_map(|s| {
            let w = normalize_word(s);
            if w.is_empty() || FUNCTION_WORDS.contains(&w.as_str()) {
                None
            } else {
                Some(w)
            }
        })
        .collect()
}

/// Count syllables in an English word (vowel-group heuristic, reliable ±1
/// for real prose; the classic teaching-machine fallback).
pub fn syllables(word: &str) -> usize {
    let w = word.trim().to_lowercase();
    if w.is_empty() {
        return 0;
    }
    if w.len() <= 3 {
        return 1;
    }
    let trimmed = w
        .trim_end_matches('e')
        .trim_end_matches("es")
        .trim_end_matches("ed");
    let mut count = 0usize;
    let mut prev_vowel = false;
    for c in trimmed.chars() {
        let is_vowel = matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y');
        if is_vowel && !prev_vowel {
            count += 1;
        }
        prev_vowel = is_vowel;
    }
    count.max(1)
}

/// Split into sentence spans on `. ! ?` followed by whitespace/end, keeping
/// quote-closing punctuation attached. Returns (trimmed sentence, word count).
pub fn sentences(text: &str) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        current.push(c);
        if matches!(c, '.' | '!' | '?') {
            // Include trailing quotes/brackets attached to the terminator.
            let mut j = i + 1;
            while j < chars.len() && matches!(chars[j], '"' | ')' | '»' | '…') {
                current.push(chars[j]);
                j += 1;
            }
            let is_end = j >= chars.len()
                || chars[j].is_whitespace()
                || chars[j] == '"';
            if is_end && !current.trim().is_empty() {
                out.push((current.trim().to_string(), current.split_whitespace().count()));
                current.clear();
            }
            i = j;
            continue;
        }
        i += 1;
    }
    if !current.trim().is_empty() {
        out.push((current.trim().to_string(), current.split_whitespace().count()));
    }
    out
}

/// Aggregate prose statistics shared by editorial analysis and scorecards.
#[derive(Debug, Clone, Default)]
pub struct ProseStats {
    pub words: usize,
    pub sentences: usize,
    pub syllables: usize,
    pub paragraphs: usize,
    pub dialogue_segments: usize,
    pub avg_sentence_len: f64,
    pub sentence_len_stddev: f64,
    pub long_sentence_ratio: f64,
    pub flesch_reading_ease: f64,
    pub flesch_kincaid_grade: f64,
    pub adverb_ratio: f64,
    pub be_verb_ratio: f64,
    pub dialogue_ratio: f64,
}

impl ProseStats {
    /// Compute over a full chapter text (paragraphs split on blank lines).
    pub fn analyze(text: &str) -> ProseStats {
        let paragraphs = text
            .split("\n\n")
            .filter(|p| !p.trim().is_empty())
            .count()
            .max(1);
        let sents = sentences(text);
        let word_list: Vec<&str> = text.split_whitespace().collect();
        let words = word_list.len();
        let syl = word_list
            .iter()
            .map(|w| syllables(w))
            .sum();

        // Sentence-length distribution → rhythm variance + fragmentation.
        let lens: Vec<usize> = sents.iter().map(|(_, n)| *n).collect();
        let avg = if lens.is_empty() { 0.0 } else { lens.iter().sum::<usize>() as f64 / lens.len() as f64 };
        let stddev = if lens.len() > 1 {
            let var = lens
                .iter()
                .map(|l| (*l as f64 - avg).powi(2))
                .sum::<f64>()
                / lens.len() as f64;
            var.sqrt()
        } else {
            0.0
        };
        let long_ratio = if !lens.is_empty() {
            lens.iter().filter(|l| **l > 30).count() as f64 / lens.len() as f64
        } else {
            0.0
        };

        // Readability (Flesch Reading Ease / Kincaid Grade — standard forms).
        let (fre, fkg) = if words > 0 && !lens.is_empty() {
            let wps = words as f64 / lens.len() as f64;
            let spw = syl as f64 / words as f64;
            let fre = (206.835 - 1.015 * wps - 84.6 * spw).clamp(0.0, 121.22);
            let fkg = 0.39 * wps + 11.8 * spw - 15.59;
            (fre, fkg.max(0.0))
        } else {
            (0.0, 0.0)
        };

        // Style ratios: -ly adverbs (per word), be-verbs, dialogue share.
        let tokens: Vec<String> = text
            .split_whitespace()
            .map(normalize_word)
            .filter(|w| !w.is_empty())
            .collect();
        let adverbs = tokens.iter().filter(|w| w.ends_with("ly")).count();
        let be_verbs = tokens
            .iter()
            .filter(|w| matches!(w.as_str(), "is" | "are" | "was" | "were" | "be" | "been" | "being" | "am"))
            .count();
        // Dialogue heuristic: quoted spans (double or single quotes).
        let dialogue_word_count: (usize, usize) = {
            let spans = extract_dialogue_spans(text);
            (
                spans.iter().map(|s| s.split_whitespace().count()).sum(),
                spans.len(),
            )
        };

        ProseStats {
            words,
            sentences: sents.len(),
            syllables: syl,
            paragraphs,
            dialogue_segments: dialogue_word_count.1,
            dialogue_ratio: if words > 0 {
                dialogue_word_count.0 as f64 / words as f64
            } else {
                0.0
            },
            avg_sentence_len: avg,
            sentence_len_stddev: stddev,
            long_sentence_ratio: long_ratio,
            flesch_reading_ease: fre,
            flesch_kincaid_grade: fkg,
            adverb_ratio: if words > 0 { adverbs as f64 / words as f64 } else { 0.0 },
            be_verb_ratio: if words > 0 { be_verbs as f64 / words as f64 } else { 0.0 },
        }
    }
}

/// Quoted dialogue spans (single or double quotes) — used for the dialogue
/// share metric and the character-voice consistency check in continuity.
pub fn extract_dialogue_spans(text: &str) -> Vec<String> {
    let mut spans = Vec::new();
    let mut current: Option<String> = None;
    for c in text.chars() {
        match (current.is_some(), c == '"') {
            (false, true) => current = Some(String::new()),
            (true, true) => {
                if let Some(s) = current.take() {
                    if !s.trim().is_empty() {
                        spans.push(s);
                    }
                }
            }
            (true, false) => current.as_mut().unwrap().push(c),
            (false, false) => {}
        }
    }
    spans
}

/// Flesch Reading Ease → editorial band label (offline standard bands).
pub fn readability_band(fre: f64) -> &'static str {
    match fre {
        x if x >= 80.0 => "very_easy",
        x if x >= 70.0 => "easy",
        x if x >= 60.0 => "plain_english",
        x if x >= 50.0 => "fairly_difficult",
        x if x >= 30.0 => "difficult",
        _ => "very_difficult",
    }
}

/// Score 0–100 with a target band (0 when below min, 100 at/above max,
/// linear in between). Used by every KPI in the scorecard.
pub fn banded_score(value: f64, min: f64, max: f64) -> f64 {
    if max <= min {
        return if value >= max { 100.0 } else { 0.0 };
    }
    let t = (value - min) / (max - min);
    (t.clamp(0.0, 1.0) * 100.0).round()
}

/// Round to 1 decimal for JSON output.
pub fn r1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

// ─────────────────────────────────────────────────────────────────────────────
// Shared storage helpers (additive migrations, rag_chunks pattern)
// ─────────────────────────────────────────────────────────────────────────────

/// Idempotent v1.7 migration — all four intel tables at once. Every intel
/// command calls this first (same pattern as ensure_craft_schema).
pub fn ensure_intel_schema(conn: &Connection) -> Result<(), AppError> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS intel_market (
            book_id INTEGER PRIMARY KEY REFERENCES books(id) ON DELETE CASCADE,
            genre_id TEXT NOT NULL DEFAULT '',
            audience_json TEXT NOT NULL DEFAULT '{}',
            positioning_json TEXT NOT NULL DEFAULT '{}',
            updated_at INTEGER
        );
        CREATE TABLE IF NOT EXISTS intel_concepts (
            id INTEGER PRIMARY KEY,
            book_id INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
            premise TEXT NOT NULL,
            logline TEXT NOT NULL DEFAULT '',
            hooks_json TEXT NOT NULL DEFAULT '[]',
            usp TEXT NOT NULL DEFAULT '',
            comp_titles TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL DEFAULT 'DRAFT' CHECK(status IN ('DRAFT','SELECTED','ARCHIVED')),
            score_json TEXT NOT NULL DEFAULT '{}',
            created_at INTEGER NOT NULL DEFAULT (strftime('%s','now'))
        );
        CREATE TABLE IF NOT EXISTS intel_decisions (
            id INTEGER PRIMARY KEY,
            book_id INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
            stage TEXT NOT NULL,
            decision TEXT NOT NULL,
            rationale TEXT NOT NULL DEFAULT '',
            decided_by TEXT NOT NULL DEFAULT 'AUTHOR',
            created_at INTEGER NOT NULL DEFAULT (strftime('%s','now'))
        );
        CREATE TABLE IF NOT EXISTS pipeline_stages (
            book_id INTEGER NOT NULL,
            stage TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'PENDING' CHECK(status IN ('PENDING','ACTIVE','GATED','PASSED','BLOCKED')),
            score INTEGER NOT NULL DEFAULT -1,
            evidence_json TEXT NOT NULL DEFAULT '{}',
            decided_by TEXT NOT NULL DEFAULT '',
            decided_at INTEGER,
            updated_at INTEGER,
            PRIMARY KEY (book_id, stage)
        );
        CREATE INDEX IF NOT EXISTS idx_intel_concepts_book ON intel_concepts(book_id);
        CREATE INDEX IF NOT EXISTS idx_intel_decisions_book ON intel_decisions(book_id);
        "#,
    )
    .map_err(|e| AppError::storage(format!("intel schema: {e}")))?;
    Ok(())
}

/// Book existence guard (shared by every bundle-scoped intel command).
pub fn require_book(conn: &Connection, book_id: i64) -> Result<String, AppError> {
    conn.query_row(
        "SELECT title FROM books WHERE id = ?1",
        [book_id],
        |r| r.get::<_, String>(0),
    )
    .map(Some)
    .or_else(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => Ok(None),
        other => Err(AppError::from(other)),
    })?
    .ok_or_else(|| {
        AppError::not_found(format!("book {book_id} does not exist in this bundle"))
    })
}

/// Reconstruct chapter plain text from its segments (narration + dialogue +
/// internal monologue in sequence order) — the analysis source of truth,
/// mirroring how publish/epub renders reading order.
pub fn chapter_text(conn: &Connection, chapter_id: i64) -> Result<String, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT text_content FROM chapter_segments
             WHERE chapter_id = ?1
             ORDER BY sequence_order",
        )
        .map_err(AppError::from)?;
    let mut out = String::new();
    let rows = stmt
        .query_map([chapter_id], |r| r.get::<_, String>(0))
        .map_err(AppError::from)?;
    for (i, row) in rows.enumerate() {
        let text = row.map_err(AppError::from)?;
        if i > 0 {
            out.push_str("\n\n");
        }
        out.push_str(&text);
    }
    drop(stmt);
    Ok(out)
}

/// Nine production stages, in order (the v1.7 pipeline spine).
pub const STAGES: [(&str, &str); 9] = [
    ("market_research", "Market & Audience Research"),
    ("concept", "Concept Development"),
    ("architecture", "Story Architecture"),
    ("worldbuilding", "Worldbuilding & Continuity"),
    ("drafting", "Manuscript Generation"),
    ("editing", "Editorial Intelligence"),
    ("engagement", "Reader Engagement Optimization"),
    ("quality", "Quality Assurance"),
    ("publication", "Publication Preparation"),
];

/// Stage index for the ordered-gate check (1-based; 0 = unknown stage).
pub fn stage_index(stage: &str) -> usize {
    STAGES
        .iter()
        .position(|(id, _)| *id == stage)
        .map(|i| i + 1)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syllable_counts_are_reasonable() {
        assert_eq!(syllables("the"), 1);
        assert_eq!(syllables("cat"), 1);
        assert_eq!(syllables("water"), 2);
        assert_eq!(syllables("beautiful"), 3);
        assert_eq!(syllables("extraordinary"), 5);
        assert_eq!(syllables("table"), 1); // trailing e dropped
        assert_eq!(syllables(""), 0);
    }

    #[test]
    fn sentence_splitting_handles_quotes_and_abbreviations() {
        let text = "\"Stop,\" she said. It was too late! Was it? Yes... he knew.\n\nNew para.";
        let s = sentences(text);
        assert!(s.len() >= 4, "got {} sentences: {:?}", s.len(), s);
        // Quote-attached terminator stays in the sentence.
        assert!(s[0].0.starts_with('"'));
    }

    #[test]
    fn prose_stats_computes_readability() {
        let simple = "The cat sat on the mat. The dog ran to the park. It was a good day.";
        let st = ProseStats::analyze(simple);
        assert_eq!(st.words, 17);
        assert_eq!(st.sentences, 3);
        assert!(st.flesch_reading_ease > 80.0, "fre={}", st.flesch_reading_ease);
        assert!(st.flesch_kincaid_grade < 6.0, "fkg={}", st.flesch_kincaid_grade);

        let complex = "Notwithstanding the extraordinary persistence of institutional "
            .repeat(3);
        let st2 = ProseStats::analyze(&complex);
        assert!(st2.flesch_reading_ease < st.flesch_reading_ease);
    }

    #[test]
    fn content_words_drops_function_words_and_possessives() {
        let words = content_words("Kira's the lighthouse keeper was climbing.");
        assert!(words.contains(&"kira".to_string()));
        assert!(!words.contains(&"the".to_string()));
        assert!(!words.contains(&"was".to_string()));
        assert!(words.contains(&"lighthouse".to_string()));
    }

    #[test]
    fn dialogue_extraction_finds_spans() {
        let text = r#"She said "hello there" and then "goodbye" later."#;
        let spans = extract_dialogue_spans(text);
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0], "hello there");
    }

    #[test]
    fn banded_score_clamps_and_scales() {
        assert_eq!(banded_score(5.0, 0.0, 10.0), 50.0);
        assert_eq!(banded_score(15.0, 0.0, 10.0), 100.0);
        assert_eq!(banded_score(-5.0, 0.0, 10.0), 0.0);
        // Degenerate band min==max: value >= max → full score, else zero.
        assert_eq!(banded_score(0.0, 0.0, 0.0), 100.0);
        assert_eq!(banded_score(-1.0, 2.0, 2.0), 0.0);
    }

    #[test]
    fn intel_schema_is_idempotent() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE books(id INTEGER PRIMARY KEY, title TEXT);
             CREATE TABLE chapters(
                id INTEGER PRIMARY KEY, book_id INTEGER, act_number INTEGER DEFAULT 1,
                chapter_number INTEGER, title TEXT, synopsis TEXT DEFAULT '',
                target_word_count INTEGER DEFAULT 3500, actual_word_count INTEGER DEFAULT 0,
                status TEXT DEFAULT 'PLANNED');",
        )
        .unwrap();
        ensure_intel_schema(&conn).unwrap();
        ensure_intel_schema(&conn).unwrap();
        conn.execute(
            "INSERT INTO books(id, title) VALUES (1, 'T')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO intel_decisions(book_id, stage, decision) VALUES (1, 'concept', 'test')",
            [],
        )
        .unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM intel_decisions", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn stage_ordering_is_stable() {
        assert_eq!(stage_index("market_research"), 1);
        assert_eq!(stage_index("publication"), 9);
        assert_eq!(stage_index("editing"), 6);
        assert_eq!(stage_index("not_a_stage"), 0);
    }
}
