//! End-to-end HTTP integration tests exercising the complete Stribe stack:
//! Bootstrap -> Scoped API Token -> Create App -> Tri-Platform Upload (APK/IPA/HAP) ->
//! Public Distribution API -> iOS manifest.plist -> HarmonyOS manifest.json5 ->
//! Password-Protected Short Link + Signed OTA Download -> OG-injected SPA -> MCP JSON-RPC.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::io::{Cursor, Write};
use stribe_server::config::{DownloadMode, ServerConfig};
use stribe_server::routes::build_router;
use stribe_server::state::AppState;
use tower::ServiceExt;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

async fn setup_router() -> (axum::Router, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let cfg = ServerConfig {
        bind_addr: "127.0.0.1:0".to_string(),
        public_url: "https://apps.company.internal".to_string(),
        database_url: format!(
            "sqlite://{}?mode=rwc",
            dir.path().join("stribe.db").display()
        ),
        storage_backend: "local".to_string(),
        local_storage_dir: dir.path().join("storage"),
        s3_endpoint: String::new(),
        s3_region: "us-east-1".to_string(),
        s3_bucket: "stribe".to_string(),
        s3_access_key_id: String::new(),
        s3_secret_access_key: String::new(),
        s3_key_prefix: "stribe/".to_string(),
        s3_url_style: "virtual-host".to_string(),
        s3_public_base_url: None,
        download_mode: DownloadMode::Proxy,
        presign_ttl: std::time::Duration::from_secs(3600),
        cookie_secure: false,
        allowed_origins: vec!["https://apps.company.internal".to_string()],
        max_upload_bytes: 50 * 1024 * 1024,
        bootstrap_admin_username: None,
        bootstrap_admin_password: None,
        bootstrap_admin_email: None,
    };
    let state = AppState::initialize(cfg).await.unwrap();
    (build_router(state), dir)
}

async fn read_json(resp: axum::response::Response) -> Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

async fn read_text(resp: axum::response::Response) -> String {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn build_multipart(
    boundary: &str,
    channel: &str,
    changelog: &str,
    filename: &str,
    data: &[u8],
) -> Vec<u8> {
    let mut body = Vec::new();
    write!(
        body,
        "--{boundary}\r\nContent-Disposition: form-data; name=\"channel\"\r\n\r\n{channel}\r\n"
    )
    .unwrap();
    write!(
        body,
        "--{boundary}\r\nContent-Disposition: form-data; name=\"changelog\"\r\n\r\n{changelog}\r\n"
    )
    .unwrap();
    write!(
        body,
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    )
    .unwrap();
    body.extend_from_slice(data);
    write!(body, "\r\n--{boundary}--\r\n").unwrap();
    body
}

fn build_synthetic_ipa() -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(&mut buf);
    let opts = SimpleFileOptions::default();

    let plist_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>com.acme.mobile</string>
  <key>CFBundleDisplayName</key><string>Acme Mobile</string>
  <key>CFBundleShortVersionString</key><string>2.4.1</string>
  <key>CFBundleVersion</key><string>20401</string>
  <key>MinimumOSVersion</key><string>15.0</string>
</dict></plist>"#;
    zip.start_file("Payload/Acme.app/Info.plist", opts).unwrap();
    zip.write_all(plist_xml.as_bytes()).unwrap();

    let mobileprovision = b"FAKE_CMS_PREFIX<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
<plist version=\"1.0\"><dict>\
<key>Name</key><string>Acme Enterprise InHouse</string>\
<key>TeamName</key><string>Acme Corp</string>\
<key>ProvisionsAllDevices</key><true/>\
</dict></plist>FAKE_CMS_SUFFIX";
    zip.start_file("Payload/Acme.app/embedded.mobileprovision", opts)
        .unwrap();
    zip.write_all(mobileprovision).unwrap();

    zip.finish().unwrap();
    buf.into_inner()
}

fn build_synthetic_hap() -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(&mut buf);
    let opts = SimpleFileOptions::default();

    let module_json5 = r#"{
  // HarmonyOS NEXT module manifest
  "app": {
    "bundleName": "com.acme.harmony",
    "versionCode": 20401,
    "versionName": "2.4.1",
    "minCompatibleVersionCode": 20000,
    "label": "Acme Mobile",
  },
  "module": {
    "name": "entry",
    "type": "entry",
    "deviceTypes": ["phone", "tablet"],
  }
}"#;
    zip.start_file("module.json5", opts).unwrap();
    zip.write_all(module_json5.as_bytes()).unwrap();
    zip.finish().unwrap();
    buf.into_inner()
}

#[tokio::test]
async fn full_tri_platform_distribution_and_mcp_lifecycle() {
    let (router, _dir) = setup_router().await;

    // 1. Bootstrap initial administrator
    let resp = router
        .clone()
        .oneshot(
            Request::post("/api/v1/auth/bootstrap")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::ORIGIN, "https://apps.company.internal")
                .body(Body::from(
                    json!({
                        "username": "admin",
                        "password": "AdminPassword#2026",
                        "display_name": "Release Admin"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let session_cookie = resp
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();

    // 2. Create a scoped API token (`stb_...`) for CI + MCP
    let resp = router
        .clone()
        .oneshot(
            Request::post("/api/v1/tokens")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::ORIGIN, "https://apps.company.internal")
                .header(header::COOKIE, &session_cookie)
                .body(Body::from(
                    json!({
                        "name": "CI & MCP Bot",
                        "scopes": ["apps:read", "apps:write", "releases:read", "releases:write", "shortlinks:write", "mcp"]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let token_json = read_json(resp).await;
    let bearer = format!("Bearer {}", token_json["plaintext_token"].as_str().unwrap());
    assert!(bearer.starts_with("Bearer stb_"));

    // 3. Create App via Bearer Token API
    let resp = router
        .clone()
        .oneshot(
            Request::post("/api/v1/apps")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, &bearer)
                .body(Body::from(
                    json!({
                        "name": "Acme Mobile",
                        "slug": "acme-mobile",
                        "description": "Company flagship mobile app"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let app_json = read_json(resp).await;
    assert_eq!(app_json["app"]["slug"], "acme-mobile");
    assert_eq!(app_json["short_link"]["code"], "acme-mobile");

    // 4. Upload iOS .ipa via multipart/form-data
    let ipa_bytes = build_synthetic_ipa();
    let boundary = "STRIBE_BOUNDARY_IPA";
    let body = build_multipart(
        boundary,
        "release",
        "iOS 2.4.1 Enterprise",
        "Acme.ipa",
        &ipa_bytes,
    );
    let resp = router
        .clone()
        .oneshot(
            Request::post("/api/v1/apps/acme-mobile/releases")
                .header(header::AUTHORIZATION, &bearer)
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let ios_rel = read_json(resp).await;
    let ios_id = ios_rel["release"]["id"].as_str().unwrap().to_string();
    assert_eq!(ios_rel["release"]["platform"], "ios");
    assert_eq!(ios_rel["release"]["bundle_id"], "com.acme.mobile");
    assert_eq!(ios_rel["release"]["metadata"]["profile_type"], "enterprise");

    // 5. Upload HarmonyOS .hap via multipart/form-data
    let hap_bytes = build_synthetic_hap();
    let boundary = "STRIBE_BOUNDARY_HAP";
    let body = build_multipart(
        boundary,
        "release",
        "HarmonyOS NEXT 2.4.1",
        "entry-default-signed.hap",
        &hap_bytes,
    );
    let resp = router
        .clone()
        .oneshot(
            Request::post("/api/v1/apps/acme-mobile/releases")
                .header(header::AUTHORIZATION, &bearer)
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let hap_rel = read_json(resp).await;
    let hap_id = hap_rel["release"]["id"].as_str().unwrap().to_string();
    let hap_sha = hap_rel["release"]["sha256"].as_str().unwrap().to_string();
    assert_eq!(hap_rel["release"]["platform"], "harmony");
    assert_eq!(hap_rel["release"]["bundle_id"], "com.acme.harmony");

    // 6. Verify iOS OTA manifest.plist
    let resp = router
        .clone()
        .oneshot(
            Request::get(format!("/ota/ios/{ios_id}/manifest.plist"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let plist_body = read_text(resp).await;
    assert!(plist_body.contains("<string>com.acme.mobile</string>"));
    assert!(plist_body.contains(&format!(
        "https://apps.company.internal/dl/{ios_id}/package"
    )));

    // 7. Verify HarmonyOS NEXT Enterprise manifest.json5 (same-origin proxy & SHA-256 packageHash)
    let resp = router
        .clone()
        .oneshot(
            Request::get(format!("/ota/harmony/{hap_id}/manifest.json5"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let manifest_json = read_json(resp).await;
    assert_eq!(manifest_json["app"]["bundleName"], "com.acme.harmony");
    assert_eq!(
        manifest_json["app"]["deployDomain"],
        "apps.company.internal"
    );
    assert_eq!(manifest_json["app"]["modules"][0]["packageHash"], hap_sha);
    assert!(
        manifest_json["app"]["modules"][0]["packageUrl"]
            .as_str()
            .unwrap()
            .contains("proxy=1")
    );

    // 8. Verify binary package download streams exact bytes & increments download_count
    let resp = router
        .clone()
        .oneshot(
            Request::get(format!("/dl/{hap_id}/package"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let downloaded = resp.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(downloaded.as_ref(), hap_bytes.as_slice());

    // 9. Verify Public Distribution API returns both platforms cleanly
    let resp = router
        .clone()
        .oneshot(
            Request::get("/api/v1/public/apps/acme-mobile")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let pub_json = read_json(resp).await;
    assert_eq!(pub_json["locked"], false);
    assert!(pub_json["latest_by_platform"]["ios"].is_object());
    assert!(pub_json["latest_by_platform"]["harmony"].is_object());
    assert_eq!(
        pub_json["latest_by_platform"]["harmony"]["release"]["download_count"],
        1
    );

    // 10. Verify password-protected short link unlock flow
    let resp = router
        .clone()
        .oneshot(
            Request::post("/api/v1/short-links")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, &bearer)
                .body(Body::from(
                    json!({
                        "app_slug": "acme-mobile",
                        "code": "vip-ios",
                        "target_type": "app",
                        "platform_filter": "ios",
                        "password": "qa-secret-pass"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    let resp = router
        .clone()
        .oneshot(
            Request::get("/api/v1/public/short/vip-ios")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let locked = read_json(resp).await;
    assert_eq!(locked["locked"], true);
    assert_eq!(locked["lock_reason"], "password");
    assert_eq!(locked["app"]["name"], "Acme Mobile");

    let resp = router
        .clone()
        .oneshot(
            Request::post("/api/v1/public/unlock")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::ORIGIN, "https://apps.company.internal")
                .body(Body::from(
                    json!({
                        "short_code": "vip-ios",
                        "password": "qa-secret-pass"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let unlock_cookies: Vec<String> = resp
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|v| v.to_str().unwrap().split(';').next().unwrap().to_string())
        .collect();
    let cookie_header = unlock_cookies.join("; ");

    let resp = router
        .clone()
        .oneshot(
            Request::get("/api/v1/public/short/vip-ios")
                .header(header::COOKIE, cookie_header)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let unlocked = read_json(resp).await;
    assert_eq!(unlocked["locked"], false);
    assert_eq!(unlocked["platform_filter"], "ios");

    // 11. Verify SPA OG tag injection on /d/acme-mobile
    let resp = router
        .clone()
        .oneshot(Request::get("/d/acme-mobile").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let html = read_text(resp).await;
    assert!(html.contains("Acme Mobile — Stribe"));
    assert!(html.contains("og:title"));

    // 12. Verify Streamable HTTP MCP `tools/call` `get_install_links` via Bearer Token
    let resp = router
        .clone()
        .oneshot(
            Request::post("/mcp")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, &bearer)
                .body(Body::from(
                    json!({
                        "jsonrpc": "2.0",
                        "id": 42,
                        "method": "tools/call",
                        "params": {
                            "name": "get_install_links",
                            "arguments": { "app_slug": "acme-mobile" }
                        }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let mcp_resp = read_json(resp).await;
    assert_eq!(mcp_resp["id"], 42);
    assert!(mcp_resp["error"].is_null());
    let content_text = mcp_resp["result"]["content"][0]["text"].as_str().unwrap();
    assert!(content_text.contains("itms-services://"));
    assert!(content_text.contains("store://enterprise/manifest"));
}
