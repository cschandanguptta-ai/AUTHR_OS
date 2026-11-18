# AUTHR_OS — Principal Audit, Pass 2: Durability · Concurrency · Frontend Error Surface

**Date:** 2026-11-18 · **Baseline:** `5eac2ac` (pass-1 fixes `1bc09f1` already in history) · **Fix commit:** `8455ed4`
**Scope:** the dimensions pass 1 (panics, injection, archive abuse, network bounding) did not fully cover — data durability, concurrency, and the frontend IPC error surface. Same rules: no harness/test/gate weakening; fixes are fail-closed strengthenings only.

## Verdict

One real defect found and fixed; durability, concurrency and lease-corruption handling all pass. With pass 1 + pass 2 fixes in, the application now answers all four harness questions with code-backed evidence: **safe** (sandbox, allowlist, budgeted archive import, bounded network), **reliable** (WAL durability, typed errors end-to-end, 397 tests green), **autonomous-with-rails** (live gates that refuse weak content, human-only approval, decision ledger), **off-the-rails-proof** (frozen 89-command contract, fail-closed everywhere).

## Finding fixed

### F-1 · Untyped rejections can leak past the IPC bridge choke point (Medium)
`src/ipc/bridge.ts` is the single funnel for every frontend→backend call (good architecture). Two gaps in its error normalization:
1. **Desktop transport:** the Tauri command `authr_command` returns `Result<Value, Value>` — its `Err` arm (every contract error: `CRAFT_ERROR`, `ZIP_SLIP_VIOLATION`, …) surfaces as a *promise rejection* carrying the serialized envelope, not as a resolved `{ok:false}` envelope. The old code only handled the resolved-envelope shape, so most real backend errors propagated as untyped rejection payloads (UI layers reading `.code` got `undefined`).
2. **Dev transport:** the success-path `res.json()` was unguarded — a malformed body rejected with a raw `SyntaxError` instead of a typed `IpcError`.
**Fix (commit `8455ed4`):** both paths normalize through `toIpcError` at the choke point — envelope-shaped rejections keep their typed `code`/`category`; everything else becomes `IPC_TRANSPORT_ERROR`. Type-checked by the build gate; no valid-flow behavior change.

## Probed and cleared (no defect)

| Surface | Result |
|---|---|
| SQLite durability (`storage/db.rs:148-152`) | `journal_mode=WAL` + `synchronous=NORMAL` (standard safe desktop combo), `foreign_keys=ON`, `busy_timeout=5000` |
| WAL lifecycle | `wal_checkpoint(TRUNCATE)` on export/close and cloud-sync guard — WAL ends 0 bytes (`db.rs:194`) |
| Concurrency model | one fresh connection per dispatch (`ipc/mod.rs:31`), WAL + busy-timeout for cross-process contention; dispatcher runs on a blocking worker thread per call |
| Core bundle writes | atomic tmp+rename throughout (manifest, audio cache, WAV, export staging) |
| Lease/lock corruption (`bundle/lock.rs`) | corrupt lock file classifies as `Stale` → recoverable; fresh foreign lease refuses recovery — fail-safe both ways |
| Store-level error handling | typed `IpcError` with `code`/`category` now guaranteed at the choke point; stores catch/display (e.g., manuscriptStore ×14, projectStore ×22 handlers) |

## Documented, intentionally not fixed (low ROI / by design)

- **Publish artifacts use direct `fs::write`** (`epub.rs:57`, `docx.rs:26`, `captions.rs:68`, `m4b.rs:77/99`): a crash mid-publish leaves a truncated artifact — but publish commands are idempotent re-runnable operations and the artifacts are regenerable; the security-relevant chain (bundle manifest, DB, signed release manifest) already writes atomically. Revisit if a publish becomes part of a long unattended run.
- **Standing from pass 1:** `test_results.json` is a stale v1.6-era snapshot (refresh at next release milestone); `cargo audit`/12-h soak are release-machine tasks; the standalone-repo push must carry `/.github/workflows/ci.yml`.

## Re-verification matrix (post-fix, commit `8455ed4`)

| Gate | Result |
|---|---|
| `npm run build` (tsc + vite) | ✓ exit 0 |
| `cargo clippy --all-targets -- -D warnings` | ✓ 0 warnings |
| `cargo test` | ✓ 153/153 |
| `pytest tests -q` | ✓ 244/244 |
| §14 forensics | ✓ 0 / 0 / harness diff 22 (documented legal evolution) |
| `slim_workspace.sh` | ✓ `node_modules files=0, target files=1` |
| Tree | clean after commit `8455ed4` |
