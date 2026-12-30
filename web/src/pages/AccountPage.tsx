import React, { useId, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertCircle, Check, Monitor, Moon, Sun, Trash2 } from 'lucide-react';
import { RoleBadge } from '../components/BrandMarks';
import { DataCell, ResponsiveTable } from '../components/ResponsiveTable';
import { useToast } from '../components/Toast';
import { api } from '../lib/api';
import { formatDateTime, formatRelativeTime } from '../lib/format';
import { useI18n, type Locale } from '../lib/i18n';
import { useTheme, type ThemePreference } from '../lib/theme';
import type { User } from '../types/api';

export function AccountPage({
  user,
  currentSessionId,
}: {
  user: User;
  currentSessionId?: string | null;
}) {
  const { lang, setLang, t, formatApiError } = useI18n();
  const { preference, systemTheme, setPreference } = useTheme();
  const { showToast } = useToast();
  const queryClient = useQueryClient();

  const curPwId = useId();
  const newPwId = useId();

  const [currentPassword, setCurrentPassword] = useState('');
  const [newPassword, setNewPassword] = useState('');
  const [pwError, setPwError] = useState<string | null>(null);

  const { data: sessionsData, isLoading: sessionsLoading } = useQuery({
    queryKey: ['sessions'],
    queryFn: api.listSessions,
  });

  const pwMut = useMutation({
    mutationFn: api.changePassword,
    onSuccess: () => {
      setCurrentPassword('');
      setNewPassword('');
      setPwError(null);
      showToast(t('account.passwordUpdated'), 'success');
    },
    onError: (err) => setPwError(formatApiError(err)),
  });

  const revokeMut = useMutation({
    mutationFn: (id: string) => api.revokeSession(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['sessions'] });
      showToast(t('account.revokeSession'), 'success');
    },
    onError: (err) => showToast(formatApiError(err), 'error'),
  });

  const themeOptions: Array<{
    value: ThemePreference;
    label: string;
    icon: React.ComponentType<{ className?: string }>;
  }> = [
    {
      value: 'system',
      label: t('account.themeSystem', {
        mode: systemTheme === 'dark' ? t('account.themeDark') : t('account.themeLight'),
      }),
      icon: Monitor,
    },
    { value: 'light', label: t('account.themeLight'), icon: Sun },
    { value: 'dark', label: t('account.themeDark'), icon: Moon },
  ];

  return (
    <div className="space-y-6 max-w-4xl">
      <h1 className="text-xl font-semibold tracking-tight text-[var(--st-ink)]">
        {t('account.title')}
      </h1>

      {/* Profile Summary */}
      <section className="st-surface rounded-xl p-5 flex flex-wrap items-center justify-between gap-4">
        <div>
          <h2 className="text-base font-semibold text-[var(--st-ink)]">{user.display_name}</h2>
          <p className="mt-0.5 text-sm font-mono text-[var(--st-ink-secondary)]">
            @{user.username}
            {user.email ? ` · ${user.email}` : ''}
          </p>
        </div>
        <RoleBadge role={user.role} />
      </section>

      {/* Appearance & Language */}
      <section className="st-surface rounded-xl p-5 space-y-5">
        <h2 className="text-base font-semibold text-[var(--st-ink)]">
          {t('account.appearanceTitle')}
        </h2>

        <div className="space-y-2">
          <span className="block text-sm font-medium text-[var(--st-ink)]">
            {t('account.themeLabel')}
          </span>
          <div className="grid grid-cols-1 sm:grid-cols-3 gap-2">
            {themeOptions.map((opt) => {
              const Icon = opt.icon;
              const active = preference === opt.value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  onClick={() => setPreference(opt.value)}
                  aria-pressed={active}
                  className={`flex items-center gap-2.5 px-3.5 py-2.5 rounded-lg border text-sm font-medium transition-colors cursor-pointer ${
                    active
                      ? 'border-[var(--st-cobalt)] bg-[var(--st-cobalt-soft)] text-[var(--st-cobalt)]'
                      : 'border-[var(--st-border-strong)] bg-[var(--st-surface)] text-[var(--st-ink)] hover:bg-[var(--st-subtle)]'
                  }`}
                >
                  <Icon className="w-4 h-4 shrink-0" />
                  <span className="truncate">{opt.label}</span>
                </button>
              );
            })}
          </div>
        </div>

        <div className="space-y-2">
          <span className="block text-sm font-medium text-[var(--st-ink)]">
            {t('account.langLabel')}
          </span>
          <div className="inline-flex rounded-lg border border-[var(--st-border-strong)] bg-[var(--st-sidebar)] p-0.5">
            {(
              [
                ['zh-CN', '简体中文'],
                ['en-US', 'English'],
              ] as [Locale, string][]
            ).map(([code, label]) => (
              <button
                key={code}
                type="button"
                onClick={() => setLang(code)}
                aria-pressed={lang === code}
                className={`px-3.5 py-1.5 rounded-md text-sm font-medium transition-colors cursor-pointer ${
                  lang === code
                    ? 'bg-[var(--st-surface)] text-[var(--st-ink)] shadow-2xs'
                    : 'text-[var(--st-ink-secondary)] hover:text-[var(--st-ink)]'
                }`}
              >
                {label}
              </button>
            ))}
          </div>
        </div>
      </section>

      {/* Change Password */}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          setPwError(null);
          pwMut.mutate({ current_password: currentPassword, new_password: newPassword });
        }}
        className="st-surface rounded-xl p-5 space-y-4"
      >
        <h2 className="text-base font-semibold text-[var(--st-ink)]">{t('account.passwordTitle')}</h2>

        <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
          <div>
            <label htmlFor={curPwId} className="block text-sm font-medium text-[var(--st-ink)]">
              {t('account.currentPassword')}
            </label>
            <input
              id={curPwId}
              type="password"
              autoComplete="current-password"
              required
              value={currentPassword}
              onChange={(e) => setCurrentPassword(e.target.value)}
              data-error={`${curPwId}-err`}
              className="st-input mt-1"
            />
            <div id={`${curPwId}-err`} className="field-error">
              <AlertCircle className="w-3.5 h-3.5 mt-0.5 shrink-0" aria-hidden="true" />
              <span>{t('common.requiredError')}</span>
            </div>
          </div>
          <div>
            <label htmlFor={newPwId} className="block text-sm font-medium text-[var(--st-ink)]">
              {t('account.newPassword')}
            </label>
            <span id={`${newPwId}-hint`} className="block text-xs text-[var(--st-ink-muted)] mt-0.5">
              {t('auth.passwordHint')}
            </span>
            <input
              id={newPwId}
              type="password"
              autoComplete="new-password"
              required
              minLength={8}
              value={newPassword}
              onChange={(e) => setNewPassword(e.target.value)}
              aria-describedby={`${newPwId}-hint`}
              data-error={`${newPwId}-err`}
              className="st-input mt-1"
            />
            <div id={`${newPwId}-err`} className="field-error">
              <AlertCircle className="w-3.5 h-3.5 mt-0.5 shrink-0" aria-hidden="true" />
              <span>{t('auth.passwordError')}</span>
            </div>
          </div>
        </div>

        {pwError && (
          <div className="rounded-lg border border-red-600/25 bg-[var(--st-danger-soft)] px-3 py-2 text-xs text-[var(--st-danger)]">
            {pwError}
          </div>
        )}

        <div className="flex justify-end">
          <button type="submit" disabled={pwMut.isPending} className="st-btn-primary">
            <Check className="w-4 h-4" />
            {pwMut.isPending ? t('common.saving') : t('account.updatePassword')}
          </button>
        </div>
      </form>

      {/* Active Sessions */}
      <section className="space-y-3">
        <div>
          <h2 className="text-base font-semibold text-[var(--st-ink)]">{t('account.sessionsTitle')}</h2>
          <p className="mt-0.5 text-xs text-[var(--st-ink-secondary)]">{t('account.sessionsDesc')}</p>
        </div>

        {sessionsLoading ? (
          <div className="st-surface rounded-xl p-6 text-sm text-[var(--st-ink-muted)]">
            {t('common.loading')}
          </div>
        ) : (
          <ResponsiveTable
            caption={t('account.sessionsCaption')}
            headers={[
              t('account.colDevice'),
              t('account.colIp'),
              t('account.colLastSeen'),
              t('account.colExpires'),
              t('common.actions'),
            ]}
          >
            {(sessionsData?.sessions ?? []).map((sess) => {
              const isCurrent = Boolean(currentSessionId && sess.id === currentSessionId);
              return (
                <tr key={sess.id}>
                  <th scope="row">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="text-xs font-medium text-[var(--st-ink)] max-w-xs truncate">
                        {sess.user_agent || 'Browser Session'}
                      </span>
                      {isCurrent && (
                        <span className="px-1.5 py-0.5 text-[11px] font-medium rounded bg-[var(--st-cobalt-soft)] text-[var(--st-cobalt)]">
                          {t('account.currentSession')}
                        </span>
                      )}
                      {sess.remember_me && (
                        <span className="px-1.5 py-0.5 text-[11px] font-mono rounded bg-[var(--st-subtle)] text-[var(--st-ink-muted)]">
                          {t('account.rememberBadge')}
                        </span>
                      )}
                    </div>
                  </th>
                  <DataCell label={t('account.colIp')} className="font-mono text-xs text-[var(--st-ink-secondary)]">
                    {sess.ip_address || '—'}
                  </DataCell>
                  <DataCell label={t('account.colLastSeen')} className="text-xs text-[var(--st-ink-secondary)]">
                    {formatRelativeTime(sess.last_seen_at, lang)}
                  </DataCell>
                  <DataCell label={t('account.colExpires')} className="text-xs text-[var(--st-ink-secondary)]">
                    {formatDateTime(sess.expires_at, lang)}
                  </DataCell>
                  <DataCell label={t('common.actions')}>
                    {!isCurrent && (
                      <button
                        type="button"
                        onClick={() => revokeMut.mutate(sess.id)}
                        className="st-btn-ghost px-2 py-1 text-xs text-[var(--st-danger)]"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                        {t('account.revokeSession')}
                      </button>
                    )}
                  </DataCell>
                </tr>
              );
            })}
          </ResponsiveTable>
        )}
      </section>
    </div>
  );
}
