//! `stribe`: Single-binary entrypoint supporting HTTP server (`serve`), stdio MCP server (`mcp`),
//! CI/CD package uploader (`upload`), and container healthcheck (`healthcheck`).

use anyhow::Context;
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use stribe_server::config::ServerConfig;
use stribe_server::routes::build_router;
use stribe_server::state::AppState;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(
    name = "stribe",
    version,
    about = "Stribe — Self-hosted Rust App Distribution Platform (Android / iOS / HarmonyOS + MCP)"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Start the Stribe HTTP server, Web Console, OTA endpoints, and Streamable HTTP MCP server.
    Serve,
    /// Run Stribe as a stdio Model Context Protocol (MCP) server authenticated by an API token.
    Mcp {
        /// Scoped Stribe API token (`stb_...`) with the `mcp` scope.
        #[arg(long, env = "STRIBE_TOKEN")]
        token: String,
    },
    /// Upload an .apk, .ipa, or .hap package to a remote Stribe server (CI/CD helper).
    Upload {
        /// Base URL of the Stribe server (e.g. https://apps.example.com).
        #[arg(long, env = "STRIBE_URL")]
        url: String,
        /// Scoped Stribe API token (`stb_...`) with `releases:write` scope.
        #[arg(long, env = "STRIBE_TOKEN")]
        token: String,
        /// Target application slug.
        #[arg(long, env = "STRIBE_APP")]
        app: String,
        /// Release channel slug (defaults to the app's default channel).
        #[arg(long)]
        channel: Option<String>,
        /// Optional release notes / changelog.
        #[arg(long, default_value = "")]
        changelog: String,
        /// Path to the .apk, .ipa, or .hap file.
        file: PathBuf,
    },
    /// Perform a lightweight HTTP liveness check (used by Docker HEALTHCHECK).
    Healthcheck {
        #[arg(long, default_value = "http://127.0.0.1:8080/healthz")]
        url: String,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.command.unwrap_or(Commands::Serve) {
        Commands::Serve => run_serve().await,
        Commands::Mcp { token } => run_stdio_mcp(&token).await,
        Commands::Upload {
            url,
            token,
            app,
            channel,
            changelog,
            file,
        } => run_upload(&url, &token, &app, channel.as_deref(), &changelog, &file).await,
        Commands::Healthcheck { url } => run_healthcheck(&url).await,
    }
}

fn init_tracing(to_stderr: bool) {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,stribe_server=info,stribe_core=info"));
    let builder = tracing_subscriber::fmt().with_env_filter(filter);
    if to_stderr {
        builder.with_writer(std::io::stderr).init();
    } else {
        builder.init();
    }
}

async fn run_serve() -> anyhow::Result<()> {
    init_tracing(false);
    let config = ServerConfig::from_env();
    let bind_addr = config.bind_addr.clone();
    let public_url = config.public_url.clone();
    let backend = config.storage_backend.clone();

    let state = AppState::initialize(config).await?;
    let router = build_router(state);

    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .with_context(|| format!("Failed to bind HTTP listener on {bind_addr}"))?;

    tracing::info!(
        bind_addr = %bind_addr,
        public_url = %public_url,
        storage = %backend,
        version = env!("CARGO_PKG_VERSION"),
        "Stribe server listening"
    );

    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("HTTP server error")?;
    Ok(())
}

async fn run_stdio_mcp(token: &str) -> anyhow::Result<()> {
    // Stdio MCP reserves stdout exclusively for JSON-RPC frames; log to stderr.
    init_tracing(true);
    let config = ServerConfig::from_env();
    let state = AppState::initialize(config).await?;
    let actor = state
        .services
        .tokens
        .authenticate_bearer(token)
        .await
        .map_err(|e| anyhow::anyhow!("MCP token authentication failed: {e}"))?;

    let stdin = BufReader::new(tokio::io::stdin());
    let mut lines = stdin.lines();
    let mut stdout = tokio::io::stdout();

    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parsed: serde_json::Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                });
                stdout
                    .write_all(format!("{}\n", serde_json::to_string(&err_resp)?).as_bytes())
                    .await?;
                stdout.flush().await?;
                continue;
            }
        };
        if let Some(resp) = state.mcp.handle_json_rpc(&actor, parsed).await {
            stdout
                .write_all(format!("{}\n", serde_json::to_string(&resp)?).as_bytes())
                .await?;
            stdout.flush().await?;
        }
    }
    Ok(())
}

async fn run_upload(
    base_url: &str,
    token: &str,
    app_slug: &str,
    channel: Option<&str>,
    changelog: &str,
    file_path: &PathBuf,
) -> anyhow::Result<()> {
    let file_name = file_path
        .file_name()
        .and_then(|s| s.to_str())
        .context("Invalid file path")?
        .to_string();
    let file = tokio::fs::File::open(file_path)
        .await
        .with_context(|| format!("Failed to open {}", file_path.display()))?;
    let stream = tokio_util::io::ReaderStream::new(file);
    let file_part =
        reqwest::multipart::Part::stream(reqwest::Body::wrap_stream(stream)).file_name(file_name);

    let mut form = reqwest::multipart::Form::new().part("file", file_part);
    if let Some(ch) = channel {
        form = form.text("channel", ch.to_string());
    }
    if !changelog.is_empty() {
        form = form.text("changelog", changelog.to_string());
    }

    let endpoint = format!(
        "{}/api/v1/apps/{}/releases",
        base_url.trim_end_matches('/'),
        app_slug
    );
    let client = reqwest::Client::new();
    let resp = client
        .post(&endpoint)
        .bearer_auth(token)
        .multipart(form)
        .send()
        .await
        .with_context(|| format!("Failed connecting to {endpoint}"))?;

    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        anyhow::bail!("Upload failed ({status}): {body}");
    }
    println!("{body}");
    Ok(())
}

async fn run_healthcheck(url: &str) -> anyhow::Result<()> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(4))
        .build()?;
    let resp = client.get(url).send().await?;
    if resp.status().is_success() {
        Ok(())
    } else {
        anyhow::bail!("Healthcheck failed with status {}", resp.status())
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("Shutdown signal received, draining connections");
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    async fn test_app_state() -> (AppState, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        let storage_dir = dir.path().join("storage");
        let cfg = ServerConfig {
            bind_addr: "127.0.0.1:0".to_string(),
            public_url: "https://apps.internal.test".to_string(),
            database_url: format!("sqlite://{}?mode=rwc", db_path.display()),
            storage_backend: "local".to_string(),
            local_storage_dir: storage_dir,
            s3_endpoint: String::new(),
            s3_region: "us-east-1".to_string(),
            s3_bucket: "stribe".to_string(),
            s3_access_key_id: String::new(),
            s3_secret_access_key: String::new(),
            s3_key_prefix: "stribe/".to_string(),
            s3_url_style: "virtual-host".to_string(),
            s3_public_base_url: None,
            download_mode: stribe_server::config::DownloadMode::Proxy,
            presign_ttl: std::time::Duration::from_secs(3600),
            cookie_secure: false,
            allowed_origins: vec!["https://apps.internal.test".to_string()],
            max_upload_bytes: 50 * 1024 * 1024,
            bootstrap_admin_username: None,
            bootstrap_admin_password: None,
            bootstrap_admin_email: None,
        };
        (AppState::initialize(cfg).await.unwrap(), dir)
    }

    #[tokio::test]
    async fn health_openapi_llms_and_csrf_guard_work() {
        let (state, _dir) = test_app_state().await;
        let router = build_router(state);

        // 1. /healthz & /readyz
        let resp = router
            .clone()
            .oneshot(Request::get("/healthz").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        let resp = router
            .clone()
            .oneshot(Request::get("/readyz").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 2. /api/v1/openapi.json & /llms.txt
        let resp = router
            .clone()
            .oneshot(
                Request::get("/api/v1/openapi.json")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        let resp = router
            .clone()
            .oneshot(Request::get("/llms.txt").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 3. Cross-site Origin on bootstrap is rejected with 403
        let resp = router
            .clone()
            .oneshot(
                Request::post("/api/v1/auth/bootstrap")
                    .header("content-type", "application/json")
                    .header("origin", "https://evil.attacker.example")
                    .body(Body::from(
                        r#"{"username":"admin","password":"StrongPassword123!"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);

        // 4. Legitimate bootstrap creates admin and returns 201 + HttpOnly cookie
        let resp = router
            .clone()
            .oneshot(
                Request::post("/api/v1/auth/bootstrap")
                    .header("content-type", "application/json")
                    .header("origin", "https://apps.internal.test")
                    .body(Body::from(
                        r#"{"username":"admin","password":"StrongPassword123!"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::CREATED);
        let set_cookie = resp
            .headers()
            .get("set-cookie")
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        assert!(set_cookie.contains("stribe_session=stbs_"));
        assert!(set_cookie.contains("HttpOnly"));

        // 5. Authenticated /mcp JSON-RPC initialize & tools/list via session cookie
        let session_pair = set_cookie.split(';').next().unwrap();
        let resp = router
            .clone()
            .oneshot(
                Request::post("/mcp")
                    .header("content-type", "application/json")
                    .header("origin", "https://apps.internal.test")
                    .header("cookie", session_pair)
                    .body(Body::from(
                        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }
}
