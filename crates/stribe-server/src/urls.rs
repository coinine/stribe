//! `urls`: Single source of truth for constructing Stribe download, icon, short-link, and OTA URLs.
//!
//! Single responsibility: build canonical public URLs for Android, iOS (`itms-services://`),
//! and HarmonyOS NEXT (`store://enterprise/manifest`) releases.

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Serialize;
use stribe_core::{Platform, Release};

/// RFC 3986 unreserved characters kept literal inside query-parameter values.
pub const QUERY_VALUE_ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

#[derive(Debug, Clone, Serialize)]
pub struct InstallUrls {
    pub download_page_url: String,
    pub package_url: String,
    pub icon_url: Option<String>,
    pub ios_manifest_url: Option<String>,
    pub ios_itms_url: Option<String>,
    pub harmony_manifest_url: Option<String>,
    pub harmony_enterprise_url: Option<String>,
}

pub fn build_install_urls(public_url: &str, app_slug: &str, release: &Release) -> InstallUrls {
    let base = public_url.trim_end_matches('/');
    let download_page_url = format!("{base}/d/{app_slug}");
    let package_url = format!("{base}/dl/{}/package", release.id);
    let icon_url = release
        .icon_key
        .as_ref()
        .map(|_| format!("{base}/dl/{}/icon", release.id));

    let (ios_manifest_url, ios_itms_url) = if release.platform == Platform::Ios {
        let manifest = format!("{base}/ota/ios/{}/manifest.plist", release.id);
        let encoded = utf8_percent_encode(&manifest, QUERY_VALUE_ENCODE_SET).to_string();
        let itms = format!("itms-services://?action=download-manifest&url={encoded}");
        (Some(manifest), Some(itms))
    } else {
        (None, None)
    };

    let (harmony_manifest_url, harmony_enterprise_url) = if release.platform == Platform::Harmony {
        let manifest = format!("{base}/ota/harmony/{}/manifest.json5", release.id);
        let encoded = utf8_percent_encode(&manifest, QUERY_VALUE_ENCODE_SET).to_string();
        let enterprise = format!("store://enterprise/manifest?url={encoded}");
        (Some(manifest), Some(enterprise))
    } else {
        (None, None)
    };

    InstallUrls {
        download_page_url,
        package_url,
        icon_url,
        ios_manifest_url,
        ios_itms_url,
        harmony_manifest_url,
        harmony_enterprise_url,
    }
}

pub fn build_short_link_url(public_url: &str, code: &str) -> String {
    format!("{}/s/{code}", public_url.trim_end_matches('/'))
}
