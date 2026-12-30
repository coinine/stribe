//! `ports`: Abstract trait boundaries for storage, package parsing, password hashing, and persistence.
//!
//! Single responsibility: define minimal, interface-segregated (ISP) traits so domain services
//! depend only on abstractions (DIP), enabling independent testing and zero-coupling adapters.

use async_trait::async_trait;
use bytes::Bytes;
use chrono::{DateTime, Utc};
use futures::stream::BoxStream;
use std::path::Path;
use std::time::Duration;

use crate::error::DomainResult;
use crate::models::*;

pub type ByteStream = BoxStream<'static, DomainResult<Bytes>>;

#[derive(Debug, Clone)]
pub struct StoredObjectMeta {
    pub size: u64,
    pub content_type: Option<String>,
    pub etag: Option<String>,
}

/// Abstract S3-compatible / Local object storage boundary.
#[async_trait]
pub trait ObjectStorage: Send + Sync {
    /// Human-readable backend label (`"s3"` or `"local"`).
    fn backend_name(&self) -> &'static str;

    /// Stream a local file into object storage (avoids buffering large APKs/IPAs in RAM).
    async fn put_file(&self, key: &str, file_path: &Path, content_type: &str) -> DomainResult<()>;

    /// Store small blobs (such as extracted app icons).
    async fn put_bytes(&self, key: &str, data: Bytes, content_type: &str) -> DomainResult<()>;

    /// Stream an object back to callers.
    async fn get_stream(&self, key: &str) -> DomainResult<(ByteStream, StoredObjectMeta)>;

    /// Read a small object into memory (used for icons / small assets).
    async fn get_bytes(&self, key: &str) -> DomainResult<(Bytes, StoredObjectMeta)>;

    /// Check object existence & metadata.
    async fn head(&self, key: &str) -> DomainResult<Option<StoredObjectMeta>>;

    /// Delete an object (idempotent).
    async fn delete(&self, key: &str) -> DomainResult<()>;

    /// Generate a time-limited presigned GET URL when supported by the backend (S3/OSS/COS/MinIO).
    /// Returns `Ok(None)` for backends without presigned URLs (such as local filesystem).
    async fn presign_get(
        &self,
        key: &str,
        expires_in: Duration,
        download_file_name: Option<&str>,
    ) -> DomainResult<Option<String>>;

    /// Generate a time-limited presigned PUT URL for direct client uploads when supported.
    async fn presign_put(
        &self,
        key: &str,
        content_type: &str,
        expires_in: Duration,
    ) -> DomainResult<Option<String>>;
}

/// Abstract mobile binary package parser (OCP: new platforms plug in without touching core).
pub trait PackageParser: Send + Sync {
    fn supports_extension(&self, ext: &str) -> bool;
    fn parse_file(&self, path: &Path, original_file_name: &str) -> DomainResult<ParsedPackage>;
}

/// Abstract password hashing provider (DIP: isolates Argon2id details from services).
pub trait PasswordHasher: Send + Sync {
    fn hash(&self, plaintext: &str) -> DomainResult<String>;
    fn verify(&self, plaintext: &str, hash: &str) -> DomainResult<bool>;
}

// ============================================================================
// Focused Repository Traits (ISP — each aggregate owns its own compact trait)
// ============================================================================

#[async_trait]
pub trait UserRepo: Send + Sync {
    async fn count_users(&self) -> DomainResult<i64>;
    async fn find_by_id(&self, id: &str) -> DomainResult<Option<User>>;
    async fn find_by_username(&self, username: &str) -> DomainResult<Option<User>>;
    async fn list_users(&self) -> DomainResult<Vec<User>>;
    async fn insert_user(&self, user: &User) -> DomainResult<()>;
    async fn update_user(
        &self,
        id: &str,
        display_name: &str,
        email: Option<&str>,
        role: GlobalRole,
        is_active: bool,
        updated_at: DateTime<Utc>,
    ) -> DomainResult<()>;
    async fn update_password(
        &self,
        id: &str,
        password_hash: &str,
        updated_at: DateTime<Utc>,
    ) -> DomainResult<()>;
    async fn touch_last_login(&self, id: &str, at: DateTime<Utc>) -> DomainResult<()>;
}

#[async_trait]
pub trait SessionRepo: Send + Sync {
    async fn insert_session(&self, session: &Session) -> DomainResult<()>;
    async fn find_session_with_user_by_hash(
        &self,
        token_hash: &str,
    ) -> DomainResult<Option<(Session, User)>>;
    async fn list_user_sessions(&self, user_id: &str) -> DomainResult<Vec<Session>>;
    async fn touch_session(
        &self,
        id: &str,
        last_seen_at: DateTime<Utc>,
        expires_at: DateTime<Utc>,
    ) -> DomainResult<()>;
    async fn delete_session(&self, id: &str) -> DomainResult<()>;
    async fn delete_user_sessions(&self, user_id: &str) -> DomainResult<()>;
    async fn purge_expired(&self, now: DateTime<Utc>) -> DomainResult<u64>;
}

#[async_trait]
pub trait ApiTokenRepo: Send + Sync {
    async fn insert_token(&self, token: &ApiToken) -> DomainResult<()>;
    async fn find_token_with_user_by_hash(
        &self,
        token_hash: &str,
    ) -> DomainResult<Option<(ApiToken, User)>>;
    async fn find_by_id(&self, id: &str) -> DomainResult<Option<ApiToken>>;
    async fn list_by_user(&self, user_id: &str) -> DomainResult<Vec<ApiToken>>;
    async fn list_all(&self) -> DomainResult<Vec<ApiToken>>;
    async fn touch_last_used(&self, id: &str, at: DateTime<Utc>) -> DomainResult<()>;
    async fn revoke_token(&self, id: &str, revoked_at: DateTime<Utc>) -> DomainResult<()>;
}

#[async_trait]
pub trait AppRepo: Send + Sync {
    async fn insert_app(&self, app: &App) -> DomainResult<()>;
    async fn find_by_id(&self, id: &str) -> DomainResult<Option<App>>;
    async fn find_by_slug(&self, slug: &str) -> DomainResult<Option<App>>;
    async fn list_all_apps(&self) -> DomainResult<Vec<App>>;
    async fn list_apps_for_user(&self, user_id: &str) -> DomainResult<Vec<App>>;
    async fn update_app(&self, app: &App) -> DomainResult<()>;
    async fn delete_app(&self, id: &str) -> DomainResult<()>;

    // App membership
    async fn find_member(&self, app_id: &str, user_id: &str) -> DomainResult<Option<AppMember>>;
    async fn list_members(&self, app_id: &str) -> DomainResult<Vec<AppMemberDetail>>;
    async fn upsert_member(&self, member: &AppMember) -> DomainResult<()>;
    async fn remove_member(&self, app_id: &str, user_id: &str) -> DomainResult<()>;
}

#[async_trait]
pub trait ChannelRepo: Send + Sync {
    async fn insert_channel(&self, channel: &Channel) -> DomainResult<()>;
    async fn find_by_id(&self, id: &str) -> DomainResult<Option<Channel>>;
    async fn find_by_slug(&self, app_id: &str, slug: &str) -> DomainResult<Option<Channel>>;
    async fn list_by_app(&self, app_id: &str) -> DomainResult<Vec<Channel>>;
    async fn delete_channel(&self, id: &str) -> DomainResult<()>;
}

#[async_trait]
pub trait ReleaseRepo: Send + Sync {
    async fn next_release_number(
        &self,
        app_id: &str,
        channel_id: &str,
        platform: Platform,
    ) -> DomainResult<i64>;
    async fn insert_release(&self, release: &Release) -> DomainResult<()>;
    async fn find_by_id(&self, id: &str) -> DomainResult<Option<Release>>;
    async fn list_releases(
        &self,
        app_id: &str,
        filter: &ReleaseFilter,
    ) -> DomainResult<Vec<Release>>;
    async fn latest_by_app_platforms(
        &self,
        app_id: &str,
        channel_id: Option<&str>,
    ) -> DomainResult<Vec<PlatformLatestSummary>>;
    async fn list_recent_releases(&self, limit: i64) -> DomainResult<Vec<RecentReleaseItem>>;
    async fn update_release(
        &self,
        id: &str,
        changelog: &str,
        is_enabled: bool,
        updated_at: DateTime<Utc>,
    ) -> DomainResult<()>;
    async fn increment_downloads(&self, id: &str) -> DomainResult<()>;
    async fn delete_release(&self, id: &str) -> DomainResult<()>;
    async fn count_and_downloads_for_app(&self, app_id: &str) -> DomainResult<(i64, i64)>;
    async fn platform_totals(&self) -> DomainResult<(i64, i64, i64, i64)>;
}

#[async_trait]
pub trait ShortLinkRepo: Send + Sync {
    async fn insert_short_link(&self, link: &ShortLink) -> DomainResult<()>;
    async fn find_by_id(&self, id: &str) -> DomainResult<Option<ShortLink>>;
    async fn find_by_code(&self, code: &str) -> DomainResult<Option<ShortLink>>;
    async fn find_primary_for_app(&self, app_id: &str) -> DomainResult<Option<ShortLink>>;
    async fn list_all(&self) -> DomainResult<Vec<ShortLink>>;
    async fn list_by_app(&self, app_id: &str) -> DomainResult<Vec<ShortLink>>;
    async fn update_short_link(&self, link: &ShortLink) -> DomainResult<()>;
    async fn increment_clicks(&self, id: &str) -> DomainResult<()>;
    async fn delete_short_link(&self, id: &str) -> DomainResult<()>;
}

#[async_trait]
pub trait AuditRepo: Send + Sync {
    async fn insert_audit(&self, entry: &AuditLog) -> DomainResult<()>;
    async fn list_recent(&self, limit: i64) -> DomainResult<Vec<AuditLog>>;
}
