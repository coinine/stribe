//! `tools`: MCP tool catalog schemas and execution handlers for all 12 Stribe tools (SRP).

use serde_json::{Map, Value, json};
use std::str::FromStr;

use stribe_core::services::{CreateAppInput, UpdateAppInput};
use stribe_core::{
    AppVisibility, AuthActor, DomainError, Platform, Release, StribeServices, TokenScope,
};

use crate::urls::{app_download_page_url, release_install_urls};

/// Structured output returned by an MCP tool invocation.
pub(crate) struct ToolOutput {
    pub summary: String,
    pub data: Value,
}

/// Failure modes for MCP tool invocation distinguishing protocol vs domain errors.
pub(crate) enum ToolError {
    UnknownTool(String),
    InvalidParams(String),
    Domain(DomainError),
}

impl From<DomainError> for ToolError {
    fn from(err: DomainError) -> Self {
        Self::Domain(err)
    }
}

/// Return the complete MCP `tools/list` catalog with JSON Schemas for all 12 tools.
pub(crate) fn tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "get_platform_overview",
            "description": "Retrieve platform-wide Stribe statistics (apps, releases, downloads, users, storage backend) and recent releases across Android, iOS, and HarmonyOS.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "list_apps",
            "description": "List all Stribe applications accessible to the authenticated actor, including latest Android/iOS/HarmonyOS build summaries, download counts, and download page URLs.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "get_app",
            "description": "Get detailed information for a single application by slug, including channels and latest enabled builds per platform (with OTA install URLs).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "slug": {
                        "type": "string",
                        "description": "Unique application slug (e.g. 'acme-mobile')."
                    }
                },
                "required": ["slug"],
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "create_app",
            "description": "Create a new Stribe application. Automatically provisions default 'release' and 'beta' channels accessible at /d/{slug}.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Display name of the application (1-80 characters)."
                    },
                    "slug": {
                        "type": "string",
                        "description": "Optional lowercase URL slug (auto-generated from name if omitted)."
                    },
                    "description": {
                        "type": "string",
                        "description": "Optional human-readable application description."
                    },
                    "visibility": {
                        "type": "string",
                        "enum": ["public_link", "password", "private"],
                        "description": "Download page visibility (defaults to 'public_link')."
                    },
                    "download_password": {
                        "type": "string",
                        "description": "Required when visibility is set to 'password'."
                    }
                },
                "required": ["name"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "update_app",
            "description": "Update an existing application's metadata, visibility, download password, or default channel.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "slug": {
                        "type": "string",
                        "description": "Slug of the application to update."
                    },
                    "name": {
                        "type": "string",
                        "description": "New application display name."
                    },
                    "description": {
                        "type": "string",
                        "description": "New application description."
                    },
                    "visibility": {
                        "type": "string",
                        "enum": ["public_link", "password", "private"],
                        "description": "New download page visibility."
                    },
                    "download_password": {
                        "type": ["string", "null"],
                        "description": "Set a new download password, or pass null to clear it."
                    },
                    "default_channel_slug": {
                        "type": "string",
                        "description": "Existing channel slug to set as the default channel."
                    }
                },
                "required": ["slug"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "list_channels",
            "description": "List all release channels (e.g. 'release', 'beta', 'dev') configured for an application.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "app_slug": {
                        "type": "string",
                        "description": "Target application slug."
                    }
                },
                "required": ["app_slug"],
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "create_channel",
            "description": "Add a new release channel (such as 'dev', 'staging', or 'qa') to an application.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "app_slug": {
                        "type": "string",
                        "description": "Target application slug."
                    },
                    "slug": {
                        "type": "string",
                        "description": "Channel slug (lowercase letters, digits, hyphens)."
                    },
                    "name": {
                        "type": "string",
                        "description": "Human-readable channel display name."
                    },
                    "description": {
                        "type": "string",
                        "description": "Optional channel description."
                    }
                },
                "required": ["app_slug", "slug", "name"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "list_releases",
            "description": "List releases for an application with optional filtering by channel, platform (android/ios/harmony), disabled status, and pagination.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "app_slug": {
                        "type": "string",
                        "description": "Target application slug."
                    },
                    "channel_slug": {
                        "type": "string",
                        "description": "Optional channel slug filter (e.g. 'release', 'beta')."
                    },
                    "platform": {
                        "type": "string",
                        "enum": ["android", "ios", "harmony"],
                        "description": "Optional mobile platform filter."
                    },
                    "include_disabled": {
                        "type": "boolean",
                        "description": "Include disabled releases (defaults to false)."
                    },
                    "limit": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": 200,
                        "description": "Maximum number of releases to return (defaults to 20)."
                    },
                    "offset": {
                        "type": "integer",
                        "minimum": 0,
                        "description": "Pagination offset (defaults to 0)."
                    }
                },
                "required": ["app_slug"],
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "get_release",
            "description": "Get complete metadata for a single release including SHA-256 checksum, platform metadata, and computed OTA install URLs (APK link, iOS itms-services://, HarmonyOS store://enterprise/manifest).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "release_id": {
                        "type": "string",
                        "description": "Unique release ID."
                    }
                },
                "required": ["release_id"],
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "update_release",
            "description": "Edit a release's changelog or enable/disable its public availability.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "release_id": {
                        "type": "string",
                        "description": "Unique release ID."
                    },
                    "changelog": {
                        "type": "string",
                        "description": "Updated release notes / changelog text."
                    },
                    "is_enabled": {
                        "type": "boolean",
                        "description": "Whether this release is enabled for public installation."
                    }
                },
                "required": ["release_id"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "delete_release",
            "description": "Permanently delete a release record and remove its binary artifact and icon from object storage.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "release_id": {
                        "type": "string",
                        "description": "Unique release ID to delete."
                    }
                },
                "required": ["release_id"],
                "additionalProperties": false
            },
            "annotations": { "destructiveHint": true }
        }),
        json!({
            "name": "get_install_links",
            "description": "Return ready-to-share /d/{slug} download page URL and latest Android (.apk), iOS (itms-services://), and HarmonyOS (store://enterprise/manifest) install links for an app in one call.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "app_slug": {
                        "type": "string",
                        "description": "Target application slug."
                    },
                    "channel_slug": {
                        "type": "string",
                        "description": "Optional channel slug (defaults to the app's default channel)."
                    }
                },
                "required": ["app_slug"],
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true }
        }),
    ]
}

/// Dispatch an MCP `tools/call` invocation to its domain service handler.
pub(crate) async fn dispatch_tool(
    services: &StribeServices,
    public_url: &str,
    actor: &AuthActor,
    name: &str,
    args: &Map<String, Value>,
) -> Result<ToolOutput, ToolError> {
    match name {
        "get_platform_overview" => handle_get_platform_overview(services, public_url, actor).await,
        "list_apps" => handle_list_apps(services, public_url, actor).await,
        "get_app" => handle_get_app(services, public_url, actor, args).await,
        "create_app" => handle_create_app(services, public_url, actor, args).await,
        "update_app" => handle_update_app(services, actor, args).await,
        "list_channels" => handle_list_channels(services, actor, args).await,
        "create_channel" => handle_create_channel(services, actor, args).await,
        "list_releases" => handle_list_releases(services, public_url, actor, args).await,
        "get_release" => handle_get_release(services, public_url, actor, args).await,
        "update_release" => handle_update_release(services, actor, args).await,
        "delete_release" => handle_delete_release(services, actor, args).await,
        "get_install_links" => handle_get_install_links(services, public_url, actor, args).await,
        other => Err(ToolError::UnknownTool(other.to_string())),
    }
}

async fn handle_get_platform_overview(
    services: &StribeServices,
    public_url: &str,
    actor: &AuthActor,
) -> Result<ToolOutput, ToolError> {
    let overview = services.apps.platform_overview(actor).await?;
    let recent: Vec<Value> = overview
        .recent_releases
        .iter()
        .map(|item| {
            let urls = release_install_urls(
                public_url,
                &item.release.id,
                item.release.platform,
                item.release.icon_key.is_some(),
            );
            json!({
                "app_slug": item.app_slug,
                "app_name": item.app_name,
                "channel_slug": item.channel_slug,
                "channel_name": item.channel_name,
                "release": item.release,
                "install_urls": urls,
            })
        })
        .collect();

    let summary = format!(
        "Stribe overview: {} apps, {} releases, {} downloads, {} users (storage: {}). Recent builds: {}.",
        overview.total_apps,
        overview.total_releases,
        overview.total_downloads,
        overview.total_users,
        overview.storage_backend,
        recent.len()
    );
    let data = json!({
        "public_url": public_url,
        "total_apps": overview.total_apps,
        "total_releases": overview.total_releases,
        "total_downloads": overview.total_downloads,
        "total_users": overview.total_users,
        "storage_backend": overview.storage_backend,
        "recent_releases": recent,
    });
    Ok(ToolOutput { summary, data })
}

async fn handle_list_apps(
    services: &StribeServices,
    public_url: &str,
    actor: &AuthActor,
) -> Result<ToolOutput, ToolError> {
    let apps = services.apps.list_apps(actor).await?;
    let items: Vec<Value> = apps
        .iter()
        .map(|view| {
            let download_page_url = app_download_page_url(public_url, &view.app.slug, None);
            json!({
                "app": view.app,
                "channels_count": view.channels_count,
                "releases_count": view.releases_count,
                "total_downloads": view.total_downloads,
                "latest_by_platform": view.latest_by_platform,
                "download_page_url": download_page_url,
            })
        })
        .collect();

    let summary = if apps.is_empty() {
        "No accessible applications found.".to_string()
    } else {
        let names: Vec<String> = apps
            .iter()
            .map(|a| format!("{} (/{})", a.app.name, a.app.slug))
            .collect();
        format!("Found {} apps: {}.", apps.len(), names.join(", "))
    };

    Ok(ToolOutput {
        summary,
        data: json!({ "count": items.len(), "apps": items }),
    })
}

async fn handle_get_app(
    services: &StribeServices,
    public_url: &str,
    actor: &AuthActor,
    args: &Map<String, Value>,
) -> Result<ToolOutput, ToolError> {
    let slug = required_str(args, "slug")?;
    let app = services.apps.get_app_by_slug(actor, slug).await?;
    let channels = services.apps.list_channels(actor, slug).await?;

    let latest_by_platform =
        fetch_latest_platform_entries(services, public_url, actor, &app.slug, None).await?;
    let download_page_url = app_download_page_url(public_url, &app.slug, None);

    let summary = format!(
        "App '{}' (/{}) — {} channels, {} active platform builds. Download page: {}",
        app.name,
        app.slug,
        channels.len(),
        latest_by_platform.len(),
        download_page_url
    );

    Ok(ToolOutput {
        summary,
        data: json!({
            "app": app,
            "download_page_url": download_page_url,
            "channels": channels,
            "latest_by_platform": latest_by_platform,
        }),
    })
}

async fn handle_create_app(
    services: &StribeServices,
    public_url: &str,
    actor: &AuthActor,
    args: &Map<String, Value>,
) -> Result<ToolOutput, ToolError> {
    let name = required_str(args, "name")?.to_string();
    let slug = optional_str(args, "slug")?.map(ToString::to_string);
    let description = optional_str(args, "description")?.map(ToString::to_string);
    let visibility = match optional_str(args, "visibility")? {
        Some(v) => Some(AppVisibility::from_str(v)?),
        None => None,
    };
    let download_password = optional_str(args, "download_password")?.map(ToString::to_string);

    let (app, channels) = services
        .apps
        .create_app(
            actor,
            CreateAppInput {
                name,
                slug,
                description,
                visibility,
                download_password,
            },
            None,
        )
        .await?;

    let download_page_url = app_download_page_url(public_url, &app.slug, None);
    let summary = format!(
        "Created app '{}' (/{}) with {} default channels. Download page: {}.",
        app.name,
        app.slug,
        channels.len(),
        download_page_url
    );

    Ok(ToolOutput {
        summary,
        data: json!({
            "app": app,
            "channels": channels,
            "download_page_url": download_page_url,
        }),
    })
}

async fn handle_update_app(
    services: &StribeServices,
    actor: &AuthActor,
    args: &Map<String, Value>,
) -> Result<ToolOutput, ToolError> {
    let slug = required_str(args, "slug")?;
    let name = optional_str(args, "name")?.map(ToString::to_string);
    let description = optional_str(args, "description")?.map(ToString::to_string);
    let visibility = match optional_str(args, "visibility")? {
        Some(v) => Some(AppVisibility::from_str(v)?),
        None => None,
    };
    let download_password = match args.get("download_password") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::String(s)) => Some(Some(s.clone())),
        Some(_) => {
            return Err(ToolError::InvalidParams(
                "'download_password' must be a string or null.".to_string(),
            ));
        }
    };
    let default_channel_slug = optional_str(args, "default_channel_slug")?.map(ToString::to_string);

    let app = services
        .apps
        .update_app(
            actor,
            slug,
            UpdateAppInput {
                name,
                description,
                visibility,
                download_password,
                default_channel_slug,
            },
        )
        .await?;

    let summary = format!(
        "Updated app '{}' (/{}) — visibility: {}, default channel: {}.",
        app.name,
        app.slug,
        app.visibility.as_str(),
        app.default_channel_slug
    );
    Ok(ToolOutput {
        summary,
        data: json!({ "app": app }),
    })
}

async fn handle_list_channels(
    services: &StribeServices,
    actor: &AuthActor,
    args: &Map<String, Value>,
) -> Result<ToolOutput, ToolError> {
    let app_slug = required_str(args, "app_slug")?;
    let channels = services.apps.list_channels(actor, app_slug).await?;
    let slugs: Vec<&str> = channels.iter().map(|c| c.slug.as_str()).collect();
    let summary = format!(
        "App '{}' has {} channels: {}.",
        app_slug,
        channels.len(),
        slugs.join(", ")
    );
    Ok(ToolOutput {
        summary,
        data: json!({ "app_slug": app_slug, "channels": channels }),
    })
}

async fn handle_create_channel(
    services: &StribeServices,
    actor: &AuthActor,
    args: &Map<String, Value>,
) -> Result<ToolOutput, ToolError> {
    let app_slug = required_str(args, "app_slug")?;
    let slug = required_str(args, "slug")?;
    let name = required_str(args, "name")?;
    let description = optional_str(args, "description")?;

    let channel = services
        .apps
        .create_channel(actor, app_slug, slug, name, description)
        .await?;
    let summary = format!(
        "Created channel '{}' ({}) on app '{}'.",
        channel.name, channel.slug, app_slug
    );
    Ok(ToolOutput {
        summary,
        data: json!({ "channel": channel }),
    })
}

async fn handle_list_releases(
    services: &StribeServices,
    public_url: &str,
    actor: &AuthActor,
    args: &Map<String, Value>,
) -> Result<ToolOutput, ToolError> {
    let app_slug = required_str(args, "app_slug")?;
    let channel_slug = optional_str(args, "channel_slug")?;
    let platform = match optional_str(args, "platform")? {
        Some(p) => Some(Platform::from_str(p)?),
        None => None,
    };
    let include_disabled = optional_bool(args, "include_disabled")?.unwrap_or(false);
    let limit = optional_i64(args, "limit")?.unwrap_or(20);
    let offset = optional_i64(args, "offset")?.unwrap_or(0);

    let releases = services
        .releases
        .list_releases(
            actor,
            app_slug,
            channel_slug,
            platform,
            include_disabled,
            limit,
            offset,
        )
        .await?;

    let items: Vec<Value> = releases
        .iter()
        .map(|rel| enrich_release(public_url, rel))
        .collect();
    let summary = format!(
        "Found {} releases for app '{}'{}{}.",
        releases.len(),
        app_slug,
        channel_slug
            .map(|c| format!(" in channel '{c}'"))
            .unwrap_or_default(),
        platform
            .map(|p| format!(" on {}", p.display_name()))
            .unwrap_or_default()
    );
    Ok(ToolOutput {
        summary,
        data: json!({ "app_slug": app_slug, "count": items.len(), "releases": items }),
    })
}

async fn handle_get_release(
    services: &StribeServices,
    public_url: &str,
    actor: &AuthActor,
    args: &Map<String, Value>,
) -> Result<ToolOutput, ToolError> {
    let release_id = required_str(args, "release_id")?;
    let release = services.releases.get_release(actor, release_id).await?;
    let install_urls = release_install_urls(
        public_url,
        &release.id,
        release.platform,
        release.icon_key.is_some(),
    );
    let summary = format!(
        "{} {} ({}) #{} — {} bytes, sha256 {}, install: {}",
        release.platform.display_name(),
        release.version_name,
        release.version_code,
        release.release_number,
        release.file_size,
        release.sha256,
        install_urls.primary_install_url
    );
    Ok(ToolOutput {
        summary,
        data: json!({
            "release": release,
            "install_urls": install_urls,
        }),
    })
}

async fn handle_update_release(
    services: &StribeServices,
    actor: &AuthActor,
    args: &Map<String, Value>,
) -> Result<ToolOutput, ToolError> {
    let release_id = required_str(args, "release_id")?;
    let changelog = optional_str(args, "changelog")?.map(ToString::to_string);
    let is_enabled = optional_bool(args, "is_enabled")?;

    let release = services
        .releases
        .update_release(actor, release_id, changelog, is_enabled)
        .await?;
    let summary = format!(
        "Updated release {} ({} {} #{}) — enabled: {}.",
        release.id,
        release.platform.display_name(),
        release.version_name,
        release.release_number,
        release.is_enabled
    );
    Ok(ToolOutput {
        summary,
        data: json!({ "release": release }),
    })
}

async fn handle_delete_release(
    services: &StribeServices,
    actor: &AuthActor,
    args: &Map<String, Value>,
) -> Result<ToolOutput, ToolError> {
    let release_id = required_str(args, "release_id")?;
    services.releases.delete_release(actor, release_id).await?;
    let summary = format!("Deleted release '{release_id}' and cleaned up its storage artifacts.");
    Ok(ToolOutput {
        summary,
        data: json!({ "deleted": true, "release_id": release_id }),
    })
}

async fn handle_get_install_links(
    services: &StribeServices,
    public_url: &str,
    actor: &AuthActor,
    args: &Map<String, Value>,
) -> Result<ToolOutput, ToolError> {
    let app_slug = required_str(args, "app_slug")?;
    let requested_channel = optional_str(args, "channel_slug")?;

    let app = services.apps.get_app_by_slug(actor, app_slug).await?;
    let channels = services.apps.list_channels(actor, app_slug).await?;

    let target_channel_slug = requested_channel
        .filter(|s| !s.is_empty())
        .unwrap_or(&app.default_channel_slug);
    let target_channel = channels
        .iter()
        .find(|c| c.slug == target_channel_slug)
        .ok_or_else(|| {
            DomainError::not_found(
                "CHANNEL_NOT_FOUND",
                format!(
                    "Channel '{target_channel_slug}' not found on app '{}'.",
                    app.slug
                ),
            )
        })?;

    let download_page_url = app_download_page_url(
        public_url,
        &app.slug,
        requested_channel.filter(|s| !s.is_empty()),
    );

    let mut platforms_map = Map::new();
    let mut summary_parts = vec![format!("{} ({} channel)", app.name, target_channel.slug)];
    summary_parts.push(format!("Download page: {download_page_url}"));

    for platform in Platform::ALL {
        let mut list = services
            .releases
            .list_releases(
                actor,
                &app.slug,
                Some(&target_channel.slug),
                Some(platform),
                false,
                1,
                0,
            )
            .await?;

        if let Some(rel) = list.pop() {
            let urls =
                release_install_urls(public_url, &rel.id, rel.platform, rel.icon_key.is_some());
            summary_parts.push(format!(
                "{}: {} ({}) -> {}",
                platform.display_name(),
                rel.version_name,
                rel.version_code,
                urls.primary_install_url
            ));
            platforms_map.insert(
                platform.as_str().to_string(),
                json!({
                    "release_id": rel.id,
                    "release_number": rel.release_number,
                    "version_name": rel.version_name,
                    "version_code": rel.version_code,
                    "bundle_id": rel.bundle_id,
                    "file_size": rel.file_size,
                    "sha256": rel.sha256,
                    "changelog": rel.changelog,
                    "created_at": rel.created_at,
                    "install_urls": urls,
                }),
            );
        } else {
            platforms_map.insert(platform.as_str().to_string(), Value::Null);
        }
    }

    Ok(ToolOutput {
        summary: summary_parts.join("\n"),
        data: json!({
            "app": {
                "id": app.id,
                "slug": app.slug,
                "name": app.name,
                "visibility": app.visibility,
                "default_channel_slug": app.default_channel_slug,
            },
            "channel": target_channel,
            "download_page_url": download_page_url,
            "platforms": Value::Object(platforms_map),
        }),
    })
}

/// Fetch latest enabled builds per platform, falling back to app summary when `releases:read` is absent.
pub(crate) async fn fetch_latest_platform_entries(
    services: &StribeServices,
    public_url: &str,
    actor: &AuthActor,
    app_slug: &str,
    channel_slug: Option<&str>,
) -> Result<Vec<Value>, ToolError> {
    if actor.has_scope(TokenScope::ReleasesRead) {
        let mut out = Vec::new();
        for platform in Platform::ALL {
            let mut rels = services
                .releases
                .list_releases(actor, app_slug, channel_slug, Some(platform), false, 1, 0)
                .await?;
            if let Some(rel) = rels.pop() {
                out.push(enrich_release(public_url, &rel));
            }
        }
        return Ok(out);
    }

    let summaries = services.apps.list_apps(actor).await?;
    let matched = summaries.into_iter().find(|s| s.app.slug == app_slug);
    let entries = matched
        .map(|s| {
            s.latest_by_platform
                .into_iter()
                .filter(|item| channel_slug.is_none_or(|c| c == item.channel_slug))
                .map(|item| {
                    let urls =
                        release_install_urls(public_url, &item.release_id, item.platform, false);
                    json!({
                        "summary": item,
                        "install_urls": urls,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(entries)
}

pub(crate) fn enrich_release(public_url: &str, release: &Release) -> Value {
    let install_urls = release_install_urls(
        public_url,
        &release.id,
        release.platform,
        release.icon_key.is_some(),
    );
    json!({
        "release": release,
        "install_urls": install_urls,
    })
}

fn required_str<'a>(args: &'a Map<String, Value>, key: &str) -> Result<&'a str, ToolError> {
    match args.get(key) {
        Some(Value::String(s)) if !s.trim().is_empty() => Ok(s.trim()),
        Some(Value::String(_)) => Err(ToolError::InvalidParams(format!(
            "Parameter '{key}' must be a non-empty string."
        ))),
        Some(_) => Err(ToolError::InvalidParams(format!(
            "Parameter '{key}' must be a string."
        ))),
        None => Err(ToolError::InvalidParams(format!(
            "Missing required parameter '{key}'."
        ))),
    }
}

fn optional_str<'a>(args: &'a Map<String, Value>, key: &str) -> Result<Option<&'a str>, ToolError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err(ToolError::InvalidParams(format!(
            "Parameter '{key}' must be a string."
        ))),
    }
}

fn optional_bool(args: &Map<String, Value>, key: &str) -> Result<Option<bool>, ToolError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(ToolError::InvalidParams(format!(
            "Parameter '{key}' must be a boolean."
        ))),
    }
}

fn optional_i64(args: &Map<String, Value>, key: &str) -> Result<Option<i64>, ToolError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n.as_i64().map(Some).ok_or_else(|| {
            ToolError::InvalidParams(format!("Parameter '{key}' must be an integer."))
        }),
        Some(_) => Err(ToolError::InvalidParams(format!(
            "Parameter '{key}' must be an integer."
        ))),
    }
}
