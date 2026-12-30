import { useCallback, useEffect, useState } from 'react';

export type ThemePreference = 'system' | 'light' | 'dark';
export type ResolvedTheme = 'light' | 'dark';

const STORAGE_KEY = 'stribe_theme';

function readStoredPreference(): ThemePreference {
  try {
    const val = localStorage.getItem(STORAGE_KEY);
    if (val === 'light' || val === 'dark') return val;
  } catch {
    // Ignore storage access errors in privacy-restricted environments
  }
  return 'system';
}

function getSystemTheme(): ResolvedTheme {
  if (typeof window === 'undefined' || !window.matchMedia) return 'light';
  return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
}

function resolveTheme(pref: ThemePreference, systemTheme: ResolvedTheme): ResolvedTheme {
  return pref === 'system' ? systemTheme : pref;
}

/**
 * Keep <meta name="color-scheme"> and <html> dark/light classes in sync so both
 * CSS light-dark() / :root:has(> head > meta[...]) and Tailwind dark utilities agree.
 */
export function applyThemeToDom(pref: ThemePreference): ResolvedTheme {
  const systemTheme = getSystemTheme();
  const resolved = resolveTheme(pref, systemTheme);
  if (typeof document !== 'undefined') {
    const meta = document.querySelector<HTMLMetaElement>('meta[name="color-scheme"]');
    if (meta) {
      meta.content = pref === 'system' ? 'light dark' : pref;
    }
    const root = document.documentElement;
    root.classList.toggle('dark', resolved === 'dark');
    root.classList.toggle('light', pref === 'light');
  }
  return resolved;
}

export function persistThemePreference(pref: ThemePreference): void {
  try {
    if (pref === 'system') {
      localStorage.removeItem(STORAGE_KEY);
    } else {
      localStorage.setItem(STORAGE_KEY, pref);
    }
  } catch {
    // Still apply visually even when persistence is unavailable
  }
  applyThemeToDom(pref);
  window.dispatchEvent(new CustomEvent('stribe:theme-change', { detail: pref }));
}

export function useTheme() {
  const [preference, setPreferenceState] = useState<ThemePreference>(() => readStoredPreference());
  const [systemTheme, setSystemTheme] = useState<ResolvedTheme>(() => getSystemTheme());

  const resolved: ResolvedTheme = resolveTheme(preference, systemTheme);

  useEffect(() => {
    applyThemeToDom(preference);
  }, [preference, systemTheme]);

  useEffect(() => {
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const onMediaChange = (e: MediaQueryListEvent) => {
      // Never erase a stored explicit override when OS preference changes to match it.
      setSystemTheme(e.matches ? 'dark' : 'light');
    };
    mq.addEventListener('change', onMediaChange);

    const onStorage = (e: StorageEvent) => {
      if (e.key === STORAGE_KEY || e.key === null) {
        const next = readStoredPreference();
        setPreferenceState(next);
        applyThemeToDom(next);
      }
    };
    const onLocalEvent = (e: Event) => {
      const next = (e as CustomEvent<ThemePreference>).detail ?? readStoredPreference();
      setPreferenceState(next);
    };

    window.addEventListener('storage', onStorage);
    window.addEventListener('stribe:theme-change', onLocalEvent);
    return () => {
      mq.removeEventListener('change', onMediaChange);
      window.removeEventListener('storage', onStorage);
      window.removeEventListener('stribe:theme-change', onLocalEvent);
    };
  }, []);

  const setPreference = useCallback((next: ThemePreference) => {
    setPreferenceState(next);
    persistThemePreference(next);
  }, []);

  /**
   * Two-state quick toggle for compact header controls (per modern-web-guidance `dark-mode-toggle`):
   * Picks opposite of currently rendered scheme; if that matches system, removes override to follow OS.
   */
  const toggleCompact = useCallback(() => {
    const currentSys = getSystemTheme();
    const currentResolved = resolveTheme(preference, currentSys);
    const target: ResolvedTheme = currentResolved === 'dark' ? 'light' : 'dark';
    const nextPref: ThemePreference = target === currentSys ? 'system' : target;
    setPreference(nextPref);
  }, [preference, setPreference]);

  return {
    preference,
    resolved,
    systemTheme,
    setPreference,
    toggleCompact,
  };
}
