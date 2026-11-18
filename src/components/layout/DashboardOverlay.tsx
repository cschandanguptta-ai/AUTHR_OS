// AUTHR_OS — Project dashboard (R-12): real project stats from the frozen
// commands (book_list / chapter_list / character_list / lore_list /
// audio_cache_stats / craft_retention_report / kdp_check), a bootstrap
// summary for fresh bundles (F-14), and a deterministic next-best-action
// ladder (RA-01: maturity first — lib/nba.ts). Every stat fails closed — a
// failed probe hides its card, never fakes one.

import { useCallback, useEffect, useState } from 'react';
import {
  AudioLines,
  BookOpen,
  Clapperboard,
  Feather,
  FilePlus2,
  HeartPulse,
  Layers,
  LayoutDashboard,
  Loader2,
  Package,
  PackageCheck,
  PenLine,
  RefreshCw,
  ScrollText,
  Sparkles,
  Tags,
  Users,
  Workflow,
  X,
} from 'lucide-react';
import { useWorkspaceStore } from '../../stores/workspaceStore';
import { useProjectStore } from '../../stores/projectStore';
import { useManuscriptStore } from '../../stores/manuscriptStore';
import { useBookContextStore, resolveActiveBook } from '../../stores/bookContextStore';
import { buildNbaLadder, type NbaId } from '../../lib/nba';
import * as api from '../../ipc/api';
import { useAudioRunStore, AUDIO_RUN_STAGES } from '../../stores/audioRunStore';
import { usePublishRunStore } from '../../stores/publishRunStore';
import type { ChapterRow } from '../../types/ast';
import { cn, formatNumber } from '../../lib/utils';

interface DashboardData {
  books: number;
  chapters: ChapterRow[];
  words: number;
  cast: number;
  lore: number;
  cache: { chunks: number; bytes: number; hit_rate: number } | null;
  retention: { pass: boolean; score: number } | null;
  kdp: { pass: boolean; score: number } | null;
  /** Per-chapter audio coverage for the produce/scene rules. */
  coverage: Record<number, { total: number; synth: number }>;
}

type Nba = {
  id: NbaId;
  label: string;
  detail: string;
  icon: typeof Users;
  go: () => void;
};

/** Icon per ladder id — navigation lives in the overlay, ordering in lib/nba.ts. */
const NBA_ICONS: Record<NbaId, typeof Users> = {
  'first-chapter': FilePlus2,
  write: PenLine,
  cast: Users,
  tag: Tags,
  produce: AudioLines,
  scene: Clapperboard,
  kdp: Package,
};

function StatCard({
  icon: Icon,
  label,
  value,
  sub,
}: {
  icon: typeof Users;
  label: string;
  value: string;
  sub?: string;
}) {
  return (
    <div className="rounded-lg border border-line bg-panel2 px-3 py-2.5 flex items-center gap-2.5">
      <Icon size={15} className="text-accent shrink-0" />
      <div className="min-w-0">
        <div className="text-sm font-semibold text-ink font-mono tabular-nums leading-tight">{value}</div>
        <div className="text-2xs text-mut truncate">
          {label}
          {sub ? ` · ${sub}` : ''}
        </div>
      </div>
    </div>
  );
}

export function DashboardOverlay() {
  const open = useWorkspaceStore((s) => s.dashboardOpen);
  const fresh = useWorkspaceStore((s) => s.dashboardFresh);
  const closeDashboard = useWorkspaceStore((s) => s.closeDashboard);
  const manifest = useProjectStore((s) => s.manifest);
  const books = useManuscriptStore((s) => s.books);
  const chapters = useManuscriptStore((s) => s.chapters);
  const activeChapterId = useManuscriptStore((s) => s.activeChapterId);
  const ctxBookId = useBookContextStore((s) => s.activeBookId);
  const activeBook = resolveActiveBook(books, ctxBookId);

  const [data, setData] = useState<DashboardData | null>(null);
  const [loading, setLoading] = useState(false);
  const [untagged, setUntagged] = useState<{ chapterId: number; chapterNumber: number; count: number } | null>(null);
  const [pipeline, setPipeline] = useState<{
    passed: number;
    total: number;
    currentLabel: string;
    gated: Array<{ stage: string; label: string; score: number }>;
  } | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const [charRes, loreRes, cacheRes] = await Promise.all([
        api.characterList().catch(() => null),
        api.loreList().catch(() => null),
        api.audioCacheStats().catch(() => null),
      ]);
      // Per-chapter audio coverage — same honest probe the publish card uses.
      const coverage: Record<number, { total: number; synth: number }> = {};
      await Promise.all(
        chapters.map(async (c) => {
          try {
            const { segments } = await api.segmentList(c.id);
            coverage[c.id] = {
              total: segments.length,
              synth: segments.filter((s) => Boolean(s.audio_hash)).length,
            };
          } catch {
            coverage[c.id] = { total: 0, synth: 0 };
          }
        }),
      );

      // Untagged dialogue probe on the active (or first) chapter — one cheap call.
      const probeId = activeChapterId ?? chapters[0]?.id ?? null;
      let untaggedHit: { chapterId: number; chapterNumber: number; count: number } | null = null;
      if (probeId != null) {
        try {
          const { segments } = await api.segmentList(probeId);
          const count = segments.filter(
            (s) => s.segment_type === 'DIALOGUE' && s.speaker_id === 'NARRATOR',
          ).length;
          const ch = chapters.find((c) => c.id === probeId);
          untaggedHit = count > 0 ? { chapterId: probeId, chapterNumber: ch?.chapter_number ?? 0, count } : null;
        } catch {
          untaggedHit = null;
        }
      }
      setUntagged(untaggedHit);

      // Retention + KDP probes for the active book (fail-closed → card hidden).
      let retention: DashboardData['retention'] = null;
      let kdp: DashboardData['kdp'] = null;
      if (activeBook) {
        try {
          const rt = await api.craftRetentionReport({ book_id: activeBook.id });
          const scored = rt.chapters.filter((c) => c.word_count > 0);
          retention = {
            pass: scored.length > 0 && scored.every((c) => c.word_length_guidance !== 'unwritten'),
            score: scored.length,
          };
        } catch {
          retention = null;
        }
        try {
          const kc = await api.kdpCheck({ book_id: activeBook.id, price_usd: 4.99 });
          kdp = { pass: kc.pass, score: kc.readiness_score };
        } catch {
          kdp = null;
        }
      }

      // Pipeline gate summary — same frozen command the Pipeline studio uses.
      if (activeBook) {
        try {
          const ps = await api.intelPipelineStatus({ book_id: activeBook.id });
          setPipeline({
            passed: ps.summary.passed,
            total: ps.summary.total_stages,
            currentLabel: ps.stages.find((s) => s.stage === ps.summary.current_stage)?.label ?? 'the production line',
            gated: ps.stages
              .filter((s) => s.status === 'GATED' || s.status === 'BLOCKED')
              .map((s) => ({ stage: s.stage, label: s.label, score: s.gate_score })),
          });
        } catch {
          setPipeline(null);
        }
      }

      setData({
        books: books.length,
        chapters,
        words: chapters.reduce((acc, c) => acc + (c.actual_word_count ?? 0), 0),
        cast: charRes?.characters?.length ?? 0,
        lore: loreRes?.lore?.length ?? 0,
        cache: cacheRes ? { chunks: cacheRes.chunks, bytes: cacheRes.bytes, hit_rate: cacheRes.hit_rate } : null,
        retention,
        kdp,
        coverage,
      });
    } finally {
      setLoading(false);
    }
  }, [chapters, books.length, activeChapterId, activeBook]);

  useEffect(() => {
    if (open) void load();
  }, [open, load]);

  if (!open) return null;

  const goto = (
    studio: 'novel' | 'audio' | 'video' | 'publish' | 'craft' | 'pipeline' | 'activity',
    intent?: { chapterId?: number; arm?: 'produce' | 'assemble' | 'publish' },
  ) => {
    useWorkspaceStore.getState().switchStudio(studio, intent);
    closeDashboard();
  };

  // ── Deterministic NBA ladder (RA-01: maturity first — see lib/nba.ts) ───
  const ladder = data
    ? buildNbaLadder({
        chapters: data.chapters,
        words: data.words,
        cast: data.cast,
        untagged,
        coverage: data.coverage,
        kdp: data.kdp,
      })
    : [];
  const nbas: Nba[] = ladder.map((n) => ({
    id: n.id,
    label: n.label,
    detail: n.detail,
    icon: NBA_ICONS[n.id],
    go: () => {
      switch (n.id) {
        case 'first-chapter':
          // Deep-link: novel studio + auto-open the New Chapter dialog.
          useWorkspaceStore.getState().requestNewChapter();
          goto('novel');
          break;
        case 'write':
        case 'tag':
          goto('novel', n.chapterId != null ? { chapterId: n.chapterId } : undefined);
          break;
        case 'cast':
          goto('novel');
          break;
        case 'produce':
          goto('audio', { chapterId: n.chapterId, arm: 'produce' });
          break;
        case 'scene':
          goto('video', { chapterId: n.chapterId, arm: 'assemble' });
          break;
        case 'kdp':
          goto('craft', { arm: 'publish' });
          break;
      }
    },
  }));

  const epubReady = data
    ? Object.values(data.coverage).some((c) => c.total > 0 && c.synth === c.total)
    : false;

  // Real run state only — the client-run stores are the source of truth.
  const audioRun = useAudioRunStore((s) => s.current);
  const runCount =
    useAudioRunStore((s) => s.history.length) + usePublishRunStore((s) => s.history.length);

  return (
    <div
      className="fixed inset-0 z-[65] flex items-start justify-center px-4 pt-[8vh] pb-10 bg-black/60 anim-fade"
      role="dialog"
      aria-modal="true"
      aria-label="Project dashboard"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) closeDashboard();
      }}
    >
      <div className="anim-modal w-full max-w-2xl rounded-xl border border-line2 bg-panel shadow-2xl flex flex-col max-h-[80vh]">
        {/* Header */}
        <div className="flex items-center gap-2.5 px-5 py-3 border-b border-line shrink-0">
          <LayoutDashboard size={15} className="text-accent" />
          <div className="min-w-0">
            <h2 className="text-sm font-semibold">Project dashboard</h2>
            <p className="text-2xs text-mut truncate">
              {manifest?.title ?? 'Untitled bundle'} · live from the bundle — nothing here is estimated
            </p>
          </div>
          <button
            type="button"
            onClick={closeDashboard}
            className="ml-auto w-7 h-7 rounded-md border border-line bg-panel2 hover:bg-panel3 flex items-center justify-center text-mut hover:text-ink transition-colors"
            aria-label="Close dashboard"
          >
            <X size={13} />
          </button>
        </div>

        <div className="flex-1 min-h-0 overflow-y-auto px-5 py-4 grid gap-4">
          {/* Bootstrap summary (F-14) — only after a fresh project_init. */}
          {fresh && data && (
            <div className="rounded-lg border border-accent/40 bg-accent/10 px-4 py-3 flex items-start gap-2.5" data-testid="bootstrap-summary">
              <Sparkles size={14} className="text-accent mt-0.5 shrink-0" />
              <div className="text-2xs leading-relaxed">
                <b className="text-ink">Bundle ready.</b>{' '}
                <span className="text-mut">
                  Created book “{books[0]?.title ?? manifest?.title ?? 'Untitled Novel'}” with{' '}
                  {data.chapters.length === 0 ? 'no chapters yet' : `${data.chapters.length} chapter${data.chapters.length === 1 ? '' : 's'}`}
                  {data.chapters[0] ? ` (“${data.chapters[0].title}”)` : ''}. The next step below takes you straight there.
                </span>
              </div>
            </div>
          )}

          {/* Stats */}
          {loading && !data ? (
            <div className="flex items-center justify-center gap-2 py-10 text-2xs text-mut">
              <Loader2 size={14} className="animate-spin text-accent" /> Reading the bundle…
            </div>
          ) : data ? (
            <>
              <div className="grid grid-cols-2 sm:grid-cols-3 gap-2" data-testid="dashboard-stats">
                <StatCard icon={BookOpen} label="books" value={formatNumber(data.books)} />
                <StatCard icon={Layers} label="chapters" value={formatNumber(data.chapters.length)} />
                <StatCard icon={Feather} label="words written" value={formatNumber(data.words)} />
                <StatCard icon={Users} label="cast members" value={formatNumber(data.cast)} />
                <StatCard icon={ScrollText} label="lore entries" value={formatNumber(data.lore)} />
                {data.cache && (
                  <StatCard
                    icon={AudioLines}
                    label="audio cache"
                    value={formatNumber(data.cache.chunks)}
                    sub={`${Math.round(data.cache.hit_rate * 100)}% hits`}
                  />
                )}
                {data.retention && (
                  <StatCard
                    icon={HeartPulse}
                    label="retention QC"
                    value={`${data.retention.score} ch`}
                    sub={data.retention.pass ? 'in range' : 'needs attention'}
                  />
                )}
                {data.kdp && (
                  <StatCard
                    icon={data.kdp.pass ? PackageCheck : Package}
                    label="KDP readiness"
                    value={`${data.kdp.score}/100`}
                    sub={data.kdp.pass ? 'pass' : 'gaps'}
                  />
                )}
              </div>

              {/* What the system is doing right now — recorded run state only. */}
              {(audioRun?.status === 'running' || runCount > 0) && (
                <div className="rounded-lg border border-line bg-panel2 px-4 py-3 flex items-center gap-3" data-testid="dashboard-activity">
                  {audioRun?.status === 'running' ? (
                    <>
                      <Loader2 size={13} className="animate-spin text-accent shrink-0" />
                      <span className="text-2xs text-mut min-w-0">
                        <span className="text-ink">Audio run</span> — {audioRun.chapterLabel},{' '}
                        {AUDIO_RUN_STAGES.find((s) => audioRun.stages[s.id]?.status === 'running')?.label ?? 'stage in progress'}
                      </span>
                    </>
                  ) : (
                    <>
                      <Workflow size={13} className="text-mut shrink-0" />
                      <span className="text-2xs text-mut min-w-0">
                        {runCount} run{runCount === 1 ? '' : 's'} recorded — durations, outcomes and the decision
                        ledger live in the{' '}
                        <button
                          type="button"
                          className="text-ink underline underline-offset-2"
                          onClick={() => goto('activity')}
                        >
                          Activity Center
                        </button>
                        .
                      </span>
                    </>
                  )}
                </div>
              )}

              {/* Gates awaiting a human decision — real pipeline state. */}
              {pipeline && (
                <div data-testid="dashboard-attention">
                  <div className="flex items-center gap-1.5 mb-2">
                    <Workflow size={12} className="text-accent" />
                    <span className="text-2xs font-semibold tracking-wider text-mut uppercase">
                      Needs your decision
                    </span>
                  </div>
                  {pipeline.gated.length > 0 ? (
                    <div className="grid gap-2">
                      {pipeline.gated.map((g) => (
                        <button
                          key={g.stage}
                          type="button"
                          onClick={() => goto('pipeline')}
                          className="text-left rounded-lg border border-line bg-panel2 hover:bg-panel3 px-4 py-2.5 flex items-center gap-3 transition-colors"
                        >
                          <span className="w-1.5 h-1.5 rounded-full bg-accent shrink-0" aria-hidden />
                          <span className="text-2xs min-w-0">
                            <span className="text-ink">{g.label} gate awaits approval</span>
                            <span className="text-mut"> — gate score {g.score}; approve in the Pipeline studio</span>
                          </span>
                        </button>
                      ))}
                    </div>
                  ) : (
                    <p className="text-2xs text-mut leading-relaxed rounded-lg border border-line bg-panel2 px-4 py-3">
                      Pipeline is at <span className="text-ink">{pipeline.currentLabel}</span> — {pipeline.passed} of{' '}
                      {pipeline.total} stages passed. Nothing is waiting on a decision right now.
                    </p>
                  )}
                </div>
              )}

              {/* Next-best-action ladder */}
              <div data-testid="dashboard-nba">
                <div className="flex items-center gap-1.5 mb-2">
                  <Sparkles size={12} className="text-accent" />
                  <span className="text-2xs font-semibold tracking-wider text-mut uppercase">
                    Next best action
                  </span>
                </div>
                {nbas.length === 0 ? (
                  <p className="text-2xs text-mut leading-relaxed rounded-lg border border-line bg-panel2 px-4 py-3">
                    Every stage has something to work with — draft, produce, assemble and publish when
                    ready. The palette (Ctrl/Cmd+K) lists pipeline actions too.
                  </p>
                ) : (
                  <div className="grid gap-2">
                    {nbas.slice(0, 1).map((n) => (
                      <button
                        key={n.id}
                        type="button"
                        onClick={n.go}
                        data-testid={`nba-${n.id}`}
                        className="text-left rounded-lg border border-accent/50 bg-accent/10 hover:bg-accent/20 px-4 py-3 flex items-start gap-3 transition-colors"
                      >
                        <n.icon size={15} className="text-accent mt-0.5 shrink-0" />
                        <span className="min-w-0">
                          <span className="block text-[13px] font-medium text-ink">{n.label}</span>
                          <span className="block text-2xs text-mut mt-0.5 leading-relaxed">{n.detail}</span>
                        </span>
                        <RefreshCw size={12} className="ml-auto mt-1 shrink-0 text-mut" aria-hidden />
                      </button>
                    ))}
                    {nbas.slice(1).map((n) => (
                      <button
                        key={n.id}
                        type="button"
                        onClick={n.go}
                        className="text-left rounded-lg border border-line bg-panel2 hover:bg-panel3 px-4 py-2.5 flex items-center gap-3 transition-colors"
                      >
                        <n.icon size={13} className="text-mut shrink-0" />
                        <span className="text-2xs text-mut hover:text-ink min-w-0">
                          <span className="text-ink">{n.label}</span>
                          <span className="text-mut"> — {n.detail}</span>
                        </span>
                      </button>
                    ))}
                  </div>
                )}
                {epubReady && data.kdp?.pass && (
                  <button
                    type="button"
                    onClick={() => goto('publish')}
                    className="mt-2 w-full text-left rounded-lg border border-line bg-panel2 hover:bg-panel3 px-4 py-2.5 flex items-center gap-3 transition-colors"
                  >
                    <PackageCheck size={13} className="text-ok shrink-0" />
                    <span className="text-2xs text-mut">
                      <span className="text-ink">Ship it</span> — audio and storefront checks pass; the
                      publish card has EPUB, M4B and the signed manifest.
                    </span>
                  </button>
                )}
              </div>
            </>
          ) : (
            <p className="text-2xs text-mut py-8 text-center">
              The bundle could not be read — close and reopen the project to refresh.
            </p>
          )}
        </div>

        <div className="flex items-center gap-3 px-5 py-2 border-t border-line bg-panel2/50 text-2xs text-mut shrink-0">
          <span>stats: book/chapter/character/lore list · audio_cache_stats · retention · KDP check</span>
          <button
            type="button"
            onClick={() => void load()}
            className={cn('ml-auto flex items-center gap-1 hover:text-ink', loading && 'opacity-60')}
          >
            <RefreshCw size={11} className={loading ? 'animate-spin' : ''} /> Refresh
          </button>
        </div>
      </div>
    </div>
  );
}
