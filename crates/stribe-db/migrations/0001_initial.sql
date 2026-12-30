-- Stribe initial SQLite schema (WAL mode + strict foreign keys).
-- Timestamps are stored as canonical fixed-width UTC RFC3339 strings for exact lexicographical ordering.

CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY NOT NULL,
    username TEXT NOT NULL UNIQUE,
    email TEXT,
    display_name TEXT NOT NULL,
    password_hash TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('admin', 'maintainer', 'viewer')),
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    last_login_at TEXT
);

CREATE TABLE IF NOT EXISTS sessions (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    remember_me INTEGER NOT NULL DEFAULT 0 CHECK (remember_me IN (0, 1)),
    ip_address TEXT,
    user_agent TEXT,
    expires_at TEXT NOT NULL,
    last_seen_at TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sessions_user_id ON sessions(user_id);
CREATE INDEX IF NOT EXISTS idx_sessions_expires_at ON sessions(expires_at);

CREATE TABLE IF NOT EXISTS api_tokens (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    token_prefix TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    scopes TEXT NOT NULL,
    app_ids TEXT,
    expires_at TEXT,
    last_used_at TEXT,
    revoked_at TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_api_tokens_user_id ON api_tokens(user_id);

CREATE TABLE IF NOT EXISTS apps (
    id TEXT PRIMARY KEY NOT NULL,
    slug TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    icon_key TEXT,
    visibility TEXT NOT NULL DEFAULT 'public_link'
        CHECK (visibility IN ('public_link', 'password', 'private')),
    download_password_hash TEXT,
    default_channel_slug TEXT NOT NULL DEFAULT 'release',
    android_package_name TEXT,
    ios_bundle_id TEXT,
    harmony_bundle_name TEXT,
    created_by TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_apps_created_by ON apps(created_by);
CREATE INDEX IF NOT EXISTS idx_apps_updated_at ON apps(updated_at DESC);

CREATE TABLE IF NOT EXISTS app_members (
    app_id TEXT NOT NULL REFERENCES apps(id) ON DELETE CASCADE,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    role TEXT NOT NULL CHECK (role IN ('owner', 'maintainer', 'viewer')),
    created_at TEXT NOT NULL,
    PRIMARY KEY (app_id, user_id)
);

CREATE INDEX IF NOT EXISTS idx_app_members_user_id ON app_members(user_id);

CREATE TABLE IF NOT EXISTS channels (
    id TEXT PRIMARY KEY NOT NULL,
    app_id TEXT NOT NULL REFERENCES apps(id) ON DELETE CASCADE,
    slug TEXT NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    is_default INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    created_at TEXT NOT NULL,
    UNIQUE (app_id, slug)
);

CREATE INDEX IF NOT EXISTS idx_channels_app_id ON channels(app_id);

CREATE TABLE IF NOT EXISTS releases (
    id TEXT PRIMARY KEY NOT NULL,
    app_id TEXT NOT NULL REFERENCES apps(id) ON DELETE CASCADE,
    channel_id TEXT NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    platform TEXT NOT NULL CHECK (platform IN ('android', 'ios', 'harmony')),
    release_number INTEGER NOT NULL CHECK (release_number > 0),
    version_name TEXT NOT NULL,
    version_code TEXT NOT NULL,
    bundle_id TEXT NOT NULL,
    min_os_version TEXT,
    file_name TEXT NOT NULL,
    file_size INTEGER NOT NULL CHECK (file_size >= 0),
    sha256 TEXT NOT NULL,
    storage_key TEXT NOT NULL,
    icon_key TEXT,
    changelog TEXT NOT NULL DEFAULT '',
    metadata TEXT NOT NULL DEFAULT '{}',
    download_count INTEGER NOT NULL DEFAULT 0 CHECK (download_count >= 0),
    is_enabled INTEGER NOT NULL DEFAULT 1 CHECK (is_enabled IN (0, 1)),
    uploaded_by TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (app_id, channel_id, platform, release_number)
);

CREATE INDEX IF NOT EXISTS idx_releases_app_platform_created
    ON releases(app_id, platform, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_releases_app_channel_platform
    ON releases(app_id, channel_id, platform, release_number DESC);
CREATE INDEX IF NOT EXISTS idx_releases_created_at
    ON releases(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_releases_channel_id
    ON releases(channel_id);

CREATE TABLE IF NOT EXISTS short_links (
    id TEXT PRIMARY KEY NOT NULL,
    code TEXT NOT NULL UNIQUE,
    target_type TEXT NOT NULL CHECK (target_type IN ('app', 'channel', 'release')),
    app_id TEXT NOT NULL REFERENCES apps(id) ON DELETE CASCADE,
    channel_id TEXT REFERENCES channels(id) ON DELETE SET NULL,
    release_id TEXT REFERENCES releases(id) ON DELETE SET NULL,
    platform_filter TEXT CHECK (platform_filter IS NULL OR platform_filter IN ('android', 'ios', 'harmony')),
    title TEXT NOT NULL DEFAULT '',
    password_hash TEXT,
    expires_at TEXT,
    click_count INTEGER NOT NULL DEFAULT 0 CHECK (click_count >= 0),
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_by TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_short_links_app_id ON short_links(app_id);
CREATE INDEX IF NOT EXISTS idx_short_links_app_lookup
    ON short_links(app_id, is_active, target_type, created_at ASC);

CREATE TABLE IF NOT EXISTS audit_logs (
    id TEXT PRIMARY KEY NOT NULL,
    actor_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    actor_token_id TEXT REFERENCES api_tokens(id) ON DELETE SET NULL,
    action TEXT NOT NULL,
    resource_type TEXT NOT NULL,
    resource_id TEXT NOT NULL,
    summary TEXT NOT NULL,
    ip_address TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_audit_logs_created_at ON audit_logs(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_audit_logs_resource ON audit_logs(resource_type, resource_id);
