# Stribe

**Stribe** is a minimal, production-grade, self-hosted internal App Distribution Platform written in **Rust**.

Built for engineering teams distributing **Android (`.apk`)**, **iOS (`.ipa`)**, and **HarmonyOS NEXT (`.hap` / `.app`)** builds internally — with **SQLite** metadata, **S3-compatible object storage** (Aliyun OSS, Tencent COS, MinIO, Cloudflare R2, AWS S3), **scoped API tokens**, and native **MCP (Model Context Protocol)** AI support — packaged into a single low-memory binary and container.

> [简体中文文档](./README.zh-CN.md) · [Official Website & Docs](https://coinine.github.io/stribe-web/) · Licensed under **Apache 2.0**

---

## Why Stribe?

- **One App, Three Platforms**: Manage Android `.apk`, iOS `.ipa`, and HarmonyOS `.hap` builds under one App and one unified URL (`/d/{slug}`, with optional `?channel=&platform=&release=`), with automatic OS detection, platform switching tabs, and permanent build history.
- **Root or Subpath Deployment**: Works identically at root domain (`https://apps.example.com`) or under a subdirectory (`https://example.com/stribe`) solely via `STRIBE_PUBLIC_URL` — one compiled binary, no rebuild needed.
- **Native Tri-Platform OTA & Parsing (Pure Rust)**:
  - **Android**: Binary AXML `AndroidManifest.xml` decoding (package, `versionName`, `versionCode`, `minSdk`/`targetSdk`, ABIs, icon).
  - **iOS**: `Info.plist`, `embedded.mobileprovision` inspection (Enterprise / Ad-Hoc / Development, team, expiry, UDIDs), Apple `CgBI` PNG icon un-swizzling, and dynamic `manifest.plist` (`itms-services://`).
  - **HarmonyOS NEXT**: `module.json` / `module.json5` / `pack.info` parsing, SHA-256 `packageHash`, and dynamic Enterprise OTA `manifest.json5` (`store://enterprise/manifest?url=...`) with same-origin HTTPS proxy support.
- **SQLite WAL + S3-Compatible Storage**: Zero external database servers to maintain. Package binaries stream directly to a temporary file and on to **Aliyun OSS**, **Tencent COS**, **MinIO**, **Cloudflare R2**, or **AWS S3** (with local filesystem fallback for development) — keeping RSS memory tiny even for 500 MB IPAs.
- **Enterprise Auth & RBAC**: First-run admin bootstrap, Argon2id password hashing, opaque SHA-256 hashed session cookies (24h sliding / 30d remember-me), `Origin`/`Sec-Fetch-Site` CSRF guard, global roles (`admin`, `maintainer`, `viewer`), per-app membership (`owner`, `maintainer`, `viewer`), and optional download page password protection.
- **AI-Friendly & MCP Native**:
  - Built-in **MCP Server** over Streamable HTTP (`POST /mcp`) and stdio (`stribe mcp`) with 12 tools, resources, and prompts.
  - **OpenAPI 3.1** (`/api/v1/openapi.json`), **`/llms.txt`**, and structured `{ error: { code, message, hint } }` responses.
- **Zero-CDN Responsive Console & Mobile Download Page**: Embedded React + Tailwind v4 + shadcn-inspired console with Simplified Chinese (`zh-CN`) / English (`en-US`), Light / Dark / System themes, client-side SVG QR codes, and WeChat/DingTalk in-app browser open-in-Safari/browser guidance.

---

## Architecture

Stribe is structured as a strict unidirectional 6-crate Rust workspace following Clean Architecture / DIP:

```
stribe-server  ──▶  stribe-mcp  ──┐
       │                          ▼
       ├──▶ stribe-db      ──▶ stribe-core (Models, Port Traits, RBAC Policy, Services, OTA Manifests)
       ├──▶ stribe-storage ──▶   ▲
       └──▶ stribe-parser  ──────┘
```

| Crate | Responsibility |
| --- | --- |
| `stribe-core` | Pure domain models, ISP port traits, Pundit-style RBAC policy, OTA manifest generators (`manifest.plist` & `manifest.json5`), application services. Zero I/O dependencies. |
| `stribe-parser` | Pure-Rust random-access zip parsers for `.apk` (binary AXML), `.ipa` (`Info.plist`, `mobileprovision`, `CgBI` PNG), and `.hap`/`.app` (`module.json5`, `pack.info`). |
| `stribe-storage` | RFC-compliant AWS SigV4 S3 client (`reqwest` + `rustls`, Virtual-Host & Path URL styles, streaming upload/download, presigned GET/PUT) + Local filesystem adapter. |
| `stribe-db` | SQLite WAL persistence via `sqlx` with embedded migrations and single-roundtrip JOIN auth queries. |
| `stribe-mcp` | Model Context Protocol JSON-RPC 2.0 server exposing Stribe tools, resources, and prompts to AI agents. |
| `stribe-server` | Axum HTTP API, public download & OTA routes, `/mcp`, `/api/v1/openapi.json`, `/llms.txt`, embedded SPA (`rust-embed`) with OG tag injection, and CLI (`serve`, `mcp`, `upload`, `healthcheck`). |

---

## Quickstart

### Docker Compose (Recommended)

```bash
cp .env.example .env
# Edit .env with your STRIBE_PUBLIC_URL and S3/OSS/COS credentials
docker compose up -d
```

Open `http://localhost:8080` to create your initial administrator account.

### Aliyun OSS / Tencent COS / MinIO Configuration

```env
# Aliyun OSS
STRIBE_STORAGE_BACKEND=s3
STRIBE_S3_ENDPOINT=https://oss-cn-shanghai.aliyuncs.com
STRIBE_S3_REGION=cn-shanghai
STRIBE_S3_BUCKET=your-bucket
STRIBE_S3_URL_STYLE=virtual-host
STRIBE_STORAGE_DOWNLOAD_MODE=proxy

# Tencent COS
STRIBE_STORAGE_BACKEND=s3
STRIBE_S3_ENDPOINT=https://cos.ap-shanghai.myqcloud.com
STRIBE_S3_REGION=ap-shanghai
STRIBE_S3_BUCKET=your-bucket-1250000000
STRIBE_S3_URL_STYLE=virtual-host

# MinIO
STRIBE_STORAGE_BACKEND=s3
STRIBE_S3_ENDPOINT=http://minio:9000
STRIBE_S3_REGION=us-east-1
STRIBE_S3_BUCKET=stribe
STRIBE_S3_URL_STYLE=path
```

### CI/CD Upload via Token API

Create an API token (`apps:read`, `releases:read`, `releases:write`) in the Console, then upload from any CI pipeline:

```bash
curl -f -X POST "https://apps.example.com/api/v1/apps/acme-mobile/releases" \
  -H "Authorization: Bearer stb_your_token_here" \
  -F "channel=beta" \
  -F "changelog=Fix login flow and update HarmonyOS icon" \
  -F "file=@./build/app-release.apk"
```

Or use the built-in CLI:

```bash
stribe upload \
  --url https://apps.example.com \
  --token "$STRIBE_TOKEN" \
  --app acme-mobile \
  --channel beta \
  --changelog "Build 2.4.1" \
  ./build/entry-default-signed.hap
```

### Connect AI Agents via MCP

Add Stribe's Streamable HTTP MCP endpoint to Cursor, Claude Desktop, Codex, or T3 Code (token scope: `mcp`, `apps:read`, `releases:read`, etc.):

```json
{
  "mcpServers": {
    "stribe": {
      "url": "https://apps.example.com/mcp",
      "headers": {
        "Authorization": "Bearer stb_your_mcp_token"
      }
    }
  }
}
```

---

## Development

```bash
# 1. Build embedded web frontend
cd web && pnpm install && pnpm run build && cd ..

# 2. Run Rust server locally (SQLite + local storage)
STRIBE_PUBLIC_URL=http://localhost:8080 cargo run -p stribe-server -- serve

# 3. Run full test suite & lints
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

---

## License

Copyright 2026 Coinine. Licensed under the [Apache License, Version 2.0](./LICENSE).
