//! `llms`: Generates an AI-agent-friendly `/llms.txt` description of this Stribe instance.
//!
//! Single responsibility: expose concise machine-oriented capabilities, MCP setup, and API examples.

pub fn render_llms_txt(public_url: &str, storage_backend: &str) -> String {
    let base = public_url.trim_end_matches('/');
    format!(
        r#"# Stribe — Internal App Distribution Platform

> Self-hosted Rust App Distribution Platform for Android (.apk), iOS (.ipa), and HarmonyOS NEXT (.hap).
> Metadata: SQLite (WAL) | Artifacts: {storage_backend} | License: Apache-2.0

## Base URL
- Web & API: `{base}`
- OpenAPI 3.1: `{base}/api/v1/openapi.json`
- MCP Endpoint (Streamable HTTP JSON-RPC 2.0): `{base}/mcp`

## Authentication
Pass a Scoped Personal Access Token via HTTP header:
`Authorization: Bearer stb_<token>`

Scopes: `apps:read`, `apps:write`, `releases:read`, `releases:write`, `shortlinks:write`, `mcp`, `admin`.

## MCP Integration
Connect any MCP client (Cursor, Claude Desktop, Codex, T3 Code) using Streamable HTTP:
```json
{{
  "mcpServers": {{
    "stribe": {{
      "url": "{base}/mcp",
      "headers": {{
        "Authorization": "Bearer stb_YOUR_TOKEN"
      }}
    }}
  }}
}}
```

Available MCP tools:
- `get_platform_overview` — Fleet statistics and recent builds
- `list_apps`, `get_app`, `create_app`, `update_app` — Manage multi-platform applications
- `list_channels`, `create_channel` — Manage release channels (release, beta, dev)
- `list_releases`, `get_release`, `update_release`, `delete_release` — Inspect/update/remove builds
- `get_install_links` — Fetch Android, iOS (`itms-services://`), and HarmonyOS NEXT (`store://enterprise/manifest`) install links for an app
- `list_short_links`, `create_short_link`, `toggle_short_link` — Manage `/s/{{code}}` short links

## Upload a Package via REST API
```bash
curl -f -X POST "{base}/api/v1/apps/{{app_slug}}/releases" \
  -H "Authorization: Bearer stb_YOUR_TOKEN" \
  -F "channel=beta" \
  -F "changelog=Release notes" \
  -F "file=@./app-release.apk"
```

## Public Distribution Routes
- Unified App Page: `{base}/d/{{app_slug}}`
- Short Link: `{base}/s/{{code}}`
- Direct Package Download: `{base}/dl/{{release_id}}/package`
- iOS OTA Manifest: `{base}/ota/ios/{{release_id}}/manifest.plist`
- HarmonyOS NEXT Enterprise Manifest: `{base}/ota/harmony/{{release_id}}/manifest.json5`
"#
    )
}
