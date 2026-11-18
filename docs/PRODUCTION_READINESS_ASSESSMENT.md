# AUTHR_OS — Production-Readiness Assessment (AI Harness: Safe / Reliable / Autonomous)

**Date:** 2026-11-18 · **HEAD:** `b49ccb5` · **Method:** forensic sweep of the actual tree (code, tests, CI, audit docs) — every claim below cites a file or a test.

## Verdict

**Yes — production-ready as a human-gated authoring harness; not yet a fully autonomous agent platform, and that is by design.** The rails that stop an agent "going off the rails" are real, tested, and enforced in CI: a frozen 89-command allowlist that fails closed, a path sandbox, a live quality-gate pipeline that *refuses* weak content and cannot be self-approved by the agent, a recorded decision ledger, bounded network calls, and 395 green tests gating every push. The honest gaps are named at the end — none are architectural; they are release-machine and ops tasks.

## 1. Can it run SAFELY? — Verified

| Threat | Rail in the code | Evidence |
|---|---|---|
| Path traversal / Zip-Slip / UNC abuse | `security/sandbox.rs`: null-byte rejection, verbatim-prefix normalization, percent-decoding that *rejects encoded traversal*, `..` segment rejection, `canonicalize()` + root-jail check (`canon.starts_with(&canon_root)`), symlink rejection, cloud-sync dir detection | `src-tauri/src/security/sandbox.rs:154-179`; pytest `test_t1_sandbox.py`, `test_t2_path_traversal.py`, `test_t2_zip_slip.py` |
| Unbounded command surface (agent invents actions) | ONE table-driven dispatcher for GUI/CLI/tests; unknown command → fail-closed `BUNDLE_ERROR` + contract pointer; frozen surface asserted via `authr --contract` | `src-tauri/src/shell/mod.rs:15-25`; `tests/helpers/ipc_contract_harness.py` — `CONTRACT_COMMANDS` = **89** (verified by import today) |
| Secret leakage | OS keychain (`keyring-rs`) with headless mock; API keys env-only; `provider_get` returns **redacted** key material; repo-wide scan: 0 hardcoded credentials; release signing via ed25519 keys held in keychain | `src-tauri/src/security/keychain.rs:1-10`; `src-tauri/src/providers.rs:7,26`; `docs/SECURITY_AUDIT.md` §1 |
| Malicious/hostile content input | Shared FTS5 query sanitizer (SQL-injection-safe, reused everywhere); KDP description passed through a **whitelist** HTML sanitizer with hostile-input tests | `src-tauri/src/rag/store.rs` (`fts_sanitize`); `src-tauri/src/craft/kdp.rs:92-110,781-797`; `src-tauri/src/storage/segments.rs:78-83` |
| Runaway network calls / huge responses | Bounded retries with backoff (retryable: 429/500/502/503/504), per-attempt timeout clamped 5–300 s, **64 MiB response cap**, PNG/JPEG magic-byte sniffing, **fails CLOSED** on error; CI runs fully offline (`AUTHR_TTS_OFFLINE=1` short-circuits engines) | `src-tauri/src/providers.rs:11-35,226-242,316`; `docs/SECURITY_AUDIT.md` §4 |
| Unbounded generation | `max_tokens` clamped to 1–4096 per call | `src-tauri/src/ipc/studio.rs:453` |
| Shell injection via ffmpeg/typst | argv-passed arguments only — no shell interpolation; file lists quoted (`abs_escape`) | `docs/SECURITY_AUDIT.md` §4 |
| Memory safety | **0 `unsafe` blocks** in `src-tauri/src` | `rg -c "unsafe" src-tauri/src` → no matches |
| Missing credentials | Missing API key maps to `ENGINE_UNAVAILABLE` (fail-closed), not a fallback path | `src-tauri/src/audio/tts.rs:738` test |

## 2. Can it run RELIABLY? — Verified

- **395 automated tests, all green today at `b49ccb5`:** 153/153 Rust unit + 242/242 pytest E2E/contract (41 modules) — executed against the *release* binary, not a dev build.
- **CI on every push (`/.github/workflows/ci.yml`)** — 6 gates: §14 forensics (mock|stub|TODO|FIXME = 0, Phase-N = 0) → frontend build (tsc + vite) → dependency audit (every declared dep must be referenced) → clippy `-D warnings` → cargo test → pytest contract suite. Toolchain pinned to Rust 1.100.0; concurrency-canceled; 90-min timeout.
- **Contract drift detection:** the frozen harness is diff-checked against baseline (`git diff 0bd7c39 HEAD -- …/ipc_contract_harness.py`) on every patrol; current 22-line delta = documented legal evolution at `53af10b`, never silent drift.
- **Closed error taxonomy:** 9 v1 codes + 4 v1.1 codes; every negative test asserts the code/category pairing (`assert_envelope_error`) — errors are typed, not strings.
- **Endurance sanity in CI:** `benchmark_run` asserts cold-start (~1.9 ms), peak RSS and binary-size thresholds; tier-4 scenario drives synthesis → master → five-format publish in one flow.
- **Self-healing ops:** `restore_env.sh` (one-pass environment recovery) + `slim_workspace.sh` (hygiene, verified `node_modules files=0, target files=1` today).
- **Honest debt tracking:** `docs/tech-debt.md` (158 lines), `docs/invariants-and-gotchas.md` (188), `docs/FORENSIC_AUDIT.md` (218), `docs/SECURITY_AUDIT.md` — known gaps are written down, not hidden.

## 3. Can it run AUTONOMOUSLY without going off the rails? — Verified, with one design caveat

The 9-stage pipeline (`src-tauri/src/intel/pipeline.rs`, contract v1.7 §4.20) is built so autonomy is *bounded by measurable gates, not by trust*:

1. **Live gate computation** — each stage's gate score (0–100) is computed live from the same measurement layers the agent reads (word counts, retention scans, consistency checks) — `pipeline.rs:32-33,337`.
2. **Weak content cannot advance** — `intel_stage_pass` *refuses* when gate criteria are not met ("score {score} < 60"); a stage is PASSED only when measurable criteria are met **AND** approval is given — `pipeline.rs:7-8,434-438`.
3. **The agent cannot approve itself** — `GATED` status explicitly means "criteria met, awaiting human approval" (`pipeline.rs:346-349`); approval is a separate editorial command, and the v1.8 dashboard surfaces a **needs-your-decision gate queue** so nothing slips through silently.
4. **Every decision is on the record** — approvals write `stage, decided_by, decided_at, evidence_json, rationale` into `pipeline_stages` and `intel_decisions` (persistent editorial memory) — `pipeline.rs:473-476,492-494`; `intel/mod.rs:334-355`. That is a replayable audit trail of *who* decided *what* and *why*.
5. **Run history + decision ledger** in the Activity Center give post-hoc forensics of every run.

**Caveat (by design):** "autonomous" here means the agent can execute all 89 frozen commands and drive all 9 stages end-to-end, but it can never pass a quality gate, spend without bounds, touch paths outside the bundle jail, or widen its own contract. That is precisely the rail the question asks about — the cost is that a *fully* hands-off run is impossible: gates require a human by construction.

## 4. Gaps between "production-ready harness" and "hardened autonomous platform"

| # | Gap | Severity | Where |
|---|---|---|---|
| 1 | `cargo audit` / `cargo deny` (CVE advisory DB) not in CI — flagged as release-machine task | Medium | `docs/SECURITY_AUDIT.md` §5 |
| 2 | Full 12-hour continuous-generation soak not in CI (compressed-scale equivalent is) | Medium | `docs/SECURITY_AUDIT.md` §6 |
| 3 | No aggregate cost/token budget meter across a whole book run (per-call clamps exist) | Medium | `src-tauri/src/ipc/studio.rs:453` |
| 4 | CI workflow lives at repo root (`/.github/workflows/ci.yml`), not inside `download/AUTHR_OS` — when pushing the app to the standalone GitHub repo, the workflow must be carried along or CI won't run there | High (ops, for the pending push task) | `/.github/workflows/ci.yml` |
| 5 | Release-machine items (keychain integration test on real OS keyring, `os-keychain` feature build) deferred | Low | `docs/SECURITY_AUDIT.md` §1 |

## 5. Recommendation

Ship-with-confidence posture for the desktop single-author product **with gates ON** (they are ON by construction and cannot be bypassed through the frozen contract). Before calling it a hardened autonomous-agent platform: wire `cargo audit` into CI, add an aggregate budget meter per book run, and carry `ci.yml` into the standalone repository during the pending push.

*Assessment file note: this document sits at `download/` root, outside the app tree, and is untracked by git — commit it or add it to `.gitignore` as preferred.*
