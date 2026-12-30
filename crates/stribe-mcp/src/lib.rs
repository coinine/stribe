//! `stribe-mcp`: Model Context Protocol (MCP) JSON-RPC 2.0 server over Stribe domain services (DIP).

pub mod resources;
pub mod tools;
pub mod urls;

use serde_json::{Map, Value, json};
use tracing::debug;

use stribe_core::{AuthActor, DomainError, Policy, StribeServices};

use crate::resources::{
    ResourceError, get_prompt, list_prompts, list_resource_templates, list_resources, read_resource,
};
use crate::tools::{ToolError, dispatch_tool, tool_definitions};
use crate::urls::normalize_base_url;

pub const PROTOCOL_VERSION_LATEST: &str = "2025-03-26";
pub const PROTOCOL_VERSION_PREV: &str = "2024-11-05";

// Standard JSON-RPC 2.0 error codes
const ERR_INVALID_REQUEST: i64 = -32600;
const ERR_METHOD_NOT_FOUND: i64 = -32601;
const ERR_INVALID_PARAMS: i64 = -32602;
const ERR_RESOURCE_NOT_FOUND: i64 = -32002;
const ERR_FORBIDDEN: i64 = -32003;

/// Stateless MCP JSON-RPC 2.0 server delegating all operations to `StribeServices` (SRP + DIP).
#[derive(Clone)]
pub struct McpServer {
    services: StribeServices,
    public_url: String,
}

impl McpServer {
    /// Construct a new MCP server bound to Stribe domain services and the public base URL.
    pub fn new(services: StribeServices, public_url: impl Into<String>) -> Self {
        Self {
            services,
            public_url: normalize_base_url(&public_url.into()),
        }
    }

    /// Return the normalized public base URL used to render download and OTA links.
    pub fn public_url(&self) -> &str {
        &self.public_url
    }

    /// Process a single JSON-RPC 2.0 request or batch array.
    ///
    /// Returns `None` for notifications (requests omitting `id`) or batches composed solely of notifications.
    pub async fn handle_json_rpc(&self, actor: &AuthActor, raw_body: Value) -> Option<Value> {
        match raw_body {
            Value::Array(items) => {
                if items.is_empty() {
                    return Some(error_response(
                        Value::Null,
                        ERR_INVALID_REQUEST,
                        "Invalid Request: batch array must not be empty.",
                        None,
                    ));
                }
                let mut responses = Vec::with_capacity(items.len());
                for item in items {
                    if let Some(resp) = self.handle_single_request(actor, item).await {
                        responses.push(resp);
                    }
                }
                if responses.is_empty() {
                    None
                } else {
                    Some(Value::Array(responses))
                }
            }
            Value::Object(_) => self.handle_single_request(actor, raw_body).await,
            _ => Some(error_response(
                Value::Null,
                ERR_INVALID_REQUEST,
                "Invalid Request: expected a JSON-RPC 2.0 object or batch array.",
                None,
            )),
        }
    }

    async fn handle_single_request(&self, actor: &AuthActor, raw: Value) -> Option<Value> {
        let obj = match raw {
            Value::Object(map) => map,
            _ => {
                return Some(error_response(
                    Value::Null,
                    ERR_INVALID_REQUEST,
                    "Invalid Request: expected a JSON object.",
                    None,
                ));
            }
        };

        let id = obj.get("id").cloned();
        let is_notification = id.is_none();

        let version_ok = obj
            .get("jsonrpc")
            .and_then(Value::as_str)
            .is_some_and(|v| v == "2.0");
        let method = match obj.get("method").and_then(Value::as_str) {
            Some(m) if !m.is_empty() && version_ok => m,
            _ => {
                if is_notification {
                    return None;
                }
                return Some(error_response(
                    id.unwrap_or(Value::Null),
                    ERR_INVALID_REQUEST,
                    "Invalid Request: 'jsonrpc' must be '2.0' and 'method' must be a non-empty string.",
                    None,
                ));
            }
        };

        let params = match obj.get("params") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(map)) => map.clone(),
            Some(_) => {
                if is_notification {
                    return None;
                }
                return Some(error_response(
                    id.unwrap_or(Value::Null),
                    ERR_INVALID_PARAMS,
                    "Invalid params: expected a JSON object.",
                    None,
                ));
            }
        };

        debug!(method = method, user = %actor.user.username, "Handling MCP JSON-RPC request");

        // Notifications with no `id` receive no JSON-RPC response.
        if method == "notifications/initialized"
            || method == "notifications/cancelled"
            || (method.starts_with("notifications/") && is_notification)
        {
            return if is_notification {
                None
            } else {
                Some(ok_response(id.unwrap_or(Value::Null), json!({})))
            };
        }

        if is_notification {
            return None;
        }
        let req_id = id.unwrap_or(Value::Null);

        match method {
            "initialize" => Some(self.handle_initialize(actor, req_id, &params)),
            "ping" => match Policy::require_active_user(actor) {
                Ok(()) => Some(ok_response(req_id, json!({}))),
                Err(err) => Some(domain_protocol_error(req_id, &err)),
            },
            "tools/list" => self.with_mcp_policy(actor, &req_id, || {
                ok_response(req_id.clone(), json!({ "tools": tool_definitions() }))
            }),
            "tools/call" => Some(self.handle_tools_call(actor, req_id, &params).await),
            "resources/list" => self.with_mcp_policy(actor, &req_id, || {
                ok_response(req_id.clone(), list_resources())
            }),
            "resources/templates/list" => self.with_mcp_policy(actor, &req_id, || {
                ok_response(req_id.clone(), list_resource_templates())
            }),
            "resources/read" => Some(self.handle_resources_read(actor, req_id, &params).await),
            "prompts/list" => self.with_mcp_policy(actor, &req_id, || {
                ok_response(req_id.clone(), list_prompts())
            }),
            "prompts/get" => Some(self.handle_prompts_get(actor, req_id, &params).await),
            other => Some(error_response(
                req_id,
                ERR_METHOD_NOT_FOUND,
                &format!("Method '{other}' not found."),
                None,
            )),
        }
    }

    fn handle_initialize(
        &self,
        actor: &AuthActor,
        req_id: Value,
        params: &Map<String, Value>,
    ) -> Value {
        if let Err(err) = Policy::require_active_user(actor) {
            return domain_protocol_error(req_id, &err);
        }

        let negotiated_version = match params.get("protocolVersion").and_then(Value::as_str) {
            Some(PROTOCOL_VERSION_PREV) => PROTOCOL_VERSION_PREV,
            Some(PROTOCOL_VERSION_LATEST) => PROTOCOL_VERSION_LATEST,
            _ => PROTOCOL_VERSION_LATEST,
        };

        ok_response(
            req_id,
            json!({
                "protocolVersion": negotiated_version,
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false },
                    "prompts": { "listChanged": false }
                },
                "serverInfo": {
                    "name": "stribe",
                    "version": env!("CARGO_PKG_VERSION")
                },
                "instructions": "Stribe internal mobile app distribution server supporting Android (.apk), iOS (.ipa), and HarmonyOS NEXT (.hap). Use list_apps or get_platform_overview to inspect apps, get_install_links to obtain ready-to-share download/OTA URLs, and manage channels, releases, and /s/{code} short links."
            }),
        )
    }

    fn with_mcp_policy<F>(&self, actor: &AuthActor, req_id: &Value, f: F) -> Option<Value>
    where
        F: FnOnce() -> Value,
    {
        match Policy::can_use_mcp(actor) {
            Ok(()) => Some(f()),
            Err(err) => Some(domain_protocol_error(req_id.clone(), &err)),
        }
    }

    async fn handle_tools_call(
        &self,
        actor: &AuthActor,
        req_id: Value,
        params: &Map<String, Value>,
    ) -> Value {
        if let Err(err) = Policy::can_use_mcp(actor) {
            return domain_protocol_error(req_id, &err);
        }

        let tool_name = match params.get("name").and_then(Value::as_str) {
            Some(name) if !name.trim().is_empty() => name.trim(),
            _ => {
                return error_response(
                    req_id,
                    ERR_INVALID_PARAMS,
                    "Missing required string field 'name' in tools/call params.",
                    None,
                );
            }
        };

        let arguments = match params.get("arguments") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(map)) => map.clone(),
            Some(_) => {
                return error_response(
                    req_id,
                    ERR_INVALID_PARAMS,
                    "Field 'arguments' in tools/call must be a JSON object.",
                    None,
                );
            }
        };

        match dispatch_tool(
            &self.services,
            &self.public_url,
            actor,
            tool_name,
            &arguments,
        )
        .await
        {
            Ok(output) => {
                let pretty_json =
                    serde_json::to_string_pretty(&output.data).unwrap_or_else(|_| "{}".to_string());
                ok_response(
                    req_id,
                    json!({
                        "content": [
                            { "type": "text", "text": output.summary },
                            { "type": "text", "text": pretty_json }
                        ],
                        "structuredContent": output.data,
                        "isError": false
                    }),
                )
            }
            Err(ToolError::UnknownTool(name)) => error_response(
                req_id,
                ERR_INVALID_PARAMS,
                &format!("Unknown tool '{name}'. Call tools/list to inspect available tools."),
                None,
            ),
            Err(ToolError::InvalidParams(msg)) => {
                error_response(req_id, ERR_INVALID_PARAMS, &msg, None)
            }
            Err(ToolError::Domain(err)) => {
                let body = err.to_error_body();
                let mut text = format!("[{}] {}", body.code, body.message);
                if let Some(ref hint) = body.hint {
                    text.push_str(&format!("\nHint: {hint}"));
                }
                ok_response(
                    req_id,
                    json!({
                        "content": [
                            { "type": "text", "text": text }
                        ],
                        "structuredContent": { "error": body },
                        "isError": true
                    }),
                )
            }
        }
    }

    async fn handle_resources_read(
        &self,
        actor: &AuthActor,
        req_id: Value,
        params: &Map<String, Value>,
    ) -> Value {
        if let Err(err) = Policy::can_use_mcp(actor) {
            return domain_protocol_error(req_id, &err);
        }

        let uri = match params.get("uri").and_then(Value::as_str) {
            Some(u) if !u.trim().is_empty() => u.trim(),
            _ => {
                return error_response(
                    req_id,
                    ERR_INVALID_PARAMS,
                    "Missing required string field 'uri' in resources/read params.",
                    None,
                );
            }
        };

        match read_resource(&self.services, &self.public_url, actor, uri).await {
            Ok(result) => ok_response(req_id, result),
            Err(ResourceError::NotFound(msg)) => error_response(
                req_id,
                ERR_RESOURCE_NOT_FOUND,
                &msg,
                Some(json!({ "uri": uri })),
            ),
            Err(ResourceError::InvalidParams(msg)) => {
                error_response(req_id, ERR_INVALID_PARAMS, &msg, None)
            }
            Err(ResourceError::Domain(err)) => {
                let code = if err.status_code() == 404 {
                    ERR_RESOURCE_NOT_FOUND
                } else {
                    ERR_FORBIDDEN
                };
                error_response(
                    req_id,
                    code,
                    &err.to_string(),
                    Some(json!({ "error": err.to_error_body() })),
                )
            }
        }
    }

    async fn handle_prompts_get(
        &self,
        actor: &AuthActor,
        req_id: Value,
        params: &Map<String, Value>,
    ) -> Value {
        if let Err(err) = Policy::can_use_mcp(actor) {
            return domain_protocol_error(req_id, &err);
        }

        let name = match params.get("name").and_then(Value::as_str) {
            Some(n) if !n.trim().is_empty() => n.trim(),
            _ => {
                return error_response(
                    req_id,
                    ERR_INVALID_PARAMS,
                    "Missing required string field 'name' in prompts/get params.",
                    None,
                );
            }
        };

        let arguments = match params.get("arguments") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(map)) => map.clone(),
            Some(_) => {
                return error_response(
                    req_id,
                    ERR_INVALID_PARAMS,
                    "Field 'arguments' in prompts/get must be a JSON object.",
                    None,
                );
            }
        };

        match get_prompt(&self.services, &self.public_url, actor, name, &arguments).await {
            Ok(result) => ok_response(req_id, result),
            Err(ResourceError::NotFound(msg)) => {
                error_response(req_id, ERR_RESOURCE_NOT_FOUND, &msg, None)
            }
            Err(ResourceError::InvalidParams(msg)) => {
                error_response(req_id, ERR_INVALID_PARAMS, &msg, None)
            }
            Err(ResourceError::Domain(err)) => domain_protocol_error(req_id, &err),
        }
    }
}

fn ok_response(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })
}

fn error_response(id: Value, code: i64, message: &str, data: Option<Value>) -> Value {
    let mut err_obj = json!({
        "code": code,
        "message": message
    });
    if let Some(d) = data {
        err_obj["data"] = d;
    }
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": err_obj
    })
}

fn domain_protocol_error(id: Value, err: &DomainError) -> Value {
    let code = if err.status_code() == 404 {
        ERR_RESOURCE_NOT_FOUND
    } else {
        ERR_FORBIDDEN
    };
    error_response(
        id,
        code,
        &err.to_string(),
        Some(json!({ "error": err.to_error_body() })),
    )
}
