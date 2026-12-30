//! `routes::tokens`: Scoped Personal Access Token CRUD endpoints (`/api/v1/tokens/*`).

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum_extra::extract::CookieJar;
use serde::{Deserialize, Serialize};
use stribe_core::{ApiToken, CreatedApiToken, TokenScope};

use crate::error::ApiError;
use crate::middleware::{extract_client_ip, require_auth};
use crate::state::AppState;

#[derive(Serialize)]
pub struct TokensListResponse {
    pub tokens: Vec<ApiToken>,
}

pub async fn list_tokens(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
) -> Result<Json<TokensListResponse>, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::GET).await?;
    let tokens = state.services.tokens.list_tokens(&actor).await?;
    Ok(Json(TokensListResponse { tokens }))
}

#[derive(Deserialize)]
pub struct CreateTokenRequest {
    pub name: String,
    pub scopes: Vec<TokenScope>,
    pub app_ids: Option<Vec<String>>,
    pub expires_in_days: Option<i64>,
}

pub async fn create_token(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Json(req): Json<CreateTokenRequest>,
) -> Result<(StatusCode, Json<CreatedApiToken>), ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::POST).await?;
    let ip = extract_client_ip(&headers);
    let created = state
        .services
        .tokens
        .create_token(
            &actor,
            &req.name,
            req.scopes,
            req.app_ids,
            req.expires_in_days,
            ip,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn revoke_token(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::DELETE).await?;
    state.services.tokens.revoke_token(&actor, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}
