import React, { useEffect, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import {
  AppWindow,
  Bot,
  ChevronRight,
  KeyRound,
  Languages,
  LayoutDashboard,
  Link2,
  LogOut,
  Menu,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
  Search,
  Sun,
  UserCog,
  Users,
  X,
} from 'lucide-react';
import { RoleBadge, StribeLogoMark } from './BrandMarks';
import { CommandPalette } from './CommandPalette';
import { api } from '../lib/api';
import { useI18n } from '../lib/i18n';
import { Link, useLocation, useNavigate } from '../lib/router';
import { useTheme } from '../lib/theme';
import type { User } from '../types/api';

interface BreadcrumbItem {
  label: string;
  to?: string;
}

interface ConsoleLayoutProps {
  user: User;
  breadcrumbs: BreadcrumbItem[];
  children: React.ReactNode;
}

export function ConsoleLayout({ user, breadcrumbs, children }: ConsoleLayoutProps) {
  const { lang, toggleLang, t } = useI18n();
  const { resolved, toggleCompact } = useTheme();
  const { pathname } = useLocation();
  const navigate = useNavigate();
  const queryClient = useQueryClient();

  const [collapsed, setCollapsed] = useState(false);
  const [mobileOpen, setMobileOpen] = useState(false);
  const [cmdOpen, setCmdOpen] = useState(false);

  useEffect(() => {
    setMobileOpen(false);
  }, [pathname]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setCmdOpen((v) => !v);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  const navItems = [
    { to: '/', label: t('nav.overview'), icon: LayoutDashboard, exact: true },
    { to: '/apps', label: t('nav.apps'), icon: AppWindow, exact: false },
    { to: '/short-links', label: t('nav.shortLinks'), icon: Link2, exact: false },
    { to: '/tokens', label: t('nav.tokens'), icon: KeyRound, exact: false },
    { to: '/ai', label: t('nav.ai'), icon: Bot, exact: false },
    ...(user.role === 'admin'
      ? [{ to: '/users', label: t('nav.users'), icon: Users, exact: false }]
      : []),
    { to: '/account', label: t('nav.account'), icon: UserCog, exact: false },
  ];

  const isActive = (to: string, exact: boolean) =>
    exact ? pathname === to : pathname === to || pathname.startsWith(`${to}/`);

  const handleLogout = async () => {
    try {
      await api.logout();
    } catch {
      // Clear local session regardless
    }
    queryClient.clear();
    navigate('/login', { replace: true });
  };

  const renderNavLinks = (isCollapsed: boolean) => (
    <nav aria-label="Console Navigation" className="flex-1 px-2.5 py-3 space-y-0.5 overflow-y-auto">
      {navItems.map((item) => {
        const Icon = item.icon;
        const active = isActive(item.to, item.exact);
        return (
          <Link
            key={item.to}
            to={item.to}
            title={isCollapsed ? item.label : undefined}
            aria-current={active ? 'page' : undefined}
            className={`flex items-center gap-2.5 px-2.5 py-2 rounded-md text-sm font-medium transition-colors ${
              active
                ? 'bg-[var(--st-cobalt-soft)] text-[var(--st-cobalt)]'
                : 'text-[var(--st-ink-secondary)] hover:bg-[var(--st-hover)] hover:text-[var(--st-ink)]'
            } ${isCollapsed ? 'justify-center' : ''}`}
          >
            <Icon className="w-4 h-4 shrink-0" />
            {!isCollapsed && <span className="truncate">{item.label}</span>}
          </Link>
        );
      })}
    </nav>
  );

  return (
    <div className="min-h-dvh flex bg-[var(--st-canvas)] text-[var(--st-ink)]">
      {/* Desktop Collapsible Sidebar Rail */}
      <aside
        className={`hidden md:flex flex-col shrink-0 border-r border-[var(--st-border)] bg-[var(--st-sidebar)] transition-[width] duration-150 ${
          collapsed ? 'w-16' : 'w-56'
        }`}
      >
        <div
          className={`h-14 flex items-center border-b border-[var(--st-border)] px-3 ${
            collapsed ? 'justify-center' : 'justify-between'
          }`}
        >
          <Link to="/" className="flex items-center gap-2.5 min-w-0">
            <StribeLogoMark className="w-7 h-7 shrink-0" />
            {!collapsed && (
              <span className="font-semibold text-[15px] tracking-tight text-[var(--st-ink)] truncate">
                Stribe
              </span>
            )}
          </Link>
          {!collapsed && (
            <button
              type="button"
              onClick={() => setCollapsed(true)}
              aria-label={t('nav.collapseSidebar')}
              className="st-btn-ghost p-1.5"
            >
              <PanelLeftClose className="w-4 h-4" />
            </button>
          )}
        </div>

        {renderNavLinks(collapsed)}

        <div className="border-t border-[var(--st-border)] p-2.5 space-y-2">
          {collapsed ? (
            <button
              type="button"
              onClick={() => setCollapsed(false)}
              aria-label={t('nav.expandSidebar')}
              className="w-full st-btn-ghost p-2 justify-center"
            >
              <PanelLeftOpen className="w-4 h-4" />
            </button>
          ) : (
            <div className="px-2 py-1.5">
              <div className="flex items-center justify-between gap-2">
                <span className="text-xs font-semibold text-[var(--st-ink)] truncate">
                  {user.display_name}
                </span>
                <RoleBadge role={user.role} />
              </div>
              <p className="text-xs font-mono text-[var(--st-ink-muted)] truncate mt-0.5">
                @{user.username}
              </p>
            </div>
          )}
          <button
            type="button"
            onClick={handleLogout}
            title={collapsed ? t('nav.signOut') : undefined}
            className={`w-full st-btn-ghost text-xs text-[var(--st-ink-secondary)] hover:text-[var(--st-danger)] ${
              collapsed ? 'justify-center p-2' : 'justify-start px-2.5 py-1.5'
            }`}
          >
            <LogOut className="w-4 h-4 shrink-0" />
            {!collapsed && <span>{t('nav.signOut')}</span>}
          </button>
        </div>
      </aside>

      {/* Mobile Slide-Out Drawer */}
      {mobileOpen && (
        <div className="fixed inset-0 z-40 md:hidden flex">
          <div
            className="fixed inset-0 bg-slate-950/50"
            onClick={() => setMobileOpen(false)}
            aria-hidden="true"
          />
          <div className="relative z-10 w-64 max-w-[82vw] flex flex-col bg-[var(--st-sidebar)] border-r border-[var(--st-border)] shadow-xl">
            <div className="h-14 flex items-center justify-between px-4 border-b border-[var(--st-border)]">
              <Link to="/" className="flex items-center gap-2.5">
                <StribeLogoMark className="w-7 h-7" />
                <span className="font-semibold text-[15px] tracking-tight">Stribe</span>
              </Link>
              <button
                type="button"
                onClick={() => setMobileOpen(false)}
                aria-label={t('common.close')}
                className="st-btn-ghost p-1.5"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            {renderNavLinks(false)}
            <div className="border-t border-[var(--st-border)] p-3 space-y-2">
              <div className="flex items-center justify-between gap-2 px-1">
                <div className="min-w-0">
                  <p className="text-xs font-semibold truncate">{user.display_name}</p>
                  <p className="text-xs font-mono text-[var(--st-ink-muted)] truncate">@{user.username}</p>
                </div>
                <RoleBadge role={user.role} />
              </div>
              <button
                type="button"
                onClick={handleLogout}
                className="w-full st-btn-ghost justify-start text-xs text-[var(--st-danger)]"
              >
                <LogOut className="w-4 h-4" />
                {t('nav.signOut')}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Main Content Workspace */}
      <div className="flex-1 min-w-0 flex flex-col">
        <header className="sticky top-0 z-20 h-14 flex items-center justify-between gap-3 px-4 md:px-6 border-b border-[var(--st-border)] bg-[var(--st-surface)]">
          <div className="flex items-center gap-2.5 min-w-0">
            <button
              type="button"
              onClick={() => setMobileOpen(true)}
              aria-label={t('nav.openMenu')}
              className="md:hidden st-btn-ghost p-1.5 -ml-1.5"
            >
              <Menu className="w-5 h-5" />
            </button>
            <nav aria-label="Breadcrumb" className="flex items-center gap-1.5 text-sm min-w-0">
              {breadcrumbs.map((crumb, idx) => {
                const last = idx === breadcrumbs.length - 1;
                return (
                  <React.Fragment key={`${crumb.label}-${idx}`}>
                    {idx > 0 && (
                      <ChevronRight
                        aria-hidden="true"
                        className="w-3.5 h-3.5 text-[var(--st-ink-muted)] shrink-0"
                      />
                    )}
                    {crumb.to && !last ? (
                      <Link
                        to={crumb.to}
                        className="text-[var(--st-ink-secondary)] hover:text-[var(--st-ink)] truncate"
                      >
                        {crumb.label}
                      </Link>
                    ) : (
                      <span className="font-semibold text-[var(--st-ink)] truncate">
                        {crumb.label}
                      </span>
                    )}
                  </React.Fragment>
                );
              })}
            </nav>
          </div>

          <div className="flex items-center gap-1.5 shrink-0">
            <button
              type="button"
              onClick={() => setCmdOpen(true)}
              className="st-btn-secondary px-2.5 py-1.5 text-xs text-[var(--st-ink-secondary)]"
            >
              <Search className="w-3.5 h-3.5" />
              <span className="hidden sm:inline">{t('nav.quickJump')}</span>
              <kbd className="hidden sm:inline-flex items-center px-1.5 py-0.5 text-[11px] font-mono rounded bg-[var(--st-subtle)] border border-[var(--st-border)] text-[var(--st-ink-muted)]">
                ⌘K
              </kbd>
            </button>

            <button
              type="button"
              onClick={toggleLang}
              aria-label={t('nav.switchLang')}
              title={t('nav.switchLang')}
              className="st-btn-ghost px-2 py-1.5 text-xs font-medium"
            >
              <Languages className="w-4 h-4" />
              <span>{lang === 'zh-CN' ? 'EN' : '中文'}</span>
            </button>

            <button
              type="button"
              onClick={toggleCompact}
              aria-label={resolved === 'dark' ? t('nav.switchToLight') : t('nav.switchToDark')}
              title={resolved === 'dark' ? t('nav.switchToLight') : t('nav.switchToDark')}
              className="st-btn-ghost p-2"
            >
              {resolved === 'dark' ? <Sun className="w-4 h-4" /> : <Moon className="w-4 h-4" />}
            </button>
          </div>
        </header>

        <main className="flex-1 w-full max-w-[1280px] mx-auto px-4 md:px-6 py-6 st-page-enter">
          {children}
        </main>
      </div>

      <CommandPalette open={cmdOpen} onClose={() => setCmdOpen(false)} user={user} />
    </div>
  );
}
