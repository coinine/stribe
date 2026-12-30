//! `routes::docs`: Health probes (`/healthz`, `/readyz`), OpenAPI 3.1 (`/api/v1/openapi.json`),
//! and AI-agent discovery (`/llms.txt`).

use axum::Json;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use serde_json::json;

use crate::llms::render_llms_txt;
use crate::openapi::build_openapi_spec;
use crate::state::AppState;

pub async fn healthz() -> impl IntoResponse {
    Json(json!({ "status": "ok" }))
}

pub async fn readyz(State(state): State<AppState>) -> impl IntoResponse {
    match state.db.health_check().await {
        Ok(()) => (
            StatusCode::OK,
            Json(json!({
                "status": "ready",
                "database": "ok",
                "storage": state.services.storage.backend_name(),
                "version": env!("CARGO_PKG_VERSION")
            })),
        ),
        Err(e) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({
                "status": "not_ready",
                "database": "error",
                "error": e.to_string()
            })),
        ),
    }
}

pub async fn openapi_json(State(state): State<AppState>) -> impl IntoResponse {
    let spec = build_openapi_spec(&state.config.public_url);
    ([(header::CACHE_CONTROL, "public, max-age=300")], Json(spec))
}

pub async fn llms_txt(State(state): State<AppState>) -> impl IntoResponse {
    let body = render_llms_txt(
        &state.config.public_url,
        state.services.storage.backend_name(),
    );
    (
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=300"),
        ],
        body,
    )
}
