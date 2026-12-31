# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

delegated: Rust (Axum + SQLite + S3-compatible object storage) single-binary backend with embedded React 19 + Vite + Tailwind CSS v4 + shadcn/ui (Cove base-rhea aesthetic) frontend SPA, plus a standalone static documentation/landing website (`coinine/stribe-web`). Chosen because the user requested a minimal, production-grade, ultra-low-memory Rust internal app distribution platform with a Cove/Cloudflare-inspired UI, zero external CDN dependencies for mainland China intranets, and open-source Apache 2.0 publication under `https://github.com/coinine`.

## Users

- **Mobile Release Engineers & Developers**: Upload Android (`.apk`), iOS (`.ipa`), and HarmonyOS (`.hap`) builds manually via web drag-and-drop or automatically via CI/CD scripts, API tokens, and AI agents (MCP).
- **Internal QA Testers & Stakeholders**: Open unified app download links (`/d/{slug}`) or scan QR codes on desktop or mobile (Android, iOS, HarmonyOS NEXT) to install the right build for their OS and inspect historical versions without creating accounts unless required.
- **Platform Administrators**: Manage internal accounts, app-level RBAC permissions, scoped API tokens, and S3/OSS/COS storage configuration.

## Product Purpose

Stribe is an internal self-hosted App Distribution Platform built in Rust. It replaces public platforms requiring real-name verification (fir.im, Pgyer) and heavy runtimes with a fast, low-memory single container backed by SQLite metadata and S3-compatible object storage (Aliyun OSS, Tencent COS, MinIO, AWS S3, Cloudflare R2), preserving full multi-platform release history permanently.

## Positioning

Combines Zealot's enterprise domain hierarchy (App -> Channel -> Release + RBAC + S3 + decoupled package parser), apds's single-binary SQLite simplicity, native HarmonyOS NEXT Enterprise OTA (`manifest.json5`) alongside iOS (`manifest.plist`) and Android (`.apk`), and first-class AI/MCP interoperability (`/mcp`, `/api/v1/openapi.json`, `/llms.txt`).

## Operating Context

- Deployed internally inside a company (typically ~10–30 apps across Android, iOS, and HarmonyOS) via Docker Compose behind an HTTPS reverse proxy.
- Must operate reliably in mainland China without VPNs or third-party font/script CDNs.
- Visitors frequently open download links inside WeChat, DingTalk, or Feishu mobile browsers and need clear guidance to open in Safari or the system browser for OTA installation.
- *(Inferred from user's explicit autonomous brief)*: Default UI language is Simplified Chinese (`zh-CN`) with instant English (`en-US`) toggle; Light / Dark / System theme support; Opaque session cookies with Argon2id password hashing and CSRF origin checks.

## Capabilities and Constraints

- Account & password authentication with first-run admin bootstrap, Argon2id hashing, opaque SHA-256 hashed sessions (24h sliding / 30d remember-me), and global + per-app RBAC (`admin`, `maintainer`, `viewer` / app `owner`, `maintainer`, `viewer`).
- Scoped Personal Access Tokens (`stb_...`) for CI/CD uploads, metadata updates, and MCP tool calls.
- Native Model Context Protocol (MCP) server over Streamable HTTP (`/mcp`) and stdio (`stribe mcp`), plus OpenAPI 3.1 JSON and `/llms.txt`.
- Pure-Rust package parsing for Android `.apk`, iOS `.ipa` (including `embedded.mobileprovision` & CgBI PNG icons), and HarmonyOS `.hap`/`.app`.
- Single App hosting separate Android, iOS, and HarmonyOS builds across multiple channels (`release`, `beta`, `dev`, custom) with permanent history retention.
- Unified app download pages (`/d/{slug}`, with optional `?channel=&platform=&release=` query parameters), OS detection, platform switching, client-side SVG QR codes, download counters, and optional password protection.
- Deployment-agnostic subpath support driven by `STRIBE_PUBLIC_URL` (works identically at `/` or `/stribe/`).
- Streaming temp-file upload path so large builds keep RSS memory minimal.
- Open-sourced under Apache License 2.0 in `https://github.com/coinine/stribe` and `https://github.com/coinine/stribe-web`.

## Brand Commitments

- Name: **Stribe** (`coinine/stribe`).
- Aesthetic commitment from user's explicit brief and reference thread: Cloudflare-inspired precision developer console + `mugnavo/cove` (`shadcn/ui` + Tailwind v4 `base-rhea`) clarity, crisp 1px structural borders, high-density scannable tables, restrained neutral surfaces with confident signal accent, zero fluff.
- Zero external CDN dependencies (fonts, icons, QR generation all bundled locally).

## Evidence on Hand

- Real Rust backend API, pure-Rust binary package parsers, SQLite persistence, S3 SigV4 adapter, and live MCP tools built in this repository.
- No fabricated customer testimonials, external benchmarks, or third-party endorsements.

## Product Principles

1. **One App, Three Platforms, Zero Friction**: Android, iOS, and HarmonyOS live as first-class peers under one App and one unified `/d/{slug}` URL.
2. **Engineered for Intranet Reality**: Single container, SQLite WAL, S3/OSS/COS native support, zero CDN assumptions, instant Chinese/English UX.
3. **Human-Clear, AI-Native**: Every capability available in the console is cleanly exposed through scoped REST APIs, OpenAPI 3.1, `/llms.txt`, and MCP.
4. **Minimal Footprint, Permanent Memory**: Stream large artifacts without bloating RAM; never expire internal build history silently.
