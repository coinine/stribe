//! `routes`: Axum router composition assembling REST API v1, public distribution, OTA, MCP,
//! OpenAPI, `/llms.txt`, and embedded SPA fallback with security headers and body limits.

pub mod apps;
pub mod assets;
pub mod auth;
pub mod docs;
pub mod mcp;
pub mod public;
pub mod releases;
pub mod tokens;
pub mod users;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderValue, header};
use axum::routing::{delete, get, patch, post};
use tower_http::compression::CompressionLayer;
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;

use crate::state::AppState;

pub fn build_router(state: AppState) -> Router {
    let max_upload = state.config.max_upload_bytes;

    let api = Router::new()
        // Auth & Session
        .route("/auth/status", get(auth::status))
        .route("/auth/bootstrap", post(auth::bootstrap))
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/me", get(auth::me))
        .route("/auth/password", post(auth::change_password))
        .route("/auth/sessions", get(auth::list_sessions))
        .route("/auth/sessions/{id}", delete(auth::revoke_session))
        // Overview
        .route("/overview", get(apps::overview))
        // Users (Admin)
        .route("/users", get(users::list_users).post(users::create_user))
        .route("/users/{id}", patch(users::update_user))
        // API Tokens
        .route(
            "/tokens",
            get(tokens::list_tokens).post(tokens::create_token),
        )
        .route("/tokens/{id}", delete(tokens::revoke_token))
        // Apps, Channels, Members
        .route("/apps", get(apps::list_apps).post(apps::create_app))
        .route(
            "/apps/{slug}",
            get(apps::get_app)
                .patch(apps::update_app)
                .delete(apps::delete_app),
        )
        .route(
            "/apps/{slug}/channels",
            get(apps::list_channels).post(apps::create_channel),
        )
        .route(
            "/apps/{slug}/members",
            get(apps::list_members).put(apps::upsert_member),
        )
        .route(
            "/apps/{slug}/members/{user_id}",
            delete(apps::remove_member),
        )
        // Releases (streaming upload limit applied on this route)
        .route(
            "/apps/{slug}/releases",
            get(releases::list_releases)
                .post(releases::upload_release)
                .layer(DefaultBodyLimit::max(max_upload)),
        )
        .route(
            "/releases/{id}",
            get(releases::get_release)
                .patch(releases::update_release)
                .delete(releases::delete_release),
        )
        // Public distribution JSON API
        .route("/public/apps/{slug}", get(public::get_public_app))
        .route("/public/unlock", post(public::unlock_public))
        // OpenAPI 3.1
        .route("/openapi.json", get(docs::openapi_json));

    let base_path = state.config.base_path();
    let app_router = Router::new()
        .nest("/api/v1", api)
        // Public binary download & icons
        .route("/dl/{release_id}/package", get(public::download_package))
        .route("/dl/{release_id}/icon", get(public::download_release_icon))
        .route("/dl/apps/{slug}/icon", get(public::download_app_icon))
        // Native iOS & HarmonyOS NEXT OTA manifests
        .route(
            "/ota/ios/{release_id}/manifest.plist",
            get(public::ios_manifest_plist),
        )
        .route(
            "/ota/harmony/{release_id}/manifest.json5",
            get(public::harmony_manifest_json5),
        )
        // Native MCP Streamable HTTP endpoint
        .route("/mcp", post(mcp::handle_mcp))
        // Discovery & Health probes
        .route("/llms.txt", get(docs::llms_txt))
        .route("/healthz", get(docs::healthz))
        .route("/readyz", get(docs::readyz))
        // Embedded Web Console & Mobile Download SPA (explicit "/" ensures nested subpath "/" matches)
        .route("/", get(assets::serve_spa))
        .fallback(assets::serve_spa);

    let root = if base_path.is_empty() {
        app_router
    } else {
        Router::new()
            // Keep container health probes reachable at root even when deployed under a subpath.
            .route("/healthz", get(docs::healthz))
            .route("/readyz", get(docs::readyz))
            // In Axum 0.8, nested "/" matches `/stribe`; register `/stribe/` explicitly so both return 200.
            .route(&format!("{base_path}/"), get(assets::serve_spa))
            .nest(&base_path, app_router)
    };

    root.layer(CompressionLayer::new())
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::REFERRER_POLICY,
            HeaderValue::from_static("same-origin"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_FRAME_OPTIONS,
            HeaderValue::from_static("DENY"),
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
