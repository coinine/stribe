//! Integration tests for `stribe-mcp` backed by real `SqliteDatabase::connect_in_memory()`
//! and lightweight mock `ObjectStorage` / `PackageParser` adapters.

use async_trait::async_trait;
use bytes::Bytes;
use futures::stream;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use stribe_core::crypto::sha256_hex;
use stribe_core::services::UploadReleaseInput;
use stribe_core::{
    AppService, AuthActor, AuthService, ByteStream, DomainError, DomainResult, GlobalRole,
    ObjectStorage, PackageParser, ParsedPackage, PasswordHasher, Platform, ReleaseService,
    ShortLinkService, StoredObjectMeta, StribeServices, TokenScope, TokenService,
};
use stribe_db::SqliteDatabase;
use stribe_mcp::{McpServer, PROTOCOL_VERSION_LATEST, PROTOCOL_VERSION_PREV};

/// Deterministic fast hasher for unit/integration tests (avoids Argon2 CPU overhead in tests).
struct StubHasher;

impl PasswordHasher for StubHasher {
    fn hash(&self, plaintext: &str) -> DomainResult<String> {
        Ok(format!("stub:{plaintext}"))
    }

    fn verify(&self, plaintext: &str, hash: &str) -> DomainResult<bool> {
        Ok(hash == format!("stub:{plaintext}"))
    }
}

/// In-memory `ObjectStorage` double tracking puts and deletes for verification.
#[derive(Default)]
struct MemoryStorage {
    objects: Mutex<HashMap<String, Vec<u8>>>,
    deleted_keys: Mutex<Vec<String>>,
}

impl MemoryStorage {
    fn deleted_keys(&self) -> Vec<String> {
        self.deleted_keys.lock().unwrap().clone()
    }
}

#[async_trait]
impl ObjectStorage for MemoryStorage {
    fn backend_name(&self) -> &'static str {
        "local"
    }

    async fn put_file(&self, key: &str, file_path: &Path, _content_type: &str) -> DomainResult<()> {
        let data = std::fs::read(file_path)
            .map_err(|e| DomainError::storage(format!("Failed reading temp file: {e}")))?;
        self.objects.lock().unwrap().insert(key.to_string(), data);
        Ok(())
    }

    async fn put_bytes(&self, key: &str, data: Bytes, _content_type: &str) -> DomainResult<()> {
        self.objects
            .lock()
            .unwrap()
            .insert(key.to_string(), data.to_vec());
        Ok(())
    }

    async fn get_stream(&self, key: &str) -> DomainResult<(ByteStream, StoredObjectMeta)> {
        let (bytes, meta) = self.get_bytes(key).await?;
        let s = Box::pin(stream::once(async move { Ok(bytes) }));
        Ok((s, meta))
    }

    async fn get_bytes(&self, key: &str) -> DomainResult<(Bytes, StoredObjectMeta)> {
        let guard = self.objects.lock().unwrap();
        let data = guard
            .get(key)
            .cloned()
            .ok_or_else(|| DomainError::not_found("OBJECT_NOT_FOUND", "Object not found"))?;
        let meta = StoredObjectMeta {
            size: data.len() as u64,
            content_type: None,
            etag: None,
        };
        Ok((Bytes::from(data), meta))
    }

    async fn head(&self, key: &str) -> DomainResult<Option<StoredObjectMeta>> {
        let guard = self.objects.lock().unwrap();
        Ok(guard.get(key).map(|d| StoredObjectMeta {
            size: d.len() as u64,
            content_type: None,
            etag: None,
        }))
    }

    async fn delete(&self, key: &str) -> DomainResult<()> {
        self.objects.lock().unwrap().remove(key);
        self.deleted_keys.lock().unwrap().push(key.to_string());
        Ok(())
    }

    async fn presign_get(
        &self,
        _key: &str,
        _expires_in: Duration,
        _download_file_name: Option<&str>,
    ) -> DomainResult<Option<String>> {
        Ok(None)
    }

    async fn presign_put(
        &self,
        _key: &str,
        _content_type: &str,
        _expires_in: Duration,
    ) -> DomainResult<Option<String>> {
        Ok(None)
    }
}

/// Extension-based mock `PackageParser` returning realistic Android, iOS, and HarmonyOS metadata.
struct StubParser;

impl PackageParser for StubParser {
    fn supports_extension(&self, ext: &str) -> bool {
        matches!(ext.to_ascii_lowercase().as_str(), "apk" | "ipa" | "hap")
    }

    fn parse_file(&self, _path: &Path, original_file_name: &str) -> DomainResult<ParsedPackage> {
        let lower = original_file_name.to_ascii_lowercase();
        if lower.ends_with(".apk") {
            Ok(ParsedPackage {
                platform: Platform::Android,
                app_name: Some("Acme Mobile".to_string()),
                bundle_id: "com.acme.android".to_string(),
                version_name: "2.4.0".to_string(),
                version_code: "20400".to_string(),
                min_os_version: Some("26".to_string()),
                icon_bytes: Some(vec![0x89, 0x50, 0x4E, 0x47]),
                icon_content_type: Some("image/png".to_string()),
                metadata: json!({ "abis": ["arm64-v8a"] }),
            })
        } else if lower.ends_with(".ipa") {
            Ok(ParsedPackage {
                platform: Platform::Ios,
                app_name: Some("Acme Mobile".to_string()),
                bundle_id: "com.acme.ios".to_string(),
                version_name: "2.4.0".to_string(),
                version_code: "240".to_string(),
                min_os_version: Some("15.0".to_string()),
                icon_bytes: Some(vec![0x89, 0x50, 0x4E, 0x47]),
                icon_content_type: Some("image/png".to_string()),
                metadata: json!({ "distribution_type": "enterprise" }),
            })
        } else if lower.ends_with(".hap") {
            Ok(ParsedPackage {
                platform: Platform::Harmony,
                app_name: Some("Acme Mobile".to_string()),
                bundle_id: "com.acme.harmony".to_string(),
                version_name: "2.4.0".to_string(),
                version_code: "20400".to_string(),
                min_os_version: Some("12".to_string()),
                icon_bytes: Some(vec![0x89, 0x50, 0x4E, 0x47]),
                icon_content_type: Some("image/png".to_string()),
                metadata: json!({ "module_name": "entry", "device_types": ["phone", "tablet"] }),
            })
        } else {
            Err(DomainError::package_parse(
                "Unsupported file extension",
                "Upload .apk, .ipa, or .hap",
            ))
        }
    }
}

struct TestHarness {
    server: McpServer,
    services: StribeServices,
    storage: Arc<MemoryStorage>,
    admin_actor: AuthActor,
}

async fn setup_harness() -> TestHarness {
    let db = SqliteDatabase::connect_in_memory().await.unwrap();
    let repos = db.repositories();
    let storage = Arc::new(MemoryStorage::default());
    let storage_trait: Arc<dyn ObjectStorage> = storage.clone();
    let parser: Arc<dyn PackageParser> = Arc::new(StubParser);
    let hasher: Arc<dyn PasswordHasher> = Arc::new(StubHasher);

    let auth = AuthService::new(
        repos.users.clone(),
        repos.sessions.clone(),
        repos.audits.clone(),
        hasher.clone(),
    );
    let tokens = TokenService::new(repos.tokens.clone(), repos.audits.clone());
    let apps = AppService::new(
        repos.apps.clone(),
        repos.channels.clone(),
        repos.releases.clone(),
        repos.short_links.clone(),
        repos.users.clone(),
        repos.audits.clone(),
        storage_trait.clone(),
        hasher.clone(),
    );
    let releases = ReleaseService::new(
        repos.apps.clone(),
        repos.channels.clone(),
        repos.releases.clone(),
        repos.audits.clone(),
        storage_trait.clone(),
        parser,
    );
    let short_links = ShortLinkService::new(
        repos.apps.clone(),
        repos.channels.clone(),
        repos.releases.clone(),
        repos.short_links.clone(),
        hasher,
    );

    let services = StribeServices {
        auth,
        tokens,
        apps,
        releases,
        short_links,
        storage: storage_trait,
        audits: repos.audits,
    };

    let admin_user = services
        .auth
        .bootstrap_admin(
            "admin",
            "SuperSecret123",
            Some("Admin"),
            Some("admin@acme.test"),
            None,
        )
        .await
        .unwrap();
    assert_eq!(admin_user.role, GlobalRole::Admin);

    let admin_actor = AuthActor {
        user: admin_user,
        session_id: Some("sess-admin".to_string()),
        token_id: None,
        token_scopes: None,
        token_app_ids: None,
    };

    let server = McpServer::new(services.clone(), "https://apps.example.com/");
    assert_eq!(server.public_url(), "https://apps.example.com");

    TestHarness {
        server,
        services,
        storage,
        admin_actor,
    }
}

async fn upload_stub_release(
    harness: &TestHarness,
    app_slug: &str,
    channel_slug: Option<&str>,
    file_name: &str,
    changelog: &str,
) -> stribe_core::Release {
    let tmp = tempfile::NamedTempFile::new().unwrap();
    let payload = format!("binary-payload-for-{file_name}");
    std::fs::write(tmp.path(), payload.as_bytes()).unwrap();
    harness
        .services
        .releases
        .upload_from_file(
            &harness.admin_actor,
            UploadReleaseInput {
                app_slug,
                channel_slug,
                platform_override: None,
                changelog: changelog.to_string(),
                file_path: tmp.path(),
                original_file_name: file_name,
                file_size: payload.len() as i64,
                sha256: sha256_hex(payload.as_bytes()),
                ip_address: None,
            },
        )
        .await
        .unwrap()
}

async fn call_tool(server: &McpServer, actor: &AuthActor, name: &str, arguments: Value) -> Value {
    server
        .handle_json_rpc(
            actor,
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {
                    "name": name,
                    "arguments": arguments
                }
            }),
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn initialize_protocol_negotiation_ping_notifications_and_batching() {
    let h = setup_harness().await;

    // Negotiate 2025-03-26
    let init_latest = h
        .server
        .handle_json_rpc(
            &h.admin_actor,
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": { "protocolVersion": PROTOCOL_VERSION_LATEST }
            }),
        )
        .await
        .unwrap();
    assert_eq!(
        init_latest["result"]["protocolVersion"],
        PROTOCOL_VERSION_LATEST
    );
    assert_eq!(init_latest["result"]["serverInfo"]["name"], "stribe");

    // Negotiate 2024-11-05
    let init_prev = h
        .server
        .handle_json_rpc(
            &h.admin_actor,
            json!({
                "jsonrpc": "2.0",
                "id": "init-2",
                "method": "initialize",
                "params": { "protocolVersion": PROTOCOL_VERSION_PREV }
            }),
        )
        .await
        .unwrap();
    assert_eq!(init_prev["id"], "init-2");
    assert_eq!(
        init_prev["result"]["protocolVersion"],
        PROTOCOL_VERSION_PREV
    );

    // Notification returns None
    let notif = h
        .server
        .handle_json_rpc(
            &h.admin_actor,
            json!({
                "jsonrpc": "2.0",
                "method": "notifications/initialized"
            }),
        )
        .await;
    assert!(notif.is_none());

    // Batch request with ping + notification + tools/list
    let batch_resp = h
        .server
        .handle_json_rpc(
            &h.admin_actor,
            json!([
                { "jsonrpc": "2.0", "id": 10, "method": "ping" },
                { "jsonrpc": "2.0", "method": "notifications/initialized" },
                { "jsonrpc": "2.0", "id": 11, "method": "tools/list" }
            ]),
        )
        .await
        .unwrap();
    let arr = batch_resp.as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0]["id"], 10);
    assert_eq!(arr[0]["result"], json!({}));
    assert_eq!(arr[1]["id"], 11);
    assert_eq!(arr[1]["result"]["tools"].as_array().unwrap().len(), 15);

    // Pure-notification batch returns None
    let notif_batch = h
        .server
        .handle_json_rpc(
            &h.admin_actor,
            json!([
                { "jsonrpc": "2.0", "method": "notifications/initialized" }
            ]),
        )
        .await;
    assert!(notif_batch.is_none());

    // Empty batch returns -32600
    let empty_batch = h
        .server
        .handle_json_rpc(&h.admin_actor, json!([]))
        .await
        .unwrap();
    assert_eq!(empty_batch["error"]["code"], -32600);
}

#[tokio::test]
async fn scope_enforcement_gates_mcp_and_fine_grained_tools() {
    let h = setup_harness().await;

    // Actor with apps:read ONLY (no `mcp` scope)
    let no_mcp_actor = AuthActor {
        user: h.admin_actor.user.clone(),
        session_id: None,
        token_id: Some("tok-no-mcp".to_string()),
        token_scopes: Some(vec![TokenScope::AppsRead]),
        token_app_ids: None,
    };

    // initialize & ping are allowed for authenticated active users
    let ping_resp = h
        .server
        .handle_json_rpc(
            &no_mcp_actor,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }),
        )
        .await
        .unwrap();
    assert!(ping_resp.get("result").is_some());

    // tools/list, tools/call, resources/read, prompts/list must fail with forbidden (-32003)
    for method in ["tools/list", "resources/list", "prompts/list"] {
        let resp = h
            .server
            .handle_json_rpc(
                &no_mcp_actor,
                json!({ "jsonrpc": "2.0", "id": 2, "method": method }),
            )
            .await
            .unwrap();
        assert_eq!(resp["error"]["code"], -32003);
        assert_eq!(resp["error"]["data"]["error"]["code"], "INSUFFICIENT_SCOPE");
    }

    // Actor with `mcp` + `apps:read` can read apps, but cannot create apps
    let read_only_mcp = AuthActor {
        user: h.admin_actor.user.clone(),
        session_id: None,
        token_id: Some("tok-ro".to_string()),
        token_scopes: Some(vec![TokenScope::Mcp, TokenScope::AppsRead]),
        token_app_ids: None,
    };
    let list_res = call_tool(&h.server, &read_only_mcp, "list_apps", json!({})).await;
    assert_eq!(list_res["result"]["isError"], false);

    let create_res = call_tool(
        &h.server,
        &read_only_mcp,
        "create_app",
        json!({ "name": "Blocked App" }),
    )
    .await;
    assert_eq!(create_res["result"]["isError"], true);
    assert_eq!(
        create_res["result"]["structuredContent"]["error"]["code"],
        "INSUFFICIENT_SCOPE"
    );

    // Disabled user cannot even initialize or ping
    let mut disabled_user = h.admin_actor.user.clone();
    disabled_user.is_active = false;
    let disabled_actor = AuthActor {
        user: disabled_user,
        session_id: Some("sess-disabled".to_string()),
        token_id: None,
        token_scopes: None,
        token_app_ids: None,
    };
    let disabled_init = h
        .server
        .handle_json_rpc(
            &disabled_actor,
            json!({ "jsonrpc": "2.0", "id": 99, "method": "initialize" }),
        )
        .await
        .unwrap();
    assert_eq!(disabled_init["error"]["code"], -32003);
    assert_eq!(
        disabled_init["error"]["data"]["error"]["code"],
        "ACCOUNT_DISABLED"
    );

    // Token restricted to a different app_id cannot read an unauthorized app
    let created_app = call_tool(
        &h.server,
        &h.admin_actor,
        "create_app",
        json!({ "name": "Scoped App", "slug": "scoped-app" }),
    )
    .await;
    assert_eq!(created_app["result"]["isError"], false);

    // Read-only MCP token (without releases:read) still gets app details gracefully
    let ro_get = call_tool(
        &h.server,
        &read_only_mcp,
        "get_app",
        json!({ "slug": "scoped-app" }),
    )
    .await;
    assert_eq!(ro_get["result"]["isError"], false);

    let restricted_actor = AuthActor {
        user: h.admin_actor.user.clone(),
        session_id: None,
        token_id: Some("tok-app-restricted".to_string()),
        token_scopes: Some(vec![TokenScope::Mcp, TokenScope::AppsRead]),
        token_app_ids: Some(vec!["some-other-app-id".to_string()]),
    };
    let denied_get = call_tool(
        &h.server,
        &restricted_actor,
        "get_app",
        json!({ "slug": "scoped-app" }),
    )
    .await;
    assert_eq!(denied_get["result"]["isError"], true);
    assert_eq!(
        denied_get["result"]["structuredContent"]["error"]["code"],
        "TOKEN_APP_RESTRICTED"
    );
}

#[tokio::test]
async fn all_15_mcp_tools_resources_and_prompts_end_to_end() {
    let h = setup_harness().await;

    // 1. create_app
    let created = call_tool(
        &h.server,
        &h.admin_actor,
        "create_app",
        json!({
            "name": "Acme Mobile",
            "slug": "acme",
            "description": "Internal tri-platform app"
        }),
    )
    .await;
    assert_eq!(created["result"]["isError"], false);
    assert_eq!(
        created["result"]["structuredContent"]["app"]["slug"],
        "acme"
    );
    assert_eq!(
        created["result"]["structuredContent"]["short_url"],
        "https://apps.example.com/s/acme"
    );

    // 2. create_channel & list_channels
    let ch_created = call_tool(
        &h.server,
        &h.admin_actor,
        "create_channel",
        json!({
            "app_slug": "acme",
            "slug": "staging",
            "name": "Staging",
            "description": "Pre-release QA"
        }),
    )
    .await;
    assert_eq!(ch_created["result"]["isError"], false);
    assert_eq!(
        ch_created["result"]["structuredContent"]["channel"]["slug"],
        "staging"
    );

    let ch_list = call_tool(
        &h.server,
        &h.admin_actor,
        "list_channels",
        json!({ "app_slug": "acme" }),
    )
    .await;
    assert_eq!(
        ch_list["result"]["structuredContent"]["channels"]
            .as_array()
            .unwrap()
            .len(),
        3
    );

    // 3. update_app (including password visibility set and clear)
    let pw_app = call_tool(
        &h.server,
        &h.admin_actor,
        "update_app",
        json!({
            "slug": "acme",
            "visibility": "password",
            "download_password": "secret-pass"
        }),
    )
    .await;
    assert_eq!(pw_app["result"]["isError"], false);
    assert_eq!(
        pw_app["result"]["structuredContent"]["app"]["visibility"],
        "password"
    );

    let updated_app = call_tool(
        &h.server,
        &h.admin_actor,
        "update_app",
        json!({
            "slug": "acme",
            "description": "Updated description",
            "visibility": "public_link",
            "download_password": null,
            "default_channel_slug": "release"
        }),
    )
    .await;
    assert_eq!(updated_app["result"]["isError"], false);
    assert_eq!(
        updated_app["result"]["structuredContent"]["app"]["description"],
        "Updated description"
    );
    assert_eq!(
        updated_app["result"]["structuredContent"]["app"]["visibility"],
        "public_link"
    );

    // Upload Android, iOS, and HarmonyOS releases
    let r_and = upload_stub_release(
        &h,
        "acme",
        Some("release"),
        "acme-2.4.0.apk",
        "Android crash fix",
    )
    .await;
    let r_ios = upload_stub_release(
        &h,
        "acme",
        Some("release"),
        "acme-2.4.0.ipa",
        "iOS push update",
    )
    .await;
    let r_hm = upload_stub_release(
        &h,
        "acme",
        Some("release"),
        "acme-2.4.0.hap",
        "HarmonyOS NEXT support",
    )
    .await;

    // 4. get_platform_overview
    let overview = call_tool(
        &h.server,
        &h.admin_actor,
        "get_platform_overview",
        json!({}),
    )
    .await;
    assert_eq!(overview["result"]["isError"], false);
    assert_eq!(overview["result"]["structuredContent"]["total_apps"], 1);
    assert_eq!(overview["result"]["structuredContent"]["total_releases"], 3);

    // 5. list_apps
    let apps = call_tool(&h.server, &h.admin_actor, "list_apps", json!({})).await;
    assert_eq!(apps["result"]["structuredContent"]["count"], 1);
    assert_eq!(
        apps["result"]["structuredContent"]["apps"][0]["latest_by_platform"]
            .as_array()
            .unwrap()
            .len(),
        3
    );

    // 6. get_app
    let app_detail = call_tool(
        &h.server,
        &h.admin_actor,
        "get_app",
        json!({ "slug": "acme" }),
    )
    .await;
    assert_eq!(app_detail["result"]["isError"], false);
    assert_eq!(
        app_detail["result"]["structuredContent"]["latest_by_platform"]
            .as_array()
            .unwrap()
            .len(),
        3
    );

    // 7. list_releases (filtered by platform)
    let rels_ios = call_tool(
        &h.server,
        &h.admin_actor,
        "list_releases",
        json!({ "app_slug": "acme", "channel_slug": "release", "platform": "ios", "limit": 5 }),
    )
    .await;
    assert_eq!(rels_ios["result"]["structuredContent"]["count"], 1);

    // 8. get_release — check computed OTA URLs for iOS & HarmonyOS
    let ios_detail = call_tool(
        &h.server,
        &h.admin_actor,
        "get_release",
        json!({ "release_id": r_ios.id }),
    )
    .await;
    assert_eq!(ios_detail["result"]["isError"], false);
    let ios_itms = ios_detail["result"]["structuredContent"]["install_urls"]["ios_itms_url"]
        .as_str()
        .unwrap();
    assert!(ios_itms.starts_with("itms-services://?action=download-manifest&url=https%3A%2F%2Fapps.example.com%2Fota%2Fios%2F"));

    let hm_detail = call_tool(
        &h.server,
        &h.admin_actor,
        "get_release",
        json!({ "release_id": r_hm.id }),
    )
    .await;
    let hm_ota = hm_detail["result"]["structuredContent"]["install_urls"]["harmony_ota_url"]
        .as_str()
        .unwrap();
    assert!(hm_ota.starts_with(
        "store://enterprise/manifest?url=https%3A%2F%2Fapps.example.com%2Fota%2Fharmony%2F"
    ));

    // 9. get_install_links — tri-platform install links in one call
    let install_links = call_tool(
        &h.server,
        &h.admin_actor,
        "get_install_links",
        json!({ "app_slug": "acme" }),
    )
    .await;
    assert_eq!(install_links["result"]["isError"], false);
    let data = &install_links["result"]["structuredContent"];
    assert_eq!(data["download_page_url"], "https://apps.example.com/d/acme");
    assert_eq!(data["short_url"], "https://apps.example.com/s/acme");
    assert_eq!(
        data["platforms"]["android"]["install_urls"]["primary_install_url"],
        format!("https://apps.example.com/dl/{}/package", r_and.id)
    );
    assert!(
        data["platforms"]["ios"]["install_urls"]["primary_install_url"]
            .as_str()
            .unwrap()
            .starts_with("itms-services://")
    );
    assert!(
        data["platforms"]["harmony"]["install_urls"]["primary_install_url"]
            .as_str()
            .unwrap()
            .starts_with("store://enterprise/manifest")
    );

    // 10. create_short_link, list_short_links, toggle_short_link
    let sl_created = call_tool(
        &h.server,
        &h.admin_actor,
        "create_short_link",
        json!({
            "app_slug": "acme",
            "code": "acme-ios",
            "target_type": "channel",
            "channel_slug": "release",
            "platform_filter": "ios",
            "title": "Acme iOS Direct",
            "expires_at": "2030-01-01T00:00:00Z"
        }),
    )
    .await;
    assert_eq!(sl_created["result"]["isError"], false);
    assert_eq!(
        sl_created["result"]["structuredContent"]["url"],
        "https://apps.example.com/s/acme-ios"
    );
    let sl_id = sl_created["result"]["structuredContent"]["short_link"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let sl_list = call_tool(
        &h.server,
        &h.admin_actor,
        "list_short_links",
        json!({ "app_slug": "acme" }),
    )
    .await;
    assert_eq!(sl_list["result"]["structuredContent"]["count"], 2);

    let sl_toggled = call_tool(
        &h.server,
        &h.admin_actor,
        "toggle_short_link",
        json!({ "link_id": sl_id, "is_active": false }),
    )
    .await;
    assert_eq!(
        sl_toggled["result"]["structuredContent"]["short_link"]["is_active"],
        false
    );

    // 11. update_release
    let rel_updated = call_tool(
        &h.server,
        &h.admin_actor,
        "update_release",
        json!({
            "release_id": r_and.id,
            "changelog": "Updated Android notes",
            "is_enabled": true
        }),
    )
    .await;
    assert_eq!(
        rel_updated["result"]["structuredContent"]["release"]["changelog"],
        "Updated Android notes"
    );

    // 12. Resources (list, templates/list, read)
    let res_list = h
        .server
        .handle_json_rpc(
            &h.admin_actor,
            json!({ "jsonrpc": "2.0", "id": 20, "method": "resources/list" }),
        )
        .await
        .unwrap();
    assert_eq!(res_list["result"]["resources"].as_array().unwrap().len(), 2);

    let res_tpl = h
        .server
        .handle_json_rpc(
            &h.admin_actor,
            json!({ "jsonrpc": "2.0", "id": 21, "method": "resources/templates/list" }),
        )
        .await
        .unwrap();
    assert_eq!(
        res_tpl["result"]["resourceTemplates"][0]["uriTemplate"],
        "stribe://apps/{slug}"
    );

    for uri in ["stribe://overview", "stribe://apps", "stribe://apps/acme"] {
        let r = h
            .server
            .handle_json_rpc(
                &h.admin_actor,
                json!({
                    "jsonrpc": "2.0",
                    "id": 22,
                    "method": "resources/read",
                    "params": { "uri": uri }
                }),
            )
            .await
            .unwrap();
        assert_eq!(r["result"]["contents"][0]["uri"], uri);
        let parsed: Value =
            serde_json::from_str(r["result"]["contents"][0]["text"].as_str().unwrap()).unwrap();
        assert!(parsed.is_object());
    }

    // 13. Prompts (list & get)
    let prompts = h
        .server
        .handle_json_rpc(
            &h.admin_actor,
            json!({ "jsonrpc": "2.0", "id": 30, "method": "prompts/list" }),
        )
        .await
        .unwrap();
    assert_eq!(prompts["result"]["prompts"].as_array().unwrap().len(), 2);

    let rn_prompt = h
        .server
        .handle_json_rpc(
            &h.admin_actor,
            json!({
                "jsonrpc": "2.0",
                "id": 31,
                "method": "prompts/get",
                "params": {
                    "name": "release_notes_summary",
                    "arguments": { "app_slug": "acme" }
                }
            }),
        )
        .await
        .unwrap();
    let rn_text = rn_prompt["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap();
    assert!(rn_text.contains("Updated Android notes"));
    assert!(rn_text.contains("HarmonyOS NEXT support"));

    let qa_prompt = h
        .server
        .handle_json_rpc(
            &h.admin_actor,
            json!({
                "jsonrpc": "2.0",
                "id": 32,
                "method": "prompts/get",
                "params": {
                    "name": "qa_distribution_message",
                    "arguments": { "app_slug": "acme", "language": "zh-CN" }
                }
            }),
        )
        .await
        .unwrap();
    let qa_text = qa_prompt["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap();
    assert!(qa_text.contains("https://apps.example.com/s/acme"));
    assert!(qa_text.contains("itms-services://"));
    assert!(qa_text.contains("store://enterprise/manifest"));

    // 14. delete_release (and verify object storage cleanup)
    let deleted = call_tool(
        &h.server,
        &h.admin_actor,
        "delete_release",
        json!({ "release_id": r_and.id }),
    )
    .await;
    assert_eq!(deleted["result"]["isError"], false);
    assert_eq!(deleted["result"]["structuredContent"]["deleted"], true);
    let removed_keys = h.storage.deleted_keys();
    assert!(removed_keys.contains(&r_and.storage_key));
    assert!(removed_keys.contains(r_and.icon_key.as_ref().unwrap()));

    // 15. Error cases
    let unknown_method = h
        .server
        .handle_json_rpc(
            &h.admin_actor,
            json!({ "jsonrpc": "2.0", "id": 40, "method": "does/not/exist" }),
        )
        .await
        .unwrap();
    assert_eq!(unknown_method["error"]["code"], -32601);

    let unknown_tool = call_tool(&h.server, &h.admin_actor, "nonexistent_tool", json!({})).await;
    assert_eq!(unknown_tool["error"]["code"], -32602);

    let missing_param = call_tool(&h.server, &h.admin_actor, "get_app", json!({})).await;
    assert_eq!(missing_param["error"]["code"], -32602);

    let not_found_app = call_tool(
        &h.server,
        &h.admin_actor,
        "get_app",
        json!({ "slug": "missing" }),
    )
    .await;
    assert_eq!(not_found_app["result"]["isError"], true);
    assert_eq!(
        not_found_app["result"]["structuredContent"]["error"]["code"],
        "APP_NOT_FOUND"
    );

    let bad_uri = h
        .server
        .handle_json_rpc(
            &h.admin_actor,
            json!({
                "jsonrpc": "2.0",
                "id": 41,
                "method": "resources/read",
                "params": { "uri": "stribe://unknown" }
            }),
        )
        .await
        .unwrap();
    assert_eq!(bad_uri["error"]["code"], -32002);

    // Channel-scoped get_install_links includes ?channel= query param
    let staging_links = call_tool(
        &h.server,
        &h.admin_actor,
        "get_install_links",
        json!({ "app_slug": "acme", "channel_slug": "staging" }),
    )
    .await;
    assert_eq!(staging_links["result"]["isError"], false);
    assert_eq!(
        staging_links["result"]["structuredContent"]["download_page_url"],
        "https://apps.example.com/d/acme?channel=staging"
    );

    // Malformed JSON-RPC payloads return -32600 / -32602
    let bad_version = h
        .server
        .handle_json_rpc(
            &h.admin_actor,
            json!({ "jsonrpc": "1.0", "id": 42, "method": "ping" }),
        )
        .await
        .unwrap();
    assert_eq!(bad_version["error"]["code"], -32600);

    let non_object_params = h
        .server
        .handle_json_rpc(
            &h.admin_actor,
            json!({ "jsonrpc": "2.0", "id": 43, "method": "tools/call", "params": "invalid" }),
        )
        .await
        .unwrap();
    assert_eq!(non_object_params["error"]["code"], -32602);
}
