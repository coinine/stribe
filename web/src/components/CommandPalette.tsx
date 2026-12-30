import React, { useEffect, useMemo, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import {
  AppWindow,
  Bot,
  KeyRound,
  LayoutDashboard,
  Link2,
  Search,
  UserCog,
  Users,
} from 'lucide-react';
import { ModalDialog } from './ModalDialog';
import { AppIconTile } from './BrandMarks';
import { api } from '../lib/api';
import { useI18n } from '../lib/i18n';
import { useNavigate } from '../lib/router';
import type { User } from '../types/api';

interface CommandPaletteProps {
  open: boolean;
  onClose: () => void;
  user: User;
}

export function CommandPalette({ open, onClose, user }: CommandPaletteProps) {
  const { t } = useI18n();
  const navigate = useNavigate();
  const [query, setQuery] = useState('');

  const { data: appsData } = useQuery({
    queryKey: ['apps'],
    queryFn: api.listApps,
    enabled: open,
    staleTime: 30_000,
  });

  useEffect(() => {
    if (!open) setQuery('');
  }, [open]);

  const pages = useMemo(() => {
    const base = [
      { to: '/', label: t('nav.overview'), icon: LayoutDashboard },
      { to: '/apps', label: t('nav.apps'), icon: AppWindow },
      { to: '/short-links', label: t('nav.shortLinks'), icon: Link2 },
      { to: '/tokens', label: t('nav.tokens'), icon: KeyRound },
      { to: '/ai', label: t('nav.ai'), icon: Bot },
      { to: '/account', label: t('nav.account'), icon: UserCog },
    ];
    if (user.role === 'admin') {
      base.splice(5, 0, { to: '/users', label: t('nav.users'), icon: Users });
    }
    return base;
  }, [t, user.role]);

  const q = query.trim().toLowerCase();

  const filteredPages = useMemo(
    () => pages.filter((p) => !q || p.label.toLowerCase().includes(q) || p.to.includes(q)),
    [pages, q],
  );

  const filteredApps = useMemo(() => {
    const list = appsData?.apps ?? [];
    if (!q) return list.slice(0, 8);
    return list
      .filter(
        ({ app }) =>
          app.name.toLowerCase().includes(q) ||
          app.slug.toLowerCase().includes(q) ||
          (app.android_package_name || '').toLowerCase().includes(q) ||
          (app.ios_bundle_id || '').toLowerCase().includes(q) ||
          (app.harmony_bundle_name || '').toLowerCase().includes(q),
      )
      .slice(0, 8);
  }, [appsData, q]);

  const handleGo = (to: string) => {
    onClose();
    navigate(to);
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Enter') {
      if (filteredApps.length > 0 && q) {
        handleGo(`/apps/${filteredApps[0].app.slug}`);
      } else if (filteredPages.length > 0) {
        handleGo(filteredPages[0].to);
      } else if (filteredApps.length > 0) {
        handleGo(`/apps/${filteredApps[0].app.slug}`);
      }
    }
  };

  return (
    <ModalDialog open={open} onClose={onClose} title={t('cmd.title')} maxWidth="32rem">
      <div className="space-y-4">
        <div className="relative">
          <Search
            aria-hidden="true"
            className="w-4 h-4 text-[var(--st-ink-muted)] absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none"
          />
          <input
            type="search"
            autoFocus
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder={t('cmd.placeholder')}
            aria-label={t('cmd.placeholder')}
            className="st-input pl-9"
          />
        </div>

        <div className="space-y-3 max-h-80 overflow-y-auto pr-0.5">
          {filteredPages.length > 0 && (
            <div>
              <div className="px-2 pb-1.5 text-xs font-medium text-[var(--st-ink-muted)]">
                {t('cmd.pages')}
              </div>
              <ul className="space-y-0.5">
                {filteredPages.map((item) => {
                  const Icon = item.icon;
                  return (
                    <li key={item.to}>
                      <button
                        type="button"
                        onClick={() => handleGo(item.to)}
                        className="w-full flex items-center justify-between gap-2 px-2.5 py-2 rounded-md text-sm text-left text-[var(--st-ink)] hover:bg-[var(--st-subtle)] transition-colors cursor-pointer"
                      >
                        <span className="flex items-center gap-2.5 min-w-0">
                          <Icon className="w-4 h-4 text-[var(--st-ink-secondary)] shrink-0" />
                          <span className="truncate">{item.label}</span>
                        </span>
                        <span className="font-mono text-xs text-[var(--st-ink-muted)]">{item.to}</span>
                      </button>
                    </li>
                  );
                })}
              </ul>
            </div>
          )}

          {filteredApps.length > 0 && (
            <div>
              <div className="px-2 pb-1.5 text-xs font-medium text-[var(--st-ink-muted)]">
                {t('cmd.apps')}
              </div>
              <ul className="space-y-0.5">
                {filteredApps.map(({ app }) => (
                  <li key={app.id}>
                    <button
                      type="button"
                      onClick={() => handleGo(`/apps/${app.slug}`)}
                      className="w-full flex items-center justify-between gap-2 px-2.5 py-2 rounded-md text-sm text-left text-[var(--st-ink)] hover:bg-[var(--st-subtle)] transition-colors cursor-pointer"
                    >
                      <span className="flex items-center gap-2.5 min-w-0">
                        <AppIconTile
                          name={app.name}
                          iconUrl={app.icon_key ? `/dl/apps/${app.slug}/icon` : null}
                          size="sm"
                        />
                        <span className="truncate font-medium">{app.name}</span>
                      </span>
                      <span className="font-mono text-xs text-[var(--st-ink-muted)] shrink-0">
                        /{app.slug}
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
            </div>
          )}

          {filteredPages.length === 0 && filteredApps.length === 0 && (
            <p className="py-6 text-center text-sm text-[var(--st-ink-muted)]">{t('cmd.empty')}</p>
          )}
        </div>

        <p className="text-xs text-[var(--st-ink-muted)] border-t border-[var(--st-border)] pt-2.5">
          {t('cmd.hint')}
        </p>
      </div>
    </ModalDialog>
  );
}
