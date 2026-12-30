//! `users`: SQLite persistence adapter for the `UserRepo` port (SRP).

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::SqlitePool;

use stribe_core::{DomainResult, GlobalRole, User, UserRepo};

use crate::codec::{decode_user, encode_bool, encode_dt, encode_opt_dt, map_sqlx_err};

/// SQLite implementation of `UserRepo`.
#[derive(Debug, Clone)]
pub struct SqliteUserRepo {
    pool: SqlitePool,
}

impl SqliteUserRepo {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

const USER_SELECT_COLS: &str = "id, username, email, display_name, password_hash, role, is_active, created_at, updated_at, last_login_at";

#[async_trait]
impl UserRepo for SqliteUserRepo {
    async fn count_users(&self) -> DomainResult<i64> {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM users")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("count_users", e))
    }

    async fn find_by_id(&self, id: &str) -> DomainResult<Option<User>> {
        let sql = format!("SELECT {USER_SELECT_COLS} FROM users WHERE id = ?1");
        let row = sqlx::query(&sql)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("users.find_by_id", e))?;
        row.as_ref().map(|r| decode_user(r, "")).transpose()
    }

    async fn find_by_username(&self, username: &str) -> DomainResult<Option<User>> {
        let sql = format!("SELECT {USER_SELECT_COLS} FROM users WHERE username = ?1");
        let row = sqlx::query(&sql)
            .bind(username)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("users.find_by_username", e))?;
        row.as_ref().map(|r| decode_user(r, "")).transpose()
    }

    async fn list_users(&self) -> DomainResult<Vec<User>> {
        let sql = format!("SELECT {USER_SELECT_COLS} FROM users ORDER BY created_at ASC");
        let rows = sqlx::query(&sql)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("users.list_users", e))?;
        rows.iter().map(|r| decode_user(r, "")).collect()
    }

    async fn insert_user(&self, user: &User) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO users (id, username, email, display_name, password_hash, role, is_active, created_at, updated_at, last_login_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )
        .bind(&user.id)
        .bind(&user.username)
        .bind(&user.email)
        .bind(&user.display_name)
        .bind(&user.password_hash)
        .bind(user.role.as_str())
        .bind(encode_bool(user.is_active))
        .bind(encode_dt(user.created_at))
        .bind(encode_dt(user.updated_at))
        .bind(encode_opt_dt(user.last_login_at))
        .execute(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("users.insert_user", e))?;
        Ok(())
    }

    async fn update_user(
        &self,
        id: &str,
        display_name: &str,
        email: Option<&str>,
        role: GlobalRole,
        is_active: bool,
        updated_at: DateTime<Utc>,
    ) -> DomainResult<()> {
        sqlx::query(
            "UPDATE users
             SET display_name = ?2, email = ?3, role = ?4, is_active = ?5, updated_at = ?6
             WHERE id = ?1",
        )
        .bind(id)
        .bind(display_name)
        .bind(email)
        .bind(role.as_str())
        .bind(encode_bool(is_active))
        .bind(encode_dt(updated_at))
        .execute(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("users.update_user", e))?;
        Ok(())
    }

    async fn update_password(
        &self,
        id: &str,
        password_hash: &str,
        updated_at: DateTime<Utc>,
    ) -> DomainResult<()> {
        sqlx::query("UPDATE users SET password_hash = ?2, updated_at = ?3 WHERE id = ?1")
            .bind(id)
            .bind(password_hash)
            .bind(encode_dt(updated_at))
            .execute(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("users.update_password", e))?;
        Ok(())
    }

    async fn touch_last_login(&self, id: &str, at: DateTime<Utc>) -> DomainResult<()> {
        sqlx::query("UPDATE users SET last_login_at = ?2 WHERE id = ?1")
            .bind(id)
            .bind(encode_dt(at))
            .execute(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("users.touch_last_login", e))?;
        Ok(())
    }
}
