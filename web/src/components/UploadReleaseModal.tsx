import React, { useEffect, useId, useRef, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertCircle, CheckCircle2, ExternalLink, FileArchive, UploadCloud } from 'lucide-react';
import { ModalDialog } from './ModalDialog';
import { PlatformBadge } from './BrandMarks';
import { api } from '../lib/api';
import { withBasePath } from '../lib/basePath';
import { formatBytes, truncateHash } from '../lib/format';
import { useI18n } from '../lib/i18n';
import { useToast } from './Toast';
import type { Channel, InstallUrls, Release } from '../types/api';

interface UploadReleaseModalProps {
  open: boolean;
  onClose: () => void;
  appSlug?: string;
  channels?: Channel[];
  defaultChannelSlug?: string;
  onUploaded?: (release: Release) => void;
}

export function UploadReleaseModal({
  open,
  onClose,
  appSlug: lockedSlug,
  channels: providedChannels,
  defaultChannelSlug,
  onUploaded,
}: UploadReleaseModalProps) {
  const { t, formatApiError } = useI18n();
  const { showToast } = useToast();
  const queryClient = useQueryClient();
  const fileInputRef = useRef<HTMLInputElement>(null);
  const appSelectId = useId();
  const channelSelectId = useId();
  const changelogId = useId();

  const [selectedSlug, setSelectedSlug] = useState(lockedSlug || '');
  const [selectedChannel, setSelectedChannel] = useState(defaultChannelSlug || 'release');
  const [file, setFile] = useState<File | null>(null);
  const [changelog, setChangelog] = useState('');
  const [dragging, setDragging] = useState(false);
  const [uploading, setUploading] = useState(false);
  const [progress, setProgress] = useState(0);
  const [uploadedBytes, setUploadedBytes] = useState(0);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [result, setResult] = useState<{ release: Release; install_urls?: InstallUrls } | null>(null);

  const { data: appsData } = useQuery({
    queryKey: ['apps'],
    queryFn: api.listApps,
    enabled: open && !lockedSlug,
  });

  const activeSlug = lockedSlug || selectedSlug;

  const { data: fetchedChannels } = useQuery({
    queryKey: ['channels', activeSlug],
    queryFn: () => api.listChannels(activeSlug),
    enabled: open && Boolean(activeSlug) && !providedChannels,
  });

  const channelList = providedChannels ?? fetchedChannels?.channels ?? [];

  useEffect(() => {
    if (lockedSlug) setSelectedSlug(lockedSlug);
  }, [lockedSlug]);

  useEffect(() => {
    if (!lockedSlug && !selectedSlug && appsData?.apps.length) {
      setSelectedSlug(appsData.apps[0].app.slug);
    }
  }, [lockedSlug, selectedSlug, appsData]);

  useEffect(() => {
    if (defaultChannelSlug) {
      setSelectedChannel(defaultChannelSlug);
    } else if (channelList.length > 0 && !channelList.some((c) => c.slug === selectedChannel)) {
      const def = channelList.find((c) => c.is_default) ?? channelList[0];
      setSelectedChannel(def.slug);
    }
  }, [defaultChannelSlug, channelList, selectedChannel]);

  const resetForm = () => {
    setFile(null);
    setChangelog('');
    setProgress(0);
    setUploadedBytes(0);
    setErrorMsg(null);
    setResult(null);
    if (fileInputRef.current) fileInputRef.current.value = '';
  };

  const handleClose = () => {
    if (uploading) return;
    resetForm();
    onClose();
  };

  const pickFile = (candidate: File | null | undefined) => {
    if (!candidate) return;
    setFile(candidate);
    setErrorMsg(null);
    setResult(null);
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!activeSlug) return;
    if (!file) {
      setErrorMsg(t('upload.fileRequired'));
      return;
    }

    setUploading(true);
    setProgress(0);
    setUploadedBytes(0);
    setErrorMsg(null);

    try {
      const res = await api.uploadRelease(
        activeSlug,
        { file, channel: selectedChannel, changelog },
        (pct, loaded) => {
          setProgress(pct);
          setUploadedBytes(loaded);
        },
      );
      setProgress(100);
      setResult(res);
      showToast(t('upload.successTitle'), 'success');
      queryClient.invalidateQueries({ queryKey: ['overview'] });
      queryClient.invalidateQueries({ queryKey: ['apps'] });
      queryClient.invalidateQueries({ queryKey: ['app', activeSlug] });
      queryClient.invalidateQueries({ queryKey: ['releases', activeSlug] });
      onUploaded?.(res.release);
    } catch (err) {
      setErrorMsg(formatApiError(err));
    } finally {
      setUploading(false);
    }
  };

  return (
    <ModalDialog
      open={open}
      onClose={handleClose}
      title={t('upload.title')}
      maxWidth="38rem"
      closedBy={uploading ? 'none' : 'any'}
    >
      {result ? (
        <div className="space-y-4">
          <div className="flex items-start gap-3 p-3.5 rounded-lg border border-emerald-600/25 bg-[var(--st-success-soft)]">
            <CheckCircle2 className="w-5 h-5 text-[var(--st-success)] shrink-0 mt-0.5" />
            <div className="min-w-0 flex-1">
              <p className="text-sm font-semibold text-[var(--st-ink)]">{t('upload.successTitle')}</p>
              <div className="mt-2 flex flex-wrap items-center gap-2">
                <PlatformBadge platform={result.release.platform} />
                <span className="font-mono text-sm font-semibold text-[var(--st-ink)] tabular-nums">
                  v{result.release.version_name} ({result.release.version_code})
                </span>
                <span className="text-xs text-[var(--st-ink-secondary)] tabular-nums">
                  #{result.release.release_number} · {formatBytes(result.release.file_size)}
                </span>
              </div>
              <dl className="mt-3 grid grid-cols-1 sm:grid-cols-2 gap-2 text-xs">
                <div>
                  <dt className="text-[var(--st-ink-muted)]">{t('pub.bundleId')}</dt>
                  <dd className="font-mono text-[var(--st-ink)] break-all">{result.release.bundle_id}</dd>
                </div>
                <div>
                  <dt className="text-[var(--st-ink-muted)]">{t('appDetail.sha256')}</dt>
                  <dd className="font-mono text-[var(--st-ink)]">{truncateHash(result.release.sha256)}</dd>
                </div>
              </dl>
            </div>
          </div>

          <div className="flex flex-wrap justify-end gap-2 pt-2 border-t border-[var(--st-border)]">
            <a
              href={withBasePath(`/d/${activeSlug}`)}
              target="_blank"
              rel="noopener noreferrer"
              className="st-btn-secondary"
            >
              <ExternalLink className="w-4 h-4" />
              {t('upload.viewOta')}
            </a>
            <button type="button" onClick={resetForm} className="st-btn-secondary">
              {t('upload.uploadAnother')}
            </button>
            <button type="button" onClick={handleClose} className="st-btn-primary">
              {t('common.close')}
            </button>
          </div>
        </div>
      ) : (
        <form onSubmit={handleSubmit} className="space-y-4">
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            {!lockedSlug && (
              <div>
                <label htmlFor={appSelectId} className="block text-xs font-medium text-[var(--st-ink-secondary)] mb-1">
                  {t('upload.selectApp')}
                </label>
                <select
                  id={appSelectId}
                  value={selectedSlug}
                  onChange={(e) => setSelectedSlug(e.target.value)}
                  required
                  disabled={uploading}
                  className="st-select"
                >
                  {(appsData?.apps ?? []).map(({ app }) => (
                    <option key={app.id} value={app.slug}>
                      {app.name} (/{app.slug})
                    </option>
                  ))}
                </select>
              </div>
            )}

            <div className={lockedSlug ? 'sm:col-span-2' : ''}>
              <label htmlFor={channelSelectId} className="block text-xs font-medium text-[var(--st-ink-secondary)] mb-1">
                {t('upload.selectChannel')}
              </label>
              <select
                id={channelSelectId}
                value={selectedChannel}
                onChange={(e) => setSelectedChannel(e.target.value)}
                disabled={uploading}
                className="st-select"
              >
                {channelList.length > 0 ? (
                  channelList.map((ch) => (
                    <option key={ch.id} value={ch.slug}>
                      {ch.name} ({ch.slug})
                    </option>
                  ))
                ) : (
                  <option value="release">Release (release)</option>
                )}
              </select>
            </div>
          </div>

          <div>
            <input
              ref={fileInputRef}
              type="file"
              accept=".apk,.ipa,.hap,.app"
              disabled={uploading}
              onChange={(e) => pickFile(e.target.files?.[0])}
              className="visually-hidden"
            />
            <div
              onDragOver={(e) => {
                e.preventDefault();
                if (!uploading) setDragging(true);
              }}
              onDragLeave={() => setDragging(false)}
              onDrop={(e) => {
                e.preventDefault();
                setDragging(false);
                if (!uploading) pickFile(e.dataTransfer.files?.[0]);
              }}
              onClick={() => !uploading && fileInputRef.current?.click()}
              role="button"
              tabIndex={uploading ? -1 : 0}
              onKeyDown={(e) => {
                if (!uploading && (e.key === 'Enter' || e.key === ' ')) {
                  e.preventDefault();
                  fileInputRef.current?.click();
                }
              }}
              className={`rounded-lg border border-dashed p-5 text-center transition-colors cursor-pointer ${
                dragging
                  ? 'border-[var(--st-brand)] bg-[var(--st-brand-soft)]'
                  : 'border-[var(--st-border-strong)] bg-[var(--st-subtle)]/50 hover:bg-[var(--st-subtle)]'
              }`}
            >
              {file ? (
                <div className="flex items-center justify-between gap-3 text-left">
                  <div className="flex items-center gap-3 min-w-0">
                    <div className="w-10 h-10 rounded-lg bg-[var(--st-surface)] border border-[var(--st-border)] flex items-center justify-center shrink-0">
                      <FileArchive className="w-5 h-5 text-[var(--st-brand-mark)]" />
                    </div>
                    <div className="min-w-0">
                      <p className="text-sm font-medium text-[var(--st-ink)] truncate">{file.name}</p>
                      <p className="text-xs text-[var(--st-ink-secondary)] tabular-nums">
                        {formatBytes(file.size)}
                      </p>
                    </div>
                  </div>
                  {!uploading && (
                    <span className="text-xs font-medium text-[var(--st-accent)] shrink-0">
                      {t('upload.changeFile')}
                    </span>
                  )}
                </div>
              ) : (
                <div className="flex flex-col items-center gap-2 py-2">
                  <UploadCloud className="w-7 h-7 text-[var(--st-brand-mark)]" />
                  <p className="text-sm font-medium text-[var(--st-ink)]">{t('upload.dropzoneTitle')}</p>
                  <p className="text-xs text-[var(--st-ink-secondary)] max-w-md">
                    {t('upload.dropzoneHint')}
                  </p>
                </div>
              )}
            </div>
          </div>

          <div>
            <label htmlFor={changelogId} className="block text-xs font-medium text-[var(--st-ink-secondary)] mb-1">
              {t('upload.changelog')} <span className="text-[var(--st-ink-muted)]">({t('common.optional')})</span>
            </label>
            <textarea
              id={changelogId}
              rows={3}
              value={changelog}
              onChange={(e) => setChangelog(e.target.value)}
              placeholder={t('upload.changelogPlaceholder')}
              disabled={uploading}
              className="st-textarea"
            />
          </div>

          {uploading && (
            <div className="space-y-1.5" role="status" aria-live="polite">
              <div className="flex items-center justify-between text-xs">
                <span className="font-medium text-[var(--st-ink)]">
                  {progress < 100 ? t('upload.uploading') : t('upload.parsing')}
                </span>
                <span className="font-mono text-[var(--st-ink-secondary)] tabular-nums">
                  {progress}%{file ? ` · ${formatBytes(uploadedBytes)} / ${formatBytes(file.size)}` : ''}
                </span>
              </div>
              <div className="h-2 rounded-full bg-[var(--st-subtle)] overflow-hidden">
                <div
                  className="h-full bg-[var(--st-brand)] transition-all duration-150"
                  style={{ width: `${progress}%` }}
                />
              </div>
            </div>
          )}

          {errorMsg && (
            <div className="flex items-start gap-2 rounded-lg border border-red-600/25 bg-[var(--st-danger-soft)] px-3 py-2.5 text-xs text-[var(--st-danger)]">
              <AlertCircle className="w-4 h-4 shrink-0 mt-0.5" />
              <span>{errorMsg}</span>
            </div>
          )}

          <div className="flex justify-end gap-2 pt-2 border-t border-[var(--st-border)]">
            <button type="button" onClick={handleClose} disabled={uploading} className="st-btn-secondary">
              {t('common.cancel')}
            </button>
            <button type="submit" disabled={uploading || !activeSlug} className="st-btn-primary">
              <UploadCloud className="w-4 h-4" />
              {uploading ? t('upload.uploading') : t('upload.submit')}
            </button>
          </div>
        </form>
      )}
    </ModalDialog>
  );
}
