import { useId, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertCircle, Pencil, Plus } from 'lucide-react';
import { RoleBadge } from '../components/BrandMarks';
import { ModalDialog } from '../components/ModalDialog';
import { DataCell, ResponsiveTable } from '../components/ResponsiveTable';
import { useToast } from '../components/Toast';
import { api } from '../lib/api';
import { formatDateTime, formatRelativeTime } from '../lib/format';
import { useI18n } from '../lib/i18n';
import type { GlobalRole, User } from '../types/api';

export function UsersPage({ currentUser }: { currentUser: User }) {
  const { lang, t, formatApiError } = useI18n();
  const { showToast } = useToast();
  const queryClient = useQueryClient();

  const [createOpen, setCreateOpen] = useState(false);
  const [editTarget, setEditTarget] = useState<User | null>(null);

  // Create fields
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [displayName, setDisplayName] = useState('');
  const [email, setEmail] = useState('');
  const [role, setRole] = useState<GlobalRole>('maintainer');
  const [formError, setFormError] = useState<string | null>(null);

  // Edit fields
  const [editDisplay, setEditDisplay] = useState('');
  const [editEmail, setEditEmail] = useState('');
  const [editRole, setEditRole] = useState<GlobalRole>('maintainer');
  const [editActive, setEditActive] = useState(true);
  const [resetPassword, setResetPassword] = useState('');
  const [editError, setEditError] = useState<string | null>(null);

  const cUserId = useId();
  const cPwId = useId();
  const cEmailId = useId();

  const { data, isLoading, error } = useQuery({
    queryKey: ['users'],
    queryFn: api.listUsers,
    enabled: currentUser.role === 'admin',
  });

  const createMut = useMutation({
    mutationFn: api.createUser,
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['users'] });
      setCreateOpen(false);
      setUsername('');
      setPassword('');
      setDisplayName('');
      setEmail('');
      setRole('maintainer');
      setFormError(null);
      showToast(t('users.createBtn'), 'success');
    },
    onError: (err) => setFormError(formatApiError(err)),
  });

  const updateMut = useMutation({
    mutationFn: ({
      id,
      payload,
    }: {
      id: string;
      payload: {
        display_name?: string;
        email?: string | null;
        role?: GlobalRole;
        is_active?: boolean;
        reset_password?: string;
      };
    }) => api.updateUser(id, payload),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['users'] });
      setEditTarget(null);
      setEditError(null);
      showToast(t('common.save'), 'success');
    },
    onError: (err) => setEditError(formatApiError(err)),
  });

  if (currentUser.role !== 'admin') {
    return (
      <div className="st-surface rounded-xl p-8 text-sm text-[var(--st-ink-secondary)]">
        {t('users.adminOnly')}
      </div>
    );
  }

  const openEdit = (u: User) => {
    setEditTarget(u);
    setEditDisplay(u.display_name);
    setEditEmail(u.email || '');
    setEditRole(u.role);
    setEditActive(u.is_active);
    setResetPassword('');
    setEditError(null);
  };

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold tracking-tight text-[var(--st-ink)]">
            {t('users.title')}
          </h1>
          <p className="mt-1 text-sm text-[var(--st-ink-secondary)] max-w-2xl">
            {t('users.subtitle')}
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
          {t('users.createBtn')}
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
      ) : (
        <ResponsiveTable
          caption={t('users.tableCaption')}
          headers={[
            t('users.colUser'),
            t('users.colRole'),
            t('users.colStatus'),
            t('users.colLastLogin'),
            t('users.colCreated'),
            t('common.actions'),
          ]}
        >
          {(data?.users ?? []).map((u) => (
            <tr key={u.id} className={!u.is_active ? 'opacity-65' : ''}>
              <th scope="row">
                <div className="font-semibold text-[var(--st-ink)]">{u.display_name}</div>
                <div className="text-xs font-mono font-normal text-[var(--st-ink-muted)]">
                  @{u.username}
                  {u.email ? ` · ${u.email}` : ''}
                </div>
              </th>
              <DataCell label={t('users.colRole')}>
                <RoleBadge role={u.role} />
              </DataCell>
              <DataCell label={t('users.colStatus')}>
                <span
                  className={`inline-flex px-2 py-0.5 text-xs font-medium rounded-md border ${
                    u.is_active
                      ? 'bg-emerald-500/10 text-emerald-800 dark:text-emerald-300 border-emerald-600/20'
                      : 'bg-slate-500/10 text-[var(--st-ink-muted)] border-[var(--st-border)]'
                  }`}
                >
                  {u.is_active ? t('common.active') : t('common.disabled')}
                </span>
              </DataCell>
              <DataCell label={t('users.colLastLogin')} className="text-xs text-[var(--st-ink-secondary)]">
                {u.last_login_at ? formatRelativeTime(u.last_login_at, lang) : t('common.never')}
              </DataCell>
              <DataCell label={t('users.colCreated')} className="text-xs text-[var(--st-ink-secondary)]">
                {formatDateTime(u.created_at, lang)}
              </DataCell>
              <DataCell label={t('common.actions')}>
                <button
                  type="button"
                  onClick={() => openEdit(u)}
                  className="st-btn-secondary px-2.5 py-1 text-xs"
                >
                  <Pencil className="w-3.5 h-3.5" />
                  {t('users.editBtn')}
                </button>
              </DataCell>
            </tr>
          ))}
        </ResponsiveTable>
      )}

      {/* Create User Modal */}
      <ModalDialog
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        title={t('users.createTitle')}
        maxWidth="30rem"
      >
        <form
          onSubmit={(e) => {
            e.preventDefault();
            setFormError(null);
            createMut.mutate({
              username: username.trim(),
              password,
              display_name: displayName.trim() || undefined,
              email: email.trim() || undefined,
              role,
            });
          }}
          className="space-y-4"
        >
          <div>
            <label htmlFor={cUserId} className="block text-sm font-medium text-[var(--st-ink)]">
              {t('auth.username')}
            </label>
            <span className="block text-xs text-[var(--st-ink-muted)] mt-0.5">
              {t('auth.usernameHint')}
            </span>
            <input
              id={cUserId}
              type="text"
              required
              autoFocus
              minLength={3}
              maxLength={32}
              pattern="[a-zA-Z0-9._-]{3,32}"
              value={username}
              onChange={(e) => setUsername(e.target.value)}
              data-error={`${cUserId}-err`}
              className="st-input mt-1 font-mono"
            />
            <div id={`${cUserId}-err`} className="field-error">
              <AlertCircle className="w-3.5 h-3.5 mt-0.5 shrink-0" aria-hidden="true" />
              <span>{t('auth.usernameError')}</span>
            </div>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label className="block text-sm font-medium text-[var(--st-ink)]">
                {t('auth.displayName')}
              </label>
              <input
                type="text"
                value={displayName}
                onChange={(e) => setDisplayName(e.target.value)}
                className="st-input mt-1"
              />
            </div>
            <div>
              <label htmlFor={cEmailId} className="block text-sm font-medium text-[var(--st-ink)]">
                {t('auth.email')}
              </label>
              <input
                id={cEmailId}
                type="email"
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                data-error={`${cEmailId}-err`}
                className="st-input mt-1"
              />
              <div id={`${cEmailId}-err`} className="field-error">
                <AlertCircle className="w-3.5 h-3.5 mt-0.5 shrink-0" aria-hidden="true" />
                <span>{t('auth.emailError')}</span>
              </div>
            </div>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label htmlFor={cPwId} className="block text-sm font-medium text-[var(--st-ink)]">
                {t('auth.password')}
              </label>
              <input
                id={cPwId}
                type="password"
                required
                minLength={8}
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                data-error={`${cPwId}-err`}
                className="st-input mt-1"
              />
              <div id={`${cPwId}-err`} className="field-error">
                <AlertCircle className="w-3.5 h-3.5 mt-0.5 shrink-0" aria-hidden="true" />
                <span>{t('auth.passwordError')}</span>
              </div>
            </div>
            <div>
              <label className="block text-sm font-medium text-[var(--st-ink)]">
                {t('users.colRole')}
              </label>
              <select
                value={role}
                onChange={(e) => setRole(e.target.value as GlobalRole)}
                className="st-select mt-1"
              >
                <option value="admin">{t('role.admin')}</option>
                <option value="maintainer">{t('role.maintainer')}</option>
                <option value="viewer">{t('role.viewer')}</option>
              </select>
            </div>
          </div>

          {formError && (
            <div className="rounded-lg border border-red-600/25 bg-[var(--st-danger-soft)] px-3 py-2 text-xs text-[var(--st-danger)]">
              {formError}
            </div>
          )}

          <div className="flex justify-end gap-2 pt-2 border-t border-[var(--st-border)]">
            <button type="button" onClick={() => setCreateOpen(false)} className="st-btn-secondary">
              {t('common.cancel')}
            </button>
            <button type="submit" disabled={createMut.isPending} className="st-btn-primary">
              {createMut.isPending ? t('common.creating') : t('common.create')}
            </button>
          </div>
        </form>
      </ModalDialog>

      {/* Edit User Modal */}
      <ModalDialog
        open={Boolean(editTarget)}
        onClose={() => setEditTarget(null)}
        title={t('users.editTitle', { username: editTarget?.username ?? '' })}
        maxWidth="30rem"
      >
        {editTarget && (
          <form
            onSubmit={(e) => {
              e.preventDefault();
              setEditError(null);
              updateMut.mutate({
                id: editTarget.id,
                payload: {
                  display_name: editDisplay.trim() || undefined,
                  email: editEmail.trim() || null,
                  role: editRole,
                  is_active: editActive,
                  reset_password: resetPassword ? resetPassword : undefined,
                },
              });
            }}
            className="space-y-4"
          >
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <div>
                <label className="block text-sm font-medium text-[var(--st-ink)]">
                  {t('auth.displayName')}
                </label>
                <input
                  type="text"
                  required
                  value={editDisplay}
                  onChange={(e) => setEditDisplay(e.target.value)}
                  className="st-input mt-1"
                />
              </div>
              <div>
                <label className="block text-sm font-medium text-[var(--st-ink)]">
                  {t('auth.email')}
                </label>
                <input
                  type="email"
                  value={editEmail}
                  onChange={(e) => setEditEmail(e.target.value)}
                  className="st-input mt-1"
                />
              </div>
            </div>

            <div>
              <label className="block text-sm font-medium text-[var(--st-ink)]">
                {t('users.colRole')}
              </label>
              <select
                value={editRole}
                onChange={(e) => setEditRole(e.target.value as GlobalRole)}
                disabled={editTarget.id === currentUser.id}
                className="st-select mt-1"
              >
                <option value="admin">{t('role.admin')}</option>
                <option value="maintainer">{t('role.maintainer')}</option>
                <option value="viewer">{t('role.viewer')}</option>
              </select>
            </div>

            <label className="flex items-center gap-2 text-sm text-[var(--st-ink)] select-none">
              <input
                type="checkbox"
                checked={editActive}
                disabled={editTarget.id === currentUser.id}
                onChange={(e) => setEditActive(e.target.checked)}
              />
              <span>{t('users.accountActive')}</span>
            </label>

            <div>
              <label className="block text-sm font-medium text-[var(--st-ink)]">
                {t('users.resetPassword')}
              </label>
              <span className="block text-xs text-[var(--st-ink-muted)] mt-0.5">
                {t('users.resetPasswordHint')}
              </span>
              <input
                type="password"
                minLength={8}
                value={resetPassword}
                onChange={(e) => setResetPassword(e.target.value)}
                className="st-input mt-1"
              />
            </div>

            {editError && (
              <div className="rounded-lg border border-red-600/25 bg-[var(--st-danger-soft)] px-3 py-2 text-xs text-[var(--st-danger)]">
                {editError}
              </div>
            )}

            <div className="flex justify-end gap-2 pt-2 border-t border-[var(--st-border)]">
              <button type="button" onClick={() => setEditTarget(null)} className="st-btn-secondary">
                {t('common.cancel')}
              </button>
              <button type="submit" disabled={updateMut.isPending} className="st-btn-primary">
                {updateMut.isPending ? t('common.saving') : t('common.save')}
              </button>
            </div>
          </form>
        )}
      </ModalDialog>
    </div>
  );
}
