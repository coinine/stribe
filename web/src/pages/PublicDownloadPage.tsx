import React, { useEffect, useId, useMemo, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import {
  AlertCircle,
  AlertTriangle,
  ChevronDown,
  ChevronUp,
  Compass,
  Copy,
  Download,
  ExternalLink,
  FileCode2,
  Languages,
  Lock,
  Moon,
  QrCode,
  ShieldCheck,
  Smartphone,
  Sun,
} from 'lucide-react';
import {
  AppIconTile,
  PlatformGlyph,
  StribeLogoMark,
} from '../components/BrandMarks';
import { QrCodeSvg } from '../components/QrCode';
import { useToast } from '../components/Toast';
import { api, ApiError } from '../lib/api';
import { withBasePath } from '../lib/basePath';
import {
  copyToClipboard,
  detectVisitorEnvironment,
  formatBytes,
  formatDateTime,
  formatNumber,
  formatRelativeTime,
  getPublicOrigin,
  normalizePublicRelease,
  preferredPlatformForOs,
  truncateHash,
} from '../lib/format';
import { useI18n } from '../lib/i18n';
import { Link, useLocation } from '../lib/router';
import { useTheme } from '../lib/theme';
import { ALL_PLATFORMS, type Platform } from '../types/api';

interface PublicDownloadPageProps {
  slug: string;
}

export function PublicDownloadPage({ slug }: PublicDownloadPageProps) {
  const { lang, toggleLang, t, formatApiError } = useI18n();
  const { resolved, toggleCompact } = useTheme();
  const { showToast } = useToast();
  const { search } = useLocation();

  const queryParams = useMemo(() => {
    const params = new URLSearchParams(search);
    const rawPlatform = (params.get('platform') || '').toLowerCase();
    const platform: Platform | '' = ALL_PLATFORMS.includes(rawPlatform as Platform)
      ? (rawPlatform as Platform)
      : '';
    return {
      channel: params.get('channel') || '',
      platform,
      release: params.get('release') || '',
    };
  }, [search]);

  const [selectedChannel, setSelectedChannel] = useState(queryParams.channel);
  const [selectedPlatform, setSelectedPlatform] = useState<Platform | null>(null);
  const [mobileQrOpen, setMobileQrOpen] = useState(false);
  const [notesOpen, setNotesOpen] = useState(true);
  const [expandedHistoryId, setExpandedHistoryId] = useState<string | null>(null);

  // Unlock state
  const [unlockPw, setUnlockPw] = useState('');
  const [unlocking, setUnlocking] = useState(false);
  const [unlockError, setUnlockError] = useState<string | null>(null);
  const unlockInputId = useId();

  const env = useMemo(() => detectVisitorEnvironment(), []);

  useEffect(() => {
    setSelectedChannel(queryParams.channel);
  }, [queryParams.channel]);

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: [
      'public-dist',
      slug,
      selectedChannel,
      queryParams.platform,
      queryParams.release,
    ],
    queryFn: () =>
      api.publicApp(slug, {
        channel: selectedChannel || undefined,
        platform: queryParams.platform || undefined,
        release: queryParams.release || undefined,
      }),
    retry: false,
  });

  const origin = getPublicOrigin(data?.public_url);
  const pageUrl = `${origin}/d/${slug}${search || ''}`;

  const normalizedReleases = useMemo(
    () => (data?.releases ?? []).map((item) => normalizePublicRelease(item, origin)),
    [data?.releases, origin],
  );

  const channels = data?.channels ?? [];
  const channelById = useMemo(
    () => new Map(channels.map((c) => [c.id, c])),
    [channels],
  );

  const activeChannelSlug = selectedChannel || data?.active_channel_slug || '';
  const platformFilter = data?.platform_filter ?? (queryParams.platform || null);

  // Filter releases by selected channel
  const channelReleases = useMemo(() => {
    if (!activeChannelSlug || data?.pinned_release_id) return normalizedReleases;
    return normalizedReleases.filter((entry) => {
      const chSlug = entry.channel_slug || channelById.get(entry.release.channel_id)?.slug;
      return !chSlug || chSlug === activeChannelSlug;
    });
  }, [normalizedReleases, activeChannelSlug, channelById, data?.pinned_release_id]);

  const availablePlatforms = useMemo(() => {
    const present = new Set<Platform>(channelReleases.map((r) => r.release.platform));
    if (platformFilter) return [platformFilter];
    return ALL_PLATFORMS.filter((p) => present.has(p));
  }, [channelReleases, platformFilter]);

  // Auto-select visitor's OS platform (or filtered platform) once loaded
  useEffect(() => {
    if (!data || data.locked) return;
    if (platformFilter) {
      setSelectedPlatform(platformFilter);
      return;
    }
    setSelectedPlatform((prev) => {
      if (prev && (availablePlatforms.length === 0 || availablePlatforms.includes(prev))) {
        return prev;
      }
      return preferredPlatformForOs(env.os, availablePlatforms.length > 0 ? availablePlatforms : ALL_PLATFORMS);
    });
  }, [data, platformFilter, availablePlatforms, env.os]);

  const activePlatform: Platform =
    platformFilter ?? selectedPlatform ?? preferredPlatformForOs(env.os, ALL_PLATFORMS);

  const platformReleases = useMemo(
    () => channelReleases.filter((entry) => entry.release.platform === activePlatform),
    [channelReleases, activePlatform],
  );

  const latestEntry = platformReleases[0] ?? null;
  const historicalEntries = platformReleases.slice(1);

  const handleUnlock = async (e: React.FormEvent) => {
    e.preventDefault();
    setUnlockError(null);
    setUnlocking(true);
    try {
      await api.publicUnlock({
        app_slug: slug,
        password: unlockPw,
      });
      setUnlockPw('');
      await refetch();
    } catch (err) {
      setUnlockError(formatApiError(err));
    } finally {
      setUnlocking(false);
    }
  };

  const copyText = async (val: string) => {
    const ok = await copyToClipboard(val);
    showToast(ok ? t('common.copied') : t('common.copyFailed'), ok ? 'success' : 'error');
  };

  const renderTopHeader = () => (
    <header className="border-b border-[var(--st-border)] bg-[var(--st-surface)]">
      <div className="max-w-5xl mx-auto px-4 sm:px-6 h-14 flex items-center justify-between gap-3">
        <div className="flex items-center gap-2.5 min-w-0">
          <StribeLogoMark className="w-7 h-7 shrink-0" />
          <span className="font-semibold text-sm tracking-tight text-[var(--st-ink)]">Stribe</span>
        </div>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={toggleLang}
            aria-label={t('nav.switchLang')}
            className="st-btn-ghost px-2 py-1.5 text-xs"
          >
            <Languages className="w-4 h-4" />
            <span>{lang === 'zh-CN' ? 'EN' : '中文'}</span>
          </button>
          <button
            type="button"
            onClick={toggleCompact}
            aria-label={resolved === 'dark' ? t('nav.switchToLight') : t('nav.switchToDark')}
            className="st-btn-ghost p-2"
          >
            {resolved === 'dark' ? <Sun className="w-4 h-4" /> : <Moon className="w-4 h-4" />}
          </button>
          <Link to="/" className="st-btn-secondary py-1 px-2.5 text-xs">
            {t('pub.consoleLink')}
          </Link>
        </div>
      </div>
    </header>
  );

  // Loading state
  if (isLoading) {
    return (
      <div className="min-h-dvh flex flex-col bg-[var(--st-canvas)] text-[var(--st-ink)]">
        {renderTopHeader()}
        <main className="flex-1 max-w-5xl w-full mx-auto px-4 sm:px-6 py-12">
          <div className="st-surface rounded-xl p-8 text-sm text-[var(--st-ink-muted)]">
            {t('common.loading')}
          </div>
        </main>
      </div>
    );
  }

  // Error / 404 state
  if (error || !data) {
    const isNotFound = error instanceof ApiError && error.status === 404;
    return (
      <div className="min-h-dvh flex flex-col bg-[var(--st-canvas)] text-[var(--st-ink)]">
        {renderTopHeader()}
        <main className="flex-1 max-w-lg w-full mx-auto px-4 py-16 flex items-center">
          <div className="st-surface rounded-xl p-6 sm:p-8 w-full space-y-3 text-center">
            <AlertCircle className="w-8 h-8 text-[var(--st-ink-muted)] mx-auto" />
            <h1 className="text-lg font-semibold text-[var(--st-ink)]">{t('pub.notFoundTitle')}</h1>
            <p className="text-sm text-[var(--st-ink-secondary)]">
              {isNotFound ? t('pub.notFoundDesc') : formatApiError(error)}
            </p>
          </div>
        </main>
      </div>
    );
  }

  const appIconUrl =
    data.app.icon_url || (data.app.icon_key ? withBasePath(`/dl/apps/${data.app.slug}/icon`) : null);

  // Locked (password or private) state
  if (data.locked) {
    const isPrivate = data.lock_reason === 'private' || data.app.visibility === 'private';
    return (
      <div className="min-h-dvh flex flex-col bg-[var(--st-canvas)] text-[var(--st-ink)]">
        {renderTopHeader()}
        <main className="flex-1 max-w-md w-full mx-auto px-4 py-14 flex items-center">
          <div className="st-surface rounded-xl p-6 sm:p-8 w-full space-y-5">
            <div className="flex items-center gap-3.5">
              <AppIconTile name={data.app.name} iconUrl={appIconUrl} size="lg" />
              <div className="min-w-0">
                <h1 className="text-lg font-semibold tracking-tight text-[var(--st-ink)] truncate">
                  {data.app.name}
                </h1>
                <p className="text-xs font-mono text-[var(--st-ink-muted)]">/{data.app.slug}</p>
              </div>
            </div>

            <div className="border-t border-[var(--st-border)] pt-4 space-y-3">
              <div className="flex items-center gap-2 text-sm font-medium text-[var(--st-ink)]">
                <Lock className="w-4 h-4 text-[var(--st-brand-mark)]" />
                <span>{t('pub.lockedTitle')}</span>
              </div>
              <p className="text-sm text-[var(--st-ink-secondary)]">
                {isPrivate ? t('pub.lockedPrivateDesc') : t('pub.lockedPasswordDesc')}
              </p>

              {isPrivate ? (
                <Link to="/login" className="st-btn-primary w-full py-2.5">
                  {t('pub.goLogin')}
                </Link>
              ) : (
                <form onSubmit={handleUnlock} className="space-y-3">
                  <div>
                    <label htmlFor={unlockInputId} className="visually-hidden">
                      {t('pub.passwordPlaceholder')}
                    </label>
                    <input
                      id={unlockInputId}
                      type="password"
                      required
                      autoFocus
                      value={unlockPw}
                      onChange={(e) => setUnlockPw(e.target.value)}
                      placeholder={t('pub.passwordPlaceholder')}
                      className="st-input"
                    />
                  </div>
                  {unlockError && (
                    <div
                      role="alert"
                      className="flex items-start gap-2 rounded-lg border border-red-600/25 bg-[var(--st-danger-soft)] px-3 py-2 text-xs text-[var(--st-danger)]"
                    >
                      <AlertCircle className="w-4 h-4 shrink-0 mt-0.5" />
                      <span>{unlockError}</span>
                    </div>
                  )}
                  <button type="submit" disabled={unlocking} className="st-btn-primary w-full py-2.5">
                    {unlocking ? t('pub.unlocking') : t('pub.unlockBtn')}
                  </button>
                </form>
              )}
            </div>
          </div>
        </main>
      </div>
    );
  }

  const renderPrimaryInstallBlock = () => {
    if (!latestEntry) {
      return (
        <div className="p-6 text-center space-y-1.5">
          <p className="text-sm font-medium text-[var(--st-ink)]">
            {t('pub.noPlatformBuilds', { platform: t(`platform.${activePlatform}`) })}
          </p>
        </div>
      );
    }

    const { release, install_urls } = latestEntry;
    const meta = release.metadata || {};
    const iosProfileType = typeof meta.profile_type === 'string' ? meta.profile_type : null;
    const iosTeam = typeof meta.team_name === 'string' ? meta.team_name : null;
    const iosExpiry = typeof meta.expiration_date === 'string' ? meta.expiration_date : null;
    const iosDevices =
      typeof meta.provisioned_devices_count === 'number' ? meta.provisioned_devices_count : null;
    const androidAbis = Array.isArray(meta.abis) ? (meta.abis as string[]) : [];
    const harmonyDevices = Array.isArray(meta.device_types) ? (meta.device_types as string[]) : [];

    return (
      <div className="p-5 sm:p-6 space-y-5">
        {/* Version & Metadata Header */}
        <div className="flex flex-wrap items-baseline justify-between gap-2">
          <div className="flex flex-wrap items-baseline gap-2.5">
            <span className="text-2xl font-semibold tracking-tight font-mono tabular-nums text-[var(--st-ink)]">
              v{release.version_name}
            </span>
            <span className="text-sm font-mono tabular-nums text-[var(--st-ink-secondary)]">
              ({release.version_code}) · #{release.release_number}
            </span>
          </div>
          <span className="text-xs text-[var(--st-ink-muted)] tabular-nums">
            {formatRelativeTime(release.created_at, lang)} · {formatBytes(release.file_size)}
          </span>
        </div>

        {/* HTTPS Warnings for iOS / HarmonyOS OTA */}
        {!env.isHttps && release.platform === 'ios' && (
          <div className="flex items-start gap-2 rounded-lg border border-amber-600/30 bg-[var(--st-warning-soft)] px-3.5 py-2.5 text-xs text-[var(--st-warning)]">
            <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" />
            <span>{t('pub.iosHttpsWarn')}</span>
          </div>
        )}
        {!env.isHttps && release.platform === 'harmony' && (
          <div className="flex items-start gap-2 rounded-lg border border-amber-600/30 bg-[var(--st-warning-soft)] px-3.5 py-2.5 text-xs text-[var(--st-warning)]">
            <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" />
            <span>{t('pub.harmonyHttpsWarn')}</span>
          </div>
        )}

        {/* Primary Platform-Tailored Action Buttons */}
        <div className="flex flex-col sm:flex-row flex-wrap gap-2.5">
          {release.platform === 'android' && (
            <a href={install_urls.download_url} className="st-btn-primary py-3 px-5 text-sm sm:flex-1">
              <Download className="w-4 h-4" />
              {t('pub.installAndroid')}
            </a>
          )}

          {release.platform === 'ios' && (
            <>
              <a
                href={install_urls.ios_itms_url || install_urls.download_url}
                className="st-btn-primary py-3 px-5 text-sm sm:flex-1"
              >
                <Download className="w-4 h-4" />
                {t('pub.installIosOta')}
              </a>
              <a href={install_urls.download_url} className="st-btn-secondary py-3 px-4 text-sm">
                <Download className="w-4 h-4" />
                {t('pub.downloadIpa')}
              </a>
              {install_urls.ios_manifest_url && (
                <a
                  href={install_urls.ios_manifest_url}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="st-btn-secondary py-3 px-3.5 text-xs"
                >
                  <FileCode2 className="w-4 h-4" />
                  {t('pub.viewManifestPlist')}
                </a>
              )}
            </>
          )}

          {release.platform === 'harmony' && (
            <>
              <a
                href={install_urls.harmony_ota_url || install_urls.download_url}
                className="st-btn-primary py-3 px-5 text-sm sm:flex-1"
              >
                <Download className="w-4 h-4" />
                {t('pub.installHarmonyOta')}
              </a>
              <a href={install_urls.download_url} className="st-btn-secondary py-3 px-4 text-sm">
                <Download className="w-4 h-4" />
                {t('pub.downloadHap')}
              </a>
              {install_urls.harmony_manifest_url && (
                <a
                  href={install_urls.harmony_manifest_url}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="st-btn-secondary py-3 px-3.5 text-xs"
                >
                  <FileCode2 className="w-4 h-4" />
                  {t('pub.viewManifestJson5')}
                </a>
              )}
            </>
          )}
        </div>

        {/* Platform-specific Technical Details */}
        <dl className="grid grid-cols-1 sm:grid-cols-2 gap-x-6 gap-y-2.5 pt-3 border-t border-[var(--st-border)] text-xs">
          <div>
            <dt className="text-[var(--st-ink-muted)]">{t('pub.bundleId')}</dt>
            <dd className="mt-0.5 font-mono text-[var(--st-ink)] break-all">{release.bundle_id}</dd>
          </div>
          <div>
            <dt className="text-[var(--st-ink-muted)]">{t('pub.updatedAt')}</dt>
            <dd className="mt-0.5 text-[var(--st-ink)] tabular-nums">
              {formatDateTime(release.created_at, lang)} · {formatNumber(release.download_count)}{' '}
              {t('common.downloads')}
            </dd>
          </div>
          {release.min_os_version && (
            <div>
              <dt className="text-[var(--st-ink-muted)]">{t('pub.minOs')}</dt>
              <dd className="mt-0.5 font-mono text-[var(--st-ink)]">{release.min_os_version}</dd>
            </div>
          )}
          <div>
            <dt className="text-[var(--st-ink-muted)]">{t('pub.packageHash')}</dt>
            <dd className="mt-0.5 flex items-center gap-1.5 font-mono text-[var(--st-ink)]">
              <span>{truncateHash(release.sha256, 12, 8)}</span>
              <button
                type="button"
                onClick={() => copyText(release.sha256)}
                aria-label={t('common.copy')}
                className="st-btn-ghost p-0.5"
              >
                <Copy className="w-3.5 h-3.5" />
              </button>
            </dd>
          </div>

          {release.platform === 'android' && androidAbis.length > 0 && (
            <div className="sm:col-span-2">
              <dt className="text-[var(--st-ink-muted)]">{t('pub.abis')}</dt>
              <dd className="mt-1 flex flex-wrap gap-1.5">
                {androidAbis.map((abi) => (
                  <span
                    key={abi}
                    className="px-2 py-0.5 rounded bg-[var(--st-subtle)] border border-[var(--st-border)] font-mono text-[11px]"
                  >
                    {abi}
                  </span>
                ))}
              </dd>
            </div>
          )}

          {release.platform === 'ios' && (iosProfileType || iosTeam || iosExpiry) && (
            <div className="sm:col-span-2 pt-2 border-t border-[var(--st-border)] space-y-2">
              <div className="flex flex-wrap items-center gap-2">
                <ShieldCheck className="w-4 h-4 text-[var(--st-accent)] shrink-0" />
                {iosProfileType && (
                  <span className="px-2 py-0.5 rounded-md bg-[var(--st-accent-soft)] text-[var(--st-accent)] font-medium">
                    {iosProfileType === 'enterprise'
                      ? t('pub.profile.enterprise')
                      : iosProfileType === 'ad_hoc'
                        ? t('pub.profile.ad_hoc')
                        : iosProfileType === 'development'
                          ? t('pub.profile.development')
                          : iosProfileType === 'app_store'
                            ? t('pub.profile.app_store')
                            : iosProfileType}
                  </span>
                )}
                {iosTeam && <span className="text-[var(--st-ink)] font-medium">{iosTeam}</span>}
                {iosExpiry && (
                  <span className="text-[var(--st-ink-muted)] tabular-nums">
                    {t('pub.profileExpiry')}: {formatDateTime(iosExpiry, lang)}
                  </span>
                )}
                {iosDevices !== null && iosDevices > 0 && (
                  <span className="text-[var(--st-ink-muted)] tabular-nums">
                    {t('pub.deviceCount')}: {iosDevices}
                  </span>
                )}
              </div>
              {iosProfileType === 'enterprise' && (
                <p className="text-xs text-[var(--st-ink-secondary)] leading-relaxed">
                  {t('pub.iosTrustNote')}
                </p>
              )}
            </div>
          )}

          {release.platform === 'harmony' && harmonyDevices.length > 0 && (
            <div className="sm:col-span-2">
              <dt className="text-[var(--st-ink-muted)]">{t('pub.deviceTypes')}</dt>
              <dd className="mt-1 flex flex-wrap gap-1.5">
                {harmonyDevices.map((dev) => (
                  <span
                    key={dev}
                    className="px-2 py-0.5 rounded bg-[var(--st-subtle)] border border-[var(--st-border)] font-mono text-[11px]"
                  >
                    {dev}
                  </span>
                ))}
              </dd>
            </div>
          )}
        </dl>

        {/* Expandable Release Notes */}
        <div className="border-t border-[var(--st-border)] pt-3">
          <button
            type="button"
            onClick={() => setNotesOpen((v) => !v)}
            aria-expanded={notesOpen}
            className="w-full flex items-center justify-between text-xs font-semibold text-[var(--st-ink)] py-1 cursor-pointer"
          >
            <span>{t('pub.releaseNotes')}</span>
            {notesOpen ? <ChevronUp className="w-4 h-4" /> : <ChevronDown className="w-4 h-4" />}
          </button>
          {notesOpen && (
            <div className="mt-2 text-sm text-[var(--st-ink-secondary)] leading-relaxed whitespace-pre-wrap">
              {release.changelog || t('pub.noReleaseNotes')}
            </div>
          )}
        </div>
      </div>
    );
  };

  return (
    <div className="min-h-dvh flex flex-col bg-[var(--st-canvas)] text-[var(--st-ink)]">
      {/* Non-blocking In-App Browser Guidance Banner (WeChat / DingTalk / Feishu / QQ) */}
      {env.inApp && (
        <div
          role="status"
          className="bg-[var(--st-brand-soft)] border-b border-[var(--st-brand)]/25 px-4 py-3"
        >
          <div className="max-w-5xl mx-auto flex items-start gap-3">
            <Compass className="w-5 h-5 text-[var(--st-brand-soft-ink)] shrink-0 mt-0.5" />
            <div className="text-xs sm:text-sm text-[var(--st-ink)] space-y-0.5">
              <p className="font-semibold">
                {t('pub.inAppTitle', { browser: t(`pub.browser.${env.inApp}`) })}
              </p>
              <p className="text-[var(--st-ink-secondary)]">
                {env.os === 'ios' ? t('pub.inAppDescIos') : t('pub.inAppDescOther')}
              </p>
            </div>
          </div>
        </div>
      )}

      {renderTopHeader()}

      <main className="flex-1 max-w-5xl w-full mx-auto px-4 sm:px-6 py-6 sm:py-8 st-page-enter">
        <div className="grid grid-cols-1 lg:grid-cols-12 gap-6 items-start">
          {/* Primary Column */}
          <div className="lg:col-span-8 space-y-5">
            <section className="st-surface rounded-xl overflow-hidden">
              {/* App Identity Header */}
              <div className="p-5 sm:p-6 border-b border-[var(--st-border)] space-y-4">
                <div className="flex items-start gap-4">
                  <AppIconTile name={data.app.name} iconUrl={appIconUrl} size="lg" />
                  <div className="min-w-0 flex-1">
                    <h1 className="text-xl sm:text-2xl font-semibold tracking-tight text-[var(--st-ink)]">
                      {data.app.name}
                    </h1>
                    {data.app.description && (
                      <p className="mt-1 text-sm text-[var(--st-ink-secondary)] leading-relaxed">
                        {data.app.description}
                      </p>
                    )}
                    <div className="mt-2.5 flex flex-wrap items-center gap-2 text-xs text-[var(--st-ink-muted)]">
                      <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded bg-[var(--st-subtle)] border border-[var(--st-border)]">
                        <Smartphone className="w-3.5 h-3.5" />
                        {t('pub.detectedOs', { os: t(`pub.os.${env.os}`) })}
                      </span>
                      {platformFilter && (
                        <span className="inline-flex items-center gap-2">
                          <span>
                            {t('pub.platformFiltered', { platform: t(`platform.${platformFilter}`) })}
                          </span>
                          <Link
                            to={`/d/${data.app.slug}`}
                            className="text-[var(--st-accent)] font-medium hover:underline"
                          >
                            {t('pub.viewAllPlatforms')}
                          </Link>
                        </span>
                      )}
                    </div>
                  </div>
                </div>

                {/* Channel Switcher (when multiple channels exist) */}
                {channels.length > 1 && !data.pinned_release_id && (
                  <div className="flex flex-wrap items-center gap-2 pt-1">
                    <span className="text-xs font-medium text-[var(--st-ink-muted)]">
                      {t('pub.channel')}:
                    </span>
                    {channels.map((ch) => {
                      const active =
                        (activeChannelSlug || data.app.default_channel_slug) === ch.slug;
                      return (
                        <button
                          key={ch.id}
                          type="button"
                          onClick={() => setSelectedChannel(ch.slug)}
                          className={`px-2.5 py-1 rounded-md text-xs font-medium border transition-colors cursor-pointer ${
                            active
                              ? 'bg-[var(--st-accent-soft)] text-[var(--st-accent)] border-[var(--st-accent)]/30'
                              : 'bg-[var(--st-surface)] text-[var(--st-ink-secondary)] border-[var(--st-border)] hover:bg-[var(--st-subtle)]'
                          }`}
                        >
                          {ch.name}
                        </button>
                      );
                    })}
                  </div>
                )}

                {/* Platform Switcher Tabs (Android / iOS / HarmonyOS) */}
                {!platformFilter && (
                  <div
                    role="tablist"
                    aria-label="Target Platform"
                    className="grid grid-cols-3 gap-1.5 rounded-lg bg-[var(--st-sidebar)] p-1 border border-[var(--st-border)]"
                  >
                    {ALL_PLATFORMS.map((p) => {
                      const active = activePlatform === p;
                      const count = channelReleases.filter((r) => r.release.platform === p).length;
                      return (
                        <button
                          key={p}
                          type="button"
                          role="tab"
                          aria-selected={active}
                          onClick={() => setSelectedPlatform(p)}
                          className={`flex items-center justify-center gap-1.5 py-2 px-2 rounded-md text-xs sm:text-sm font-medium transition-colors cursor-pointer ${
                            active
                              ? 'bg-[var(--st-surface)] text-[var(--st-ink)] shadow-2xs border border-[var(--st-border)]'
                              : 'text-[var(--st-ink-secondary)] hover:text-[var(--st-ink)] border border-transparent'
                          }`}
                        >
                          <PlatformGlyph platform={p} className="w-4 h-4 shrink-0" />
                          <span className="truncate">
                            {p === 'harmony' ? t('platform.harmonyShort') : t(`platform.${p}`)}
                          </span>
                          {count > 0 && (
                            <span className="hidden sm:inline font-mono text-[11px] text-[var(--st-ink-muted)]">
                              ({count})
                            </span>
                          )}
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>

              {/* Active Release Install Area */}
              {renderPrimaryInstallBlock()}

              {/* Mobile Expandable QR Toggle */}
              <div className="lg:hidden border-t border-[var(--st-border)] px-5 py-3 bg-[var(--st-sidebar)]/50">
                <button
                  type="button"
                  onClick={() => setMobileQrOpen((v) => !v)}
                  className="w-full flex items-center justify-between text-xs font-medium text-[var(--st-ink-secondary)] cursor-pointer"
                >
                  <span className="inline-flex items-center gap-1.5">
                    <QrCode className="w-4 h-4" />
                    {mobileQrOpen ? t('pub.hideQrMobile') : t('pub.showQrMobile')}
                  </span>
                  {mobileQrOpen ? <ChevronUp className="w-4 h-4" /> : <ChevronDown className="w-4 h-4" />}
                </button>
                {mobileQrOpen && (
                  <div className="mt-3 flex flex-col items-center gap-2.5 pb-1">
                    <QrCodeSvg value={pageUrl} size={172} />
                    <p className="text-xs text-[var(--st-ink-muted)] text-center">{t('pub.scanHint')}</p>
                  </div>
                )}
              </div>
            </section>

            {/* Permanent Historical Versions Timeline */}
            {historicalEntries.length > 0 && (
              <section className="st-surface rounded-xl overflow-hidden">
                <div className="px-5 py-3.5 border-b border-[var(--st-border)] flex items-center justify-between">
                  <h2 className="text-sm font-semibold text-[var(--st-ink)]">{t('pub.historyTitle')}</h2>
                  <span className="text-xs font-mono text-[var(--st-ink-muted)] tabular-nums">
                    {t('pub.historyCount', { count: platformReleases.length })}
                  </span>
                </div>
                <ul className="divide-y divide-[var(--st-border)]">
                  {historicalEntries.map(({ release, install_urls }) => {
                    const expanded = expandedHistoryId === release.id;
                    const primaryHref =
                      release.platform === 'ios'
                        ? install_urls.ios_itms_url || install_urls.download_url
                        : release.platform === 'harmony'
                          ? install_urls.harmony_ota_url || install_urls.download_url
                          : install_urls.download_url;
                    return (
                      <li key={release.id} className="px-5 py-3.5 space-y-2">
                        <div className="flex flex-wrap items-center justify-between gap-2">
                          <div className="min-w-0">
                            <div className="flex flex-wrap items-center gap-2">
                              <span className="font-mono text-sm font-semibold text-[var(--st-ink)] tabular-nums">
                                v{release.version_name}
                              </span>
                              <span className="font-mono text-xs text-[var(--st-ink-muted)] tabular-nums">
                                ({release.version_code}) #{release.release_number}
                              </span>
                              <span className="text-xs text-[var(--st-ink-muted)] tabular-nums">
                                · {formatBytes(release.file_size)}
                              </span>
                            </div>
                            <p className="mt-0.5 text-xs text-[var(--st-ink-muted)] tabular-nums">
                              {formatDateTime(release.created_at, lang)} · {formatNumber(release.download_count)}{' '}
                              {t('common.downloads')}
                            </p>
                          </div>

                          <div className="flex items-center gap-1.5 shrink-0">
                            {release.changelog && (
                              <button
                                type="button"
                                onClick={() => setExpandedHistoryId(expanded ? null : release.id)}
                                className="st-btn-ghost px-2 py-1 text-xs"
                              >
                                {t('pub.releaseNotes')}
                              </button>
                            )}
                            <a href={primaryHref} className="st-btn-secondary py-1 px-3 text-xs">
                              <Download className="w-3.5 h-3.5" />
                              {release.platform === 'android' ? t('pub.download') : t('pub.install')}
                            </a>
                            {release.platform !== 'android' && (
                              <a
                                href={install_urls.download_url}
                                title={t('pub.download')}
                                aria-label={t('pub.download')}
                                className="st-btn-ghost p-1.5"
                              >
                                <ExternalLink className="w-3.5 h-3.5" />
                              </a>
                            )}
                          </div>
                        </div>

                        {expanded && release.changelog && (
                          <div className="rounded-md bg-[var(--st-subtle)] px-3 py-2 text-xs text-[var(--st-ink-secondary)] whitespace-pre-wrap">
                            {release.changelog}
                          </div>
                        )}
                      </li>
                    );
                  })}
                </ul>
              </section>
            )}
          </div>

          {/* Desktop Right Sticky QR Rail */}
          <aside className="hidden lg:block lg:col-span-4 sticky top-6 space-y-4">
            <div className="st-surface rounded-xl p-5 flex flex-col items-center text-center gap-3.5">
              <h2 className="text-sm font-semibold text-[var(--st-ink)]">{t('pub.scanToInstall')}</h2>
              <QrCodeSvg value={pageUrl} size={196} />
              <p className="text-xs text-[var(--st-ink-secondary)] leading-relaxed">
                {t('pub.scanHint')}
              </p>
              <div className="w-full pt-2 border-t border-[var(--st-border)] flex items-center gap-1.5">
                <span className="flex-1 truncate font-mono text-xs text-[var(--st-ink-muted)] text-left">
                  {pageUrl}
                </span>
                <button
                  type="button"
                  onClick={() => copyText(pageUrl)}
                  className="st-btn-secondary py-1 px-2.5 text-xs shrink-0"
                >
                  <Copy className="w-3.5 h-3.5" />
                  {t('common.copy')}
                </button>
              </div>
            </div>
          </aside>
        </div>
      </main>

      <footer className="border-t border-[var(--st-border)] py-4 px-4 sm:px-6 text-center">
        <div className="max-w-5xl mx-auto flex flex-wrap items-center justify-center gap-2 text-xs text-[var(--st-ink-muted)]">
          <StribeLogoMark className="w-4 h-4" />
          <span>{t('pub.poweredBy')}</span>
        </div>
      </footer>
    </div>
  );
}
