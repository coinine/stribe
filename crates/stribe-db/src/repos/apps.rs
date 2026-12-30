//! `apps`: SQLite persistence adapter for the `AppRepo` port including app memberships (SRP).

use async_trait::async_trait;
use sqlx::SqlitePool;
use sqlx::sqlite::SqliteRow;

use stribe_core::{
    App, AppMember, AppMemberDetail, AppRepo, AppRole, AppVisibility, DomainResult, GlobalRole,
};

use crate::codec::{col, decode_dt, decode_enum, encode_dt, map_sqlx_err};

/// SQLite implementation of `AppRepo`.
#[derive(Debug, Clone)]
pub struct SqliteAppRepo {
    pool: SqlitePool,
}

impl SqliteAppRepo {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

const APP_SELECT_COLS: &str = "id, slug, name, description, icon_key, visibility, download_password_hash, default_channel_slug, android_package_name, ios_bundle_id, harmony_bundle_name, created_by, created_at, updated_at";

fn decode_app(row: &SqliteRow) -> DomainResult<App> {
    let vis_str: String = col(row, "visibility")?;
    let created_at: String = col(row, "created_at")?;
    let updated_at: String = col(row, "updated_at")?;

    Ok(App {
        id: col(row, "id")?,
        slug: col(row, "slug")?,
        name: col(row, "name")?,
        description: col(row, "description")?,
        icon_key: col(row, "icon_key")?,
        visibility: decode_enum::<AppVisibility>(&vis_str, "apps.visibility")?,
        download_password_hash: col(row, "download_password_hash")?,
        default_channel_slug: col(row, "default_channel_slug")?,
        android_package_name: col(row, "android_package_name")?,
        ios_bundle_id: col(row, "ios_bundle_id")?,
        harmony_bundle_name: col(row, "harmony_bundle_name")?,
        created_by: col(row, "created_by")?,
        created_at: decode_dt(&created_at, "apps.created_at")?,
        updated_at: decode_dt(&updated_at, "apps.updated_at")?,
    })
}

fn decode_member(row: &SqliteRow) -> DomainResult<AppMember> {
    let role_str: String = col(row, "role")?;
    let created_at: String = col(row, "created_at")?;
    Ok(AppMember {
        app_id: col(row, "app_id")?,
        user_id: col(row, "user_id")?,
        role: decode_enum::<AppRole>(&role_str, "app_members.role")?,
        created_at: decode_dt(&created_at, "app_members.created_at")?,
    })
}

fn decode_member_detail(row: &SqliteRow) -> DomainResult<AppMemberDetail> {
    let global_role_str: String = col(row, "global_role")?;
    let role_str: String = col(row, "role")?;
    let created_at: String = col(row, "created_at")?;
    Ok(AppMemberDetail {
        app_id: col(row, "app_id")?,
        user_id: col(row, "user_id")?,
        username: col(row, "username")?,
        display_name: col(row, "display_name")?,
        email: col(row, "email")?,
        global_role: decode_enum::<GlobalRole>(&global_role_str, "users.role")?,
        role: decode_enum::<AppRole>(&role_str, "app_members.role")?,
        created_at: decode_dt(&created_at, "app_members.created_at")?,
    })
}

#[async_trait]
impl AppRepo for SqliteAppRepo {
    async fn insert_app(&self, app: &App) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO apps (
                id, slug, name, description, icon_key, visibility, download_password_hash,
                default_channel_slug, android_package_name, ios_bundle_id, harmony_bundle_name,
                created_by, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        )
        .bind(&app.id)
        .bind(&app.slug)
        .bind(&app.name)
        .bind(&app.description)
        .bind(&app.icon_key)
        .bind(app.visibility.as_str())
        .bind(&app.download_password_hash)
        .bind(&app.default_channel_slug)
        .bind(&app.android_package_name)
        .bind(&app.ios_bundle_id)
        .bind(&app.harmony_bundle_name)
        .bind(&app.created_by)
        .bind(encode_dt(app.created_at))
        .bind(encode_dt(app.updated_at))
        .execute(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("apps.insert_app", e))?;
        Ok(())
    }

    async fn find_by_id(&self, id: &str) -> DomainResult<Option<App>> {
        let sql = format!("SELECT {APP_SELECT_COLS} FROM apps WHERE id = ?1");
        let row = sqlx::query(&sql)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("apps.find_by_id", e))?;
        row.as_ref().map(decode_app).transpose()
    }

    async fn find_by_slug(&self, slug: &str) -> DomainResult<Option<App>> {
        let sql = format!("SELECT {APP_SELECT_COLS} FROM apps WHERE slug = ?1");
        let row = sqlx::query(&sql)
            .bind(slug)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("apps.find_by_slug", e))?;
        row.as_ref().map(decode_app).transpose()
    }

    async fn list_all_apps(&self) -> DomainResult<Vec<App>> {
        let sql =
            format!("SELECT {APP_SELECT_COLS} FROM apps ORDER BY updated_at DESC, created_at DESC");
        let rows = sqlx::query(&sql)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("apps.list_all_apps", e))?;
        rows.iter().map(decode_app).collect()
    }

    async fn list_apps_for_user(&self, user_id: &str) -> DomainResult<Vec<App>> {
        let rows = sqlx::query(
            "SELECT DISTINCT
                a.id, a.slug, a.name, a.description, a.icon_key, a.visibility,
                a.download_password_hash, a.default_channel_slug, a.android_package_name,
                a.ios_bundle_id, a.harmony_bundle_name, a.created_by, a.created_at, a.updated_at
             FROM apps a
             LEFT JOIN app_members m ON m.app_id = a.id AND m.user_id = ?1
             WHERE a.created_by = ?1 OR m.user_id = ?1
             ORDER BY a.updated_at DESC, a.created_at DESC",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("apps.list_apps_for_user", e))?;
        rows.iter().map(decode_app).collect()
    }

    async fn update_app(&self, app: &App) -> DomainResult<()> {
        sqlx::query(
            "UPDATE apps SET
                slug = ?2,
                name = ?3,
                description = ?4,
                icon_key = ?5,
                visibility = ?6,
                download_password_hash = ?7,
                default_channel_slug = ?8,
                android_package_name = ?9,
                ios_bundle_id = ?10,
                harmony_bundle_name = ?11,
                updated_at = ?12
             WHERE id = ?1",
        )
        .bind(&app.id)
        .bind(&app.slug)
        .bind(&app.name)
        .bind(&app.description)
        .bind(&app.icon_key)
        .bind(app.visibility.as_str())
        .bind(&app.download_password_hash)
        .bind(&app.default_channel_slug)
        .bind(&app.android_package_name)
        .bind(&app.ios_bundle_id)
        .bind(&app.harmony_bundle_name)
        .bind(encode_dt(app.updated_at))
        .execute(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("apps.update_app", e))?;
        Ok(())
    }

    async fn delete_app(&self, id: &str) -> DomainResult<()> {
        sqlx::query("DELETE FROM apps WHERE id = ?1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("apps.delete_app", e))?;
        Ok(())
    }

    async fn find_member(&self, app_id: &str, user_id: &str) -> DomainResult<Option<AppMember>> {
        let row = sqlx::query(
            "SELECT app_id, user_id, role, created_at
             FROM app_members
             WHERE app_id = ?1 AND user_id = ?2",
        )
        .bind(app_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("apps.find_member", e))?;
        row.as_ref().map(decode_member).transpose()
    }

    async fn list_members(&self, app_id: &str) -> DomainResult<Vec<AppMemberDetail>> {
        let rows = sqlx::query(
            "SELECT
                m.app_id, m.user_id, u.username, u.display_name, u.email,
                u.role AS global_role, m.role, m.created_at
             FROM app_members m
             INNER JOIN users u ON u.id = m.user_id
             WHERE m.app_id = ?1
             ORDER BY m.created_at ASC",
        )
        .bind(app_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("apps.list_members", e))?;
        rows.iter().map(decode_member_detail).collect()
    }

    async fn upsert_member(&self, member: &AppMember) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO app_members (app_id, user_id, role, created_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(app_id, user_id) DO UPDATE SET role = excluded.role",
        )
        .bind(&member.app_id)
        .bind(&member.user_id)
        .bind(member.role.as_str())
        .bind(encode_dt(member.created_at))
        .execute(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("apps.upsert_member", e))?;
        Ok(())
    }

    async fn remove_member(&self, app_id: &str, user_id: &str) -> DomainResult<()> {
        sqlx::query("DELETE FROM app_members WHERE app_id = ?1 AND user_id = ?2")
            .bind(app_id)
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("apps.remove_member", e))?;
        Ok(())
    }
}
