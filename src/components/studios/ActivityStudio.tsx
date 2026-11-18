// ActivityStudio — the AI Activity Center (v1.8). One honest surface for
// "what has this workstation done, and what can it do right now":
//   • session & engines  — lease, read-only mount, provider ladder resolution,
//     local LLM backend, RAG index depth (all live from provider_get /
//     local_llm_status / rag_status)
//   • decision ledger    — the persisted intel_decisions audit trail: every
//     stage approval with who decided it and why
//   • run history        — merged audio + publish run records from the client
//     run stores (real durations, real outcomes, real artifacts)
// Deliberately absent: live agent streaming and token accounting. The core
// has no job/event channel and no spend ledger (see docs/audit
// AUTHR_OS_UX_AUDIT.md §5, contracts 2–3) — this surface never renders
// progress it cannot know.

import { useEffect, useState } from 'react';
import { Activity, RefreshCw } from 'lucide-react';
import { StudioShell } from '../shared/StudioShell';
import {
  intelDecisionsList,
  localLlmStatus,
  providerGet,
  ragStatus,
  type RagStatusResult,
} from '../../ipc/api';
import { useBookContextStore, resolveActiveBook } from '../../stores/bookContextStore';
import { useManuscriptStore } from '../../stores/manuscriptStore';
import { useAudioRunStore, AUDIO_RUN_STAGES, type AudioRunRecord } from '../../stores/audioRunStore';
import { usePublishRunStore, type PublishRunRecord } from '../../stores/publishRunStore';
import { useProjectStore } from '../../stores/projectStore';
import { btnPrimary } from '../layout/Modal';
import { cn } from '../../lib/utils';
import { toastError } from '../../stores/uiStore';

function fmtWhen(ts?: number): string {
  if (!ts) return '—';
  // Backend epochs arrive in seconds; client stores use milliseconds.
  const normalized = ts < 1e12 ? ts * 1000 : ts;
  const d = new Date(normalized);
  return d.toLocaleString(undefined, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
}

function fmtDur(ms?: number): string {
  if (!ms && ms !== 0) return '—';
  if (ms < 1000) return `${ms} ms`;
  return `${(ms / 1000).toFixed(1)} s`;
}

interface DecisionRow {
  id: number;
  stage: string;
  decision: string;
  rationale: string;
  decided_by: string;
  created_at: number;
}

type RunRow =
  | { kind: 'audio'; startedAt: number; record: AudioRunRecord }
  | { kind: 'publish'; startedAt: number; record: PublishRunRecord };

function EngineRow({ label, value, detail }: { label: string; value: string; detail?: string }) {
  return (
    <div className="grid grid-cols-[9.5rem_1fr] gap-x-4 py-1.5 items-baseline">
      <span className="text-xs text-mut">{label}</span>
      <span className="text-xs text-ink leading-relaxed">
        {value}
        {detail ? <span className="text-mut"> — {detail}</span> : null}
      </span>
    </div>
  );
}

function audioRunOutcome(r: AudioRunRecord): { text: string; tone: 'ok' | 'bad' | 'mut' } {
  if (r.status === 'done') return { text: r.acx ? (r.acx.pass ? 'Done, ACX pass' : 'Done, ACX issues') : 'Done', tone: r.acx && !r.acx.pass ? 'mut' : 'ok' };
  if (r.status === 'failed') return { text: 'Failed', tone: 'bad' };
  if (r.status === 'canceled') return { text: 'Canceled', tone: 'mut' };
  return { text: 'Running', tone: 'mut' };
}

function publishRunOutcome(r: PublishRunRecord): { text: string; tone: 'ok' | 'bad' | 'mut' } {
  return r.status === 'done' ? { text: 'Done', tone: 'ok' } : { text: 'Failed', tone: 'bad' };
}

function RunLine({ row }: { row: RunRow }) {
  const r = row.record;
  const outcome = row.kind === 'audio' ? audioRunOutcome(r as AudioRunRecord) : publishRunOutcome(r as PublishRunRecord);
  const label = row.kind === 'audio' ? `Audio run — ${(r as AudioRunRecord).chapterLabel}` : `Publish — ${(r as PublishRunRecord).label}`;
  const doneStages =
    row.kind === 'audio'
      ? AUDIO_RUN_STAGES.filter((s) => (r as AudioRunRecord).stages[s.id]?.status === 'done').length
      : undefined;
  const detail =
    row.kind === 'audio'
      ? `${doneStages}/${AUDIO_RUN_STAGES.length} stages`
      : `${(r as PublishRunRecord).artifacts.length} artifact${(r as PublishRunRecord).artifacts.length === 1 ? '' : 's'}`;
  return (
    <li className="grid grid-cols-[1fr_auto] gap-x-4 items-baseline py-2">
      <div className="grid gap-0.5">
        <span className="text-xs text-ink">{label}</span>
        <span className="text-2xs text-mut leading-relaxed">
          {fmtWhen(row.startedAt)} — {detail}
          {outcome.tone === 'bad' && 'error' in r && r.error ? ` — ${String(r.error).slice(0, 160)}` : ''}
        </span>
      </div>
      <div className="grid justify-items-end gap-0.5">
        <span
          className={cn(
            'text-2xs',
            outcome.tone === 'ok' && 'text-ok',
            outcome.tone === 'bad' && 'text-bad',
            outcome.tone === 'mut' && 'text-mut',
          )}
        >
          {outcome.text}
        </span>
        <span className="font-literary text-sm text-mut leading-none">
          {fmtDur(row.record.finishedAt ? row.record.finishedAt - row.record.startedAt : undefined)}
        </span>
      </div>
    </li>
  );
}

export function ActivityStudio() {
  const activeBookId = useBookContextStore((s) => s.activeBookId);
  const books = useManuscriptStore((s) => s.books);
  const activeBook = resolveActiveBook(books, activeBookId);
  const bookId = activeBook?.id ?? null;

  const audioHistory = useAudioRunStore((s) => s.history);
  const audioCurrent = useAudioRunStore((s) => s.current);
  const publishHistory = usePublishRunStore((s) => s.history);
  const lockInfo = useProjectStore((s) => s.lockInfo);
  const readonly = useProjectStore((s) => s.readonly);
  const openedAt = useProjectStore((s) => s.openedAt);

  const [busy, setBusy] = useState(false);
  const [decisions, setDecisions] = useState<DecisionRow[] | null>(null);
  const [rag, setRag] = useState<RagStatusResult | null>(null);
  const [llmBackend, setLlmBackend] = useState<string | null>(null);
  const [provider, setProvider] = useState<{
    llmResolved: string | null;
    imageResolved: string | null;
    keyConfigured: boolean;
  } | null>(null);

  const load = async () => {
    setBusy(true);
    try {
      if (bookId) {
        const d = await intelDecisionsList({ book_id: bookId, limit: 24 });
        setDecisions(d.decisions);
      }
      try {
        setRag(await ragStatus());
      } catch {
        setRag(null);
      }
      try {
        const s = await localLlmStatus();
        setLlmBackend(s.default_backend);
      } catch {
        setLlmBackend(null);
      }
      try {
        const p = await providerGet();
        setProvider({
          llmResolved: p.llm?.resolved?.server_url ?? null,
          imageResolved: p.image?.resolved?.endpoint_url ?? null,
          keyConfigured: p.image?.resolved?.key_configured ?? false,
        });
      } catch {
        setProvider(null);
      }
    } catch (e) {
      toastError('activity', e);
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [bookId]);

  const runs: RunRow[] = [
    ...(audioCurrent ? ([{ kind: 'audio', startedAt: audioCurrent.startedAt, record: audioCurrent }] as RunRow[]) : []),
    ...audioHistory.map((record) => ({ kind: 'audio', startedAt: record.startedAt, record }) as RunRow),
    ...publishHistory.map((record) => ({ kind: 'publish', startedAt: record.startedAt, record }) as RunRow),
  ].sort((a, b) => b.startedAt - a.startedAt);

  return (
    <StudioShell
      icon={Activity}
      title="Activity Center"
      subtitle="Engines, decisions and runs — what this workstation has actually done"
      actions={
        <button type="button" className={cn(btnPrimary, 'text-xs')} disabled={busy} onClick={() => void load()}>
          <RefreshCw className="w-3.5 h-3.5" />
          Refresh
        </button>
      }
    >
      <div className="mx-auto w-full max-w-3xl grid gap-12 px-6 py-8">
        {/* Session & engines */}
        <section aria-label="Session and engines">
          <h2 className="font-literary text-base text-ink">Session and engines</h2>
          <div className="mt-3 divide-y divide-line/60">
            <EngineRow
              label="Project session"
              value={readonly ? 'Read-only mount' : 'Writer lease held'}
              detail={`${fmtWhen(openedAt)}${lockInfo?.user ? ` — holder ${lockInfo.user}` : ''}`}
            />
            <EngineRow
              label="Image engine"
              value={provider?.imageResolved ? 'R2I endpoint configured' : 'Scripted fallback'}
              detail={provider?.imageResolved ?? 'Set an endpoint in Settings to render scenes'}
            />
            <EngineRow
              label="Local LLM"
              value={llmBackend ?? 'Unavailable'}
              detail={provider?.llmResolved ? 'external endpoint resolved' : 'offline grammar fallback'}
            />
            <EngineRow
              label="Retrieval index"
              value={rag ? `${rag.chunks} chunks, ${rag.embedder}, ${rag.dim}-dim` : 'Not built yet'}
              detail={
                rag && Object.keys(rag.by_source).length > 0
                  ? Object.entries(rag.by_source)
                      .map(([k, v]) => `${k} ${v}`)
                      .join(', ')
                  : 'Index the binder from the Cockpit inspector'
              }
            />
          </div>
          <p className="mt-3 text-2xs text-mut leading-relaxed">
            Generation, synthesis and rendering run on demand from their studios; this ledger
            records what they produced. Live progress streaming is not in the core yet — the
            contract is specified in docs/audit.
          </p>
        </section>

        {/* Decision ledger */}
        <section aria-label="Decision ledger">
          <h2 className="font-literary text-base text-ink">
            Decision ledger
            {decisions ? <span className="text-sm text-mut"> — {decisions.length} recorded</span> : null}
          </h2>
          {decisions === null ? (
            <p className="mt-3 text-2xs text-mut">Reading the ledger…</p>
          ) : decisions.length === 0 ? (
            <p className="mt-3 text-2xs text-mut leading-relaxed">
              Nothing recorded yet. Approvals you give in the Pipeline studio land here with
              their rationale — the project's audit trail.
            </p>
          ) : (
            <ul className="mt-2 divide-y divide-line/60">
              {decisions.map((d) => (
                <li key={d.id} className="grid gap-1 py-2.5">
                  <div className="grid grid-cols-[1fr_auto] gap-x-4 items-baseline">
                    <span className="font-literary text-sm text-ink">
                      {d.stage.replace(/_/g, ' ')} — {d.decision}
                    </span>
                    <span className="text-2xs text-mut">{fmtWhen(d.created_at)}</span>
                  </div>
                  {d.rationale ? (
                    <p className="text-2xs text-mut leading-relaxed">{d.rationale}</p>
                  ) : null}
                  <span className="text-2xs text-mut">by {d.decided_by}</span>
                </li>
              ))}
            </ul>
          )}
        </section>

        {/* Run history */}
        <section aria-label="Run history">
          <h2 className="font-literary text-base text-ink">
            Run history
            {runs.length > 0 ? <span className="text-sm text-mut"> — {runs.length} runs</span> : null}
          </h2>
          {runs.length === 0 ? (
            <p className="mt-3 text-2xs text-mut leading-relaxed">
              No runs yet. Produce an audiobook in the Audio studio or export in the Publish
              studio — each run's stages, durations and outcomes are recorded here.
            </p>
          ) : (
            <ul className="mt-2 divide-y divide-line/60">
              {runs.slice(0, 14).map((row) => (
                <RunLine key={`${row.kind}-${row.record.id}`} row={row} />
              ))}
            </ul>
          )}
        </section>
      </div>
    </StudioShell>
  );
}
