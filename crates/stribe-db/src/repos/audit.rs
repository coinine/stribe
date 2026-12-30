//! `audit`: SQLite persistence adapter for the `AuditRepo` port (SRP).

use async_trait::async_trait;
use sqlx::SqlitePool;
use sqlx::sqlite::SqliteRow;

use stribe_core::{AuditLog, AuditRepo, DomainResult};

use crate::codec::{col, decode_dt, encode_dt, map_sqlx_err};

/// SQLite implementation of `AuditRepo`.
#[derive(Debug, Clone)]
pub struct SqliteAuditRepo {
    pool: SqlitePool,
}

impl SqliteAuditRepo {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn decode_audit(row: &SqliteRow) -> DomainResult<AuditLog> {
    let created_at: String = col(row, "created_at")?;
    Ok(AuditLog {
        id: col(row, "id")?,
        actor_user_id: col(row, "actor_user_id")?,
        actor_token_id: col(row, "actor_token_id")?,
        action: col(row, "action")?,
        resource_type: col(row, "resource_type")?,
        resource_id: col(row, "resource_id")?,
        summary: col(row, "summary")?,
        ip_address: col(row, "ip_address")?,
        created_at: decode_dt(&created_at, "audit_logs.created_at")?,
    })
}

#[async_trait]
impl AuditRepo for SqliteAuditRepo {
    async fn insert_audit(&self, entry: &AuditLog) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO audit_logs (
                id, actor_user_id, actor_token_id, action, resource_type, resource_id,
                summary, ip_address, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )
        .bind(&entry.id)
        .bind(&entry.actor_user_id)
        .bind(&entry.actor_token_id)
        .bind(&entry.action)
        .bind(&entry.resource_type)
        .bind(&entry.resource_id)
        .bind(&entry.summary)
        .bind(&entry.ip_address)
        .bind(encode_dt(entry.created_at))
        .execute(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("audit_logs.insert_audit", e))?;
        Ok(())
    }

    async fn list_recent(&self, limit: i64) -> DomainResult<Vec<AuditLog>> {
        let rows = sqlx::query(
            "SELECT id, actor_user_id, actor_token_id, action, resource_type, resource_id,
                    summary, ip_address, created_at
             FROM audit_logs
             ORDER BY created_at DESC
             LIMIT ?1",
        )
        .bind(limit.clamp(1, 500))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("audit_logs.list_recent", e))?;
        rows.iter().map(decode_audit).collect()
    }
}
