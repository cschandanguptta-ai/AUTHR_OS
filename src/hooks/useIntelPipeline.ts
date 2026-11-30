// AUTHR_OS — useIntelPipeline: the one pipeline-status subscription (Phase 1, P1.2).
//
// The Pipeline studio, the header PipelineStrip and the ModeBanner all read
// this single module-level store instead of each holding a private copy —
// one subscription, no double-fetching, no polling loop (refresh happens on
// book change and after explicit actions, never on a timer).
//
// Approvals (intel_stage_pass) go through the one guarded approveStage:
// the `approvingStage` flag makes a banner click and a studio click for the
// same stage mutually exclusive, so the same gate cannot be approved twice
// from two surfaces. Payloads are identical to what PipelineStudio has
// always sent — { book_id, stage } — no contract change.

import { useEffect } from 'react';
import { create } from 'zustand';
import { intelPipelineStatus, intelStagePass, type IntelPipelineStage } from '../ipc/api';
import { mapError } from '../ipc/mapError';
import { useBookContextStore, resolveActiveBook } from '../stores/bookContextStore';
import { useManuscriptStore } from '../stores/manuscriptStore';
import { toast } from '../stores/uiStore';

export interface IntelPipelineStatus {
  book_id: number;
  book_title: string;
  stages: IntelPipelineStage[];
  summary: {
    total_stages: number;
    passed: number;
    blocked: number;
    gated_awaiting_approval: number;
    current_stage: string | null;
    next_action: string;
  };
}

interface IntelPipelineStoreState {
  data: IntelPipelineStatus | null;
  error: { code: string; message: string } | null;
  loading: boolean;
  loadedBookId: number | null;
  focusStage: string | null;
  approvingStage: string | null;
  refresh: () => Promise<void>;
  approveStage: (stage: string) => Promise<boolean>;
  setFocusStage: (stage: string | null) => void;
}

function resolveBookId(): number | null {
  const { activeBookId } = useBookContextStore.getState();
  const { books } = useManuscriptStore.getState();
  return resolveActiveBook(books, activeBookId)?.id ?? null;
}

export const useIntelPipelineStore = create<IntelPipelineStoreState>()((set, get) => ({
  data: null,
  error: null,
  loading: false,
  loadedBookId: null,
  focusStage: null,
  approvingStage: null,

  refresh: async () => {
    const bookId = resolveBookId();
    if (!bookId) {
      set({ data: null, error: null, loading: false, loadedBookId: null });
      return;
    }
    set({ loading: true });
    try {
      const p = await intelPipelineStatus({ book_id: bookId });
      set({
        data: { book_id: p.book_id, book_title: p.book_title, stages: p.stages, summary: p.summary },
        error: null,
        loading: false,
        loadedBookId: bookId,
      });
    } catch (e) {
      const mapped = mapError(e);
      // Fail-closed: keep the last good data, but surface the honest error
      // so no surface downstream can render success over a dead pipeline.
      set({ error: { code: mapped.code, message: mapped.detail || mapped.copy.body }, loading: false });
    }
  },

  approveStage: async (stage) => {
    const { approvingStage, data } = get();
    if (approvingStage) return false; // a gate can only be signed once at a time
    const bookId = resolveBookId();
    if (!bookId) return false;
    const label = data?.stages.find((s) => s.stage === stage)?.label ?? stage;
    set({ approvingStage: stage });
    try {
      await intelStagePass({ book_id: bookId, stage });
      toast('info', `${label} approved`);
      await get().refresh();
      return true;
    } catch (e) {
      const mapped = mapError(e);
      set({ error: { code: mapped.code, message: mapped.detail || mapped.copy.body } });
      await get().refresh();
      return false;
    } finally {
      set({ approvingStage: null });
    }
  },

  setFocusStage: (stage) => set({ focusStage: stage }),
}));

/** React binding: subscribes a component to the shared status and triggers
 *  the refresh on book change (the same trigger PipelineStudio used). */
export function useIntelPipeline() {
  const state = useIntelPipelineStore();
  const activeBookId = useBookContextStore((s) => s.activeBookId);
  const books = useManuscriptStore((s) => s.books);
  const bookId = resolveActiveBook(books, activeBookId)?.id ?? null;

  useEffect(() => {
    void state.refresh();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [bookId]);

  return state;
}
