import React, { useId, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertCircle, Check, Copy, KeyRound, Plus, ShieldAlert, Trash2 } from 'lucide-react';
import { ModalDialog } from '../components/ModalDialog';
import { DataCell, ResponsiveTable } from '../components/ResponsiveTable';
import { useToast } from '../components/Toast';
import { api } from '../lib/api';
import { copyToClipboard, formatDateTime, formatRelativeTime, getPublicOrigin } from '../lib/format';
import { useI18n } from '../lib/i18n';
import { ALL_TOKEN_SCOPES, type ApiToken, type TokenScope, type User } from '../types/api';

const DEFAULT_SCOPES: TokenScope[] = ['apps:read', 'releases:read', 'releases:write'];

export function TokensPage({ user, publicUrl }: { user: User; publicUrl?: string }) {
  const { lang, t, formatApiError } = useI18n();
  const { showToast } = useToast();
  const queryClient = useQueryClient();

  const [createOpen, setCreateOpen] = useState(false);
  const [name, setName] = useState('');
  const [scopes, setScopes] = useState<TokenScope[]>(DEFAULT_SCOPES);
  const [expiresInDays, setExpiresInDays] = useState<string>('90');
  const [formError, setFormError] = useState<string | null>(null);

  const [createdPlaintext, setCreatedPlaintext] = useState<{ name: string; token: string } | null>(null);
  const [revokeTarget, setRevokeTarget] = useState<ApiToken | null>(null);
  const [snippetTab, setSnippetTab] = useState<'curl' | 'gha'>('curl');

  const nameId = useId();
  const expiryId = useId();

  const { data, isLoading, error } = useQuery({
    queryKey: ['tokens'],
    queryFn: api.listTokens,
  });

  const createMut = useMutation({
    mutationFn: api.createToken,
    onSuccess: (res) => {
      queryClient.invalidateQueries({ queryKey: ['tokens'] });
      setCreateOpen(false);
      setCreatedPlaintext({ name: res.token.name, token: res.plaintext_token });
      setName('');
      setScopes(DEFAULT_SCOPES);
      setExpiresInDays('90');
      setFormError(null);
    },
    onError: (err) => setFormError(formatApiError(err)),
  });

  const revokeMut = useMutation({
    mutationFn: (id: string) => api.revokeToken(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['tokens'] });
      setRevokeTarget(null);
      showToast(t('common.revoked'), 'success');
    },
    onError: (err) => showToast(formatApiError(err), 'error'),
  });

  const origin = getPublicOrigin(publicUrl);
  const availableScopes = ALL_TOKEN_SCOPES.filter((s) => s !== 'admin' || user.role === 'admin');

  const toggleScope = (scope: TokenScope) => {
    setScopes((prev) => (prev.includes(scope) ? prev.filter((s) => s !== scope) : [...prev, scope]));
  };

  const handleCreate = (e: React.FormEvent) => {
    e.preventDefault();
    setFormError(null);
    if (scopes.length === 0) {
      setFormError(t('tokens.scopeRequired'));
      return;
    }
    const days = expiresInDays ? Number(expiresInDays) : undefined;
    createMut.mutate({
      name: name.trim(),
      scopes,
      expires_in_days: days && days > 0 ? days : undefined,
    });
  };

  const copyText = async (val: string) => {
    const ok = await copyToClipboard(val);
    showToast(ok ? t('common.copied') : t('common.copyFailed'), ok ? 'success' : 'error');
  };

  const curlSnippet = `curl -fsSL -X POST "${origin}/api/v1/apps/my-app/releases" \\
  -H "Authorization: Bearer \${STRIBE_TOKEN}" \\
  -F "file=@./build/app-release.apk" \\
  -F "channel=beta" \\
  -F "changelog=CI build \${GITHUB_SHA::7}"`;

  const ghaSnippet = `- name: Upload build to Stribe
  env:
    STRIBE_URL: ${origin}
    STRIBE_TOKEN: \${{ secrets.STRIBE_TOKEN }}
  run: |
    curl -fsSL -X POST "\${STRIBE_URL}/api/v1/apps/my-app/releases" \\
      -H "Authorization: Bearer \${STRIBE_TOKEN}" \\
      -F "file=@./dist/app-release.ipa" \\
      -F "channel=beta" \\
      -F "changelog=Commit \${{ github.sha }}"`;

  const activeSnippet = snippetTab === 'curl' ? curlSnippet : ghaSnippet;

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold tracking-tight text-[var(--st-ink)]">
            {t('tokens.title')}
          </h1>
          <p className="mt-1 text-sm text-[var(--st-ink-secondary)] max-w-2xl">
            {t('tokens.subtitle')}
          </p>
        </div>
        <button
          type="button"
          onClick={() => {
            setFormError(null);
            setCreateOpen(true);
          }}
          className="st-btn-primary"
        >
          <Plus className="w-4 h-4" />
          {t('tokens.createBtn')}
        </button>
      </div>

      {error ? (
        <div className="st-surface rounded-xl p-6 text-sm text-[var(--st-danger)]">
          {formatApiError(error)}
        </div>
      ) : isLoading ? (
        <div className="st-surface rounded-xl p-8 text-sm text-[var(--st-ink-muted)]">
          {t('common.loading')}
        </div>
      ) : (data?.tokens.length ?? 0) === 0 ? (
        <div className="st-surface rounded-xl p-10 text-center text-sm text-[var(--st-ink-secondary)]">
          {t('tokens.empty')}
        </div>
      ) : (
        <ResponsiveTable
          caption={t('tokens.tableCaption')}
          headers={[
            t('tokens.colName'),
            t('tokens.colPrefix'),
            t('tokens.colScopes'),
            t('tokens.colLastUsed'),
            t('tokens.colExpires'),
            t('common.status'),
            t('common.actions'),
          ]}
        >
          {(data?.tokens ?? []).map((tok) => {
            const isRevoked = Boolean(tok.revoked_at);
            const isExpired = Boolean(tok.expires_at && new Date(tok.expires_at) <= new Date());
            const statusLabel = isRevoked
              ? t('common.revoked')
              : isExpired
                ? t('common.expired')
                : t('common.active');
            return (
              <tr key={tok.id} className={isRevoked || isExpired ? 'opacity-65' : ''}>
                <th scope="row">
                  <div className="font-semibold text-[var(--st-ink)]">{tok.name}</div>
                  <div className="text-xs font-normal text-[var(--st-ink-muted)]">
                    {formatDateTime(tok.created_at, lang)}
                  </div>
                </th>
                <DataCell label={t('tokens.colPrefix')} className="font-mono text-xs text-[var(--st-ink-secondary)]">
                  {tok.token_prefix}…
                </DataCell>
                <DataCell label={t('tokens.colScopes')}>
                  <div className="flex flex-wrap gap-1">
                    {tok.scopes.map((sc) => (
                      <span
                        key={sc}
                        className="px-1.5 py-0.5 rounded text-[11px] font-mono bg-[var(--st-subtle)] border border-[var(--st-border)] text-[var(--st-ink-secondary)]"
                      >
                        {sc}
                      </span>
                    ))}
                  </div>
                </DataCell>
                <DataCell label={t('tokens.colLastUsed')} className="text-xs text-[var(--st-ink-secondary)]">
                  {tok.last_used_at ? formatRelativeTime(tok.last_used_at, lang) : t('common.never')}
                </DataCell>
                <DataCell label={t('tokens.colExpires')} className="text-xs text-[var(--st-ink-secondary)]">
                  {tok.expires_at ? formatDateTime(tok.expires_at, lang) : t('tokens.expiresNever')}
                </DataCell>
                <DataCell label={t('common.status')}>
                  <span
                    className={`inline-flex px-2 py-0.5 text-xs font-medium rounded-md border ${
                      isRevoked || isExpired
                        ? 'bg-slate-500/10 text-[var(--st-ink-muted)] border-[var(--st-border)]'
                        : 'bg-emerald-500/10 text-emerald-800 dark:text-emerald-300 border-emerald-600/20'
                    }`}
                  >
                    {statusLabel}
                  </span>
                </DataCell>
                <DataCell label={t('common.actions')}>
                  {!isRevoked && (
                    <button
                      type="button"
                      onClick={() => setRevokeTarget(tok)}
                      className="st-btn-ghost px-2 py-1 text-xs text-[var(--st-danger)]"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                      {t('tokens.revoke')}
                    </button>
                  )}
                </DataCell>
              </tr>
            );
          })}
        </ResponsiveTable>
      )}

      {/* CI/CD Upload Snippets */}
      <section className="st-surface rounded-xl p-5 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-base font-semibold text-[var(--st-ink)]">{t('tokens.ciTitle')}</h2>
            <p className="mt-0.5 text-xs text-[var(--st-ink-secondary)]">{t('tokens.ciDesc')}</p>
          </div>
          <div className="flex items-center gap-1.5">
            <div className="inline-flex rounded-lg border border-[var(--st-border)] bg-[var(--st-sidebar)] p-0.5">
              <button
                type="button"
                onClick={() => setSnippetTab('curl')}
                className={`px-2.5 py-1 rounded-md text-xs font-mono font-medium cursor-pointer ${
                  snippetTab === 'curl'
                    ? 'bg-[var(--st-surface)] text-[var(--st-ink)] shadow-2xs'
                    : 'text-[var(--st-ink-secondary)]'
                }`}
              >
                curl
              </button>
              <button
                type="button"
                onClick={() => setSnippetTab('gha')}
                className={`px-2.5 py-1 rounded-md text-xs font-mono font-medium cursor-pointer ${
                  snippetTab === 'gha'
                    ? 'bg-[var(--st-surface)] text-[var(--st-ink)] shadow-2xs'
                    : 'text-[var(--st-ink-secondary)]'
                }`}
              >
                GitHub Actions
              </button>
            </div>
            <button type="button" onClick={() => copyText(activeSnippet)} className="st-btn-secondary py-1.5 text-xs">
              <Copy className="w-3.5 h-3.5" />
              {t('common.copy')}
            </button>
          </div>
        </div>
        <pre className="rounded-lg border border-[var(--st-border)] bg-[var(--st-sidebar)] p-4 overflow-x-auto font-mono text-xs leading-relaxed text-[var(--st-ink)]">
          <code>{activeSnippet}</code>
        </pre>
      </section>

      {/* Create Token Modal */}
      <ModalDialog
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        title={t('tokens.createTitle')}
        maxWidth="32rem"
      >
        <form onSubmit={handleCreate} className="space-y-4">
          <div>
            <label htmlFor={nameId} className="block text-sm font-medium text-[var(--st-ink)]">
              {t('tokens.name')}
            </label>
            <input
              id={nameId}
              type="text"
              required
              autoFocus
              maxLength={80}
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder={t('tokens.namePlaceholder')}
              data-error={`${nameId}-error`}
              className="st-input mt-1"
            />
            <div id={`${nameId}-error`} className="field-error">
              <AlertCircle className="w-3.5 h-3.5 mt-0.5 shrink-0" aria-hidden="true" />
              <span>{t('common.requiredError')}</span>
            </div>
          </div>

          <div>
            <span className="block text-sm font-medium text-[var(--st-ink)] mb-2">
              {t('tokens.scopes')}
            </span>
            <div className="grid grid-cols-2 gap-2">
              {availableScopes.map((scope) => {
                const checked = scopes.includes(scope);
                return (
                  <label
                    key={scope}
                    className={`flex items-center gap-2 px-3 py-2 rounded-lg border text-xs font-mono cursor-pointer transition-colors ${
                      checked
                        ? 'border-[var(--st-cobalt)] bg-[var(--st-cobalt-soft)] text-[var(--st-cobalt)]'
                        : 'border-[var(--st-border)] bg-[var(--st-surface)] text-[var(--st-ink-secondary)] hover:bg-[var(--st-subtle)]'
                    }`}
                  >
                    <input
                      type="checkbox"
                      checked={checked}
                      onChange={() => toggleScope(scope)}
                      className="rounded"
                    />
                    <span>{scope}</span>
                  </label>
                );
              })}
            </div>
          </div>

          <div>
            <label htmlFor={expiryId} className="block text-sm font-medium text-[var(--st-ink)]">
              {t('tokens.expiresInDays')}
            </label>
            <select
              id={expiryId}
              value={expiresInDays}
              onChange={(e) => setExpiresInDays(e.target.value)}
              className="st-select mt-1"
            >
              <option value="30">{t('tokens.expiresDaysOption', { days: 30 })}</option>
              <option value="90">{t('tokens.expiresDaysOption', { days: 90 })}</option>
              <option value="180">{t('tokens.expiresDaysOption', { days: 180 })}</option>
              <option value="365">{t('tokens.expiresDaysOption', { days: 365 })}</option>
              <option value="">{t('tokens.expiresNever')}</option>
            </select>
          </div>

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
            <button type="submit" disabled={createMut.isPending} className="st-btn-primary">
              <KeyRound className="w-4 h-4" />
              {createMut.isPending ? t('common.creating') : t('common.create')}
            </button>
          </div>
        </form>
      </ModalDialog>

      {/* One-time Plaintext Reveal Modal */}
      <ModalDialog
        open={Boolean(createdPlaintext)}
        onClose={() => setCreatedPlaintext(null)}
        title={t('tokens.revealTitle')}
        maxWidth="34rem"
        closedBy="closerequest"
      >
        {createdPlaintext && (
          <div className="space-y-4">
            <div className="flex items-start gap-2.5 rounded-lg border border-amber-600/30 bg-[var(--st-warning-soft)] p-3 text-xs text-[var(--st-warning)]">
              <ShieldAlert className="w-4 h-4 shrink-0 mt-0.5" />
              <span>{t('tokens.revealWarning')}</span>
            </div>
            <div className="space-y-1.5">
              <div className="text-xs font-medium text-[var(--st-ink-secondary)]">
                {createdPlaintext.name}
              </div>
              <div className="flex items-center gap-2">
                <code className="flex-1 rounded-lg border border-[var(--st-border-strong)] bg-[var(--st-subtle)] px-3 py-2 font-mono text-xs break-all text-[var(--st-ink)]">
                  {createdPlaintext.token}
                </code>
                <button
                  type="button"
                  onClick={() => copyText(createdPlaintext.token)}
                  className="st-btn-primary shrink-0"
                >
                  <Copy className="w-4 h-4" />
                  {t('common.copy')}
                </button>
              </div>
            </div>
            <div className="flex justify-end pt-2 border-t border-[var(--st-border)]">
              <button type="button" onClick={() => setCreatedPlaintext(null)} className="st-btn-secondary">
                <Check className="w-4 h-4" />
                {t('common.close')}
              </button>
            </div>
          </div>
        )}
      </ModalDialog>

      {/* Revoke Confirm Modal */}
      <ModalDialog
        open={Boolean(revokeTarget)}
        onClose={() => setRevokeTarget(null)}
        title={t('tokens.revokeTitle')}
        maxWidth="26rem"
      >
        <div className="space-y-4">
          <p className="text-sm text-[var(--st-ink-secondary)]">{t('tokens.revokeConfirm')}</p>
          {revokeTarget && (
            <div className="rounded-md bg-[var(--st-subtle)] border border-[var(--st-border)] px-3 py-2 text-xs font-mono">
              {revokeTarget.name} ({revokeTarget.token_prefix}…)
            </div>
          )}
          <div className="flex justify-end gap-2 pt-2 border-t border-[var(--st-border)]">
            <button type="button" autoFocus onClick={() => setRevokeTarget(null)} className="st-btn-secondary">
              {t('common.cancel')}
            </button>
            <button
              type="button"
              disabled={revokeMut.isPending}
              onClick={() => revokeTarget && revokeMut.mutate(revokeTarget.id)}
              className="st-btn-danger"
            >
              {t('tokens.revoke')}
            </button>
          </div>
        </div>
      </ModalDialog>
    </div>
  );
}
