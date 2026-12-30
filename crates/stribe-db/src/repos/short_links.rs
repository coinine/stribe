//! `short_links`: SQLite persistence adapter for the `ShortLinkRepo` port (SRP).

use async_trait::async_trait;
use sqlx::SqlitePool;
use sqlx::sqlite::SqliteRow;

use stribe_core::{DomainResult, Platform, ShortLink, ShortLinkRepo, ShortLinkTargetType};

use crate::codec::{
    col, decode_bool, decode_dt, decode_enum, decode_opt_dt, encode_bool, encode_dt, encode_opt_dt,
    map_sqlx_err,
};

/// SQLite implementation of `ShortLinkRepo`.
#[derive(Debug, Clone)]
pub struct SqliteShortLinkRepo {
    pool: SqlitePool,
}

impl SqliteShortLinkRepo {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

const SHORT_LINK_SELECT_COLS: &str = "id, code, target_type, app_id, channel_id, release_id, platform_filter, title, password_hash, expires_at, click_count, is_active, created_by, created_at, updated_at";

fn decode_short_link(row: &SqliteRow) -> DomainResult<ShortLink> {
    let target_str: String = col(row, "target_type")?;
    let platform_str: Option<String> = col(row, "platform_filter")?;
    let password_hash: Option<String> = col(row, "password_hash")?;
    let expires_at: Option<String> = col(row, "expires_at")?;
    let is_active: i64 = col(row, "is_active")?;
    let created_at: String = col(row, "created_at")?;
    let updated_at: String = col(row, "updated_at")?;

    let platform_filter = platform_str
        .as_deref()
        .map(|s| decode_enum::<Platform>(s, "short_links.platform_filter"))
        .transpose()?;

    let has_password = password_hash.is_some();

    Ok(ShortLink {
        id: col(row, "id")?,
        code: col(row, "code")?,
        target_type: decode_enum::<ShortLinkTargetType>(&target_str, "short_links.target_type")?,
        app_id: col(row, "app_id")?,
        channel_id: col(row, "channel_id")?,
        release_id: col(row, "release_id")?,
        platform_filter,
        title: col(row, "title")?,
        password_hash,
        has_password,
        expires_at: decode_opt_dt(expires_at, "short_links.expires_at")?,
        click_count: col(row, "click_count")?,
        is_active: decode_bool(is_active),
        created_by: col(row, "created_by")?,
        created_at: decode_dt(&created_at, "short_links.created_at")?,
        updated_at: decode_dt(&updated_at, "short_links.updated_at")?,
    })
}

#[async_trait]
impl ShortLinkRepo for SqliteShortLinkRepo {
    async fn insert_short_link(&self, link: &ShortLink) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO short_links (
                id, code, target_type, app_id, channel_id, release_id, platform_filter,
                title, password_hash, expires_at, click_count, is_active,
                created_by, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        )
        .bind(&link.id)
        .bind(&link.code)
        .bind(link.target_type.as_str())
        .bind(&link.app_id)
        .bind(&link.channel_id)
        .bind(&link.release_id)
        .bind(link.platform_filter.map(|p| p.as_str()))
        .bind(&link.title)
        .bind(&link.password_hash)
        .bind(encode_opt_dt(link.expires_at))
        .bind(link.click_count)
        .bind(encode_bool(link.is_active))
        .bind(&link.created_by)
        .bind(encode_dt(link.created_at))
        .bind(encode_dt(link.updated_at))
        .execute(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("short_links.insert_short_link", e))?;
        Ok(())
    }

    async fn find_by_id(&self, id: &str) -> DomainResult<Option<ShortLink>> {
        let sql = format!("SELECT {SHORT_LINK_SELECT_COLS} FROM short_links WHERE id = ?1");
        let row = sqlx::query(&sql)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("short_links.find_by_id", e))?;
        row.as_ref().map(decode_short_link).transpose()
    }

    async fn find_by_code(&self, code: &str) -> DomainResult<Option<ShortLink>> {
        let sql = format!("SELECT {SHORT_LINK_SELECT_COLS} FROM short_links WHERE code = ?1");
        let row = sqlx::query(&sql)
            .bind(code)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("short_links.find_by_code", e))?;
        row.as_ref().map(decode_short_link).transpose()
    }

    async fn find_primary_for_app(&self, app_id: &str) -> DomainResult<Option<ShortLink>> {
        let sql = format!(
            "SELECT {SHORT_LINK_SELECT_COLS}
             FROM short_links
             WHERE app_id = ?1 AND is_active = 1
             ORDER BY
                CASE
                    WHEN target_type = 'app' AND channel_id IS NULL AND release_id IS NULL AND platform_filter IS NULL THEN 0
                    WHEN target_type = 'app' THEN 1
                    ELSE 2
                END ASC,
                created_at ASC
             LIMIT 1"
        );
        let row = sqlx::query(&sql)
            .bind(app_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("short_links.find_primary_for_app", e))?;
        row.as_ref().map(decode_short_link).transpose()
    }

    async fn list_all(&self) -> DomainResult<Vec<ShortLink>> {
        let sql =
            format!("SELECT {SHORT_LINK_SELECT_COLS} FROM short_links ORDER BY created_at DESC");
        let rows = sqlx::query(&sql)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("short_links.list_all", e))?;
        rows.iter().map(decode_short_link).collect()
    }

    async fn list_by_app(&self, app_id: &str) -> DomainResult<Vec<ShortLink>> {
        let sql = format!(
            "SELECT {SHORT_LINK_SELECT_COLS} FROM short_links WHERE app_id = ?1 ORDER BY created_at DESC"
        );
        let rows = sqlx::query(&sql)
            .bind(app_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("short_links.list_by_app", e))?;
        rows.iter().map(decode_short_link).collect()
    }

    async fn update_short_link(&self, link: &ShortLink) -> DomainResult<()> {
        sqlx::query(
            "UPDATE short_links SET
                code = ?2,
                target_type = ?3,
                channel_id = ?4,
                release_id = ?5,
                platform_filter = ?6,
                title = ?7,
                password_hash = ?8,
                expires_at = ?9,
                is_active = ?10,
                updated_at = ?11
             WHERE id = ?1",
        )
        .bind(&link.id)
        .bind(&link.code)
        .bind(link.target_type.as_str())
        .bind(&link.channel_id)
        .bind(&link.release_id)
        .bind(link.platform_filter.map(|p| p.as_str()))
        .bind(&link.title)
        .bind(&link.password_hash)
        .bind(encode_opt_dt(link.expires_at))
        .bind(encode_bool(link.is_active))
        .bind(encode_dt(link.updated_at))
        .execute(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("short_links.update_short_link", e))?;
        Ok(())
    }

    async fn increment_clicks(&self, id: &str) -> DomainResult<()> {
        sqlx::query("UPDATE short_links SET click_count = click_count + 1 WHERE id = ?1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("short_links.increment_clicks", e))?;
        Ok(())
    }

    async fn delete_short_link(&self, id: &str) -> DomainResult<()> {
        sqlx::query("DELETE FROM short_links WHERE id = ?1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("short_links.delete_short_link", e))?;
        Ok(())
    }
}
