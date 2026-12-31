# Design System — Stribe

Documented directly from the implemented web surfaces (`web/src` embedded console & mobile download SPA, and `coinine/stribe-web` official product/documentation website).

## Visual World

**Unified Sky-Cyan-Teal Precision (`#7cdaff` Ramp)**
- Designed for high-clarity internal engineering operations and instant mobile QA distribution in both bright office daylight and dark developer environments.
- Zero external CDN assets: self-hosted `Inter Variable` + `JetBrains Mono Variable` paired with native CJK system stacks (`PingFang SC`, `Hiragino Sans GB`, `Microsoft YaHei`).

## Color Architecture

Color scheme uses native `<meta name="color-scheme" content="light dark">` paired with `:root:has(> head > meta[name="color-scheme"][content="dark" | "light"])`, `light-dark()` tokens, `@media (prefers-color-scheme: dark)` fallbacks, and an inline pre-paint FOUC prevention script synchronized across tabs via `window` `storage`.

| Semantic Token | Light Mode | Dark Mode | Role |
| --- | --- | --- | --- |
| `--st-canvas` | `#f4f8fa` | `#081117` | Structural sky-tinted page ground |
| `--st-surface` | `#ffffff` | `#0e1a22` | Primary cards, tables, modals |
| `--st-sidebar` | `#edf3f6` | `#0b151c` | Collapsible console navigation rail |
| `--st-border` | `#d8e4ec` | `rgba(124, 218, 255, 0.11)` | Crisp 1px architectural separators |
| `--st-brand` | `#03779e` | `#55cef5` | Primary actions, active emphasis (WCAG AA) |
| `--st-brand-mark` | `#0e9bc4` | `#7cdaff` | Brand icon emphasis & logo accent |
| `--st-accent` | `#027296` | `#7cdaff` | Active navigation, links, selection, focus ring |
| `--st-brand-soft` | `#e5f6fd` | `rgba(124, 218, 255, 0.13)` | Active nav fill, soft badges, banners |

## Logo Mark

Deep ocean slate emblem (`#072f40`) holding three layered distribution bars stepping through `#7cdaff` → `#38c2eb` → `#0d97bf`, mirrored in the inline SVG favicon for root- and subpath-safe rendering.

## Signature Moves

1. **Tri-Platform Matrix Strip (Console — Operate)**: Displays latest Android, iOS, and HarmonyOS versions inline on every App row and detail header alongside one-click `/d/{slug}` copy and vector QR modal.
2. **Adaptive Tri-Platform Install Card (Download Page — Operate/Mobile)**: Automatically selects the visitor's OS (with manual Android/iOS/HarmonyOS switching and optional `?channel=&platform=&release=` URL filters), surfaces WeChat/DingTalk/Feishu WebView browser-escape banners, renders local vector SVG QR codes, and provides native `itms-services://` and HarmonyOS `store://enterprise/manifest` CTAs.
3. **Interactive Distribution & MCP Inspector (Official Site — Persuade/Read)**: Real-time preview of `/d/acme`, iOS `manifest.plist`, HarmonyOS `manifest.json5`, and live `/mcp` JSON-RPC outputs in the opening viewport.

## Platform & Craft Discipline

- **Modals**: Native `<dialog>` (`showModal()`, `closedby="any"` + Safari pointer fallback, `returnValue` reset, `overscroll-behavior: contain` on `:modal` & `::backdrop`).
- **Tables**: Container-query `.table-wrapper` (`container-type: inline-size`) with sticky `<thead>` and stacked card layout below `640px`.
- **Forms**: HTML5 constraint validation paired with `:is(:user-invalid, .user-invalid-fallback)` and synchronized `aria-invalid` / `aria-describedby` live announcements.
- **Browser Chrome**: Themed `::selection`, `caret-color`, `tabular-nums` for metrics/versions/hashes, and untransitioned `scrollbar-color` with `@supports not (scrollbar-color: auto)` WebKit fallbacks.
- **Refusals Honored**: No kickers/eyebrows above headings, no emoji icons (all `lucide-react` + bespoke geometric SVGs), no nested cards, no gradient text.
