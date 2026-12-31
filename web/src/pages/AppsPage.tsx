import React, { useId, useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertCircle, Copy, ExternalLink, Plus, QrCode, Search } from 'lucide-react';
import { AppIconTile, PlatformGlyph, VisibilityBadge } from '../components/BrandMarks';
import { ModalDialog } from '../components/ModalDialog';
import { QrCodeModal } from '../components/QrCode';
import { DataCell, ResponsiveTable } from '../components/ResponsiveTable';
import { useToast } from '../components/Toast';
import { api } from '../lib/api';
import { withBasePath } from '../lib/basePath';
import { copyToClipboard, formatNumber, getPublicOrigin } from '../lib/format';
import { useI18n } from '../lib/i18n';
import { Link, useNavigate } from '../lib/router';
import { ALL_PLATFORMS, type AppSummaryView, type AppVisibility, type Platform, type User } from '../types/api';

function PlatformMatrixStrip({ item }: { item: AppSummaryView }) {
  const { t } = useI18n();
  const byPlatform = new Map(item.latest_by_platform.map((p) => [p.platform, p]));

  return (
    <div className="flex flex-wrap items-center gap-1.5">
      {ALL_PLATFORMS.map((platform: Platform) => {
        const latest = byPlatform.get(platform);
        if (!latest) {
          return (
            <span
              key={platform}
              title={`${t(`platform.${platform}`)}: ${t('apps.noBuild')}`}
              className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md border border-dashed border-[var(--st-border-strong)] text-xs text-[var(--st-ink-muted)]"
            >
              <PlatformGlyph platform={platform} className="w-3 h-3 opacity-60" />
              <span className="font-mono">—</span>
            </span>
          );
        }
        const tone =
          platform === 'android'
            ? 'border-emerald-600/25 bg-emerald-500/8 text-emerald-800 dark:text-emerald-300'
            : platform === 'ios'
              ? 'border-slate-500/30 bg-slate-500/10 text-[var(--st-ink)]'
              : 'border-cyan-600/25 bg-cyan-500/10 text-cyan-900 dark:text-cyan-300 dark:border-cyan-400/25';
        return (
          <span
            key={platform}
            title={`${t(`platform.${platform}`)} · ${latest.channel_slug} · v${latest.version_name} (${latest.version_code})`}
            className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-md border text-xs font-mono tabular-nums ${tone}`}
          >
            <PlatformGlyph platform={platform} className="w-3 h-3 shrink-0" />
            <span>v{latest.version_name}</span>
          </span>
        );
      })}
    </div>
  );
}

export function AppsPage({ user, publicUrl }: { user: User; publicUrl?: string }) {
  const { t, formatApiError } = useI18n();
  const { showToast } = useToast();
  const navigate = useNavigate();
  const queryClient = useQueryClient();

  const [search, setSearch] = useState('');
  const [createOpen, setCreateOpen] = useState(false);
  const [qrTarget, setQrTarget] = useState<{ title: string; url: string } | null>(null);

  // Create form state
  const nameId = useId();
  const slugId = useId();
  const descId = useId();
  const visId = useId();
  const pwId = useId();

  const [name, setName] = useState('');
  const [slug, setSlug] = useState('');
  const [description, setDescription] = useState('');
  const [visibility, setVisibility] = useState<AppVisibility>('public_link');
  const [downloadPassword, setDownloadPassword] = useState('');
  const [formError, setFormError] = useState<string | null>(null);

  const { data, isLoading, error } = useQuery({
    queryKey: ['apps'],
    queryFn: api.listApps,
  });

  const createMutation = useMutation({
    mutationFn: api.createApp,
    onSuccess: (res) => {
      queryClient.invalidateQueries({ queryKey: ['apps'] });
      queryClient.invalidateQueries({ queryKey: ['overview'] });
      setCreateOpen(false);
      setName('');
      setSlug('');
      setDescription('');
      setVisibility('public_link');
      setDownloadPassword('');
      setFormError(null);
      navigate(`/apps/${res.app.slug}`);
    },
    onError: (err) => {
      setFormError(formatApiError(err));
    },
  });

  const origin = getPublicOrigin(publicUrl);
  const canCreate = user.role === 'admin' || user.role === 'maintainer';

  const filtered = useMemo(() => {
    const list = data?.apps ?? [];
    const q = search.trim().toLowerCase();
    if (!q) return list;
    return list.filter(
      ({ app }) =>
        app.name.toLowerCase().includes(q) ||
        app.slug.toLowerCase().includes(q) ||
        (app.android_package_name || '').toLowerCase().includes(q) ||
        (app.ios_bundle_id || '').toLowerCase().includes(q) ||
        (app.harmony_bundle_name || '').toLowerCase().includes(q),
    );
  }, [data, search]);

  const handleCopyLink = async (url: string) => {
    const ok = await copyToClipboard(url);
    showToast(ok ? t('common.copied') : t('common.copyFailed'), ok ? 'success' : 'error');
  };

  const handleCreateSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    setFormError(null);
    if (visibility === 'password' && !downloadPassword.trim()) {
      setFormError(t('apps.downloadPasswordError'));
      return;
    }
    createMutation.mutate({
      name: name.trim(),
      slug: slug.trim() || undefined,
      description: description.trim() || undefined,
      visibility,
      download_password: visibility === 'password' ? downloadPassword : undefined,
    });
  };

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold tracking-tight text-[var(--st-ink)]">
            {t('apps.title')}
          </h1>
          <p className="mt-1 text-sm text-[var(--st-ink-secondary)]">{t('apps.subtitle')}</p>
        </div>
        {canCreate && (
          <button
            type="button"
            onClick={() => {
              setFormError(null);
              setCreateOpen(true);
            }}
            className="st-btn-primary"
          >
            <Plus className="w-4 h-4" />
            {t('apps.createBtn')}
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
          placeholder={t('apps.searchPlaceholder')}
          aria-label={t('apps.searchPlaceholder')}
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
        <div className="st-surface rounded-xl p-10 text-center space-y-2">
          <p className="text-sm font-medium text-[var(--st-ink)]">{t('apps.empty')}</p>
          <p className="text-xs text-[var(--st-ink-secondary)] max-w-md mx-auto">
            {t('apps.emptyHint')}
          </p>
          {canCreate && (
            <div className="pt-2">
              <button type="button" onClick={() => setCreateOpen(true)} className="st-btn-primary">
                <Plus className="w-4 h-4" />
                {t('apps.createBtn')}
              </button>
            </div>
          )}
        </div>
      ) : (
        <ResponsiveTable
          caption={t('apps.tableCaption')}
          headers={[
            t('apps.colApp'),
            t('apps.colMatrix'),
            t('apps.colDownloadLink'),
            t('apps.colVisibility'),
            t('apps.colDownloads'),
            t('common.actions'),
          ]}
        >
          {filtered.map((item) => {
            const sharePath = `/d/${item.app.slug}`;
            const shareHref = withBasePath(sharePath);
            const shareUrl = `${origin}${sharePath}`;
            return (
              <tr key={item.app.id}>
                <th scope="row">
                  <Link
                    to={`/apps/${item.app.slug}`}
                    className="flex items-center gap-3 group min-w-0"
                  >
                    <AppIconTile
                      name={item.app.name}
                      iconUrl={item.app.icon_key ? withBasePath(`/dl/apps/${item.app.slug}/icon`) : null}
                      size="md"
                    />
                    <div className="min-w-0">
                      <div className="font-semibold text-[var(--st-ink)] group-hover:text-[var(--st-accent)] truncate">
                        {item.app.name}
                      </div>
                      <div className="text-xs font-mono font-normal text-[var(--st-ink-muted)] truncate">
                        /{item.app.slug}
                      </div>
                    </div>
                  </Link>
                </th>
                <DataCell label={t('apps.colMatrix')}>
                  <PlatformMatrixStrip item={item} />
                </DataCell>
                <DataCell label={t('apps.colDownloadLink')}>
                  <div className="flex items-center gap-1">
                    <a
                      href={shareHref}
                      target="_blank"
                      rel="noopener noreferrer"
                      className="font-mono text-xs text-[var(--st-accent)] hover:underline"
                    >
                      {shareHref}
                    </a>
                    <button
                      type="button"
                      onClick={() => handleCopyLink(shareUrl)}
                      aria-label={t('common.copy')}
                      title={t('common.copy')}
                      className="st-btn-ghost p-1"
                    >
                      <Copy className="w-3.5 h-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => setQrTarget({ title: item.app.name, url: shareUrl })}
                      aria-label={t('common.qrCode')}
                      title={t('common.qrCode')}
                      className="st-btn-ghost p-1"
                    >
                      <QrCode className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </DataCell>
                <DataCell label={t('apps.colVisibility')}>
                  <VisibilityBadge visibility={item.app.visibility} />
                </DataCell>
                <DataCell label={t('apps.colDownloads')} className="font-mono text-[var(--st-ink-secondary)]">
                  {formatNumber(item.total_downloads)}
                </DataCell>
                <DataCell label={t('common.actions')}>
                  <div className="flex items-center gap-1.5">
                    <Link
                      to={`/apps/${item.app.slug}`}
                      className="st-btn-secondary px-2.5 py-1 text-xs"
                    >
                      {t('common.open')}
                    </Link>
                    <a
                      href={shareHref}
                      target="_blank"
                      rel="noopener noreferrer"
                      aria-label={t('appDetail.openDownloadPage')}
                      title={t('appDetail.openDownloadPage')}
                      className="st-btn-ghost p-1.5"
                    >
                      <ExternalLink className="w-3.5 h-3.5" />
                    </a>
                  </div>
                </DataCell>
              </tr>
            );
          })}
        </ResponsiveTable>
      )}

      {/* Create App Modal */}
      <ModalDialog
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        title={t('apps.createModalTitle')}
        maxWidth="32rem"
      >
        <form onSubmit={handleCreateSubmit} className="space-y-4">
          <div>
            <label htmlFor={nameId} className="block text-sm font-medium text-[var(--st-ink)]">
              {t('apps.name')}
            </label>
            <input
              id={nameId}
              type="text"
              required
              maxLength={80}
              autoFocus
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder={t('apps.namePlaceholder')}
              data-error={`${nameId}-error`}
              className="st-input mt-1"
            />
            <div id={`${nameId}-error`} className="field-error">
              <AlertCircle className="w-3.5 h-3.5 mt-0.5 shrink-0" aria-hidden="true" />
              <span>{t('common.requiredError')}</span>
            </div>
          </div>

          <div>
            <label htmlFor={slugId} className="block text-sm font-medium text-[var(--st-ink)]">
              {t('apps.slug')} <span className="text-xs text-[var(--st-ink-muted)]">({t('common.optional')})</span>
            </label>
            <span id={`${slugId}-hint`} className="block text-xs text-[var(--st-ink-muted)] mt-0.5">
              {t('apps.slugHint')}
            </span>
            <input
              id={slugId}
              type="text"
              pattern="[a-z0-9][a-z0-9\-]{1,47}"
              value={slug}
              onChange={(e) => setSlug(e.target.value.toLowerCase())}
              placeholder={t('apps.slugPlaceholder')}
              aria-describedby={`${slugId}-hint`}
              data-error={`${slugId}-error`}
              className="st-input mt-1 font-mono"
            />
            <div id={`${slugId}-error`} className="field-error">
              <AlertCircle className="w-3.5 h-3.5 mt-0.5 shrink-0" aria-hidden="true" />
              <span>{t('apps.slugError')}</span>
            </div>
          </div>

          <div>
            <label htmlFor={descId} className="block text-sm font-medium text-[var(--st-ink)]">
              {t('apps.description')}
            </label>
            <textarea
              id={descId}
              rows={2}
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder={t('apps.descriptionPlaceholder')}
              className="st-textarea mt-1"
            />
          </div>

          <div>
            <label htmlFor={visId} className="block text-sm font-medium text-[var(--st-ink)]">
              {t('apps.visibility')}
            </label>
            <select
              id={visId}
              value={visibility}
              onChange={(e) => setVisibility(e.target.value as AppVisibility)}
              className="st-select mt-1"
            >
              <option value="public_link">{t('visibility.public_link')}</option>
              <option value="password">{t('visibility.password')}</option>
              <option value="private">{t('visibility.private')}</option>
            </select>
          </div>

          {visibility === 'password' && (
            <div>
              <label htmlFor={pwId} className="block text-sm font-medium text-[var(--st-ink)]">
                {t('apps.downloadPassword')}
              </label>
              <input
                id={pwId}
                type="password"
                required
                value={downloadPassword}
                onChange={(e) => setDownloadPassword(e.target.value)}
                placeholder={t('apps.downloadPasswordPlaceholder')}
                data-error={`${pwId}-error`}
                className="st-input mt-1"
              />
              <div id={`${pwId}-error`} className="field-error">
                <AlertCircle className="w-3.5 h-3.5 mt-0.5 shrink-0" aria-hidden="true" />
                <span>{t('apps.downloadPasswordError')}</span>
              </div>
            </div>
          )}

          {formError && (
            <div className="flex items-start gap-2 rounded-lg border border-red-600/25 bg-[var(--st-danger-soft)] px-3 py-2 text-xs text-[var(--st-danger)]">
              <AlertCircle className="w-4 h-4 shrink-0 mt-0.5" />
              <span>{formError}</span>
            </div>
          )}

          <div className="flex justify-end gap-2 pt-2 border-t border-[var(--st-border)]">
            <button type="button" onClick={() => setCreateOpen(false)} className="st-btn-secondary">
              {t('common.cancel')}
            </button>
            <button type="submit" disabled={createMutation.isPending} className="st-btn-primary">
              {createMutation.isPending ? t('common.creating') : t('common.create')}
            </button>
          </div>
        </form>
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
