// AUTHR_OS — Market & audience research (contract v1.7 §4.20, Stage 1).
//
// `intel_market_analyze` fuses the book's live state (format, persona, word
// count, chapters) with a static commercial-genre knowledge base to produce
// a reader-demographics profile, market-gap flags and positioning guidance —
// all offline, all derived from countable state, no invented market data.
//
// The genre table describes *craft expectations* (typical word bands, pacing
// norms, audience reading patterns) that are stable public knowledge for
// trade publishing; anything volatile (live bestseller ranks, current trends)
// is deliberately out of scope — the report says so instead of guessing.

use super::{ensure_intel_schema, require_book, r1};
use crate::error::AppError;
use crate::ipc::Ctx;
use serde_json::{json, Value};

/// Commercial genre market profiles (static craft expectations).
fn genres() -> Vec<Value> {
    vec![
        json!({
            "id": "THRILLER", "label": "Thriller / Suspense", "family": "fiction",
            "word_band": [70000, 110000],
            "audience": {"core": "adults 25-54", "skew": "slight male", "habit": "commute and evening binge reads",
                         "finish_bias": "high — momentum-driven readers finish what they start"},
            "expectations": ["relentless forward momentum", "ticking-clock stakes", "chapter-end hooks",
                             "credible procedural or technical detail", "a protagonist under pressure"],
            "differentiation_levers": ["setting authenticity", "insider expertise", "moral ambiguity",
                                       "unusual occupation or lens", "regional texture"],
            "retention_drivers": ["hook-per-chapter density", "reversal cadence", "tension floor between payoffs"],
        }),
        json!({
            "id": "MYSTERY", "label": "Mystery / Crime", "family": "fiction",
            "word_band": [60000, 90000],
            "audience": {"core": "adults 30-65", "skew": "strong female", "habit": "series-loyal, one book per week",
                         "finish_bias": "very high — puzzle completion compels finishing"},
            "expectations": ["fair-play clueing", "a puzzle the reader can track", "series continuity",
                             "a sleuth with a repeatable method", "resolution that recontextualizes clues"],
            "differentiation_levers": ["sleuth occupation", "closed or unusual setting", "historical period",
                                       "fair-play rigor above genre norm", "community ensemble"],
            "retention_drivers": ["clue cadence", "suspect rotation", "series attachment to the sleuth"],
        }),
        json!({
            "id": "ROMANCE", "label": "Romance", "family": "fiction",
            "word_band": [55000, 95000],
            "audience": {"core": "adults 20-55", "skew": "strong female", "habit": "volume readers; 2-5 books/month in the habit",
                         "finish_bias": "high — emotional payoff seekers"},
            "expectations": ["central relationship arc", "emotional beats that compound", "a credible obstacle",
                             "consent and communication norms", "satisfying resolution (HEA/HFN conventions)"],
            "differentiation_levers": ["trope pairing freshness", "niche subculture setting", "voice humor",
                                       "dual-POV interiority", "found-family sidecast"],
            "retention_drivers": ["beat timing against genre convention", "banter quality", "tension maintenance"],
        }),
        json!({
            "id": "FANTASY", "label": "Fantasy", "family": "fiction",
            "word_band": [90000, 140000],
            "audience": {"core": "adults 18-45", "skew": "balanced", "habit": "immersive long reads; reread culture",
                         "finish_bias": "medium-high — sunk cost in worldbuilding pays off in completion"},
            "expectations": ["magic with costs and rules", "world logic that survives scrutiny",
                             "stakes escalating to civilizational scale", "ensemble with distinct agendas",
                             "payoff of planted setups"],
            "differentiation_levers": ["magic system originality", "non-medieval setting", "economic or political lens",
                                       "mythic register freshness", "constraint-driven plot"],
            "retention_drivers": ["wonder cadence", "POV thread collision timing", "payoff of long-planted setups"],
        }),
        json!({
            "id": "SCI_FI", "label": "Science Fiction", "family": "fiction",
            "word_band": [70000, 120000],
            "audience": {"core": "adults 18-55", "skew": "slight male", "habit": "idea-driven; newsletter and forum cultures",
                         "finish_bias": "medium — idea payoff carries completion"},
            "expectations": ["constraints established and honored", "no unearned miracles",
                             "extrapolation logic visible", "a human core under the concept",
                             "problem-solving on the page"],
            "differentiation_levers": ["near-future plausibility", "hard-science rigor", "social extrapolation",
                                       "unusual scale (micro or stellar)", "cross-disciplinary expertise"],
            "retention_drivers": ["mystery-of-the-world pacing", "competence payoff", "concept escalation"],
        }),
        json!({
            "id": "YOUNG_ADULT", "label": "Young Adult", "family": "fiction",
            "word_band": [55000, 90000],
            "audience": {"core": "13-18 (with substantial adult crossover)", "skew": "strong female",
                         "habit": "social-media-fueled; community-driven (BookTok-class channels)",
                         "finish_bias": "high — identity-stage readers bond hard"},
            "expectations": ["protagonist agency", "first-person immediacy", "adults off-center",
                             "identity stakes as primary stakes", "hope even in dark material"],
            "differentiation_levers": ["voice authenticity", "specific subculture", "format innovation",
                                      "emotional honesty", "trope-aware sincerity"],
            "retention_drivers": ["voice pull", "ship tension", "series-cliff architecture"],
        }),
        json!({
            "id": "MIDDLE_GRADE", "label": "Middle Grade", "family": "kids",
            "word_band": [30000, 55000],
            "audience": {"core": "8-12", "skew": "balanced", "habit": "school and library channels dominate",
                         "finish_bias": "high — chapter-end momentum matters most"},
            "expectations": ["kid competence and agency", "sensory fun", "one big-hearted theme",
                             "chapter ends that demand one more", "adults at arm's length"],
            "differentiation_levers": ["high-concept premise", "school-year texture", "gentle humor",
                                       "cross-category appeal (read-aloud)", "series potential"],
            "retention_drivers": ["chapter-end cliff density", "humor cadence", "friendship dynamics"],
        }),
        json!({
            "id": "LITERARY", "label": "Literary Fiction", "family": "fiction",
            "word_band": [60000, 110000],
            "audience": {"core": "adults 30-70", "skew": "balanced, education-weighted",
                         "habit": "review-driven; book-club cultures", "finish_bias": "medium — prestige and book-club deadlines"},
            "expectations": ["prose that rewards rereading", "interior consciousness", "theme embodied in plot",
                             "controlled metaphor", "an ending that lands the theme"],
            "differentiation_levers": ["voice originality", "structural ambition", "subject freshness",
                                       "regional or generational lens", "formal experiment with payoff"],
            "retention_drivers": ["sentence-level pleasure", "thematic accumulation", "image callbacks"],
        }),
        json!({
            "id": "NONFICTION_NF", "label": "Narrative Non-Fiction", "family": "nonfiction",
            "word_band": [50000, 90000],
            "audience": {"core": "adults 25-60", "skew": "slight female", "habit": "podcast-crossover readers",
                         "finish_bias": "medium-high — story carry"},
            "expectations": ["reconstructed scenes", "verifiable sourcing", "characters over statistics",
                             "a narrative arc, not a topic survey", "back matter with sources"],
            "differentiation_levers": ["access or archive edge", "narrative craft", "counter-narrative angle",
                                       "lived expertise", "timely resonance"],
            "retention_drivers": ["scene cadence", "suspense in the record", "payoff of the central question"],
        }),
        json!({
            "id": "SELF_HELP", "label": "Self-Help / Personal Development", "family": "nonfiction",
            "word_band": [40000, 60000],
            "audience": {"core": "adults 25-55", "skew": "slight female", "habit": "goal-cycle buyers (January, September)",
                         "finish_bias": "low-medium — practical readers skim; completion is a design problem"},
            "expectations": ["one transformation per chapter", "story-framework-practice rhythm",
                             "named frameworks", "actionable practices", "honest scope claims"],
            "differentiation_levers": ["practitioner credibility", "framework originality", "workbook integration",
                                       "audience specificity", "evidence quality"],
            "retention_drivers": ["practice cadence", "early wins for the reader", "progressive momentum"],
        }),
    ]
}

fn genre_by_id(id: &str) -> Option<Value> {
    genres().into_iter().find(|g| g["id"] == id)
}

/// Map the craft persona (v1.3 catalog) onto a market genre id.
fn persona_genre(persona_id: &str) -> Option<&'static str> {
    Some(match persona_id {
        "EDGE_THRILLER" | "TECHNO_THRILLER" | "SPY_COLD_WAR" => "THRILLER",
        "HARDBOILED_NOIR" | "CRIME_PROCEDURAL" | "CLASSIC_WHODUNIT" | "COZY_MYSTERY" => "MYSTERY",
        "ROMANTIC_TENSION" | "REGENCY_ROMANCE" | "PARANORMAL_ROMANCE" => "ROMANCE",
        "EPIC_FANTASY" | "PROGRESSION_FANTASY" | "SWORD_SORCERY" | "COZY_FANTASY"
        | "FAIRYTALE_RETOLDING" | "LITRPG_SYSTEM" => "FANTASY",
        "SPACE_OPERA" | "HARD_SF" | "DYSTOPIAN_VOICE" => "SCI_FI",
        "YA_FIRST_PERSON" => "YOUNG_ADULT",
        "MIDDLE_GRADE_ADV" => "MIDDLE_GRADE",
        "LITERARY_INTERIOR" | "PLAIN_MINIMALIST" | "MAGICAL_REALISM" | "SOUTHERN_GOTHIC"
        | "WESTERN_FRONTIER" | "SAGA_SWEEP" | "SLOW_BURN_HORROR" | "HUMOR_COMMERCIAL" => "LITERARY",
        "NARRATIVE_NONFICTION" | "MEMOIR_INTIMATE" | "JOURNALISTIC_CLEAR" => "NONFICTION_NF",
        "DIRECT_SELF_HELP" | "THOUGHT_LEADER" | "BUSINESS_PRACTICAL" | "SPIRITUAL_WARM"
        | "ACADEMIC_RIGOROUS" => "SELF_HELP",
        _ => return None,
    })
}

/// Map the project format (v1.3 catalog) onto a market genre id.
fn format_genre(format_id: &str) -> Option<&'static str> {
    Some(match format_id {
        "YOUNG_ADULT_NOVEL" => "YOUNG_ADULT",
        "MIDDLE_GRADE_NOVEL" | "CHAPTER_BOOK" => "MIDDLE_GRADE",
        "MEMOIR" | "NF_TRADE_BOOK" | "BIOGRAPHY" | "NARRATIVE_HISTORY" => "NONFICTION_NF",
        "SELF_HELP" | "HOW_TO_GUIDE" | "BUSINESS_BOOK" => "SELF_HELP",
        "POETRY_COLLECTION" | "ESSAY_COLLECTION" => "LITERARY",
        _ => return None,
    })
}

/// #75 intel_market_analyze — Stage 1. Read + persist (writer). Fuses live
/// book state with the genre knowledge base; the persisted snapshot feeds
/// the pipeline gate for stage 1 and the scorecard market KPI.
pub fn intel_market_analyze(ctx: &mut Ctx, a: &Value) -> crate::error::IpcResult {
    let book_id = crate::ipc::args::req_i64(a, "book_id")?;
    let title = require_book(&ctx.conn, book_id)?;
    ensure_intel_schema(&ctx.conn)?;

    // Live craft state (defaults when unset — the analysis is still useful).
    let craft = crate::craft::engine::get_state(&ctx.conn, book_id)?;
    let persona_id = craft["style_persona_id"].as_str().unwrap_or("EDGE_THRILLER").to_string();
    let format_id = craft["format_id"].as_str().unwrap_or("NOVEL").to_string();
    let persona = crate::craft::catalog::persona_by_id(&persona_id);

    // Resolve genre: explicit arg > persona mapping > format mapping.
    let genre_id = crate::ipc::args::get_str(a, "genre")
        .or_else(|| persona_genre(&persona_id).map(str::to_string))
        .or_else(|| format_genre(&format_id).map(str::to_string));
    let genre = genre_id
        .as_deref()
        .and_then(genre_by_id)
        .ok_or_else(|| AppError::craft(
            "no genre resolved from args/craft state — pass genre=THRILLER|MYSTERY|ROMANCE|FANTASY|SCI_FI|YOUNG_ADULT|MIDDLE_GRADE|LITERARY|NONFICTION_NF|SELF_HELP"
        ))?;

    // Manuscript dimensions (from the live chapter rows).
    let chapters = crate::storage::chapters::list(&ctx.conn, Some(book_id))?["chapters"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let words: i64 = chapters
        .iter()
        .map(|c| c["actual_word_count"].as_i64().unwrap_or(0))
        .sum();
    let target = crate::storage::books::get(&ctx.conn, book_id)?["target_word_count"]
        .as_i64()
        .unwrap_or(0);

    // Market-fit arithmetic: word band conformance.
    let band = genre["word_band"].as_array().cloned().unwrap_or_default();
    let (band_min, band_max) = (
        band.first().and_then(|v| v.as_i64()).unwrap_or(0),
        band.get(1).and_then(|v| v.as_i64()).unwrap_or(0),
    );
    let (word_fit, word_flag) = if target > 0 {
        if target >= band_min && target <= band_max {
            (100.0, "in_band")
        } else if target < band_min {
            let ratio = if band_min > 0 { target as f64 / band_min as f64 } else { 0.0 };
            (r1(ratio * 100.0), "under_band")
        } else {
            (r1(band_max as f64 / target as f64 * 100.0), "over_band")
        }
    } else {
        (0.0, "no_target")
    };

    // Gap flags: what a commercial reader in this genre expects that the
    // current project state cannot yet demonstrate.
    let has_scaffold = !craft["plan"].as_array().cloned().unwrap_or_default().is_empty()
        || !chapters.is_empty();
    let mut gaps: Vec<Value> = Vec::new();
    if !has_scaffold {
        gaps.push(json!({"area": "architecture", "message":
            "no chapter scaffold exists — run craft_scaffold before drafting",
            "priority": "high"}));
    }
    if target == 0 {
        gaps.push(json!({"area": "scope", "message":
            "no target word count set — craft_apply adopt_defaults=true installs the format default",
            "priority": "medium"}));
    }
    if words == 0 && !chapters.is_empty() {
        gaps.push(json!({"area": "manuscript", "message":
            "chapters exist but the manuscript has no drafted words",
            "priority": "info"}));
    }
    let persona_directive_ok = persona.is_some();
    if !persona_directive_ok {
        gaps.push(json!({"area": "voice", "message":
            format!("persona `{persona_id}` not in catalog — voice guidance unavailable"),
            "priority": "medium"}));
    }

    // Positioning: comp-title slots + differentiation levers as prompts.
    let levers = genre["differentiation_levers"].as_array().cloned().unwrap_or_default();
    let positioning = json!({
        "genre": genre["id"],
        "premise_questions": [
            "What does this book do that the top shelf in the genre does not?",
            "Which single scene would a reader screenshot and share?",
            "What comp titles does a bookseller shelve it between?",
        ],
        "differentiation_levers": levers,
        "comp_title_slots": 3,
        "blurb_skeleton": "<hook line>. <protagonist in situation> faces <obstacle>. <stakes escalation>. <genre promise>",
    });

    // Persist the market snapshot (feeds pipeline gate + scorecard).
    let audience_json = serde_json::to_string(&genre["audience"]).unwrap_or_else(|_| "{}".into());
    let positioning_json = serde_json::to_string(&positioning).unwrap_or_else(|_| "{}".into());
    ctx.conn.execute(
        "INSERT INTO intel_market(book_id, genre_id, audience_json, positioning_json, updated_at)
         VALUES (?1, ?2, ?3, ?4, strftime('%s','now'))
         ON CONFLICT(book_id) DO UPDATE SET
           genre_id = excluded.genre_id,
           audience_json = excluded.audience_json,
           positioning_json = excluded.positioning_json,
           updated_at = excluded.updated_at",
        rusqlite::params![
            book_id,
            genre["id"].as_str().unwrap_or(""),
            audience_json,
            positioning_json
        ],
    )?;
    ctx.after_commit()?;

    Ok(json!({
        "book_id": book_id,
        "book_title": title,
        "genre": genre["id"],
        "genre_label": genre["label"],
        "audience": genre["audience"],
        "expectations": genre["expectations"],
        "retention_drivers": genre["retention_drivers"],
        "market_fit": {
            "target_words": target,
            "drafted_words": words,
            "genre_band": band,
            "word_band_fit_pct": word_fit,
            "word_band_flag": word_flag,
        },
        "positioning": positioning,
        "gaps": gaps,
        "resolved_from": {
            "genre_source": if crate::ipc::args::get_str(a, "genre").is_some() { "arg" }
                else if persona_genre(&persona_id).is_some() { "style_persona" }
                else { "format" },
            "style_persona": persona_id,
            "format_id": format_id,
        },
        "scope_note": "Static craft-expectation knowledge; live bestseller ranks and trend data are out of scope (offline-first).",
    }))
}

/// #76 intel_market_get — read the persisted market snapshot for a book.
pub fn intel_market_get(ctx: &mut Ctx, a: &Value) -> crate::error::IpcResult {
    let book_id = crate::ipc::args::req_i64(a, "book_id")?;
    let title = require_book(&ctx.conn, book_id)?;
    ensure_intel_schema(&ctx.conn)?;
    let row = ctx.conn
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
    if row.is_none() {
        return Err(AppError::not_found(format!(
            "no market analysis for book {book_id} — run intel_market_analyze first"
        )));
    }
    Ok(json!({
        "book_id": book_id,
        "book_title": title,
        "market": row,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genre_catalog_is_wellformed() {
        let owned = genres();
        let ids: Vec<&str> = owned.iter().filter_map(|g| g["id"].as_str()).collect();
        assert_eq!(ids.len(), 10);
        assert!(ids.iter().all(|id| genre_by_id(id).is_some()));
        for g in &owned {
            let band = g["word_band"].as_array().unwrap();
            assert!(band[0].as_i64() < band[1].as_i64(), "band order for {}", g["id"]);
            assert!(!g["expectations"].as_array().unwrap().is_empty());
            assert!(!g["differentiation_levers"].as_array().unwrap().is_empty());
            assert!(!g["retention_drivers"].as_array().unwrap().is_empty());
        }
    }

    #[test]
    fn persona_genre_mapping_covers_catalog() {
        // Every catalog persona must map to a market genre id.
        for p in crate::craft::catalog::personas() {
            let pid = p["id"].as_str().unwrap();
            let g = persona_genre(pid)
                .unwrap_or_else(|| panic!("persona {pid} has no genre mapping"));
            assert!(genre_by_id(g).is_some(), "genre {g} not in market catalog");
        }
    }

    #[test]
    fn format_genre_mapping_is_valid() {
        for f in crate::craft::catalog::formats() {
            if let Some(g) = format_genre(f["id"].as_str().unwrap()) {
                assert!(genre_by_id(g).is_some());
            }
        }
    }
}
