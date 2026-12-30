//! `policy`: Centralized RBAC and API Token scope authorization engine (Pundit-style).
//!
//! Single responsibility: evaluate every permission check deterministically in one place (SRP + DRY).
//! Depends ONLY on `AuthActor`, `App`, `AppMember`, and `TokenScope`.
//! Excludes: database access and HTTP handling.

use crate::error::{DomainError, DomainResult};
use crate::models::{App, AppMember, AppRole, AuthActor, GlobalRole, TokenScope};

pub struct Policy;

impl Policy {
    pub fn require_active_user(actor: &AuthActor) -> DomainResult<()> {
        if !actor.user.is_active {
            return Err(DomainError::forbidden(
                "ACCOUNT_DISABLED",
                "This user account has been disabled.",
            ));
        }
        Ok(())
    }

    pub fn require_scope(actor: &AuthActor, scope: TokenScope) -> DomainResult<()> {
        Self::require_active_user(actor)?;
        if !actor.has_scope(scope) {
            return Err(DomainError::forbidden_with_hint(
                "INSUFFICIENT_SCOPE",
                format!("API token lacks required scope '{}'.", scope.as_str()),
                format!(
                    "Create or use an API token granted the '{}' or 'admin' scope.",
                    scope.as_str()
                ),
            ));
        }
        Ok(())
    }

    pub fn require_admin(actor: &AuthActor) -> DomainResult<()> {
        Self::require_active_user(actor)?;
        Self::require_scope(actor, TokenScope::Admin)?;
        if actor.user.role != GlobalRole::Admin {
            return Err(DomainError::forbidden(
                "ADMIN_REQUIRED",
                "Administrator privileges are required for this action.",
            ));
        }
        Ok(())
    }

    pub fn can_create_app(actor: &AuthActor) -> DomainResult<()> {
        Self::require_scope(actor, TokenScope::AppsWrite)?;
        match actor.user.role {
            GlobalRole::Admin | GlobalRole::Maintainer => Ok(()),
            GlobalRole::Viewer => Err(DomainError::forbidden(
                "FORBIDDEN",
                "Viewer accounts cannot create applications.",
            )),
        }
    }

    pub fn can_read_app(
        actor: &AuthActor,
        app: &App,
        membership: Option<&AppMember>,
    ) -> DomainResult<()> {
        Self::require_scope(actor, TokenScope::AppsRead)?;
        if !actor.allows_app_id(&app.id) {
            return Err(DomainError::forbidden(
                "TOKEN_APP_RESTRICTED",
                "This API token is not authorized for this application.",
            ));
        }
        if actor.user.role == GlobalRole::Admin {
            return Ok(());
        }
        if app.created_by.as_deref() == Some(actor.user.id.as_str()) {
            return Ok(());
        }
        if membership.is_some() {
            return Ok(());
        }
        Err(DomainError::forbidden(
            "APP_ACCESS_DENIED",
            "You do not have access to this application.",
        ))
    }

    pub fn can_manage_app(
        actor: &AuthActor,
        app: &App,
        membership: Option<&AppMember>,
    ) -> DomainResult<()> {
        Self::require_scope(actor, TokenScope::AppsWrite)?;
        Self::check_app_write_role(actor, app, membership)
    }

    pub fn can_manage_members(
        actor: &AuthActor,
        app: &App,
        membership: Option<&AppMember>,
    ) -> DomainResult<()> {
        Self::require_scope(actor, TokenScope::AppsWrite)?;
        if !actor.allows_app_id(&app.id) {
            return Err(DomainError::forbidden(
                "TOKEN_APP_RESTRICTED",
                "This API token is not authorized for this application.",
            ));
        }
        if actor.user.role == GlobalRole::Admin {
            return Ok(());
        }
        if matches!(membership.map(|m| m.role), Some(AppRole::Owner)) {
            return Ok(());
        }
        Err(DomainError::forbidden(
            "APP_OWNER_REQUIRED",
            "Only administrators or application owners can manage members.",
        ))
    }

    pub fn can_read_releases(
        actor: &AuthActor,
        app: &App,
        membership: Option<&AppMember>,
    ) -> DomainResult<()> {
        Self::require_scope(actor, TokenScope::ReleasesRead)?;
        if !actor.allows_app_id(&app.id) {
            return Err(DomainError::forbidden(
                "TOKEN_APP_RESTRICTED",
                "This API token is not authorized for this application.",
            ));
        }
        if actor.user.role == GlobalRole::Admin
            || app.created_by.as_deref() == Some(actor.user.id.as_str())
            || membership.is_some()
        {
            return Ok(());
        }
        Err(DomainError::forbidden(
            "APP_ACCESS_DENIED",
            "You do not have access to releases for this application.",
        ))
    }

    pub fn can_write_releases(
        actor: &AuthActor,
        app: &App,
        membership: Option<&AppMember>,
    ) -> DomainResult<()> {
        Self::require_scope(actor, TokenScope::ReleasesWrite)?;
        Self::check_app_write_role(actor, app, membership)
    }

    pub fn can_write_short_links(
        actor: &AuthActor,
        app: &App,
        membership: Option<&AppMember>,
    ) -> DomainResult<()> {
        Self::require_scope(actor, TokenScope::ShortLinksWrite)?;
        Self::check_app_write_role(actor, app, membership)
    }

    pub fn can_use_mcp(actor: &AuthActor) -> DomainResult<()> {
        Self::require_scope(actor, TokenScope::Mcp)
    }

    fn check_app_write_role(
        actor: &AuthActor,
        app: &App,
        membership: Option<&AppMember>,
    ) -> DomainResult<()> {
        if !actor.allows_app_id(&app.id) {
            return Err(DomainError::forbidden(
                "TOKEN_APP_RESTRICTED",
                "This API token is not authorized for this application.",
            ));
        }
        if actor.user.role == GlobalRole::Admin {
            return Ok(());
        }
        if let Some(m) = membership {
            if matches!(m.role, AppRole::Owner | AppRole::Maintainer) {
                return Ok(());
            }
            return Err(DomainError::forbidden(
                "INSUFFICIENT_APP_ROLE",
                "Viewer membership does not permit modifying this application.",
            ));
        }
        if actor.user.role == GlobalRole::Maintainer
            && app.created_by.as_deref() == Some(actor.user.id.as_str())
        {
            return Ok(());
        }
        Err(DomainError::forbidden(
            "APP_WRITE_DENIED",
            "You do not have write permission for this application.",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AppVisibility, User};
    use chrono::Utc;

    fn make_user(id: &str, role: GlobalRole) -> User {
        User {
            id: id.to_string(),
            username: id.to_string(),
            email: None,
            display_name: id.to_string(),
            password_hash: "hash".to_string(),
            role,
            is_active: true,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            last_login_at: None,
        }
    }

    fn make_app(id: &str, created_by: &str) -> App {
        App {
            id: id.to_string(),
            slug: "demo".to_string(),
            name: "Demo".to_string(),
            description: String::new(),
            icon_key: None,
            visibility: AppVisibility::PublicLink,
            download_password_hash: None,
            default_channel_slug: "release".to_string(),
            android_package_name: None,
            ios_bundle_id: None,
            harmony_bundle_name: None,
            created_by: Some(created_by.to_string()),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn viewer_cannot_write_even_as_member_viewer() {
        let user = make_user("u1", GlobalRole::Viewer);
        let app = make_app("a1", "u0");
        let member = AppMember {
            app_id: "a1".to_string(),
            user_id: "u1".to_string(),
            role: AppRole::Viewer,
            created_at: Utc::now(),
        };
        let actor = AuthActor {
            user,
            session_id: Some("s1".to_string()),
            token_id: None,
            token_scopes: None,
            token_app_ids: None,
        };
        assert!(Policy::can_read_app(&actor, &app, Some(&member)).is_ok());
        assert!(Policy::can_write_releases(&actor, &app, Some(&member)).is_err());
    }

    #[test]
    fn scoped_token_enforces_scope_and_app_restriction() {
        let admin = make_user("admin", GlobalRole::Admin);
        let app = make_app("app-1", "admin");
        let actor = AuthActor {
            user: admin,
            session_id: None,
            token_id: Some("tok-1".to_string()),
            token_scopes: Some(vec![TokenScope::ReleasesWrite]),
            token_app_ids: Some(vec!["app-2".to_string()]),
        };
        assert!(Policy::can_write_releases(&actor, &app, None).is_err());
        assert!(Policy::can_manage_app(&actor, &app, None).is_err());
    }
}
