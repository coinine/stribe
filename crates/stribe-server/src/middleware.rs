//! `middleware`: Request authentication (Opaque Session Cookie & Scoped Bearer Token),
//! Origin/Sec-Fetch-Site CSRF defense, cookie builders, and signed unlock/download tokens.
//!
//! Single responsibility: enforce HTTP transport security boundaries cleanly outside route logic.

use axum::http::{HeaderMap, Method};
use axum_extra::extract::cookie::{Cookie, CookieJar};
use chrono::Utc;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use stribe_core::{AuthActor, DomainError};

use crate::config::ServerConfig;
use crate::error::ApiError;
use crate::state::AppState;

pub const SESSION_COOKIE_NAME: &str = "stribe_session";
pub const UNLOCK_COOKIE_PREFIX: &str = "stribe_unlock_";

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthKind {
    BearerToken,
    SessionCookie,
}

/// Authenticate a request via `Authorization: Bearer stb_...` or `stribe_session` cookie.
pub async fn require_auth(
    state: &AppState,
    headers: &HeaderMap,
    jar: &CookieJar,
    method: &Method,
) -> Result<(AuthActor, AuthKind), ApiError> {
    if let Some(bearer) = extract_bearer_token(headers) {
        let actor = state.services.tokens.authenticate_bearer(bearer).await?;
        return Ok((actor, AuthKind::BearerToken));
    }

    if let Some(cookie) = jar.get(SESSION_COOKIE_NAME) {
        if is_mutating_method(method) {
            verify_csrf_origin(&state.config, headers)?;
        }
        let actor = state
            .services
            .auth
            .authenticate_session(cookie.value())
            .await?;
        return Ok((actor, AuthKind::SessionCookie));
    }

    Err(ApiError(DomainError::unauthorized(
        "UNAUTHENTICATED",
        "Authentication required. Sign in or supply an 'Authorization: Bearer stb_...' header.",
    )))
}

/// Optional authentication for public endpoints (checks private-app access if signed in).
pub async fn optional_auth(
    state: &AppState,
    headers: &HeaderMap,
    jar: &CookieJar,
) -> Option<AuthActor> {
    if let Some(bearer) = extract_bearer_token(headers) {
        if let Ok(actor) = state.services.tokens.authenticate_bearer(bearer).await {
            return Some(actor);
        }
    }
    if let Some(cookie) = jar.get(SESSION_COOKIE_NAME) {
        if let Ok(actor) = state
            .services
            .auth
            .authenticate_session(cookie.value())
            .await
        {
            return Some(actor);
        }
    }
    None
}

/// Verify `Origin` and `Sec-Fetch-Site` headers against allowed same-origin hosts to block CSRF.
pub fn verify_csrf_origin(config: &ServerConfig, headers: &HeaderMap) -> Result<(), ApiError> {
    if let Some(sfs) = headers.get("sec-fetch-site").and_then(|v| v.to_str().ok()) {
        if sfs.eq_ignore_ascii_case("cross-site") {
            return Err(ApiError(DomainError::forbidden(
                "CSRF_ORIGIN_REJECTED",
                "Cross-site browser requests are not permitted.",
            )));
        }
    }

    if let Some(origin) = headers.get("origin").and_then(|v| v.to_str().ok()) {
        let normalized = origin.trim().trim_end_matches('/');
        if normalized.is_empty() {
            return Ok(());
        }
        // Match against configured allowed origins OR current Host header.
        let allowed_by_config = config
            .allowed_origins
            .iter()
            .any(|o| o.eq_ignore_ascii_case(normalized));
        let allowed_by_host = headers
            .get("host")
            .and_then(|v| v.to_str().ok())
            .map(|host| {
                let http_origin = format!("http://{host}");
                let https_origin = format!("https://{host}");
                normalized.eq_ignore_ascii_case(&http_origin)
                    || normalized.eq_ignore_ascii_case(&https_origin)
            })
            .unwrap_or(false);

        if !allowed_by_config && !allowed_by_host {
            return Err(ApiError(DomainError::forbidden(
                "CSRF_ORIGIN_REJECTED",
                format!("Request Origin '{normalized}' is not allowed."),
            )));
        }
    }
    Ok(())
}

pub fn extract_client_ip(headers: &HeaderMap) -> Option<String> {
    if let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
        if let Some(first) = xff
            .split(',')
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(first.to_string());
        }
    }
    headers
        .get("x-real-ip")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

pub fn extract_user_agent(headers: &HeaderMap) -> Option<String> {
    headers
        .get("user-agent")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.chars().take(240).collect())
}

pub fn build_session_cookie(
    token: String,
    remember_me: bool,
    secure: bool,
    cookie_path: &str,
) -> Cookie<'static> {
    let max_age_secs = if remember_me {
        30 * 24 * 3600
    } else {
        24 * 3600
    };
    build_http_only_cookie(
        SESSION_COOKIE_NAME,
        &token,
        max_age_secs,
        secure,
        cookie_path,
    )
}

pub fn build_clear_session_cookie(secure: bool, cookie_path: &str) -> Cookie<'static> {
    build_http_only_cookie(SESSION_COOKIE_NAME, "", 0, secure, cookie_path)
}

/// Sign a short-lived HMAC token (used for password-unlock cookies & OTA download URLs).
pub fn sign_scoped_token(secret: &str, scope_key: &str, ttl_secs: i64) -> String {
    let exp = Utc::now().timestamp() + ttl_secs;
    let payload = format!("{scope_key}:{exp}");
    let sig = hmac_hex(secret, &payload);
    format!("{exp}.{sig}")
}

/// Verify a signed HMAC token created by `sign_scoped_token`.
pub fn verify_scoped_token(secret: &str, scope_key: &str, token: &str) -> bool {
    let Some((exp_str, sig_hex)) = token.split_once('.') else {
        return false;
    };
    let Ok(exp) = exp_str.parse::<i64>() else {
        return false;
    };
    if Utc::now().timestamp() > exp {
        return false;
    }
    let payload = format!("{scope_key}:{exp}");
    let expected = hmac_hex(secret, &payload);
    constant_time_eq(expected.as_bytes(), sig_hex.as_bytes())
}

pub fn unlock_cookie_name(scope_id: &str) -> String {
    let digest = stribe_core::crypto::sha256_hex(scope_id.as_bytes());
    format!("{UNLOCK_COOKIE_PREFIX}{}", &digest[..16])
}

pub fn build_unlock_cookie(
    secret: &str,
    scope_id: &str,
    secure: bool,
    cookie_path: &str,
) -> Cookie<'static> {
    let token = sign_scoped_token(secret, scope_id, 12 * 3600);
    build_http_only_cookie(
        &unlock_cookie_name(scope_id),
        &token,
        12 * 3600,
        secure,
        cookie_path,
    )
}

fn build_http_only_cookie(
    name: &str,
    value: &str,
    max_age_secs: i64,
    secure: bool,
    cookie_path: &str,
) -> Cookie<'static> {
    let path = if cookie_path.is_empty() {
        "/"
    } else {
        cookie_path
    };
    let secure_attr = if secure { "; Secure" } else { "" };
    let raw = format!(
        "{name}={value}; Path={path}; HttpOnly; SameSite=Lax; Max-Age={max_age_secs}{secure_attr}"
    );
    Cookie::parse(raw)
        .expect("Valid RFC6265 cookie string")
        .into_owned()
}

pub fn has_valid_unlock_cookie(jar: &CookieJar, secret: &str, scope_id: &str) -> bool {
    jar.get(&unlock_cookie_name(scope_id))
        .map(|c| verify_scoped_token(secret, scope_id, c.value()))
        .unwrap_or(false)
}

fn extract_bearer_token(headers: &HeaderMap) -> Option<&str> {
    let raw = headers.get("authorization")?.to_str().ok()?.trim();
    raw.strip_prefix("Bearer ")
        .or_else(|| raw.strip_prefix("bearer "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn is_mutating_method(method: &Method) -> bool {
    matches!(
        *method,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    )
}

fn hmac_hex(secret: &str, payload: &str) -> String {
    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC accepts any key length");
    mac.update(payload.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}
