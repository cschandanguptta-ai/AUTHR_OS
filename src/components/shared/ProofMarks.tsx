// AUTHR_OS — shared pipeline proof marks (Phase 1, P1.2).
//
// Lifted out of PipelineStudio so the header PipelineStrip and ModeBanner
// reuse the exact same gate-state vocabulary without dragging the (lazy)
// PipelineStudio chunk into the eager header bundle. The marks stay the
// ones a proof reader leaves in a margin: ✓ signed off, ● awaiting
// signature, — not yet reached.

import { cn } from '../../lib/utils';
import type { IntelPipelineStage } from '../../ipc/api';

export function ProofMark({ status }: { status: IntelPipelineStage['status'] }) {
  const mark = status === 'PASSED' ? '✓' : status === 'GATED' ? '●' : '—';
  return (
    <span
      aria-hidden="true"
      className={cn(
        'w-4 text-center text-xs leading-5',
        status === 'PASSED' && 'text-ok',
        status === 'GATED' && 'text-accent',
        status !== 'PASSED' && status !== 'GATED' && 'text-mut',
      )}
    >
      {mark}
    </span>
  );
}

/** Gate reasons come from the core in command-speak ("run intel_market_analyze").
 *  The action rows already name the action — strip the command noise here and
 *  speak in the user's terms; unknown dynamic reasons pass through cleaned. */
export function humanizeReason(reason: string): string {
  const cleaned = reason
    .replace(/\s*\([a-z_]+\)$/g, '')
    .replace(/\s—\srun\s+[a-z_]+/g, '')
    .replace(/\s—\s[a-z_]+\s+then\s+[a-z_]+$/g, '')
    .replace(/—\s*target\s*≥/g, '— target is at least')
    .replace(/^no\s/, 'No ')
    .replace(/^only\s/, 'Only ')
    .replace(/^nothing\s/, 'Nothing ');
  return cleaned.charAt(0).toUpperCase() + cleaned.slice(1);
}
