# AUTHR_OS — UX & Capability Audit (Phase 1, 2026-11-14)

Scope: full repository inspection (frontend `src/`, backend `src-tauri/src`, contract tests).
Method: two independent read-only inventories with file:line evidence, reconciled against the
frozen IPC contract v1.7 (COMMAND_COUNT = 89, `src-tauri/src/lib.rs:16`). Every claim below is
evidence-backed; nothing is asserted from module names alone.

## 1. What the backend actually is

One frozen dispatcher (`ipc/mod.rs:93-272`) serving Tauri + CLI; SQLite WAL per bundle
(`storage/db.rs:147-154`); single-writer lease (`.authr_lock`, 120 s TTL, stale recovery);
36 write-gated commands (`ipc/mod.rs:53-90`); embedded git auto-commit per chapter write
(`storage/git.rs:80-86`).

| Capability | Commands | Real behavior (evidence) |
|---|---|---|
| Project lifecycle | `project_*` 6 | init/open/close/lock/export/import; lease + read-only mount |
| Book / chapter / segment | `book_` 5, `chapter_` 5, `segment_` 4 | status machine PLANNED→…→PUBLISHED (`db.rs:43`); FTS5 search; AST↔Lexical sync |
| Characters / lore / threads | 9 | voice-cast (IPA + engine), lorebook KV, Chekhov ledger INTRODUCED/ESCALATED/RESOLVED |
| Craft | `craft_*` 6 + retention 3 | 25 formats × 37 personas × arcs; beats→chapters scaffold; 7-criterion QC scoring |
| Intel | `intel_*` 15 | market (static genre catalog + live book state), concepts (template archetypes + Jaccard originality), edit_analyze (11 metrics + Flesch), engagement (5 signals), continuity audit (6 checks), 8-KPI scorecard, 9-stage gated pipeline with persisted approvals, `intel_decisions` ledger |
| Audio | `audio_*` 6 | G2P pronunciations, lookahead plan, chained synthesis, ACX mastering + validation, cache |
| Video | `video_*` 5 | scene plan, R2I render, ffmpeg assemble, validate, style |
| Publish | `publish_*` 5, `kdp_*` 2, `release_*` 2 | EPUB 3 (OCF), DOCX, Typst (+PDF if binary), captions, M4B; kdp readiness with royalty math + HTML sanitize; ed25519 signed manifests |
| RAG / local AI | `rag_` 3, `local_*` 3 | 384-dim index over lorebook/characters/chapters; llama.cpp `/completion` or OFFLINE_GRAMMAR fail-closed |
| Providers | `provider_*` 3 | settings ladder, hardened fetch (429/5xx retry), live probe |
| Maintenance | 4 | git snapshot, clean sweep, sandbox normalize, media read |

## 2. What the frontend actually exposes

9 surfaces (Cockpit + 8 studios, `App.tsx:21-41`), 15 zustand stores, 85 IPC wrappers
(`ipc/api.ts`), dashboard overlay with deterministic NBA ladder (`lib/nba.ts`), command
palette (26 commands), keyboard map 1–8 (R-14 pinned). No SSE/WebSocket anywhere (verified
by grep across `src/`); long-running work is client-orchestrated state machines
(`audioRunStore.ts:120-226`, publish rows, video repaint loop).

## 3. Findings against the ten audit questions

1. **Existing functionality** — see §1/§2; all 89 commands reachable except `rag_*` (binder
   panel only), `keychain_*` (provider modal only), `media_read` (thumbnails only).
2. **Missing functionality (backend, honest)** — no research vault (no fact/source/citation
   store; `rag_chunks.source` constrained to `lorebook|characters|chapters`,
   `rag/store.rs:16`); no job queue or execution-state table; no token spend ledger
   (`max_tokens` unmetered, `localai/llm.rs:164`); no version/rollback commands (git is a
   safety net, zero restore paths); no epubcheck-grade validator (kdp_check checks file
   existence, `craft/kdp.rs:210`); no SSE/event stream (zero `emit` in src-tauri).
3. **Incomplete workflows** — localization drafts are client-side only (no persistence
   command); "YouTube script import" parses but cannot import chapters; wizard collects only
   title/author/path while `books` carries premise/genre/structure/targets columns.
4. **UX friction** — findings (continuity, retention flags) live only inside their studios;
   run progress invisible outside the originating studio; lease state is a dot with no
   explainer surface; "no lease recorded" chip ambiguous for new users.
5. **Duplicate functionality** — KDP card in Publish redirects to Craft (by design, but the
   split is undocumented in-UI); continuity surfaces in both Craft retention and Pipeline.
6. **Broken navigation** — none found; shortcuts pinned and consistent; palette covers all
   studios. Gap: no surface lists "everything that can run" for discovery.
7. **Missing automation visibility** — decisions are persisted (`intel_decisions`) but no UI
   reads them (`grep intelDecisionsList src/` = definition only, never rendered); audio/publish
   run histories exist in stores but only render inside their studios.
8. **Missing author controls** — no autonomy-mode selection (backend is synchronous
   human-gated by design); no directive surface (`intel_directive_set` exists, unwrapped in UI);
   proposal accept/discard is all-or-nothing per chip.
9. **Missing end-to-end integration** — dashboard answers book-state and NBA but not "what is
   AI doing right now" (no aggregation of active run stores) nor "what needs my attention"
   (no pipeline gate summary outside Pipeline Studio).
10. **Backend capabilities not exposed** — `intel_decisions_list`, `intel_directive_set`,
    `intel_context`, `rag_status`, `local_ai_status`, `git_snapshot` history (commits exist
    but no list/restore), retention worksheet as data, audio cache stats outside Audio.

## 4. IA mapping (brief's 10 nav items → reality)

| Brief item | AUTHR_OS surface | Status this build |
|---|---|---|
| Dashboard | Dashboard overlay (upgraded) | shipped — five-questions layout |
| My Books | Welcome recents + book context chip | partial (recents cap 5, no in-app library) |
| Create New Book | Welcome create wizard (upgraded) | shipped — brief persisted via `book_*` |
| Authoring Studio | Cockpit (novel) + Craft | existing, keys 1/6 |
| AI Activity Center | **Activity studio (new, key 9)** | shipped over real state: decisions ledger, run histories, engine status |
| Research Library | — | **contract required** (research_* CRUD + provenance) — not fabricated |
| Editorial & Quality | Pipeline gates + Craft retention QC | existing (Pipeline = editorial command center) |
| Publishing Center | Publish + Craft KDP | existing |
| Analytics | Marketing (storefront/SEO builders) | existing, honestly labeled |
| Settings | Settings popover + provider modal | existing |

## 5. Required API contracts (documented, deliberately NOT implemented frontend-only)

1. `research_record_upsert/list/link`, table `research_records(id, kind, title, body,
   source_ref, verified, linked_chapter)` — Research Vault.
2. `job_enqueue/list/cancel` + table `job_runs(id, kind, state, progress, started_at,
   finished_at, error)` + Tauri event channel `job://progress` — background execution and
   the streaming Activity timeline. Until then the Activity Center renders completed runs
   and the decisions ledger truthfully, never live progress it cannot know.
3. `token_ledger_append/summarize`, table `token_spend(command, model, prompt_tokens,
   completion_tokens, ts)` — budget enforcement + consumption display.
4. `version_list/diff/restore` over the existing git layer — version history with rollback.
5. `export_preflight(epubcheck-grade)` — real validator behind the preflight UI.

## 6. Acceptance-test disposition (Part 9)

Pass today end-to-end (CLI-verified tiers 1–4 + UI): 1, 3, 4, 5, 8, 9, 14, 15 (lease
recovery), 17 (five formats), 20 (no fabricated status anywhere). Pass after this build's UI
work: 2 (architecture via craft scaffold + concepts), 6→partial (activity ledger visible;
live streaming needs contract #2), 12, 16, 19 (decisions ledger + git). Blocked on contract:
7 (no idempotency keys — retry may duplicate rows), 10/11 (continuity findings exist but not
linked passages; research provenance absent), 13 (voice drift = naming-drift check only),
18 (no restricting validator).

## 7. Sovereignty & non-negotiables

Every stage action remains author-triggered; `intel_stage_pass` refuses out-of-order
approval (`pipeline.rs:443`); confirmed rows are never overwritten silently (`lorebook`
hash-check on edit-after-use, `intel/continuity.rs`); no mock data paths exist in `src/`
(forensics gate §14 runs in CI). The Activity Center renders recorded truth (decisions,
durations, states) and labels anything estimated as such.
