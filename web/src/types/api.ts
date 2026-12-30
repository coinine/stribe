/**
 * Authoritative Stribe REST API v1 & MCP TypeScript contracts.
 * Mirrors `crates/stribe-core/src/models.rs` and `docs/api-contract.md`.
 */

export type Platform = 'android' | 'ios' | 'harmony';
export type GlobalRole = 'admin' | 'maintainer' | 'viewer';
export type AppRole = 'owner' | 'maintainer' | 'viewer';
export type AppVisibility = 'public_link' | 'password' | 'private';
export type ShortLinkTargetType = 'app' | 'channel' | 'release';

export type TokenScope =
  | 'apps:read'
  | 'apps:write'
  | 'releases:read'
  | 'releases:write'
  | 'shortlinks:write'
  | 'mcp'
  | 'admin';

export const ALL_TOKEN_SCOPES: TokenScope[] = [
  'apps:read',
  'apps:write',
  'releases:read',
  'releases:write',
  'shortlinks:write',
  'mcp',
  'admin',
];

export const ALL_PLATFORMS: Platform[] = ['android', 'ios', 'harmony'];

export interface ApiErrorBody {
  code: string;
  message: string;
  hint?: string;
}

export interface AuthStatus {
  needs_setup: boolean;
  public_url: string;
  storage_backend: string;
  version: string;
}

export interface User {
  id: string;
  username: string;
  email: string | null;
  display_name: string;
  role: GlobalRole;
  is_active: boolean;
  created_at: string;
  updated_at: string;
  last_login_at: string | null;
}

export interface Session {
  id: string;
  user_id: string;
  remember_me: boolean;
  ip_address: string | null;
  user_agent: string | null;
  expires_at: string;
  last_seen_at: string;
  created_at: string;
}

export interface ApiToken {
  id: string;
  user_id: string;
  name: string;
  token_prefix: string;
  scopes: TokenScope[];
  app_ids: string[] | null;
  expires_at: string | null;
  last_used_at: string | null;
  revoked_at: string | null;
  created_at: string;
}

export interface App {
  id: string;
  slug: string;
  name: string;
  description: string;
  icon_key: string | null;
  visibility: AppVisibility;
  default_channel_slug: string;
  android_package_name: string | null;
  ios_bundle_id: string | null;
  harmony_bundle_name: string | null;
  created_by: string | null;
  created_at: string;
  updated_at: string;
}

export interface AppMemberDetail {
  app_id: string;
  user_id: string;
  username: string;
  display_name: string;
  email: string | null;
  global_role: GlobalRole;
  role: AppRole;
  created_at: string;
}

export interface Channel {
  id: string;
  app_id: string;
  slug: string;
  name: string;
  description: string;
  is_default: boolean;
  created_at: string;
}

export interface ReleaseMetadata {
  // Android
  abis?: string[];
  target_sdk?: number | string;
  min_sdk?: number | string;
  // iOS
  profile_type?: 'enterprise' | 'ad_hoc' | 'development' | 'app_store' | string;
  profile_name?: string;
  team_name?: string;
  expiration_date?: string;
  provisioned_devices_count?: number;
  provisioned_devices?: string[];
  provisions_all_devices?: boolean;
  device_family?: number[] | string[];
  // HarmonyOS
  module_name?: string;
  module_type?: string;
  device_types?: string[];
  min_compatible_version_code?: number | string;
  [key: string]: unknown;
}

export interface Release {
  id: string;
  app_id: string;
  channel_id: string;
  platform: Platform;
  release_number: number;
  version_name: string;
  version_code: string;
  bundle_id: string;
  min_os_version: string | null;
  file_name: string;
  file_size: number;
  sha256: string;
  storage_key: string;
  icon_key: string | null;
  changelog: string;
  metadata: ReleaseMetadata;
  download_count: number;
  is_enabled: boolean;
  uploaded_by: string | null;
  created_at: string;
  updated_at: string;
}

export interface InstallUrls {
  download_page_url?: string;
  package_url?: string;
  download_url?: string;
  icon_url?: string | null;
  ios_manifest_url?: string | null;
  ios_itms_url?: string | null;
  harmony_manifest_url?: string | null;
  harmony_enterprise_url?: string | null;
  harmony_ota_url?: string | null;
}

export interface ShortLink {
  id: string;
  code: string;
  target_type: ShortLinkTargetType;
  app_id: string;
  channel_id: string | null;
  release_id: string | null;
  platform_filter: Platform | null;
  title: string;
  has_password: boolean;
  expires_at: string | null;
  click_count: number;
  is_active: boolean;
  created_by: string | null;
  created_at: string;
  updated_at: string;
}

export interface PlatformLatestSummary {
  platform: Platform;
  release_id: string;
  channel_id: string;
  channel_slug: string;
  release_number: number;
  version_name: string;
  version_code: string;
  file_size: number;
  download_count: number;
  created_at: string;
}

export interface AppSummaryView {
  app: App;
  channels_count: number;
  releases_count: number;
  total_downloads: number;
  latest_by_platform: PlatformLatestSummary[];
  primary_short_code: string | null;
}

export interface RecentReleaseItem {
  release: Release;
  app_slug: string;
  app_name: string;
  channel_slug: string;
  channel_name: string;
}

export interface PlatformOverview {
  total_apps: number;
  total_releases: number;
  total_downloads: number;
  total_short_links: number;
  total_users: number;
  storage_backend: string;
  recent_releases: RecentReleaseItem[];
}

export interface AppDetailResponse {
  app: App;
  channels: Channel[];
  short_links: ShortLink[];
  latest_by_platform: PlatformLatestSummary[];
}

export interface PublicAppInfo {
  id: string;
  slug: string;
  name: string;
  description: string;
  icon_key?: string | null;
  icon_url?: string | null;
  visibility: AppVisibility;
  default_channel_slug: string;
  android_package_name?: string | null;
  ios_bundle_id?: string | null;
  harmony_bundle_name?: string | null;
}

export interface PublicReleaseEntry {
  release: Release;
  channel_slug?: string;
  channel_name?: string;
  install_urls?: InstallUrls;
}

export interface PublicShortLinkMeta {
  id?: string;
  code: string;
  title: string;
  target_type: ShortLinkTargetType;
  platform_filter?: Platform | null;
  channel_id?: string | null;
  release_id?: string | null;
  has_password?: boolean;
}

export interface PublicDistributionResponse {
  locked: boolean;
  lock_reason?: 'password' | 'private' | null;
  app: PublicAppInfo;
  short_link?: PublicShortLinkMeta | null;
  channels?: Channel[];
  active_channel_slug?: string | null;
  platform_filter?: Platform | null;
  pinned_release_id?: string | null;
  releases?: Array<PublicReleaseEntry | Release>;
  public_url?: string;
}

export interface McpToolDefinition {
  name: string;
  description?: string;
  inputSchema?: {
    type?: string;
    properties?: Record<string, { type?: string; description?: string; enum?: string[] }>;
    required?: string[];
  };
}
