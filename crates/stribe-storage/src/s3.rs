//! `s3`: Production S3-compatible [`stribe_core::ObjectStorage`] adapter (OSS/COS/MinIO/R2/AWS).
//!
//! Single responsibility: perform streaming S3 HTTP operations (`PUT`, `GET`, `HEAD`, `DELETE`)
//! and generate SigV4 presigned URLs supporting `VirtualHost` and `Path` URL styles plus optional CDN override.

use crate::sigv4::{
    EMPTY_PAYLOAD_SHA256, SigV4Credentials, UNSIGNED_PAYLOAD, aws_uri_encode_component,
    aws_uri_encode_path, presign_url, sha256_hex, sign_headers,
};
use crate::{S3StorageConfig, S3UrlStyle, validate_object_key};
use async_trait::async_trait;
use bytes::Bytes;
use chrono::{DateTime, Utc};
use futures::{StreamExt, TryStreamExt};
use http::header::{AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE, ETAG, HOST};
use http::{HeaderMap, HeaderValue, StatusCode};
use std::path::Path;
use std::time::Duration;
use stribe_core::{ByteStream, DomainError, DomainResult, ObjectStorage, StoredObjectMeta};
use tokio_util::io::ReaderStream;
use url::Url;

const STREAM_CHUNK_BYTES: usize = 64 * 1024;
const MAX_ERROR_BODY_BYTES: usize = 2048;

#[derive(Debug, Clone)]
struct ParsedEndpoint {
    scheme: String,
    host: String,
    port: Option<u16>,
    base_path: String,
}

impl ParsedEndpoint {
    fn parse(raw: &str, label: &str) -> DomainResult<Self> {
        let trimmed = raw.trim();
        let parsed = Url::parse(trimmed).map_err(|e| {
            DomainError::validation(
                "INVALID_STORAGE_CONFIG",
                format!("Invalid {label} URL '{trimmed}': {e}"),
            )
        })?;
        let scheme = parsed.scheme().to_ascii_lowercase();
        if scheme != "http" && scheme != "https" {
            return Err(DomainError::validation(
                "INVALID_STORAGE_CONFIG",
                format!("{label} URL must use http or https scheme."),
            ));
        }
        let host = parsed
            .host_str()
            .filter(|h| !h.is_empty())
            .ok_or_else(|| {
                DomainError::validation(
                    "INVALID_STORAGE_CONFIG",
                    format!("{label} URL is missing a hostname."),
                )
            })?
            .to_string();
        let port = parsed.port();
        let base_path = parsed.path().trim_end_matches('/').to_string();
        Ok(Self {
            scheme,
            host,
            port,
            base_path,
        })
    }

    fn host_header(&self, virtual_bucket: Option<&str>) -> String {
        let hostname = match virtual_bucket {
            Some(bucket) => format!("{bucket}.{}", self.host),
            None => self.host.clone(),
        };
        match self.port {
            Some(p) => format!("{hostname}:{p}"),
            None => hostname,
        }
    }
}

/// Target URL components resolved for an S3 object operation or presigned URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResolvedObjectTarget {
    pub scheme: String,
    pub host_header: String,
    pub canonical_uri: String,
    pub full_url: String,
}

/// S3-compatible object storage adapter implementing [`ObjectStorage`].
#[derive(Clone)]
pub struct S3Storage {
    client: reqwest::Client,
    config: S3StorageConfig,
    endpoint: ParsedEndpoint,
    public_base: Option<ParsedEndpoint>,
    normalized_prefix: String,
}

impl std::fmt::Debug for S3Storage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("S3Storage")
            .field("endpoint", &self.config.endpoint)
            .field("region", &self.config.region)
            .field("bucket", &self.config.bucket)
            .field("url_style", &self.config.url_style)
            .field("key_prefix", &self.normalized_prefix)
            .field("public_base_url", &self.config.public_base_url)
            .finish()
    }
}

impl S3Storage {
    /// Validate configuration and build a reusable rustls-backed S3 client.
    pub fn new(config: S3StorageConfig) -> DomainResult<Self> {
        if config.bucket.trim().is_empty() {
            return Err(DomainError::validation(
                "INVALID_STORAGE_CONFIG",
                "S3 bucket name cannot be empty.",
            ));
        }
        if config.region.trim().is_empty() {
            return Err(DomainError::validation(
                "INVALID_STORAGE_CONFIG",
                "S3 region cannot be empty.",
            ));
        }
        if config.access_key_id.trim().is_empty() || config.secret_access_key.is_empty() {
            return Err(DomainError::validation(
                "INVALID_STORAGE_CONFIG",
                "S3 access_key_id and secret_access_key are required.",
            ));
        }

        let endpoint = ParsedEndpoint::parse(&config.endpoint, "S3 endpoint")?;
        let public_base = match config
            .public_base_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(url) => Some(ParsedEndpoint::parse(url, "S3 public_base_url")?),
            None => None,
        };

        let normalized_prefix = normalize_prefix(config.key_prefix.as_deref())?;

        let mut client_builder = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .pool_idle_timeout(Duration::from_secs(90));
        if is_loopback_host(&endpoint.host) {
            client_builder = client_builder.no_proxy();
        }
        let client = client_builder.build().map_err(|e| {
            DomainError::storage(format!("Failed to initialize S3 HTTP client: {e}"))
        })?;

        Ok(Self {
            client,
            config,
            endpoint,
            public_base,
            normalized_prefix,
        })
    }

    fn credentials(&self) -> SigV4Credentials<'_> {
        SigV4Credentials {
            access_key_id: self.config.access_key_id.trim(),
            secret_access_key: &self.config.secret_access_key,
            region: self.config.region.trim(),
            service: "s3",
        }
    }

    fn prefixed_key(&self, key: &str) -> DomainResult<String> {
        let segments = validate_object_key(key)?;
        let clean = segments.join("/");
        if self.normalized_prefix.is_empty() {
            Ok(clean)
        } else {
            Ok(format!("{}/{clean}", self.normalized_prefix))
        }
    }

    /// Build the canonical S3 API endpoint target for backend HTTP calls.
    pub(crate) fn resolve_api_target(&self, key: &str) -> DomainResult<ResolvedObjectTarget> {
        let full_key = self.prefixed_key(key)?;
        let encoded_key = aws_uri_encode_path(&full_key);
        let bucket = self.config.bucket.trim();

        let (host_header, canonical_uri) = match self.config.url_style {
            S3UrlStyle::VirtualHost => {
                let host = self.endpoint.host_header(Some(bucket));
                let uri = join_uri_path(&self.endpoint.base_path, &encoded_key);
                (host, uri)
            }
            S3UrlStyle::Path => {
                let host = self.endpoint.host_header(None);
                let bucket_seg = format!("/{}", aws_uri_encode_component(bucket));
                let with_bucket = join_uri_path(&self.endpoint.base_path, &bucket_seg);
                let uri = join_uri_path(&with_bucket, &encoded_key);
                (host, uri)
            }
        };

        let full_url = format!("{}://{host_header}{canonical_uri}", self.endpoint.scheme);
        Ok(ResolvedObjectTarget {
            scheme: self.endpoint.scheme.clone(),
            host_header,
            canonical_uri,
            full_url,
        })
    }

    /// Build the public download target (uses `public_base_url` override when configured).
    pub(crate) fn resolve_download_target(&self, key: &str) -> DomainResult<ResolvedObjectTarget> {
        if let Some(public) = &self.public_base {
            let full_key = self.prefixed_key(key)?;
            let encoded_key = aws_uri_encode_path(&full_key);
            let host_header = public.host_header(None);
            let canonical_uri = join_uri_path(&public.base_path, &encoded_key);
            let full_url = format!("{}://{host_header}{canonical_uri}", public.scheme);
            Ok(ResolvedObjectTarget {
                scheme: public.scheme.clone(),
                host_header,
                canonical_uri,
                full_url,
            })
        } else {
            self.resolve_api_target(key)
        }
    }

    /// Deterministic presign helper (exposed internally for unit testing with fixed timestamps).
    pub(crate) fn presign_get_at(
        &self,
        key: &str,
        expires_in: Duration,
        download_file_name: Option<&str>,
        now: DateTime<Utc>,
    ) -> DomainResult<String> {
        let target = self.resolve_download_target(key)?;
        let disposition = download_file_name.map(build_content_disposition);
        let mut extra_query: Vec<(&str, &str)> = Vec::new();
        if let Some(ref disp) = disposition {
            extra_query.push(("response-content-disposition", disp.as_str()));
        }

        Ok(presign_url(
            &self.credentials(),
            &target.scheme,
            &target.host_header,
            "GET",
            &target.canonical_uri,
            &extra_query,
            expires_in.as_secs(),
            now,
        ))
    }

    /// Deterministic presign PUT helper (exposed internally for unit testing with fixed timestamps).
    pub(crate) fn presign_put_at(
        &self,
        key: &str,
        expires_in: Duration,
        now: DateTime<Utc>,
    ) -> DomainResult<String> {
        let target = self.resolve_api_target(key)?;
        Ok(presign_url(
            &self.credentials(),
            &target.scheme,
            &target.host_header,
            "PUT",
            &target.canonical_uri,
            &[],
            expires_in.as_secs(),
            now,
        ))
    }

    fn build_signed_headers(
        &self,
        method: &str,
        target: &ResolvedObjectTarget,
        content_type: Option<&str>,
        payload_hash: &str,
    ) -> DomainResult<HeaderMap> {
        let mut extra = vec![("host", target.host_header.as_str())];
        if let Some(ct) = content_type {
            extra.push(("content-type", ct));
        }
        let signed = sign_headers(
            &self.credentials(),
            method,
            &target.canonical_uri,
            &[],
            &extra,
            payload_hash,
            Utc::now(),
        );

        let mut map = HeaderMap::new();
        map.insert(HOST, header_val(&target.host_header, "host")?);
        map.insert("x-amz-date", header_val(&signed.amz_date, "x-amz-date")?);
        map.insert(
            "x-amz-content-sha256",
            header_val(&signed.payload_hash, "x-amz-content-sha256")?,
        );
        map.insert(
            AUTHORIZATION,
            header_val(&signed.authorization, "authorization")?,
        );
        if let Some(ct) = content_type {
            map.insert(CONTENT_TYPE, header_val(ct, "content-type")?);
        }
        Ok(map)
    }
}

#[async_trait]
impl ObjectStorage for S3Storage {
    fn backend_name(&self) -> &'static str {
        "s3"
    }

    async fn put_file(&self, key: &str, file_path: &Path, content_type: &str) -> DomainResult<()> {
        let target = self.resolve_api_target(key)?;
        let file = tokio::fs::File::open(file_path).await.map_err(|e| {
            DomainError::storage(format!(
                "Failed to open local file '{}' for S3 upload: {e}",
                file_path.display()
            ))
        })?;
        let file_len = file
            .metadata()
            .await
            .map_err(|e| DomainError::storage(format!("Failed to stat upload file: {e}")))?
            .len();

        let mut headers =
            self.build_signed_headers("PUT", &target, Some(content_type), UNSIGNED_PAYLOAD)?;
        headers.insert(CONTENT_LENGTH, HeaderValue::from(file_len));

        let stream = ReaderStream::with_capacity(file, STREAM_CHUNK_BYTES);
        let body = reqwest::Body::wrap_stream(stream);

        let resp = self
            .client
            .put(&target.full_url)
            .headers(headers)
            .body(body)
            .send()
            .await
            .map_err(|e| DomainError::storage(format!("S3 PUT file request failed: {e}")))?;

        ensure_success("PUT", key, resp).await
    }

    async fn put_bytes(&self, key: &str, data: Bytes, content_type: &str) -> DomainResult<()> {
        let target = self.resolve_api_target(key)?;
        let payload_hash = sha256_hex(&data);
        let mut headers =
            self.build_signed_headers("PUT", &target, Some(content_type), &payload_hash)?;
        headers.insert(CONTENT_LENGTH, HeaderValue::from(data.len() as u64));

        let resp = self
            .client
            .put(&target.full_url)
            .headers(headers)
            .body(data)
            .send()
            .await
            .map_err(|e| DomainError::storage(format!("S3 PUT bytes request failed: {e}")))?;

        ensure_success("PUT", key, resp).await
    }

    async fn get_stream(&self, key: &str) -> DomainResult<(ByteStream, StoredObjectMeta)> {
        let target = self.resolve_api_target(key)?;
        let headers = self.build_signed_headers("GET", &target, None, EMPTY_PAYLOAD_SHA256)?;

        let resp = self
            .client
            .get(&target.full_url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| DomainError::storage(format!("S3 GET stream request failed: {e}")))?;

        if resp.status() == StatusCode::NOT_FOUND {
            return Err(DomainError::not_found(
                "OBJECT_NOT_FOUND",
                format!("Object '{key}' not found in S3 storage."),
            ));
        }
        if !resp.status().is_success() {
            return Err(read_error_response("GET", key, resp).await);
        }

        let meta = extract_object_meta(resp.headers());
        let stream = resp
            .bytes_stream()
            .map_err(|e| DomainError::storage(format!("S3 download stream error: {e}")))
            .boxed();
        Ok((stream, meta))
    }

    async fn get_bytes(&self, key: &str) -> DomainResult<(Bytes, StoredObjectMeta)> {
        let target = self.resolve_api_target(key)?;
        let headers = self.build_signed_headers("GET", &target, None, EMPTY_PAYLOAD_SHA256)?;

        let resp = self
            .client
            .get(&target.full_url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| DomainError::storage(format!("S3 GET bytes request failed: {e}")))?;

        if resp.status() == StatusCode::NOT_FOUND {
            return Err(DomainError::not_found(
                "OBJECT_NOT_FOUND",
                format!("Object '{key}' not found in S3 storage."),
            ));
        }
        if !resp.status().is_success() {
            return Err(read_error_response("GET", key, resp).await);
        }

        let mut meta = extract_object_meta(resp.headers());
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| DomainError::storage(format!("S3 GET body read failed: {e}")))?;
        if meta.size == 0 {
            meta.size = bytes.len() as u64;
        }
        Ok((bytes, meta))
    }

    async fn head(&self, key: &str) -> DomainResult<Option<StoredObjectMeta>> {
        let target = self.resolve_api_target(key)?;
        let headers = self.build_signed_headers("HEAD", &target, None, EMPTY_PAYLOAD_SHA256)?;

        let resp = self
            .client
            .head(&target.full_url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| DomainError::storage(format!("S3 HEAD request failed: {e}")))?;

        if resp.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !resp.status().is_success() {
            return Err(read_error_response("HEAD", key, resp).await);
        }
        Ok(Some(extract_object_meta(resp.headers())))
    }

    async fn delete(&self, key: &str) -> DomainResult<()> {
        let target = self.resolve_api_target(key)?;
        let headers = self.build_signed_headers("DELETE", &target, None, EMPTY_PAYLOAD_SHA256)?;

        let resp = self
            .client
            .delete(&target.full_url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| DomainError::storage(format!("S3 DELETE request failed: {e}")))?;

        if resp.status() == StatusCode::NOT_FOUND || resp.status().is_success() {
            return Ok(());
        }
        Err(read_error_response("DELETE", key, resp).await)
    }

    async fn presign_get(
        &self,
        key: &str,
        expires_in: Duration,
        download_file_name: Option<&str>,
    ) -> DomainResult<Option<String>> {
        let url = self.presign_get_at(key, expires_in, download_file_name, Utc::now())?;
        Ok(Some(url))
    }

    async fn presign_put(
        &self,
        key: &str,
        _content_type: &str,
        expires_in: Duration,
    ) -> DomainResult<Option<String>> {
        let url = self.presign_put_at(key, expires_in, Utc::now())?;
        Ok(Some(url))
    }
}

fn is_loopback_host(host: &str) -> bool {
    let lower = host
        .trim_matches(|c| c == '[' || c == ']')
        .to_ascii_lowercase();
    lower == "localhost" || lower == "127.0.0.1" || lower == "::1"
}

fn normalize_prefix(raw: Option<&str>) -> DomainResult<String> {
    let Some(trimmed) = raw
        .map(|s| s.trim().trim_matches('/'))
        .filter(|s| !s.is_empty())
    else {
        return Ok(String::new());
    };
    let segments = validate_object_key(trimmed)?;
    Ok(segments.join("/"))
}

fn join_uri_path(base: &str, suffix: &str) -> String {
    let b = base.trim_end_matches('/');
    let s = suffix.trim_start_matches('/');
    if b.is_empty() {
        format!("/{s}")
    } else if s.is_empty() {
        b.to_string()
    } else {
        format!("{b}/{s}")
    }
}

fn build_content_disposition(file_name: &str) -> String {
    let sanitized: String = file_name
        .chars()
        .filter(|c| !c.is_control() && *c != '"' && *c != '\\' && *c != '/' && *c != ';')
        .collect();
    let final_name = if sanitized.trim().is_empty() {
        "download"
    } else {
        sanitized.trim()
    };
    format!("attachment; filename=\"{final_name}\"")
}

fn extract_object_meta(headers: &HeaderMap) -> StoredObjectMeta {
    let size = headers
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let content_type = headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(ToString::to_string);
    let etag = headers
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim_matches('"').to_string());
    StoredObjectMeta {
        size,
        content_type,
        etag,
    }
}

fn header_val(value: &str, name: &str) -> DomainResult<HeaderValue> {
    HeaderValue::from_str(value)
        .map_err(|e| DomainError::storage(format!("Invalid HTTP header '{name}': {e}")))
}

async fn ensure_success(method: &str, key: &str, resp: reqwest::Response) -> DomainResult<()> {
    if resp.status().is_success() {
        return Ok(());
    }
    Err(read_error_response(method, key, resp).await)
}

async fn read_error_response(method: &str, key: &str, resp: reqwest::Response) -> DomainError {
    let status = resp.status();
    let snippet = match resp.bytes().await {
        Ok(b) => {
            let take = b.len().min(MAX_ERROR_BODY_BYTES);
            String::from_utf8_lossy(&b[..take]).trim().to_string()
        }
        Err(_) => String::new(),
    };
    if snippet.is_empty() {
        DomainError::storage(format!("S3 {method} '{key}' failed with HTTP {status}."))
    } else {
        DomainError::storage(format!(
            "S3 {method} '{key}' failed with HTTP {status}: {snippet}"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::body::Body;
    use axum::extract::State;
    use axum::http::{Method, Request, Response};
    use chrono::TimeZone;
    use std::collections::HashMap;
    use std::io::Write;
    use std::sync::Arc;
    use tempfile::NamedTempFile;
    use tokio::net::TcpListener;
    use tokio::sync::RwLock;

    fn sample_config(endpoint: &str, bucket: &str, url_style: S3UrlStyle) -> S3StorageConfig {
        S3StorageConfig {
            endpoint: endpoint.to_string(),
            region: "cn-hangzhou".to_string(),
            bucket: bucket.to_string(),
            access_key_id: "AKIA_TEST_KEY".to_string(),
            secret_access_key: "SECRET_TEST_VALUE".to_string(),
            url_style,
            key_prefix: Some("stribe".to_string()),
            public_base_url: None,
        }
    }

    #[test]
    fn resolves_virtual_host_and_path_urls_for_oss_cos_and_minio() {
        // Aliyun OSS VirtualHost
        let oss = S3Storage::new(sample_config(
            "https://oss-cn-hangzhou.aliyuncs.com",
            "acme-builds",
            S3UrlStyle::VirtualHost,
        ))
        .unwrap();
        let target = oss
            .resolve_api_target("apps/a1/android/r1/app.apk")
            .unwrap();
        assert_eq!(
            target.host_header,
            "acme-builds.oss-cn-hangzhou.aliyuncs.com"
        );
        assert_eq!(
            target.full_url,
            "https://acme-builds.oss-cn-hangzhou.aliyuncs.com/stribe/apps/a1/android/r1/app.apk"
        );

        // Tencent COS VirtualHost
        let cos = S3Storage::new(sample_config(
            "https://cos.ap-shanghai.myqcloud.com",
            "stribe-1250000000",
            S3UrlStyle::VirtualHost,
        ))
        .unwrap();
        let cos_target = cos.resolve_api_target("apps/a1/ios/r2/app.ipa").unwrap();
        assert_eq!(
            cos_target.full_url,
            "https://stribe-1250000000.cos.ap-shanghai.myqcloud.com/stribe/apps/a1/ios/r2/app.ipa"
        );

        // MinIO Path style
        let minio = S3Storage::new(sample_config(
            "http://127.0.0.1:9000",
            "stribe-bucket",
            S3UrlStyle::Path,
        ))
        .unwrap();
        let minio_target = minio
            .resolve_api_target("apps/a1/harmony/r3/entry.hap")
            .unwrap();
        assert_eq!(minio_target.host_header, "127.0.0.1:9000");
        assert_eq!(
            minio_target.full_url,
            "http://127.0.0.1:9000/stribe-bucket/stribe/apps/a1/harmony/r3/entry.hap"
        );
    }

    #[test]
    fn generates_presigned_get_and_put_urls_with_cdn_override_and_disposition() {
        let mut cfg = sample_config(
            "https://oss-cn-hangzhou-internal.aliyuncs.com",
            "acme-builds",
            S3UrlStyle::VirtualHost,
        );
        cfg.public_base_url = Some("https://cdn.acme.internal".to_string());
        let s3 = S3Storage::new(cfg).unwrap();
        let now = Utc.with_ymd_and_hms(2026, 6, 15, 10, 30, 0).unwrap();

        let get_url = s3
            .presign_get_at(
                "apps/1/android/2/Acme App.apk",
                Duration::from_secs(900),
                Some("Acme App.apk"),
                now,
            )
            .unwrap();
        let parsed_get = Url::parse(&get_url).unwrap();
        assert_eq!(parsed_get.host_str(), Some("cdn.acme.internal"));
        assert_eq!(parsed_get.path(), "/stribe/apps/1/android/2/Acme%20App.apk");
        let q: HashMap<String, String> = parsed_get.query_pairs().into_owned().collect();
        assert_eq!(
            q.get("X-Amz-Algorithm").map(String::as_str),
            Some("AWS4-HMAC-SHA256")
        );
        assert_eq!(
            q.get("X-Amz-Date").map(String::as_str),
            Some("20260615T103000Z")
        );
        assert_eq!(q.get("X-Amz-Expires").map(String::as_str), Some("900"));
        assert_eq!(
            q.get("X-Amz-SignedHeaders").map(String::as_str),
            Some("host")
        );
        assert_eq!(
            q.get("response-content-disposition").map(String::as_str),
            Some("attachment; filename=\"Acme App.apk\"")
        );
        assert_eq!(q.get("X-Amz-Signature").map(String::len), Some(64));

        // Presigned PUT always targets the API endpoint, not the read CDN.
        let put_url = s3
            .presign_put_at("apps/1/ios/3/build.ipa", Duration::from_secs(300), now)
            .unwrap();
        let parsed_put = Url::parse(&put_url).unwrap();
        assert_eq!(
            parsed_put.host_str(),
            Some("acme-builds.oss-cn-hangzhou-internal.aliyuncs.com")
        );
        let pq: HashMap<String, String> = parsed_put.query_pairs().into_owned().collect();
        assert_eq!(
            pq.get("X-Amz-SignedHeaders").map(String::as_str),
            Some("host")
        );
        assert_eq!(pq.get("X-Amz-Expires").map(String::as_str), Some("300"));
        assert_eq!(pq.get("X-Amz-Signature").map(String::len), Some(64));
    }

    #[derive(Clone)]
    struct MockStoredObject {
        data: Bytes,
        content_type: String,
        etag: String,
    }

    #[derive(Clone, Default)]
    struct MockS3State {
        objects: Arc<RwLock<HashMap<String, MockStoredObject>>>,
        last_auth_headers: Arc<RwLock<Vec<String>>>,
    }

    async fn mock_s3_handler(
        State(state): State<MockS3State>,
        req: Request<Body>,
    ) -> Response<Body> {
        let method = req.method().clone();
        let path = req.uri().path().to_string();
        let auth = req
            .headers()
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let content_type = req
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("application/octet-stream")
            .to_string();

        // Verify every request carries a SigV4 Authorization header and x-amz-date.
        if !auth.starts_with("AWS4-HMAC-SHA256 ") || !req.headers().contains_key("x-amz-date") {
            return Response::builder()
                .status(StatusCode::FORBIDDEN)
                .body(Body::from("Missing SigV4 auth"))
                .unwrap();
        }
        state.last_auth_headers.write().await.push(auth);

        match method {
            Method::PUT => {
                let body = axum::body::to_bytes(req.into_body(), 10 * 1024 * 1024)
                    .await
                    .unwrap();
                let etag = format!("\"{}\"", sha256_hex(&body));
                state.objects.write().await.insert(
                    path,
                    MockStoredObject {
                        data: body,
                        content_type,
                        etag: etag.clone(),
                    },
                );
                Response::builder()
                    .status(StatusCode::OK)
                    .header(ETAG, etag)
                    .body(Body::empty())
                    .unwrap()
            }
            Method::GET => {
                let guard = state.objects.read().await;
                if let Some(obj) = guard.get(&path) {
                    Response::builder()
                        .status(StatusCode::OK)
                        .header(CONTENT_TYPE, &obj.content_type)
                        .header(CONTENT_LENGTH, obj.data.len())
                        .header(ETAG, &obj.etag)
                        .body(Body::from(obj.data.clone()))
                        .unwrap()
                } else {
                    Response::builder()
                        .status(StatusCode::NOT_FOUND)
                        .body(Body::from("NoSuchKey"))
                        .unwrap()
                }
            }
            Method::HEAD => {
                let guard = state.objects.read().await;
                if let Some(obj) = guard.get(&path) {
                    Response::builder()
                        .status(StatusCode::OK)
                        .header(CONTENT_TYPE, &obj.content_type)
                        .header(CONTENT_LENGTH, obj.data.len())
                        .header(ETAG, &obj.etag)
                        .body(Body::empty())
                        .unwrap()
                } else {
                    Response::builder()
                        .status(StatusCode::NOT_FOUND)
                        .body(Body::empty())
                        .unwrap()
                }
            }
            Method::DELETE => {
                state.objects.write().await.remove(&path);
                Response::builder()
                    .status(StatusCode::NO_CONTENT)
                    .body(Body::empty())
                    .unwrap()
            }
            _ => Response::builder()
                .status(StatusCode::METHOD_NOT_ALLOWED)
                .body(Body::empty())
                .unwrap(),
        }
    }

    #[tokio::test]
    async fn s3_storage_executes_real_http_put_get_head_delete_against_mock_axum_server() {
        let state = MockS3State::default();
        let app = Router::new()
            .fallback(mock_s3_handler)
            .with_state(state.clone());

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server_handle = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let s3 = S3Storage::new(S3StorageConfig {
            endpoint: format!("http://{addr}"),
            region: "us-east-1".to_string(),
            bucket: "stribe-test".to_string(),
            access_key_id: "AKIA_MOCK".to_string(),
            secret_access_key: "SECRET_MOCK".to_string(),
            url_style: S3UrlStyle::Path,
            key_prefix: Some("env/prod".to_string()),
            public_base_url: None,
        })
        .unwrap();

        assert_eq!(s3.backend_name(), "s3");

        // 1. put_bytes + head + get_bytes
        let icon_key = "apps/app-1/icons/rel-1.png";
        s3.put_bytes(icon_key, Bytes::from_static(b"PNGDATA123"), "image/png")
            .await
            .unwrap();

        let head_meta = s3.head(icon_key).await.unwrap().expect("object must exist");
        assert_eq!(head_meta.size, 10);
        assert_eq!(head_meta.content_type.as_deref(), Some("image/png"));
        assert!(head_meta.etag.is_some());

        let (fetched, _) = s3.get_bytes(icon_key).await.unwrap();
        assert_eq!(&fetched[..], b"PNGDATA123");

        // 2. streaming put_file + get_stream
        let mut tmp = NamedTempFile::new().unwrap();
        let big_payload = vec![0x5Au8; 150_000];
        tmp.write_all(&big_payload).unwrap();
        let apk_key = "apps/app-1/android/rel-1/demo.apk";
        s3.put_file(
            apk_key,
            tmp.path(),
            "application/vnd.android.package-archive",
        )
        .await
        .unwrap();

        let (stream, meta) = s3.get_stream(apk_key).await.unwrap();
        assert_eq!(meta.size, big_payload.len() as u64);
        let chunks: Vec<Bytes> = stream.try_collect().await.unwrap();
        let collected: Vec<u8> = chunks.into_iter().flat_map(|c| c.to_vec()).collect();
        assert_eq!(collected, big_payload);

        // 3. delete + verify 404 on head/get + idempotent second delete
        s3.delete(apk_key).await.unwrap();
        assert!(s3.head(apk_key).await.unwrap().is_none());
        let not_found_err = s3.get_bytes(apk_key).await.unwrap_err();
        assert_eq!(not_found_err.code(), "OBJECT_NOT_FOUND");
        s3.delete(apk_key).await.unwrap();

        // Confirm all S3 requests were SigV4-signed.
        assert!(state.last_auth_headers.read().await.len() >= 7);

        server_handle.abort();
    }
}
