//! `error`: HTTP error adapter mapping `DomainError` to JSON envelopes `{ error: { code, message, hint } }`.
//!
//! Single responsibility: translate domain errors into consistent Axum HTTP responses.
//! Excludes: business validation or domain logic.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use stribe_core::{DomainError, error::ErrorBody};

#[derive(Debug)]
pub struct ApiError(pub DomainError);

impl From<DomainError> for ApiError {
    fn from(err: DomainError) -> Self {
        Self(err)
    }
}

#[derive(Serialize)]
struct ErrorEnvelope {
    error: ErrorBody,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status =
            StatusCode::from_u16(self.0.status_code()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        if status.is_server_error() {
            tracing::error!(code = self.0.code(), error = %self.0, "Server error");
        }
        (
            status,
            Json(ErrorEnvelope {
                error: self.0.to_error_body(),
            }),
        )
            .into_response()
    }
}
