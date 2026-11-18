# DashboardWorkspace — UI/UX Analysis & Improvements

**Inputs:** `upload/DashboardWorkspace.jsx` (504 lines) + `DashboardWorkspace.css` (295 lines)
**Output:** improved drop-in replacements in this folder (same props API, same class names — swap-in ready), verified rendered at 1440×900 and 375×812 with zero page errors and zero horizontal overflow (`scrollWidth == innerWidth` at both sizes).

## Verdict on the original

A well-designed shell with real strengths — design-token system, three themes, responsive breakpoints at 1200/980/700, `prefers-reduced-motion` support, focus-visible outlines, and solid `aria-label` coverage. The improvements below fix two systemic problems (a crushed type scale, and eight WCAG contrast failures) plus a set of broken-promise interactions (⌘K that does nothing, a mobile search icon that can't expand, a hardcoded date, dead notification badges).

## Findings and fixes

### Critical — readability & WCAG

| # | Finding | Fix |
|---|---|---|
| C1 | **Type scale crushed to 8–10px** (nav 12px, buttons 10px, footers 8px, base 13px) — below any comfortable reading size, especially in a desktop authoring tool | New scale: base 14px, nav 13px/44px rows, buttons 12.5px/38px, panel h2 19px, stat values 29px, micro-labels ≥10px, footers 10.5px; spacing adjusted to match |
| C2 | **8 contrast failures** (verified with a WCAG ratio script): parchment muted 3.83:1, amber-on-soft 2.75:1, sage 3.26:1, blue 3.42:1; daylight muted 4.07:1, amber 3.31:1, sage 3.65:1, blue 3.53:1 — all used for small text | Recomputed tokens that pass ≥4.5:1 (parchment muted `#6e6a5d`, amber-text `#8a6230`, sage-text `#4e6b54`, blue-text `#4a6b83`; daylight `#5d6d78`/`#7c5a2c`/`#48674f`/`#456a84`); ink theme already passed. Introduced `--*-text` tokens so fills keep their hue while text-on-soft uses the darker tone |
| C3 | Status pills, Review button, mode-card copy at 8–9.5px | Raised to 10.5–12.5px with the same visual language |

### High — broken promises & interaction logic

| # | Finding | Fix |
|---|---|---|
| H1 | **⌘K hint with no handler** | Global `Cmd/Ctrl+K` focuses search (event listener with cleanup); Escape clears the query, then blurs/collapses |
| H2 | **Mobile search is a dead 36px icon** — input hidden, no expand mechanism | `.is-open` state: tapping the searchbox expands it to `min(200px, 46vw)` with visible input; Escape collapses |
| H3 | **Hardcoded "SATURDAY, NOVEMBER 14, 2026"** on a live dashboard | Real date via `Intl.DateTimeFormat` + time-of-day greeting (morning/afternoon/evening) |
| H4 | **Notification bell + nav badge always show stale data** (hardcoded `count: 2`) | Badge and bell dot derive from `approvalList.length`; bell dot hidden at zero; aria-label announces the count |
| H5 | **Theme switch hidden entirely on ≤700px** — mobile users lose all theming | Kept visible (compact 22px swatches) |
| H6 | **Toast never auto-dismisses** | 6s auto-dismiss with timer cleanup on unmount; slide-in animation (reduced-motion safe) |

### Medium — accessibility semantics

| # | Finding | Fix |
|---|---|---|
| M1 | **Autonomy mode selector is a de-facto radio group with zero semantics** (plain buttons, no state exposed) | `role="radiogroup"` + `role="radio"` + `aria-checked`; arrow-key roving (←/→/↑/↓) selects and moves focus |
| M2 | **Modal lacks Escape handling and focus management** | Escape closes; focus moves to the close button on open and returns to the opener on close |
| M3 | Theme switch exposes no state | `role="group"` + `aria-pressed` per swatch |
| M4 | Progress bars unlabeled for AT | `aria-label` prop threaded through ("Manuscript progress", "68%") |
| M5 | Sidebar text labels disappear at 980px with no recovery | `title` tooltips on every nav item; `aria-current="page"` on the active item |
| M6 | Empty search state dead-ends | "Clear search" action button in the empty state when a query is active |
| M7 | Stat values render "—" for a real zero in live mode | Zero is data: `0` renders as `0` |

### Low — coherence

- Breadcrumb now follows the active nav item (was frozen at "Command Center").
- Stat icon / brand / footer accent colors switched to the contrast-safe `-text`/`-strong` tones per theme instead of one hardcoded hue.
- Preview banner given `role="note"`; searchbox gets a `:focus-within` border; project/activity rows get rounded hover surfaces; `--recommended` badge and status pills aligned to the new scale.

## Verification evidence

- `esbuild` bundle of the improved JSX: clean (React 19 from the app tree's node_modules).
- Headless render at 1440×900: sidebar + 2-column grid correct; derived badge (3), real date/greeting visible; desktop capture reviewed.
- Headless render at 375×812: single column, drawer nav, visible theme swatches, no clipped text; capture reviewed.
- Overflow probe: `scrollWidth == innerWidth` at 1440 and 375 — no horizontal scroll.
- Page errors: none after load (React 19, strict JSX).
- Contrast: every text-on-soft pairing in all three themes now ≥4.5:1 per the audit script.

## Files

- `DashboardWorkspace.jsx` — improved component (same props contract; new internals: refs, key handlers, derived values).
- `DashboardWorkspace.css` — improved stylesheet (same class names, same breakpoints + a new 480px tier).
