/**
 * basePath: Single source of truth for resolving deployment subpath prefixes.
 * Reads `<meta name="stribe-base-path" content="...">` injected by `stribe-server`
 * so one compiled SPA bundle runs identically at `/` or `/stribe/`.
 */

function normalizeBasePath(raw: string | null | undefined): string {
  const trimmed = (raw ?? '').trim().replace(/\/+$/, '');
  if (!trimmed || trimmed === '/') return '';
  return trimmed.startsWith('/') ? trimmed : `/${trimmed}`;
}

function readMetaBasePath(): string {
  if (typeof document === 'undefined') return '';
  const el = document.querySelector<HTMLMetaElement>('meta[name="stribe-base-path"]');
  return normalizeBasePath(el?.getAttribute('content'));
}

export const BASE_PATH: string = readMetaBasePath();

/** Prefix an internal SPA or API root-relative path with the active deployment subpath. */
export function withBasePath(path: string): string {
  if (!path) return BASE_PATH ? `${BASE_PATH}/` : '/';
  // Preserve absolute URLs, custom schemes (itms-services://, store://), protocol-relative, and hashes.
  if (/^(?:[a-z][a-z0-9+.-]*:|\/\/|#)/i.test(path)) {
    return path;
  }
  const normalized = path.startsWith('/') ? path : `/${path}`;
  if (!BASE_PATH) return normalized;
  if (
    normalized === BASE_PATH ||
    normalized.startsWith(`${BASE_PATH}/`) ||
    normalized.startsWith(`${BASE_PATH}?`) ||
    normalized.startsWith(`${BASE_PATH}#`)
  ) {
    return normalized;
  }
  return `${BASE_PATH}${normalized}`;
}

/** Strip the active deployment subpath prefix from a browser pathname for internal routing. */
export function stripBasePath(pathname: string): string {
  if (!pathname) return '/';
  if (!BASE_PATH) return pathname;
  if (pathname === BASE_PATH) return '/';
  if (pathname.startsWith(`${BASE_PATH}/`)) {
    return pathname.slice(BASE_PATH.length) || '/';
  }
  return pathname;
}
