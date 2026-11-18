# AUTHR_OS — Principal Autonomous Systems & LLM Harness Audit Report

**Date:** 2026-11-18 · **Baseline:** `18c33fb` (tree clean, all 4 gates green) · **Fix commit:** `1bc09f1`
**Method:** forensic sweep of the actual tree — panic-surface inventory (test-stripped), injection surfaces (SQL, shell, path), archive handling, CI readiness, autonomy-rail review — followed by targeted fixes and full re-verification. The frozen contract harness was not touched; no test or gate was weakened; two tests were ADDED.

## Verdict

Two real defects found and fixed; everything else the sweep probed is defended correctly. The application passes a principal-level audit for its scope: **fail-closed surface, allowlisted IPC, parameterized SQL, argv-only subprocesses, tested path sandbox, bounded network layer, and human-gated autonomy with a decision ledger.** Post-fix state: all four gates + §14 forensics green, tree clean at `1bc09f1`.

## Findings fixed

### A-1 · Latent panic in the shared dispatcher — `craft_run` persisted-state path (Medium)
`src-tauri/src/craft/engine.rs:126-128` used `.expect("validated")` on catalog lookups. The `resolve()` helper validates only the *requested* id; an id coming from persisted `craft_state` passed through unvalidated. A stale or corrupt DB state (e.g., catalog id renamed across versions, binary downgrade) would panic the blocking worker thread — the GUI/CLI caller gets no response at all.
**Fix:** re-validate all three ids against the compiled catalog; unknown → typed `CRAFT_ERROR` with the same actionable message style as `resolve()`. Fail-closed, no valid-input behavior change.

### A-2 · Unbounded decompression in `project_import` (Medium-High, archive abuse)
`src-tauri/src/bundle/export.rs` read every archive entry fully into memory (`read_to_end`) with **no per-entry cap, no total budget, no entry-count limit**. A crafted or shared `.authr` archive (GBs of zeros deflated to a few MB) could exhaust RAM/disk before any check. Name-based Zip-Slip defense was already complete and tested; size-based abuse was not covered.
**Fix:** import budget — 20,000 entries max, 512 MiB per entry (declared size checked from the central directory **and** the actual read hard-capped via `take()`, because declared sizes can lie), 4 GiB total declared. Budgets are generous enough for audio-heavy legitimate bundles. Violations fail closed as `SECURITY_ERROR` / category `security` (existing closed-taxonomy code — no taxonomy widening). Also removed a dead, misleading "hard symlink defense" no-op block.
**Tests added (strengthening):** `T2.ZS6` — 533 MiB-of-zeros bomb entry (compresses to ~500 KiB) refused before decompression; `T2.ZS7` — 20,001-entry archive refused. Suite: 242 → **244**.

## Findings probed and cleared (no defect)

| Surface | Result |
|---|---|
| `security/sandbox.rs` percent-decoder `unwrap`s | Guarded by `is_ascii_hexdigit()` checks immediately above — provably safe |
| Dynamic SQL (`chapters.rs:93`, `books.rs:81`, `threads.rs:38/44`) | Static column **allowlists** + fully bound values — textbook parameterization, no injection path |
| Subprocess spawning (typst, ffmpeg ×3, self-exe) | All `Command::new` + `.arg()` argv — no shell interpolation anywhere |
| `unhex` → `try_into().unwrap()` (`release.rs:135,138`) | `unhex` enforces exact byte length + hex charset — infallible by construction |
| `benchmark_run` float sorts / indexing | `iterations` clamped 3–25 → samples never empty; durations never NaN |
| `extract_dialogue_spans` `unwrap` (`intel/mod.rs:272`) | Match scrutinee is literally `current.is_some()` — provably safe |
| `rag/index.rs:139` `unreachable!()` | Input validated against `SOURCES` two lines above — genuinely unreachable |
| `audio/cache.rs`, `release.rs` JSON serialization `unwrap`s | Serializing `serde_json::Value` is infallible (map keys are always strings) |
| `video/style.rs:118` default-style `expect` | Invariant test-covered (`style.rs:184` asserts the default exists) |
| `shell/mod.rs:43` startup `expect` | Desktop-startup-only path, GUI feature-gated — informational only |
| `unsafe` blocks | **0** — the one grep hit is a comment word in `storage/segments.rs:178` |
| Zip-Slip name defense (`validate_zip_entry`) | Complete: empty/null/absolute/backslash/drive/`..` all rejected; 5 existing BVA tests pass |

## Reliability & autonomy checks (Dimensions B & C)

- **CI:** `/.github/workflows/ci.yml` parses as valid YAML; 6 gates (§14 forensics → build → dep audit → clippy `-D warnings` → cargo test → pytest on release binary); pinned Rust 1.100.0.
- **Dependency audit:** `scripts/dep_audit.py` runs clean — 20 Rust + 17 npm deps, **none unused**.
- **§14 forensics:** `mock|stub|TODO|FIXME` in `src` *.ts/*.tsx = **0**; `Phase [0-9]` in components/stores = **0**; harness diff vs `0bd7c39` = 22 lines (documented legal evolution at `53af10b`, untouched).
- **Contract:** frozen surface intact — `CONTRACT_COMMANDS` = **89** by import; unknown commands still fail closed.
- **Autonomy rails:** live gate computation refuses weak content (score < 60 → refusal, `intel/pipeline.rs:434-438`); `GATED` = awaiting human approval; approvals recorded with `decided_by`/rationale in `pipeline_stages` + `intel_decisions` (decision ledger).

## Informational (no action taken — recorded for the release line)

1. `test_results.json` is a tracked acceptance snapshot dated 2026-11-10 (contract v1.6, rustc 1.99.1) — stale-dated relative to v1.7/v1.8; refresh at next release milestone.
2. No git remote configured — the queued push task must add it; carry `/.github/workflows/ci.yml` into the standalone repo or CI will not run there.
3. `cargo audit`/`cargo deny` (CVE advisory DB) and the 12-hour soak remain release-machine tasks (as documented in `docs/SECURITY_AUDIT.md`).

## Re-verification matrix (post-fix, commit `1bc09f1`)

| Gate | Result |
|---|---|
| `npm run build` | ✓ exit 0 (586 kB index chunk = known advisory) |
| `cargo clippy --all-targets -- -D warnings` | ✓ 0 warnings |
| `cargo test` | ✓ 153/153 |
| `python3 -m pytest tests -q` | ✓ **244/244** (242 + 2 new) |
| §14 forensics | ✓ 0 / 0 / harness diff 22 (legal) |
| Release binary | rebuilt (`cargo build --release`), deployed to tracked path, committed |
| `slim_workspace.sh` | ✓ `node_modules files=0, target files=1` |
| Tree | clean after commit `1bc09f1` |
