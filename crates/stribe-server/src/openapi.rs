//! `openapi`: OpenAPI 3.1.0 specification generator for Stribe REST API v1.
//!
//! Single responsibility: emit a clean, machine-readable OpenAPI document at `/api/v1/openapi.json`.

use serde_json::{Value, json};

pub fn build_openapi_spec(public_url: &str) -> Value {
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Stribe Internal App Distribution API",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "Self-hosted Rust App Distribution Platform for Android (.apk), iOS (.ipa), and HarmonyOS NEXT (.hap) with SQLite metadata, S3-compatible object storage, and native MCP support.",
            "license": {
                "name": "Apache-2.0",
                "url": "https://www.apache.org/licenses/LICENSE-2.0"
            }
        },
        "servers": [
            { "url": public_url, "description": "Current Stribe Instance" }
        ],
        "components": {
            "securitySchemes": {
                "bearerAuth": {
                    "type": "http",
                    "scheme": "bearer",
                    "description": "Scoped Personal Access Token (`stb_...`) created in Stribe Console."
                },
                "sessionCookie": {
                    "type": "apiKey",
                    "in": "cookie",
                    "name": "stribe_session",
                    "description": "Opaque browser session cookie set by `/api/v1/auth/login`."
                }
            },
            "schemas": {
                "ErrorEnvelope": {
                    "type": "object",
                    "required": ["error"],
                    "properties": {
                        "error": {
                            "type": "object",
                            "required": ["code", "message"],
                            "properties": {
                                "code": { "type": "string" },
                                "message": { "type": "string" },
                                "hint": { "type": "string" }
                            }
                        }
                    }
                },
                "Platform": {
                    "type": "string",
                    "enum": ["android", "ios", "harmony"]
                },
                "AppVisibility": {
                    "type": "string",
                    "enum": ["public_link", "password", "private"]
                }
            }
        },
        "security": [
            { "bearerAuth": [] },
            { "sessionCookie": [] }
        ],
        "paths": {
            "/healthz": {
                "get": { "summary": "Liveness probe", "security": [], "responses": { "200": { "description": "OK" } } }
            },
            "/readyz": {
                "get": { "summary": "Readiness probe (checks SQLite)", "security": [], "responses": { "200": { "description": "Ready" } } }
            },
            "/api/v1/auth/status": {
                "get": { "summary": "Instance bootstrap status", "security": [], "responses": { "200": { "description": "Status" } } }
            },
            "/api/v1/auth/bootstrap": {
                "post": { "summary": "Create first admin user on fresh install", "security": [], "responses": { "201": { "description": "Admin created" } } }
            },
            "/api/v1/auth/login": {
                "post": { "summary": "Sign in with username and password", "security": [], "responses": { "200": { "description": "Signed in" } } }
            },
            "/api/v1/auth/logout": {
                "post": { "summary": "Sign out current session", "responses": { "204": { "description": "Signed out" } } }
            },
            "/api/v1/auth/me": {
                "get": { "summary": "Get current authenticated user", "responses": { "200": { "description": "User" } } }
            },
            "/api/v1/overview": {
                "get": { "summary": "Get platform fleet metrics and recent releases", "responses": { "200": { "description": "Overview" } } }
            },
            "/api/v1/apps": {
                "get": { "summary": "List accessible applications with latest tri-platform builds", "responses": { "200": { "description": "Apps list" } } },
                "post": { "summary": "Create a new application", "responses": { "201": { "description": "App created" } } }
            },
            "/api/v1/apps/{slug}": {
                "get": { "summary": "Get application details, channels, and latest platform builds", "parameters": [{ "name": "slug", "in": "path", "required": true, "schema": { "type": "string" } }], "responses": { "200": { "description": "App detail" } } },
                "patch": { "summary": "Update application metadata or visibility", "parameters": [{ "name": "slug", "in": "path", "required": true, "schema": { "type": "string" } }], "responses": { "200": { "description": "Updated app" } } },
                "delete": { "summary": "Delete application and its artifacts", "parameters": [{ "name": "slug", "in": "path", "required": true, "schema": { "type": "string" } }], "responses": { "204": { "description": "Deleted" } } }
            },
            "/api/v1/apps/{slug}/channels": {
                "get": { "summary": "List release channels for an app", "parameters": [{ "name": "slug", "in": "path", "required": true, "schema": { "type": "string" } }], "responses": { "200": { "description": "Channels" } } },
                "post": { "summary": "Create a release channel", "parameters": [{ "name": "slug", "in": "path", "required": true, "schema": { "type": "string" } }], "responses": { "201": { "description": "Channel created" } } }
            },
            "/api/v1/apps/{slug}/members": {
                "get": { "summary": "List application members", "parameters": [{ "name": "slug", "in": "path", "required": true, "schema": { "type": "string" } }], "responses": { "200": { "description": "Members" } } },
                "put": { "summary": "Add or update an application member role", "parameters": [{ "name": "slug", "in": "path", "required": true, "schema": { "type": "string" } }], "responses": { "200": { "description": "Member updated" } } }
            },
            "/api/v1/apps/{slug}/releases": {
                "get": {
                    "summary": "List releases for an app (filterable by channel and platform)",
                    "parameters": [
                        { "name": "slug", "in": "path", "required": true, "schema": { "type": "string" } },
                        { "name": "channel", "in": "query", "schema": { "type": "string" } },
                        { "name": "platform", "in": "query", "schema": { "$ref": "#/components/schemas/Platform" } }
                    ],
                    "responses": { "200": { "description": "Releases list" } }
                },
                "post": {
                    "summary": "Upload a new .apk, .ipa, or .hap build via multipart/form-data",
                    "parameters": [{ "name": "slug", "in": "path", "required": true, "schema": { "type": "string" } }],
                    "requestBody": {
                        "required": true,
                        "content": {
                            "multipart/form-data": {
                                "schema": {
                                    "type": "object",
                                    "required": ["file"],
                                    "properties": {
                                        "file": { "type": "string", "format": "binary" },
                                        "channel": { "type": "string", "description": "Channel slug (defaults to app default channel)" },
                                        "platform": { "$ref": "#/components/schemas/Platform" },
                                        "changelog": { "type": "string" }
                                    }
                                }
                            }
                        }
                    },
                    "responses": { "201": { "description": "Release created with OTA install URLs" } }
                }
            },
            "/api/v1/releases/{id}": {
                "get": { "summary": "Get release details and OTA install URLs", "parameters": [{ "name": "id", "in": "path", "required": true, "schema": { "type": "string" } }], "responses": { "200": { "description": "Release" } } },
                "patch": { "summary": "Update release changelog or enabled state", "parameters": [{ "name": "id", "in": "path", "required": true, "schema": { "type": "string" } }], "responses": { "200": { "description": "Updated release" } } },
                "delete": { "summary": "Delete release and S3 artifact", "parameters": [{ "name": "id", "in": "path", "required": true, "schema": { "type": "string" } }], "responses": { "204": { "description": "Deleted" } } }
            },
            "/api/v1/tokens": {
                "get": { "summary": "List API tokens", "responses": { "200": { "description": "Tokens" } } },
                "post": { "summary": "Create scoped API token (plaintext shown once)", "responses": { "201": { "description": "Token created" } } }
            },
            "/api/v1/users": {
                "get": { "summary": "List all users (admin only)", "responses": { "200": { "description": "Users" } } },
                "post": { "summary": "Create user account (admin only)", "responses": { "201": { "description": "User created" } } }
            },
            "/api/v1/public/apps/{slug}": {
                "get": {
                    "summary": "Get public distribution payload for an app",
                    "security": [],
                    "parameters": [
                        { "name": "slug", "in": "path", "required": true, "schema": { "type": "string" } },
                        { "name": "channel", "in": "query", "schema": { "type": "string" } },
                        { "name": "platform", "in": "query", "schema": { "$ref": "#/components/schemas/Platform" } },
                        { "name": "release", "in": "query", "schema": { "type": "string" } }
                    ],
                    "responses": { "200": { "description": "Public distribution payload" } }
                }
            },
            "/mcp": {
                "post": { "summary": "Model Context Protocol (MCP) Streamable HTTP JSON-RPC 2.0 endpoint", "responses": { "200": { "description": "JSON-RPC response" } } }
            },
            "/ota/ios/{release_id}/manifest.plist": {
                "get": { "summary": "Dynamic Apple iOS OTA manifest.plist", "security": [], "parameters": [{ "name": "release_id", "in": "path", "required": true, "schema": { "type": "string" } }], "responses": { "200": { "description": "XML plist" } } }
            },
            "/ota/harmony/{release_id}/manifest.json5": {
                "get": { "summary": "Dynamic HarmonyOS NEXT Enterprise OTA manifest.json5", "security": [], "parameters": [{ "name": "release_id", "in": "path", "required": true, "schema": { "type": "string" } }], "responses": { "200": { "description": "JSON5 manifest" } } }
            }
        }
    })
}
