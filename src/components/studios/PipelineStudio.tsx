// PipelineStudio — v1.7 studio: the nine-stage authoring pipeline with
// quality-control gates, editorial intelligence (market → concept → draft →
// edit → continuity → scorecard) and the human approval checkpoints.
// Every score shown comes from the offline measurement layers in
// src-tauri/src/intel/*; nothing here claims unmeasurable outcomes.
//
// Design note: the rail is set like a manuscript running order — serif
// folio numerals, proof marks for gate state, marginal score numerals.
// The current stage carries the accent tick and its own action row; the
// scorecard and findings stay quiet underneath. One staggered reveal on
// mount (reduced-motion safe via the shared .anim-pop guard).

import { useEffect, useRef, useState } from 'react';
import {
  RefreshCw,
  Workflow,
} from 'lucide-react';
import { StudioShell } from '../shared/StudioShell';
import { EmptyState } from '../shared/EmptyState';
import { useBookContextStore, resolveActiveBook } from '../../stores/bookContextStore';
import { useManuscriptStore } from '../../stores/manuscriptStore';
import {
  intelConceptGenerate,
  intelConceptSelect,
  intelContinuityAudit,
  intelDraftGenerate,
  intelEditAnalyze,
  intelEngagementScan,
  intelMarketAnalyze,
  intelScorecard,
  type IntelConceptVariant,
  type IntelKpi,
} from '../../ipc/api';
import { useIntelPipeline } from '../../hooks/useIntelPipeline';
import { ProofMark, humanizeReason } from '../shared/ProofMarks';
import { btnPrimary, inputClass } from '../layout/Modal';
import { cn } from '../../lib/utils';
import { toast, toastError } from '../../stores/uiStore';

/** Proof marks for gate state — the marks a proof reader leaves in a margin:
 *  ✓ signed off, ● awaiting signature, — not yet reached. Lives in
 *  shared/ProofMarks.tsx since Phase 1 so the header strip and banner reuse
 *  the exact same vocabulary without importing this lazy chunk. */

function KpiRow({ name, kpi }: { name: string; kpi: IntelKpi }) {
  const pct = Math.round(kpi.score);
  return (
    <div className="grid gap-1 py-1.5" data-testid={`kpi-${name}`}>
      <div className="flex items-baseline justify-between gap-2">
        <span className="text-xs text-ink">{name.replace(/_/g, ' ')}</span>
        <span className={cn('font-literary text-base leading-none', kpi.weak ? 'text-warn' : 'text-ink')}>
          {pct}
        </span>
      </div>
      <div className="h-px bg-line relative">
        <div
          className={cn('absolute left-0 -top-[2px] h-[5px] rounded-full', kpi.weak ? 'bg-warn' : 'bg-ok')}
          style={{ width: `${Math.max(2, Math.min(100, pct))}%` }}
        />
      </div>
      {kpi.weak && kpi.recommendation ? (
        <p className="text-2xs text-mut leading-relaxed">{kpi.recommendation}</p>
      ) : null}
    </div>
  );
}

interface ContinuityFinding {
  check: string;
  severity: string;
  message: string;
  fix: string;
}

function FindingRow({ finding }: { finding: ContinuityFinding }) {
  return (
    <li className="grid gap-0.5 py-2">
      <span
        className={cn(
          'text-2xs font-medium',
          finding.severity === 'REVISE' ? 'text-bad' : 'text-mut',
        )}
      >
        {finding.severity === 'REVISE' ? 'Revise' : 'Note'} — {finding.check.replace(/_/g, ' ')}
      </span>
      <span className="text-xs text-ink leading-relaxed">{finding.message}</span>
      <span className="text-2xs text-mut leading-relaxed">Fix: {finding.fix}</span>
    </li>
  );
}

/** Gate reasons come from the core in command-speak ("run intel_market_analyze").
 *  Mapping lives in shared/ProofMarks.tsx since Phase 1 (reused by the
 *  ModeBanner for blocked stages). */

/** Stage ids whose action row is rendered inline under the stage itself. */
const ACTION_STAGES = new Set([
  'market_research',
  'concept',
  'drafting',
  'editing',
  'engagement',
  'worldbuilding',
  'quality',
]);

export function PipelineStudio() {
  const activeBookId = useBookContextStore((s) => s.activeBookId);
  const books = useManuscriptStore((s) => s.books);
  const activeBook = resolveActiveBook(books, activeBookId);
  const bookId = activeBook?.id ?? null;

  const [busy, setBusy] = useState(false);
  // Phase 1 (P1.2): one shared subscription — the header PipelineStrip and
  // the ModeBanner read this same store, so there is no double-fetch and no
  // private copy of the status here. Approvals go through the guarded
  // approveStage, so a banner click and a studio click cannot double-apply.
  const {
    data: pipeline,
    error: pipelineError,
    refresh,
    focusStage,
    setFocusStage,
    approvingStage,
    approveStage,
  } = useIntelPipeline();
  const railRef = useRef<HTMLDivElement | null>(null);
  const [scorecard, setScorecard] = useState<{
    composite_score: number;
    kpis: Record<string, IntelKpi>;
    weak_areas: string[];
  } | null>(null);
  const [concepts, setConcepts] = useState<IntelConceptVariant[] | null>(null);
  const [draftChapter, setDraftChapter] = useState('1');
  const [audit, setAudit] = useState<{
    counts: { revise: number; warn: number };
    continuity_score: number;
    verdict: string;
    findings: ContinuityFinding[];
  } | null>(null);
  const [editReport, setEditReport] = useState<{
    chapters_analyzed: number;
    avg_editorial_score: number;
    results: Array<{ chapter_number: number; editorial_score: number; words: number }>;
  } | null>(null);

  // (pipeline status itself comes from the shared useIntelPipeline store)
  // Phase 1: consume a focus request from the PipelineStrip — route here,
  // then scroll the focused stage into view and mark it briefly.
  useEffect(() => {
    if (!focusStage) return;
    const el = railRef.current?.querySelector(`[data-testid="stage-${CSS.escape(focusStage)}"]`);
    setFocusStage(null);
    if (!el) return;
    el.scrollIntoView({ block: 'center', behavior: 'smooth' });
    el.classList.add('ring-1', 'ring-accent/60', 'rounded-lg');
    const t = window.setTimeout(
      () => el.classList.remove('ring-1', 'ring-accent/60', 'rounded-lg'),
      2400,
    );
    return () => window.clearTimeout(t);
  }, [focusStage, pipeline, setFocusStage]);

  if (!bookId) {
    return (
      <StudioShell icon={Workflow} title="Pipeline Studio" subtitle="From concept to publication, one gate at a time">
        <EmptyState
          icon={Workflow}
          title="No book selected"
          hint="Open a book in the Cockpit to run the production pipeline."
        />
      </StudioShell>
    );
  }

  const run = async (fn: () => Promise<void>) => {
    setBusy(true);
    try {
      await fn();
    } finally {
      setBusy(false);
    }
  };

  /** Actions for the current stage, rendered inside its own row. */
  const stageActions = (stage: string) => {
    switch (stage) {
      case 'market_research':
        return (
          <button
            type="button"
            className={cn(btnPrimary, 'text-xs w-fit')}
            disabled={busy}
            onClick={() =>
              run(async () => {
                try {
                  const r = await intelMarketAnalyze({ book_id: bookId });
                  toast('info', `Market analyzed — ${r.genre_label}, audience ${r.audience.core}`);
                  await refresh();
                } catch (e) {
                  toastError('market', e);
                }
              })
            }
          >
            Analyze market
          </button>
        );
      case 'concept':
        return (
          <div className="grid gap-3 pt-1">
            <button
              type="button"
              className={cn(btnPrimary, 'text-xs w-fit')}
              disabled={busy}
              onClick={() =>
                run(async () => {
                  try {
                    const r = await intelConceptGenerate({ book_id: bookId, count: 4 });
                    setConcepts(r.concepts);
                    toast('info', `${r.generated} concept variants generated`);
                  } catch (e) {
                    toastError('concept', e);
                  }
                })
              }
            >
              Generate concepts
            </button>
            {concepts ? (
              <ul className="divide-y divide-line">
                {concepts.map((c) => (
                  <li key={c.variant} className="grid grid-cols-[1fr_auto] gap-x-4 gap-y-1 py-2.5">
                    <div className="grid gap-1">
                      <span className="font-literary text-sm text-ink">{c.archetype_label}</span>
                      <p className="text-2xs text-mut leading-relaxed">{c.structural_premise}</p>
                    </div>
                    <div className="grid justify-items-end gap-1.5">
                      <span
                        className="font-literary text-base leading-none text-mut"
                        title="Originality against the stored concept corpus"
                      >
                        {c.scores.originality_pct}
                      </span>
                      <button
                        type="button"
                        className={cn(btnPrimary, 'text-2xs px-2 py-1')}
                        disabled={busy}
                        onClick={() =>
                          run(async () => {
                            try {
                              // Generated rows persist in variant order.
                              await intelConceptSelect({
                                book_id: bookId,
                                concept_id: concepts.indexOf(c) + 1,
                              });
                              toast('info', 'Concept selected');
                              await refresh();
                            } catch (e) {
                              toastError('select', e);
                            }
                          })
                        }
                      >
                        Select
                      </button>
                    </div>
                  </li>
                ))}
              </ul>
            ) : null}
          </div>
        );
      case 'drafting':
        return (
          <div className="grid gap-2 pt-1">
            <div className="flex items-end gap-2">
              <label className="grid gap-1 w-20">
                <span className="text-2xs text-mut">Chapter</span>
                <input
                  className={cn(inputClass, 'text-xs')}
                  value={draftChapter}
                  onChange={(e) => setDraftChapter(e.target.value)}
                  inputMode="numeric"
                />
              </label>
              <button
                type="button"
                className={cn(btnPrimary, 'text-xs')}
                disabled={busy}
                onClick={() =>
                  run(async () => {
                    try {
                      const r = await intelDraftGenerate({
                        book_id: bookId,
                        chapter_number: Number(draftChapter) || 1,
                      });
                      toast('info', `Drafted chapter ${r.chapter_number} — ${r.segments_appended} segments via ${r.backend}`);
                      await refresh();
                    } catch (e) {
                      toastError('draft', e);
                    }
                  })
                }
              >
                Draft chapter
              </button>
            </div>
            <p className="text-2xs text-mut leading-relaxed">
              Each draft fuses the persona voice, selected concept, arc beat, lore and open threads.
            </p>
          </div>
        );
      case 'editing':
        return (
          <div className="grid gap-2 pt-1">
            <button
              type="button"
              className={cn(btnPrimary, 'text-xs w-fit')}
              disabled={busy}
              onClick={() =>
                run(async () => {
                  try {
                    const r = await intelEditAnalyze({ book_id: bookId });
                    setEditReport({
                      chapters_analyzed: r.chapters_analyzed,
                      avg_editorial_score: r.avg_editorial_score,
                      results: r.results.map((x) => ({
                        chapter_number: x.chapter_number,
                        editorial_score: x.editorial_score,
                        words: x.words,
                      })),
                    });
                    toast('info', `Manuscript analyzed — average ${r.avg_editorial_score} over ${r.chapters_analyzed} chapters`);
                    await refresh();
                  } catch (e) {
                    toastError('edit', e);
                  }
                })
              }
            >
              Analyze manuscript
            </button>
            {editReport && editReport.results.length > 0 ? (
              <div className="text-2xs text-mut grid gap-1">
                {editReport.results.slice(0, 8).map((c) => (
                  <div key={c.chapter_number} className="grid grid-cols-[3rem_1fr_auto] gap-x-3">
                    <span>ch. {c.chapter_number}</span>
                    <span>{c.words} words</span>
                    <span className={c.editorial_score < 60 ? 'text-warn' : 'text-ok'}>{c.editorial_score}</span>
                  </div>
                ))}
              </div>
            ) : null}
          </div>
        );
      case 'engagement':
        return (
          <div className="flex items-end gap-2 pt-1">
            <label className="grid gap-1 w-20">
              <span className="text-2xs text-mut">Chapter</span>
              <input
                className={cn(inputClass, 'text-xs')}
                value={draftChapter}
                onChange={(e) => setDraftChapter(e.target.value)}
                inputMode="numeric"
              />
            </label>
            <button
              type="button"
              className={cn(btnPrimary, 'text-xs')}
              disabled={busy}
              onClick={() =>
                run(async () => {
                  try {
                    const r = await intelEngagementScan({
                      book_id: bookId,
                      chapter_number: Number(draftChapter) || 1,
                    });
                    const v = r.verdicts;
                    toast(
                      'info',
                      `Chapter ${r.chapter_number}: hook ${v.opening_hook ? 'holds' : 'weak'}, affect ${v.emotional_investment ? 'present' : 'thin'}, curiosity ${v.curiosity_rate ? 'live' : 'flat'}, pull ${v.chapter_end_pull ? 'strong' : 'soft'}`,
                    );
                    await refresh();
                  } catch (e) {
                    toastError('engagement', e);
                  }
                })
              }
            >
              Scan chapter engagement
            </button>
          </div>
        );
      case 'worldbuilding':
      case 'quality':
        return (
          <button
            type="button"
            className={cn(btnPrimary, 'text-xs w-fit')}
            disabled={busy}
            onClick={() =>
              run(async () => {
                try {
                  const r = await intelContinuityAudit({ book_id: bookId });
                  setAudit({
                    counts: r.counts,
                    continuity_score: r.continuity_score,
                    verdict: r.verdict,
                    findings: r.findings,
                  });
                  toast('info', `Continuity ${r.verdict} — ${r.counts.revise} to revise, ${r.counts.warn} warnings`);
                  await refresh();
                } catch (e) {
                  toastError('continuity', e);
                }
              })
            }
          >
            Run continuity audit
          </button>
        );
      default:
        return null;
    }
  }

  /** Guidance for stages whose work happens in another studio. */
  function stageGuidance(stage: string): string {
    if (stage === 'architecture') {
      return 'Scaffold chapters onto a plot arc in the Craft studio, then return here.';
    }
    return 'Export and package the storefront files in the Publish studio, then clear the gate.';
  }

  return (
    <StudioShell
      icon={Workflow}
      title="Pipeline Studio"
      subtitle="From concept to publication, one gate at a time"
      actions={
        <button
          type="button"
          className={cn(btnPrimary, 'text-xs')}
          disabled={busy}
          onClick={() =>
            run(async () => {
              await refresh();
              toast('info', 'Pipeline refreshed');
            })
          }
        >
          <RefreshCw className="w-3.5 h-3.5" />
          Refresh
        </button>
      }
    >
      <div className="mx-auto w-full max-w-3xl grid gap-12 px-6 py-8">
        {/* The running order — one typographic spine, no boxes. */}
        <section aria-label="Production stages" ref={railRef}>
          <h2 className="font-literary text-base text-ink">
            Production stages
            {pipeline ? (
              <span className="text-sm text-mut">
                {' '}— {pipeline.summary.passed} of {pipeline.summary.total_stages} passed
              </span>
            ) : null}
          </h2>
          <ol className="mt-4">
            {pipeline?.stages.map((s, i) => {
              const isCurrent = s.stage === pipeline.summary.current_stage;
              const inlineActions = isCurrent && ACTION_STAGES.has(s.stage);
              return (
                <li
                  key={s.stage}
                  data-testid={`stage-${s.stage}`}
                  className={cn(
                    'anim-pop relative grid grid-cols-[2.25rem_1.5rem_1fr_auto] items-baseline gap-x-2 py-2.5',
                    i > 0 && 'border-t border-line/60',
                  )}
                  style={{ animationDelay: `${Math.min(i * 24, 200)}ms` }}
                >
                  {/* current-stage tick on the row's left edge */}
                  {isCurrent ? (
                    <span
                      aria-hidden="true"
                      className="absolute -left-6 top-1/2 h-5 w-[3px] -translate-y-1/2 rounded-full bg-accent"
                    />
                  ) : null}
                  <span
                    aria-hidden="true"
                    className={cn('font-literary text-lg leading-none text-right', isCurrent ? 'text-ink' : 'text-mut')}
                  >
                    {s.index}
                  </span>
                  <ProofMark status={s.status} />
                  <div className="min-w-0 grid gap-1">
                    <span className={cn('font-literary text-sm', isCurrent ? 'text-ink' : 'text-mut')}>
                      {s.label}
                    </span>
                    <p className="text-2xs text-mut leading-relaxed">
                      {s.reasons_block[0] ? humanizeReason(s.reasons_block[0]) : s.reasons_ok[0] ? humanizeReason(s.reasons_ok[0]) : 'Not measured yet.'}
                      {s.status === 'PASSED' && s.approval ? (
                        <span> — approved by {s.approval.by}</span>
                      ) : null}
                    </p>
                    {inlineActions ? <div className="pt-1.5">{stageActions(s.stage)}</div> : null}

                    {s.status === 'GATED' ? (
                      <div className="pt-1.5">
                        <button
                          type="button"
                          className={cn(btnPrimary, 'text-2xs px-2.5 py-1')}
                          disabled={busy || approvingStage !== null}
                          data-testid={`approve-${s.stage}`}
                          onClick={() =>
                            run(async () => {
                              // Shared guarded mutation — identical payload to
                              // the ModeBanner; a gate cannot be signed twice.
                              await approveStage(s.stage);
                            })
                          }
                        >
                          {approvingStage === s.stage ? 'Signing…' : 'Approve stage'}
                        </button>
                      </div>
                    ) : null}
                    {isCurrent && !inlineActions ? (
                      <p className="text-2xs text-mut leading-relaxed pt-1">{stageGuidance(s.stage)}</p>
                    ) : null}
                  </div>
                  <span
                    className={cn(
                      'font-literary text-lg leading-none',
                      (s.status === 'PASSED' || s.status === 'GATED') ? 'text-ink' : 'text-mut',
                    )}
                    title="Gate score, 0 to 100"
                  >
                    {s.gate_score}
                  </span>
                </li>
              );
            })}
          </ol>
          {pipelineError ? (
            <p className="mt-3 text-2xs text-warn leading-relaxed" data-testid="pipeline-status-error">
              Status refresh failed — {pipelineError.code}. Showing the last good reading; the gates
              never fake a pass. Retry with the Refresh button.
            </p>
          ) : null}
          {pipeline ? (
            <p className="mt-3 text-2xs text-mut leading-relaxed">{pipeline.summary.next_action}</p>
          ) : (
            <p className="mt-3 text-2xs text-mut">{pipelineError ? 'Pipeline status unavailable.' : 'Reading the gates…'}</p>
          )}
        </section>

        {/* Continuity findings — only after an audit has run. */}
        {audit ? (
          <section aria-label="Continuity findings">
            <h2 className="font-literary text-base text-ink">
              Continuity — {audit.verdict.replace(/_/g, ' ')}
              <span className="text-sm text-mut">, score {audit.continuity_score}</span>
            </h2>
            {audit.findings.length === 0 ? (
              <p className="mt-3 text-2xs text-mut leading-relaxed">
                Nothing found. The manuscript agrees with itself.
              </p>
            ) : (
              <ul className="mt-2 divide-y divide-line/60">
                {audit.findings.slice(0, 6).map((f, idx) => (
                  <FindingRow key={idx} finding={f} />
                ))}
              </ul>
            )}
          </section>
        ) : null}

        {/* Scorecard — the colophon: eight measurements, one number. */}
        <section aria-label="Optimization scorecard">
          <div className="flex items-baseline justify-between gap-4">
            <h2 className="font-literary text-base text-ink">Optimization scorecard</h2>
            <button
              type="button"
              className={cn(btnPrimary, 'text-2xs px-2.5 py-1')}
              disabled={busy}
              onClick={() =>
                run(async () => {
                  try {
                    const r = await intelScorecard({ book_id: bookId });
                    setScorecard({
                      composite_score: r.composite_score,
                      kpis: r.kpis,
                      weak_areas: r.weak_areas,
                    });
                    toast('info', `Scorecard computed — composite ${r.composite_score}`);
                  } catch (e) {
                    toastError('scorecard', e);
                  }
                })
              }
            >
              Compute
            </button>
          </div>
          {scorecard ? (
            <>
              <p className="mt-3 flex items-baseline gap-2">
                <span className="font-literary text-4xl leading-none text-ink">{scorecard.composite_score}</span>
                <span className="text-xs text-mut">of 100 across eight measurements</span>
              </p>
              <div className="mt-4 grid sm:grid-cols-2 gap-x-10">
                {Object.entries(scorecard.kpis).map(([name, k]) => (
                  <KpiRow key={name} name={name} kpi={k} />
                ))}
              </div>
              {scorecard.weak_areas.length > 0 ? (
                <p className="mt-4 text-2xs text-mut leading-relaxed">
                  Weakest today: {scorecard.weak_areas.join(', ')}. Each weak row above carries its fix.
                </p>
              ) : (
                <p className="mt-4 text-2xs text-ok leading-relaxed">
                  All eight measurements clear their threshold.
                </p>
              )}
            </>
          ) : (
            <p className="mt-3 text-2xs text-mut leading-relaxed">
              Eight measurements — manuscript, coherence, originality, pacing, characters,
              engagement, editorial completeness, publication readiness — computed from the
              analysis layers above, never asserted.
            </p>
          )}
        </section>
      </div>
    </StudioShell>
  );
}
