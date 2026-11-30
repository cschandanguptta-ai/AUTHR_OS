// AUTHR_OS — DriverToggle: the reversible execution-driver switch (Phase 1, P1.1).
//
// One persisted setting ('pipeline.driver' preference, carried by the
// settings store's existing localStorage persistence — the provider settings
// schema is strictly typed, so the plan's documented fallback applies and no
// command is added and no contract version changes).
//
// The toggle is always enabled and confirms nothing: switching modes mutates
// no project data, only this preference — it must feel reversible because it
// is. Guided wears the teal token, Autonomous the blue one.

import { Settings2 } from 'lucide-react';
import { useSettingsStore, type ExecutionDriver } from '../../stores/settingsStore';
import { cn } from '../../lib/utils';

const OPTIONS: Array<{ id: ExecutionDriver; label: string; hint: string }> = [
  { id: 'guided', label: 'Guided', hint: 'Pull-never-push — nothing runs without your click' },
  { id: 'autonomous', label: 'Autonomous', hint: 'Assisted run-through — owner gates still apply' },
];

export function DriverToggle() {
  const driver = useSettingsStore((s) => s.driver);
  const setDriver = useSettingsStore((s) => s.setDriver);

  return (
    <div
      role="radiogroup"
      aria-label="Execution driver"
      data-testid="driver-toggle"
      className="hidden md:flex items-center gap-0.5 rounded-lg border border-line bg-panel2 p-0.5"
    >
      <Settings2 size={12} className="text-mut ml-1.5 mr-0.5 shrink-0" aria-hidden="true" />
      {OPTIONS.map((o) => {
        const active = driver === o.id;
        return (
          <button
            key={o.id}
            type="button"
            role="radio"
            aria-checked={active}
            data-testid={`driver-${o.id}`}
            title={`${o.label} — ${o.hint}`}
            onClick={() => setDriver(o.id)}
            className={cn(
              'px-2 py-1 rounded-md text-2xs font-medium transition-colors whitespace-nowrap',
              active && o.id === 'guided' && 'bg-teal-500/15 text-teal-300 border border-teal-500/40',
              active && o.id === 'autonomous' && 'bg-sky-500/15 text-sky-300 border border-sky-500/40',
              !active && 'text-mut hover:text-ink border border-transparent',
            )}
          >
            {o.label}
          </button>
        );
      })}
    </div>
  );
}
