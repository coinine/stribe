# Stribe

**Stribe** 是一款使用 **Rust** 构建的极简、生产级、可私有化部署的企业内部 App 分发平台。

专为研发团队内部长期托管和分发 **Android (`.apk`)**、**iOS (`.ipa`)** 与 **HarmonyOS NEXT (`.hap` / `.app`)** 安装包而设计：元数据存储于 **SQLite (WAL)**，二进制包体存储于 **S3 协议对象存储**（原生兼容阿里云 OSS、腾讯云 COS、MinIO、Cloudflare R2、AWS S3），内置账号权限管理、Scoped Token API、二维码，以及原生 **MCP (Model Context Protocol)** AI 协同能力。

> [English README](./README.md) · [官方网站与文档](https://coinine.github.io/stribe-web/) · 基于 **Apache 2.0** 协议开源

---

## 核心特性

- **单一应用，三端独立分发**：同一 App 下同时托管 Android / iOS / 鸿蒙多渠道（Release / Beta / Dev / 自定义）安装包，永久保留历史版本；统一分发地址（`/d/{slug}`，支持 `?channel=&platform=&release=` 参数筛选）自动识别访问设备并支持自由切换平台下载。
- **支持根域名与二级目录部署**：只需设置 `STRIBE_PUBLIC_URL`（如 `https://apps.example.com` 或 `https://example.com/stribe`），同一二进制自动适配路由前缀、Cookie `Path`、前端 `<base href>` 与 OTA 清单地址，无需重新编译前端。
- **纯 Rust 原生三端解析与 OTA 直装**：
  - **Android (`.apk`)**：纯 Rust 解析二进制 AXML `AndroidManifest.xml`（包名、`versionName`、`versionCode`、`minSdk`/`targetSdk`、ABI 与应用图标）。
  - **iOS (`.ipa`)**：解析 `Info.plist`、`embedded.mobileprovision`（自动识别企业签 / Ad-Hoc / 开发签、Team 名称、过期时间、UDID 列表），自动还原苹果 `CgBI` 压缩图标，动态生成 `manifest.plist`（`itms-services://`）。
  - **HarmonyOS NEXT (`.hap` / `.app`)**：解析 `module.json` / `module.json5` / `pack.info`，自动计算 SHA-256 `packageHash`，动态生成符合华为企业内部分发规范的 `manifest.json5`（`store://enterprise/manifest?url=...`），内置同源 HTTPS 代理避免跨域失败。
- **SQLite WAL + S3 兼容存储 + 极低内存**：无需维护外部数据库或 Redis；大包上传流式落盘解析并流式推送到 OSS/COS/MinIO，避免内存膨胀，单容器常驻内存极低。
- **企业内网安全与基础权限**：首次启动引导初始化管理员、Argon2id 密码哈希、Opaque SHA-256 会话 Cookie（24h 滑动续期 / 30 天记住我）、`Origin`/`Sec-Fetch-Site` CSRF 校验、全局角色（`admin`/`maintainer`/`viewer`）与 App 级成员权限（`owner`/`maintainer`/`viewer`），支持下载页独立密码保护。
- **AI 友好与原生 MCP**：
  - 内置 Streamable HTTP (`POST /mcp`) 与 Stdio (`stribe mcp`) 双模式 MCP Server，暴露 12 个管理/分发工具、资源与 Prompt。
  - 原生提供 **OpenAPI 3.1** (`/api/v1/openapi.json`) 与 **`/llms.txt`**，错误响应自带 `code` 与修复建议 `hint`。
- **国内内网零 CDN 依赖的现代界面**：单二进制内嵌 React 19 + Tailwind v4 控制台与移动端下载页，默认简体中文（可一键切换英文）、浅色/深色/跟随系统三态主题、本地矢量 SVG 二维码、微信/钉钉内置浏览器跳转引导。

---

## 快速启动

### Docker Compose 一键部署

```bash
cp .env.example .env
# 编辑 .env，配置你的 HTTPS 公网/内网域名 STRIBE_PUBLIC_URL 与 OSS/COS/MinIO 凭据
docker compose up -d
```

打开 `http://localhost:8080` 即可完成首个管理员初始化。

### 对象存储配置示例

```env
# 阿里云 OSS（必须使用 virtual-host）
STRIBE_STORAGE_BACKEND=s3
STRIBE_S3_ENDPOINT=https://oss-cn-shanghai.aliyuncs.com
STRIBE_S3_REGION=cn-shanghai
STRIBE_S3_BUCKET=company-apps
STRIBE_S3_URL_STYLE=virtual-host
STRIBE_STORAGE_DOWNLOAD_MODE=proxy

# 腾讯云 COS（推荐使用 virtual-host）
STRIBE_STORAGE_BACKEND=s3
STRIBE_S3_ENDPOINT=https://cos.ap-shanghai.myqcloud.com
STRIBE_S3_REGION=ap-shanghai
STRIBE_S3_BUCKET=company-apps-1250000000
STRIBE_S3_URL_STYLE=virtual-host

# 自建 MinIO（使用 path）
STRIBE_STORAGE_BACKEND=s3
STRIBE_S3_ENDPOINT=http://minio:9000
STRIBE_S3_REGION=us-east-1
STRIBE_S3_BUCKET=stribe
STRIBE_S3_URL_STYLE=path
```

> **提示**：iOS `itms-services://` 与 HarmonyOS NEXT 企业网页直装均要求 HTTPS 站点；若对象存储桶为内网私有或跨域受限，保持 `STRIBE_STORAGE_DOWNLOAD_MODE=proxy` 即可由 Stribe 流式同源转发下载。

### CI/CD 自动上传

在控制台创建具备 `apps:read`、`releases:read`、`releases:write` 权限的 API Token 后，可在云效、GitHub Actions、Jenkins 或本地脚本直接调用：

```bash
curl -f -X POST "https://apps.example.com/api/v1/apps/acme-mobile/releases" \
  -H "Authorization: Bearer stb_your_token_here" \
  -F "channel=beta" \
  -F "changelog=修复登录态刷新问题，新增鸿蒙端构建" \
  -F "file=@./build/entry-default-signed.hap"
```

### 接入 AI 助手（MCP）

在 Cursor、Claude Desktop、Codex 或 T3 Code 中添加以下配置（Token 需勾选 `mcp` 权限）：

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

## 开源协议

Copyright 2026 Coinine. 本项目基于 [Apache License 2.0](./LICENSE) 开源。
