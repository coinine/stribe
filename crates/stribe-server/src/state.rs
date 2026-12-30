//! `state`: Shared application state wiring configuration, SQLite, S3/Local storage,
//! domain services, package parser, and MCP server (DIP composition root).

use std::sync::Arc;
use stribe_core::{
    AppService, AuthService, ObjectStorage, PackageParser, PasswordHasher, ReleaseService,
    ShortLinkService, StribeServices, TokenService,
    crypto::{Argon2PasswordHasher, generate_opaque_token},
};
use stribe_db::SqliteDatabase;
use stribe_mcp::McpServer;
use stribe_parser::CompositeParser;
use stribe_storage::{S3StorageConfig, S3UrlStyle, StorageConfig, build_storage};

use crate::config::ServerConfig;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<ServerConfig>,
    pub db: SqliteDatabase,
    pub services: StribeServices,
    pub mcp: Arc<McpServer>,
    /// HMAC secret for signing password-unlock cookies & short-lived OTA download tokens.
    pub signing_secret: Arc<String>,
}

impl AppState {
    pub async fn initialize(config: ServerConfig) -> anyhow::Result<Self> {
        let db = SqliteDatabase::connect(&config.database_url)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to connect SQLite database: {e}"))?;

        let storage_cfg = build_storage_config(&config)?;
        let storage: Arc<dyn ObjectStorage> = build_storage(&storage_cfg)
            .map_err(|e| anyhow::anyhow!("Failed to initialize storage backend: {e}"))?;

        let parser: Arc<dyn PackageParser> = Arc::new(CompositeParser::new());
        let hasher: Arc<dyn PasswordHasher> = Arc::new(Argon2PasswordHasher);

        let repos = db.repositories();
        let auth = AuthService::new(
            repos.users.clone(),
            repos.sessions.clone(),
            repos.audits.clone(),
            hasher.clone(),
        );
        let tokens = TokenService::new(repos.tokens.clone(), repos.audits.clone());
        let apps = AppService::new(
            repos.apps.clone(),
            repos.channels.clone(),
            repos.releases.clone(),
            repos.short_links.clone(),
            repos.users.clone(),
            repos.audits.clone(),
            storage.clone(),
            hasher.clone(),
        );
        let releases = ReleaseService::new(
            repos.apps.clone(),
            repos.channels.clone(),
            repos.releases.clone(),
            repos.audits.clone(),
            storage.clone(),
            parser,
        );
        let short_links = ShortLinkService::new(
            repos.apps.clone(),
            repos.channels.clone(),
            repos.releases.clone(),
            repos.short_links.clone(),
            hasher,
        );

        let services = StribeServices {
            auth,
            tokens,
            apps,
            releases,
            short_links,
            storage,
            audits: repos.audits,
        };

        // Optional env-driven first-run admin bootstrap.
        if let (Some(user), Some(pass)) = (
            config.bootstrap_admin_username.as_deref(),
            config.bootstrap_admin_password.as_deref(),
        ) {
            if services.auth.needs_setup().await.unwrap_or(false) {
                match services
                    .auth
                    .bootstrap_admin(
                        user,
                        pass,
                        Some(user),
                        config.bootstrap_admin_email.as_deref(),
                        None,
                    )
                    .await
                {
                    Ok(admin) => tracing::info!(
                        username = %admin.username,
                        "Bootstrapped initial admin user from environment variables"
                    ),
                    Err(e) => tracing::warn!(error = %e, "Skipped env admin bootstrap"),
                }
            }
        }

        let mcp = Arc::new(McpServer::new(services.clone(), config.public_url.clone()));

        // Derive signing secret from env override or per-boot random secret.
        let signing_secret = std::env::var("STRIBE_SIGNING_SECRET")
            .ok()
            .filter(|s| s.len() >= 16)
            .unwrap_or_else(|| generate_opaque_token("stbk_"));

        Ok(Self {
            config: Arc::new(config),
            db,
            services,
            mcp,
            signing_secret: Arc::new(signing_secret),
        })
    }
}

fn build_storage_config(config: &ServerConfig) -> anyhow::Result<StorageConfig> {
    match config.storage_backend.as_str() {
        "s3" => {
            let url_style: S3UrlStyle = config
                .s3_url_style
                .parse()
                .map_err(|e| anyhow::anyhow!("Invalid STRIBE_S3_URL_STYLE: {e}"))?;
            Ok(StorageConfig::S3(S3StorageConfig {
                endpoint: config.s3_endpoint.clone(),
                region: config.s3_region.clone(),
                bucket: config.s3_bucket.clone(),
                access_key_id: config.s3_access_key_id.clone(),
                secret_access_key: config.s3_secret_access_key.clone(),
                url_style,
                key_prefix: if config.s3_key_prefix.is_empty() {
                    None
                } else {
                    Some(config.s3_key_prefix.clone())
                },
                public_base_url: config.s3_public_base_url.clone(),
            }))
        }
        "local" => Ok(StorageConfig::Local {
            root_dir: config.local_storage_dir.clone(),
        }),
        other => {
            anyhow::bail!("Unsupported STRIBE_STORAGE_BACKEND '{other}'. Expected 's3' or 'local'.")
        }
    }
}
