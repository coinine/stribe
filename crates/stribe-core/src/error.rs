//! `error`: Unified domain error catalog with stable machine-readable codes and AI-friendly hints.
//!
//! Single responsibility: represent all domain/application failures without coupling to Axum or sqlx.
//! Excludes: HTTP response rendering (handled by `stribe-server`).

use serde::Serialize;
use thiserror::Error;

pub type DomainResult<T> = Result<T, DomainError>;

#[derive(Debug, Error)]
pub enum DomainError {
    #[error("{message}")]
    Validation {
        code: &'static str,
        message: String,
        hint: Option<String>,
    },

    #[error("{message}")]
    Unauthorized {
        code: &'static str,
        message: String,
        hint: Option<String>,
    },

    #[error("{message}")]
    Forbidden {
        code: &'static str,
        message: String,
        hint: Option<String>,
    },

    #[error("{message}")]
    NotFound {
        code: &'static str,
        message: String,
        hint: Option<String>,
    },

    #[error("{message}")]
    Conflict {
        code: &'static str,
        message: String,
        hint: Option<String>,
    },

    #[error("{message}")]
    PackageParse {
        message: String,
        hint: Option<String>,
    },

    #[error("{message}")]
    Storage { message: String },

    #[error("{message}")]
    Database { message: String },

    #[error("{message}")]
    Internal { message: String },
}

#[derive(Debug, Clone, Serialize)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl DomainError {
    pub fn validation(code: &'static str, message: impl Into<String>) -> Self {
        Self::Validation {
            code,
            message: message.into(),
            hint: None,
        }
    }

    pub fn validation_with_hint(
        code: &'static str,
        message: impl Into<String>,
        hint: impl Into<String>,
    ) -> Self {
        Self::Validation {
            code,
            message: message.into(),
            hint: Some(hint.into()),
        }
    }

    pub fn unauthorized(code: &'static str, message: impl Into<String>) -> Self {
        Self::Unauthorized {
            code,
            message: message.into(),
            hint: None,
        }
    }

    pub fn forbidden(code: &'static str, message: impl Into<String>) -> Self {
        Self::Forbidden {
            code,
            message: message.into(),
            hint: None,
        }
    }

    pub fn forbidden_with_hint(
        code: &'static str,
        message: impl Into<String>,
        hint: impl Into<String>,
    ) -> Self {
        Self::Forbidden {
            code,
            message: message.into(),
            hint: Some(hint.into()),
        }
    }

    pub fn not_found(code: &'static str, message: impl Into<String>) -> Self {
        Self::NotFound {
            code,
            message: message.into(),
            hint: None,
        }
    }

    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::Conflict {
            code,
            message: message.into(),
            hint: None,
        }
    }

    pub fn package_parse(message: impl Into<String>, hint: impl Into<String>) -> Self {
        Self::PackageParse {
            message: message.into(),
            hint: Some(hint.into()),
        }
    }

    pub fn storage(message: impl Into<String>) -> Self {
        Self::Storage {
            message: message.into(),
        }
    }

    pub fn database(message: impl Into<String>) -> Self {
        Self::Database {
            message: message.into(),
        }
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::Internal {
            message: message.into(),
        }
    }

    pub fn status_code(&self) -> u16 {
        match self {
            Self::Validation { .. } | Self::PackageParse { .. } => 400,
            Self::Unauthorized { .. } => 401,
            Self::Forbidden { .. } => 403,
            Self::NotFound { .. } => 404,
            Self::Conflict { .. } => 409,
            Self::Storage { .. } | Self::Database { .. } | Self::Internal { .. } => 500,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::Validation { code, .. }
            | Self::Unauthorized { code, .. }
            | Self::Forbidden { code, .. }
            | Self::NotFound { code, .. }
            | Self::Conflict { code, .. } => code,
            Self::PackageParse { .. } => "PACKAGE_PARSE_FAILED",
            Self::Storage { .. } => "STORAGE_ERROR",
            Self::Database { .. } => "DATABASE_ERROR",
            Self::Internal { .. } => "INTERNAL_ERROR",
        }
    }

    pub fn to_error_body(&self) -> ErrorBody {
        match self {
            Self::Validation {
                code,
                message,
                hint,
            }
            | Self::Unauthorized {
                code,
                message,
                hint,
            }
            | Self::Forbidden {
                code,
                message,
                hint,
            }
            | Self::NotFound {
                code,
                message,
                hint,
            }
            | Self::Conflict {
                code,
                message,
                hint,
            } => ErrorBody {
                code: (*code).to_string(),
                message: message.clone(),
                hint: hint.clone(),
            },
            Self::PackageParse { message, hint } => ErrorBody {
                code: "PACKAGE_PARSE_FAILED".to_string(),
                message: message.clone(),
                hint: hint.clone(),
            },
            Self::Storage { message } => ErrorBody {
                code: "STORAGE_ERROR".to_string(),
                message: message.clone(),
                hint: Some(
                    "Check S3/OSS/COS endpoint, credentials, bucket, and URL style configuration."
                        .to_string(),
                ),
            },
            Self::Database { message } => ErrorBody {
                code: "DATABASE_ERROR".to_string(),
                message: message.clone(),
                hint: None,
            },
            Self::Internal { message } => ErrorBody {
                code: "INTERNAL_ERROR".to_string(),
                message: message.clone(),
                hint: None,
            },
        }
    }
}
