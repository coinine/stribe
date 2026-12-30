//! `routes::public`: Public multi-platform distribution metadata, password unlock gate,
//! binary package download (streaming proxy or S3 presigned redirect), icons,
//! Apple iOS `manifest.plist`, and HarmonyOS NEXT `manifest.json5`.

use axum::Json;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum_extra::extract::CookieJar;
use futures::TryStreamExt;
use percent_encoding::utf8_percent_encode;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use stribe_core::{
    App, AppVisibility, Channel, DomainError, Platform, Policy, Release, ShortLink,
    ShortLinkTargetType,
    manifest::{HarmonyManifestParams, render_harmony_manifest_json5, render_ios_manifest_plist},
};

use crate::config::DownloadMode;
use crate::error::ApiError;
use crate::middleware::{
    build_unlock_cookie, has_valid_unlock_cookie, optional_auth, sign_scoped_token,
    verify_csrf_origin, verify_scoped_token,
};
use crate::state::AppState;
use crate::urls::{InstallUrls, QUERY_VALUE_ENCODE_SET, build_install_urls};

const DOWNLOAD_SIG_TTL_SECS: i64 = 30 * 60;

#[derive(Deserialize)]
pub struct PublicAppQuery {
    pub channel: Option<String>,
}

#[derive(Deserialize)]
pub struct DownloadQuery {
    pub dl_sig: Option<String>,
    /// Force same-origin proxy streaming (used by HarmonyOS NEXT Enterprise OTA).
    pub proxy: Option<String>,
}

#[derive(Serialize)]
pub struct PublicAppInfo {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub visibility: AppVisibility,
    pub default_channel_slug: String,
    pub icon_key: Option<String>,
    pub icon_url: Option<String>,
    pub android_package_name: Option<String>,
    pub ios_bundle_id: Option<String>,
    pub harmony_bundle_name: Option<String>,
}

#[derive(Serialize)]
pub struct PublicShortLinkMeta {
    pub id: String,
    pub code: String,
    pub title: String,
    pub target_type: ShortLinkTargetType,
    pub platform_filter: Option<Platform>,
    pub channel_id: Option<String>,
    pub release_id: Option<String>,
    pub has_password: bool,
}

#[derive(Clone, Serialize)]
pub struct PublicReleaseEntry {
    pub release: Release,
    pub channel_slug: Option<String>,
    pub channel_name: Option<String>,
    pub install_urls: InstallUrls,
}

#[derive(Serialize)]
pub struct PublicDistributionResponse {
    pub locked: bool,
    pub lock_reason: Option<&'static str>,
    pub app: PublicAppInfo,
    pub short_link: Option<PublicShortLinkMeta>,
    pub short_code: Option<String>,
    pub channels: Vec<Channel>,
    pub active_channel_slug: Option<String>,
    pub platform_filter: Option<Platform>,
    pub pinned_release_id: Option<String>,
    pub latest_by_platform: HashMap<String, PublicReleaseEntry>,
    pub releases: Vec<PublicReleaseEntry>,
    pub public_url: String,
}

pub async fn get_public_app(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(slug): Path<String>,
    Query(q): Query<PublicAppQuery>,
) -> Result<Json<PublicDistributionResponse>, ApiError> {
    let app = state.services.apps.get_app_public_by_slug(&slug).await?;
    let resp = build_public_payload(
        &state,
        &headers,
        &jar,
        app,
        q.channel.as_deref(),
        None,
        false,
    )
    .await?;
    Ok(Json(resp))
}

pub async fn get_public_short_link(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(code): Path<String>,
    Query(q): Query<PublicAppQuery>,
) -> Result<Json<PublicDistributionResponse>, ApiError> {
    let (link, app) = state
        .services
        .short_links
        .resolve_public_code(&code)
        .await?;
    let _ = state.services.short_links.record_click(&link.id).await;

    if link.has_password {
        let scope_id = format!("short:{}", link.id);
        let unlocked = has_valid_unlock_cookie(&jar, &state.signing_secret, &scope_id);
        let authed_member = is_authenticated_app_reader(&state, &headers, &jar, &app).await;
        if !unlocked && !authed_member {
            return Ok(Json(locked_response(
                &state.config.public_url,
                app,
                Some(&link),
                "password",
            )));
        }
    }

    let channel_override = if let Some(ch_q) = q.channel.as_deref().filter(|s| !s.is_empty()) {
        Some(ch_q.to_string())
    } else if let Some(ch_id) = &link.channel_id {
        state
            .db
            .channel_repo()
            .find_by_id(ch_id)
            .await?
            .map(|c| c.slug)
    } else {
        None
    };

    let bypass_app_password = link.has_password;
    let resp = build_public_payload(
        &state,
        &headers,
        &jar,
        app,
        channel_override.as_deref(),
        Some(&link),
        bypass_app_password,
    )
    .await?;
    Ok(Json(resp))
}

#[derive(Deserialize)]
pub struct UnlockRequest {
    pub app_slug: Option<String>,
    pub short_code: Option<String>,
    pub password: String,
}

#[derive(Serialize)]
pub struct UnlockResponse {
    pub unlocked: bool,
}

pub async fn unlock_public(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Json(req): Json<UnlockRequest>,
) -> Result<(CookieJar, Json<UnlockResponse>), ApiError> {
    verify_csrf_origin(&state.config, &headers)?;

    if let Some(code) = req.short_code.as_deref().filter(|s| !s.is_empty()) {
        let (link, app) = state.services.short_links.resolve_public_code(code).await?;
        let ok = if link.has_password {
            state
                .services
                .short_links
                .verify_short_link_password(&link, &req.password)
                .await?
        } else {
            state
                .services
                .apps
                .verify_app_download_password(&app, &req.password)
                .await?
        };
        if !ok {
            return Err(ApiError(DomainError::unauthorized(
                "INVALID_DOWNLOAD_PASSWORD",
                "Incorrect download password.",
            )));
        }
        let mut updated_jar = jar;
        if link.has_password {
            updated_jar = updated_jar.add(build_unlock_cookie(
                &state.signing_secret,
                &format!("short:{}", link.id),
                state.config.cookie_secure,
            ));
        }
        updated_jar = updated_jar.add(build_unlock_cookie(
            &state.signing_secret,
            &format!("app:{}", app.id),
            state.config.cookie_secure,
        ));
        return Ok((updated_jar, Json(UnlockResponse { unlocked: true })));
    }

    if let Some(slug) = req.app_slug.as_deref().filter(|s| !s.is_empty()) {
        let app = state.services.apps.get_app_public_by_slug(slug).await?;
        if !state
            .services
            .apps
            .verify_app_download_password(&app, &req.password)
            .await?
        {
            return Err(ApiError(DomainError::unauthorized(
                "INVALID_DOWNLOAD_PASSWORD",
                "Incorrect download password.",
            )));
        }
        let cookie = build_unlock_cookie(
            &state.signing_secret,
            &format!("app:{}", app.id),
            state.config.cookie_secure,
        );
        return Ok((jar.add(cookie), Json(UnlockResponse { unlocked: true })));
    }

    Err(ApiError(DomainError::validation(
        "TARGET_REQUIRED",
        "Provide either 'app_slug' or 'short_code' to unlock.",
    )))
}

pub async fn download_package(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(release_id): Path<String>,
    Query(q): Query<DownloadQuery>,
) -> Result<Response, ApiError> {
    let (release, app) = state
        .services
        .releases
        .get_release_public(&release_id)
        .await?;
    if !release.is_enabled {
        return Err(ApiError(DomainError::not_found(
            "RELEASE_DISABLED",
            "This release has been disabled for download.",
        )));
    }
    authorize_release_download(&state, &headers, &jar, &app, &release, q.dl_sig.as_deref()).await?;

    let _ = state.services.releases.record_download(&release.id).await;

    let force_proxy = q.proxy.as_deref() == Some("1");
    if !force_proxy && state.config.download_mode == DownloadMode::Presign {
        if let Some(url) = state
            .services
            .storage
            .presign_get(
                &release.storage_key,
                state.config.presign_ttl,
                Some(&release.file_name),
            )
            .await?
        {
            return Ok(Redirect::temporary(&url).into_response());
        }
    }

    let (stream, meta) = state
        .services
        .storage
        .get_stream(&release.storage_key)
        .await?;
    let body_stream = stream.map_err(|e| std::io::Error::other(e.to_string()));
    let body = Body::from_stream(body_stream);

    let mut resp = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, release.platform.content_type())
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", release.file_name),
        )
        .header(header::CACHE_CONTROL, "private, no-store");
    if meta.size > 0 {
        resp = resp.header(header::CONTENT_LENGTH, meta.size.to_string());
    }
    resp.body(body)
        .map_err(|e| ApiError(DomainError::internal(format!("Response build error: {e}"))))
}

pub async fn download_release_icon(
    State(state): State<AppState>,
    Path(release_id): Path<String>,
) -> Result<Response, ApiError> {
    let (release, app) = state
        .services
        .releases
        .get_release_public(&release_id)
        .await?;
    let key = release.icon_key.or(app.icon_key).ok_or_else(|| {
        ApiError(DomainError::not_found(
            "ICON_NOT_FOUND",
            "No icon available.",
        ))
    })?;
    serve_icon_bytes(&state, &key).await
}

pub async fn download_app_icon(
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> Result<Response, ApiError> {
    let app = state.services.apps.get_app_public_by_slug(&slug).await?;
    let key = app.icon_key.ok_or_else(|| {
        ApiError(DomainError::not_found(
            "ICON_NOT_FOUND",
            "No icon available.",
        ))
    })?;
    serve_icon_bytes(&state, &key).await
}

pub async fn ios_manifest_plist(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(release_id): Path<String>,
    Query(q): Query<DownloadQuery>,
) -> Result<Response, ApiError> {
    let (release, app) = state
        .services
        .releases
        .get_release_public(&release_id)
        .await?;
    if release.platform != Platform::Ios || !release.is_enabled {
        return Err(ApiError(DomainError::not_found(
            "RELEASE_NOT_FOUND",
            "Active iOS release not found.",
        )));
    }
    authorize_release_download(&state, &headers, &jar, &app, &release, q.dl_sig.as_deref()).await?;

    let mut pkg_url = format!("{}/dl/{}/package", state.config.public_url, release.id);
    if let Some(sig) = q.dl_sig.as_deref() {
        pkg_url.push_str(&format!("?dl_sig={sig}"));
    } else if app.visibility != AppVisibility::PublicLink {
        let sig = sign_scoped_token(
            &state.signing_secret,
            &format!("dl:{}", release.id),
            DOWNLOAD_SIG_TTL_SECS,
        );
        pkg_url.push_str(&format!("?dl_sig={sig}"));
    }

    let icon_url = release
        .icon_key
        .as_ref()
        .or(app.icon_key.as_ref())
        .map(|_| format!("{}/dl/{}/icon", state.config.public_url, release.id));

    let xml = render_ios_manifest_plist(
        &app.name,
        &release.bundle_id,
        &release.version_name,
        &pkg_url,
        icon_url.as_deref(),
    );
    Ok((
        [
            (header::CONTENT_TYPE, "application/xml; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        xml,
    )
        .into_response())
}

pub async fn harmony_manifest_json5(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Path(release_id): Path<String>,
    Query(q): Query<DownloadQuery>,
) -> Result<Response, ApiError> {
    let (release, app) = state
        .services
        .releases
        .get_release_public(&release_id)
        .await?;
    if release.platform != Platform::Harmony || !release.is_enabled {
        return Err(ApiError(DomainError::not_found(
            "RELEASE_NOT_FOUND",
            "Active HarmonyOS release not found.",
        )));
    }
    authorize_release_download(&state, &headers, &jar, &app, &release, q.dl_sig.as_deref()).await?;

    // HarmonyOS NEXT Enterprise OTA requires packageUrl & icons to share `deployDomain` over HTTPS.
    let mut pkg_url = format!(
        "{}/dl/{}/package?proxy=1",
        state.config.public_url, release.id
    );
    if let Some(sig) = q.dl_sig.as_deref() {
        pkg_url.push_str(&format!("&dl_sig={sig}"));
    } else if app.visibility != AppVisibility::PublicLink {
        let sig = sign_scoped_token(
            &state.signing_secret,
            &format!("dl:{}", release.id),
            DOWNLOAD_SIG_TTL_SECS,
        );
        pkg_url.push_str(&format!("&dl_sig={sig}"));
    }

    let icon_url = release
        .icon_key
        .as_ref()
        .or(app.icon_key.as_ref())
        .map(|_| format!("{}/dl/{}/icon", state.config.public_url, release.id));

    let version_code = release.version_code.parse::<i64>().unwrap_or(1);
    let min_compat = release
        .metadata
        .get("min_compatible_version_code")
        .and_then(|v| v.as_i64());
    let module_name = release
        .metadata
        .get("module_name")
        .and_then(|v| v.as_str())
        .unwrap_or("entry");
    let module_type = release
        .metadata
        .get("module_type")
        .and_then(|v| v.as_str())
        .unwrap_or("entry");
    let device_types: Vec<String> = release
        .metadata
        .get("device_types")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.as_str().map(ToString::to_string))
                .collect()
        })
        .unwrap_or_else(|| vec!["phone".to_string(), "tablet".to_string()]);

    let deploy_domain = state.config.deploy_domain();
    let json5_body = render_harmony_manifest_json5(&HarmonyManifestParams {
        app_label: &app.name,
        bundle_name: &release.bundle_id,
        version_code,
        version_name: &release.version_name,
        min_compatible_version_code: min_compat,
        deploy_domain: &deploy_domain,
        module_name,
        module_type,
        device_types: &device_types,
        package_url: &pkg_url,
        package_hash_sha256: &release.sha256,
        icon_url: icon_url.as_deref(),
    });

    Ok((
        [
            (header::CONTENT_TYPE, "application/json; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        json5_body,
    )
        .into_response())
}

// ============================================================================
// Internal Helpers
// ============================================================================

fn to_public_app_info(public_url: &str, app: App) -> PublicAppInfo {
    let icon_url = app.icon_key.as_ref().map(|_| {
        format!(
            "{}/dl/apps/{}/icon",
            public_url.trim_end_matches('/'),
            app.slug
        )
    });
    PublicAppInfo {
        id: app.id,
        slug: app.slug,
        name: app.name,
        description: app.description,
        visibility: app.visibility,
        default_channel_slug: app.default_channel_slug,
        icon_key: app.icon_key,
        icon_url,
        android_package_name: app.android_package_name,
        ios_bundle_id: app.ios_bundle_id,
        harmony_bundle_name: app.harmony_bundle_name,
    }
}

fn to_short_link_meta(link: &ShortLink) -> PublicShortLinkMeta {
    PublicShortLinkMeta {
        id: link.id.clone(),
        code: link.code.clone(),
        title: link.title.clone(),
        target_type: link.target_type,
        platform_filter: link.platform_filter,
        channel_id: link.channel_id.clone(),
        release_id: link.release_id.clone(),
        has_password: link.has_password,
    }
}

fn locked_response(
    public_url: &str,
    app: App,
    short_link: Option<&ShortLink>,
    reason: &'static str,
) -> PublicDistributionResponse {
    PublicDistributionResponse {
        locked: true,
        lock_reason: Some(reason),
        app: to_public_app_info(public_url, app),
        short_link: short_link.map(to_short_link_meta),
        short_code: short_link.map(|l| l.code.clone()),
        channels: Vec::new(),
        active_channel_slug: None,
        platform_filter: short_link.and_then(|l| l.platform_filter),
        pinned_release_id: short_link.and_then(|l| l.release_id.clone()),
        latest_by_platform: HashMap::new(),
        releases: Vec::new(),
        public_url: public_url.to_string(),
    }
}

async fn build_public_payload(
    state: &AppState,
    headers: &HeaderMap,
    jar: &CookieJar,
    app: App,
    requested_channel: Option<&str>,
    short_link: Option<&ShortLink>,
    bypass_app_password: bool,
) -> Result<PublicDistributionResponse, ApiError> {
    let needs_signed_links = match app.visibility {
        AppVisibility::PublicLink => false,
        AppVisibility::Password => {
            if !bypass_app_password {
                let unlocked =
                    has_valid_unlock_cookie(jar, &state.signing_secret, &format!("app:{}", app.id));
                let authed_member = is_authenticated_app_reader(state, headers, jar, &app).await;
                if !unlocked && !authed_member {
                    return Ok(locked_response(
                        &state.config.public_url,
                        app,
                        short_link,
                        "password",
                    ));
                }
            }
            true
        }
        AppVisibility::Private => {
            if !is_authenticated_app_reader(state, headers, jar, &app).await {
                return Ok(locked_response(
                    &state.config.public_url,
                    app,
                    short_link,
                    "private",
                ));
            }
            true
        }
    };

    let channels = state.services.apps.list_channels_public(&app.id).await?;
    let channel_map: HashMap<&str, (&str, &str)> = channels
        .iter()
        .map(|c| (c.id.as_str(), (c.slug.as_str(), c.name.as_str())))
        .collect();

    let active_channel = requested_channel
        .and_then(|slug| channels.iter().find(|c| c.slug == slug))
        .or_else(|| channels.iter().find(|c| c.slug == app.default_channel_slug))
        .or_else(|| channels.first());

    let (active_channel_id, active_channel_slug) = match active_channel {
        Some(ch) => (Some(ch.id.clone()), ch.slug.clone()),
        None => (None, app.default_channel_slug.clone()),
    };

    let platform_filter = short_link.and_then(|l| l.platform_filter);
    let pinned_release_id = short_link.and_then(|l| l.release_id.clone());

    let raw_releases = if let Some(ref pinned_id) = pinned_release_id {
        match state.services.releases.get_release_public(pinned_id).await {
            Ok((rel, _)) if rel.is_enabled => vec![rel],
            _ => Vec::new(),
        }
    } else {
        state
            .services
            .releases
            .list_releases_public(&app.id, active_channel_id, platform_filter, 60)
            .await?
    };

    let mut latest_by_platform: HashMap<String, PublicReleaseEntry> = HashMap::new();
    let mut releases_view = Vec::with_capacity(raw_releases.len());

    for rel in raw_releases {
        let mut urls = build_install_urls(&state.config.public_url, &app.slug, &rel);
        if needs_signed_links {
            attach_signed_download_token(&state.signing_secret, &rel.id, &mut urls);
        }
        let (ch_slug, ch_name) = channel_map
            .get(rel.channel_id.as_str())
            .map(|(s, n)| (Some((*s).to_string()), Some((*n).to_string())))
            .unwrap_or((None, None));
        let key = rel.platform.as_str().to_string();
        let entry = PublicReleaseEntry {
            release: rel,
            channel_slug: ch_slug,
            channel_name: ch_name,
            install_urls: urls,
        };
        latest_by_platform
            .entry(key)
            .or_insert_with(|| entry.clone());
        releases_view.push(entry);
    }

    Ok(PublicDistributionResponse {
        locked: false,
        lock_reason: None,
        app: to_public_app_info(&state.config.public_url, app),
        short_link: short_link.map(to_short_link_meta),
        short_code: short_link.map(|l| l.code.clone()),
        channels,
        active_channel_slug: Some(active_channel_slug),
        platform_filter,
        pinned_release_id,
        latest_by_platform,
        releases: releases_view,
        public_url: state.config.public_url.clone(),
    })
}

fn attach_signed_download_token(secret: &str, release_id: &str, urls: &mut InstallUrls) {
    let sig = sign_scoped_token(secret, &format!("dl:{release_id}"), DOWNLOAD_SIG_TTL_SECS);
    urls.package_url = format!("{}?dl_sig={sig}", urls.package_url);
    if let Some(ref m) = urls.ios_manifest_url {
        let signed_m = format!("{m}?dl_sig={sig}");
        let encoded = utf8_percent_encode(&signed_m, QUERY_VALUE_ENCODE_SET).to_string();
        urls.ios_manifest_url = Some(signed_m);
        urls.ios_itms_url = Some(format!(
            "itms-services://?action=download-manifest&url={encoded}"
        ));
    }
    if let Some(ref m) = urls.harmony_manifest_url {
        let signed_m = format!("{m}?dl_sig={sig}");
        let encoded = utf8_percent_encode(&signed_m, QUERY_VALUE_ENCODE_SET).to_string();
        urls.harmony_manifest_url = Some(signed_m);
        urls.harmony_enterprise_url = Some(format!("store://enterprise/manifest?url={encoded}"));
    }
}

async fn authorize_release_download(
    state: &AppState,
    headers: &HeaderMap,
    jar: &CookieJar,
    app: &App,
    release: &Release,
    dl_sig: Option<&str>,
) -> Result<(), ApiError> {
    if app.visibility == AppVisibility::PublicLink {
        return Ok(());
    }
    if let Some(sig) = dl_sig {
        if verify_scoped_token(&state.signing_secret, &format!("dl:{}", release.id), sig) {
            return Ok(());
        }
    }
    if app.visibility == AppVisibility::Password
        && has_valid_unlock_cookie(jar, &state.signing_secret, &format!("app:{}", app.id))
    {
        return Ok(());
    }
    if is_authenticated_app_reader(state, headers, jar, app).await {
        return Ok(());
    }
    Err(ApiError(DomainError::unauthorized(
        "DOWNLOAD_UNAUTHORIZED",
        "Authentication or password unlock is required to download this build.",
    )))
}

async fn is_authenticated_app_reader(
    state: &AppState,
    headers: &HeaderMap,
    jar: &CookieJar,
    app: &App,
) -> bool {
    let Some(actor) = optional_auth(state, headers, jar).await else {
        return false;
    };
    let member = state
        .db
        .app_repo()
        .find_member(&app.id, &actor.user.id)
        .await
        .ok()
        .flatten();
    Policy::can_read_app(&actor, app, member.as_ref()).is_ok()
}

async fn serve_icon_bytes(state: &AppState, key: &str) -> Result<Response, ApiError> {
    let (bytes, meta) = state.services.storage.get_bytes(key).await?;
    let ct = meta.content_type.unwrap_or_else(|| "image/png".to_string());
    let ct_val =
        HeaderValue::from_str(&ct).unwrap_or_else(|_| HeaderValue::from_static("image/png"));
    Ok((
        [
            (header::CONTENT_TYPE, ct_val),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=86400"),
            ),
        ],
        bytes,
    )
        .into_response())
}
