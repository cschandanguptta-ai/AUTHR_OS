// CraftStudio — v1.3 studio: project formats, bestseller style personas,
// plot-arc beat scaffolding and the KDP storefront packaging panel.
// All craft knowledge comes from the offline `craft_catalog`; nothing here
// calls the network.

import { useEffect, useMemo, useRef, useState } from 'react';
import {
  BookTemplate,
  CheckCircle2,
  ClipboardList,
  HeartPulse,
  Package,
  PenTool,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  TriangleAlert,
} from 'lucide-react';
import { StudioShell } from '../shared/StudioShell';
import { EmptyState } from '../shared/EmptyState';
import { ConfirmDialog } from '../shared/ConfirmDialog';
import { useManuscriptStore } from '../../stores/manuscriptStore';
import { useBookContextStore, resolveActiveBook } from '../../stores/bookContextStore';
import { useWorkspaceStore } from '../../stores/workspaceStore';
import {
  bookUpdate,
  craftApply,
  craftCatalog,
  craftProgress,
  craftRetentionCheck,
  craftRetentionReport,
  craftRetentionWorksheet,
  craftScaffold,
  kdpCheck,
  kdpPackage,
  type CatalogEntry,
  type CraftProgressResult,
  type KdpCheckResult,
  type RetentionPhase,
} from '../../ipc/api';
import { btnPrimary, inputClass } from '../layout/Modal';
import { cn } from '../../lib/utils';
import { toast, toastError } from '../../stores/uiStore';

/** Phase 1 (P1.4) — the four chapter-length presets (gap row 5). */
const PRESET_TARGETS = [1500, 2000, 3000, 5000];

function Select<T extends CatalogEntry>(props: {
  label: string;
  entries: T[];
  value: string;
  onChange: (id: string) => void;
}) {
  return (
    <label className="grid gap-1">
      <span className="text-2xs text-mut uppercase tracking-wide">{props.label}</span>
      <select
        className={cn(inputClass, 'text-xs')}
        value={props.value}
        onChange={(e) => props.onChange(e.target.value)}
      >
        {props.entries.map((e) => (
          <option key={e.id} value={e.id}>
            {e.label}
          </option>
        ))}
      </select>
    </label>
  );
}

export function CraftStudio() {
  const books = useManuscriptStore((s) => s.books);
  const chapters = useManuscriptStore((s) => s.chapters);
  const loadBooks = useManuscriptStore((s) => s.loadBooks);
  const loadChapters = useManuscriptStore((s) => s.loadChapters);
  // R-13: follow the global book-context chip instead of always books[0].
  const activeBookId = useBookContextStore((s) => s.activeBookId);
  const book = resolveActiveBook(books, activeBookId);
  const [sweepConfirm, setSweepConfirm] = useState(false);
  // R-14: the KDP panel's SELL address — Publish studio (and the dashboard)
  // link here with arm:'publish'; the intent scrolls + focuses the panel.
  const kdpRef = useRef<HTMLDivElement>(null);
  const [kdpFlash, setKdpFlash] = useState(false);

  const [catalog, setCatalog] = useState<{
    formats: CatalogEntry[];
    personas: CatalogEntry[];
    arcs: CatalogEntry[];
  }>({ formats: [], personas: [], arcs: [] });

  const [formatId, setFormatId] = useState('NOVEL');
  const [arcId, setArcId] = useState('SAVE_THE_CAT');
  const [personaId, setPersonaId] = useState('EDGE_THRILLER');
  const [adoptDefaults, setAdoptDefaults] = useState(false);
  const [chapterCount, setChapterCount] = useState(25);
  const [overwrite, setOverwrite] = useState(false);
  const [busy, setBusy] = useState(false);
  // Phase 1 (P1.4): chapter-length presets — the numeric field mirrors the
  // book's target; the save writes book_update target_word_count and nothing
  // else, so no craft artifact is regenerated as a side effect.
  const [targetInput, setTargetInput] = useState('');
  const [savingTarget, setSavingTarget] = useState(false);
  const [progress, setProgress] = useState<CraftProgressResult | null>(null);
  const [personaQuery, setPersonaQuery] = useState('');

  // KDP panel state
  const [price, setPrice] = useState('4.99');
  const [keywords, setKeywords] = useState('');
  const [categories, setCategories] = useState('');
  const [description, setDescription] = useState('');
  const [aiDisclosure, setAiDisclosure] = useState(false);
  const [checkResult, setCheckResult] = useState<KdpCheckResult | null>(null);
  const [packageResult, setPackageResult] = useState<string | null>(null);

  // R-18: client-side KDP limits — ≤7 keywords × ≤50 chars, ≤2 categories.
  // Counters are always visible; an over-limit state blocks the package build
  // with an inline reason (the backend check still runs independently).
  const kwList = useMemo(
    () => keywords.split(',').map((s) => s.trim()).filter(Boolean),
    [keywords],
  );
  const kwOverlong = kwList.filter((k) => k.length > 50).length;
  const catList = useMemo(
    () => categories.split(',').map((s) => s.trim()).filter(Boolean),
    [categories],
  );
  const kdpInvalid =
    kwList.length > 7 || kwOverlong > 0 || catList.length > 2;
  const kdpInvalidReason =
    kwList.length > 7
      ? `KDP allows at most 7 keywords — ${kwList.length} entered`
      : kwOverlong > 0
        ? `${kwOverlong} keyword${kwOverlong === 1 ? '' : 's'} over the 50-character limit`
        : catList.length > 2
          ? 'KDP allows at most 2 categories'
          : null;

  // Retention QC (SFB-2.0) panel state — v1.4
  const QC_LABELS: Array<[string, string, boolean]> = [
    ['opening_attention', 'Opening attention', false],
    ['narrative_objective', 'Narrative objective', true],
    ['conflict_progression', 'Conflict & tension', false],
    ['character_development', 'Character development', false],
    ['plot_advancement', 'Plot advancement', false],
    ['chapter_payoff', 'Meaningful payoff', true],
    ['ending_pull', 'Ending pull', false],
  ];
  const ENDING_IDS = [
    'danger', 'emotional_revelation', 'mystery_discovery',
    'irreversible_choice', 'reversal', 'anticipation',
  ];
  const [rtChapter, setRtChapter] = useState(1);
  const [rtScores, setRtScores] = useState<number[]>([0, 0, 0, 0, 0, 0, 0]);
  const [rtEnding, setRtEnding] = useState('');
  const [rtNotes, setRtNotes] = useState('');
  const [rtWorksheet, setRtWorksheet] = useState<Awaited<ReturnType<typeof craftRetentionWorksheet>> | null>(null);
  const [rtReport, setRtReport] = useState<Awaited<ReturnType<typeof craftRetentionReport>> | null>(null);
  const [rtLast, setRtLast] = useState<Awaited<ReturnType<typeof craftRetentionCheck>> | null>(null);

  useEffect(() => {
    void loadBooks();
    void loadChapters();
    void craftCatalog()
      .then((c) => {
        setCatalog({
          formats: c.formats ?? [],
          personas: c.personas ?? [],
          arcs: c.arcs ?? [],
        });
      })
      .catch((err) => toastError('Could not load the craft catalog', err));

    // Consume a publish intent (R-07/R-14): land directly on the KDP panel.
    const intent = useWorkspaceStore.getState().consumeIntent('craft');
    if (intent?.arm === 'publish') {
      // Wait a frame so the studio body is mounted before scrolling.
      requestAnimationFrame(() => {
        kdpRef.current?.scrollIntoView({ behavior: 'smooth', block: 'start' });
        setKdpFlash(true);
        window.setTimeout(() => setKdpFlash(false), 2400);
      });
    }
  }, [loadBooks, loadChapters]);

  useEffect(() => {
    if (!book) return;
    setDescription(book.marketing_copy || '');
    setTargetInput(book.target_word_count ? String(book.target_word_count) : '');
    void craftProgress({ book_id: book.id })
      .then(setProgress)
      .catch(() => setProgress(null));
    void craftRetentionReport({ book_id: book.id })
      .then(setRtReport)
      .catch(() => setRtReport(null));
  }, [book]);

  /** Phase 1 (P1.4): persist a words-per-chapter target through the existing
n   *  book_update command. Numeric override validated client-side (200 to
n   *  500,000); the command is the only call — no craft apply, no scaffold,
   *  no KDP artifact is regenerated. */
  const applyChapterTarget = async (words: number) => {
    if (!book) return;
    setSavingTarget(true);
    try {
      await bookUpdate({ id: book.id, target_word_count: words });
      await loadBooks();
      setTargetInput(String(words));
      toast('info', `Chapter length set — ${words.toLocaleString('en-US')} words per chapter`);
    } catch (e) {
      toastError('chapter target', e);
    } finally {
      setSavingTarget(false);
    }
  };

  const personaList = useMemo(() => {
    const q = personaQuery.trim().toLowerCase();
    if (!q) return catalog.personas;
    return catalog.personas.filter(
      (p) =>
        p.label.toLowerCase().includes(q) ||
        (p.family ?? '').toLowerCase().includes(q) ||
        p.id.toLowerCase().includes(q),
    );
  }, [catalog.personas, personaQuery]);

  const selectedPersona = useMemo(
    () => catalog.personas.find((p) => p.id === personaId),
    [catalog.personas, personaId],
  );
  const selectedArc = useMemo(
    () => catalog.arcs.find((a) => a.id === arcId),
    [catalog.arcs, arcId],
  );

  const apply = async () => {
    if (!book) return;
    setBusy(true);
    try {
      await craftApply({
        book_id: book.id,
        format_id: formatId,
        plot_arc_id: arcId,
        style_persona_id: personaId,
        adopt_defaults: adoptDefaults,
      });
      toast('success', 'Craft applied', `${formatId} · ${arcId} · ${personaId}`);
      await loadBooks();
      setProgress(await craftProgress({ book_id: book.id }));
    } catch (err) {
      toastError('Could not apply the craft preset', err);
    } finally {
      setBusy(false);
    }
  };

  const scaffold = async () => {
    if (!book) return;
    // Guard (R-06): overwriting synopses destroys written ones — confirm first.
    if (overwrite) {
      const written = chapters.some((c) => c.book_id === book.id && c.synopsis.trim().length > 0);
      if (written) {
        setSweepConfirm(true);
        return;
      }
    }
    await runScaffold();
  };

  const runScaffold = async () => {
    if (!book) return;
    setBusy(true);
    try {
      const res = await craftScaffold({
        book_id: book.id,
        plot_arc_id: arcId,
        chapter_count: chapterCount,
        overwrite_synopsis: overwrite,
      });
      toast(
        'success',
        'Beat scaffold mapped',
        `${res.created} created · ${res.mapped} mapped onto ${res.beats_total} beats`,
      );
      await loadBooks();
      setProgress(await craftProgress({ book_id: book.id }));
    } catch (err) {
      toastError('Scaffold failed', err);
    } finally {
      setBusy(false);
    }
  };

  const runCheck = async () => {
    if (!book) return;
    try {
      const res = await kdpCheck({ book_id: book.id, price_usd: Number(price) || 4.99 });
      setCheckResult(res);
    } catch (err) {
      toastError('Compliance check failed', err);
    }
  };

  const buildPackage = async () => {
    if (!book) return;
    setBusy(true);
    try {
      const res = await kdpPackage({
        book_id: book.id,
        price_usd: Number(price) || 4.99,
        keywords: keywords.split(',').map((s) => s.trim()).filter(Boolean),
        categories: categories.split(',').map((s) => s.trim()).filter(Boolean),
        description: description.trim() || book.marketing_copy,
        ai_disclosure: aiDisclosure,
        isbn: book.isbn || undefined,
      });
      setPackageResult(
        `${res.package_dir} — ${res.files.map((f) => f.name).join(', ')}`,
      );
      toast('success', 'KDP package written', res.package_dir);
      setCheckResult(await kdpCheck({ book_id: book.id, price_usd: Number(price) || 4.99 }));
    } catch (err) {
      toastError('Package build failed', err);
    } finally {
      setBusy(false);
    }
  };

  const loadWorksheet = async () => {
    if (!book) return;
    try {
      setRtWorksheet(await craftRetentionWorksheet({ book_id: book.id, chapter_number: rtChapter }));
    } catch (err) {
      toastError('Could not load the worksheet', err);
    }
  };

  const saveQc = async () => {
    if (!book) return;
    setBusy(true);
    try {
      const res = await craftRetentionCheck({
        book_id: book.id,
        chapter_number: rtChapter,
        scores: rtScores,
        ending_type: rtEnding || undefined,
        notes: rtNotes || undefined,
      });
      setRtLast(res);
      setRtReport(await craftRetentionReport({ book_id: book.id }));
      toast(
        'success',
        `QC saved: ${res.qc.total}/14 · ${res.qc.band}`,
        res.qc.revision_required ? `zero-flag: ${res.qc.zero_flags.join(', ')}` : 'no revision flags',
      );
    } catch (err) {
      toastError('QC save failed', err);
    } finally {
      setBusy(false);
    }
  };

  const phaseChip = (p: RetentionPhase | undefined) =>
    p ? `ch ${p.chapter_number} · ${p.phase_label} (${p.step_in_phase}/${p.phase_span}) · cycle ${p.cycle}` : '—';

  if (!book) {
    return (
      <StudioShell icon={PenTool} title="Craft Studio" subtitle="Formats · personas · plot arcs · KDP packaging">
        <EmptyState
          icon={PenTool}
          title="No book in this bundle"
          hint="Craft presets attach to a book row. Create a book first."
        />
      </StudioShell>
    );
  }

  const fmt = catalog.formats.find((f) => f.id === formatId);

  return (
    <StudioShell
      icon={PenTool}
      title="Craft Studio"
      subtitle="25 formats · 37 personas · 18 arcs · retention QC · KDP packaging"
    >
      <div className="pb-10">
        <div className="px-6 pt-5 grid gap-3 max-w-4xl">
          {/* ── Craft apply ── */}
          <div className="border border-line rounded-xl bg-panel2 px-4 py-3 grid gap-2">
            <div className="flex items-center gap-2 text-xs font-semibold">
              <BookTemplate size={14} className="text-accent" /> Craft presets
              <span className="text-2xs text-mut font-normal">
                {book.title} · offline catalog
              </span>
            </div>
            <div className="grid grid-cols-3 gap-3">
              <Select label="Project format" entries={catalog.formats} value={formatId} onChange={setFormatId} />
              <Select label="Plot arc" entries={catalog.arcs} value={arcId} onChange={setArcId} />
              <Select
                label="Style persona"
                entries={personaList}
                value={personaId}
                onChange={setPersonaId}
              />
            </div>
            <input
              className={cn(inputClass, 'text-xs')}
              placeholder="Filter personas (genre, family, id)…"
              value={personaQuery}
              onChange={(e) => setPersonaQuery(e.target.value)}
            />
            {selectedPersona && (
              <p className="text-2xs text-mut leading-snug">
                <span className="text-ink font-semibold">{selectedPersona.label}</span> ·{' '}
                {selectedPersona.pov} · {selectedPersona.tense} · {selectedPersona.pacing} —{'
                '}
                {selectedPersona.directive}
              </p>
            )}
            {fmt && (
              <p className="text-2xs text-mut leading-snug">
                {fmt.label}: default {fmt.default_word_count?.toLocaleString('en-US')} words /{' '}
                {fmt.default_chapters} {fmt.unit} — {fmt.kdp_note}
              </p>
            )}
            <div className="flex items-center gap-4 flex-wrap">
              <label className="flex items-center gap-1.5 text-2xs text-mut">
                <input
                  type="checkbox"
                  checked={adoptDefaults}
                  onChange={(e) => setAdoptDefaults(e.target.checked)}
                />
                adopt format defaults as targets
              </label>
              <button
                type="button"
                onClick={() => void apply()}
                disabled={busy}
                className={cn(btnPrimary, 'text-2xs px-3 py-1.5 flex items-center gap-1.5')}
              >
                <Sparkles size={12} /> {busy ? 'Working…' : 'Apply craft'}
              </button>
              {progress && (
                <span className="text-2xs font-mono text-mut">
                  arc: {progress.arc_label ?? progress.plot_arc_id} · persona:{' '}
                  {progress.style_persona_id}
                </span>
              )}
            </div>
            {/* Phase 1 (P1.4): chapter-length presets. Per-chapter defaults
                continue to come from the craft format catalog; these pills
                set the book's target through book_update only. */}
            <div className="flex items-center gap-2 flex-wrap border-t border-line/60 pt-2.5" data-testid="chapter-length-presets">
              <span className="text-2xs text-mut uppercase tracking-wide">Chapter length</span>
              {PRESET_TARGETS.map((w) => {
                const active = book.target_word_count === w;
                return (
                  <button
                    key={w}
                    type="button"
                    disabled={savingTarget}
                    data-testid={`chapter-preset-${w}`}
                    title={`Set about ${w.toLocaleString('en-US')} words per chapter`}
                    onClick={() => void applyChapterTarget(w)}
                    className={cn(
                      'px-2 py-0.5 rounded-md text-2xs border transition-colors',
                      active
                        ? 'border-accent/50 bg-accent/10 text-accent font-medium'
                        : 'border-line bg-panel2 text-mut hover:text-ink hover:bg-panel3',
                    )}
                  >
                    {w.toLocaleString('en-US')}
                  </button>
                );
              })}
              <input
                className={cn(inputClass, 'text-xs w-24')}
                value={targetInput}
                onChange={(e) => setTargetInput(e.target.value.replace(/[^0-9]/g, ''))}
                inputMode="numeric"
                placeholder="custom"
                aria-label="Custom words per chapter"
              />
              <button
                type="button"
                disabled={savingTarget}
                data-testid="chapter-target-apply"
                title="Persist the custom words-per-chapter target (200 – 500,000)"
                onClick={() => {
                  const v = Number(targetInput);
                  if (!Number.isFinite(v) || v < 200 || v > 500000) {
                    toast('error', 'Words per chapter must be between 200 and 500,000');
                    return;
                  }
                  void applyChapterTarget(v);
                }}
                className={cn(btnPrimary, 'text-2xs px-2.5 py-1')}
              >
                {savingTarget ? 'Saving…' : 'Set'}
              </button>
            </div>
          </div>

          {/* ── Scaffold ── */}
          <div className="border border-line rounded-xl bg-panel2 px-4 py-3 grid gap-2">
            <div className="flex items-center gap-2 text-xs font-semibold">
              <RefreshCw size={14} className="text-accent" /> Beat scaffolding
              <span className="text-2xs text-mut font-normal">
                {selectedArc ? `${selectedArc.beats?.length ?? 0} beats` : '—'} ·{' '}
                {selectedArc?.lineage ?? ''}
              </span>
            </div>
            <div className="flex items-end gap-3 flex-wrap">
              <label className="grid gap-1">
                <span className="text-2xs text-mut uppercase tracking-wide">Chapters</span>
                <input
                  type="number"
                  min={1}
                  max={500}
                  className={cn(inputClass, 'w-24 text-xs')}
                  value={chapterCount}
                  onChange={(e) => setChapterCount(Number(e.target.value) || 1)}
                />
              </label>
              <label className="flex items-center gap-1.5 text-2xs text-mut pb-2">
                <input
                  type="checkbox"
                  checked={overwrite}
                  onChange={(e) => setOverwrite(e.target.checked)}
                />
                overwrite existing synopses
              </label>
              <button
                type="button"
                onClick={() => void scaffold()}
                disabled={busy}
                className={cn(btnPrimary, 'text-2xs px-3 py-1.5')}
              >
                {busy ? 'Working…' : 'Scaffold chapters'}
              </button>
            </div>
            {progress && (
              <div className="grid gap-1">
                <div className="flex items-center gap-2 text-2xs text-mut">
                  <span className="font-mono">
                    {progress.covered_beats}/{progress.total_beats} beats started
                  </span>
                  <div className="flex-1 h-1.5 rounded-full bg-panel3 overflow-hidden">
                    <div
                      className="h-full bg-accent"
                      style={{ width: `${Math.min(100, progress.coverage_pct)}%` }}
                    />
                  </div>
                  <span className="font-mono">
                    {progress.total_words.toLocaleString('en-US')} /{' '}
                    {progress.target_words.toLocaleString('en-US')} words ·{' '}
                    {progress.unresolved_threads} open threads
                  </span>
                </div>
                <div className="grid grid-cols-2 md:grid-cols-3 gap-1">
                  {progress.beats.map((b) => (
                    <div
                      key={b.beat_id}
                      title={b.guidance}
                      className={cn(
                        'text-2xs px-2 py-1 rounded border truncate',
                        b.chapters.length > 0
                          ? b.started
                            ? 'border-emerald-500/40 bg-emerald-500/10 text-ok'
                            : 'border-line text-mut'
                          : 'border-line/50 text-mut/50',
                      )}
                    >
                      {b.beat_label}
                      {b.chapters.length > 0 && ` → ch ${b.chapters.map((c) => c.chapter_number).join(',')}`}
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>

          {/* ── Retention QC (SFB-2.0) ── */}
          <div className="border border-line rounded-xl bg-panel2 px-4 py-3 grid gap-2">
            <div className="flex items-center gap-2 text-xs font-semibold">
              <HeartPulse size={14} className="text-accent" /> Retention QC · SFB-2.0
              <span className="text-2xs text-mut font-normal">
                seven-beat chapters · ending rotation · micro-arc phases · cadence
              </span>
            </div>
            {rtReport && (
              <div className="flex items-center gap-2 flex-wrap text-2xs font-mono text-mut">
                <span
                  title="Serialization cadence: reserve = drafted-not-published chapters, published = shipped episodes, buffer ≈ weeks of runway at the current release rhythm."
                >
                  reserve {rtReport.cadence.reserve_chapters} · published{' '}
                  {rtReport.cadence.published_chapters} · buffer ≈{' '}
                  {rtReport.cadence.buffer_weeks} wk
                </span>
                <span
                  className={cn(
                    'px-1.5 py-0.5 rounded border',
                    rtReport.cadence.buffer_healthy
                      ? 'border-emerald-500/40 bg-emerald-500/10 text-ok'
                      : 'border-amber-500/40 bg-amber-500/10 text-warn',
                  )}
                  title={`buffer < 4 means fewer than four weeks of published-buffer runway remain — serialized releases outrun the draft pile${rtReport.cadence.buffer_healthy ? ' (not the case here)' : ''}. Draft or schedule ahead to rebuild the buffer.`}
                >
                  {rtReport.cadence.buffer_healthy ? 'buffer healthy' : 'buffer < 4'}
                </span>
                <span>QC {rtReport.summary.qc_scored}/{rtReport.summary.chapters_total}</span>
                {rtReport.summary.revision_required > 0 && (
                  <span className="px-1.5 py-0.5 rounded border border-rose-500/40 bg-rose-500/10 text-bad">
                    {rtReport.summary.revision_required} revision flag
                    {rtReport.summary.revision_required > 1 ? 's' : ''}
                  </span>
                )}
                <span className="text-mut/70">
                  next: {phaseChip(rtReport.summary.next_phase)}
                </span>
              </div>
            )}
            <div className="flex items-end gap-3 flex-wrap">
              <label className="grid gap-1">
                <span className="text-2xs text-mut uppercase tracking-wide">Chapter #</span>
                <input
                  type="number"
                  min={1}
                  max={999}
                  className={cn(inputClass, 'w-20 text-xs')}
                  value={rtChapter}
                  onChange={(e) => setRtChapter(Number(e.target.value) || 1)}
                />
              </label>
              <button
                type="button"
                onClick={() => void loadWorksheet()}
                className="text-2xs px-3 py-1.5 rounded-lg border border-line text-mut hover:text-ink flex items-center gap-1.5"
              >
                <ClipboardList size={12} /> Load worksheet
              </button>
              {rtWorksheet && (
                <span className="text-2xs font-mono text-mut">
                  {phaseChip(rtWorksheet.phase)}
                  {rtWorksheet.beat_stamp ? ` · beat: ${rtWorksheet.beat_stamp.beat_label}` : ''}
                  {rtWorksheet.previous_qc ? ` · prior QC ${rtWorksheet.previous_qc.total}/14` : ''}
                </span>
              )}
            </div>
            {rtWorksheet && (
              <div className="grid gap-1.5">
                {rtWorksheet.ending_rotation.suggested.length > 0 &&
                  rtWorksheet.ending_rotation.suggested.length < 6 && (
                    <div className="flex items-center gap-1.5 text-2xs text-mut flex-wrap">
                      <span>suggested endings (last-3 rotation):</span>
                      {rtWorksheet.ending_rotation.suggested.map((e) => (
                        <button
                          key={e.id}
                          type="button"
                          title={e.when}
                          onClick={() => setRtEnding(e.id)}
                          className="px-1.5 py-0.5 rounded border border-line hover:text-ink hover:border-accent"
                        >
                          {e.label}
                        </button>
                      ))}
                    </div>
                  )}
                {rtWorksheet.sections.map((s) => (
                  <details key={s.letter} className="text-2xs text-mut border border-line/60 rounded px-2 py-1">
                    <summary className="cursor-pointer text-ink font-semibold">
                      {s.letter} · {s.title}
                    </summary>
                    <p className="mt-1 leading-snug">{s.context}</p>
                    <ul className="mt-1 list-disc pl-4 leading-snug">
                      {s.prompts.map((p, i) => (
                        <li key={i}>{p}</li>
                      ))}
                    </ul>
                  </details>
                ))}
              </div>
            )}
            <div className="grid grid-cols-2 md:grid-cols-4 gap-2">
              {QC_LABELS.map(([id, label, zeroFlag], i) => (
                <label key={id} className="grid gap-1">
                  <span className={cn('text-2xs uppercase tracking-wide', zeroFlag ? 'text-ink' : 'text-mut')}>
                    {label}
                    {zeroFlag && <span className="text-bad"> ·zero=revise</span>}
                  </span>
                  <select
                    className={cn(inputClass, 'text-xs')}
                    value={rtScores[i]}
                    onChange={(e) =>
                      setRtScores(rtScores.map((s, j) => (j === i ? Number(e.target.value) : s)))
                    }
                  >
                    <option value={0}>0 — lacking</option>
                    <option value={1}>1 — partial</option>
                    <option value={2}>2 — solid</option>
                  </select>
                </label>
              ))}
              <label className="grid gap-1">
                <span className="text-2xs text-mut uppercase tracking-wide">Ending type</span>
                <select
                  className={cn(inputClass, 'text-xs')}
                  value={rtEnding}
                  onChange={(e) => setRtEnding(e.target.value)}
                >
                  <option value="">— none —</option>
                  {ENDING_IDS.map((id) => (
                    <option key={id} value={id}>
                      {id.replace(/_/g, ' ')}
                    </option>
                  ))}
                </select>
              </label>
            </div>
            <div className="flex items-center gap-3 flex-wrap">
              <input
                className={cn(inputClass, 'text-xs flex-1 min-w-[180px]')}
                placeholder="QC notes (optional, ≤2000 chars)"
                value={rtNotes}
                onChange={(e) => setRtNotes(e.target.value)}
              />
              <button
                type="button"
                onClick={() => void saveQc()}
                disabled={busy}
                className={cn(btnPrimary, 'text-2xs px-3 py-1.5 flex items-center gap-1.5')}
              >
                <HeartPulse size={12} /> {busy ? 'Working…' : 'Save chapter QC'}
              </button>
            </div>
            {rtLast && (
              <p
                className={cn(
                  'text-2xs font-mono',
                  rtLast.qc.revision_required ? 'text-warn' : 'text-mut',
                )}
              >
                ch {rtLast.chapter_number}: {rtLast.qc.total}/14 · {rtLast.qc.band} ·{' '}
                {rtLast.qc.verdict}
                {rtLast.qc.revision_required && ` — revise: ${rtLast.qc.zero_flags.join(', ')}`}
                {rtLast.next_chapter.suggested_endings.length < 6 &&
                  ` — next endings: ${rtLast.next_chapter.suggested_endings
                    .map((e) => e.id)
                    .join(', ')}`}
              </p>
            )}
          </div>

          {/* ── KDP packaging ── */}
          <div
            ref={kdpRef}
            data-testid="kdp-panel"
            className={cn(
              'border rounded-xl bg-panel2 px-4 py-3 grid gap-2 scroll-mt-4 transition-colors',
              kdpFlash ? 'border-accent/60 shadow-[0_0_0_1px_rgba(245,158,11,0.3)]' : 'border-line',
            )}
          >
            <div className="flex items-center gap-2 text-xs font-semibold">
              <Package size={14} className="text-accent" /> KDP storefront package
              <span className="text-2xs text-mut font-normal">offline royalty projection — verify rates on kdp.amazon.com</span>
            </div>
            <div className="grid grid-cols-2 md:grid-cols-4 gap-3">
              <label className="grid gap-1">
                <span className="text-2xs text-mut uppercase tracking-wide">Price (USD)</span>
                <input
                  className={cn(inputClass, 'text-xs')}
                  value={price}
                  onChange={(e) => setPrice(e.target.value)}
                />
              </label>
              <label className="grid gap-1 col-span-1 md:col-span-3">
                <span className="text-2xs text-mut uppercase tracking-wide flex items-center justify-between">
                  <span>Keywords (comma-separated, ≤50 chars each)</span>
                  <span
                    className={cn(
                      'font-mono',
                      kwList.length > 7 || kwOverlong > 0 ? 'text-bad font-semibold' : 'text-mut',
                    )}
                    data-testid="kdp-keyword-counter"
                  >
                    {kwList.length}/7
                    {kwOverlong > 0 ? ` · ${kwOverlong} over 50ch` : ''}
                  </span>
                </span>
                <input
                  className={cn(inputClass, 'text-xs')}
                  placeholder="lighthouse mystery, coastal thriller, slow burn suspense"
                  value={keywords}
                  onChange={(e) => setKeywords(e.target.value)}
                />
              </label>
              <label className="grid gap-1 md:col-span-2">
                <span className="text-2xs text-mut uppercase tracking-wide flex items-center justify-between">
                  <span>Categories</span>
                  <span
                    className={cn(
                      'font-mono',
                      catList.length > 2 ? 'text-bad font-semibold' : 'text-mut',
                    )}
                    data-testid="kdp-category-counter"
                  >
                    {catList.length}/2
                  </span>
                </span>
                <input
                  className={cn(inputClass, 'text-xs')}
                  placeholder="Fiction / Mystery & Detective / Cozy"
                  value={categories}
                  onChange={(e) => setCategories(e.target.value)}
                />
              </label>
              <label className="flex items-center gap-1.5 text-2xs text-mut pb-2">
                <input
                  type="checkbox"
                  checked={aiDisclosure}
                  onChange={(e) => setAiDisclosure(e.target.checked)}
                />
                include AI-assistance disclosure
              </label>
            </div>
            <label className="grid gap-1">
              <span className="text-2xs text-mut uppercase tracking-wide flex items-center justify-between">
                Storefront description (20–4000 chars; KDP-safe HTML enforced)
                <span className="font-mono">{description.length}</span>
              </span>
              <textarea
                className={cn(inputClass, 'min-h-[80px] text-xs leading-relaxed')}
                value={description}
                onChange={(e) => setDescription(e.target.value)}
              />
            </label>
            <div className="flex items-center gap-3 flex-wrap">
              <button
                type="button"
                onClick={() => void runCheck()}
                className="text-2xs px-3 py-1.5 rounded-lg border border-line text-mut hover:text-ink flex items-center gap-1.5"
              >
                <ShieldCheck size={12} /> Run compliance check
              </button>
              <button
                type="button"
                onClick={() => void buildPackage()}
                disabled={busy || kdpInvalid}
                title={kdpInvalidReason ?? undefined}
                className={cn(btnPrimary, 'text-2xs px-3 py-1.5 flex items-center gap-1.5')}
              >
                <Package size={12} /> {busy ? 'Working…' : 'Build KDP package'}
              </button>
              {kdpInvalid && (
                <span
                  className="text-2xs text-bad flex items-center gap-1"
                  data-testid="kdp-invalid-reason"
                >
                  <TriangleAlert size={11} /> {kdpInvalidReason}
                </span>
              )}
              {packageResult && (
                <span className="font-mono text-2xs text-mut truncate max-w-[380px]" title={packageResult}>
                  {packageResult}
                </span>
              )}
            </div>
            {checkResult && (
              <div className="grid gap-1.5 mt-1">
                <div className="flex items-center gap-2 text-2xs">
                  <span className={cn('font-mono font-bold', checkResult.pass ? 'text-ok' : 'text-warn')}>
                    readiness {checkResult.readiness_score}/100 {checkResult.pass ? '· PASS' : '· GAPS'}
                  </span>
                  <span className="font-mono text-mut">
                    est. {checkResult.est_pages} print pages
                  </span>
                </div>
                {checkResult.issues.map((i, idx) => (
                  <div
                    key={idx}
                    className={cn(
                      'text-2xs px-2 py-1 rounded border flex items-start gap-1.5',
                      i.severity === 'FAIL'
                        ? 'border-rose-500/40 bg-rose-500/10 text-bad'
                        : i.severity === 'WARN'
                          ? 'border-amber-500/40 bg-amber-500/10 text-warn'
                          : 'border-line text-mut',
                    )}
                  >
                    {i.severity === 'FAIL' ? (
                      <TriangleAlert size={11} className="mt-0.5 shrink-0" />
                    ) : (
                      <CheckCircle2 size={11} className="mt-0.5 shrink-0" />
                    )}
                    <span>
                      <b>[{i.area}]</b> {i.message}
                      {i.fix && <span className="text-mut"> — {i.fix}</span>}
                    </span>
                  </div>
                ))}
                <p className="text-2xs text-mut font-mono">
                  ebook(70%): $
                  {String(
                    (checkResult.pricing_hint as { ebook?: { tier_70?: { royalty?: number } } })
                      .ebook?.tier_70?.royalty ?? '—',
                  )}{' '}
                  · paperback: $
                  {String(
                    (checkResult.pricing_hint as { paperback?: { royalty?: number } }).paperback
                      ?.royalty ?? '—',
                  )}{' '}
                  · min list $
                  {String(
                    (checkResult.pricing_hint as { paperback?: { min_list_price?: number } })
                      .paperback?.min_list_price ?? '—',
                  )}
                </p>
              </div>
            )}
          </div>
        </div>
      </div>

      <ConfirmDialog
        open={sweepConfirm}
        title="Overwrite existing synopses?"
        body="This book already has written chapter synopses. Scaffolding with overwrite replaces every one of them with the arc's beat guidance. This cannot be undone."
        confirmLabel="Overwrite synopses"
        onConfirm={() => {
          setSweepConfirm(false);
          void runScaffold();
        }}
        onClose={() => setSweepConfirm(false)}
      />
    </StudioShell>
  );
}
