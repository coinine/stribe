//! `stribe-core`: Pure domain models, port traits, RBAC policy, OTA manifest generators,
//! and application services for Stribe.
//!
//! Architectural boundary (DIP / SRP):
//! - Depends ONLY on pure domain types and crypto/serialization primitives.
//! - Zero dependency on SQLite/sqlx, HTTP frameworks (Axum), S3 HTTP clients, or zip/plist parsers.
//! - All infrastructure adapters (`stribe-db`, `stribe-storage`, `stribe-parser`) implement traits defined in [`ports`].

pub mod crypto;
pub mod error;
pub mod manifest;
pub mod models;
pub mod policy;
pub mod ports;
pub mod services;

pub use error::{DomainError, DomainResult};
pub use models::*;
pub use policy::Policy;
pub use ports::*;
pub use services::{
    AppService, AuthService, ReleaseService, ShortLinkService, StribeServices, TokenService,
};
