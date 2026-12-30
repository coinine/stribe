import type {
  ApiErrorBody,
  ApiToken,
  App,
  AppDetailResponse,
  AppMemberDetail,
  AppRole,
  AppSummaryView,
  AppVisibility,
  AuthStatus,
  Channel,
  GlobalRole,
  InstallUrls,
  Platform,
  PlatformOverview,
  PublicDistributionResponse,
  Release,
  Session,
  ShortLink,
  ShortLinkTargetType,
  TokenScope,
  User,
} from '../types/api';

export class ApiError extends Error {
  status: number;
  body: ApiErrorBody;

  constructor(status: number, body: ApiErrorBody) {
    super(body.message || body.code || `HTTP ${status}`);
    this.name = 'ApiError';
    this.status = status;
    this.body = body;
  }
}

async function request<T>(path: string, init: RequestInit = {}): Promise<T> {
  const headers = new Headers(init.headers);
  if (init.body && !(init.body instanceof FormData) && !headers.has('Content-Type')) {
    headers.set('Content-Type', 'application/json');
  }
  headers.set('Accept', 'application/json');

  let res: Response;
  try {
    res = await fetch(path, {
      ...init,
      headers,
      credentials: 'same-origin',
    });
  } catch {
    throw new ApiError(0, { code: 'NETWORK', message: 'NETWORK_ERROR' });
  }

  if (res.status === 204) {
    return undefined as T;
  }

  const contentType = res.headers.get('content-type') || '';
  const isJson = contentType.includes('application/json');
  const payload = isJson ? await res.json().catch(() => null) : await res.text().catch(() => '');

  if (!res.ok) {
    const errBody: ApiErrorBody =
      payload && typeof payload === 'object' && 'error' in payload && payload.error
        ? (payload.error as ApiErrorBody)
        : {
            code: `HTTP_${res.status}`,
            message: typeof payload === 'string' && payload ? payload : res.statusText,
          };
    throw new ApiError(res.status, errBody);
  }

  return payload as T;
}

export const api = {
  // --- Auth ---
  authStatus: () => request<AuthStatus>('/api/v1/auth/status'),
  bootstrap: (data: { username: string; password: string; display_name?: string; email?: string }) =>
    request<{ user: User }>('/api/v1/auth/bootstrap', {
      method: 'POST',
      body: JSON.stringify(data),
    }),
  login: (data: { username: string; password: string; remember_me?: boolean }) =>
    request<{ user: User }>('/api/v1/auth/login', {
      method: 'POST',
      body: JSON.stringify(data),
    }),
  logout: () => request<void>('/api/v1/auth/logout', { method: 'POST' }),
  me: () => request<{ user: User; session_id?: string | null }>('/api/v1/auth/me'),
  changePassword: (data: { current_password: string; new_password: string }) =>
    request<void>('/api/v1/auth/password', {
      method: 'POST',
      body: JSON.stringify(data),
    }),
  listSessions: () => request<{ sessions: Session[] }>('/api/v1/auth/sessions'),
  revokeSession: (id: string) =>
    request<void>(`/api/v1/auth/sessions/${encodeURIComponent(id)}`, { method: 'DELETE' }),

  // --- Overview ---
  overview: () => request<PlatformOverview>('/api/v1/overview'),

  // --- Users (Admin) ---
  listUsers: () => request<{ users: User[] }>('/api/v1/users'),
  createUser: (data: {
    username: string;
    password: string;
    display_name?: string;
    email?: string;
    role: GlobalRole;
  }) =>
    request<{ user: User }>('/api/v1/users', {
      method: 'POST',
      body: JSON.stringify(data),
    }),
  updateUser: (
    id: string,
    data: {
      display_name?: string;
      email?: string | null;
      role?: GlobalRole;
      is_active?: boolean;
      reset_password?: string;
    },
  ) =>
    request<{ user: User }>(`/api/v1/users/${encodeURIComponent(id)}`, {
      method: 'PATCH',
      body: JSON.stringify(data),
    }),

  // --- API Tokens ---
  listTokens: () => request<{ tokens: ApiToken[] }>('/api/v1/tokens'),
  createToken: (data: {
    name: string;
    scopes: TokenScope[];
    app_ids?: string[];
    expires_in_days?: number;
  }) =>
    request<{ token: ApiToken; plaintext_token: string }>('/api/v1/tokens', {
      method: 'POST',
      body: JSON.stringify(data),
    }),
  revokeToken: (id: string) =>
    request<void>(`/api/v1/tokens/${encodeURIComponent(id)}`, { method: 'DELETE' }),

  // --- Apps, Channels, Members ---
  listApps: () => request<{ apps: AppSummaryView[] }>('/api/v1/apps'),
  createApp: (data: {
    name: string;
    slug?: string;
    description?: string;
    visibility?: AppVisibility;
    download_password?: string;
  }) =>
    request<{ app: App; channels: Channel[]; short_link: ShortLink }>('/api/v1/apps', {
      method: 'POST',
      body: JSON.stringify(data),
    }),
  getApp: (slug: string) => request<AppDetailResponse>(`/api/v1/apps/${encodeURIComponent(slug)}`),
  updateApp: (
    slug: string,
    data: {
      name?: string;
      description?: string;
      visibility?: AppVisibility;
      download_password?: string | null;
      default_channel_slug?: string;
    },
  ) =>
    request<{ app: App }>(`/api/v1/apps/${encodeURIComponent(slug)}`, {
      method: 'PATCH',
      body: JSON.stringify(data),
    }),
  deleteApp: (slug: string) =>
    request<void>(`/api/v1/apps/${encodeURIComponent(slug)}`, { method: 'DELETE' }),

  listChannels: (slug: string) =>
    request<{ channels: Channel[] }>(`/api/v1/apps/${encodeURIComponent(slug)}/channels`),
  createChannel: (slug: string, data: { slug: string; name: string; description?: string }) =>
    request<{ channel: Channel }>(`/api/v1/apps/${encodeURIComponent(slug)}/channels`, {
      method: 'POST',
      body: JSON.stringify(data),
    }),

  listMembers: (slug: string) =>
    request<{ members: AppMemberDetail[] }>(`/api/v1/apps/${encodeURIComponent(slug)}/members`),
  upsertMember: (slug: string, data: { username: string; role: AppRole }) =>
    request<{ member: AppMemberDetail }>(`/api/v1/apps/${encodeURIComponent(slug)}/members`, {
      method: 'PUT',
      body: JSON.stringify(data),
    }),
  removeMember: (slug: string, userId: string) =>
    request<void>(
      `/api/v1/apps/${encodeURIComponent(slug)}/members/${encodeURIComponent(userId)}`,
      { method: 'DELETE' },
    ),

  // --- Releases ---
  listReleases: (
    slug: string,
    params: {
      channel?: string;
      platform?: Platform | '';
      include_disabled?: boolean;
      limit?: number;
      offset?: number;
    } = {},
  ) => {
    const qs = new URLSearchParams();
    if (params.channel) qs.set('channel', params.channel);
    if (params.platform) qs.set('platform', params.platform);
    if (params.include_disabled) qs.set('include_disabled', 'true');
    if (params.limit) qs.set('limit', String(params.limit));
    if (params.offset) qs.set('offset', String(params.offset));
    const q = qs.toString();
    return request<{ releases: Release[] }>(
      `/api/v1/apps/${encodeURIComponent(slug)}/releases${q ? `?${q}` : ''}`,
    );
  },

  uploadRelease: (
    slug: string,
    data: { file: File; channel?: string; changelog?: string },
    onProgress?: (percent: number, loaded: number, total: number) => void,
  ): Promise<{ release: Release; install_urls?: InstallUrls }> =>
    new Promise((resolve, reject) => {
      const xhr = new XMLHttpRequest();
      xhr.open('POST', `/api/v1/apps/${encodeURIComponent(slug)}/releases`, true);
      xhr.withCredentials = true;
      xhr.setRequestHeader('Accept', 'application/json');

      xhr.upload.addEventListener('progress', (evt) => {
        if (evt.lengthComputable && onProgress) {
          const pct = Math.min(100, Math.round((evt.loaded / evt.total) * 100));
          onProgress(pct, evt.loaded, evt.total);
        }
      });

      xhr.addEventListener('load', () => {
        let parsed: unknown = null;
        try {
          parsed = xhr.responseText ? JSON.parse(xhr.responseText) : null;
        } catch {
          parsed = null;
        }
        if (xhr.status >= 200 && xhr.status < 300) {
          resolve(parsed as { release: Release; install_urls?: InstallUrls });
          return;
        }
        const errBody: ApiErrorBody =
          parsed && typeof parsed === 'object' && 'error' in parsed && (parsed as { error?: ApiErrorBody }).error
            ? (parsed as { error: ApiErrorBody }).error
            : { code: `HTTP_${xhr.status}`, message: xhr.statusText || 'Upload failed' };
        reject(new ApiError(xhr.status, errBody));
      });

      xhr.addEventListener('error', () => {
        reject(new ApiError(0, { code: 'NETWORK', message: 'NETWORK_ERROR' }));
      });
      xhr.addEventListener('abort', () => {
        reject(new ApiError(0, { code: 'ABORTED', message: 'Upload cancelled' }));
      });

      const form = new FormData();
      form.append('file', data.file, data.file.name);
      if (data.channel) form.append('channel', data.channel);
      if (data.changelog && data.changelog.trim()) form.append('changelog', data.changelog.trim());
      xhr.send(form);
    }),

  getRelease: (id: string) =>
    request<{ release: Release; install_urls?: InstallUrls }>(
      `/api/v1/releases/${encodeURIComponent(id)}`,
    ),
  updateRelease: (id: string, data: { changelog?: string; is_enabled?: boolean }) =>
    request<{ release: Release }>(`/api/v1/releases/${encodeURIComponent(id)}`, {
      method: 'PATCH',
      body: JSON.stringify(data),
    }),
  deleteRelease: (id: string) =>
    request<void>(`/api/v1/releases/${encodeURIComponent(id)}`, { method: 'DELETE' }),

  // --- Short Links ---
  listShortLinks: (appSlug?: string) => {
    const qs = appSlug ? `?app_slug=${encodeURIComponent(appSlug)}` : '';
    return request<{ short_links: ShortLink[] }>(`/api/v1/short-links${qs}`);
  },
  createShortLink: (data: {
    app_slug: string;
    code?: string;
    target_type: ShortLinkTargetType;
    channel_slug?: string;
    release_id?: string;
    platform_filter?: Platform;
    title?: string;
    password?: string;
    expires_at?: string;
  }) =>
    request<{ short_link: ShortLink; url?: string }>('/api/v1/short-links', {
      method: 'POST',
      body: JSON.stringify(data),
    }),
  toggleShortLink: (id: string, is_active: boolean) =>
    request<{ short_link: ShortLink }>(`/api/v1/short-links/${encodeURIComponent(id)}`, {
      method: 'PATCH',
      body: JSON.stringify({ is_active }),
    }),
  deleteShortLink: (id: string) =>
    request<void>(`/api/v1/short-links/${encodeURIComponent(id)}`, { method: 'DELETE' }),

  // --- Public Distribution ---
  publicApp: (slug: string, channel?: string) => {
    const qs = channel ? `?channel=${encodeURIComponent(channel)}` : '';
    return request<PublicDistributionResponse>(
      `/api/v1/public/apps/${encodeURIComponent(slug)}${qs}`,
    );
  },
  publicShort: (code: string) =>
    request<PublicDistributionResponse>(`/api/v1/public/short/${encodeURIComponent(code)}`),
  publicUnlock: (data: { app_slug?: string; short_code?: string; password: string }) =>
    request<{ unlocked: boolean }>('/api/v1/public/unlock', {
      method: 'POST',
      body: JSON.stringify(data),
    }),

  // --- MCP & AI ---
  mcpRpc: <T = unknown>(method: string, params?: Record<string, unknown>, id: number | string = Date.now()) =>
    request<{ jsonrpc: string; id: number | string; result?: T; error?: { code: number; message: string; data?: unknown } }>(
      '/mcp',
      {
        method: 'POST',
        body: JSON.stringify({ jsonrpc: '2.0', id, method, params: params ?? {} }),
      },
    ),

  fetchLlmsTxt: async (): Promise<string> => {
    const res = await fetch('/llms.txt', { credentials: 'same-origin' });
    if (!res.ok) throw new ApiError(res.status, { code: `HTTP_${res.status}`, message: res.statusText });
    return res.text();
  },
};
