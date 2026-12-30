//! `channels`: SQLite persistence adapter for the `ChannelRepo` port (SRP).

use async_trait::async_trait;
use sqlx::SqlitePool;
use sqlx::sqlite::SqliteRow;

use stribe_core::{Channel, ChannelRepo, DomainResult};

use crate::codec::{col, decode_bool, decode_dt, encode_bool, encode_dt, map_sqlx_err};

/// SQLite implementation of `ChannelRepo`.
#[derive(Debug, Clone)]
pub struct SqliteChannelRepo {
    pool: SqlitePool,
}

impl SqliteChannelRepo {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

const CHANNEL_SELECT_COLS: &str = "id, app_id, slug, name, description, is_default, created_at";

fn decode_channel(row: &SqliteRow) -> DomainResult<Channel> {
    let is_default: i64 = col(row, "is_default")?;
    let created_at: String = col(row, "created_at")?;
    Ok(Channel {
        id: col(row, "id")?,
        app_id: col(row, "app_id")?,
        slug: col(row, "slug")?,
        name: col(row, "name")?,
        description: col(row, "description")?,
        is_default: decode_bool(is_default),
        created_at: decode_dt(&created_at, "channels.created_at")?,
    })
}

#[async_trait]
impl ChannelRepo for SqliteChannelRepo {
    async fn insert_channel(&self, channel: &Channel) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO channels (id, app_id, slug, name, description, is_default, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )
        .bind(&channel.id)
        .bind(&channel.app_id)
        .bind(&channel.slug)
        .bind(&channel.name)
        .bind(&channel.description)
        .bind(encode_bool(channel.is_default))
        .bind(encode_dt(channel.created_at))
        .execute(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("channels.insert_channel", e))?;
        Ok(())
    }

    async fn find_by_id(&self, id: &str) -> DomainResult<Option<Channel>> {
        let sql = format!("SELECT {CHANNEL_SELECT_COLS} FROM channels WHERE id = ?1");
        let row = sqlx::query(&sql)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("channels.find_by_id", e))?;
        row.as_ref().map(decode_channel).transpose()
    }

    async fn find_by_slug(&self, app_id: &str, slug: &str) -> DomainResult<Option<Channel>> {
        let sql =
            format!("SELECT {CHANNEL_SELECT_COLS} FROM channels WHERE app_id = ?1 AND slug = ?2");
        let row = sqlx::query(&sql)
            .bind(app_id)
            .bind(slug)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("channels.find_by_slug", e))?;
        row.as_ref().map(decode_channel).transpose()
    }

    async fn list_by_app(&self, app_id: &str) -> DomainResult<Vec<Channel>> {
        let sql = format!(
            "SELECT {CHANNEL_SELECT_COLS} FROM channels WHERE app_id = ?1 ORDER BY is_default DESC, created_at ASC"
        );
        let rows = sqlx::query(&sql)
            .bind(app_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("channels.list_by_app", e))?;
        rows.iter().map(decode_channel).collect()
    }

    async fn delete_channel(&self, id: &str) -> DomainResult<()> {
        sqlx::query("DELETE FROM channels WHERE id = ?1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("channels.delete_channel", e))?;
        Ok(())
    }
}
