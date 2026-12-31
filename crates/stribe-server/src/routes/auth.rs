//! `routes::auth`: Authentication, first-run admin bootstrap, session, and password endpoints.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum_extra::extract::CookieJar;
use serde::{Deserialize, Serialize};
use stribe_core::{Session, User};

use crate::error::ApiError;
use crate::middleware::{
    build_clear_session_cookie, build_session_cookie, extract_client_ip, extract_user_agent,
    require_auth, verify_csrf_origin,
};
use crate::state::AppState;

#[derive(Serialize)]
pub struct AuthStatusResponse {
    pub needs_setup: bool,
    pub public_url: String,
    pub storage_backend: String,
    pub version: &'static str,
}

pub async fn status(State(state): State<AppState>) -> Result<Json<AuthStatusResponse>, ApiError> {
    let needs_setup = state.services.auth.needs_setup().await?;
    Ok(Json(AuthStatusResponse {
        needs_setup,
        public_url: state.config.public_url.clone(),
        storage_backend: state.services.storage.backend_name().to_string(),
        version: env!("CARGO_PKG_VERSION"),
    }))
}

#[derive(Deserialize)]
pub struct BootstrapRequest {
    pub username: String,
    pub password: String,
    pub display_name: Option<String>,
    pub email: Option<String>,
}

#[derive(Serialize)]
pub struct UserResponse {
    pub user: User,
}

pub async fn bootstrap(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Json(req): Json<BootstrapRequest>,
) -> Result<(StatusCode, CookieJar, Json<UserResponse>), ApiError> {
    verify_csrf_origin(&state.config, &headers)?;
    let ip = extract_client_ip(&headers);
    let ua = extract_user_agent(&headers);

    let _admin = state
        .services
        .auth
        .bootstrap_admin(
            &req.username,
            &req.password,
            req.display_name.as_deref(),
            req.email.as_deref(),
            ip.clone(),
        )
        .await?;

    let login = state
        .services
        .auth
        .login(&req.username, &req.password, true, ip, ua)
        .await?;
    let cookie_path = state.config.cookie_path();
    let cookie = build_session_cookie(
        login.plaintext_session_token,
        true,
        state.config.cookie_secure,
        &cookie_path,
    );
    Ok((
        StatusCode::CREATED,
        jar.add(cookie),
        Json(UserResponse { user: login.user }),
    ))
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub remember_me: bool,
}

pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Json(req): Json<LoginRequest>,
) -> Result<(CookieJar, Json<UserResponse>), ApiError> {
    verify_csrf_origin(&state.config, &headers)?;
    let ip = extract_client_ip(&headers);
    let ua = extract_user_agent(&headers);

    let res = state
        .services
        .auth
        .login(&req.username, &req.password, req.remember_me, ip, ua)
        .await?;
    let cookie_path = state.config.cookie_path();
    let cookie = build_session_cookie(
        res.plaintext_session_token,
        req.remember_me,
        state.config.cookie_secure,
        &cookie_path,
    );
    Ok((jar.add(cookie), Json(UserResponse { user: res.user })))
}

pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
) -> Result<(StatusCode, CookieJar), ApiError> {
    verify_csrf_origin(&state.config, &headers)?;
    if let Ok((actor, _)) = require_auth(&state, &headers, &jar, &Method::POST).await {
        if let Some(sid) = actor.session_id {
            let _ = state.services.auth.logout(&sid).await;
        }
    }
    let cookie_path = state.config.cookie_path();
    Ok((
        StatusCode::NO_CONTENT,
        jar.add(build_clear_session_cookie(
            state.config.cookie_secure,
            &cookie_path,
        )),
    ))
}

#[derive(Serialize)]
pub struct MeResponse {
    pub user: User,
    pub session_id: Option<String>,
}

pub async fn me(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
) -> Result<Json<MeResponse>, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::GET).await?;
    Ok(Json(MeResponse {
        user: actor.user,
        session_id: actor.session_id,
    }))
}

#[derive(Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

pub async fn change_password(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Json(req): Json<ChangePasswordRequest>,
) -> Result<StatusCode, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::POST).await?;
    state
        .services
        .auth
        .change_own_password(&actor, &req.current_password, &req.new_password)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize)]
pub struct SessionsResponse {
    pub sessions: Vec<Session>,
}

pub async fn list_sessions(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
) -> Result<Json<SessionsResponse>, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::GET).await?;
    let sessions = state.services.auth.list_my_sessions(&actor).await?;
    Ok(Json(SessionsResponse { sessions }))
}

pub async fn revoke_session(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(session_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::DELETE).await?;
    state
        .services
        .auth
        .revoke_my_session(&actor, &session_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
