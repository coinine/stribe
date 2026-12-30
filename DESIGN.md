# Design System — Stribe

Documented directly from the implemented web surfaces (`web/src` embedded console & mobile download SPA, and `coinine/stribe-web` official product/documentation website).

## Visual World

**Cloudflare Developer Infrastructure × Cove (`base-rhea` OKLCH Precision)**
- Designed for high-clarity internal engineering operations and instant mobile QA distribution in both bright office daylight and dark developer environments.
- Zero external CDN assets: self-hosted `Inter Variable` + `JetBrains Mono Variable` paired with native CJK system stacks (`PingFang SC`, `Hiragino Sans GB`, `Microsoft YaHei`).

## Color Architecture

Color scheme uses native `<meta name="color-scheme" content="light dark">` paired with `:root:has(> head > meta[name="color-scheme"][content="dark" | "light"])`, `light-dark()` tokens, `@media (prefers-color-scheme: dark)` fallbacks, and an inline pre-paint FOUC prevention script synchronized across tabs via `window` `storage`.

| Semantic Token | Light Mode | Dark Mode | Role |
| --- | --- | --- | --- |
| `--st-canvas` | `#f7f8fa` | `#0b0e14` | Structural page ground |
| `--st-surface` | `#ffffff` | `#121721` | Primary cards, tables, modals |
| `--st-rail` | `#f3f5f8` | `#0f131c` | Collapsible console navigation rail |
| `--st-border` | `#e2e7ef` | `rgba(255, 255, 255, 0.09)` | Crisp 1px architectural separators |
| `--st-brand` | `#d94e14` | `#f97316` | Primary actions, Stribe mark emphasis |
| `--st-link` | `#0051c3` | `#60a5fa` | Active navigation, technical links, focus |
| `--st-android` | `#15803d` | `#22c55e` | Android platform indicators |
| `--st-ios` | `#1e293b` | `#e2e8f0` | iOS platform indicators |
| `--st-harmony` | `#1d4ed8` | `#60a5fa` | HarmonyOS NEXT indicators |

## Signature Moves

1. **Tri-Platform Matrix Strip (Console — Operate)**: Displays latest Android, iOS, and HarmonyOS versions inline on every App row and detail header alongside one-click `/s/{code}` copy and vector QR modal.
2. **Adaptive Tri-Platform Install Card (Download Page — Operate/Mobile)**: Automatically selects the visitor's OS (with manual Android/iOS/HarmonyOS switching), surfaces WeChat/DingTalk/Feishu WebView browser-escape banners, renders local vector SVG QR codes, and provides native `itms-services://` and HarmonyOS `store://enterprise/manifest` CTAs.
3. **Interactive Distribution & MCP Inspector (Official Site — Persuade/Read)**: Real-time four-tab preview of `/s/acme`, iOS `manifest.plist`, HarmonyOS `manifest.json5`, and live `/mcp` JSON-RPC outputs in the opening viewport.

## Platform & Craft Discipline

- **Modals**: Native `<dialog>` (`showModal()`, `closedby="any"` + Safari pointer fallback, `returnValue` reset, `overscroll-behavior: contain` on `:modal` & `::backdrop`).
- **Tables**: Container-query `.table-wrapper` (`container-type: inline-size`) with sticky `<thead>` and stacked card layout below `640px`.
- **Forms**: HTML5 constraint validation paired with `:is(:user-invalid, .user-invalid-fallback)` and synchronized `aria-invalid` / `aria-describedby` live announcements.
- **Browser Chrome**: Themed `::selection`, `caret-color`, `tabular-nums` for metrics/versions/hashes, and untransitioned `scrollbar-color` with `@supports not (scrollbar-color: auto)` WebKit fallbacks.
- **Refusals Honored**: No kickers/eyebrows above headings, no emoji icons (all `lucide-react` + bespoke geometric SVGs), no nested cards, no gradient text.
