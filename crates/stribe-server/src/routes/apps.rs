//! `routes::apps`: Overview, Applications, Channels, and App Member RBAC endpoints.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum_extra::extract::CookieJar;
use serde::{Deserialize, Serialize};
use stribe_core::{
    App, AppMemberDetail, AppRole, AppSummaryView, AppVisibility, Channel, PlatformLatestSummary,
    PlatformOverview, ShortLink,
    services::{CreateAppInput, UpdateAppInput},
};

use crate::error::ApiError;
use crate::middleware::{extract_client_ip, require_auth};
use crate::state::AppState;

pub async fn overview(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
) -> Result<Json<PlatformOverview>, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::GET).await?;
    let data = state.services.apps.platform_overview(&actor).await?;
    Ok(Json(data))
}

#[derive(Serialize)]
pub struct AppsListResponse {
    pub apps: Vec<AppSummaryView>,
}

pub async fn list_apps(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
) -> Result<Json<AppsListResponse>, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::GET).await?;
    let apps = state.services.apps.list_apps(&actor).await?;
    Ok(Json(AppsListResponse { apps }))
}

#[derive(Deserialize)]
pub struct CreateAppRequest {
    pub name: String,
    pub slug: Option<String>,
    pub description: Option<String>,
    pub visibility: Option<AppVisibility>,
    pub download_password: Option<String>,
}

#[derive(Serialize)]
pub struct CreateAppResponse {
    pub app: App,
    pub channels: Vec<Channel>,
    pub short_link: ShortLink,
}

pub async fn create_app(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Json(req): Json<CreateAppRequest>,
) -> Result<(StatusCode, Json<CreateAppResponse>), ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::POST).await?;
    let ip = extract_client_ip(&headers);
    let (app, channels, short_link) = state
        .services
        .apps
        .create_app(
            &actor,
            CreateAppInput {
                name: req.name,
                slug: req.slug,
                description: req.description,
                visibility: req.visibility,
                download_password: req.download_password,
            },
            ip,
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(CreateAppResponse {
            app,
            channels,
            short_link,
        }),
    ))
}

#[derive(Serialize)]
pub struct AppDetailResponse {
    pub app: App,
    pub channels: Vec<Channel>,
    pub short_links: Vec<ShortLink>,
    pub latest_by_platform: Vec<PlatformLatestSummary>,
}

pub async fn get_app(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(slug): Path<String>,
) -> Result<Json<AppDetailResponse>, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::GET).await?;
    let app = state.services.apps.get_app_by_slug(&actor, &slug).await?;
    let channels = state.services.apps.list_channels(&actor, &slug).await?;
    let short_links = state
        .services
        .short_links
        .list_short_links(&actor, Some(&slug))
        .await?;
    let latest_by_platform = state
        .db
        .release_repo()
        .latest_by_app_platforms(&app.id, None)
        .await?;
    Ok(Json(AppDetailResponse {
        app,
        channels,
        short_links,
        latest_by_platform,
    }))
}

#[derive(Deserialize)]
pub struct UpdateAppRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub visibility: Option<AppVisibility>,
    pub download_password: Option<Option<String>>,
    pub default_channel_slug: Option<String>,
}

#[derive(Serialize)]
pub struct SingleAppResponse {
    pub app: App,
}

pub async fn update_app(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(slug): Path<String>,
    Json(req): Json<UpdateAppRequest>,
) -> Result<Json<SingleAppResponse>, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::PATCH).await?;
    let app = state
        .services
        .apps
        .update_app(
            &actor,
            &slug,
            UpdateAppInput {
                name: req.name,
                description: req.description,
                visibility: req.visibility,
                download_password: req.download_password,
                default_channel_slug: req.default_channel_slug,
            },
        )
        .await?;
    Ok(Json(SingleAppResponse { app }))
}

pub async fn delete_app(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(slug): Path<String>,
) -> Result<StatusCode, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::DELETE).await?;
    state.services.apps.delete_app(&actor, &slug).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize)]
pub struct ChannelsListResponse {
    pub channels: Vec<Channel>,
}

#[derive(Serialize)]
pub struct SingleChannelResponse {
    pub channel: Channel,
}

pub async fn list_channels(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(slug): Path<String>,
) -> Result<Json<ChannelsListResponse>, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::GET).await?;
    let channels = state.services.apps.list_channels(&actor, &slug).await?;
    Ok(Json(ChannelsListResponse { channels }))
}

#[derive(Deserialize)]
pub struct CreateChannelRequest {
    pub slug: String,
    pub name: String,
    pub description: Option<String>,
}

pub async fn create_channel(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(app_slug): Path<String>,
    Json(req): Json<CreateChannelRequest>,
) -> Result<(StatusCode, Json<SingleChannelResponse>), ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::POST).await?;
    let channel = state
        .services
        .apps
        .create_channel(
            &actor,
            &app_slug,
            &req.slug,
            &req.name,
            req.description.as_deref(),
        )
        .await?;
    Ok((StatusCode::CREATED, Json(SingleChannelResponse { channel })))
}

#[derive(Serialize)]
pub struct MembersListResponse {
    pub members: Vec<AppMemberDetail>,
}

#[derive(Serialize)]
pub struct SingleMemberResponse {
    pub member: AppMemberDetail,
}

pub async fn list_members(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(slug): Path<String>,
) -> Result<Json<MembersListResponse>, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::GET).await?;
    let members = state.services.apps.list_members(&actor, &slug).await?;
    Ok(Json(MembersListResponse { members }))
}

#[derive(Deserialize)]
pub struct UpsertMemberRequest {
    pub username: String,
    pub role: AppRole,
}

pub async fn upsert_member(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(slug): Path<String>,
    Json(req): Json<UpsertMemberRequest>,
) -> Result<Json<SingleMemberResponse>, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::PUT).await?;
    let member = state
        .services
        .apps
        .upsert_member(&actor, &slug, &req.username, req.role)
        .await?;
    Ok(Json(SingleMemberResponse { member }))
}

pub async fn remove_member(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path((slug, user_id)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::DELETE).await?;
    state
        .services
        .apps
        .remove_member(&actor, &slug, &user_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
