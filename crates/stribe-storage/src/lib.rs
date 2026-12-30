//! `stribe-storage`: S3-compatible (OSS/COS/MinIO/R2/AWS) and Local filesystem [`stribe_core::ObjectStorage`] adapters.
//!
//! Architectural design (DIP / SRP):
//! - Exposes typed configuration ([`StorageConfig`], [`S3StorageConfig`], [`S3UrlStyle`]) and a
//!   factory [`build_storage`] returning `Arc<dyn ObjectStorage>` so callers never couple to a concrete backend.

pub mod local;
pub mod s3;
pub mod sigv4;

pub use local::LocalStorage;
pub use s3::S3Storage;

use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;
use stribe_core::{DomainError, DomainResult, ObjectStorage};

/// S3 endpoint URL addressing style across cloud & self-hosted object stores.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum S3UrlStyle {
    /// `https://<bucket>.<endpoint-host>/<key>` (Aliyun OSS, Tencent COS, AWS S3).
    #[default]
    VirtualHost,
    /// `<endpoint>/<bucket>/<key>` (MinIO, Cloudflare R2, Ceph RGW).
    Path,
}

impl S3UrlStyle {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::VirtualHost => "virtual_host",
            Self::Path => "path",
        }
    }
}

impl fmt::Display for S3UrlStyle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for S3UrlStyle {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "virtual_host" | "virtual-host" | "virtualhost" | "vhost" => Ok(Self::VirtualHost),
            "path" | "path_style" | "path-style" | "pathstyle" => Ok(Self::Path),
            other => Err(DomainError::validation_with_hint(
                "INVALID_S3_URL_STYLE",
                format!("Unsupported S3 URL style '{other}'."),
                "Use 'virtual_host' (OSS/COS/AWS) or 'path' (MinIO/R2).",
            )),
        }
    }
}

/// Configuration for the S3-compatible object storage adapter.
#[derive(Clone, Serialize, Deserialize)]
pub struct S3StorageConfig {
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub access_key_id: String,
    pub secret_access_key: String,
    #[serde(default)]
    pub url_style: S3UrlStyle,
    #[serde(default)]
    pub key_prefix: Option<String>,
    #[serde(default)]
    pub public_base_url: Option<String>,
}

impl fmt::Debug for S3StorageConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("S3StorageConfig")
            .field("endpoint", &self.endpoint)
            .field("region", &self.region)
            .field("bucket", &self.bucket)
            .field("access_key_id", &self.access_key_id)
            .field("secret_access_key", &"[REDACTED]")
            .field("url_style", &self.url_style)
            .field("key_prefix", &self.key_prefix)
            .field("public_base_url", &self.public_base_url)
            .finish()
    }
}

/// Top-level storage backend configuration passed to [`build_storage`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "backend", rename_all = "snake_case")]
pub enum StorageConfig {
    Local { root_dir: PathBuf },
    S3(S3StorageConfig),
}

/// Construct a trait-object [`ObjectStorage`] adapter from typed [`StorageConfig`].
pub fn build_storage(config: &StorageConfig) -> DomainResult<Arc<dyn ObjectStorage>> {
    match config {
        StorageConfig::Local { root_dir } => Ok(Arc::new(LocalStorage::new(root_dir)?)),
        StorageConfig::S3(s3_cfg) => Ok(Arc::new(S3Storage::new(s3_cfg.clone())?)),
    }
}

/// Strictly validate a relative object storage key against path-traversal and control characters.
pub(crate) fn validate_object_key(key: &str) -> DomainResult<Vec<&str>> {
    if key.is_empty()
        || key.starts_with('/')
        || key.ends_with('/')
        || key.contains('\\')
        || key.contains('\0')
    {
        return Err(DomainError::validation(
            "INVALID_STORAGE_KEY",
            format!("Invalid object storage key '{key}'."),
        ));
    }

    let mut segments = Vec::new();
    for seg in key.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." || seg.contains(':') {
            return Err(DomainError::validation(
                "INVALID_STORAGE_KEY",
                format!("Object storage key '{key}' contains forbidden path segment."),
            ));
        }
        segments.push(seg);
    }

    // Secondary defense using std::path::Component verification.
    for comp in Path::new(key).components() {
        if !matches!(comp, Component::Normal(_)) {
            return Err(DomainError::validation(
                "INVALID_STORAGE_KEY",
                format!("Object storage key '{key}' contains non-normal path component."),
            ));
        }
    }

    Ok(segments)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn parses_s3_url_style_variants() {
        assert_eq!(
            "virtual_host".parse::<S3UrlStyle>().unwrap(),
            S3UrlStyle::VirtualHost
        );
        assert_eq!(
            "vhost".parse::<S3UrlStyle>().unwrap(),
            S3UrlStyle::VirtualHost
        );
        assert_eq!("path".parse::<S3UrlStyle>().unwrap(), S3UrlStyle::Path);
        assert_eq!(
            "path-style".parse::<S3UrlStyle>().unwrap(),
            S3UrlStyle::Path
        );
        assert!("invalid".parse::<S3UrlStyle>().is_err());
    }

    #[test]
    fn build_storage_wires_local_and_s3_backends() {
        let dir = TempDir::new().unwrap();
        let local = build_storage(&StorageConfig::Local {
            root_dir: dir.path().to_path_buf(),
        })
        .unwrap();
        assert_eq!(local.backend_name(), "local");

        let s3 = build_storage(&StorageConfig::S3(S3StorageConfig {
            endpoint: "https://oss-cn-hangzhou.aliyuncs.com".to_string(),
            region: "cn-hangzhou".to_string(),
            bucket: "acme".to_string(),
            access_key_id: "AK".to_string(),
            secret_access_key: "SK".to_string(),
            url_style: S3UrlStyle::VirtualHost,
            key_prefix: None,
            public_base_url: None,
        }))
        .unwrap();
        assert_eq!(s3.backend_name(), "s3");
    }

    #[test]
    fn debug_redacts_secret_access_key() {
        let cfg = S3StorageConfig {
            endpoint: "https://s3.amazonaws.com".into(),
            region: "us-east-1".into(),
            bucket: "b".into(),
            access_key_id: "AKIA".into(),
            secret_access_key: "SUPER_SECRET_VALUE".into(),
            url_style: S3UrlStyle::VirtualHost,
            key_prefix: None,
            public_base_url: None,
        };
        let rendered = format!("{cfg:?}");
        assert!(!rendered.contains("SUPER_SECRET_VALUE"));
        assert!(rendered.contains("[REDACTED]"));
    }
}
