import { useEffect } from 'react';
import { useQuery } from '@tanstack/react-query';
import { ConsoleLayout } from './components/ConsoleLayout';
import { api, ApiError } from './lib/api';
import { useI18n } from './lib/i18n';
import { matchRoute, useLocation, useNavigate } from './lib/router';
import { AccountPage } from './pages/AccountPage';
import { AiMcpPage } from './pages/AiMcpPage';
import { AppDetailPage } from './pages/AppDetailPage';
import { AppsPage } from './pages/AppsPage';
import { AuthPage } from './pages/AuthPage';
import { OverviewPage } from './pages/OverviewPage';
import { PublicDownloadPage } from './pages/PublicDownloadPage';
import { ShortLinksPage } from './pages/ShortLinksPage';
import { TokensPage } from './pages/TokensPage';
import { UsersPage } from './pages/UsersPage';

function FullPageStatus({ message }: { message: string }) {
  return (
    <div className="min-h-dvh flex items-center justify-center bg-[var(--st-canvas)] text-sm text-[var(--st-ink-muted)]">
      {message}
    </div>
  );
}

export function App() {
  const { pathname } = useLocation();
  const navigate = useNavigate();
  const { t } = useI18n();

  // 1. Public distribution routes (/d/:slug & /s/:code) require no authentication shell
  const publicAppMatch = matchRoute('/d/:slug', pathname);
  if (publicAppMatch) {
    return <PublicDownloadPage mode="app" slugOrCode={publicAppMatch.slug} />;
  }
  const publicShortMatch = matchRoute('/s/:code', pathname);
  if (publicShortMatch) {
    return <PublicDownloadPage mode="short" slugOrCode={publicShortMatch.code} />;
  }

  return <AuthenticatedRouter pathname={pathname} navigate={navigate} loadingText={t('common.loading')} />;
}

function AuthenticatedRouter({
  pathname,
  navigate,
  loadingText,
}: {
  pathname: string;
  navigate: (to: string, opts?: { replace?: boolean }) => void;
  loadingText: string;
}) {
  const { t } = useI18n();

  const { data: status, isLoading: statusLoading } = useQuery({
    queryKey: ['auth-status'],
    queryFn: api.authStatus,
    staleTime: 60_000,
    retry: 1,
  });

  const isAuthPage = pathname === '/login' || pathname === '/setup';

  const {
    data: meData,
    isLoading: meLoading,
    error: meError,
  } = useQuery({
    queryKey: ['auth-me'],
    queryFn: api.me,
    enabled: Boolean(status && !status.needs_setup),
    retry: false,
    staleTime: 30_000,
  });

  useEffect(() => {
    if (!status) return;
    if (status.needs_setup && pathname !== '/setup') {
      navigate('/setup', { replace: true });
      return;
    }
    if (!status.needs_setup && pathname === '/setup') {
      navigate('/login', { replace: true });
      return;
    }
    if (!status.needs_setup && meData?.user && isAuthPage) {
      navigate('/', { replace: true });
      return;
    }
    if (
      !status.needs_setup &&
      !meLoading &&
      !meData?.user &&
      !isAuthPage &&
      meError instanceof ApiError &&
      (meError.status === 401 || meError.status === 403)
    ) {
      navigate('/login', { replace: true });
    }
  }, [status, pathname, meData, meLoading, meError, isAuthPage, navigate]);

  if (statusLoading) {
    return <FullPageStatus message={loadingText} />;
  }

  if (status?.needs_setup || pathname === '/setup') {
    return (
      <AuthPage
        mode="setup"
        version={status?.version}
        storageBackend={status?.storage_backend}
      />
    );
  }

  if (pathname === '/login') {
    return (
      <AuthPage
        mode="login"
        version={status?.version}
        storageBackend={status?.storage_backend}
      />
    );
  }

  if (meLoading) {
    return <FullPageStatus message={loadingText} />;
  }

  if (!meData?.user) {
    return (
      <AuthPage
        mode="login"
        version={status?.version}
        storageBackend={status?.storage_backend}
      />
    );
  }

  const user = meData.user;
  const publicUrl = status?.public_url;

  const appDetailMatch = matchRoute('/apps/:slug', pathname);
  if (appDetailMatch) {
    return (
      <ConsoleLayout
        user={user}
        breadcrumbs={[
          { label: t('nav.apps'), to: '/apps' },
          { label: appDetailMatch.slug },
        ]}
      >
        <AppDetailPage slug={appDetailMatch.slug} user={user} publicUrl={publicUrl} />
      </ConsoleLayout>
    );
  }

  if (pathname === '/apps') {
    return (
      <ConsoleLayout user={user} breadcrumbs={[{ label: t('nav.apps') }]}>
        <AppsPage user={user} publicUrl={publicUrl} />
      </ConsoleLayout>
    );
  }

  if (pathname === '/short-links') {
    return (
      <ConsoleLayout user={user} breadcrumbs={[{ label: t('nav.shortLinks') }]}>
        <ShortLinksPage user={user} publicUrl={publicUrl} />
      </ConsoleLayout>
    );
  }

  if (pathname === '/tokens') {
    return (
      <ConsoleLayout user={user} breadcrumbs={[{ label: t('nav.tokens') }]}>
        <TokensPage user={user} publicUrl={publicUrl} />
      </ConsoleLayout>
    );
  }

  if (pathname === '/ai') {
    return (
      <ConsoleLayout user={user} breadcrumbs={[{ label: t('nav.ai') }]}>
        <AiMcpPage publicUrl={publicUrl} />
      </ConsoleLayout>
    );
  }

  if (pathname === '/users') {
    return (
      <ConsoleLayout user={user} breadcrumbs={[{ label: t('nav.users') }]}>
        <UsersPage currentUser={user} />
      </ConsoleLayout>
    );
  }

  if (pathname === '/account') {
    return (
      <ConsoleLayout user={user} breadcrumbs={[{ label: t('nav.account') }]}>
        <AccountPage user={user} currentSessionId={meData.session_id} />
      </ConsoleLayout>
    );
  }

  return (
    <ConsoleLayout user={user} breadcrumbs={[{ label: t('nav.overview') }]}>
      <OverviewPage user={user} publicUrl={publicUrl} />
    </ConsoleLayout>
  );
}
