import { useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Copy, ExternalLink, Link2, Lock, Plus, QrCode, Search, Trash2 } from 'lucide-react';
import { PlatformBadge } from '../components/BrandMarks';
import { ModalDialog } from '../components/ModalDialog';
import { QrCodeModal } from '../components/QrCode';
import { DataCell, ResponsiveTable } from '../components/ResponsiveTable';
import { useToast } from '../components/Toast';
import { api } from '../lib/api';
import { copyToClipboard, formatNumber, getPublicOrigin } from '../lib/format';
import { useI18n } from '../lib/i18n';
import { Link } from '../lib/router';
import type { Platform, ShortLink, ShortLinkTargetType, User } from '../types/api';

export function ShortLinksPage({ user, publicUrl }: { user: User; publicUrl?: string }) {
  const { t, formatApiError } = useI18n();
  const { showToast } = useToast();
  const queryClient = useQueryClient();

  const [search, setSearch] = useState('');
  const [createOpen, setCreateOpen] = useState(false);
  const [qrTarget, setQrTarget] = useState<{ title: string; url: string } | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<ShortLink | null>(null);

  const [appSlug, setAppSlug] = useState('');
  const [code, setCode] = useState('');
  const [targetType, setTargetType] = useState<ShortLinkTargetType>('app');
  const [channelSlug, setChannelSlug] = useState('release');
  const [platformFilter, setPlatformFilter] = useState<Platform | ''>('');
  const [title, setTitle] = useState('');
  const [password, setPassword] = useState('');

  const { data: linksData, isLoading, error } = useQuery({
    queryKey: ['short-links'],
    queryFn: () => api.listShortLinks(),
  });

  const { data: appsData } = useQuery({
    queryKey: ['apps'],
    queryFn: api.listApps,
  });

  const appById = useMemo(
    () => new Map((appsData?.apps ?? []).map((a) => [a.app.id, a.app])),
    [appsData],
  );

  const createMut = useMutation({
    mutationFn: () =>
      api.createShortLink({
        app_slug: appSlug || appsData?.apps[0]?.app.slug || '',
        code: code.trim() || undefined,
        target_type: targetType,
        channel_slug: targetType === 'channel' ? channelSlug.trim() || 'release' : undefined,
        platform_filter: platformFilter || undefined,
        title: title.trim() || undefined,
        password: password.trim() || undefined,
      }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['short-links'] });
      queryClient.invalidateQueries({ queryKey: ['overview'] });
      setCreateOpen(false);
      setCode('');
      setTitle('');
      setPassword('');
      setPlatformFilter('');
      showToast(t('shortLinks.createBtn'), 'success');
    },
    onError: (err) => showToast(formatApiError(err), 'error'),
  });

  const toggleMut = useMutation({
    mutationFn: ({ id, is_active }: { id: string; is_active: boolean }) =>
      api.toggleShortLink(id, is_active),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ['short-links'] }),
    onError: (err) => showToast(formatApiError(err), 'error'),
  });

  const deleteMut = useMutation({
    mutationFn: (id: string) => api.deleteShortLink(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['short-links'] });
      setDeleteTarget(null);
    },
    onError: (err) => showToast(formatApiError(err), 'error'),
  });

  const origin = getPublicOrigin(publicUrl);
  const canWrite = user.role !== 'viewer';

  const filtered = useMemo(() => {
    const list = linksData?.short_links ?? [];
    const q = search.trim().toLowerCase();
    if (!q) return list;
    return list.filter((l) => {
      const app = appById.get(l.app_id);
      return (
        l.code.toLowerCase().includes(q) ||
        l.title.toLowerCase().includes(q) ||
        (app?.name || '').toLowerCase().includes(q) ||
        (app?.slug || '').toLowerCase().includes(q)
      );
    });
  }, [linksData, search, appById]);

  const copyUrl = async (url: string) => {
    const ok = await copyToClipboard(url);
    showToast(ok ? t('common.copied') : t('common.copyFailed'), ok ? 'success' : 'error');
  };

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold tracking-tight text-[var(--st-ink)]">
            {t('shortLinks.title')}
          </h1>
          <p className="mt-1 text-sm text-[var(--st-ink-secondary)] max-w-2xl">
            {t('shortLinks.subtitle')}
          </p>
        </div>
        {canWrite && (appsData?.apps.length ?? 0) > 0 && (
          <button
            type="button"
            onClick={() => {
              if (!appSlug && appsData?.apps[0]) setAppSlug(appsData.apps[0].app.slug);
              setCreateOpen(true);
            }}
            className="st-btn-primary"
          >
            <Plus className="w-4 h-4" />
            {t('shortLinks.createBtn')}
          </button>
        )}
      </div>

      <div className="relative max-w-md">
        <Search
          aria-hidden="true"
          className="w-4 h-4 text-[var(--st-ink-muted)] absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none"
        />
        <input
          type="search"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          placeholder={t('common.search')}
          aria-label={t('common.search')}
          className="st-input pl-9"
        />
      </div>

      {error ? (
        <div className="st-surface rounded-xl p-6 text-sm text-[var(--st-danger)]">
          {formatApiError(error)}
        </div>
      ) : isLoading ? (
        <div className="st-surface rounded-xl p-8 text-sm text-[var(--st-ink-muted)]">
          {t('common.loading')}
        </div>
      ) : filtered.length === 0 ? (
        <div className="st-surface rounded-xl p-10 text-center text-sm text-[var(--st-ink-muted)]">
          {t('shortLinks.empty')}
        </div>
      ) : (
        <ResponsiveTable
          caption={t('shortLinks.tableCaption')}
          headers={[
            t('shortLinks.colCode'),
            t('shortLinks.app'),
            t('shortLinks.colPlatform'),
            t('shortLinks.colSecurity'),
            t('shortLinks.colClicks'),
            t('shortLinks.colStatus'),
            t('common.actions'),
          ]}
        >
          {filtered.map((link) => {
            const app = appById.get(link.app_id);
            const fullUrl = `${origin}/s/${link.code}`;
            return (
              <tr key={link.id}>
                <th scope="row">
                  <a
                    href={`/s/${link.code}`}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="font-mono text-sm text-[var(--st-cobalt)] hover:underline"
                  >
                    /s/{link.code}
                  </a>
                  {link.title && (
                    <div className="text-xs font-normal text-[var(--st-ink-muted)]">{link.title}</div>
                  )}
                </th>
                <DataCell label={t('shortLinks.app')}>
                  {app ? (
                    <Link
                      to={`/apps/${app.slug}`}
                      className="text-sm font-medium text-[var(--st-ink)] hover:text-[var(--st-cobalt)]"
                    >
                      {app.name}
                    </Link>
                  ) : (
                    <span className="text-xs font-mono text-[var(--st-ink-muted)]">{link.app_id}</span>
                  )}
                </DataCell>
                <DataCell label={t('shortLinks.colPlatform')}>
                  {link.platform_filter ? (
                    <PlatformBadge platform={link.platform_filter} compact />
                  ) : (
                    <span className="text-xs text-[var(--st-ink-secondary)]">
                      {t('shortLinks.allPlatforms')}
                    </span>
                  )}
                </DataCell>
                <DataCell label={t('shortLinks.colSecurity')}>
                  {link.has_password ? (
                    <span className="inline-flex items-center gap-1 text-xs text-amber-800 dark:text-amber-300">
                      <Lock className="w-3 h-3" />
                      {t('shortLinks.passwordProtected')}
                    </span>
                  ) : (
                    <span className="text-xs text-[var(--st-ink-muted)]">
                      {t('shortLinks.openAccess')}
                    </span>
                  )}
                </DataCell>
                <DataCell label={t('shortLinks.colClicks')} className="font-mono">
                  {formatNumber(link.click_count)}
                </DataCell>
                <DataCell label={t('shortLinks.colStatus')}>
                  <span
                    className={`inline-flex px-2 py-0.5 text-xs font-medium rounded-md border ${
                      link.is_active
                        ? 'bg-emerald-500/10 text-emerald-800 dark:text-emerald-300 border-emerald-600/20'
                        : 'bg-slate-500/10 text-[var(--st-ink-muted)] border-[var(--st-border)]'
                    }`}
                  >
                    {link.is_active ? t('common.active') : t('common.disabled')}
                  </span>
                </DataCell>
                <DataCell label={t('common.actions')}>
                  <div className="flex items-center gap-1">
                    <button
                      type="button"
                      onClick={() => copyUrl(fullUrl)}
                      aria-label={t('common.copy')}
                      className="st-btn-ghost p-1.5"
                    >
                      <Copy className="w-3.5 h-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => setQrTarget({ title: `/s/${link.code}`, url: fullUrl })}
                      aria-label={t('common.qrCode')}
                      className="st-btn-ghost p-1.5"
                    >
                      <QrCode className="w-3.5 h-3.5" />
                    </button>
                    <a
                      href={`/s/${link.code}`}
                      target="_blank"
                      rel="noopener noreferrer"
                      aria-label={t('common.open')}
                      className="st-btn-ghost p-1.5"
                    >
                      <ExternalLink className="w-3.5 h-3.5" />
                    </a>
                    {canWrite && (
                      <>
                        <button
                          type="button"
                          onClick={() => toggleMut.mutate({ id: link.id, is_active: !link.is_active })}
                          className="st-btn-ghost px-2 py-1 text-xs"
                        >
                          {link.is_active ? t('common.disabled') : t('common.active')}
                        </button>
                        <button
                          type="button"
                          onClick={() => setDeleteTarget(link)}
                          aria-label={t('common.delete')}
                          className="st-btn-ghost p-1.5 text-[var(--st-danger)]"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </>
                    )}
                  </div>
                </DataCell>
              </tr>
            );
          })}
        </ResponsiveTable>
      )}

      {/* Create Modal */}
      <ModalDialog
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        title={t('shortLinks.modalTitle')}
        maxWidth="32rem"
      >
        <form
          onSubmit={(e) => {
            e.preventDefault();
            createMut.mutate();
          }}
          className="space-y-4"
        >
          <div>
            <label className="block text-sm font-medium text-[var(--st-ink)]">
              {t('shortLinks.app')}
            </label>
            <select
              value={appSlug}
              onChange={(e) => setAppSlug(e.target.value)}
              required
              className="st-select mt-1"
            >
              {(appsData?.apps ?? []).map(({ app }) => (
                <option key={app.id} value={app.slug}>
                  {app.name} (/{app.slug})
                </option>
              ))}
            </select>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label className="block text-sm font-medium text-[var(--st-ink)]">
                {t('shortLinks.targetType')}
              </label>
              <select
                value={targetType}
                onChange={(e) => setTargetType(e.target.value as ShortLinkTargetType)}
                className="st-select mt-1"
              >
                <option value="app">{t('shortLinks.targetApp')}</option>
                <option value="channel">{t('shortLinks.targetChannel')}</option>
              </select>
            </div>
            <div>
              <label className="block text-sm font-medium text-[var(--st-ink)]">
                {t('shortLinks.platformFilter')}
              </label>
              <select
                value={platformFilter}
                onChange={(e) => setPlatformFilter(e.target.value as Platform | '')}
                className="st-select mt-1"
              >
                <option value="">{t('shortLinks.allPlatforms')}</option>
                <option value="android">Android</option>
                <option value="ios">iOS</option>
                <option value="harmony">{t('platform.harmony')}</option>
              </select>
            </div>
          </div>

          {targetType === 'channel' && (
            <div>
              <label className="block text-sm font-medium text-[var(--st-ink)]">
                {t('shortLinks.channel')}
              </label>
              <input
                type="text"
                value={channelSlug}
                onChange={(e) => setChannelSlug(e.target.value.toLowerCase())}
                placeholder="beta"
                className="st-input mt-1 font-mono"
              />
            </div>
          )}

          <div>
            <label className="block text-sm font-medium text-[var(--st-ink)]">
              {t('shortLinks.customCode')}{' '}
              <span className="text-xs text-[var(--st-ink-muted)]">({t('common.optional')})</span>
            </label>
            <input
              type="text"
              value={code}
              onChange={(e) => setCode(e.target.value.toLowerCase())}
              placeholder={t('shortLinks.customCodePlaceholder')}
              className="st-input mt-1 font-mono"
            />
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label className="block text-sm font-medium text-[var(--st-ink)]">
                {t('shortLinks.titleLabel')}
              </label>
              <input
                type="text"
                value={title}
                onChange={(e) => setTitle(e.target.value)}
                placeholder={t('shortLinks.titlePlaceholder')}
                className="st-input mt-1"
              />
            </div>
            <div>
              <label className="block text-sm font-medium text-[var(--st-ink)]">
                {t('shortLinks.passwordLabel')}
              </label>
              <input
                type="password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                placeholder={t('shortLinks.passwordPlaceholder')}
                className="st-input mt-1"
              />
            </div>
          </div>

          <div className="flex justify-end gap-2 pt-2 border-t border-[var(--st-border)]">
            <button type="button" onClick={() => setCreateOpen(false)} className="st-btn-secondary">
              {t('common.cancel')}
            </button>
            <button type="submit" disabled={createMut.isPending} className="st-btn-primary">
              <Link2 className="w-4 h-4" />
              {createMut.isPending ? t('common.creating') : t('common.create')}
            </button>
          </div>
        </form>
      </ModalDialog>

      <ModalDialog
        open={Boolean(deleteTarget)}
        onClose={() => setDeleteTarget(null)}
        title={t('shortLinks.deleteTitle')}
        maxWidth="26rem"
      >
        <div className="space-y-4">
          <p className="text-sm text-[var(--st-ink-secondary)]">
            {t('shortLinks.deleteConfirm', { code: deleteTarget?.code ?? '' })}
          </p>
          <div className="flex justify-end gap-2 pt-2 border-t border-[var(--st-border)]">
            <button type="button" autoFocus onClick={() => setDeleteTarget(null)} className="st-btn-secondary">
              {t('common.cancel')}
            </button>
            <button
              type="button"
              disabled={deleteMut.isPending}
              onClick={() => deleteTarget && deleteMut.mutate(deleteTarget.id)}
              className="st-btn-danger"
            >
              {t('common.delete')}
            </button>
          </div>
        </div>
      </ModalDialog>

      <QrCodeModal
        open={Boolean(qrTarget)}
        onClose={() => setQrTarget(null)}
        title={qrTarget?.title || t('common.qrCode')}
        url={qrTarget?.url || ''}
      />
    </div>
  );
}
