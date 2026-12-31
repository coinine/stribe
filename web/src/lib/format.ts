import type { InstallUrls, Platform, PublicReleaseEntry, Release } from '../types/api';
import { BASE_PATH } from './basePath';

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  const units = ['KB', 'MB', 'GB', 'TB'];
  let val = bytes / 1024;
  let idx = 0;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx++;
  }
  return `${val >= 100 ? val.toFixed(0) : val >= 10 ? val.toFixed(1) : val.toFixed(2)} ${units[idx]}`;
}

export function formatDateTime(iso: string | null | undefined, lang: 'zh-CN' | 'en-US'): string {
  if (!iso) return '—';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return new Intl.DateTimeFormat(lang, {
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    hour12: false,
  }).format(d);
}

export function formatRelativeTime(iso: string | null | undefined, lang: 'zh-CN' | 'en-US'): string {
  if (!iso) return '—';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  const diffSec = Math.round((d.getTime() - Date.now()) / 1000);
  const abs = Math.abs(diffSec);
  const rtf = new Intl.RelativeTimeFormat(lang, { numeric: 'auto' });

  if (abs < 60) return rtf.format(diffSec, 'second');
  const diffMin = Math.round(diffSec / 60);
  if (Math.abs(diffMin) < 60) return rtf.format(diffMin, 'minute');
  const diffHr = Math.round(diffMin / 60);
  if (Math.abs(diffHr) < 24) return rtf.format(diffHr, 'hour');
  const diffDay = Math.round(diffHr / 24);
  if (Math.abs(diffDay) < 30) return rtf.format(diffDay, 'day');
  return formatDateTime(iso, lang);
}

export function formatNumber(n: number): string {
  return new Intl.NumberFormat('en-US').format(n);
}

export function getPublicOrigin(configuredPublicUrl?: string | null): string {
  if (configuredPublicUrl && /^https?:\/\//i.test(configuredPublicUrl.trim())) {
    return configuredPublicUrl.trim().replace(/\/+$/, '');
  }
  return `${window.location.origin}${BASE_PATH}`;
}

export interface ResolvedInstallUrls {
  download_url: string;
  icon_url: string | null;
  ios_manifest_url?: string | null;
  ios_itms_url?: string | null;
  harmony_manifest_url?: string | null;
  harmony_ota_url?: string | null;
}

export function computeInstallUrls(
  release: Pick<Release, 'id' | 'platform' | 'icon_key'>,
  origin?: string | null,
  serverUrls?: InstallUrls | null,
): ResolvedInstallUrls {
  const base = getPublicOrigin(origin);
  const download_url =
    serverUrls?.package_url || serverUrls?.download_url || `${base}/dl/${release.id}/package`;
  const icon_url =
    serverUrls?.icon_url !== undefined
      ? serverUrls.icon_url
      : release.icon_key
        ? `${base}/dl/${release.id}/icon`
        : null;

  if (release.platform === 'ios') {
    const ios_manifest_url = serverUrls?.ios_manifest_url || `${base}/ota/ios/${release.id}/manifest.plist`;
    const ios_itms_url =
      serverUrls?.ios_itms_url ||
      `itms-services://?action=download-manifest&url=${encodeURIComponent(ios_manifest_url)}`;
    return { download_url, icon_url, ios_manifest_url, ios_itms_url };
  }

  if (release.platform === 'harmony') {
    const harmony_manifest_url =
      serverUrls?.harmony_manifest_url || `${base}/ota/harmony/${release.id}/manifest.json5`;
    const harmony_ota_url =
      serverUrls?.harmony_enterprise_url ||
      serverUrls?.harmony_ota_url ||
      `store://enterprise/manifest?url=${encodeURIComponent(harmony_manifest_url)}`;
    return { download_url, icon_url, harmony_manifest_url, harmony_ota_url };
  }

  return { download_url, icon_url };
}

export function normalizePublicRelease(
  item: PublicReleaseEntry | Release,
  origin?: string | null,
): { release: Release; channel_slug?: string; channel_name?: string; install_urls: ResolvedInstallUrls } {
  if ('release' in item && item.release) {
    return {
      release: item.release,
      channel_slug: item.channel_slug,
      channel_name: item.channel_name,
      install_urls: computeInstallUrls(item.release, origin, item.install_urls),
    };
  }
  const rel = item as Release;
  return {
    release: rel,
    install_urls: computeInstallUrls(rel, origin, null),
  };
}

export type VisitorOs = 'android' | 'ios' | 'harmony' | 'desktop';
export type InAppBrowser = 'wechat' | 'dingtalk' | 'feishu' | 'qq' | null;

export interface VisitorEnvironment {
  os: VisitorOs;
  inApp: InAppBrowser;
  isMobile: boolean;
  isHttps: boolean;
}

export function detectVisitorEnvironment(): VisitorEnvironment {
  const ua = typeof navigator !== 'undefined' ? navigator.userAgent : '';
  const platform = typeof navigator !== 'undefined' ? navigator.platform : '';
  const maxTouch = typeof navigator !== 'undefined' ? navigator.maxTouchPoints : 0;

  let inApp: InAppBrowser = null;
  if (/MicroMessenger/i.test(ua)) inApp = 'wechat';
  else if (/DingTalk/i.test(ua)) inApp = 'dingtalk';
  else if (/Lark|Feishu/i.test(ua)) inApp = 'feishu';
  else if (/QQ\/|MQQBrowser/i.test(ua) && !/MicroMessenger/i.test(ua)) inApp = 'qq';

  let os: VisitorOs = 'desktop';
  if (/OpenHarmony|HarmonyOS|HMSCore/i.test(ua)) {
    os = 'harmony';
  } else if (/iPhone|iPad|iPod/i.test(ua) || (platform === 'MacIntel' && maxTouch > 1)) {
    os = 'ios';
  } else if (/Android/i.test(ua)) {
    os = 'android';
  }

  return {
    os,
    inApp,
    isMobile: os !== 'desktop',
    isHttps: typeof window !== 'undefined' ? window.location.protocol === 'https:' : true,
  };
}

export function preferredPlatformForOs(os: VisitorOs, available: Platform[]): Platform {
  if (os !== 'desktop' && available.includes(os)) return os;
  if (available.length > 0) return available[0];
  return 'android';
}

export async function copyToClipboard(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard && window.isSecureContext) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // fallback below
  }
  try {
    const area = document.createElement('textarea');
    area.value = text;
    area.style.position = 'fixed';
    area.style.opacity = '0';
    document.body.appendChild(area);
    area.select();
    const ok = document.execCommand('copy');
    area.remove();
    return ok;
  } catch {
    return false;
  }
}

export function truncateHash(hash: string, lead = 12, tail = 8): string {
  if (hash.length <= lead + tail + 3) return hash;
  return `${hash.slice(0, lead)}…${hash.slice(-tail)}`;
}
