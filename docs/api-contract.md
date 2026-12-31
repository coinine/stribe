# Stribe REST API v1 & MCP Contract

Single source of truth for `stribe-server`, `web/` console, and `stribe-web` documentation.

## Error Envelope

All non-2xx JSON responses use:
```json
{
  "error": {
    "code": "ERROR_CODE",
    "message": "Human readable explanation",
    "hint": "Optional remediation hint for humans & AI agents"
  }
}
```

## Authentication

- Browser Console: Opaque session token in `HttpOnly; SameSite=Lax; Path={base_path|/}` cookie `stribe_session` (`stbs_...`, SHA-256 hashed in SQLite; 24h sliding or 30d remember-me). State-changing requests verify `Origin` / `Sec-Fetch-Site`.
- API / CI / MCP: `Authorization: Bearer stb_...` (SHA-256 hashed in SQLite, scoped with `apps:read`, `apps:write`, `releases:read`, `releases:write`, `mcp`, `admin`).
- Subpath Deployment: Setting `STRIBE_PUBLIC_URL=https://example.com/stribe` automatically mounts all routes, cookies, OpenAPI servers, OTA manifests, and embedded SPA `<base href>` under `/stribe` while keeping root `/healthz` and `/readyz` probes active.

## Endpoints

### Auth
- `GET /api/v1/auth/status` -> `{ needs_setup: boolean, public_url: string, storage_backend: string, version: string }`
- `POST /api/v1/auth/bootstrap` `{ username, password, display_name?, email? }` -> `201 { user }` (sets session cookie)
- `POST /api/v1/auth/login` `{ username, password, remember_me? }` -> `200 { user }` (sets session cookie)
- `POST /api/v1/auth/logout` -> `204`
- `GET /api/v1/auth/me` -> `200 { user, session_id }`
- `POST /api/v1/auth/password` `{ current_password, new_password }` -> `204`
- `GET /api/v1/auth/sessions` -> `200 { sessions: Session[] }`
- `DELETE /api/v1/auth/sessions/:id` -> `204`

### Overview
- `GET /api/v1/overview` -> `200 PlatformOverview`

### Users (Admin)
- `GET /api/v1/users` -> `200 { users: User[] }`
- `POST /api/v1/users` `{ username, password, display_name?, email?, role }` -> `201 { user }`
- `PATCH /api/v1/users/:id` `{ display_name?, email?, role?, is_active?, reset_password? }` -> `200 { user }`

### API Tokens
- `GET /api/v1/tokens` -> `200 { tokens: ApiToken[] }`
- `POST /api/v1/tokens` `{ name, scopes, app_ids?, expires_in_days? }` -> `201 { token, plaintext_token }`
- `DELETE /api/v1/tokens/:id` -> `204`

### Apps, Channels, Members
- `GET /api/v1/apps` -> `200 { apps: AppSummaryView[] }`
- `POST /api/v1/apps` `{ name, slug?, description?, visibility?, download_password? }` -> `201 { app, channels }`
- `GET /api/v1/apps/:slug` -> `200 { app, channels, latest_by_platform }`
- `PATCH /api/v1/apps/:slug` `{ name?, description?, visibility?, download_password?, default_channel_slug? }` -> `200 { app }`
- `DELETE /api/v1/apps/:slug` -> `204`
- `GET /api/v1/apps/:slug/channels` -> `200 { channels: Channel[] }`
- `POST /api/v1/apps/:slug/channels` `{ slug, name, description? }` -> `201 { channel }`
- `GET /api/v1/apps/:slug/members` -> `200 { members: AppMemberDetail[] }`
- `PUT /api/v1/apps/:slug/members` `{ username, role }` -> `200 { member }`
- `DELETE /api/v1/apps/:slug/members/:user_id` -> `204`

### Releases
- `GET /api/v1/apps/:slug/releases?channel=&platform=&include_disabled=&limit=&offset=` -> `200 { releases: Release[] }`
- `POST /api/v1/apps/:slug/releases` (`multipart/form-data`: `file`, `channel?`, `platform?`, `changelog?`) -> `201 { release, install_urls }`
- `GET /api/v1/releases/:id` -> `200 { release, install_urls }`
- `PATCH /api/v1/releases/:id` `{ changelog?, is_enabled? }` -> `200 { release }`
- `DELETE /api/v1/releases/:id` -> `204`

### Public Distribution & OTA
- `GET /api/v1/public/apps/:slug?channel=&platform=&release=` -> `PublicDistributionResponse`
- `POST /api/v1/public/unlock` `{ app_slug, password }` -> `200 { unlocked: true }`
- `GET /d/:slug` -> SPA download page (supports optional `?channel=&platform=&release=`, with server-injected `<base>`, `<title>`, & OpenGraph tags)
- `GET /dl/:release_id/package` -> Binary download (proxy stream or 302 S3 presigned URL)
- `GET /dl/:release_id/icon` -> Release icon image
- `GET /dl/apps/:slug/icon` -> App icon image
- `GET /ota/ios/:release_id/manifest.plist` -> iOS OTA XML manifest
- `GET /ota/harmony/:release_id/manifest.json5` -> HarmonyOS NEXT Enterprise OTA manifest.json5

### AI & MCP & Ops
- `POST /mcp` -> MCP JSON-RPC 2.0 Streamable HTTP endpoint (`initialize`, `tools/list`, `tools/call`, `resources/list`, `resources/read`, `prompts/list`, `prompts/get`)
- `GET /api/v1/openapi.json` -> OpenAPI 3.1.0 specification
- `GET /llms.txt` -> AI-agent-friendly platform summary & quickstart
- `GET /healthz` -> `{ status: "ok" }`
- `GET /readyz` -> `{ status: "ready", database: "ok", storage: "s3" | "local" }`
