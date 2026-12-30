//! `sessions`: SQLite persistence adapter for the `SessionRepo` port (SRP).

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::SqlitePool;
use sqlx::sqlite::SqliteRow;

use stribe_core::{DomainResult, Session, SessionRepo, User};

use crate::codec::{
    col, decode_bool, decode_dt, decode_user, encode_bool, encode_dt, map_sqlx_err,
};

/// SQLite implementation of `SessionRepo`.
#[derive(Debug, Clone)]
pub struct SqliteSessionRepo {
    pool: SqlitePool,
}

impl SqliteSessionRepo {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn decode_session(row: &SqliteRow, prefix: &str) -> DomainResult<Session> {
    let k = |name: &str| {
        if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix}{name}")
        }
    };
    let remember_me: i64 = col(row, &k("remember_me"))?;
    let expires_at: String = col(row, &k("expires_at"))?;
    let last_seen_at: String = col(row, &k("last_seen_at"))?;
    let created_at: String = col(row, &k("created_at"))?;

    Ok(Session {
        id: col(row, &k("id"))?,
        user_id: col(row, &k("user_id"))?,
        token_hash: col(row, &k("token_hash"))?,
        remember_me: decode_bool(remember_me),
        ip_address: col(row, &k("ip_address"))?,
        user_agent: col(row, &k("user_agent"))?,
        expires_at: decode_dt(&expires_at, "sessions.expires_at")?,
        last_seen_at: decode_dt(&last_seen_at, "sessions.last_seen_at")?,
        created_at: decode_dt(&created_at, "sessions.created_at")?,
    })
}

#[async_trait]
impl SessionRepo for SqliteSessionRepo {
    async fn insert_session(&self, session: &Session) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO sessions (id, user_id, token_hash, remember_me, ip_address, user_agent, expires_at, last_seen_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )
        .bind(&session.id)
        .bind(&session.user_id)
        .bind(&session.token_hash)
        .bind(encode_bool(session.remember_me))
        .bind(&session.ip_address)
        .bind(&session.user_agent)
        .bind(encode_dt(session.expires_at))
        .bind(encode_dt(session.last_seen_at))
        .bind(encode_dt(session.created_at))
        .execute(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("sessions.insert_session", e))?;
        Ok(())
    }

    async fn find_session_with_user_by_hash(
        &self,
        token_hash: &str,
    ) -> DomainResult<Option<(Session, User)>> {
        let row = sqlx::query(
            "SELECT
                s.id AS s_id,
                s.user_id AS s_user_id,
                s.token_hash AS s_token_hash,
                s.remember_me AS s_remember_me,
                s.ip_address AS s_ip_address,
                s.user_agent AS s_user_agent,
                s.expires_at AS s_expires_at,
                s.last_seen_at AS s_last_seen_at,
                s.created_at AS s_created_at,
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
             FROM sessions s
             INNER JOIN users u ON u.id = s.user_id
             WHERE s.token_hash = ?1",
        )
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("sessions.find_session_with_user_by_hash", e))?;

        row.as_ref()
            .map(|r| Ok((decode_session(r, "s_")?, decode_user(r, "u_")?)))
            .transpose()
    }

    async fn list_user_sessions(&self, user_id: &str) -> DomainResult<Vec<Session>> {
        let rows = sqlx::query(
            "SELECT id, user_id, token_hash, remember_me, ip_address, user_agent, expires_at, last_seen_at, created_at
             FROM sessions
             WHERE user_id = ?1
             ORDER BY last_seen_at DESC",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("sessions.list_user_sessions", e))?;
        rows.iter().map(|r| decode_session(r, "")).collect()
    }

    async fn touch_session(
        &self,
        id: &str,
        last_seen_at: DateTime<Utc>,
        expires_at: DateTime<Utc>,
    ) -> DomainResult<()> {
        sqlx::query("UPDATE sessions SET last_seen_at = ?2, expires_at = ?3 WHERE id = ?1")
            .bind(id)
            .bind(encode_dt(last_seen_at))
            .bind(encode_dt(expires_at))
            .execute(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("sessions.touch_session", e))?;
        Ok(())
    }

    async fn delete_session(&self, id: &str) -> DomainResult<()> {
        sqlx::query("DELETE FROM sessions WHERE id = ?1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("sessions.delete_session", e))?;
        Ok(())
    }

    async fn delete_user_sessions(&self, user_id: &str) -> DomainResult<()> {
        sqlx::query("DELETE FROM sessions WHERE user_id = ?1")
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("sessions.delete_user_sessions", e))?;
        Ok(())
    }

    async fn purge_expired(&self, now: DateTime<Utc>) -> DomainResult<u64> {
        let res = sqlx::query("DELETE FROM sessions WHERE expires_at <= ?1")
            .bind(encode_dt(now))
            .execute(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("sessions.purge_expired", e))?;
        Ok(res.rows_affected())
    }
}
