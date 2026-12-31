//! `routes::assets`: Embedded React SPA asset server (`rust-embed`) with runtime subpath
//! (`<base href>` / `<meta name="stribe-base-path">`) injection and server-side `<title>` /
//! OpenGraph metadata injection for `/d/{slug}` links.

use axum::extract::State;
use axum::http::{StatusCode, Uri, header};
use axum::response::{Html, IntoResponse, Response};
use rust_embed::Embed;

use crate::state::AppState;

#[derive(Embed)]
#[folder = "../../web/dist"]
struct WebAssets;

pub async fn serve_spa(State(state): State<AppState>, uri: Uri) -> Response {
    let raw_path = uri.path().trim_start_matches('/');

    // Never shadow API / download / OTA routes with index.html.
    if raw_path.starts_with("api/")
        || raw_path.starts_with("dl/")
        || raw_path.starts_with("ota/")
        || raw_path == "mcp"
    {
        return (StatusCode::NOT_FOUND, "Not Found").into_response();
    }

    // Serve exact static asset when present.
    if !raw_path.is_empty() {
        if let Some(file) = WebAssets::get(raw_path) {
            let mime = mime_guess::from_path(raw_path).first_or_octet_stream();
            let cache = if raw_path.starts_with("assets/") {
                "public, max-age=31536000, immutable"
            } else {
                "public, max-age=300"
            };
            return (
                [
                    (header::CONTENT_TYPE, mime.as_ref().to_string()),
                    (header::CACHE_CONTROL, cache.to_string()),
                ],
                file.data.into_owned(),
            )
                .into_response();
        }
    }

    // SPA fallback: inject runtime base path (supports root `/` and subdirectories like `/stribe/`)
    // plus dynamic title & OpenGraph cards for `/d/:slug` so WeChat / DingTalk / Feishu previews
    // show the real App name & icon.
    let Some(index_file) = WebAssets::get("index.html") else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "Stribe web console assets are not bundled. Build `web/` first.",
        )
            .into_response();
    };
    let mut html = String::from_utf8_lossy(&index_file.data).into_owned();
    let base_path = state.config.base_path();
    inject_base_tags(&mut html, &base_path);

    if let Some(meta) = resolve_og_meta(&state, raw_path).await {
        let escaped_title = html_escape(&meta.title);
        let escaped_desc = html_escape(&meta.description);
        let mut tags = format!(
            r#"<meta property="og:title" content="{escaped_title}">
    <meta property="og:description" content="{escaped_desc}">
    <meta property="og:type" content="website">"#
        );
        if let Some(img) = meta.image_url {
            tags.push_str(&format!(
                "\n    <meta property=\"og:image\" content=\"{}\">",
                html_escape(&img)
            ));
        }
        if let Some(start) = html.find("<title>") {
            if let Some(end_rel) = html[start..].find("</title>") {
                let end = start + end_rel + "</title>".len();
                html.replace_range(
                    start..end,
                    &format!("<title>{escaped_title}</title>\n    {tags}"),
                );
            }
        }
    }

    ([(header::CACHE_CONTROL, "no-cache")], Html(html)).into_response()
}

/// Inject `<base href="...">` and `<meta name="stribe-base-path" content="...">` into `index.html`,
/// replacing existing tags regardless of Vite minification format.
fn inject_base_tags(html: &mut String, base_path: &str) {
    let base_href = if base_path.is_empty() {
        "/".to_string()
    } else {
        format!("{base_path}/")
    };
    let base_tag = format!(r#"<base href="{}" />"#, html_escape(&base_href));
    let meta_tag = format!(
        r#"<meta name="stribe-base-path" content="{}" />"#,
        html_escape(base_path)
    );

    if !replace_tag(html, "<base ", &base_tag) {
        insert_after_head(html, &base_tag);
    }
    if !replace_tag(html, r#"<meta name="stribe-base-path""#, &meta_tag) {
        insert_after_head(html, &meta_tag);
    }
}

fn replace_tag(html: &mut String, prefix: &str, replacement: &str) -> bool {
    let Some(start) = html.find(prefix) else {
        return false;
    };
    let Some(end_rel) = html[start..].find('>') else {
        return false;
    };
    let end = start + end_rel + 1;
    html.replace_range(start..end, replacement);
    true
}

fn insert_after_head(html: &mut String, snippet: &str) {
    if let Some(idx) = html.find("<head>") {
        let pos = idx + "<head>".len();
        html.insert_str(pos, &format!("\n    {snippet}"));
    }
}

struct OgMeta {
    title: String,
    description: String,
    image_url: Option<String>,
}

async fn resolve_og_meta(state: &AppState, path: &str) -> Option<OgMeta> {
    if let Some(slug) = path
        .strip_prefix("d/")
        .map(|s| s.split('/').next().unwrap_or(""))
    {
        if slug.is_empty() {
            return None;
        }
        let app = state
            .services
            .apps
            .get_app_public_by_slug(slug)
            .await
            .ok()?;
        let image_url = app
            .icon_key
            .map(|_| format!("{}/dl/apps/{}/icon", state.config.public_url, app.slug));
        return Some(OgMeta {
            title: format!("{} — Stribe", app.name),
            description: if app.description.is_empty() {
                format!("Download {} for Android, iOS, and HarmonyOS", app.name)
            } else {
                app.description
            },
            image_url,
        });
    }
    None
}

fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
