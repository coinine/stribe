//! `manifest`: Pure OTA installation manifest generators for iOS (`manifest.plist`)
//! and HarmonyOS NEXT Enterprise distribution (`manifest.json5`).
//!
//! Single responsibility: render spec-compliant, properly escaped OTA manifests.
//! Excludes: HTTP routing, S3 signing, and database lookups.

use serde_json::json;

/// Render a standards-compliant Apple `itms-services://` OTA `manifest.plist`.
pub fn render_ios_manifest_plist(
    app_title: &str,
    bundle_id: &str,
    bundle_version: &str,
    ipa_download_url: &str,
    icon_url: Option<&str>,
) -> String {
    let mut assets = format!(
        r#"        <dict>
          <key>kind</key>
          <string>software-package</string>
          <key>url</key>
          <string>{}</string>
        </dict>"#,
        xml_escape(ipa_download_url)
    );

    if let Some(icon) = icon_url {
        let escaped_icon = xml_escape(icon);
        assets.push_str(&format!(
            r#"
        <dict>
          <key>kind</key>
          <string>display-image</string>
          <key>needs-shine</key>
          <false/>
          <key>url</key>
          <string>{escaped_icon}</string>
        </dict>
        <dict>
          <key>kind</key>
          <string>full-size-image</string>
          <key>needs-shine</key>
          <false/>
          <key>url</key>
          <string>{escaped_icon}</string>
        </dict>"#
        ));
    }

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>items</key>
  <array>
    <dict>
      <key>assets</key>
      <array>
{assets}
      </array>
      <key>metadata</key>
      <dict>
        <key>bundle-identifier</key>
        <string>{bundle_id}</string>
        <key>bundle-version</key>
        <string>{bundle_version}</string>
        <key>kind</key>
        <string>software</string>
        <key>title</key>
        <string>{title}</string>
      </dict>
    </dict>
  </array>
</dict>
</plist>
"#,
        bundle_id = xml_escape(bundle_id),
        bundle_version = xml_escape(bundle_version),
        title = xml_escape(app_title),
    )
}

/// Parameters for HarmonyOS NEXT Enterprise web OTA `manifest.json5`.
pub struct HarmonyManifestParams<'a> {
    pub app_label: &'a str,
    pub bundle_name: &'a str,
    pub version_code: i64,
    pub version_name: &'a str,
    pub min_compatible_version_code: Option<i64>,
    pub deploy_domain: &'a str,
    pub module_name: &'a str,
    pub module_type: &'a str,
    pub device_types: &'a [String],
    pub package_url: &'a str,
    pub package_hash_sha256: &'a str,
    pub icon_url: Option<&'a str>,
}

/// Render a HarmonyOS NEXT Enterprise internal distribution `manifest.json5` (JSON-compatible JSON5).
pub fn render_harmony_manifest_json5(params: &HarmonyManifestParams<'_>) -> String {
    let devices: Vec<&str> = if params.device_types.is_empty() {
        vec!["phone", "tablet"]
    } else {
        params.device_types.iter().map(String::as_str).collect()
    };

    let icon_entry = params.icon_url.unwrap_or("");
    let min_compat = params
        .min_compatible_version_code
        .unwrap_or(params.version_code);

    let payload = json!({
        "app": {
            "bundleName": params.bundle_name,
            "bundleType": "app",
            "versionCode": params.version_code,
            "versionName": params.version_name,
            "label": params.app_label,
            "deployDomain": params.deploy_domain,
            "minCompatibleVersionCode": min_compat,
            "icons": {
                "normal": icon_entry,
                "large": icon_entry
            },
            "modules": [
                {
                    "name": params.module_name,
                    "type": params.module_type,
                    "deviceTypes": devices,
                    "packageUrl": params.package_url,
                    "packageHash": params.package_hash_sha256
                }
            ]
        }
    });

    serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string())
}

fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ios_manifest_escapes_xml_and_includes_assets() {
        let xml = render_ios_manifest_plist(
            "Acme & Co <Beta>",
            "com.acme.app",
            "2.1.0",
            "https://apps.example.com/dl/123/package?a=1&b=2",
            Some("https://apps.example.com/dl/123/icon"),
        );
        assert!(xml.contains("Acme &amp; Co &lt;Beta&gt;"));
        assert!(xml.contains("https://apps.example.com/dl/123/package?a=1&amp;b=2"));
        assert!(xml.contains("<string>display-image</string>"));
    }

    #[test]
    fn harmony_manifest_contains_required_enterprise_fields() {
        let devices = vec!["phone".to_string(), "tablet".to_string()];
        let out = render_harmony_manifest_json5(&HarmonyManifestParams {
            app_label: "Acme Mobile",
            bundle_name: "com.acme.harmony",
            version_code: 20401,
            version_name: "2.4.1",
            min_compatible_version_code: Some(20000),
            deploy_domain: "apps.example.com",
            module_name: "entry",
            module_type: "entry",
            device_types: &devices,
            package_url: "https://apps.example.com/dl/rel-1/package",
            package_hash_sha256: "abcdef0123456789",
            icon_url: Some("https://apps.example.com/dl/rel-1/icon"),
        });
        let val: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(val["app"]["bundleName"], "com.acme.harmony");
        assert_eq!(val["app"]["modules"][0]["packageHash"], "abcdef0123456789");
        assert_eq!(val["app"]["deployDomain"], "apps.example.com");
    }
}
