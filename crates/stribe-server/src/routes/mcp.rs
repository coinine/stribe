//! `routes::mcp`: Streamable HTTP MCP JSON-RPC 2.0 endpoint (`POST /mcp`).
//!
//! Single responsibility: authenticate caller (Bearer `stb_...` token or session cookie),
//! forward JSON-RPC payload to `stribe_mcp::McpServer`, and return HTTP 200 / 202.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum_extra::extract::CookieJar;
use serde_json::Value;

use crate::error::ApiError;
use crate::middleware::require_auth;
use crate::state::AppState;

pub async fn handle_mcp(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Json(payload): Json<Value>,
) -> Result<Response, ApiError> {
    let (actor, _) = require_auth(&state, &headers, &jar, &Method::POST).await?;
    match state.mcp.handle_json_rpc(&actor, payload).await {
        Some(resp) => Ok((StatusCode::OK, Json(resp)).into_response()),
        None => Ok(StatusCode::ACCEPTED.into_response()),
    }
}
