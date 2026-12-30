//! `resources`: MCP resources (`stribe://overview`, `stribe://apps`, `stribe://apps/{slug}`)
//! and reusable AI prompt templates (`release_notes_summary`, `qa_distribution_message`) (SRP).

use serde_json::{Map, Value, json};

use stribe_core::{AuthActor, DomainError, Platform, StribeServices};

use crate::tools::{enrich_short_link, fetch_latest_platform_entries, select_best_short_link};
use crate::urls::{app_download_page_url, release_install_urls, short_link_url};

/// Failure modes for MCP resource and prompt operations.
pub(crate) enum ResourceError {
    NotFound(String),
    InvalidParams(String),
    Domain(DomainError),
}

impl From<DomainError> for ResourceError {
    fn from(err: DomainError) -> Self {
        Self::Domain(err)
    }
}

/// Static MCP resource descriptors returned by `resources/list`.
pub(crate) fn list_resources() -> Value {
    json!({
        "resources": [
            {
                "uri": "stribe://overview",
                "name": "Platform Overview",
                "description": "Platform totals (apps, releases, downloads, short links, users) and recent tri-platform builds.",
                "mimeType": "application/json"
            },
            {
                "uri": "stribe://apps",
                "name": "Applications Catalog",
                "description": "All Stribe applications accessible to the caller with latest platform summaries and short links.",
                "mimeType": "application/json"
            }
        ]
    })
}

/// Dynamic MCP resource templates returned by `resources/templates/list`.
pub(crate) fn list_resource_templates() -> Value {
    json!({
        "resourceTemplates": [
            {
                "uriTemplate": "stribe://apps/{slug}",
                "name": "Application Detail",
                "description": "Detailed metadata, channels, latest builds per platform, and short links for a single app slug.",
                "mimeType": "application/json"
            }
        ]
    })
}

/// Read an MCP resource URI (`stribe://overview`, `stribe://apps`, or `stribe://apps/{slug}`).
pub(crate) async fn read_resource(
    services: &StribeServices,
    public_url: &str,
    actor: &AuthActor,
    uri: &str,
) -> Result<Value, ResourceError> {
    let payload = if uri == "stribe://overview" {
        let overview = services.apps.platform_overview(actor).await?;
        json!({
            "public_url": public_url,
            "overview": overview,
        })
    } else if uri == "stribe://apps" {
        let apps = services.apps.list_apps(actor).await?;
        let items: Vec<Value> = apps
            .into_iter()
            .map(|view| {
                let download_page_url = app_download_page_url(public_url, &view.app.slug, None);
                let primary_short_url = view
                    .primary_short_code
                    .as_deref()
                    .map(|c| short_link_url(public_url, c));
                json!({
                    "app": view.app,
                    "channels_count": view.channels_count,
                    "releases_count": view.releases_count,
                    "total_downloads": view.total_downloads,
                    "latest_by_platform": view.latest_by_platform,
                    "primary_short_code": view.primary_short_code,
                    "primary_short_url": primary_short_url,
                    "download_page_url": download_page_url,
                })
            })
            .collect();
        json!({ "count": items.len(), "apps": items })
    } else if let Some(slug) = uri.strip_prefix("stribe://apps/") {
        let slug = slug.trim();
        if slug.is_empty() || slug.contains('/') {
            return Err(ResourceError::NotFound(format!(
                "Invalid application resource URI '{uri}'."
            )));
        }
        let app = services.apps.get_app_by_slug(actor, slug).await?;
        let channels = services.apps.list_channels(actor, slug).await?;
        let short_links = services
            .short_links
            .list_short_links(actor, Some(slug))
            .await?;
        let latest_by_platform =
            fetch_latest_platform_entries(services, public_url, actor, &app.slug, None)
                .await
                .map_err(|e| match e {
                    crate::tools::ToolError::Domain(d) => ResourceError::Domain(d),
                    crate::tools::ToolError::InvalidParams(m) => ResourceError::InvalidParams(m),
                    crate::tools::ToolError::UnknownTool(m) => ResourceError::NotFound(m),
                })?;

        let links_json: Vec<Value> = short_links
            .iter()
            .map(|l| enrich_short_link(public_url, l))
            .collect();
        json!({
            "app": app,
            "download_page_url": app_download_page_url(public_url, slug, None),
            "channels": channels,
            "latest_by_platform": latest_by_platform,
            "short_links": links_json,
        })
    } else {
        return Err(ResourceError::NotFound(format!(
            "Unknown Stribe resource URI '{uri}'. Supported URIs: stribe://overview, stribe://apps, stribe://apps/{{slug}}."
        )));
    };

    let text = serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string());
    Ok(json!({
        "contents": [
            {
                "uri": uri,
                "mimeType": "application/json",
                "text": text
            }
        ]
    }))
}

/// Prompt definitions returned by `prompts/list`.
pub(crate) fn list_prompts() -> Value {
    json!({
        "prompts": [
            {
                "name": "release_notes_summary",
                "description": "Summarize recent release changelogs across Android, iOS, and HarmonyOS for a Stribe application.",
                "arguments": [
                    {
                        "name": "app_slug",
                        "description": "Target Stribe application slug.",
                        "required": true
                    },
                    {
                        "name": "channel_slug",
                        "description": "Optional channel slug (e.g. 'release', 'beta').",
                        "required": false
                    },
                    {
                        "name": "limit",
                        "description": "Number of recent releases to inspect (default 10).",
                        "required": false
                    }
                ]
            },
            {
                "name": "qa_distribution_message",
                "description": "Draft a ready-to-send QA / internal testing announcement with short link, download page, and Android/iOS/HarmonyOS install links.",
                "arguments": [
                    {
                        "name": "app_slug",
                        "description": "Target Stribe application slug.",
                        "required": true
                    },
                    {
                        "name": "channel_slug",
                        "description": "Optional channel slug (defaults to app default channel).",
                        "required": false
                    },
                    {
                        "name": "language",
                        "description": "Output language preference (e.g. 'zh-CN' or 'en-US', defaults to 'zh-CN').",
                        "required": false
                    }
                ]
            }
        ]
    })
}

/// Render a prompt with live Stribe application/release data for `prompts/get`.
pub(crate) async fn get_prompt(
    services: &StribeServices,
    public_url: &str,
    actor: &AuthActor,
    name: &str,
    arguments: &Map<String, Value>,
) -> Result<Value, ResourceError> {
    match name {
        "release_notes_summary" => {
            let app_slug = prompt_required_str(arguments, "app_slug")?;
            let channel_slug = prompt_optional_str(arguments, "channel_slug");
            let limit = arguments
                .get("limit")
                .and_then(|v| {
                    v.as_i64()
                        .or_else(|| v.as_str().and_then(|s| s.parse::<i64>().ok()))
                })
                .unwrap_or(10)
                .clamp(1, 50);

            let app = services.apps.get_app_by_slug(actor, app_slug).await?;
            let releases = services
                .releases
                .list_releases(actor, app_slug, channel_slug, None, false, limit, 0)
                .await?;

            let mut lines = Vec::new();
            for rel in &releases {
                let notes = if rel.changelog.is_empty() {
                    "(no changelog provided)"
                } else {
                    rel.changelog.as_str()
                };
                lines.push(format!(
                    "- [{} {} ({}) #{} | {}] {}",
                    rel.platform.display_name(),
                    rel.version_name,
                    rel.version_code,
                    rel.release_number,
                    rel.created_at.format("%Y-%m-%d %H:%M UTC"),
                    notes
                ));
            }
            let release_block = if lines.is_empty() {
                "No enabled releases found for the selected filter.".to_string()
            } else {
                lines.join("\n")
            };

            let channel_label = channel_slug.unwrap_or("all channels");
            let prompt_text = format!(
                "Summarize the recent mobile builds for '{}' (slug: {}, scope: {}). Group key changes by platform (Android, iOS, HarmonyOS), highlight version bumps, and flag any missing changelog details.\n\nRecent releases:\n{}",
                app.name, app.slug, channel_label, release_block
            );

            Ok(json!({
                "description": format!("Release notes summary prompt for '{}'", app.name),
                "messages": [
                    {
                        "role": "user",
                        "content": {
                            "type": "text",
                            "text": prompt_text
                        }
                    }
                ]
            }))
        }
        "qa_distribution_message" => {
            let app_slug = prompt_required_str(arguments, "app_slug")?;
            let requested_channel = prompt_optional_str(arguments, "channel_slug");
            let language = prompt_optional_str(arguments, "language").unwrap_or("zh-CN");

            let app = services.apps.get_app_by_slug(actor, app_slug).await?;
            let channels = services.apps.list_channels(actor, app_slug).await?;
            let target_slug = requested_channel.unwrap_or(&app.default_channel_slug);
            let target_channel =
                channels
                    .iter()
                    .find(|c| c.slug == target_slug)
                    .ok_or_else(|| {
                        DomainError::not_found(
                            "CHANNEL_NOT_FOUND",
                            format!("Channel '{target_slug}' not found on app '{}'.", app.slug),
                        )
                    })?;

            let short_links = services
                .short_links
                .list_short_links(actor, Some(&app.slug))
                .await?;
            let best_short = select_best_short_link(
                &short_links,
                requested_channel.is_some(),
                &target_channel.id,
            )
            .map(|l| short_link_url(public_url, &l.code));
            let download_page = app_download_page_url(public_url, &app.slug, requested_channel);

            let mut platform_lines = Vec::new();
            for platform in Platform::ALL {
                let mut rels = services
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
                if let Some(rel) = rels.pop() {
                    let urls = release_install_urls(
                        public_url,
                        &rel.id,
                        rel.platform,
                        rel.icon_key.is_some(),
                    );
                    platform_lines.push(format!(
                        "- {}: v{} ({}) #{} | install: {} | changelog: {}",
                        platform.display_name(),
                        rel.version_name,
                        rel.version_code,
                        rel.release_number,
                        urls.primary_install_url,
                        if rel.changelog.is_empty() {
                            "N/A"
                        } else {
                            rel.changelog.as_str()
                        }
                    ));
                }
            }

            let builds_block = if platform_lines.is_empty() {
                "No enabled builds uploaded to this channel yet.".to_string()
            } else {
                platform_lines.join("\n")
            };

            let short_line = best_short
                .map(|u| format!("Short link: {u}\n"))
                .unwrap_or_default();

            let prompt_text = format!(
                "Write a concise, clear internal QA build distribution announcement in {language} suitable for Slack / WeChat / Feishu / DingTalk.\n\nApplication: {} (/{})\nChannel: {} ({})\n{short_line}Download page: {download_page}\nLatest builds:\n{builds_block}\n\nRemind iOS and HarmonyOS testers to open the link in Safari or the system browser if viewing inside WeChat/Feishu/DingTalk.",
                app.name, app.slug, target_channel.name, target_channel.slug
            );

            Ok(json!({
                "description": format!("QA distribution announcement prompt for '{}'", app.name),
                "messages": [
                    {
                        "role": "user",
                        "content": {
                            "type": "text",
                            "text": prompt_text
                        }
                    }
                ]
            }))
        }
        other => Err(ResourceError::InvalidParams(format!(
            "Unknown prompt '{other}'. Available prompts: release_notes_summary, qa_distribution_message."
        ))),
    }
}

fn prompt_required_str<'a>(
    args: &'a Map<String, Value>,
    key: &str,
) -> Result<&'a str, ResourceError> {
    match args.get(key) {
        Some(Value::String(s)) if !s.trim().is_empty() => Ok(s.trim()),
        _ => Err(ResourceError::InvalidParams(format!(
            "Missing or empty required prompt argument '{key}'."
        ))),
    }
}

fn prompt_optional_str<'a>(args: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}
