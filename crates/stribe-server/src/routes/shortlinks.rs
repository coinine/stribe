//! `routes::shortlinks`: Short link management endpoints (`/api/v1/short-links/*`).

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum_extra::extract::CookieJar;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use stribe_core::{Platform, ShortLink, ShortLinkTargetType, services::CreateShortLinkInput};

use crate::error::ApiError;
use crate::middleware::require_auth;
use crate::state::AppState;
use crate::urls::build_short_link_url;

#[derive(Deserialize)]
pub struct ListShortLinksQuery {
    pub app_slug: Option<String>,
}

#[derive(Serialize)]
pub struct ShortLinksListResponse {
    pub short_links: Vec<ShortLink>,
}

pub async fn list_short_links(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Query(q): Query<ListShortLinksQuery>,
) -> Result<Json<ShortLinksListResponse>, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::GET).await?;
    let short_links = state
        .services
        .short_links
        .list_short_links(&actor, q.app_slug.as_deref())
        .await?;
    Ok(Json(ShortLinksListResponse { short_links }))
}

#[derive(Deserialize)]
pub struct CreateShortLinkRequest {
    pub app_slug: String,
    pub code: Option<String>,
    #[serde(default = "default_target_type")]
    pub target_type: ShortLinkTargetType,
    pub channel_slug: Option<String>,
    pub release_id: Option<String>,
    pub platform_filter: Option<Platform>,
    pub title: Option<String>,
    pub password: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
}

fn default_target_type() -> ShortLinkTargetType {
    ShortLinkTargetType::App
}

#[derive(Serialize)]
pub struct CreatedShortLinkResponse {
    pub short_link: ShortLink,
    pub url: String,
}

pub async fn create_short_link(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Json(req): Json<CreateShortLinkRequest>,
) -> Result<(StatusCode, Json<CreatedShortLinkResponse>), ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::POST).await?;
    let short_link = state
        .services
        .short_links
        .create_short_link(
            &actor,
            CreateShortLinkInput {
                app_slug: req.app_slug,
                code: req.code,
                target_type: req.target_type,
                channel_slug: req.channel_slug,
                release_id: req.release_id,
                platform_filter: req.platform_filter,
                title: req.title,
                password: req.password,
                expires_at: req.expires_at,
            },
        )
        .await?;
    let url = build_short_link_url(&state.config.public_url, &short_link.code);
    Ok((
        StatusCode::CREATED,
        Json(CreatedShortLinkResponse { short_link, url }),
    ))
}

#[derive(Deserialize)]
pub struct ToggleShortLinkRequest {
    pub is_active: bool,
}

#[derive(Serialize)]
pub struct SingleShortLinkResponse {
    pub short_link: ShortLink,
}

pub async fn toggle_short_link(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(id): Path<String>,
    Json(req): Json<ToggleShortLinkRequest>,
) -> Result<Json<SingleShortLinkResponse>, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::PATCH).await?;
    let short_link = state
        .services
        .short_links
        .toggle_active(&actor, &id, req.is_active)
        .await?;
    Ok(Json(SingleShortLinkResponse { short_link }))
}

pub async fn delete_short_link(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::DELETE).await?;
    state
        .services
        .short_links
        .delete_short_link(&actor, &id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
