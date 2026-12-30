//! `routes::users`: Admin user management endpoints (`/api/v1/users/*`).

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum_extra::extract::CookieJar;
use serde::{Deserialize, Serialize};
use stribe_core::{GlobalRole, User};

use crate::error::ApiError;
use crate::middleware::{extract_client_ip, require_auth};
use crate::state::AppState;

#[derive(Serialize)]
pub struct UsersListResponse {
    pub users: Vec<User>,
}

#[derive(Serialize)]
pub struct UserSingleResponse {
    pub user: User,
}

pub async fn list_users(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
) -> Result<Json<UsersListResponse>, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::GET).await?;
    let users = state.services.auth.list_users(&actor).await?;
    Ok(Json(UsersListResponse { users }))
}

#[derive(Deserialize)]
pub struct CreateUserRequest {
    pub username: String,
    pub password: String,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub role: GlobalRole,
}

pub async fn create_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Json(req): Json<CreateUserRequest>,
) -> Result<(StatusCode, Json<UserSingleResponse>), ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::POST).await?;
    let ip = extract_client_ip(&headers);
    let user = state
        .services
        .auth
        .create_user(
            &actor,
            &req.username,
            &req.password,
            req.display_name.as_deref(),
            req.email.as_deref(),
            req.role,
            ip,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(UserSingleResponse { user })))
}

#[derive(Deserialize)]
pub struct UpdateUserRequest {
    pub display_name: Option<String>,
    pub email: Option<Option<String>>,
    pub role: Option<GlobalRole>,
    pub is_active: Option<bool>,
    pub reset_password: Option<String>,
}

pub async fn update_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(id): Path<String>,
    Json(req): Json<UpdateUserRequest>,
) -> Result<Json<UserSingleResponse>, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::PATCH).await?;
    let email_opt = req.email.as_ref().map(|inner| inner.as_deref());
    let user = state
        .services
        .auth
        .update_user(
            &actor,
            &id,
            req.display_name.as_deref(),
            email_opt,
            req.role,
            req.is_active,
            req.reset_password.as_deref(),
        )
        .await?;
    Ok(Json(UserSingleResponse { user }))
}
