// AUTHR_OS — reader/editor preferences, persisted to localStorage.

import { create } from 'zustand';
import { persist } from 'zustand/middleware';

export type AppTheme = 'dark' | 'midnight' | 'sepia';

/** ADR-2 (Phase 1): two execution drivers over the one engine.
 *  'guided' is pull-never-push (out-of-the-box); 'autonomous' runs the
 *  pipeline assisted, but owner gates still apply (v1.8 has no unattended
 *  background loop). The toggle is reversible by design — switching mutates
 *  no project data, only this preference. */
export type ExecutionDriver = 'guided' | 'autonomous';

interface SettingsState {
  theme: AppTheme;
  fontSize: number;
  typewriterMode: boolean;
  driver: ExecutionDriver;
  setTheme: (theme: AppTheme) => void;
  setFontSize: (size: number) => void;
  setTypewriterMode: (on: boolean) => void;
  setDriver: (driver: ExecutionDriver) => void;
}

export const useSettingsStore = create<SettingsState>()(
  persist(
    (set) => ({
      theme: 'dark',
      fontSize: 16,
      typewriterMode: false,
      driver: 'guided',
      setTheme: (theme) => set({ theme }),
      setFontSize: (fontSize) => set({ fontSize: Math.min(24, Math.max(12, fontSize)) }),
      setTypewriterMode: (typewriterMode) => set({ typewriterMode }),
      setDriver: (driver) => set({ driver }),
    }),
    { name: 'authr_os.settings' },
  ),
);
