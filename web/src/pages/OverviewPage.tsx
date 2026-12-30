import { useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { Copy, Database, ExternalLink, RefreshCw, UploadCloud } from 'lucide-react';
import { PlatformBadge } from '../components/BrandMarks';
import { DataCell, ResponsiveTable } from '../components/ResponsiveTable';
import { UploadReleaseModal } from '../components/UploadReleaseModal';
import { useToast } from '../components/Toast';
import { api } from '../lib/api';
import {
  copyToClipboard,
  formatBytes,
  formatNumber,
  formatRelativeTime,
  getPublicOrigin,
} from '../lib/format';
import { useI18n } from '../lib/i18n';
import { Link } from '../lib/router';
import type { User } from '../types/api';

export function OverviewPage({ user, publicUrl }: { user: User; publicUrl?: string }) {
  const { lang, t, formatApiError } = useI18n();
  const { showToast } = useToast();
  const [uploadOpen, setUploadOpen] = useState(false);

  const { data, isLoading, error, refetch, isFetching } = useQuery({
    queryKey: ['overview'],
    queryFn: api.overview,
  });

  const canUpload = user.role !== 'viewer';
  const origin = getPublicOrigin(publicUrl);

  const copyInstallUrl = async (slug: string, channelSlug: string) => {
    const url = `${origin}/d/${slug}?channel=${encodeURIComponent(channelSlug)}`;
    const ok = await copyToClipboard(url);
    showToast(ok ? t('common.copied') : t('common.copyFailed'), ok ? 'success' : 'error');
  };

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-xl font-semibold tracking-tight text-[var(--st-ink)]">
          {t('overview.title')}
        </h1>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => refetch()}
            disabled={isFetching}
            className="st-btn-secondary"
          >
            <RefreshCw className={`w-4 h-4 ${isFetching ? 'animate-spin' : ''}`} />
            {t('common.refresh')}
          </button>
          {canUpload && (
            <button
              type="button"
              onClick={() => setUploadOpen(true)}
              className="st-btn-primary"
            >
              <UploadCloud className="w-4 h-4" />
              {t('overview.quickUpload')}
            </button>
          )}
        </div>
      </div>

      {/* Compact single-strip hairline metric bar */}
      <section
        aria-label={t('overview.title')}
        className="st-surface rounded-xl grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-5 divide-y sm:divide-y-0 sm:divide-x divide-[var(--st-border)]"
      >
        <div className="px-4 py-3.5">
          <p className="text-xs font-medium text-[var(--st-ink-secondary)]">{t('overview.metricApps')}</p>
          <p className="mt-1 text-2xl font-semibold tracking-tight tabular-nums text-[var(--st-ink)]">
            {data ? formatNumber(data.total_apps) : '—'}
          </p>
        </div>
        <div className="px-4 py-3.5">
          <p className="text-xs font-medium text-[var(--st-ink-secondary)]">{t('overview.metricReleases')}</p>
          <p className="mt-1 text-2xl font-semibold tracking-tight tabular-nums text-[var(--st-ink)]">
            {data ? formatNumber(data.total_releases) : '—'}
          </p>
        </div>
        <div className="px-4 py-3.5">
          <p className="text-xs font-medium text-[var(--st-ink-secondary)]">{t('overview.metricDownloads')}</p>
          <p className="mt-1 text-2xl font-semibold tracking-tight tabular-nums text-[var(--st-ink)]">
            {data ? formatNumber(data.total_downloads) : '—'}
          </p>
        </div>
        <div className="px-4 py-3.5">
          <p className="text-xs font-medium text-[var(--st-ink-secondary)]">{t('overview.metricShortLinks')}</p>
          <p className="mt-1 text-2xl font-semibold tracking-tight tabular-nums text-[var(--st-ink)]">
            {data ? formatNumber(data.total_short_links) : '—'}
          </p>
        </div>
        <div className="px-4 py-3.5 col-span-2 sm:col-span-1">
          <p className="text-xs font-medium text-[var(--st-ink-secondary)]">{t('overview.metricStorage')}</p>
          <div className="mt-2 inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-md border border-[var(--st-border-strong)] bg-[var(--st-subtle)] font-mono text-xs font-medium text-[var(--st-ink)]">
            <Database className="w-3.5 h-3.5 text-[var(--st-cobalt)]" />
            <span>{data?.storage_backend ?? '—'}</span>
          </div>
        </div>
      </section>

      {/* Recent Releases Table */}
      <section className="space-y-3">
        <div className="flex items-center justify-between gap-2">
          <h2 className="text-base font-semibold tracking-tight text-[var(--st-ink)]">
            {t('overview.recentReleases')}
          </h2>
          <Link to="/apps" className="text-xs font-medium text-[var(--st-cobalt)] hover:underline">
            {t('overview.goApps')}
          </Link>
        </div>

        {error ? (
          <div className="st-surface rounded-xl p-6 text-sm text-[var(--st-danger)]">
            {formatApiError(error)}
          </div>
        ) : isLoading ? (
          <div className="st-surface rounded-xl p-8 text-sm text-[var(--st-ink-muted)]">
            {t('common.loading')}
          </div>
        ) : !data || data.recent_releases.length === 0 ? (
          <div className="st-surface rounded-xl p-8 text-center space-y-3">
            <p className="text-sm text-[var(--st-ink-secondary)]">{t('overview.emptyRecent')}</p>
            <div className="flex items-center justify-center gap-2">
              <Link to="/apps" className="st-btn-primary">
                {t('overview.goApps')}
              </Link>
            </div>
          </div>
        ) : (
          <ResponsiveTable
            caption={t('overview.recentCaption')}
            headers={[
              t('overview.colApp'),
              t('overview.colPlatform'),
              t('overview.colVersion'),
              t('overview.colChannel'),
              t('overview.colSize'),
              t('overview.colUploaded'),
              t('common.actions'),
            ]}
          >
            {data.recent_releases.map((item) => (
              <tr key={item.release.id}>
                <th scope="row">
                  <Link
                    to={`/apps/${item.app_slug}`}
                    className="font-semibold text-[var(--st-ink)] hover:text-[var(--st-cobalt)]"
                  >
                    {item.app_name}
                  </Link>
                  <div className="text-xs font-mono font-normal text-[var(--st-ink-muted)]">
                    /{item.app_slug}
                  </div>
                </th>
                <DataCell label={t('overview.colPlatform')}>
                  <PlatformBadge platform={item.release.platform} compact />
                </DataCell>
                <DataCell label={t('overview.colVersion')}>
                  <span className="font-mono font-medium text-[var(--st-ink)]">
                    {item.release.version_name}
                  </span>
                  <span className="ml-1.5 text-xs font-mono text-[var(--st-ink-muted)]">
                    ({item.release.version_code}) #{item.release.release_number}
                  </span>
                </DataCell>
                <DataCell label={t('overview.colChannel')}>
                  <span className="inline-flex px-2 py-0.5 text-xs font-mono rounded bg-[var(--st-subtle)] border border-[var(--st-border)] text-[var(--st-ink-secondary)]">
                    {item.channel_slug}
                  </span>
                </DataCell>
                <DataCell label={t('overview.colSize')} className="text-[var(--st-ink-secondary)] whitespace-nowrap">
                  {formatBytes(item.release.file_size)}
                </DataCell>
                <DataCell label={t('overview.colUploaded')} className="text-[var(--st-ink-secondary)] whitespace-nowrap">
                  {formatRelativeTime(item.release.created_at, lang)}
                </DataCell>
                <DataCell label={t('common.actions')}>
                  <div className="flex items-center gap-1 justify-end sm:justify-start">
                    <button
                      type="button"
                      onClick={() => copyInstallUrl(item.app_slug, item.channel_slug)}
                      title={t('overview.copyInstall')}
                      aria-label={t('overview.copyInstall')}
                      className="st-btn-ghost p-1.5"
                    >
                      <Copy className="w-3.5 h-3.5" />
                    </button>
                    <a
                      href={`/d/${item.app_slug}?channel=${encodeURIComponent(item.channel_slug)}`}
                      target="_blank"
                      rel="noopener noreferrer"
                      title={t('overview.openDownload')}
                      aria-label={t('overview.openDownload')}
                      className="st-btn-ghost p-1.5"
                    >
                      <ExternalLink className="w-3.5 h-3.5" />
                    </a>
                  </div>
                </DataCell>
              </tr>
            ))}
          </ResponsiveTable>
        )}
      </section>

      <UploadReleaseModal open={uploadOpen} onClose={() => setUploadOpen(false)} />
    </div>
  );
}
