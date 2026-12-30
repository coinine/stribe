//! `models`: Authoritative domain entities, value objects, and DTOs shared across Stribe.
//!
//! Single responsibility: define strongly-typed domain structures for Apps, Channels,
//! Releases, ShortLinks, Users, Sessions, API Tokens, and Parsed Packages.
//! Excludes: persistence queries and HTTP serialization envelopes.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

use crate::error::DomainError;

/// Supported target mobile platforms under a single App.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Android,
    Ios,
    Harmony,
}

impl Platform {
    pub const ALL: [Platform; 3] = [Platform::Android, Platform::Ios, Platform::Harmony];

    pub fn as_str(&self) -> &'static str {
        match self {
            Platform::Android => "android",
            Platform::Ios => "ios",
            Platform::Harmony => "harmony",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Platform::Android => "Android",
            Platform::Ios => "iOS",
            Platform::Harmony => "HarmonyOS",
        }
    }

    pub fn file_extension(&self) -> &'static str {
        match self {
            Platform::Android => "apk",
            Platform::Ios => "ipa",
            Platform::Harmony => "hap",
        }
    }

    pub fn content_type(&self) -> &'static str {
        match self {
            Platform::Android => "application/vnd.android.package-archive",
            Platform::Ios => "application/octet-stream",
            Platform::Harmony => "application/vnd.harmonyos.hap",
        }
    }
}

impl fmt::Display for Platform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Platform {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "android" | "apk" => Ok(Platform::Android),
            "ios" | "ipa" => Ok(Platform::Ios),
            "harmony" | "harmonyos" | "hap" | "ohos" => Ok(Platform::Harmony),
            other => Err(DomainError::validation_with_hint(
                "INVALID_PLATFORM",
                format!("Unsupported platform '{other}'"),
                "Use one of: android, ios, harmony.",
            )),
        }
    }
}

/// Global user role inside the company Stribe instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GlobalRole {
    Admin,
    Maintainer,
    Viewer,
}

impl GlobalRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            GlobalRole::Admin => "admin",
            GlobalRole::Maintainer => "maintainer",
            GlobalRole::Viewer => "viewer",
        }
    }
}

impl fmt::Display for GlobalRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for GlobalRole {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "admin" => Ok(GlobalRole::Admin),
            "maintainer" => Ok(GlobalRole::Maintainer),
            "viewer" => Ok(GlobalRole::Viewer),
            other => Err(DomainError::validation_with_hint(
                "INVALID_ROLE",
                format!("Invalid global role '{other}'"),
                "Use one of: admin, maintainer, viewer.",
            )),
        }
    }
}

/// Per-app member role override.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppRole {
    Owner,
    Maintainer,
    Viewer,
}

impl AppRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            AppRole::Owner => "owner",
            AppRole::Maintainer => "maintainer",
            AppRole::Viewer => "viewer",
        }
    }
}

impl fmt::Display for AppRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for AppRole {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "owner" => Ok(AppRole::Owner),
            "maintainer" => Ok(AppRole::Maintainer),
            "viewer" => Ok(AppRole::Viewer),
            other => Err(DomainError::validation_with_hint(
                "INVALID_APP_ROLE",
                format!("Invalid app role '{other}'"),
                "Use one of: owner, maintainer, viewer.",
            )),
        }
    }
}

/// Download page visibility for an App.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppVisibility {
    PublicLink,
    Password,
    Private,
}

impl AppVisibility {
    pub fn as_str(&self) -> &'static str {
        match self {
            AppVisibility::PublicLink => "public_link",
            AppVisibility::Password => "password",
            AppVisibility::Private => "private",
        }
    }
}

impl FromStr for AppVisibility {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "public_link" | "public" => Ok(AppVisibility::PublicLink),
            "password" => Ok(AppVisibility::Password),
            "private" => Ok(AppVisibility::Private),
            other => Err(DomainError::validation_with_hint(
                "INVALID_VISIBILITY",
                format!("Invalid visibility '{other}'"),
                "Use one of: public_link, password, private.",
            )),
        }
    }
}

/// Fine-grained Personal Access Token scopes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TokenScope {
    #[serde(rename = "apps:read")]
    AppsRead,
    #[serde(rename = "apps:write")]
    AppsWrite,
    #[serde(rename = "releases:read")]
    ReleasesRead,
    #[serde(rename = "releases:write")]
    ReleasesWrite,
    #[serde(rename = "shortlinks:write")]
    ShortLinksWrite,
    #[serde(rename = "mcp")]
    Mcp,
    #[serde(rename = "admin")]
    Admin,
}

impl TokenScope {
    pub const ALL: [TokenScope; 7] = [
        TokenScope::AppsRead,
        TokenScope::AppsWrite,
        TokenScope::ReleasesRead,
        TokenScope::ReleasesWrite,
        TokenScope::ShortLinksWrite,
        TokenScope::Mcp,
        TokenScope::Admin,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            TokenScope::AppsRead => "apps:read",
            TokenScope::AppsWrite => "apps:write",
            TokenScope::ReleasesRead => "releases:read",
            TokenScope::ReleasesWrite => "releases:write",
            TokenScope::ShortLinksWrite => "shortlinks:write",
            TokenScope::Mcp => "mcp",
            TokenScope::Admin => "admin",
        }
    }
}

impl FromStr for TokenScope {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim() {
            "apps:read" => Ok(TokenScope::AppsRead),
            "apps:write" => Ok(TokenScope::AppsWrite),
            "releases:read" => Ok(TokenScope::ReleasesRead),
            "releases:write" => Ok(TokenScope::ReleasesWrite),
            "shortlinks:write" => Ok(TokenScope::ShortLinksWrite),
            "mcp" => Ok(TokenScope::Mcp),
            "admin" => Ok(TokenScope::Admin),
            other => Err(DomainError::validation_with_hint(
                "INVALID_SCOPE",
                format!("Unsupported token scope '{other}'"),
                "Valid scopes: apps:read, apps:write, releases:read, releases:write, shortlinks:write, mcp, admin.",
            )),
        }
    }
}

/// Target kind of a short link `/s/{code}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShortLinkTargetType {
    App,
    Channel,
    Release,
}

impl ShortLinkTargetType {
    pub fn as_str(&self) -> &'static str {
        match self {
            ShortLinkTargetType::App => "app",
            ShortLinkTargetType::Channel => "channel",
            ShortLinkTargetType::Release => "release",
        }
    }
}

impl FromStr for ShortLinkTargetType {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "app" => Ok(ShortLinkTargetType::App),
            "channel" => Ok(ShortLinkTargetType::Channel),
            "release" => Ok(ShortLinkTargetType::Release),
            other => Err(DomainError::validation_with_hint(
                "INVALID_TARGET_TYPE",
                format!("Invalid short link target_type '{other}'"),
                "Use one of: app, channel, release.",
            )),
        }
    }
}

/// Authenticated caller context (either browser Opaque Session or Bearer API Token).
#[derive(Debug, Clone)]
pub struct AuthActor {
    pub user: User,
    pub session_id: Option<String>,
    pub token_id: Option<String>,
    /// None means full session access governed by user's role; Some restricts to explicit scopes.
    pub token_scopes: Option<Vec<TokenScope>>,
    /// Optional app_id allowlist on scoped API tokens.
    pub token_app_ids: Option<Vec<String>>,
}

impl AuthActor {
    pub fn has_scope(&self, required: TokenScope) -> bool {
        match &self.token_scopes {
            None => true,
            Some(scopes) => scopes.contains(&TokenScope::Admin) || scopes.contains(&required),
        }
    }

    pub fn allows_app_id(&self, app_id: &str) -> bool {
        match &self.token_app_ids {
            None => true,
            Some(ids) if ids.is_empty() => true,
            Some(ids) => ids.iter().any(|id| id == app_id),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    pub username: String,
    pub email: Option<String>,
    pub display_name: String,
    #[serde(skip_serializing)]
    pub password_hash: String,
    pub role: GlobalRole,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub last_login_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub user_id: String,
    #[serde(skip_serializing)]
    pub token_hash: String,
    pub remember_me: bool,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub expires_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiToken {
    pub id: String,
    pub user_id: String,
    pub name: String,
    pub token_prefix: String,
    #[serde(skip_serializing)]
    pub token_hash: String,
    pub scopes: Vec<TokenScope>,
    pub app_ids: Option<Vec<String>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreatedApiToken {
    pub token: ApiToken,
    pub plaintext_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct App {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub icon_key: Option<String>,
    pub visibility: AppVisibility,
    #[serde(skip_serializing)]
    pub download_password_hash: Option<String>,
    pub default_channel_slug: String,
    pub android_package_name: Option<String>,
    pub ios_bundle_id: Option<String>,
    pub harmony_bundle_name: Option<String>,
    pub created_by: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppMember {
    pub app_id: String,
    pub user_id: String,
    pub role: AppRole,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppMemberDetail {
    pub app_id: String,
    pub user_id: String,
    pub username: String,
    pub display_name: String,
    pub email: Option<String>,
    pub global_role: GlobalRole,
    pub role: AppRole,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Channel {
    pub id: String,
    pub app_id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub is_default: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Release {
    pub id: String,
    pub app_id: String,
    pub channel_id: String,
    pub platform: Platform,
    pub release_number: i64,
    pub version_name: String,
    pub version_code: String,
    pub bundle_id: String,
    pub min_os_version: Option<String>,
    pub file_name: String,
    pub file_size: i64,
    pub sha256: String,
    pub storage_key: String,
    pub icon_key: Option<String>,
    pub changelog: String,
    pub metadata: serde_json::Value,
    pub download_count: i64,
    pub is_enabled: bool,
    pub uploaded_by: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortLink {
    pub id: String,
    pub code: String,
    pub target_type: ShortLinkTargetType,
    pub app_id: String,
    pub channel_id: Option<String>,
    pub release_id: Option<String>,
    pub platform_filter: Option<Platform>,
    pub title: String,
    #[serde(skip_serializing)]
    pub password_hash: Option<String>,
    pub has_password: bool,
    pub expires_at: Option<DateTime<Utc>>,
    pub click_count: i64,
    pub is_active: bool,
    pub created_by: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLog {
    pub id: String,
    pub actor_user_id: Option<String>,
    pub actor_token_id: Option<String>,
    pub action: String,
    pub resource_type: String,
    pub resource_id: String,
    pub summary: String,
    pub ip_address: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// Output of `PackageParser::parse_file` across Android `.apk`, iOS `.ipa`, and HarmonyOS `.hap`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedPackage {
    pub platform: Platform,
    pub app_name: Option<String>,
    pub bundle_id: String,
    pub version_name: String,
    pub version_code: String,
    pub min_os_version: Option<String>,
    /// Extracted PNG/WebP icon bytes when available.
    #[serde(skip)]
    pub icon_bytes: Option<Vec<u8>>,
    pub icon_content_type: Option<String>,
    /// Platform-specific structured metadata (provisioning profile, ABIs, module name, deviceTypes, etc.)
    pub metadata: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformLatestSummary {
    pub platform: Platform,
    pub release_id: String,
    pub channel_id: String,
    pub channel_slug: String,
    pub release_number: i64,
    pub version_name: String,
    pub version_code: String,
    pub file_size: i64,
    pub download_count: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSummaryView {
    pub app: App,
    pub channels_count: i64,
    pub releases_count: i64,
    pub total_downloads: i64,
    pub latest_by_platform: Vec<PlatformLatestSummary>,
    pub primary_short_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformOverview {
    pub total_apps: i64,
    pub total_releases: i64,
    pub total_downloads: i64,
    pub total_short_links: i64,
    pub total_users: i64,
    pub storage_backend: String,
    pub recent_releases: Vec<RecentReleaseItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecentReleaseItem {
    pub release: Release,
    pub app_slug: String,
    pub app_name: String,
    pub channel_slug: String,
    pub channel_name: String,
}

#[derive(Debug, Clone, Default)]
pub struct ReleaseFilter {
    pub channel_id: Option<String>,
    pub platform: Option<Platform>,
    pub include_disabled: bool,
    pub limit: i64,
    pub offset: i64,
}
