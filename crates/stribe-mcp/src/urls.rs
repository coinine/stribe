//! `urls`: Pure URL & OTA installation link builders shared across MCP tools and resources (SRP).

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Serialize;

use stribe_core::Platform;

/// RFC 3986 unreserved characters kept literal inside query-parameter values.
const QUERY_VALUE_ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// Computed download and platform-specific OTA installation URLs for a single release.
#[derive(Debug, Clone, Serialize)]
pub struct ReleaseInstallUrls {
    pub platform: Platform,
    pub download_url: String,
    pub primary_install_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ios_manifest_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ios_itms_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub harmony_manifest_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub harmony_ota_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
}

/// Normalize a public base URL by stripping trailing slashes.
pub fn normalize_base_url(public_url: &str) -> String {
    public_url.trim().trim_end_matches('/').to_string()
}

/// Build the unified public app download page URL (`/d/{slug}` with optional `?channel=`).
pub fn app_download_page_url(
    public_url: &str,
    app_slug: &str,
    channel_slug: Option<&str>,
) -> String {
    let base = public_url.trim_end_matches('/');
    match channel_slug.filter(|s| !s.is_empty()) {
        Some(ch) => {
            let encoded = utf8_percent_encode(ch, QUERY_VALUE_ENCODE_SET);
            format!("{base}/d/{app_slug}?channel={encoded}")
        }
        None => format!("{base}/d/{app_slug}"),
    }
}

/// Build the full short-link URL (`/s/{code}`).
pub fn short_link_url(public_url: &str, code: &str) -> String {
    let base = public_url.trim_end_matches('/');
    format!("{base}/s/{code}")
}

/// Build direct binary download and OTA manifest/scheme install URLs for a release.
pub fn release_install_urls(
    public_url: &str,
    release_id: &str,
    platform: Platform,
    has_icon: bool,
) -> ReleaseInstallUrls {
    let base = public_url.trim_end_matches('/');
    let download_url = format!("{base}/dl/{release_id}/package");
    let icon_url = has_icon.then(|| format!("{base}/dl/{release_id}/icon"));

    match platform {
        Platform::Android => ReleaseInstallUrls {
            platform,
            primary_install_url: download_url.clone(),
            download_url,
            ios_manifest_url: None,
            ios_itms_url: None,
            harmony_manifest_url: None,
            harmony_ota_url: None,
            icon_url,
        },
        Platform::Ios => {
            let manifest_url = format!("{base}/ota/ios/{release_id}/manifest.plist");
            let encoded = utf8_percent_encode(&manifest_url, QUERY_VALUE_ENCODE_SET).to_string();
            let itms_url = format!("itms-services://?action=download-manifest&url={encoded}");
            ReleaseInstallUrls {
                platform,
                download_url,
                primary_install_url: itms_url.clone(),
                ios_manifest_url: Some(manifest_url),
                ios_itms_url: Some(itms_url),
                harmony_manifest_url: None,
                harmony_ota_url: None,
                icon_url,
            }
        }
        Platform::Harmony => {
            let manifest_url = format!("{base}/ota/harmony/{release_id}/manifest.json5");
            let encoded = utf8_percent_encode(&manifest_url, QUERY_VALUE_ENCODE_SET).to_string();
            let ota_url = format!("store://enterprise/manifest?url={encoded}");
            ReleaseInstallUrls {
                platform,
                download_url,
                primary_install_url: ota_url.clone(),
                ios_manifest_url: None,
                ios_itms_url: None,
                harmony_manifest_url: Some(manifest_url),
                harmony_ota_url: Some(ota_url),
                icon_url,
            }
        }
    }
}
