//! `stribe-db`: SQLite WAL persistence adapter implementing all `stribe-core` repository traits (DIP).

mod codec;
pub mod repos;

use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;
use tracing::info;

use stribe_core::{
    ApiTokenRepo, AppRepo, AuditRepo, ChannelRepo, DomainError, DomainResult, ReleaseRepo,
    SessionRepo, ShortLinkRepo, UserRepo,
};

pub use repos::{
    SqliteApiTokenRepo, SqliteAppRepo, SqliteAuditRepo, SqliteChannelRepo, SqliteReleaseRepo,
    SqliteSessionRepo, SqliteShortLinkRepo, SqliteUserRepo,
};

/// Embedded SQLite migration suite bundled at compile time.
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// SQLite connection pool wrapper configuring WAL mode, strict foreign keys, and migrations (SRP).
#[derive(Debug, Clone)]
pub struct SqliteDatabase {
    pool: SqlitePool,
}

/// Bundled trait-object handles for wiring `stribe-core` domain services without leaking SQLite types (DIP).
#[derive(Clone)]
pub struct SqliteRepositories {
    pub users: Arc<dyn UserRepo>,
    pub sessions: Arc<dyn SessionRepo>,
    pub tokens: Arc<dyn ApiTokenRepo>,
    pub apps: Arc<dyn AppRepo>,
    pub channels: Arc<dyn ChannelRepo>,
    pub releases: Arc<dyn ReleaseRepo>,
    pub short_links: Arc<dyn ShortLinkRepo>,
    pub audits: Arc<dyn AuditRepo>,
}

impl SqliteDatabase {
    /// Open or create a SQLite database, configure WAL/PRAGMAs, and execute embedded migrations.
    pub async fn connect(database_url: &str) -> DomainResult<Self> {
        let trimmed = database_url.trim();
        let is_memory = is_in_memory_url(trimmed);

        let base_opts = if is_memory {
            SqliteConnectOptions::new().in_memory(true)
        } else if trimmed.starts_with("sqlite:") {
            SqliteConnectOptions::from_str(trimmed).map_err(|e| {
                DomainError::database(format!("Invalid SQLite database URL '{trimmed}': {e}"))
            })?
        } else {
            SqliteConnectOptions::new().filename(trimmed)
        };

        if !is_memory {
            ensure_parent_dir(base_opts.get_filename())?;
        }

        let mut opts = base_opts
            .create_if_missing(true)
            .foreign_keys(true)
            .busy_timeout(Duration::from_millis(5000))
            .synchronous(SqliteSynchronous::Normal);

        if !is_memory {
            opts = opts.journal_mode(SqliteJournalMode::Wal);
        }

        let max_conns = if is_memory { 1 } else { 8 };
        let pool = SqlitePoolOptions::new()
            .max_connections(max_conns)
            .connect_with(opts)
            .await
            .map_err(|e| DomainError::database(format!("Failed to connect to SQLite: {e}")))?;

        MIGRATOR
            .run(&pool)
            .await
            .map_err(|e| DomainError::database(format!("Failed to run SQLite migrations: {e}")))?;

        info!(
            in_memory = is_memory,
            max_connections = max_conns,
            "SQLite database initialized and migrations applied"
        );

        Ok(Self { pool })
    }

    /// Open a fast isolated in-memory SQLite database with migrations applied (ideal for tests).
    pub async fn connect_in_memory() -> DomainResult<Self> {
        Self::connect("sqlite::memory:").await
    }

    /// Expose the underlying `SqlitePool` for advanced diagnostics.
    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    /// Verify database connectivity via `SELECT 1`.
    pub async fn health_check(&self) -> DomainResult<()> {
        sqlx::query_scalar::<_, i64>("SELECT 1")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| DomainError::database(format!("Database health check failed: {e}")))?;
        Ok(())
    }

    /// Construct all trait-object repositories backed by this pool.
    pub fn repositories(&self) -> SqliteRepositories {
        SqliteRepositories {
            users: self.user_repo(),
            sessions: self.session_repo(),
            tokens: self.api_token_repo(),
            apps: self.app_repo(),
            channels: self.channel_repo(),
            releases: self.release_repo(),
            short_links: self.short_link_repo(),
            audits: self.audit_repo(),
        }
    }

    pub fn user_repo(&self) -> Arc<dyn UserRepo> {
        Arc::new(SqliteUserRepo::new(self.pool.clone()))
    }

    pub fn session_repo(&self) -> Arc<dyn SessionRepo> {
        Arc::new(SqliteSessionRepo::new(self.pool.clone()))
    }

    pub fn api_token_repo(&self) -> Arc<dyn ApiTokenRepo> {
        Arc::new(SqliteApiTokenRepo::new(self.pool.clone()))
    }

    pub fn app_repo(&self) -> Arc<dyn AppRepo> {
        Arc::new(SqliteAppRepo::new(self.pool.clone()))
    }

    pub fn channel_repo(&self) -> Arc<dyn ChannelRepo> {
        Arc::new(SqliteChannelRepo::new(self.pool.clone()))
    }

    pub fn release_repo(&self) -> Arc<dyn ReleaseRepo> {
        Arc::new(SqliteReleaseRepo::new(self.pool.clone()))
    }

    pub fn short_link_repo(&self) -> Arc<dyn ShortLinkRepo> {
        Arc::new(SqliteShortLinkRepo::new(self.pool.clone()))
    }

    pub fn audit_repo(&self) -> Arc<dyn AuditRepo> {
        Arc::new(SqliteAuditRepo::new(self.pool.clone()))
    }
}

fn is_in_memory_url(url: &str) -> bool {
    url == ":memory:"
        || url == "sqlite::memory:"
        || url.starts_with("sqlite::memory:?")
        || url.contains("mode=memory")
}

fn ensure_parent_dir(path: &Path) -> DomainResult<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| {
                DomainError::database(format!(
                    "Failed to create SQLite parent directory '{}': {e}",
                    parent.display()
                ))
            })?;
        }
    }
    Ok(())
}
