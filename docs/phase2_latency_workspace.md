# Phase 2 — Latency, Workerization, and Workspace Record

Status: **shipped** (this commit). Scope: the latency audit, the editor
 code-split, and the workspace/redundancy pass. No new IPC command, no
contract change, no backend file touched.

## Audit findings (what drove each change)

1. **The eager index chunk carried the editor.** `Cockpit.tsx` imported
   `LexicalCanvas` statically; vite therefore packed the lexical framework
   into the one chunk that must load before anything paints — 596.6 kB raw
   / 177.9 kB gzip, the source of the ">500 kB" build warning. Everything
   else was already split correctly: all seven studios are lazy chunks and
   the word-count hot path already runs off-thread
   (`src/workers/textStats.worker.ts`, one shared instance via
   `useChapterStats` — verified, not rebuilt).
2. **Legacy tree tracked in git.** `frontend/` was the previous-generation
   console workspace (React 18-era, own package.json/vite/vitest, flat
   `api.ts`/`transport.ts`/`mock.ts`), diverged from the current `src/`
   line and referenced by nothing that ships or tests. Docs still pointed
   at it, including citations of test tiers that do not exist
   (`tier5_desktop_shell`, `tier6_cockpit`).
3. **Bytecode in git.** 61 `tests/**/__pycache__/*.pyc` files were tracked
   and `.gitignore` had no bytecode entry, so every pytest run dirtied the
   working tree.

## Changes

- `src/components/layout/Cockpit.tsx` — `LexicalCanvas` behind a lazy
  boundary with a styled `CanvasFallback`; binder/inspector/header paint
  first, the editor streams in. Measured: index 596.6 → 431.9 kB raw
  (−27.6 %) and 177.9 → 126.7 kB gzip (−28.8 %); editor chunk
  `LexicalCanvas-*.js` 164.1 kB raw / 53.7 kB gzip, fetched on first
  cockpit render (local file in the packaged desktop build).
- `frontend/` — deleted (51 files, 377 kB; recoverable at `c8cbcf3`).
- `tests/**/__pycache__` — untracked (61 files); `.gitignore` gains
  `__pycache__/` and `*.pyc`.
- `docs/DESKTOP_SHELL.md` — diagram and parity/demo blocks rewritten to
  the current truth (`src/` React 19, `src/ipc/bridge.ts`, dev bridge
  spawns the real release binary over `POST /api/ipc`, 4-tier pytest
  suite). Deeper staleness (command counts, diagram `×41`) recorded as
  tech-debt T-20, not silently rewritten.
- `docs/COCKPIT.md` — Testing and Browser-demo sections regenerated:
  pytest contract/E2E suite (4 tiers, 249 tests) + CI Gate A; the legacy
  vitest suite's removal and its coverage note (tech-debt T-19).
- `docs/tech-debt.md` — T-17 (eager editor, resolved), T-18 (tracked
  bytecode, resolved), T-19 (legacy tree, resolved), T-20 (DESKTOP_SHELL
  depth pass, open).

## Gates

- `npm run build` (tsc --noEmit && vite build): clean; chunk table above
  from this commit's own build.
- `python3 -m pytest tests/ -q`: **249 passed** against the committed
  release binary (the phase changes touch no backend code; T-13 tracks
  binary staleness, CI rebuilds before runs).

## Deliberately out of scope

- T-10 / T-12 / T-13 (platform liveness, export history, prebuilt binary)
  are Rust-side or need a human call (open-questions Q-5) — unchanged.
- A frontend unit-test tier and the DESKTOP_SHELL depth pass (T-20) are
  the documented next seams.
