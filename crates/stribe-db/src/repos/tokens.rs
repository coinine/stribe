//! `tokens`: SQLite persistence adapter for the `ApiTokenRepo` port (SRP).

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::SqlitePool;
use sqlx::sqlite::SqliteRow;

use stribe_core::{ApiToken, ApiTokenRepo, DomainResult, TokenScope, User};

use crate::codec::{
    col, decode_dt, decode_json, decode_opt_dt, decode_user, encode_dt, encode_json, encode_opt_dt,
    map_sqlx_err,
};

/// SQLite implementation of `ApiTokenRepo`.
#[derive(Debug, Clone)]
pub struct SqliteApiTokenRepo {
    pool: SqlitePool,
}

impl SqliteApiTokenRepo {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

const TOKEN_SELECT_COLS: &str = "id, user_id, name, token_prefix, token_hash, scopes, app_ids, expires_at, last_used_at, revoked_at, created_at";

fn decode_token(row: &SqliteRow, prefix: &str) -> DomainResult<ApiToken> {
    let k = |name: &str| {
        if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix}{name}")
        }
    };
    let scopes_raw: String = col(row, &k("scopes"))?;
    let app_ids_raw: Option<String> = col(row, &k("app_ids"))?;
    let expires_at: Option<String> = col(row, &k("expires_at"))?;
    let last_used_at: Option<String> = col(row, &k("last_used_at"))?;
    let revoked_at: Option<String> = col(row, &k("revoked_at"))?;
    let created_at: String = col(row, &k("created_at"))?;

    let scopes: Vec<TokenScope> = decode_json(&scopes_raw, "api_tokens.scopes")?;
    let app_ids: Option<Vec<String>> = app_ids_raw
        .as_deref()
        .map(|s| decode_json(s, "api_tokens.app_ids"))
        .transpose()?;

    Ok(ApiToken {
        id: col(row, &k("id"))?,
        user_id: col(row, &k("user_id"))?,
        name: col(row, &k("name"))?,
        token_prefix: col(row, &k("token_prefix"))?,
        token_hash: col(row, &k("token_hash"))?,
        scopes,
        app_ids,
        expires_at: decode_opt_dt(expires_at, "api_tokens.expires_at")?,
        last_used_at: decode_opt_dt(last_used_at, "api_tokens.last_used_at")?,
        revoked_at: decode_opt_dt(revoked_at, "api_tokens.revoked_at")?,
        created_at: decode_dt(&created_at, "api_tokens.created_at")?,
    })
}

#[async_trait]
impl ApiTokenRepo for SqliteApiTokenRepo {
    async fn insert_token(&self, token: &ApiToken) -> DomainResult<()> {
        let scopes_json = encode_json(&token.scopes, "api_tokens.scopes")?;
        let app_ids_json = token
            .app_ids
            .as_ref()
            .map(|ids| encode_json(ids, "api_tokens.app_ids"))
            .transpose()?;

        sqlx::query(
            "INSERT INTO api_tokens (id, user_id, name, token_prefix, token_hash, scopes, app_ids, expires_at, last_used_at, revoked_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        )
        .bind(&token.id)
        .bind(&token.user_id)
        .bind(&token.name)
        .bind(&token.token_prefix)
        .bind(&token.token_hash)
        .bind(scopes_json)
        .bind(app_ids_json)
        .bind(encode_opt_dt(token.expires_at))
        .bind(encode_opt_dt(token.last_used_at))
        .bind(encode_opt_dt(token.revoked_at))
        .bind(encode_dt(token.created_at))
        .execute(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("api_tokens.insert_token", e))?;
        Ok(())
    }

    async fn find_token_with_user_by_hash(
        &self,
        token_hash: &str,
    ) -> DomainResult<Option<(ApiToken, User)>> {
        let row = sqlx::query(
            "SELECT
                t.id AS t_id,
                t.user_id AS t_user_id,
                t.name AS t_name,
                t.token_prefix AS t_token_prefix,
                t.token_hash AS t_token_hash,
                t.scopes AS t_scopes,
                t.app_ids AS t_app_ids,
                t.expires_at AS t_expires_at,
                t.last_used_at AS t_last_used_at,
                t.revoked_at AS t_revoked_at,
                t.created_at AS t_created_at,
                u.id AS u_id,
                u.username AS u_username,
                u.email AS u_email,
                u.display_name AS u_display_name,
                u.password_hash AS u_password_hash,
                u.role AS u_role,
                u.is_active AS u_is_active,
                u.created_at AS u_created_at,
                u.updated_at AS u_updated_at,
                u.last_login_at AS u_last_login_at
             FROM api_tokens t
             INNER JOIN users u ON u.id = t.user_id
             WHERE t.token_hash = ?1",
        )
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("api_tokens.find_token_with_user_by_hash", e))?;

        row.as_ref()
            .map(|r| Ok((decode_token(r, "t_")?, decode_user(r, "u_")?)))
            .transpose()
    }

    async fn find_by_id(&self, id: &str) -> DomainResult<Option<ApiToken>> {
        let sql = format!("SELECT {TOKEN_SELECT_COLS} FROM api_tokens WHERE id = ?1");
        let row = sqlx::query(&sql)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("api_tokens.find_by_id", e))?;
        row.as_ref().map(|r| decode_token(r, "")).transpose()
    }

    async fn list_by_user(&self, user_id: &str) -> DomainResult<Vec<ApiToken>> {
        let sql = format!(
            "SELECT {TOKEN_SELECT_COLS} FROM api_tokens WHERE user_id = ?1 ORDER BY created_at DESC"
        );
        let rows = sqlx::query(&sql)
            .bind(user_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("api_tokens.list_by_user", e))?;
        rows.iter().map(|r| decode_token(r, "")).collect()
    }

    async fn list_all(&self) -> DomainResult<Vec<ApiToken>> {
        let sql = format!("SELECT {TOKEN_SELECT_COLS} FROM api_tokens ORDER BY created_at DESC");
        let rows = sqlx::query(&sql)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("api_tokens.list_all", e))?;
        rows.iter().map(|r| decode_token(r, "")).collect()
    }

    async fn touch_last_used(&self, id: &str, at: DateTime<Utc>) -> DomainResult<()> {
        sqlx::query("UPDATE api_tokens SET last_used_at = ?2 WHERE id = ?1")
            .bind(id)
            .bind(encode_dt(at))
            .execute(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("api_tokens.touch_last_used", e))?;
        Ok(())
    }

    async fn revoke_token(&self, id: &str, revoked_at: DateTime<Utc>) -> DomainResult<()> {
        sqlx::query("UPDATE api_tokens SET revoked_at = ?2 WHERE id = ?1")
            .bind(id)
            .bind(encode_dt(revoked_at))
            .execute(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("api_tokens.revoke_token", e))?;
        Ok(())
    }
}
