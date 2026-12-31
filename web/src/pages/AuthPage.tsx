import React, { useId, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { AlertCircle, Languages, Moon, Sun } from 'lucide-react';
import { AndroidGlyph, AppleGlyph, HarmonyGlyph, StribeLogoMark } from '../components/BrandMarks';
import { api } from '../lib/api';
import { useI18n } from '../lib/i18n';
import { useNavigate } from '../lib/router';
import { useTheme } from '../lib/theme';

interface AuthPageProps {
  mode: 'login' | 'setup';
  version?: string;
  storageBackend?: string;
}

export function AuthPage({ mode, version, storageBackend }: AuthPageProps) {
  const { lang, toggleLang, t, formatApiError } = useI18n();
  const { resolved, toggleCompact } = useTheme();
  const navigate = useNavigate();
  const queryClient = useQueryClient();

  const usernameId = useId();
  const displayNameId = useId();
  const emailId = useId();
  const passwordId = useId();
  const confirmId = useId();
  const rememberId = useId();

  const [username, setUsername] = useState(mode === 'setup' ? 'admin' : '');
  const [displayName, setDisplayName] = useState('');
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [confirmPassword, setConfirmPassword] = useState('');
  const [rememberMe, setRememberMe] = useState(true);
  const [submitting, setSubmitting] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setErrorMsg(null);

    if (mode === 'setup' && password !== confirmPassword) {
      setErrorMsg(t('auth.passwordMismatch'));
      return;
    }

    setSubmitting(true);
    try {
      if (mode === 'setup') {
        await api.bootstrap({
          username: username.trim(),
          password,
          display_name: displayName.trim() || undefined,
          email: email.trim() || undefined,
        });
      } else {
        await api.login({
          username: username.trim(),
          password,
          remember_me: rememberMe,
        });
      }
      await queryClient.invalidateQueries({ queryKey: ['auth-status'] });
      await queryClient.invalidateQueries({ queryKey: ['auth-me'] });
      navigate('/', { replace: true });
    } catch (err) {
      setErrorMsg(formatApiError(err));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="min-h-dvh grid grid-cols-1 lg:grid-cols-12 bg-[var(--st-canvas)] text-[var(--st-ink)]">
      {/* Left Brand & Tri-Platform Architecture Column */}
      <aside className="lg:col-span-5 xl:col-span-5 flex flex-col justify-between p-8 md:p-10 lg:p-12 border-b lg:border-b-0 lg:border-r border-[var(--st-border)] bg-[var(--st-sidebar)]">
        <div>
          <div className="flex items-center gap-3">
            <StribeLogoMark className="w-8 h-8" />
            <span className="text-lg font-semibold tracking-tight">Stribe</span>
          </div>

          <h1 className="mt-8 text-2xl md:text-3xl font-semibold tracking-tight leading-tight text-[var(--st-ink)]">
            {t('brand.tagline')}
          </h1>
          <p className="mt-3 text-sm leading-relaxed text-[var(--st-ink-secondary)] max-w-md">
            {t('brand.summary')}
          </p>

          <dl className="mt-10 divide-y divide-[var(--st-border)] border-y border-[var(--st-border)]">
            <div className="py-4 flex items-start gap-3">
              <AndroidGlyph className="w-5 h-5 text-emerald-700 dark:text-emerald-400 mt-0.5 shrink-0" />
              <div>
                <dt className="text-sm font-semibold text-[var(--st-ink)]">{t('auth.archAndroid')}</dt>
                <dd className="mt-0.5 text-xs leading-relaxed text-[var(--st-ink-secondary)]">
                  {t('auth.archAndroidDesc')}
                </dd>
              </div>
            </div>

            <div className="py-4 flex items-start gap-3">
              <AppleGlyph className="w-5 h-5 text-[var(--st-ink)] mt-0.5 shrink-0" />
              <div>
                <dt className="text-sm font-semibold text-[var(--st-ink)]">{t('auth.archIos')}</dt>
                <dd className="mt-0.5 text-xs leading-relaxed text-[var(--st-ink-secondary)]">
                  {t('auth.archIosDesc')}
                </dd>
              </div>
            </div>

            <div className="py-4 flex items-start gap-3">
              <HarmonyGlyph className="w-5 h-5 text-[var(--st-accent)] mt-0.5 shrink-0" />
              <div>
                <dt className="text-sm font-semibold text-[var(--st-ink)]">{t('auth.archHarmony')}</dt>
                <dd className="mt-0.5 text-xs leading-relaxed text-[var(--st-ink-secondary)]">
                  {t('auth.archHarmonyDesc')}
                </dd>
              </div>
            </div>
          </dl>
        </div>

        <div className="mt-8 flex flex-wrap items-center gap-x-4 gap-y-1 text-xs font-mono text-[var(--st-ink-muted)]">
          <span>Stribe {version ? `v${version}` : 'v0.1'}</span>
          {storageBackend && <span>storage: {storageBackend}</span>}
          <span>Apache-2.0</span>
        </div>
      </aside>

      {/* Right Authentication Form Column */}
      <main className="lg:col-span-7 xl:col-span-7 flex flex-col">
        <div className="flex items-center justify-end gap-1.5 px-6 py-4">
          <button
            type="button"
            onClick={toggleLang}
            aria-label={t('nav.switchLang')}
            className="st-btn-ghost px-2.5 py-1.5 text-xs"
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
        </div>

        <div className="flex-1 flex items-center justify-center px-6 pb-12">
          <div className="w-full max-w-md st-surface rounded-xl p-6 md:p-8 shadow-sm">
            <h2 className="text-xl font-semibold tracking-tight text-[var(--st-ink)]">
              {mode === 'setup' ? t('auth.setupTitle') : t('auth.loginTitle')}
            </h2>
            <p className="mt-1.5 text-sm text-[var(--st-ink-secondary)] leading-relaxed">
              {mode === 'setup' ? t('auth.setupDesc') : t('auth.loginDesc')}
            </p>

            <form onSubmit={handleSubmit} className="mt-6 space-y-4">
              <div>
                <label htmlFor={usernameId} className="block text-sm font-medium text-[var(--st-ink)]">
                  {t('auth.username')}
                </label>
                {mode === 'setup' && (
                  <span id={`${usernameId}-hint`} className="block text-xs text-[var(--st-ink-muted)] mt-0.5">
                    {t('auth.usernameHint')}
                  </span>
                )}
                <input
                  id={usernameId}
                  name="username"
                  type="text"
                  autoComplete="username"
                  required
                  minLength={mode === 'setup' ? 3 : 1}
                  maxLength={32}
                  pattern={mode === 'setup' ? '[a-zA-Z0-9._-]{3,32}' : undefined}
                  value={username}
                  onChange={(e) => setUsername(e.target.value)}
                  aria-describedby={mode === 'setup' ? `${usernameId}-hint` : undefined}
                  data-error={`${usernameId}-error`}
                  className="st-input mt-1.5 font-mono"
                />
                <div id={`${usernameId}-error`} className="field-error">
                  <AlertCircle className="w-3.5 h-3.5 mt-0.5 shrink-0" aria-hidden="true" />
                  <span>{t('auth.usernameError')}</span>
                </div>
              </div>

              {mode === 'setup' && (
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                  <div>
                    <label htmlFor={displayNameId} className="block text-sm font-medium text-[var(--st-ink)]">
                      {t('auth.displayName')}
                    </label>
                    <input
                      id={displayNameId}
                      name="display_name"
                      type="text"
                      value={displayName}
                      onChange={(e) => setDisplayName(e.target.value)}
                      placeholder={t('auth.displayNamePlaceholder')}
                      className="st-input mt-1.5"
                    />
                  </div>
                  <div>
                    <label htmlFor={emailId} className="block text-sm font-medium text-[var(--st-ink)]">
                      {t('auth.email')}
                    </label>
                    <input
                      id={emailId}
                      name="email"
                      type="email"
                      autoComplete="email"
                      value={email}
                      onChange={(e) => setEmail(e.target.value)}
                      placeholder={t('auth.emailPlaceholder')}
                      data-error={`${emailId}-error`}
                      className="st-input mt-1.5"
                    />
                    <div id={`${emailId}-error`} className="field-error">
                      <AlertCircle className="w-3.5 h-3.5 mt-0.5 shrink-0" aria-hidden="true" />
                      <span>{t('auth.emailError')}</span>
                    </div>
                  </div>
                </div>
              )}

              <div>
                <label htmlFor={passwordId} className="block text-sm font-medium text-[var(--st-ink)]">
                  {t('auth.password')}
                </label>
                {mode === 'setup' && (
                  <span id={`${passwordId}-hint`} className="block text-xs text-[var(--st-ink-muted)] mt-0.5">
                    {t('auth.passwordHint')}
                  </span>
                )}
                <input
                  id={passwordId}
                  name="password"
                  type="password"
                  autoComplete={mode === 'setup' ? 'new-password' : 'current-password'}
                  required
                  minLength={mode === 'setup' ? 8 : 1}
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  aria-describedby={mode === 'setup' ? `${passwordId}-hint` : undefined}
                  data-error={`${passwordId}-error`}
                  className="st-input mt-1.5"
                />
                <div id={`${passwordId}-error`} className="field-error">
                  <AlertCircle className="w-3.5 h-3.5 mt-0.5 shrink-0" aria-hidden="true" />
                  <span>{mode === 'setup' ? t('auth.passwordError') : t('common.requiredError')}</span>
                </div>
              </div>

              {mode === 'setup' ? (
                <div>
                  <label htmlFor={confirmId} className="block text-sm font-medium text-[var(--st-ink)]">
                    {t('auth.confirmPassword')}
                  </label>
                  <input
                    id={confirmId}
                    name="confirm_password"
                    type="password"
                    autoComplete="new-password"
                    required
                    minLength={8}
                    value={confirmPassword}
                    onChange={(e) => setConfirmPassword(e.target.value)}
                    data-error={`${confirmId}-error`}
                    className="st-input mt-1.5"
                  />
                  <div id={`${confirmId}-error`} className="field-error">
                    <AlertCircle className="w-3.5 h-3.5 mt-0.5 shrink-0" aria-hidden="true" />
                    <span>{t('auth.passwordError')}</span>
                  </div>
                </div>
              ) : (
                <div className="flex items-center gap-2 pt-0.5">
                  <input
                    id={rememberId}
                    type="checkbox"
                    checked={rememberMe}
                    onChange={(e) => setRememberMe(e.target.checked)}
                    className="w-4 h-4 rounded border-[var(--st-border-strong)]"
                  />
                  <label htmlFor={rememberId} className="text-sm text-[var(--st-ink-secondary)] select-none">
                    {t('auth.rememberMe')}
                  </label>
                </div>
              )}

              {errorMsg && (
                <div
                  role="alert"
                  className="flex items-start gap-2 rounded-lg border border-red-600/25 bg-[var(--st-danger-soft)] px-3 py-2.5 text-sm text-[var(--st-danger)]"
                >
                  <AlertCircle className="w-4 h-4 mt-0.5 shrink-0" />
                  <span>{errorMsg}</span>
                </div>
              )}

              <button
                type="submit"
                disabled={submitting}
                className="st-btn-primary w-full py-2.5 mt-2"
              >
                {submitting
                  ? mode === 'setup'
                    ? t('auth.creatingAdmin')
                    : t('auth.signingIn')
                  : mode === 'setup'
                    ? t('auth.createAdmin')
                    : t('auth.signIn')}
              </button>
            </form>
          </div>
        </div>
      </main>
    </div>
  );
}
