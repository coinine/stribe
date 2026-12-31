//! `config`: Typed runtime configuration loaded from `STRIBE_*` environment variables.
//!
//! Single responsibility: parse, validate, and normalize server, database, storage, and security settings.
//! Excludes: constructing database pools, storage clients, or HTTP routers.

use std::env;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadMode {
    Proxy,
    Presign,
}

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub bind_addr: String,
    pub public_url: String,
    pub database_url: String,
    pub storage_backend: String,
    pub local_storage_dir: PathBuf,
    pub s3_endpoint: String,
    pub s3_region: String,
    pub s3_bucket: String,
    pub s3_access_key_id: String,
    pub s3_secret_access_key: String,
    pub s3_key_prefix: String,
    pub s3_url_style: String,
    pub s3_public_base_url: Option<String>,
    pub download_mode: DownloadMode,
    pub presign_ttl: Duration,
    pub cookie_secure: bool,
    pub allowed_origins: Vec<String>,
    pub max_upload_bytes: usize,
    pub bootstrap_admin_username: Option<String>,
    pub bootstrap_admin_password: Option<String>,
    pub bootstrap_admin_email: Option<String>,
}

impl ServerConfig {
    pub fn from_env() -> Self {
        let bind_addr = env_or("STRIBE_BIND_ADDR", "0.0.0.0:8080");
        let public_url = env_or("STRIBE_PUBLIC_URL", "http://localhost:8080")
            .trim_end_matches('/')
            .to_string();
        let database_url = env_or("STRIBE_DATABASE_URL", "sqlite://./data/stribe.db?mode=rwc");
        let storage_backend = env_or("STRIBE_STORAGE_BACKEND", "local").to_ascii_lowercase();
        let local_storage_dir = PathBuf::from(env_or("STRIBE_LOCAL_STORAGE_DIR", "./data/storage"));

        let s3_endpoint = env_or("STRIBE_S3_ENDPOINT", "");
        let s3_region = env_or("STRIBE_S3_REGION", "us-east-1");
        let s3_bucket = env_or("STRIBE_S3_BUCKET", "stribe");
        let s3_access_key_id = env_or("STRIBE_S3_ACCESS_KEY_ID", "");
        let s3_secret_access_key = env_or("STRIBE_S3_SECRET_ACCESS_KEY", "");
        let s3_key_prefix = env_or("STRIBE_S3_KEY_PREFIX", "stribe/");
        let s3_url_style = env_or("STRIBE_S3_URL_STYLE", "virtual-host").to_ascii_lowercase();
        let s3_public_base_url =
            env_opt("STRIBE_S3_PUBLIC_BASE_URL").map(|u| u.trim_end_matches('/').to_string());

        let download_mode = match env_or("STRIBE_STORAGE_DOWNLOAD_MODE", "proxy")
            .to_ascii_lowercase()
            .as_str()
        {
            "presign" | "redirect" => DownloadMode::Presign,
            _ => DownloadMode::Proxy,
        };

        let presign_secs: u64 = env_or("STRIBE_S3_PRESIGN_TTL_SECS", "3600")
            .parse()
            .unwrap_or(3600);

        let cookie_secure = env_opt("STRIBE_COOKIE_SECURE")
            .map(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or_else(|| public_url.starts_with("https://"));

        let mut allowed_origins: Vec<String> = env_opt("STRIBE_ALLOWED_ORIGINS")
            .map(|raw| {
                raw.split(',')
                    .map(|s| s.trim().trim_end_matches('/').to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        if let Ok(parsed) = url::Url::parse(&public_url) {
            let origin = parsed.origin().ascii_serialization();
            if !origin.is_empty() && origin != "null" && !allowed_origins.contains(&origin) {
                allowed_origins.push(origin);
            }
        }

        let max_upload_mb: usize = env_or("STRIBE_MAX_UPLOAD_MB", "512")
            .parse()
            .unwrap_or(512)
            .clamp(10, 4096);

        Self {
            bind_addr,
            public_url,
            database_url,
            storage_backend,
            local_storage_dir,
            s3_endpoint,
            s3_region,
            s3_bucket,
            s3_access_key_id,
            s3_secret_access_key,
            s3_key_prefix,
            s3_url_style,
            s3_public_base_url,
            download_mode,
            presign_ttl: Duration::from_secs(presign_secs.clamp(60, 86400)),
            cookie_secure,
            allowed_origins,
            max_upload_bytes: max_upload_mb * 1024 * 1024,
            bootstrap_admin_username: env_opt("STRIBE_ADMIN_USERNAME"),
            bootstrap_admin_password: env_opt("STRIBE_ADMIN_PASSWORD"),
            bootstrap_admin_email: env_opt("STRIBE_ADMIN_EMAIL"),
        }
    }

    pub fn deploy_domain(&self) -> String {
        url::Url::parse(&self.public_url)
            .ok()
            .and_then(|u| u.host_str().map(ToString::to_string))
            .unwrap_or_else(|| "localhost".to_string())
    }

    /// Normalized subpath prefix extracted from `public_url`:
    /// `""` for root-domain deployments (`https://apps.example.com`)
    /// or `"/stribe"` for subdirectory deployments (`https://example.com/stribe/`).
    pub fn base_path(&self) -> String {
        let Ok(parsed) = url::Url::parse(&self.public_url) else {
            return String::new();
        };
        let raw = parsed.path().trim_end_matches('/');
        if raw.is_empty() || raw == "/" {
            return String::new();
        }
        let segments: Vec<&str> = raw
            .split('/')
            .filter(|s| !s.is_empty() && *s != "." && *s != "..")
            .collect();
        if segments.is_empty() {
            String::new()
        } else {
            format!("/{}", segments.join("/"))
        }
    }

    /// Cookie `Path` scoped cleanly to this deployment (`"/"` or `"/stribe"`).
    pub fn cookie_path(&self) -> String {
        let bp = self.base_path();
        if bp.is_empty() { "/".to_string() } else { bp }
    }
}

fn env_or(key: &str, default: &str) -> String {
    env::var(key)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn env_opt(key: &str) -> Option<String> {
    env::var(key)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}
