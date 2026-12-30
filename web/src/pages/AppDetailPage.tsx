import { useEffect, useId, useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  AlertCircle,
  Check,
  Copy,
  ExternalLink,
  FileText,
  Link2,
  Lock,
  Plus,
  QrCode,
  Radio,
  Trash2,
  UploadCloud,
  UserPlus,
} from 'lucide-react';
import {
  AppIconTile,
  PlatformBadge,
  PlatformGlyph,
  RoleBadge,
  VisibilityBadge,
} from '../components/BrandMarks';
import { ModalDialog } from '../components/ModalDialog';
import { QrCodeModal, QrCodeSvg } from '../components/QrCode';
import { DataCell, ResponsiveTable } from '../components/ResponsiveTable';
import { UploadReleaseModal } from '../components/UploadReleaseModal';
import { useToast } from '../components/Toast';
import { api } from '../lib/api';
import {
  computeInstallUrls,
  copyToClipboard,
  formatBytes,
  formatDateTime,
  formatNumber,
  formatRelativeTime,
  getPublicOrigin,
  truncateHash,
} from '../lib/format';
import { useI18n } from '../lib/i18n';
import { useNavigate } from '../lib/router';
import {
  ALL_PLATFORMS,
  type AppRole,
  type AppVisibility,
  type Platform,
  type Release,
  type ShortLink,
  type ShortLinkTargetType,
  type User,
} from '../types/api';

type AppTab = 'releases' | 'short-links' | 'members' | 'settings';

export function AppDetailPage({
  slug,
  user,
  publicUrl,
}: {
  slug: string;
  user: User;
  publicUrl?: string;
}) {
  const { lang, t, formatApiError } = useI18n();
  const { showToast } = useToast();
  const navigate = useNavigate();
  const queryClient = useQueryClient();

  const [tab, setTab] = useState<AppTab>('releases');
  const [channelFilter, setChannelFilter] = useState<string>('');
  const [platformFilter, setPlatformFilter] = useState<Platform | ''>('');
  const [includeDisabled, setIncludeDisabled] = useState(true);

  const [uploadOpen, setUploadOpen] = useState(false);
  const [qrTarget, setQrTarget] = useState<{ title: string; url: string } | null>(null);
  const [newChannelOpen, setNewChannelOpen] = useState(false);
  const [changelogRelease, setChangelogRelease] = useState<Release | null>(null);
  const [changelogDraft, setChangelogDraft] = useState('');
  const [otaRelease, setOtaRelease] = useState<Release | null>(null);
  const [deleteReleaseTarget, setDeleteReleaseTarget] = useState<Release | null>(null);

  // Short link create modal
  const [newLinkOpen, setNewLinkOpen] = useState(false);
  const [linkCode, setLinkCode] = useState('');
  const [linkTargetType, setLinkTargetType] = useState<ShortLinkTargetType>('app');
  const [linkChannelSlug, setLinkChannelSlug] = useState('');
  const [linkReleaseId, setLinkReleaseId] = useState('');
  const [linkPlatform, setLinkPlatform] = useState<Platform | ''>('');
  const [linkTitle, setLinkTitle] = useState('');
  const [linkPassword, setLinkPassword] = useState('');
  const [deleteLinkTarget, setDeleteLinkTarget] = useState<ShortLink | null>(null);

  // Channel form
  const [chSlug, setChSlug] = useState('');
  const [chName, setChName] = useState('');
  const [chDesc, setChDesc] = useState('');

  // Member form
  const [memberUsername, setMemberUsername] = useState('');
  const [memberRole, setMemberRole] = useState<AppRole>('maintainer');

  // Settings form
  const [setName, setSetName] = useState('');
  const [setDesc, setSetDesc] = useState('');
  const [setVis, setSetVis] = useState<AppVisibility>('public_link');
  const [setPw, setSetPw] = useState('');
  const [setDefaultChannel, setSetDefaultChannel] = useState('release');
  const [deleteAppOpen, setDeleteAppOpen] = useState(false);
  const [deleteConfirmSlug, setDeleteConfirmSlug] = useState('');

  const chSlugId = useId();
  const chNameId = useId();
  const setNameId = useId();
  const setDescId = useId();
  const setVisId = useId();
  const setPwId = useId();
  const setDefChId = useId();

  const { data: detail, isLoading, error } = useQuery({
    queryKey: ['app', slug],
    queryFn: () => api.getApp(slug),
  });

  const { data: releasesData, isLoading: releasesLoading } = useQuery({
    queryKey: ['releases', slug, channelFilter, platformFilter, includeDisabled],
    queryFn: () =>
      api.listReleases(slug, {
        channel: channelFilter || undefined,
        platform: platformFilter || undefined,
        include_disabled: includeDisabled,
        limit: 100,
      }),
    enabled: Boolean(detail),
  });

  const { data: membersData } = useQuery({
    queryKey: ['members', slug],
    queryFn: () => api.listMembers(slug),
    enabled: Boolean(detail) && tab === 'members',
  });

  useEffect(() => {
    if (detail?.app) {
      setSetName(detail.app.name);
      setSetDesc(detail.app.description);
      setSetVis(detail.app.visibility);
      setSetDefaultChannel(detail.app.default_channel_slug);
      setSetPw('');
    }
  }, [detail]);

  const channelById = useMemo(
    () => new Map((detail?.channels ?? []).map((c) => [c.id, c])),
    [detail?.channels],
  );

  const origin = getPublicOrigin(publicUrl);
  const primaryShortLink = detail?.short_links.find((l) => l.is_active) ?? detail?.short_links[0];
  const primarySharePath = primaryShortLink ? `/s/${primaryShortLink.code}` : `/d/${slug}`;
  const primaryShareUrl = `${origin}${primarySharePath}`;

  const canWrite = user.role !== 'viewer';

  const copyText = async (text: string) => {
    const ok = await copyToClipboard(text);
    showToast(ok ? t('common.copied') : t('common.copyFailed'), ok ? 'success' : 'error');
  };

  // --- Mutations ---
  const createChannelMut = useMutation({
    mutationFn: () =>
      api.createChannel(slug, {
        slug: chSlug.trim().toLowerCase(),
        name: chName.trim(),
        description: chDesc.trim() || undefined,
      }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['app', slug] });
      setNewChannelOpen(false);
      setChSlug('');
      setChName('');
      setChDesc('');
      showToast(t('common.create'), 'success');
    },
    onError: (err) => showToast(formatApiError(err), 'error'),
  });

  const updateReleaseMut = useMutation({
    mutationFn: ({ id, changelog, is_enabled }: { id: string; changelog?: string; is_enabled?: boolean }) =>
      api.updateRelease(id, { changelog, is_enabled }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['releases', slug] });
      queryClient.invalidateQueries({ queryKey: ['app', slug] });
      setChangelogRelease(null);
      showToast(t('common.save'), 'success');
    },
    onError: (err) => showToast(formatApiError(err), 'error'),
  });

  const deleteReleaseMut = useMutation({
    mutationFn: (id: string) => api.deleteRelease(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['releases', slug] });
      queryClient.invalidateQueries({ queryKey: ['app', slug] });
      queryClient.invalidateQueries({ queryKey: ['overview'] });
      setDeleteReleaseTarget(null);
      showToast(t('common.delete'), 'success');
    },
    onError: (err) => showToast(formatApiError(err), 'error'),
  });

  const createShortLinkMut = useMutation({
    mutationFn: () =>
      api.createShortLink({
        app_slug: slug,
        code: linkCode.trim() || undefined,
        target_type: linkTargetType,
        channel_slug: linkTargetType === 'channel' ? linkChannelSlug || detail?.app.default_channel_slug : undefined,
        release_id: linkTargetType === 'release' ? linkReleaseId : undefined,
        platform_filter: linkPlatform || undefined,
        title: linkTitle.trim() || undefined,
        password: linkPassword.trim() || undefined,
      }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['app', slug] });
      queryClient.invalidateQueries({ queryKey: ['short-links'] });
      setNewLinkOpen(false);
      setLinkCode('');
      setLinkTitle('');
      setLinkPassword('');
      setLinkPlatform('');
      showToast(t('shortLinks.createBtn'), 'success');
    },
    onError: (err) => showToast(formatApiError(err), 'error'),
  });

  const toggleLinkMut = useMutation({
    mutationFn: ({ id, is_active }: { id: string; is_active: boolean }) =>
      api.toggleShortLink(id, is_active),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['app', slug] });
      queryClient.invalidateQueries({ queryKey: ['short-links'] });
    },
    onError: (err) => showToast(formatApiError(err), 'error'),
  });

  const deleteLinkMut = useMutation({
    mutationFn: (id: string) => api.deleteShortLink(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['app', slug] });
      queryClient.invalidateQueries({ queryKey: ['short-links'] });
      setDeleteLinkTarget(null);
    },
    onError: (err) => showToast(formatApiError(err), 'error'),
  });

  const upsertMemberMut = useMutation({
    mutationFn: () => api.upsertMember(slug, { username: memberUsername.trim(), role: memberRole }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['members', slug] });
      setMemberUsername('');
      showToast(t('members.addBtn'), 'success');
    },
    onError: (err) => showToast(formatApiError(err), 'error'),
  });

  const removeMemberMut = useMutation({
    mutationFn: (userId: string) => api.removeMember(slug, userId),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['members', slug] });
    },
    onError: (err) => showToast(formatApiError(err), 'error'),
  });

  const updateAppMut = useMutation({
    mutationFn: () =>
      api.updateApp(slug, {
        name: setName.trim(),
        description: setDesc.trim(),
        visibility: setVis,
        download_password: setVis === 'password' ? (setPw ? setPw : undefined) : null,
        default_channel_slug: setDefaultChannel,
      }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['app', slug] });
      queryClient.invalidateQueries({ queryKey: ['apps'] });
      setSetPw('');
      showToast(t('settings.saved'), 'success');
    },
    onError: (err) => showToast(formatApiError(err), 'error'),
  });

  const deleteAppMut = useMutation({
    mutationFn: () => api.deleteApp(slug),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['apps'] });
      queryClient.invalidateQueries({ queryKey: ['overview'] });
      setDeleteAppOpen(false);
      navigate('/apps', { replace: true });
    },
    onError: (err) => showToast(formatApiError(err), 'error'),
  });

  if (isLoading) {
    return (
      <div className="st-surface rounded-xl p-8 text-sm text-[var(--st-ink-muted)]">
        {t('common.loading')}
      </div>
    );
  }

  if (error || !detail) {
    return (
      <div className="st-surface rounded-xl p-6 text-sm text-[var(--st-danger)]">
        {formatApiError(error)}
      </div>
    );
  }

  const { app, channels, short_links } = detail;
  const releases = releasesData?.releases ?? [];

  return (
    <div className="space-y-6">
      {/* App Header */}
      <section className="st-surface rounded-xl p-5">
        <div className="flex flex-col lg:flex-row lg:items-start lg:justify-between gap-4">
          <div className="flex items-start gap-4 min-w-0">
            <AppIconTile
              name={app.name}
              iconUrl={app.icon_key ? `/dl/apps/${app.slug}/icon` : null}
              size="lg"
            />
            <div className="min-w-0 space-y-1.5">
              <div className="flex flex-wrap items-center gap-2">
                <h1 className="text-xl font-semibold tracking-tight text-[var(--st-ink)] truncate">
                  {app.name}
                </h1>
                <VisibilityBadge visibility={app.visibility} />
                <span className="font-mono text-xs text-[var(--st-ink-muted)]">/{app.slug}</span>
              </div>
              {app.description && (
                <p className="text-sm text-[var(--st-ink-secondary)] max-w-2xl">{app.description}</p>
              )}
              <div className="flex flex-wrap items-center gap-x-4 gap-y-1 pt-1 text-xs">
                {ALL_PLATFORMS.map((p) => {
                  const bid =
                    p === 'android'
                      ? app.android_package_name
                      : p === 'ios'
                        ? app.ios_bundle_id
                        : app.harmony_bundle_name;
                  return (
                    <span key={p} className="inline-flex items-center gap-1.5 text-[var(--st-ink-secondary)]">
                      <PlatformGlyph platform={p} className="w-3.5 h-3.5" />
                      <span className="font-mono">
                        {bid || <span className="text-[var(--st-ink-muted)]">—</span>}
                      </span>
                    </span>
                  );
                })}
              </div>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2 shrink-0">
            <a
              href={`/d/${app.slug}`}
              target="_blank"
              rel="noopener noreferrer"
              className="st-btn-secondary"
            >
              <ExternalLink className="w-4 h-4" />
              {t('appDetail.openDownloadPage')}
            </a>
            <button type="button" onClick={() => copyText(primaryShareUrl)} className="st-btn-secondary">
              <Copy className="w-4 h-4" />
              {t('appDetail.copyShortLink')}
            </button>
            <button
              type="button"
              onClick={() => setQrTarget({ title: app.name, url: primaryShareUrl })}
              className="st-btn-secondary"
            >
              <QrCode className="w-4 h-4" />
              {t('appDetail.showQr')}
            </button>
            {canWrite && (
              <button type="button" onClick={() => setUploadOpen(true)} className="st-btn-primary">
                <UploadCloud className="w-4 h-4" />
                {t('appDetail.uploadBuild')}
              </button>
            )}
          </div>
        </div>

        {/* Section Tabs */}
        <div
          role="tablist"
          aria-label={app.name}
          className="mt-5 -mb-5 flex items-center gap-1 overflow-x-auto border-t border-[var(--st-border)] pt-1"
        >
          {(
            [
              ['releases', t('appDetail.tabReleases')],
              ['short-links', `${t('appDetail.tabShortLinks')} (${short_links.length})`],
              ['members', t('appDetail.tabMembers')],
              ['settings', t('appDetail.tabSettings')],
            ] as [AppTab, string][]
          ).map(([key, label]) => {
            const active = tab === key;
            return (
              <button
                key={key}
                type="button"
                role="tab"
                aria-selected={active}
                onClick={() => setTab(key)}
                className={`px-3.5 py-2.5 text-sm font-medium border-b-2 whitespace-nowrap transition-colors cursor-pointer ${
                  active
                    ? 'border-[var(--st-brand)] text-[var(--st-ink)]'
                    : 'border-transparent text-[var(--st-ink-secondary)] hover:text-[var(--st-ink)]'
                }`}
              >
                {label}
              </button>
            );
          })}
        </div>
      </section>

      {/* TAB 1: Releases */}
      {tab === 'releases' && (
        <div className="space-y-4">
          {/* Filter controls */}
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-xs font-medium text-[var(--st-ink-muted)]">
                {t('appDetail.channelsLabel')}:
              </span>
              <button
                type="button"
                onClick={() => setChannelFilter('')}
                className={`px-2.5 py-1 rounded-md text-xs font-medium border transition-colors cursor-pointer ${
                  channelFilter === ''
                    ? 'bg-[var(--st-cobalt-soft)] text-[var(--st-cobalt)] border-[var(--st-cobalt)]/30'
                    : 'bg-[var(--st-surface)] text-[var(--st-ink-secondary)] border-[var(--st-border)] hover:bg-[var(--st-subtle)]'
                }`}
              >
                {t('common.all')}
              </button>
              {channels.map((ch) => (
                <button
                  key={ch.id}
                  type="button"
                  onClick={() => setChannelFilter(ch.slug)}
                  className={`px-2.5 py-1 rounded-md text-xs font-medium border transition-colors cursor-pointer ${
                    channelFilter === ch.slug
                      ? 'bg-[var(--st-cobalt-soft)] text-[var(--st-cobalt)] border-[var(--st-cobalt)]/30'
                      : 'bg-[var(--st-surface)] text-[var(--st-ink-secondary)] border-[var(--st-border)] hover:bg-[var(--st-subtle)]'
                  }`}
                >
                  {ch.name}
                </button>
              ))}
              {canWrite && (
                <button
                  type="button"
                  onClick={() => setNewChannelOpen(true)}
                  className="inline-flex items-center gap-1 px-2.5 py-1 rounded-md text-xs font-medium border border-dashed border-[var(--st-border-strong)] text-[var(--st-ink-secondary)] hover:text-[var(--st-ink)] hover:bg-[var(--st-subtle)] cursor-pointer"
                >
                  <Plus className="w-3 h-3" />
                  {t('appDetail.newChannel')}
                </button>
              )}
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <div className="inline-flex items-center rounded-lg border border-[var(--st-border)] bg-[var(--st-surface)] p-0.5">
                <button
                  type="button"
                  onClick={() => setPlatformFilter('')}
                  className={`px-2.5 py-1 rounded-md text-xs font-medium transition-colors cursor-pointer ${
                    platformFilter === ''
                      ? 'bg-[var(--st-subtle)] text-[var(--st-ink)]'
                      : 'text-[var(--st-ink-secondary)] hover:text-[var(--st-ink)]'
                  }`}
                >
                  {t('common.all')}
                </button>
                {ALL_PLATFORMS.map((p) => (
                  <button
                    key={p}
                    type="button"
                    onClick={() => setPlatformFilter(p)}
                    className={`inline-flex items-center gap-1 px-2.5 py-1 rounded-md text-xs font-medium transition-colors cursor-pointer ${
                      platformFilter === p
                        ? 'bg-[var(--st-subtle)] text-[var(--st-ink)]'
                        : 'text-[var(--st-ink-secondary)] hover:text-[var(--st-ink)]'
                    }`}
                  >
                    <PlatformGlyph platform={p} className="w-3 h-3" />
                    <span>{p === 'harmony' ? t('platform.harmonyShort') : t(`platform.${p}`)}</span>
                  </button>
                ))}
              </div>

              <label className="inline-flex items-center gap-1.5 text-xs text-[var(--st-ink-secondary)] select-none cursor-pointer">
                <input
                  type="checkbox"
                  checked={includeDisabled}
                  onChange={(e) => setIncludeDisabled(e.target.checked)}
                />
                <span>{t('appDetail.includeDisabled')}</span>
              </label>
            </div>
          </div>

          {releasesLoading ? (
            <div className="st-surface rounded-xl p-8 text-sm text-[var(--st-ink-muted)]">
              {t('common.loading')}
            </div>
          ) : releases.length === 0 ? (
            <div className="st-surface rounded-xl p-10 text-center space-y-2">
              <p className="text-sm font-medium text-[var(--st-ink)]">{t('appDetail.emptyReleases')}</p>
              <p className="text-xs text-[var(--st-ink-secondary)]">{t('appDetail.emptyReleasesHint')}</p>
              {canWrite && (
                <div className="pt-2">
                  <button type="button" onClick={() => setUploadOpen(true)} className="st-btn-primary">
                    <UploadCloud className="w-4 h-4" />
                    {t('appDetail.uploadBuild')}
                  </button>
                </div>
              )}
            </div>
          ) : (
            <ResponsiveTable
              caption={t('appDetail.releasesCaption')}
              headers={[
                t('appDetail.colVersion'),
                t('appDetail.colPlatform'),
                t('appDetail.colChannel'),
                t('appDetail.colMeta'),
                t('appDetail.colSize'),
                t('appDetail.colDownloads'),
                t('appDetail.colTime'),
                t('common.actions'),
              ]}
            >
              {releases.map((rel) => {
                const ch = channelById.get(rel.channel_id);
                return (
                  <tr key={rel.id} className={!rel.is_enabled ? 'opacity-65' : ''}>
                    <th scope="row">
                      <div className="flex items-center gap-2">
                        <span className="font-mono font-semibold text-[var(--st-ink)]">
                          v{rel.version_name}
                        </span>
                        <span className="font-mono text-xs font-normal text-[var(--st-ink-muted)]">
                          ({rel.version_code}) #{rel.release_number}
                        </span>
                        {!rel.is_enabled && (
                          <span className="px-1.5 py-0.5 text-[11px] font-medium rounded bg-[var(--st-subtle)] text-[var(--st-ink-muted)]">
                            {t('common.disabled')}
                          </span>
                        )}
                      </div>
                      {rel.changelog && (
                        <p className="mt-1 text-xs font-normal text-[var(--st-ink-secondary)] line-clamp-1 max-w-xs">
                          {rel.changelog}
                        </p>
                      )}
                    </th>
                    <DataCell label={t('appDetail.colPlatform')}>
                      <PlatformBadge platform={rel.platform} compact />
                    </DataCell>
                    <DataCell label={t('appDetail.colChannel')}>
                      <span className="px-2 py-0.5 text-xs font-mono rounded bg-[var(--st-subtle)] border border-[var(--st-border)] text-[var(--st-ink-secondary)]">
                        {ch?.slug ?? '—'}
                      </span>
                    </DataCell>
                    <DataCell label={t('appDetail.colMeta')}>
                      <div className="flex items-center gap-1.5 font-mono text-xs text-[var(--st-ink-secondary)]">
                        <span>{truncateHash(rel.sha256, 8, 6)}</span>
                        <button
                          type="button"
                          onClick={() => copyText(rel.sha256)}
                          title={t('appDetail.sha256')}
                          aria-label={t('appDetail.sha256')}
                          className="st-btn-ghost p-1"
                        >
                          <Copy className="w-3 h-3" />
                        </button>
                      </div>
                    </DataCell>
                    <DataCell label={t('appDetail.colSize')} className="whitespace-nowrap text-[var(--st-ink-secondary)]">
                      {formatBytes(rel.file_size)}
                    </DataCell>
                    <DataCell label={t('appDetail.colDownloads')} className="font-mono text-[var(--st-ink-secondary)]">
                      {formatNumber(rel.download_count)}
                    </DataCell>
                    <DataCell
                      label={t('appDetail.colTime')}
                      className="whitespace-nowrap text-xs text-[var(--st-ink-secondary)]"
                      title={formatDateTime(rel.created_at, lang)}
                    >
                      {formatRelativeTime(rel.created_at, lang)}
                    </DataCell>
                    <DataCell label={t('common.actions')}>
                      <div className="flex flex-wrap items-center gap-1">
                        <button
                          type="button"
                          onClick={() => setOtaRelease(rel)}
                          title={t('appDetail.otaLinks')}
                          aria-label={t('appDetail.otaLinks')}
                          className="st-btn-ghost p-1.5 text-[var(--st-cobalt)]"
                        >
                          <Radio className="w-3.5 h-3.5" />
                        </button>
                        {canWrite && (
                          <>
                            <button
                              type="button"
                              onClick={() => {
                                setChangelogRelease(rel);
                                setChangelogDraft(rel.changelog || '');
                              }}
                              title={t('appDetail.editChangelog')}
                              aria-label={t('appDetail.editChangelog')}
                              className="st-btn-ghost p-1.5"
                            >
                              <FileText className="w-3.5 h-3.5" />
                            </button>
                            <button
                              type="button"
                              onClick={() =>
                                updateReleaseMut.mutate({ id: rel.id, is_enabled: !rel.is_enabled })
                              }
                              className="st-btn-ghost px-2 py-1 text-xs"
                            >
                              {rel.is_enabled ? t('appDetail.toggleDisable') : t('appDetail.toggleEnable')}
                            </button>
                            <button
                              type="button"
                              onClick={() => setDeleteReleaseTarget(rel)}
                              title={t('common.delete')}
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
        </div>
      )}

      {/* TAB 2: Short Links */}
      {tab === 'short-links' && (
        <div className="space-y-4">
          <div className="flex items-center justify-between gap-2">
            <h2 className="text-base font-semibold text-[var(--st-ink)]">{t('appDetail.tabShortLinks')}</h2>
            {canWrite && (
              <button
                type="button"
                onClick={() => {
                  setLinkChannelSlug(app.default_channel_slug);
                  setLinkReleaseId(releases[0]?.id || '');
                  setNewLinkOpen(true);
                }}
                className="st-btn-primary"
              >
                <Plus className="w-4 h-4" />
                {t('shortLinks.createBtn')}
              </button>
            )}
          </div>

          {short_links.length === 0 ? (
            <div className="st-surface rounded-xl p-8 text-center text-sm text-[var(--st-ink-muted)]">
              {t('shortLinks.empty')}
            </div>
          ) : (
            <ResponsiveTable
              caption={t('shortLinks.tableCaption')}
              headers={[
                t('shortLinks.colCode'),
                t('shortLinks.colTarget'),
                t('shortLinks.colPlatform'),
                t('shortLinks.colSecurity'),
                t('shortLinks.colClicks'),
                t('shortLinks.colStatus'),
                t('common.actions'),
              ]}
            >
              {short_links.map((link) => {
                const fullUrl = `${origin}/s/${link.code}`;
                const targetCh = link.channel_id ? channelById.get(link.channel_id) : null;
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
                    <DataCell label={t('shortLinks.colTarget')} className="text-xs">
                      {link.target_type === 'app'
                        ? t('shortLinks.targetApp')
                        : link.target_type === 'channel'
                          ? `${t('shortLinks.targetChannel')}: ${targetCh?.slug ?? '—'}`
                          : t('shortLinks.targetRelease')}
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
                          onClick={() => copyText(fullUrl)}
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
                        {canWrite && (
                          <>
                            <button
                              type="button"
                              onClick={() =>
                                toggleLinkMut.mutate({ id: link.id, is_active: !link.is_active })
                              }
                              className="st-btn-ghost px-2 py-1 text-xs"
                            >
                              {link.is_active ? t('common.disabled') : t('common.active')}
                            </button>
                            <button
                              type="button"
                              onClick={() => setDeleteLinkTarget(link)}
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
        </div>
      )}

      {/* TAB 3: Members & Permissions */}
      {tab === 'members' && (
        <div className="space-y-4">
          {canWrite && (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                if (memberUsername.trim()) upsertMemberMut.mutate();
              }}
              className="st-surface rounded-xl p-4 flex flex-col sm:flex-row sm:items-end gap-3"
            >
              <div className="flex-1">
                <label className="block text-xs font-medium text-[var(--st-ink-secondary)] mb-1">
                  {t('members.addTitle')}
                </label>
                <input
                  type="text"
                  required
                  value={memberUsername}
                  onChange={(e) => setMemberUsername(e.target.value)}
                  placeholder={t('members.usernamePlaceholder')}
                  className="st-input font-mono"
                />
              </div>
              <div className="sm:w-44">
                <label className="block text-xs font-medium text-[var(--st-ink-secondary)] mb-1">
                  {t('members.roleLabel')}
                </label>
                <select
                  value={memberRole}
                  onChange={(e) => setMemberRole(e.target.value as AppRole)}
                  className="st-select"
                >
                  <option value="owner">{t('appRole.owner')}</option>
                  <option value="maintainer">{t('appRole.maintainer')}</option>
                  <option value="viewer">{t('appRole.viewer')}</option>
                </select>
              </div>
              <button type="submit" disabled={upsertMemberMut.isPending} className="st-btn-primary">
                <UserPlus className="w-4 h-4" />
                {t('members.addBtn')}
              </button>
            </form>
          )}

          {(membersData?.members ?? []).length === 0 ? (
            <div className="st-surface rounded-xl p-8 text-center text-sm text-[var(--st-ink-secondary)]">
              {t('members.empty')}
            </div>
          ) : (
            <ResponsiveTable
              caption={t('members.tableCaption')}
              headers={[
                t('members.colUser'),
                t('members.colGlobalRole'),
                t('members.colAppRole'),
                t('members.colJoined'),
                t('common.actions'),
              ]}
            >
              {(membersData?.members ?? []).map((m) => (
                <tr key={m.user_id}>
                  <th scope="row">
                    <div className="font-medium text-[var(--st-ink)]">{m.display_name}</div>
                    <div className="font-mono text-xs font-normal text-[var(--st-ink-muted)]">
                      @{m.username}
                      {m.email ? ` · ${m.email}` : ''}
                    </div>
                  </th>
                  <DataCell label={t('members.colGlobalRole')}>
                    <RoleBadge role={m.global_role} kind="global" />
                  </DataCell>
                  <DataCell label={t('members.colAppRole')}>
                    <RoleBadge role={m.role} kind="app" />
                  </DataCell>
                  <DataCell label={t('members.colJoined')} className="text-xs text-[var(--st-ink-secondary)]">
                    {formatDateTime(m.created_at, lang)}
                  </DataCell>
                  <DataCell label={t('common.actions')}>
                    {canWrite && (
                      <button
                        type="button"
                        onClick={() => removeMemberMut.mutate(m.user_id)}
                        className="st-btn-ghost px-2 py-1 text-xs text-[var(--st-danger)]"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                        {t('common.delete')}
                      </button>
                    )}
                  </DataCell>
                </tr>
              ))}
            </ResponsiveTable>
          )}
        </div>
      )}

      {/* TAB 4: Settings */}
      {tab === 'settings' && (
        <div className="space-y-6 max-w-2xl">
          <form
            onSubmit={(e) => {
              e.preventDefault();
              updateAppMut.mutate();
            }}
            className="st-surface rounded-xl p-5 space-y-4"
          >
            <h2 className="text-base font-semibold text-[var(--st-ink)]">{t('settings.generalTitle')}</h2>

            <div>
              <label htmlFor={setNameId} className="block text-sm font-medium text-[var(--st-ink)]">
                {t('apps.name')}
              </label>
              <input
                id={setNameId}
                type="text"
                required
                maxLength={80}
                value={setName}
                onChange={(e) => setSetName(e.target.value)}
                disabled={!canWrite}
                className="st-input mt-1"
              />
            </div>

            <div>
              <label htmlFor={setDescId} className="block text-sm font-medium text-[var(--st-ink)]">
                {t('apps.description')}
              </label>
              <textarea
                id={setDescId}
                rows={3}
                value={setDesc}
                onChange={(e) => setSetDesc(e.target.value)}
                disabled={!canWrite}
                className="st-textarea mt-1"
              />
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
              <div>
                <label htmlFor={setVisId} className="block text-sm font-medium text-[var(--st-ink)]">
                  {t('apps.visibility')}
                </label>
                <select
                  id={setVisId}
                  value={setVis}
                  onChange={(e) => setSetVis(e.target.value as AppVisibility)}
                  disabled={!canWrite}
                  className="st-select mt-1"
                >
                  <option value="public_link">{t('visibility.public_link')}</option>
                  <option value="password">{t('visibility.password')}</option>
                  <option value="private">{t('visibility.private')}</option>
                </select>
              </div>

              <div>
                <label htmlFor={setDefChId} className="block text-sm font-medium text-[var(--st-ink)]">
                  {t('settings.defaultChannel')}
                </label>
                <select
                  id={setDefChId}
                  value={setDefaultChannel}
                  onChange={(e) => setSetDefaultChannel(e.target.value)}
                  disabled={!canWrite}
                  className="st-select mt-1"
                >
                  {channels.map((c) => (
                    <option key={c.id} value={c.slug}>
                      {c.name} ({c.slug})
                    </option>
                  ))}
                </select>
              </div>
            </div>

            {setVis === 'password' && (
              <div>
                <label htmlFor={setPwId} className="block text-sm font-medium text-[var(--st-ink)]">
                  {t('apps.downloadPassword')}
                </label>
                <span className="block text-xs text-[var(--st-ink-muted)] mt-0.5">
                  {t('settings.passwordNote')}
                </span>
                <input
                  id={setPwId}
                  type="password"
                  value={setPw}
                  onChange={(e) => setSetPw(e.target.value)}
                  disabled={!canWrite}
                  placeholder={t('apps.downloadPasswordPlaceholder')}
                  className="st-input mt-1"
                />
              </div>
            )}

            {canWrite && (
              <div className="pt-2 flex justify-end">
                <button type="submit" disabled={updateAppMut.isPending} className="st-btn-primary">
                  <Check className="w-4 h-4" />
                  {updateAppMut.isPending ? t('common.saving') : t('common.save')}
                </button>
              </div>
            )}
          </form>

          {canWrite && (
            <section className="rounded-xl border border-red-600/30 bg-[var(--st-surface)] p-5 space-y-3">
              <h2 className="text-base font-semibold text-[var(--st-danger)]">
                {t('settings.dangerTitle')}
              </h2>
              <p className="text-sm text-[var(--st-ink-secondary)]">{t('settings.dangerDesc')}</p>
              <button
                type="button"
                onClick={() => {
                  setDeleteConfirmSlug('');
                  setDeleteAppOpen(true);
                }}
                className="st-btn-danger"
              >
                <Trash2 className="w-4 h-4" />
                {t('settings.deleteAppBtn')}
              </button>
            </section>
          )}
        </div>
      )}

      {/* Modals */}
      <UploadReleaseModal
        open={uploadOpen}
        onClose={() => setUploadOpen(false)}
        appSlug={app.slug}
        channels={channels}
        defaultChannelSlug={channelFilter || app.default_channel_slug}
      />

      {/* New Channel Modal */}
      <ModalDialog
        open={newChannelOpen}
        onClose={() => setNewChannelOpen(false)}
        title={t('appDetail.channelModalTitle')}
        maxWidth="28rem"
      >
        <form
          onSubmit={(e) => {
            e.preventDefault();
            createChannelMut.mutate();
          }}
          className="space-y-4"
        >
          <div>
            <label htmlFor={chSlugId} className="block text-sm font-medium text-[var(--st-ink)]">
              {t('appDetail.channelSlug')}
            </label>
            <input
              id={chSlugId}
              type="text"
              required
              autoFocus
              pattern="[a-z0-9][a-z0-9\-]{1,31}"
              value={chSlug}
              onChange={(e) => setChSlug(e.target.value.toLowerCase())}
              placeholder={t('appDetail.channelSlugPlaceholder')}
              data-error={`${chSlugId}-err`}
              className="st-input mt-1 font-mono"
            />
            <div id={`${chSlugId}-err`} className="field-error">
              <AlertCircle className="w-3.5 h-3.5 mt-0.5 shrink-0" aria-hidden="true" />
              <span>{t('apps.slugError')}</span>
            </div>
          </div>
          <div>
            <label htmlFor={chNameId} className="block text-sm font-medium text-[var(--st-ink)]">
              {t('appDetail.channelName')}
            </label>
            <input
              id={chNameId}
              type="text"
              required
              maxLength={64}
              value={chName}
              onChange={(e) => setChName(e.target.value)}
              placeholder={t('appDetail.channelNamePlaceholder')}
              className="st-input mt-1"
            />
          </div>
          <div>
            <label className="block text-sm font-medium text-[var(--st-ink)]">
              {t('appDetail.channelDesc')}
            </label>
            <input
              type="text"
              value={chDesc}
              onChange={(e) => setChDesc(e.target.value)}
              className="st-input mt-1"
            />
          </div>
          <div className="flex justify-end gap-2 pt-2 border-t border-[var(--st-border)]">
            <button type="button" onClick={() => setNewChannelOpen(false)} className="st-btn-secondary">
              {t('common.cancel')}
            </button>
            <button type="submit" disabled={createChannelMut.isPending} className="st-btn-primary">
              {createChannelMut.isPending ? t('common.creating') : t('common.create')}
            </button>
          </div>
        </form>
      </ModalDialog>

      {/* Changelog Edit Modal */}
      <ModalDialog
        open={Boolean(changelogRelease)}
        onClose={() => setChangelogRelease(null)}
        title={t('appDetail.changelogModalTitle')}
        maxWidth="32rem"
      >
        {changelogRelease && (
          <form
            onSubmit={(e) => {
              e.preventDefault();
              updateReleaseMut.mutate({ id: changelogRelease.id, changelog: changelogDraft });
            }}
            className="space-y-4"
          >
            <div className="flex items-center gap-2">
              <PlatformBadge platform={changelogRelease.platform} compact />
              <span className="font-mono text-sm font-semibold">
                v{changelogRelease.version_name} ({changelogRelease.version_code})
              </span>
            </div>
            <textarea
              rows={6}
              autoFocus
              value={changelogDraft}
              onChange={(e) => setChangelogDraft(e.target.value)}
              placeholder={t('appDetail.changelogPlaceholder')}
              className="st-textarea"
            />
            <div className="flex justify-end gap-2 pt-2 border-t border-[var(--st-border)]">
              <button type="button" onClick={() => setChangelogRelease(null)} className="st-btn-secondary">
                {t('common.cancel')}
              </button>
              <button type="submit" disabled={updateReleaseMut.isPending} className="st-btn-primary">
                {updateReleaseMut.isPending ? t('common.saving') : t('common.save')}
              </button>
            </div>
          </form>
        )}
      </ModalDialog>

      {/* OTA Links & QR Modal */}
      <ModalDialog
        open={Boolean(otaRelease)}
        onClose={() => setOtaRelease(null)}
        title={t('appDetail.otaModalTitle')}
        maxWidth="40rem"
      >
        {otaRelease && (() => {
          const urls = computeInstallUrls(otaRelease, origin);
          const rows: Array<{ label: string; value: string; openHref?: string }> = [
            { label: t('appDetail.directDownload'), value: urls.download_url, openHref: urls.download_url },
          ];
          if (urls.ios_itms_url) {
            rows.push({ label: t('appDetail.iosItms'), value: urls.ios_itms_url });
          }
          if (urls.ios_manifest_url) {
            rows.push({
              label: t('appDetail.iosManifest'),
              value: urls.ios_manifest_url,
              openHref: urls.ios_manifest_url,
            });
          }
          if (urls.harmony_ota_url) {
            rows.push({ label: t('appDetail.harmonyOta'), value: urls.harmony_ota_url });
          }
          if (urls.harmony_manifest_url) {
            rows.push({
              label: t('appDetail.harmonyManifest'),
              value: urls.harmony_manifest_url,
              openHref: urls.harmony_manifest_url,
            });
          }
          rows.push({ label: t('appDetail.sha256'), value: otaRelease.sha256 });

          return (
            <div className="space-y-4">
              <div className="flex flex-col sm:flex-row items-center sm:items-start gap-4">
                <QrCodeSvg value={urls.ios_itms_url || urls.harmony_ota_url || urls.download_url} size={140} />
                <div className="flex-1 min-w-0 space-y-1.5">
                  <div className="flex flex-wrap items-center gap-2">
                    <PlatformBadge platform={otaRelease.platform} />
                    <span className="font-mono text-sm font-semibold">
                      v{otaRelease.version_name} ({otaRelease.version_code}) #{otaRelease.release_number}
                    </span>
                  </div>
                  <p className="text-xs font-mono text-[var(--st-ink-secondary)] break-all">
                    {otaRelease.bundle_id}
                  </p>
                  <p className="text-xs text-[var(--st-ink-muted)] tabular-nums">
                    {otaRelease.file_name} · {formatBytes(otaRelease.file_size)}
                  </p>
                </div>
              </div>

              <div className="space-y-2.5 border-t border-[var(--st-border)] pt-3">
                {rows.map((r) => (
                  <div key={r.label} className="space-y-1">
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-xs font-medium text-[var(--st-ink-secondary)]">{r.label}</span>
                      <div className="flex items-center gap-1">
                        <button
                          type="button"
                          onClick={() => copyText(r.value)}
                          className="st-btn-ghost px-2 py-0.5 text-xs"
                        >
                          <Copy className="w-3 h-3" />
                          {t('common.copy')}
                        </button>
                        {r.openHref && (
                          <a
                            href={r.openHref}
                            target="_blank"
                            rel="noopener noreferrer"
                            className="st-btn-ghost px-2 py-0.5 text-xs"
                          >
                            <ExternalLink className="w-3 h-3" />
                            {t('common.open')}
                          </a>
                        )}
                      </div>
                    </div>
                    <div className="rounded-md border border-[var(--st-border)] bg-[var(--st-subtle)] px-2.5 py-1.5 font-mono text-xs break-all text-[var(--st-ink)]">
                      {r.value}
                    </div>
                  </div>
                ))}
              </div>
            </div>
          );
        })()}
      </ModalDialog>

      {/* Delete Release Confirm */}
      <ModalDialog
        open={Boolean(deleteReleaseTarget)}
        onClose={() => setDeleteReleaseTarget(null)}
        title={t('appDetail.deleteReleaseTitle')}
        maxWidth="26rem"
      >
        <div className="space-y-4">
          <p className="text-sm text-[var(--st-ink-secondary)]">{t('appDetail.deleteReleaseConfirm')}</p>
          {deleteReleaseTarget && (
            <div className="font-mono text-xs rounded-md bg-[var(--st-subtle)] px-3 py-2 border border-[var(--st-border)]">
              v{deleteReleaseTarget.version_name} ({deleteReleaseTarget.version_code}) · {deleteReleaseTarget.file_name}
            </div>
          )}
          <div className="flex justify-end gap-2 pt-2 border-t border-[var(--st-border)]">
            <button
              type="button"
              autoFocus
              onClick={() => setDeleteReleaseTarget(null)}
              className="st-btn-secondary"
            >
              {t('common.cancel')}
            </button>
            <button
              type="button"
              disabled={deleteReleaseMut.isPending}
              onClick={() => deleteReleaseTarget && deleteReleaseMut.mutate(deleteReleaseTarget.id)}
              className="st-btn-danger"
            >
              {deleteReleaseMut.isPending ? t('common.deleting') : t('common.delete')}
            </button>
          </div>
        </div>
      </ModalDialog>

      {/* Create Short Link Modal */}
      <ModalDialog
        open={newLinkOpen}
        onClose={() => setNewLinkOpen(false)}
        title={t('shortLinks.modalTitle')}
        maxWidth="32rem"
      >
        <form
          onSubmit={(e) => {
            e.preventDefault();
            createShortLinkMut.mutate();
          }}
          className="space-y-4"
        >
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label className="block text-sm font-medium text-[var(--st-ink)]">
                {t('shortLinks.targetType')}
              </label>
              <select
                value={linkTargetType}
                onChange={(e) => setLinkTargetType(e.target.value as ShortLinkTargetType)}
                className="st-select mt-1"
              >
                <option value="app">{t('shortLinks.targetApp')}</option>
                <option value="channel">{t('shortLinks.targetChannel')}</option>
                {releases.length > 0 && <option value="release">{t('shortLinks.targetRelease')}</option>}
              </select>
            </div>
            <div>
              <label className="block text-sm font-medium text-[var(--st-ink)]">
                {t('shortLinks.platformFilter')}
              </label>
              <select
                value={linkPlatform}
                onChange={(e) => setLinkPlatform(e.target.value as Platform | '')}
                className="st-select mt-1"
              >
                <option value="">{t('shortLinks.allPlatforms')}</option>
                <option value="android">Android</option>
                <option value="ios">iOS</option>
                <option value="harmony">{t('platform.harmony')}</option>
              </select>
            </div>
          </div>

          {linkTargetType === 'channel' && (
            <div>
              <label className="block text-sm font-medium text-[var(--st-ink)]">
                {t('shortLinks.channel')}
              </label>
              <select
                value={linkChannelSlug}
                onChange={(e) => setLinkChannelSlug(e.target.value)}
                className="st-select mt-1"
              >
                {channels.map((ch) => (
                  <option key={ch.id} value={ch.slug}>
                    {ch.name} ({ch.slug})
                  </option>
                ))}
              </select>
            </div>
          )}

          {linkTargetType === 'release' && (
            <div>
              <label className="block text-sm font-medium text-[var(--st-ink)]">
                {t('shortLinks.release')}
              </label>
              <select
                value={linkReleaseId}
                onChange={(e) => setLinkReleaseId(e.target.value)}
                required
                className="st-select mt-1 font-mono text-xs"
              >
                {releases.map((r) => (
                  <option key={r.id} value={r.id}>
                    [{r.platform}] v{r.version_name} ({r.version_code}) #{r.release_number}
                  </option>
                ))}
              </select>
            </div>
          )}

          <div>
            <label className="block text-sm font-medium text-[var(--st-ink)]">
              {t('shortLinks.customCode')}{' '}
              <span className="text-xs text-[var(--st-ink-muted)]">({t('common.optional')})</span>
            </label>
            <span className="block text-xs text-[var(--st-ink-muted)] mt-0.5">
              {t('shortLinks.customCodeHint')}
            </span>
            <input
              type="text"
              value={linkCode}
              onChange={(e) => setLinkCode(e.target.value.toLowerCase())}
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
                value={linkTitle}
                onChange={(e) => setLinkTitle(e.target.value)}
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
                value={linkPassword}
                onChange={(e) => setLinkPassword(e.target.value)}
                placeholder={t('shortLinks.passwordPlaceholder')}
                className="st-input mt-1"
              />
            </div>
          </div>

          <div className="flex justify-end gap-2 pt-2 border-t border-[var(--st-border)]">
            <button type="button" onClick={() => setNewLinkOpen(false)} className="st-btn-secondary">
              {t('common.cancel')}
            </button>
            <button type="submit" disabled={createShortLinkMut.isPending} className="st-btn-primary">
              <Link2 className="w-4 h-4" />
              {createShortLinkMut.isPending ? t('common.creating') : t('common.create')}
            </button>
          </div>
        </form>
      </ModalDialog>

      {/* Delete Short Link Confirm */}
      <ModalDialog
        open={Boolean(deleteLinkTarget)}
        onClose={() => setDeleteLinkTarget(null)}
        title={t('shortLinks.deleteTitle')}
        maxWidth="26rem"
      >
        <div className="space-y-4">
          <p className="text-sm text-[var(--st-ink-secondary)]">
            {t('shortLinks.deleteConfirm', { code: deleteLinkTarget?.code ?? '' })}
          </p>
          <div className="flex justify-end gap-2 pt-2 border-t border-[var(--st-border)]">
            <button type="button" autoFocus onClick={() => setDeleteLinkTarget(null)} className="st-btn-secondary">
              {t('common.cancel')}
            </button>
            <button
              type="button"
              disabled={deleteLinkMut.isPending}
              onClick={() => deleteLinkTarget && deleteLinkMut.mutate(deleteLinkTarget.id)}
              className="st-btn-danger"
            >
              {t('common.delete')}
            </button>
          </div>
        </div>
      </ModalDialog>

      {/* Delete App Confirm */}
      <ModalDialog
        open={deleteAppOpen}
        onClose={() => setDeleteAppOpen(false)}
        title={t('settings.deleteModalTitle')}
        maxWidth="28rem"
      >
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (deleteConfirmSlug.trim() === app.slug) deleteAppMut.mutate();
          }}
          className="space-y-4"
        >
          <p className="text-sm text-[var(--st-ink-secondary)]">{t('settings.dangerDesc')}</p>
          <div>
            <label className="block text-sm font-medium text-[var(--st-ink)]">
              {t('settings.deleteTypeSlug')}{' '}
              <code className="font-mono text-[var(--st-danger)]">{app.slug}</code>
            </label>
            <input
              type="text"
              value={deleteConfirmSlug}
              onChange={(e) => setDeleteConfirmSlug(e.target.value)}
              placeholder={app.slug}
              className="st-input mt-1.5 font-mono"
            />
          </div>
          <div className="flex justify-end gap-2 pt-2 border-t border-[var(--st-border)]">
            <button type="button" autoFocus onClick={() => setDeleteAppOpen(false)} className="st-btn-secondary">
              {t('common.cancel')}
            </button>
            <button
              type="submit"
              disabled={deleteConfirmSlug.trim() !== app.slug || deleteAppMut.isPending}
              className="st-btn-danger"
            >
              {deleteAppMut.isPending ? t('common.deleting') : t('settings.deleteAppBtn')}
            </button>
          </div>
        </form>
      </ModalDialog>

      <QrCodeModal
        open={Boolean(qrTarget)}
        onClose={() => setQrTarget(null)}
        title={qrTarget?.title || app.name}
        url={qrTarget?.url || ''}
      />
    </div>
  );
}
