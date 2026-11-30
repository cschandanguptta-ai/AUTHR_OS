// AUTHR_OS — PipelineStrip: stage progress visible everywhere (Phase 1, P1.2).
//
// A compact reading of the same intel_pipeline_status the Pipeline studio
// uses — shared through useIntelPipeline, never polled, never double-fetched.
// Nine proof-mark dots, the current stage carrying the accent tick, and the
// word-count progress against the book's target (chapter rows are kept fresh
// by the text-statistics worker path in manuscriptStore).
//
// The strip is read-only chrome: clicking it routes to the Pipeline studio
// with the current stage focused. It never triggers stage runs itself —
// pull-never-push holds in every mode.

import { useMemo } from 'react';
import { Workflow } from 'lucide-react';
import { useIntelPipeline, useIntelPipelineStore } from '../../hooks/useIntelPipeline';
import { useWorkspaceStore } from '../../stores/workspaceStore';
import { useManuscriptStore } from '../../stores/manuscriptStore';
import { useBookContextStore, resolveActiveBook } from '../../stores/bookContextStore';
import { ProofMark } from '../shared/ProofMarks';
import { cn } from '../../lib/utils';

export function PipelineStrip() {
  const { data, error, loading } = useIntelPipeline();
  const setFocusStage = useIntelPipelineStore((s) => s.setFocusStage);
  const setActiveStudio = useWorkspaceStore((s) => s.setActiveStudio);
  const books = useManuscriptStore((s) => s.books);
  const chapters = useManuscriptStore((s) => s.chapters);
  const activeBookId = useBookContextStore((s) => s.activeBookId);
  const book = resolveActiveBook(books, activeBookId);

  const written = useMemo(
    () =>
      chapters
        .filter((c) => c.book_id === book?.id)
        .reduce((acc, c) => acc + (c.actual_word_count || 0), 0),
    [chapters, book?.id],
  );
  const target = book?.target_word_count ?? 0;
  const pct = target > 0 ? Math.min(100, Math.round((written / target) * 100)) : 0;

  if (!book) return null;

  const go = () => {
    if (data?.summary.current_stage) setFocusStage(data.summary.current_stage);
    setActiveStudio('pipeline');
  };

  // Honest empty/error states — the strip never pretends a pipeline exists.
  if (error && !data) {
    return (
      <button
        type="button"
        onClick={go}
        data-testid="pipeline-strip"
        className="hidden md:flex items-center gap-1.5 px-2 py-1 rounded-md border border-line bg-panel2 text-2xs text-warn hover:text-ink transition-colors"
        title={`Pipeline status unavailable — ${error.code}. Open the Pipeline studio to retry.`}
      >
        <Workflow size={12} />
        <span>Pipeline unavailable</span>
      </button>
    );
  }

  if (!data) {
    return loading ? (
      <span
        data-testid="pipeline-strip"
        className="hidden md:flex items-center gap-1.5 px-2 py-1 rounded-md border border-line bg-panel2 text-2xs text-mut"
        title="Reading the gates…"
      >
        <Workflow size={12} className="animate-pulse text-accent" />
        <span>Reading gates…</span>
      </span>
    ) : null;
  }

  return (
    <button
      type="button"
      onClick={go}
      data-testid="pipeline-strip"
      className="hidden md:flex items-center gap-2 px-2 py-1 rounded-md border border-line bg-panel2 hover:bg-panel3 text-2xs text-mut hover:text-ink transition-colors"
      title={`Pipeline — ${data.summary.passed} of ${data.summary.total_stages} passed. Click to open the Pipeline studio${data.summary.current_stage ? ` at ${data.summary.current_stage}` : ''}.`}
      aria-label={`Pipeline progress: ${data.summary.passed} of ${data.summary.total_stages} stages passed. Open Pipeline studio.`}
    >
      <Workflow size={12} className="text-accent shrink-0" />
      {/* Nine proof marks — the studio's vocabulary, miniaturised */}
      <span className="flex items-center gap-0.5" aria-hidden="true">
        {data.stages.map((s) => {
          const isCurrent = s.stage === data.summary.current_stage;
          return (
            <span key={s.stage} className={cn('relative flex items-center', isCurrent && 'px-0.5')}>
              <ProofMark status={s.status} />
              {isCurrent && (
                <span
                  className="absolute -bottom-[3px] left-0 right-0 h-[2px] rounded-full bg-accent"
                  aria-hidden="true"
                />
              )}
            </span>
          );
        })}
      </span>
      <span className="whitespace-nowrap">
        {data.summary.passed}/{data.summary.total_stages}
      </span>
      {/* Word-count progress from the text-statistics worker path */}
      <span className="hidden lg:flex items-center gap-1.5 whitespace-nowrap" aria-hidden="true">
        <span className="w-14 h-1 rounded-full bg-line/80 overflow-hidden">
          <span className="block h-full rounded-full bg-accent/80" style={{ width: `${Math.max(2, pct)}%` }} />
        </span>
        <span className="font-mono">
          {written.toLocaleString('en-US')} / {target.toLocaleString('en-US')} words
        </span>
      </span>
    </button>
  );
}
