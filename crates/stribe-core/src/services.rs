//! `services`: Application use-case services for Auth, Tokens, Apps/Channels/Members, Releases, and Short Links.
//!
//! Architectural design (SRP + DIP):
//! - Each service owns ONE cohesive domain capability.
//! - Services depend ONLY on port traits (`Arc<dyn ...Repo>`, `Arc<dyn ObjectStorage>`, `Arc<dyn PackageParser>`, `Arc<dyn PasswordHasher>`).
//! - Excludes: HTTP parsing, cookie serialization, SQL statements, and binary format parsing.

use bytes::Bytes;
use chrono::{DateTime, Duration, Utc};
use std::path::Path;
use std::sync::Arc;

use crate::crypto::{
    generate_opaque_token, generate_short_code, new_id, normalize_and_validate_short_code,
    normalize_and_validate_slug, normalize_and_validate_username, sha256_hex, slugify,
    validate_password,
};
use crate::error::{DomainError, DomainResult};
use crate::models::*;
use crate::policy::Policy;
use crate::ports::*;

const SESSION_STANDARD_HOURS: i64 = 24;
const SESSION_REMEMBER_DAYS: i64 = 30;
const SESSION_SLIDING_THRESHOLD_MINS: i64 = 30;

/// Aggregate handle wiring all cohesive Stribe domain services.
#[derive(Clone)]
pub struct StribeServices {
    pub auth: AuthService,
    pub tokens: TokenService,
    pub apps: AppService,
    pub releases: ReleaseService,
    pub short_links: ShortLinkService,
    pub storage: Arc<dyn ObjectStorage>,
    pub audits: Arc<dyn AuditRepo>,
}

// ============================================================================
// 1. AuthService — First-run bootstrap, login/logout, opaque sessions, users
// ============================================================================

#[derive(Clone)]
pub struct AuthService {
    users: Arc<dyn UserRepo>,
    sessions: Arc<dyn SessionRepo>,
    audits: Arc<dyn AuditRepo>,
    hasher: Arc<dyn PasswordHasher>,
}

pub struct LoginResult {
    pub user: User,
    pub session: Session,
    pub plaintext_session_token: String,
}

impl AuthService {
    pub fn new(
        users: Arc<dyn UserRepo>,
        sessions: Arc<dyn SessionRepo>,
        audits: Arc<dyn AuditRepo>,
        hasher: Arc<dyn PasswordHasher>,
    ) -> Self {
        Self {
            users,
            sessions,
            audits,
            hasher,
        }
    }

    pub async fn needs_setup(&self) -> DomainResult<bool> {
        Ok(self.users.count_users().await? == 0)
    }

    pub async fn bootstrap_admin(
        &self,
        username: &str,
        password: &str,
        display_name: Option<&str>,
        email: Option<&str>,
        ip_address: Option<String>,
    ) -> DomainResult<User> {
        if self.users.count_users().await? > 0 {
            return Err(DomainError::conflict(
                "ALREADY_INITIALIZED",
                "Stribe has already been initialized with an administrator account.",
            ));
        }
        let username = normalize_and_validate_username(username)?;
        validate_password(password)?;
        let now = Utc::now();
        let display = display_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&username)
            .to_string();
        let email = email
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        let user = User {
            id: new_id(),
            username,
            email,
            display_name: display,
            password_hash: self.hasher.hash(password)?,
            role: GlobalRole::Admin,
            is_active: true,
            created_at: now,
            updated_at: now,
            last_login_at: None,
        };
        self.users.insert_user(&user).await?;
        self.record_audit(
            Some(user.id.clone()),
            None,
            "user.bootstrap_admin",
            "user",
            &user.id,
            format!("Bootstrapped initial admin '{}'", user.username),
            ip_address,
        )
        .await;
        Ok(user)
    }

    pub async fn login(
        &self,
        username: &str,
        password: &str,
        remember_me: bool,
        ip_address: Option<String>,
        user_agent: Option<String>,
    ) -> DomainResult<LoginResult> {
        let normalized = username.trim().to_ascii_lowercase();
        let user = self
            .users
            .find_by_username(&normalized)
            .await?
            .ok_or_else(|| {
                DomainError::unauthorized("INVALID_CREDENTIALS", "Invalid username or password.")
            })?;

        if !user.is_active {
            return Err(DomainError::forbidden(
                "ACCOUNT_DISABLED",
                "This user account has been disabled.",
            ));
        }
        if !self.hasher.verify(password, &user.password_hash)? {
            return Err(DomainError::unauthorized(
                "INVALID_CREDENTIALS",
                "Invalid username or password.",
            ));
        }

        let now = Utc::now();
        let ttl = if remember_me {
            Duration::days(SESSION_REMEMBER_DAYS)
        } else {
            Duration::hours(SESSION_STANDARD_HOURS)
        };
        let plaintext = generate_opaque_token("stbs_");
        let session = Session {
            id: new_id(),
            user_id: user.id.clone(),
            token_hash: sha256_hex(plaintext.as_bytes()),
            remember_me,
            ip_address: ip_address.clone(),
            user_agent,
            expires_at: now + ttl,
            last_seen_at: now,
            created_at: now,
        };
        self.sessions.insert_session(&session).await?;
        self.users.touch_last_login(&user.id, now).await?;
        self.record_audit(
            Some(user.id.clone()),
            None,
            "user.login",
            "session",
            &session.id,
            format!("User '{}' signed in", user.username),
            ip_address,
        )
        .await;

        Ok(LoginResult {
            user,
            session,
            plaintext_session_token: plaintext,
        })
    }

    /// Resolve an opaque session token (`stbs_...`), sliding expiry when needed.
    pub async fn authenticate_session(&self, plaintext_token: &str) -> DomainResult<AuthActor> {
        let hash = sha256_hex(plaintext_token.as_bytes());
        let (session, user) = self
            .sessions
            .find_session_with_user_by_hash(&hash)
            .await?
            .ok_or_else(|| {
                DomainError::unauthorized("SESSION_INVALID", "Session is invalid or expired.")
            })?;

        let now = Utc::now();
        if session.expires_at <= now {
            let _ = self.sessions.delete_session(&session.id).await;
            return Err(DomainError::unauthorized(
                "SESSION_EXPIRED",
                "Session has expired. Please sign in again.",
            ));
        }
        if !user.is_active {
            return Err(DomainError::forbidden(
                "ACCOUNT_DISABLED",
                "This user account has been disabled.",
            ));
        }

        // Conditional sliding expiration (reduces SQLite writes on rapid parallel requests).
        if now - session.last_seen_at >= Duration::minutes(SESSION_SLIDING_THRESHOLD_MINS) {
            let new_expires = if session.remember_me {
                now + Duration::days(SESSION_REMEMBER_DAYS)
            } else {
                now + Duration::hours(SESSION_STANDARD_HOURS)
            };
            let _ = self
                .sessions
                .touch_session(&session.id, now, new_expires)
                .await;
        }

        Ok(AuthActor {
            user,
            session_id: Some(session.id),
            token_id: None,
            token_scopes: None,
            token_app_ids: None,
        })
    }

    pub async fn logout(&self, session_id: &str) -> DomainResult<()> {
        self.sessions.delete_session(session_id).await
    }

    pub async fn list_my_sessions(&self, actor: &AuthActor) -> DomainResult<Vec<Session>> {
        self.sessions.list_user_sessions(&actor.user.id).await
    }

    pub async fn revoke_my_session(&self, actor: &AuthActor, session_id: &str) -> DomainResult<()> {
        let sessions = self.sessions.list_user_sessions(&actor.user.id).await?;
        if sessions.iter().any(|s| s.id == session_id) {
            self.sessions.delete_session(session_id).await
        } else {
            Err(DomainError::not_found(
                "SESSION_NOT_FOUND",
                "Session not found.",
            ))
        }
    }

    pub async fn change_own_password(
        &self,
        actor: &AuthActor,
        current_password: &str,
        new_password: &str,
    ) -> DomainResult<()> {
        if !self
            .hasher
            .verify(current_password, &actor.user.password_hash)?
        {
            return Err(DomainError::unauthorized(
                "INVALID_PASSWORD",
                "Current password is incorrect.",
            ));
        }
        validate_password(new_password)?;
        let hash = self.hasher.hash(new_password)?;
        self.users
            .update_password(&actor.user.id, &hash, Utc::now())
            .await?;
        Ok(())
    }

    // --- Admin User Management ---

    pub async fn list_users(&self, actor: &AuthActor) -> DomainResult<Vec<User>> {
        Policy::require_admin(actor)?;
        self.users.list_users().await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_user(
        &self,
        actor: &AuthActor,
        username: &str,
        password: &str,
        display_name: Option<&str>,
        email: Option<&str>,
        role: GlobalRole,
        ip_address: Option<String>,
    ) -> DomainResult<User> {
        Policy::require_admin(actor)?;
        let username = normalize_and_validate_username(username)?;
        validate_password(password)?;
        if self.users.find_by_username(&username).await?.is_some() {
            return Err(DomainError::conflict(
                "USERNAME_EXISTS",
                format!("Username '{username}' already exists."),
            ));
        }
        let now = Utc::now();
        let display = display_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&username)
            .to_string();
        let email = email
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let user = User {
            id: new_id(),
            username,
            email,
            display_name: display,
            password_hash: self.hasher.hash(password)?,
            role,
            is_active: true,
            created_at: now,
            updated_at: now,
            last_login_at: None,
        };
        self.users.insert_user(&user).await?;
        self.record_audit(
            Some(actor.user.id.clone()),
            actor.token_id.clone(),
            "user.created",
            "user",
            &user.id,
            format!("Created user '{}' ({})", user.username, user.role),
            ip_address,
        )
        .await;
        Ok(user)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn update_user(
        &self,
        actor: &AuthActor,
        target_user_id: &str,
        display_name: Option<&str>,
        email: Option<Option<&str>>,
        role: Option<GlobalRole>,
        is_active: Option<bool>,
        reset_password: Option<&str>,
    ) -> DomainResult<User> {
        Policy::require_admin(actor)?;
        let mut target = self
            .users
            .find_by_id(target_user_id)
            .await?
            .ok_or_else(|| DomainError::not_found("USER_NOT_FOUND", "User not found."))?;

        if target.id == actor.user.id && is_active == Some(false) {
            return Err(DomainError::validation(
                "CANNOT_DISABLE_SELF",
                "You cannot disable your own administrator account.",
            ));
        }
        if target.id == actor.user.id && role.is_some_and(|r| r != GlobalRole::Admin) {
            return Err(DomainError::validation(
                "CANNOT_DEMOTE_SELF",
                "You cannot remove admin privileges from your own account.",
            ));
        }

        let now = Utc::now();
        if let Some(d) = display_name {
            let trimmed = d.trim();
            if !trimmed.is_empty() {
                target.display_name = trimmed.to_string();
            }
        }
        if let Some(e) = email {
            target.email = e
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
        }
        if let Some(r) = role {
            target.role = r;
        }
        if let Some(active) = is_active {
            target.is_active = active;
            if !active {
                let _ = self.sessions.delete_user_sessions(&target.id).await;
            }
        }
        self.users
            .update_user(
                &target.id,
                &target.display_name,
                target.email.as_deref(),
                target.role,
                target.is_active,
                now,
            )
            .await?;

        if let Some(pw) = reset_password {
            validate_password(pw)?;
            let hash = self.hasher.hash(pw)?;
            self.users.update_password(&target.id, &hash, now).await?;
        }
        target.updated_at = now;
        Ok(target)
    }

    #[allow(clippy::too_many_arguments)]
    async fn record_audit(
        &self,
        actor_user_id: Option<String>,
        actor_token_id: Option<String>,
        action: &str,
        resource_type: &str,
        resource_id: &str,
        summary: String,
        ip_address: Option<String>,
    ) {
        let _ = self
            .audits
            .insert_audit(&AuditLog {
                id: new_id(),
                actor_user_id,
                actor_token_id,
                action: action.to_string(),
                resource_type: resource_type.to_string(),
                resource_id: resource_id.to_string(),
                summary,
                ip_address,
                created_at: Utc::now(),
            })
            .await;
    }
}

// ============================================================================
// 2. TokenService — Scoped Personal Access Tokens (`stb_...`) for CI/API/MCP
// ============================================================================

#[derive(Clone)]
pub struct TokenService {
    tokens: Arc<dyn ApiTokenRepo>,
    audits: Arc<dyn AuditRepo>,
}

impl TokenService {
    pub fn new(tokens: Arc<dyn ApiTokenRepo>, audits: Arc<dyn AuditRepo>) -> Self {
        Self { tokens, audits }
    }

    pub async fn authenticate_bearer(&self, plaintext: &str) -> DomainResult<AuthActor> {
        let hash = sha256_hex(plaintext.as_bytes());
        let (token, user) = self
            .tokens
            .find_token_with_user_by_hash(&hash)
            .await?
            .ok_or_else(|| {
                DomainError::unauthorized("INVALID_API_TOKEN", "API token is invalid.")
            })?;

        if token.revoked_at.is_some() {
            return Err(DomainError::unauthorized(
                "TOKEN_REVOKED",
                "API token has been revoked.",
            ));
        }
        let now = Utc::now();
        if let Some(exp) = token.expires_at {
            if exp <= now {
                return Err(DomainError::unauthorized(
                    "TOKEN_EXPIRED",
                    "API token has expired.",
                ));
            }
        }
        if !user.is_active {
            return Err(DomainError::forbidden(
                "ACCOUNT_DISABLED",
                "Token owner account is disabled.",
            ));
        }
        let _ = self.tokens.touch_last_used(&token.id, now).await;

        Ok(AuthActor {
            user,
            session_id: None,
            token_id: Some(token.id),
            token_scopes: Some(token.scopes),
            token_app_ids: token.app_ids,
        })
    }

    pub async fn create_token(
        &self,
        actor: &AuthActor,
        name: &str,
        scopes: Vec<TokenScope>,
        app_ids: Option<Vec<String>>,
        expires_in_days: Option<i64>,
        ip_address: Option<String>,
    ) -> DomainResult<CreatedApiToken> {
        Policy::require_active_user(actor)?;
        let name = name.trim();
        if name.is_empty() || name.len() > 80 {
            return Err(DomainError::validation(
                "INVALID_TOKEN_NAME",
                "Token name must be 1 to 80 characters.",
            ));
        }
        if scopes.is_empty() {
            return Err(DomainError::validation_with_hint(
                "EMPTY_SCOPES",
                "At least one scope must be selected.",
                "Common scopes for CI upload: ['apps:read', 'releases:read', 'releases:write'].",
            ));
        }
        if scopes.contains(&TokenScope::Admin) && actor.user.role != GlobalRole::Admin {
            return Err(DomainError::forbidden(
                "ADMIN_SCOPE_DENIED",
                "Only administrators can issue tokens with the 'admin' scope.",
            ));
        }

        let now = Utc::now();
        let expires_at = match expires_in_days {
            Some(days) if days > 0 => Some(now + Duration::days(days)),
            Some(_) => {
                return Err(DomainError::validation(
                    "INVALID_EXPIRY",
                    "expires_in_days must be a positive integer.",
                ));
            }
            None => None,
        };

        let plaintext = generate_opaque_token("stb_");
        let prefix = plaintext.chars().take(12).collect();
        let token = ApiToken {
            id: new_id(),
            user_id: actor.user.id.clone(),
            name: name.to_string(),
            token_prefix: prefix,
            token_hash: sha256_hex(plaintext.as_bytes()),
            scopes,
            app_ids,
            expires_at,
            last_used_at: None,
            revoked_at: None,
            created_at: now,
        };
        self.tokens.insert_token(&token).await?;
        let _ = self
            .audits
            .insert_audit(&AuditLog {
                id: new_id(),
                actor_user_id: Some(actor.user.id.clone()),
                actor_token_id: actor.token_id.clone(),
                action: "token.created".to_string(),
                resource_type: "api_token".to_string(),
                resource_id: token.id.clone(),
                summary: format!("Created API token '{}'", token.name),
                ip_address,
                created_at: now,
            })
            .await;

        Ok(CreatedApiToken {
            token,
            plaintext_token: plaintext,
        })
    }

    pub async fn list_tokens(&self, actor: &AuthActor) -> DomainResult<Vec<ApiToken>> {
        Policy::require_active_user(actor)?;
        if actor.user.role == GlobalRole::Admin {
            self.tokens.list_all().await
        } else {
            self.tokens.list_by_user(&actor.user.id).await
        }
    }

    pub async fn revoke_token(&self, actor: &AuthActor, token_id: &str) -> DomainResult<()> {
        Policy::require_active_user(actor)?;
        let token = self
            .tokens
            .find_by_id(token_id)
            .await?
            .ok_or_else(|| DomainError::not_found("TOKEN_NOT_FOUND", "API token not found."))?;
        if actor.user.role != GlobalRole::Admin && token.user_id != actor.user.id {
            return Err(DomainError::forbidden(
                "FORBIDDEN",
                "You can only revoke your own API tokens.",
            ));
        }
        self.tokens.revoke_token(&token.id, Utc::now()).await
    }
}

// ============================================================================
// 3. AppService — Apps, Channels, App Members, Overview Metrics
// ============================================================================

#[derive(Clone)]
pub struct AppService {
    apps: Arc<dyn AppRepo>,
    channels: Arc<dyn ChannelRepo>,
    releases: Arc<dyn ReleaseRepo>,
    short_links: Arc<dyn ShortLinkRepo>,
    users: Arc<dyn UserRepo>,
    audits: Arc<dyn AuditRepo>,
    storage: Arc<dyn ObjectStorage>,
    hasher: Arc<dyn PasswordHasher>,
}

pub struct CreateAppInput {
    pub name: String,
    pub slug: Option<String>,
    pub description: Option<String>,
    pub visibility: Option<AppVisibility>,
    pub download_password: Option<String>,
}

pub struct UpdateAppInput {
    pub name: Option<String>,
    pub description: Option<String>,
    pub visibility: Option<AppVisibility>,
    pub download_password: Option<Option<String>>,
    pub default_channel_slug: Option<String>,
}

impl AppService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        apps: Arc<dyn AppRepo>,
        channels: Arc<dyn ChannelRepo>,
        releases: Arc<dyn ReleaseRepo>,
        short_links: Arc<dyn ShortLinkRepo>,
        users: Arc<dyn UserRepo>,
        audits: Arc<dyn AuditRepo>,
        storage: Arc<dyn ObjectStorage>,
        hasher: Arc<dyn PasswordHasher>,
    ) -> Self {
        Self {
            apps,
            channels,
            releases,
            short_links,
            users,
            audits,
            storage,
            hasher,
        }
    }

    pub async fn create_app(
        &self,
        actor: &AuthActor,
        input: CreateAppInput,
        ip_address: Option<String>,
    ) -> DomainResult<(App, Vec<Channel>, ShortLink)> {
        Policy::can_create_app(actor)?;
        let name = input.name.trim();
        if name.is_empty() || name.len() > 80 {
            return Err(DomainError::validation(
                "INVALID_APP_NAME",
                "App name must be 1 to 80 characters.",
            ));
        }
        let slug = match input
            .slug
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw) => normalize_and_validate_slug(raw, "slug")?,
            None => slugify(name),
        };
        if self.apps.find_by_slug(&slug).await?.is_some() {
            return Err(DomainError::conflict(
                "APP_SLUG_EXISTS",
                format!("An application with slug '{slug}' already exists."),
            ));
        }

        let visibility = input.visibility.unwrap_or(AppVisibility::PublicLink);
        let password_hash = match (visibility, input.download_password.as_deref()) {
            (AppVisibility::Password, Some(pw)) if !pw.is_empty() => Some(self.hasher.hash(pw)?),
            (AppVisibility::Password, _) => {
                return Err(DomainError::validation(
                    "DOWNLOAD_PASSWORD_REQUIRED",
                    "Download password is required when visibility is set to 'password'.",
                ));
            }
            _ => None,
        };

        let now = Utc::now();
        let app = App {
            id: new_id(),
            slug: slug.clone(),
            name: name.to_string(),
            description: input.description.unwrap_or_default().trim().to_string(),
            icon_key: None,
            visibility,
            download_password_hash: password_hash,
            default_channel_slug: "release".to_string(),
            android_package_name: None,
            ios_bundle_id: None,
            harmony_bundle_name: None,
            created_by: Some(actor.user.id.clone()),
            created_at: now,
            updated_at: now,
        };
        self.apps.insert_app(&app).await?;

        // Creator becomes App Owner.
        self.apps
            .upsert_member(&AppMember {
                app_id: app.id.clone(),
                user_id: actor.user.id.clone(),
                role: AppRole::Owner,
                created_at: now,
            })
            .await?;

        // Provision default channels: release (default) & beta.
        let ch_release = Channel {
            id: new_id(),
            app_id: app.id.clone(),
            slug: "release".to_string(),
            name: "Release".to_string(),
            description: "Production / stable internal builds".to_string(),
            is_default: true,
            created_at: now,
        };
        let ch_beta = Channel {
            id: new_id(),
            app_id: app.id.clone(),
            slug: "beta".to_string(),
            name: "Beta".to_string(),
            description: "QA and staging test builds".to_string(),
            is_default: false,
            created_at: now,
        };
        self.channels.insert_channel(&ch_release).await?;
        self.channels.insert_channel(&ch_beta).await?;

        // Provision an automatic primary short link matching the slug (or random fallback).
        let short_code = if self.short_links.find_by_code(&slug).await?.is_none()
            && normalize_and_validate_short_code(&slug).is_ok()
        {
            slug.clone()
        } else {
            self.allocate_unique_short_code().await?
        };
        let primary_link = ShortLink {
            id: new_id(),
            code: short_code,
            target_type: ShortLinkTargetType::App,
            app_id: app.id.clone(),
            channel_id: None,
            release_id: None,
            platform_filter: None,
            title: app.name.clone(),
            password_hash: None,
            has_password: false,
            expires_at: None,
            click_count: 0,
            is_active: true,
            created_by: Some(actor.user.id.clone()),
            created_at: now,
            updated_at: now,
        };
        self.short_links.insert_short_link(&primary_link).await?;

        let _ = self
            .audits
            .insert_audit(&AuditLog {
                id: new_id(),
                actor_user_id: Some(actor.user.id.clone()),
                actor_token_id: actor.token_id.clone(),
                action: "app.created".to_string(),
                resource_type: "app".to_string(),
                resource_id: app.id.clone(),
                summary: format!("Created app '{}' (/{})", app.name, app.slug),
                ip_address,
                created_at: now,
            })
            .await;

        Ok((app, vec![ch_release, ch_beta], primary_link))
    }

    pub async fn list_apps(&self, actor: &AuthActor) -> DomainResult<Vec<AppSummaryView>> {
        Policy::require_scope(actor, TokenScope::AppsRead)?;
        let raw_apps = if actor.user.role == GlobalRole::Admin {
            self.apps.list_all_apps().await?
        } else {
            self.apps.list_apps_for_user(&actor.user.id).await?
        };

        let mut summaries = Vec::with_capacity(raw_apps.len());
        for app in raw_apps {
            if !actor.allows_app_id(&app.id) {
                continue;
            }
            let channels = self.channels.list_by_app(&app.id).await?;
            let (releases_count, total_downloads) =
                self.releases.count_and_downloads_for_app(&app.id).await?;
            let latest_by_platform = self.releases.latest_by_app_platforms(&app.id, None).await?;
            let primary_short_code = self
                .short_links
                .find_primary_for_app(&app.id)
                .await?
                .map(|l| l.code);
            summaries.push(AppSummaryView {
                app,
                channels_count: channels.len() as i64,
                releases_count,
                total_downloads,
                latest_by_platform,
                primary_short_code,
            });
        }
        Ok(summaries)
    }

    pub async fn get_app_by_slug(&self, actor: &AuthActor, slug: &str) -> DomainResult<App> {
        let app = self.apps.find_by_slug(slug).await?.ok_or_else(|| {
            DomainError::not_found("APP_NOT_FOUND", format!("App '{slug}' not found."))
        })?;
        let member = self.apps.find_member(&app.id, &actor.user.id).await?;
        Policy::can_read_app(actor, &app, member.as_ref())?;
        Ok(app)
    }

    pub async fn get_app_by_id(&self, actor: &AuthActor, app_id: &str) -> DomainResult<App> {
        let app = self
            .apps
            .find_by_id(app_id)
            .await?
            .ok_or_else(|| DomainError::not_found("APP_NOT_FOUND", "App not found."))?;
        let member = self.apps.find_member(&app.id, &actor.user.id).await?;
        Policy::can_read_app(actor, &app, member.as_ref())?;
        Ok(app)
    }

    pub async fn get_app_public_by_slug(&self, slug: &str) -> DomainResult<App> {
        self.apps.find_by_slug(slug).await?.ok_or_else(|| {
            DomainError::not_found("APP_NOT_FOUND", format!("App '{slug}' not found."))
        })
    }

    pub async fn verify_app_download_password(
        &self,
        app: &App,
        password: &str,
    ) -> DomainResult<bool> {
        match app.download_password_hash.as_deref() {
            Some(hash) => self.hasher.verify(password, hash),
            None => Ok(true),
        }
    }

    pub async fn update_app(
        &self,
        actor: &AuthActor,
        slug: &str,
        input: UpdateAppInput,
    ) -> DomainResult<App> {
        let mut app = self.apps.find_by_slug(slug).await?.ok_or_else(|| {
            DomainError::not_found("APP_NOT_FOUND", format!("App '{slug}' not found."))
        })?;
        let member = self.apps.find_member(&app.id, &actor.user.id).await?;
        Policy::can_manage_app(actor, &app, member.as_ref())?;

        if let Some(name) = input.name {
            let trimmed = name.trim();
            if trimmed.is_empty() || trimmed.len() > 80 {
                return Err(DomainError::validation(
                    "INVALID_APP_NAME",
                    "App name must be 1 to 80 characters.",
                ));
            }
            app.name = trimmed.to_string();
        }
        if let Some(desc) = input.description {
            app.description = desc.trim().to_string();
        }
        if let Some(vis) = input.visibility {
            app.visibility = vis;
        }
        if let Some(pw_opt) = input.download_password {
            app.download_password_hash = match pw_opt {
                Some(pw) if !pw.is_empty() => Some(self.hasher.hash(&pw)?),
                _ => None,
            };
        }
        if app.visibility == AppVisibility::Password && app.download_password_hash.is_none() {
            return Err(DomainError::validation(
                "DOWNLOAD_PASSWORD_REQUIRED",
                "Download password must be set when visibility is 'password'.",
            ));
        }
        if let Some(ch_slug) = input.default_channel_slug {
            let ch = self
                .channels
                .find_by_slug(&app.id, &ch_slug)
                .await?
                .ok_or_else(|| {
                    DomainError::not_found(
                        "CHANNEL_NOT_FOUND",
                        format!("Channel '{ch_slug}' does not exist on this app."),
                    )
                })?;
            app.default_channel_slug = ch.slug;
        }
        app.updated_at = Utc::now();
        self.apps.update_app(&app).await?;
        Ok(app)
    }

    pub async fn delete_app(&self, actor: &AuthActor, slug: &str) -> DomainResult<()> {
        let app = self.apps.find_by_slug(slug).await?.ok_or_else(|| {
            DomainError::not_found("APP_NOT_FOUND", format!("App '{slug}' not found."))
        })?;
        let member = self.apps.find_member(&app.id, &actor.user.id).await?;
        Policy::can_manage_members(actor, &app, member.as_ref())?;

        // Best-effort cleanup of S3 artifacts belonging to this app.
        let releases = self
            .releases
            .list_releases(
                &app.id,
                &ReleaseFilter {
                    include_disabled: true,
                    limit: 10_000,
                    ..Default::default()
                },
            )
            .await?;
        for rel in &releases {
            let _ = self.storage.delete(&rel.storage_key).await;
            if let Some(ik) = &rel.icon_key {
                let _ = self.storage.delete(ik).await;
            }
        }
        if let Some(ik) = &app.icon_key {
            let _ = self.storage.delete(ik).await;
        }
        self.apps.delete_app(&app.id).await
    }

    // --- Channels ---

    pub async fn list_channels(
        &self,
        actor: &AuthActor,
        app_slug: &str,
    ) -> DomainResult<Vec<Channel>> {
        let app = self.get_app_by_slug(actor, app_slug).await?;
        self.channels.list_by_app(&app.id).await
    }

    pub async fn list_channels_public(&self, app_id: &str) -> DomainResult<Vec<Channel>> {
        self.channels.list_by_app(app_id).await
    }

    pub async fn create_channel(
        &self,
        actor: &AuthActor,
        app_slug: &str,
        slug: &str,
        name: &str,
        description: Option<&str>,
    ) -> DomainResult<Channel> {
        let app = self.apps.find_by_slug(app_slug).await?.ok_or_else(|| {
            DomainError::not_found("APP_NOT_FOUND", format!("App '{app_slug}' not found."))
        })?;
        let member = self.apps.find_member(&app.id, &actor.user.id).await?;
        Policy::can_manage_app(actor, &app, member.as_ref())?;

        let slug = normalize_and_validate_slug(slug, "channel slug")?;
        if self.channels.find_by_slug(&app.id, &slug).await?.is_some() {
            return Err(DomainError::conflict(
                "CHANNEL_EXISTS",
                format!("Channel '{slug}' already exists on app '{}'.", app.slug),
            ));
        }
        let name = name.trim();
        if name.is_empty() || name.len() > 64 {
            return Err(DomainError::validation(
                "INVALID_CHANNEL_NAME",
                "Channel name must be 1 to 64 characters.",
            ));
        }
        let channel = Channel {
            id: new_id(),
            app_id: app.id.clone(),
            slug,
            name: name.to_string(),
            description: description.unwrap_or_default().trim().to_string(),
            is_default: false,
            created_at: Utc::now(),
        };
        self.channels.insert_channel(&channel).await?;
        Ok(channel)
    }

    // --- Members ---

    pub async fn list_members(
        &self,
        actor: &AuthActor,
        app_slug: &str,
    ) -> DomainResult<Vec<AppMemberDetail>> {
        let app = self.get_app_by_slug(actor, app_slug).await?;
        self.apps.list_members(&app.id).await
    }

    pub async fn upsert_member(
        &self,
        actor: &AuthActor,
        app_slug: &str,
        username: &str,
        role: AppRole,
    ) -> DomainResult<AppMemberDetail> {
        let app = self.apps.find_by_slug(app_slug).await?.ok_or_else(|| {
            DomainError::not_found("APP_NOT_FOUND", format!("App '{app_slug}' not found."))
        })?;
        let my_member = self.apps.find_member(&app.id, &actor.user.id).await?;
        Policy::can_manage_members(actor, &app, my_member.as_ref())?;

        let user = self
            .users
            .find_by_username(&username.trim().to_ascii_lowercase())
            .await?
            .ok_or_else(|| {
                DomainError::not_found("USER_NOT_FOUND", format!("User '{username}' not found."))
            })?;
        let now = Utc::now();
        self.apps
            .upsert_member(&AppMember {
                app_id: app.id.clone(),
                user_id: user.id.clone(),
                role,
                created_at: now,
            })
            .await?;

        Ok(AppMemberDetail {
            app_id: app.id,
            user_id: user.id,
            username: user.username,
            display_name: user.display_name,
            email: user.email,
            global_role: user.role,
            role,
            created_at: now,
        })
    }

    pub async fn remove_member(
        &self,
        actor: &AuthActor,
        app_slug: &str,
        target_user_id: &str,
    ) -> DomainResult<()> {
        let app = self.apps.find_by_slug(app_slug).await?.ok_or_else(|| {
            DomainError::not_found("APP_NOT_FOUND", format!("App '{app_slug}' not found."))
        })?;
        let my_member = self.apps.find_member(&app.id, &actor.user.id).await?;
        Policy::can_manage_members(actor, &app, my_member.as_ref())?;
        self.apps.remove_member(&app.id, target_user_id).await
    }

    pub async fn platform_overview(&self, actor: &AuthActor) -> DomainResult<PlatformOverview> {
        Policy::require_scope(actor, TokenScope::AppsRead)?;
        let (total_apps, total_releases, total_downloads, total_short_links) =
            self.releases.platform_totals().await?;
        let total_users = self.users.count_users().await?;
        let recent_releases = self.releases.list_recent_releases(12).await?;
        Ok(PlatformOverview {
            total_apps,
            total_releases,
            total_downloads,
            total_short_links,
            total_users,
            storage_backend: self.storage.backend_name().to_string(),
            recent_releases,
        })
    }

    async fn allocate_unique_short_code(&self) -> DomainResult<String> {
        for _ in 0..16 {
            let candidate = generate_short_code(6);
            if self.short_links.find_by_code(&candidate).await?.is_none() {
                return Ok(candidate);
            }
        }
        Err(DomainError::internal(
            "Failed to allocate unique short link code.",
        ))
    }
}

// ============================================================================
// 4. ReleaseService — Parse, store in S3, record immutable history, update/delete
// ============================================================================

#[derive(Clone)]
pub struct ReleaseService {
    apps: Arc<dyn AppRepo>,
    channels: Arc<dyn ChannelRepo>,
    releases: Arc<dyn ReleaseRepo>,
    audits: Arc<dyn AuditRepo>,
    storage: Arc<dyn ObjectStorage>,
    parser: Arc<dyn PackageParser>,
}

pub struct UploadReleaseInput<'a> {
    pub app_slug: &'a str,
    pub channel_slug: Option<&'a str>,
    pub platform_override: Option<Platform>,
    pub changelog: String,
    pub file_path: &'a Path,
    pub original_file_name: &'a str,
    pub file_size: i64,
    pub sha256: String,
    pub ip_address: Option<String>,
}

impl ReleaseService {
    pub fn new(
        apps: Arc<dyn AppRepo>,
        channels: Arc<dyn ChannelRepo>,
        releases: Arc<dyn ReleaseRepo>,
        audits: Arc<dyn AuditRepo>,
        storage: Arc<dyn ObjectStorage>,
        parser: Arc<dyn PackageParser>,
    ) -> Self {
        Self {
            apps,
            channels,
            releases,
            audits,
            storage,
            parser,
        }
    }

    pub async fn upload_from_file(
        &self,
        actor: &AuthActor,
        input: UploadReleaseInput<'_>,
    ) -> DomainResult<Release> {
        let mut app = self
            .apps
            .find_by_slug(input.app_slug)
            .await?
            .ok_or_else(|| {
                DomainError::not_found(
                    "APP_NOT_FOUND",
                    format!("App '{}' not found.", input.app_slug),
                )
            })?;
        let member = self.apps.find_member(&app.id, &actor.user.id).await?;
        Policy::can_write_releases(actor, &app, member.as_ref())?;

        let channel_slug = input
            .channel_slug
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&app.default_channel_slug);
        let channel = self
            .channels
            .find_by_slug(&app.id, channel_slug)
            .await?
            .ok_or_else(|| {
                DomainError::not_found(
                    "CHANNEL_NOT_FOUND",
                    format!("Channel '{channel_slug}' not found on app '{}'.", app.slug),
                )
            })?;

        // Parse package binary metadata from disk (random access zip, minimal RAM).
        let parsed = self
            .parser
            .parse_file(input.file_path, input.original_file_name)?;
        if let Some(expected) = input.platform_override {
            if parsed.platform != expected {
                return Err(DomainError::validation(
                    "PLATFORM_MISMATCH",
                    format!(
                        "Uploaded package detected as '{}', but platform '{}' was requested.",
                        parsed.platform, expected
                    ),
                ));
            }
        }

        let release_id = new_id();
        let safe_file_name = sanitize_file_name(input.original_file_name, parsed.platform);
        let storage_key = format!(
            "apps/{}/{}/{}/{}",
            app.id,
            parsed.platform.as_str(),
            release_id,
            safe_file_name
        );

        // Stream file from temp path to S3 / Local storage.
        self.storage
            .put_file(
                &storage_key,
                input.file_path,
                parsed.platform.content_type(),
            )
            .await?;

        // Store extracted icon when present.
        let mut icon_key = None;
        if let Some(icon_bytes) = parsed.icon_bytes {
            let ct = parsed.icon_content_type.as_deref().unwrap_or("image/png");
            let ext = if ct.contains("webp") { "webp" } else { "png" };
            let key = format!("apps/{}/icons/{}.{}", app.id, release_id, ext);
            if self
                .storage
                .put_bytes(&key, Bytes::from(icon_bytes), ct)
                .await
                .is_ok()
            {
                icon_key = Some(key);
            }
        }

        let release_number = self
            .releases
            .next_release_number(&app.id, &channel.id, parsed.platform)
            .await?;
        let now = Utc::now();
        let release = Release {
            id: release_id,
            app_id: app.id.clone(),
            channel_id: channel.id.clone(),
            platform: parsed.platform,
            release_number,
            version_name: parsed.version_name,
            version_code: parsed.version_code,
            bundle_id: parsed.bundle_id.clone(),
            min_os_version: parsed.min_os_version,
            file_name: safe_file_name,
            file_size: input.file_size,
            sha256: input.sha256,
            storage_key,
            icon_key: icon_key.clone(),
            changelog: input.changelog.trim().to_string(),
            metadata: parsed.metadata,
            download_count: 0,
            is_enabled: true,
            uploaded_by: Some(actor.user.id.clone()),
            created_at: now,
            updated_at: now,
        };
        self.releases.insert_release(&release).await?;

        // Backfill app bundle IDs and icon automatically on first upload for each platform.
        let mut app_changed = false;
        match parsed.platform {
            Platform::Android if app.android_package_name.is_none() => {
                app.android_package_name = Some(parsed.bundle_id);
                app_changed = true;
            }
            Platform::Ios if app.ios_bundle_id.is_none() => {
                app.ios_bundle_id = Some(parsed.bundle_id);
                app_changed = true;
            }
            Platform::Harmony if app.harmony_bundle_name.is_none() => {
                app.harmony_bundle_name = Some(parsed.bundle_id);
                app_changed = true;
            }
            _ => {}
        }
        if app.icon_key.is_none() && icon_key.is_some() {
            app.icon_key = icon_key;
            app_changed = true;
        }
        if app_changed {
            app.updated_at = now;
            let _ = self.apps.update_app(&app).await;
        }

        let _ = self
            .audits
            .insert_audit(&AuditLog {
                id: new_id(),
                actor_user_id: Some(actor.user.id.clone()),
                actor_token_id: actor.token_id.clone(),
                action: "release.uploaded".to_string(),
                resource_type: "release".to_string(),
                resource_id: release.id.clone(),
                summary: format!(
                    "Uploaded {} {} ({}) #{} to {}/{}",
                    release.platform.display_name(),
                    release.version_name,
                    release.version_code,
                    release.release_number,
                    app.slug,
                    channel.slug
                ),
                ip_address: input.ip_address,
                created_at: now,
            })
            .await;

        Ok(release)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn list_releases(
        &self,
        actor: &AuthActor,
        app_slug: &str,
        channel_slug: Option<&str>,
        platform: Option<Platform>,
        include_disabled: bool,
        limit: i64,
        offset: i64,
    ) -> DomainResult<Vec<Release>> {
        let app = self.apps.find_by_slug(app_slug).await?.ok_or_else(|| {
            DomainError::not_found("APP_NOT_FOUND", format!("App '{app_slug}' not found."))
        })?;
        let member = self.apps.find_member(&app.id, &actor.user.id).await?;
        Policy::can_read_releases(actor, &app, member.as_ref())?;

        let channel_id = if let Some(cs) = channel_slug.filter(|s| !s.is_empty()) {
            let ch = self
                .channels
                .find_by_slug(&app.id, cs)
                .await?
                .ok_or_else(|| {
                    DomainError::not_found(
                        "CHANNEL_NOT_FOUND",
                        format!("Channel '{cs}' not found."),
                    )
                })?;
            Some(ch.id)
        } else {
            None
        };

        self.releases
            .list_releases(
                &app.id,
                &ReleaseFilter {
                    channel_id,
                    platform,
                    include_disabled,
                    limit: limit.clamp(1, 200),
                    offset: offset.max(0),
                },
            )
            .await
    }

    pub async fn list_releases_public(
        &self,
        app_id: &str,
        channel_id: Option<String>,
        platform: Option<Platform>,
        limit: i64,
    ) -> DomainResult<Vec<Release>> {
        self.releases
            .list_releases(
                app_id,
                &ReleaseFilter {
                    channel_id,
                    platform,
                    include_disabled: false,
                    limit: limit.clamp(1, 100),
                    offset: 0,
                },
            )
            .await
    }

    pub async fn get_release(&self, actor: &AuthActor, release_id: &str) -> DomainResult<Release> {
        let rel = self
            .releases
            .find_by_id(release_id)
            .await?
            .ok_or_else(|| DomainError::not_found("RELEASE_NOT_FOUND", "Release not found."))?;
        let app = self
            .apps
            .find_by_id(&rel.app_id)
            .await?
            .ok_or_else(|| DomainError::not_found("APP_NOT_FOUND", "App not found."))?;
        let member = self.apps.find_member(&app.id, &actor.user.id).await?;
        Policy::can_read_releases(actor, &app, member.as_ref())?;
        Ok(rel)
    }

    pub async fn get_release_public(&self, release_id: &str) -> DomainResult<(Release, App)> {
        let rel = self
            .releases
            .find_by_id(release_id)
            .await?
            .ok_or_else(|| DomainError::not_found("RELEASE_NOT_FOUND", "Release not found."))?;
        let app = self
            .apps
            .find_by_id(&rel.app_id)
            .await?
            .ok_or_else(|| DomainError::not_found("APP_NOT_FOUND", "App not found."))?;
        Ok((rel, app))
    }

    pub async fn update_release(
        &self,
        actor: &AuthActor,
        release_id: &str,
        changelog: Option<String>,
        is_enabled: Option<bool>,
    ) -> DomainResult<Release> {
        let mut rel = self
            .releases
            .find_by_id(release_id)
            .await?
            .ok_or_else(|| DomainError::not_found("RELEASE_NOT_FOUND", "Release not found."))?;
        let app = self
            .apps
            .find_by_id(&rel.app_id)
            .await?
            .ok_or_else(|| DomainError::not_found("APP_NOT_FOUND", "App not found."))?;
        let member = self.apps.find_member(&app.id, &actor.user.id).await?;
        Policy::can_write_releases(actor, &app, member.as_ref())?;

        if let Some(c) = changelog {
            rel.changelog = c.trim().to_string();
        }
        if let Some(enabled) = is_enabled {
            rel.is_enabled = enabled;
        }
        rel.updated_at = Utc::now();
        self.releases
            .update_release(&rel.id, &rel.changelog, rel.is_enabled, rel.updated_at)
            .await?;
        Ok(rel)
    }

    pub async fn delete_release(&self, actor: &AuthActor, release_id: &str) -> DomainResult<()> {
        let rel = self
            .releases
            .find_by_id(release_id)
            .await?
            .ok_or_else(|| DomainError::not_found("RELEASE_NOT_FOUND", "Release not found."))?;
        let app = self
            .apps
            .find_by_id(&rel.app_id)
            .await?
            .ok_or_else(|| DomainError::not_found("APP_NOT_FOUND", "App not found."))?;
        let member = self.apps.find_member(&app.id, &actor.user.id).await?;
        Policy::can_write_releases(actor, &app, member.as_ref())?;

        let _ = self.storage.delete(&rel.storage_key).await;
        if let Some(ik) = &rel.icon_key {
            let _ = self.storage.delete(ik).await;
        }
        self.releases.delete_release(&rel.id).await
    }

    pub async fn record_download(&self, release_id: &str) -> DomainResult<()> {
        self.releases.increment_downloads(release_id).await
    }
}

// ============================================================================
// 5. ShortLinkService — Custom & Auto Short URLs (`/s/{code}`)
// ============================================================================

#[derive(Clone)]
pub struct ShortLinkService {
    apps: Arc<dyn AppRepo>,
    channels: Arc<dyn ChannelRepo>,
    releases: Arc<dyn ReleaseRepo>,
    short_links: Arc<dyn ShortLinkRepo>,
    hasher: Arc<dyn PasswordHasher>,
}

pub struct CreateShortLinkInput {
    pub app_slug: String,
    pub code: Option<String>,
    pub target_type: ShortLinkTargetType,
    pub channel_slug: Option<String>,
    pub release_id: Option<String>,
    pub platform_filter: Option<Platform>,
    pub title: Option<String>,
    pub password: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
}

impl ShortLinkService {
    pub fn new(
        apps: Arc<dyn AppRepo>,
        channels: Arc<dyn ChannelRepo>,
        releases: Arc<dyn ReleaseRepo>,
        short_links: Arc<dyn ShortLinkRepo>,
        hasher: Arc<dyn PasswordHasher>,
    ) -> Self {
        Self {
            apps,
            channels,
            releases,
            short_links,
            hasher,
        }
    }

    pub async fn create_short_link(
        &self,
        actor: &AuthActor,
        input: CreateShortLinkInput,
    ) -> DomainResult<ShortLink> {
        let app = self
            .apps
            .find_by_slug(&input.app_slug)
            .await?
            .ok_or_else(|| {
                DomainError::not_found(
                    "APP_NOT_FOUND",
                    format!("App '{}' not found.", input.app_slug),
                )
            })?;
        let member = self.apps.find_member(&app.id, &actor.user.id).await?;
        Policy::can_write_short_links(actor, &app, member.as_ref())?;

        let code = match input
            .code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(c) => {
                let normalized = normalize_and_validate_short_code(c)?;
                if self.short_links.find_by_code(&normalized).await?.is_some() {
                    return Err(DomainError::conflict(
                        "SHORT_CODE_EXISTS",
                        format!("Short code '{normalized}' is already taken."),
                    ));
                }
                normalized
            }
            None => {
                let mut found = None;
                for _ in 0..16 {
                    let cand = generate_short_code(6);
                    if self.short_links.find_by_code(&cand).await?.is_none() {
                        found = Some(cand);
                        break;
                    }
                }
                found
                    .ok_or_else(|| DomainError::internal("Unable to allocate unique short code."))?
            }
        };

        let mut channel_id = None;
        let mut release_id = None;
        match input.target_type {
            ShortLinkTargetType::App => {
                if let Some(cs) = input.channel_slug.as_deref().filter(|s| !s.is_empty()) {
                    let ch = self
                        .channels
                        .find_by_slug(&app.id, cs)
                        .await?
                        .ok_or_else(|| {
                            DomainError::not_found(
                                "CHANNEL_NOT_FOUND",
                                format!("Channel '{cs}' not found."),
                            )
                        })?;
                    channel_id = Some(ch.id);
                }
            }
            ShortLinkTargetType::Channel => {
                let cs = input
                    .channel_slug
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&app.default_channel_slug);
                let ch = self
                    .channels
                    .find_by_slug(&app.id, cs)
                    .await?
                    .ok_or_else(|| {
                        DomainError::not_found(
                            "CHANNEL_NOT_FOUND",
                            format!("Channel '{cs}' not found."),
                        )
                    })?;
                channel_id = Some(ch.id);
            }
            ShortLinkTargetType::Release => {
                let rid = input.release_id.as_deref().ok_or_else(|| {
                    DomainError::validation(
                        "RELEASE_ID_REQUIRED",
                        "release_id is required when target_type is 'release'.",
                    )
                })?;
                let rel = self.releases.find_by_id(rid).await?.ok_or_else(|| {
                    DomainError::not_found("RELEASE_NOT_FOUND", "Release not found.")
                })?;
                if rel.app_id != app.id {
                    return Err(DomainError::validation(
                        "RELEASE_APP_MISMATCH",
                        "The selected release does not belong to this app.",
                    ));
                }
                channel_id = Some(rel.channel_id);
                release_id = Some(rel.id);
            }
        }

        let password_hash = match input.password.as_deref().filter(|s| !s.is_empty()) {
            Some(pw) => Some(self.hasher.hash(pw)?),
            None => None,
        };
        let has_password = password_hash.is_some();
        let now = Utc::now();
        let link = ShortLink {
            id: new_id(),
            code,
            target_type: input.target_type,
            app_id: app.id,
            channel_id,
            release_id,
            platform_filter: input.platform_filter,
            title: input
                .title
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or(app.name),
            password_hash,
            has_password,
            expires_at: input.expires_at,
            click_count: 0,
            is_active: true,
            created_by: Some(actor.user.id.clone()),
            created_at: now,
            updated_at: now,
        };
        self.short_links.insert_short_link(&link).await?;
        Ok(link)
    }

    pub async fn list_short_links(
        &self,
        actor: &AuthActor,
        app_slug: Option<&str>,
    ) -> DomainResult<Vec<ShortLink>> {
        Policy::require_scope(actor, TokenScope::AppsRead)?;
        if let Some(slug) = app_slug.filter(|s| !s.is_empty()) {
            let app = self.apps.find_by_slug(slug).await?.ok_or_else(|| {
                DomainError::not_found("APP_NOT_FOUND", format!("App '{slug}' not found."))
            })?;
            let member = self.apps.find_member(&app.id, &actor.user.id).await?;
            Policy::can_read_app(actor, &app, member.as_ref())?;
            self.short_links.list_by_app(&app.id).await
        } else if actor.user.role == GlobalRole::Admin {
            self.short_links.list_all().await
        } else {
            let apps = self.apps.list_apps_for_user(&actor.user.id).await?;
            let mut all = Vec::new();
            for app in apps {
                if actor.allows_app_id(&app.id) {
                    all.extend(self.short_links.list_by_app(&app.id).await?);
                }
            }
            Ok(all)
        }
    }

    pub async fn resolve_public_code(&self, code: &str) -> DomainResult<(ShortLink, App)> {
        let normalized = code.trim().to_ascii_lowercase();
        let link = self
            .short_links
            .find_by_code(&normalized)
            .await?
            .ok_or_else(|| {
                DomainError::not_found(
                    "SHORT_LINK_NOT_FOUND",
                    format!("Short link '/s/{code}' not found."),
                )
            })?;
        if !link.is_active {
            return Err(DomainError::not_found(
                "SHORT_LINK_INACTIVE",
                "This short link has been disabled.",
            ));
        }
        if let Some(exp) = link.expires_at {
            if exp <= Utc::now() {
                return Err(DomainError::not_found(
                    "SHORT_LINK_EXPIRED",
                    "This short link has expired.",
                ));
            }
        }
        let app = self
            .apps
            .find_by_id(&link.app_id)
            .await?
            .ok_or_else(|| DomainError::not_found("APP_NOT_FOUND", "Target app not found."))?;
        Ok((link, app))
    }

    pub async fn verify_short_link_password(
        &self,
        link: &ShortLink,
        password: &str,
    ) -> DomainResult<bool> {
        match link.password_hash.as_deref() {
            Some(hash) => self.hasher.verify(password, hash),
            None => Ok(true),
        }
    }

    pub async fn record_click(&self, link_id: &str) -> DomainResult<()> {
        self.short_links.increment_clicks(link_id).await
    }

    pub async fn toggle_active(
        &self,
        actor: &AuthActor,
        link_id: &str,
        is_active: bool,
    ) -> DomainResult<ShortLink> {
        let mut link = self.short_links.find_by_id(link_id).await?.ok_or_else(|| {
            DomainError::not_found("SHORT_LINK_NOT_FOUND", "Short link not found.")
        })?;
        let app = self
            .apps
            .find_by_id(&link.app_id)
            .await?
            .ok_or_else(|| DomainError::not_found("APP_NOT_FOUND", "Target app not found."))?;
        let member = self.apps.find_member(&app.id, &actor.user.id).await?;
        Policy::can_write_short_links(actor, &app, member.as_ref())?;
        link.is_active = is_active;
        link.updated_at = Utc::now();
        self.short_links.update_short_link(&link).await?;
        Ok(link)
    }

    pub async fn delete_short_link(&self, actor: &AuthActor, link_id: &str) -> DomainResult<()> {
        let link = self.short_links.find_by_id(link_id).await?.ok_or_else(|| {
            DomainError::not_found("SHORT_LINK_NOT_FOUND", "Short link not found.")
        })?;
        let app = self
            .apps
            .find_by_id(&link.app_id)
            .await?
            .ok_or_else(|| DomainError::not_found("APP_NOT_FOUND", "Target app not found."))?;
        let member = self.apps.find_member(&app.id, &actor.user.id).await?;
        Policy::can_write_short_links(actor, &app, member.as_ref())?;
        self.short_links.delete_short_link(&link.id).await
    }
}

fn sanitize_file_name(raw: &str, platform: Platform) -> String {
    let base = Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("package");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        format!("release.{}", platform.file_extension())
    } else {
        cleaned
    }
}
