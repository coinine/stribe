import React from 'react';
import type { AppRole, AppVisibility, GlobalRole, Platform } from '../types/api';
import { useI18n } from '../lib/i18n';

/** Custom geometric Stribe emblem — layered precision distribution bars. */
export function StribeLogoMark({ className = 'w-6 h-6' }: { className?: string }) {
  return (
    <svg
      viewBox="0 0 32 32"
      fill="none"
      aria-hidden="true"
      className={className}
    >
      <rect width="32" height="32" rx="7" fill="currentColor" className="text-slate-900 dark:text-slate-100" />
      <path
        d="M8.5 10.5H23.5L19.75 14.25H8.5V10.5Z"
        fill="var(--st-brand-mark)"
      />
      <path
        d="M8.5 16H21L17.25 19.75H8.5V16Z"
        fill="var(--st-brand-mark)"
        fillOpacity="0.86"
      />
      <path
        d="M8.5 21.5H16.5L13.5 24.5H8.5V21.5Z"
        fill="var(--st-cobalt)"
      />
    </svg>
  );
}

/** Crisp custom Android robot-head vector glyph. */
export function AndroidGlyph({ className = 'w-4 h-4' }: { className?: string }) {
  return (
    <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" className={className}>
      <path d="M16.61 7.64l1.42-2.46a.55.55 0 0 0-.2-.75.55.55 0 0 0-.75.2l-1.45 2.51A9.2 9.2 0 0 0 12 6.4a9.2 9.2 0 0 0-3.63.74L6.92 4.63a.55.55 0 0 0-.75-.2.55.55 0 0 0-.2.75l1.42 2.46C4.76 9.1 3.06 11.77 3 15h18c-.06-3.23-1.76-5.9-4.39-7.36ZM8.75 12.6a1.1 1.1 0 1 1 0-2.2 1.1 1.1 0 0 1 0 2.2Zm6.5 0a1.1 1.1 0 1 1 0-2.2 1.1 1.1 0 0 1 0 2.2Z" />
      <rect x="4" y="16.5" width="16" height="2" rx="1" />
    </svg>
  );
}

/** Crisp custom Apple / iOS vector glyph. */
export function AppleGlyph({ className = 'w-4 h-4' }: { className?: string }) {
  return (
    <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" className={className}>
      <path d="M16.54 12.56c-.03-2.36 1.93-3.5 2.02-3.56-1.1-1.61-2.81-1.83-3.42-1.85-1.45-.15-2.84.86-3.58.86-.75 0-1.89-.84-3.12-.82-1.6.02-3.09.94-3.91 2.38-1.68 2.91-.43 7.21 1.2 9.57.8 1.16 1.75 2.45 3 2.4 1.21-.05 1.66-.78 3.12-.78 1.46 0 1.87.78 3.14.75 1.3-.02 2.12-1.17 2.91-2.33.92-1.34 1.3-2.64 1.32-2.71-.03-.01-2.55-.98-2.58-3.91ZM14.2 5.66c.66-.8 1.1-1.91.98-3.02-.95.04-2.1.63-2.78 1.43-.61.71-1.15 1.84-1 2.93 1.06.08 2.14-.54 2.8-1.34Z" />
    </svg>
  );
}

/** Crisp custom HarmonyOS orbital ring & horizon vector glyph. */
export function HarmonyGlyph({ className = 'w-4 h-4' }: { className?: string }) {
  return (
    <svg viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <circle cx="12" cy="10.5" r="5.5" stroke="currentColor" strokeWidth="2.1" />
      <path
        d="M5.5 18.75C7.4 17.5 9.65 16.9 12 16.9C14.35 16.9 16.6 17.5 18.5 18.75"
        stroke="currentColor"
        strokeWidth="2.1"
        strokeLinecap="round"
      />
      <circle cx="12" cy="10.5" r="1.75" fill="currentColor" />
    </svg>
  );
}

export function PlatformGlyph({
  platform,
  className = 'w-3.5 h-3.5',
}: {
  platform: Platform;
  className?: string;
}) {
  switch (platform) {
    case 'android':
      return <AndroidGlyph className={className} />;
    case 'ios':
      return <AppleGlyph className={className} />;
    case 'harmony':
      return <HarmonyGlyph className={className} />;
  }
}

const PLATFORM_STYLE: Record<Platform, string> = {
  android:
    'bg-emerald-500/10 text-emerald-800 dark:text-emerald-300 border-emerald-600/20 dark:border-emerald-400/25',
  ios: 'bg-slate-900/6 text-slate-800 dark:bg-slate-100/10 dark:text-slate-200 border-slate-500/25',
  harmony:
    'bg-blue-600/10 text-blue-800 dark:text-blue-300 border-blue-600/25 dark:border-blue-400/25',
};

export function PlatformBadge({
  platform,
  compact = false,
}: {
  platform: Platform;
  compact?: boolean;
}) {
  const { t } = useI18n();
  const label =
    platform === 'harmony'
      ? compact
        ? t('platform.harmonyShort')
        : t('platform.harmony')
      : t(`platform.${platform}`);
  return (
    <span
      className={`inline-flex items-center gap-1.5 px-2 py-0.5 text-xs font-medium rounded-md border ${PLATFORM_STYLE[platform]}`}
    >
      <PlatformGlyph platform={platform} className="w-3.5 h-3.5 shrink-0" />
      <span>{label}</span>
    </span>
  );
}

export function VisibilityBadge({ visibility }: { visibility: AppVisibility }) {
  const { t } = useI18n();
  const cls =
    visibility === 'public_link'
      ? 'bg-emerald-500/10 text-emerald-800 dark:text-emerald-300 border-emerald-600/20'
      : visibility === 'password'
        ? 'bg-amber-500/12 text-amber-900 dark:text-amber-300 border-amber-600/25'
        : 'bg-slate-500/12 text-slate-700 dark:text-slate-300 border-slate-500/25';

  return (
    <span className={`inline-flex items-center px-2 py-0.5 text-xs font-medium rounded-md border ${cls}`}>
      {t(`visibility.${visibility}`)}
    </span>
  );
}

export function RoleBadge({ role, kind = 'global' }: { role: GlobalRole | AppRole; kind?: 'global' | 'app' }) {
  const { t } = useI18n();
  const isElevated = role === 'admin' || role === 'owner';
  const isMaintainer = role === 'maintainer';
  const cls = isElevated
    ? 'bg-orange-600/12 text-orange-900 dark:text-orange-300 border-orange-600/25'
    : isMaintainer
      ? 'bg-blue-600/10 text-blue-800 dark:text-blue-300 border-blue-600/25'
      : 'bg-slate-500/10 text-slate-700 dark:text-slate-300 border-slate-500/20';

  const label =
    kind === 'global'
      ? t(`role.${role as GlobalRole}`)
      : t(`appRole.${role as AppRole}`);

  return (
    <span className={`inline-flex items-center px-2 py-0.5 text-xs font-medium rounded-md border ${cls}`}>
      {label}
    </span>
  );
}

/** App icon tile with graceful geometric initial fallback when icon_key is absent or fails to load. */
export function AppIconTile({
  name,
  iconUrl,
  size = 'md',
}: {
  name: string;
  iconUrl?: string | null;
  size?: 'sm' | 'md' | 'lg';
}) {
  const [failed, setFailed] = React.useState(false);

  React.useEffect(() => {
    setFailed(false);
  }, [iconUrl]);

  const dim =
    size === 'sm'
      ? 'w-8 h-8 rounded-lg text-xs'
      : size === 'lg'
        ? 'w-14 h-14 rounded-2xl text-xl'
        : 'w-10 h-10 rounded-xl text-sm';

  if (iconUrl && !failed) {
    return (
      <img
        src={iconUrl}
        alt={name}
        onError={() => setFailed(true)}
        className={`${dim} object-cover border border-[var(--st-border)] bg-[var(--st-subtle)] shrink-0`}
      />
    );
  }

  const initial = (name.trim().slice(0, 1) || 'S').toUpperCase();
  return (
    <div
      aria-hidden="true"
      className={`${dim} shrink-0 flex items-center justify-center font-semibold border border-[var(--st-border)] bg-[var(--st-brand-soft)] text-[var(--st-brand-soft-ink)] select-none`}
    >
      {initial}
    </div>
  );
}
