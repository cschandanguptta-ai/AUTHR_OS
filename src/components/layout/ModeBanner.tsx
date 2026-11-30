// AUTHR_OS — ModeBanner: the header explains what mode the user is in and
// what may happen next (Phase 1, P1.3).
//
// Guided mode renders the pull bar: the engine's next_action string verbatim
// (command-speak preserved exactly as the core emits it) and a single
// "Open Pipeline" button that focuses the current stage — nothing runs
// without an explicit human click, honouring pull-never-push.
//
// Autonomous mode renders the owner-gates bar: a chip per gated stage with
// an Approve button wired to intel_stage_pass through the shared guarded
// approveStage (same payload PipelineStudio sends; a banner click and a
// studio click cannot double-apply), and blocked stages showing the gate
// reason through PipelineStudio's humanize mapping.
//
// Fail-closed rule: on AI_ENGINE_UNAVAILABLE (or any status failure) the
// banner shows the honest unavailable state and never renders success — the
// same never-fake pattern BinderAskPanel uses for retrieval. Banner copy for
// Autonomous states "assisted run-through — owner gates still apply" because
// v1.8 has no unattended background loop.

import { ArrowRight, ShieldCheck, Zap } from 'lucide-react';
import { useIntelPipeline, useIntelPipelineStore } from '../../hooks/useIntelPipeline';
import { useSettingsStore } from '../../stores/settingsStore';
import { useWorkspaceStore } from '../../stores/workspaceStore';
import { humanizeReason } from '../shared/ProofMarks';
import { ERROR_COPY } from '../../ipc/mapError';
import { btnPrimary } from './Modal';
import { cn } from '../../lib/utils';

export function ModeBanner() {
  const driver = useSettingsStore((s) => s.driver);
  const { data, error, approvingStage } = useIntelPipeline();
  const approveStage = useIntelPipelineStore((s) => s.approveStage);
  const setActiveStudio = useWorkspaceStore((s) => s.setActiveStudio);

  const gated = data?.stages.filter((s) => s.status === 'GATED') ?? [];
  const blocked = data?.stages.filter((s) => s.status === 'BLOCKED' || s.status === 'BLOCKED_ORDER') ?? [];

  // Fail-closed: an error on a pipeline we never read renders the honest
  // unavailable state — never the mode's success copy, never a next action.
  if (error && !data) {
    const copy = ERROR_COPY[error.code];
    return (
      <div
        data-testid="mode-banner"
        className="px-4 py-1.5 border-b border-line bg-panel2/60 flex items-center gap-2 text-2xs"
        role="status"
      >
        <span className="text-warn font-medium">Pipeline unavailable</span>
        <span className="text-mut">
          {copy ? `${copy.title}. ${copy.action}` : error.message}
        </span>
        <span className="ml-auto font-mono text-mut/70">{error.code}</span>
      </div>
    );
  }

  if (!data) return null;

  if (driver === 'guided') {
    return (
      <div
        data-testid="mode-banner"
        className="px-4 py-1.5 border-b border-line bg-panel2/60 flex items-center gap-2 text-2xs"
        role="status"
      >
        <span
          className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded border border-teal-500/40 bg-teal-500/10 text-teal-300 font-medium whitespace-nowrap"
        >
          <ShieldCheck size={11} /> Guided
        </span>
        <span className="text-mut truncate" title={data.summary.next_action}>
          {data.summary.next_action}
        </span>
        <button
          type="button"
          onClick={() => setActiveStudio('pipeline')}
          className={cn(btnPrimary, 'text-2xs px-2 py-0.5 ml-auto whitespace-nowrap')}
          data-testid="banner-open-pipeline"
        >
          Open Pipeline
          <ArrowRight size={11} />
        </button>
        <span className="hidden lg:inline text-mut/70 whitespace-nowrap">nothing runs without your click</span>
      </div>
    );
  }

  return (
    <div
      data-testid="mode-banner"
      className="px-4 py-1.5 border-b border-line bg-panel2/60 flex items-center gap-2 text-2xs flex-wrap"
      role="status"
    >
      <span className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded border border-sky-500/40 bg-sky-500/10 text-sky-300 font-medium whitespace-nowrap">
        <Zap size={11} /> Autonomous
      </span>
      <span className="text-mut whitespace-nowrap">assisted run-through — owner gates still apply</span>
      {gated.length > 0 && (
        <span className="flex items-center gap-1.5 flex-wrap" data-testid="banner-gates">
          {gated.map((s) => (
            <span
              key={s.stage}
              className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded border border-line bg-panel2 text-mut"
            >
              <span className="font-mono">{s.stage}</span>
              <button
                type="button"
                disabled={approvingStage !== null}
                data-testid={`banner-approve-${s.stage}`}
                onClick={() => void approveStage(s.stage)}
                title={`Approve ${s.label} (intel_stage_pass) — owner gate`}
                className={cn(
                  'text-2xs px-1.5 py-0.5 rounded',
                  approvingStage === s.stage
                    ? 'text-mut/60 cursor-wait'
                    : 'text-accent hover:bg-accent/10 font-medium',
                )}
              >
                {approvingStage === s.stage ? 'Signing…' : 'Approve'}
              </button>
            </span>
          ))}
        </span>
      )}
      {blocked.length > 0 && (
        <span className="text-mut truncate" title={blocked.map((s) => humanizeReason(s.reasons_block[0] ?? '')).join(' · ')}>
          {blocked
            .slice(0, 2)
            .map((s) => humanizeReason(s.reasons_block[0] ?? ''))
            .join(' · ')}
        </span>
      )}
      {gated.length === 0 && blocked.length === 0 && (
        <span className="text-mut">{data.summary.next_action}</span>
      )}
    </div>
  );
}
