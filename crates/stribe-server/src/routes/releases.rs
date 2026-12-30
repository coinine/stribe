//! `routes::releases`: Streaming package upload (zero full-file RAM buffering) and release CRUD.
//!
//! Single responsibility: stream multipart `.apk`/`.ipa`/`.hap` uploads to a temporary file
//! while hashing SHA-256 on the fly, then hand off to `ReleaseService`.

use axum::Json;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum_extra::extract::CookieJar;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use stribe_core::{DomainError, Platform, Release, services::UploadReleaseInput};
use tokio::io::AsyncWriteExt;

use crate::error::ApiError;
use crate::middleware::{extract_client_ip, require_auth};
use crate::state::AppState;
use crate::urls::{InstallUrls, build_install_urls};

#[derive(Deserialize)]
pub struct ListReleasesQuery {
    pub channel: Option<String>,
    pub platform: Option<String>,
    #[serde(default)]
    pub include_disabled: bool,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Serialize)]
pub struct ReleasesListResponse {
    pub releases: Vec<Release>,
}

pub async fn list_releases(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(slug): Path<String>,
    Query(q): Query<ListReleasesQuery>,
) -> Result<Json<ReleasesListResponse>, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::GET).await?;
    let platform = match q.platform.as_deref().filter(|s| !s.is_empty()) {
        Some(p) => Some(p.parse::<Platform>()?),
        None => None,
    };
    let releases = state
        .services
        .releases
        .list_releases(
            &actor,
            &slug,
            q.channel.as_deref(),
            platform,
            q.include_disabled,
            q.limit.unwrap_or(50),
            q.offset.unwrap_or(0),
        )
        .await?;
    Ok(Json(ReleasesListResponse { releases }))
}

#[derive(Serialize)]
pub struct ReleaseWithUrlsResponse {
    pub release: Release,
    pub install_urls: InstallUrls,
}

pub async fn upload_release(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(slug): Path<String>,
    mut multipart: Multipart,
) -> Result<(StatusCode, Json<ReleaseWithUrlsResponse>), ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::POST).await?;
    let ip = extract_client_ip(&headers);

    let mut channel_slug: Option<String> = None;
    let mut platform_override: Option<Platform> = None;
    let mut changelog = String::new();
    let mut temp_file: Option<tempfile::NamedTempFile> = None;
    let mut original_file_name: Option<String> = None;
    let mut total_size: i64 = 0;
    let mut sha256_hex: Option<String> = None;

    while let Some(mut field) = multipart.next_field().await.map_err(|e| {
        ApiError(DomainError::validation(
            "MULTIPART_ERROR",
            format!("Failed to read multipart upload: {e}"),
        ))
    })? {
        let field_name = field.name().unwrap_or_default().to_string();
        match field_name.as_str() {
            "channel" | "channel_slug" => {
                let text = field.text().await.map_err(|e| {
                    ApiError(DomainError::validation(
                        "INVALID_FIELD",
                        format!("Invalid channel field: {e}"),
                    ))
                })?;
                if !text.trim().is_empty() {
                    channel_slug = Some(text.trim().to_string());
                }
            }
            "platform" => {
                let text = field.text().await.map_err(|e| {
                    ApiError(DomainError::validation(
                        "INVALID_FIELD",
                        format!("Invalid platform field: {e}"),
                    ))
                })?;
                if !text.trim().is_empty() {
                    platform_override = Some(text.trim().parse::<Platform>()?);
                }
            }
            "changelog" | "notes" => {
                changelog = field.text().await.map_err(|e| {
                    ApiError(DomainError::validation(
                        "INVALID_FIELD",
                        format!("Invalid changelog field: {e}"),
                    ))
                })?;
            }
            "file" | "package" => {
                let fname = field
                    .file_name()
                    .map(ToString::to_string)
                    .unwrap_or_else(|| "package.apk".to_string());
                original_file_name = Some(fname);

                let named = tempfile::NamedTempFile::new().map_err(|e| {
                    ApiError(DomainError::internal(format!(
                        "Failed to create temporary upload file: {e}"
                    )))
                })?;
                let mut async_file = tokio::fs::File::from_std(named.reopen().map_err(|e| {
                    ApiError(DomainError::internal(format!(
                        "Failed to reopen temporary upload file: {e}"
                    )))
                })?);

                let mut hasher = Sha256::new();
                let mut size: usize = 0;
                while let Some(chunk) = field.chunk().await.map_err(|e| {
                    ApiError(DomainError::validation(
                        "UPLOAD_STREAM_ERROR",
                        format!("Interrupted while streaming package upload: {e}"),
                    ))
                })? {
                    size += chunk.len();
                    if size > state.config.max_upload_bytes {
                        return Err(ApiError(DomainError::validation(
                            "FILE_TOO_LARGE",
                            format!(
                                "Package exceeds maximum allowed size of {} MB.",
                                state.config.max_upload_bytes / (1024 * 1024)
                            ),
                        )));
                    }
                    hasher.update(&chunk);
                    async_file.write_all(&chunk).await.map_err(|e| {
                        ApiError(DomainError::internal(format!(
                            "Failed writing temporary upload file: {e}"
                        )))
                    })?;
                }
                async_file.flush().await.map_err(|e| {
                    ApiError(DomainError::internal(format!(
                        "Failed flushing temporary upload file: {e}"
                    )))
                })?;
                if size == 0 {
                    return Err(ApiError(DomainError::validation(
                        "EMPTY_FILE",
                        "Uploaded package file is empty.",
                    )));
                }
                total_size = size as i64;
                sha256_hex = Some(hex::encode(hasher.finalize()));
                temp_file = Some(named);
            }
            _ => {}
        }
    }

    let named = temp_file.ok_or_else(|| {
        ApiError(DomainError::validation_with_hint(
            "FILE_REQUIRED",
            "No package file provided in multipart field 'file'.",
            "Send multipart/form-data with field name 'file' containing an .apk, .ipa, or .hap package.",
        ))
    })?;
    let fname = original_file_name.unwrap_or_else(|| "package.apk".to_string());
    let digest = sha256_hex.unwrap_or_default();

    let release = state
        .services
        .releases
        .upload_from_file(
            &actor,
            UploadReleaseInput {
                app_slug: &slug,
                channel_slug: channel_slug.as_deref(),
                platform_override,
                changelog,
                file_path: named.path(),
                original_file_name: &fname,
                file_size: total_size,
                sha256: digest,
                ip_address: ip,
            },
        )
        .await?;

    let install_urls = build_install_urls(&state.config.public_url, &slug, &release);
    Ok((
        StatusCode::CREATED,
        Json(ReleaseWithUrlsResponse {
            release,
            install_urls,
        }),
    ))
}

pub async fn get_release(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(id): Path<String>,
) -> Result<Json<ReleaseWithUrlsResponse>, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::GET).await?;
    let release = state.services.releases.get_release(&actor, &id).await?;
    let app = state
        .services
        .apps
        .get_app_by_id(&actor, &release.app_id)
        .await?;
    let install_urls = build_install_urls(&state.config.public_url, &app.slug, &release);
    Ok(Json(ReleaseWithUrlsResponse {
        release,
        install_urls,
    }))
}

#[derive(Deserialize)]
pub struct UpdateReleaseRequest {
    pub changelog: Option<String>,
    pub is_enabled: Option<bool>,
}

#[derive(Serialize)]
pub struct SingleReleaseResponse {
    pub release: Release,
}

pub async fn update_release(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(id): Path<String>,
    Json(req): Json<UpdateReleaseRequest>,
) -> Result<Json<SingleReleaseResponse>, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::PATCH).await?;
    let release = state
        .services
        .releases
        .update_release(&actor, &id, req.changelog, req.is_enabled)
        .await?;
    Ok(Json(SingleReleaseResponse { release }))
}

pub async fn delete_release(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::DELETE).await?;
    state.services.releases.delete_release(&actor, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}
