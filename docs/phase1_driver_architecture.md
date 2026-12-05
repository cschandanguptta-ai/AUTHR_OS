# Phase 1 — Driver Architecture Implementation Record

Status: **shipped** (this commit). Scope: the four adopted Phase-1 workstreams from the
Phase 1 Implementation Plan, wired against the frozen v1.8 contract. No new command was
added and no contract version changed — every consumer below calls existing commands only.

## What shipped

### P1.1 Driver setting and reversible header toggle
- `src/stores/settingsStore.ts`: new `driver: 'guided' | 'autonomous'` (+ `setDriver`),
  defaulting to `'guided'` so out-of-the-box behaviour is pull-never-push.
- Persistence mechanism note (plan §5.1 fallback path): the `provider_set` argument schema
  is strictly typed at this commit and rejects unknown keys, so the driver preference is
  persisted through the settings store's existing persistence (`authr_os.settings`),
  exactly as the plan's documented fallback allows. The choice survives an app restart;
  switching modes mutates no project data.
- `src/components/layout/DriverToggle.tsx`: segmented control in the cockpit top bar
  beside the studio switcher. Guided wears the teal token, Autonomous the blue one. Always
  enabled, no confirmation dialog — the toggle must feel reversible because it is.

### P1.2 Header pipeline strip
- `src/hooks/useIntelPipeline.ts`: the one pipeline-status subscription (module-level
  zustand store). The strip, the banner and the studio share a single subscription —
  no double-fetching, and no polling loop (refresh fires on book change and after
  explicit actions only).
- `src/components/layout/PipelineStrip.tsx`: nine stage dots with the existing ProofMark
  states, the current stage carrying the accent tick, plus word-count progress
  (chapters' `actual_word_count` vs the book's `target_word_count`, kept fresh by the
  existing text-statistics worker path in `manuscriptStore`).
- Clicking the strip routes to the Pipeline studio with the current stage focused
  (`focusStage` handoff; the studio scrolls to and briefly rings the stage). The strip
  never triggers stage runs itself.
- Code-splitting guard: `ProofMark` and `humanizeReason` moved to
  `src/components/shared/ProofMarks.tsx` so eager header components reuse them without
  importing the lazy PipelineStudio chunk (verified in the build manifest:
  `PipelineStudio-*.js` remains its own chunk).

### P1.3 Mode banner
- `src/components/layout/ModeBanner.tsx`, mounted directly under the top bar in `App.tsx`.
- Guided: the engine's `next_action` string verbatim (command-speak preserved) and a
  single "Open Pipeline" button that routes to the studio — nothing runs without an
  explicit human click.
- Autonomous: "assisted run-through — owner gates still apply" (v1.8 has no unattended
  background loop), a chip per `GATED` stage with an Approve button wired to
  `intel_stage_pass` through the shared guarded `approveStage` (same payload
  PipelineStudio sends), and blocked stages showing the gate reason through the studio's
  `humanizeReason` mapping.
- Fail-closed: on `AI_ENGINE_UNAVAILABLE` (or any status failure with no last-good
  reading) the banner renders the honest unavailable state with the canonical error copy
  and never renders success — the same never-fake pattern BinderAskPanel uses for
  retrieval. The studio shows the same honesty under the running order.
- Double-apply protection: approvals from the banner and the studio go through one
  `approvingStage` guard, so the same gate cannot be signed twice from two surfaces.

### P1.4 Chapter-length presets
- `src/components/studios/CraftStudio.tsx`: four preset pills (about 1,500 / 2,000 /
  3,000 / 5,000 words per chapter) plus a numeric override (validated 200–500,000),
  writing through `book_update` `target_word_count` only. Per-chapter defaults continue
  to come from the craft format catalog as before; no craft artifact is regenerated as a
  side effect (the handler's only call is `book_update`, then a book-list reload).

## Gates run
- `npm run build` (tsc --noEmit && vite build): clean, on a clean clone of
  `main` with the Phase-1 patch applied (baseline build also verified clean
  before applying).
- Python e2e tiers (`tests/`): **249 passed** (21.50 s) against the committed
  release binary via the `authr_bin` fixture. The frontend changes touch no
  backend code, so the binary fixture is a valid contract gate for this
  commit (backend staleness is tracked as T-13; CI rebuilds before runs).

## Deliberately out of scope (per plan §4)
Additive contract v1.9 fields and commands (plan rows 6, 18, 27), the beat rail (row 16)
and the deliverables hub (row 24) — separately gated work.
