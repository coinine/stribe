//! `ipa`: Pure-Rust iOS `.ipa` parser for `Info.plist`, `embedded.mobileprovision`, and icons.
//!
//! Single responsibility: inspect an on-disk `.ipa` ZIP archive, extract app metadata and
//! provisioning profile classification, and normalize Apple `CgBI` PNG icons.

use crate::icon::normalize_apple_png;
use plist::Value as PlistValue;
use serde_json::json;
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::Path;
use stribe_core::{DomainError, DomainResult, PackageParser, ParsedPackage, Platform};
use zip::ZipArchive;

const MAX_PLIST_BYTES: u64 = 16 * 1024 * 1024;
const MAX_ICON_BYTES: u64 = 8 * 1024 * 1024;
const MAX_PROVISIONED_DEVICES: usize = 200;

/// Pure-Rust iOS `.ipa` package parser implementing [`PackageParser`].
#[derive(Debug, Default, Clone, Copy)]
pub struct IpaParser;

impl PackageParser for IpaParser {
    fn supports_extension(&self, ext: &str) -> bool {
        ext.trim_start_matches('.').eq_ignore_ascii_case("ipa")
    }

    fn parse_file(&self, path: &Path, _original_file_name: &str) -> DomainResult<ParsedPackage> {
        let file = File::open(path).map_err(|e| {
            DomainError::package_parse(
                format!("Failed to open IPA file: {e}"),
                "Ensure the uploaded IPA file exists and is readable.",
            )
        })?;
        let mut archive = ZipArchive::new(file).map_err(|e| {
            DomainError::package_parse(
                format!("Invalid IPA ZIP archive: {e}"),
                "Verify the uploaded file is a valid iOS .ipa package.",
            )
        })?;

        let (app_prefix, info_plist_path) = locate_app_info_plist(&archive).ok_or_else(|| {
            DomainError::package_parse(
                "Could not locate Payload/*.app/Info.plist inside IPA archive.",
                "Ensure the .ipa contains a valid Payload/<App>.app/Info.plist bundle.",
            )
        })?;

        let info_bytes = read_entry_capped(&mut archive, &info_plist_path, MAX_PLIST_BYTES)?;
        let info_val = PlistValue::from_reader(Cursor::new(&info_bytes)).map_err(|e| {
            DomainError::package_parse(
                format!("Failed to parse Info.plist: {e}"),
                "Ensure Payload/*.app/Info.plist is a valid XML or binary property list.",
            )
        })?;
        let dict = info_val.as_dictionary().ok_or_else(|| {
            DomainError::package_parse(
                "Info.plist root element is not a dictionary.",
                "Ensure Info.plist conforms to Apple's bundle specification.",
            )
        })?;

        let bundle_id = plist_str(dict, "CFBundleIdentifier")
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                DomainError::package_parse(
                    "Info.plist is missing CFBundleIdentifier.",
                    "Ensure CFBundleIdentifier is configured in Xcode build settings.",
                )
            })?;

        let app_name = plist_str(dict, "CFBundleDisplayName")
            .or_else(|| plist_str(dict, "CFBundleName"))
            .filter(|s| !s.is_empty());
        let version_code = plist_str(dict, "CFBundleVersion").unwrap_or_default();
        let version_name = plist_str(dict, "CFBundleShortVersionString")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if version_code.is_empty() {
                    "0.0.0".to_string()
                } else {
                    version_code.clone()
                }
            });
        let version_code = if version_code.is_empty() {
            version_name.clone()
        } else {
            version_code
        };
        let min_os_version = plist_str(dict, "MinimumOSVersion").filter(|s| !s.is_empty());

        let mut meta = serde_json::Map::new();
        let device_families = extract_device_families(dict);
        if !device_families.is_empty() {
            meta.insert("device_families".to_string(), json!(device_families));
        }

        // Parse embedded.mobileprovision if present.
        let provision_path = format!("{app_prefix}embedded.mobileprovision");
        if let Ok(prov_bytes) = read_entry_capped(&mut archive, &provision_path, MAX_PLIST_BYTES) {
            if let Ok(prov) = parse_mobileprovision(&prov_bytes) {
                meta.insert("profile_type".to_string(), json!(prov.profile_type));
                if let Some(name) = prov.name {
                    meta.insert("profile_name".to_string(), json!(name));
                }
                if let Some(team) = prov.team_name {
                    meta.insert("team_name".to_string(), json!(team));
                }
                if let Some(exp) = prov.expiration_date {
                    meta.insert("expiration_date".to_string(), json!(exp));
                }
                meta.insert(
                    "provisions_all_devices".to_string(),
                    json!(prov.provisions_all_devices),
                );
                meta.insert(
                    "provisioned_devices_count".to_string(),
                    json!(prov.provisioned_devices_count),
                );
                meta.insert(
                    "provisioned_devices".to_string(),
                    json!(prov.provisioned_devices),
                );
            }
        }

        let icon_hints = extract_icon_name_hints(dict);
        let (icon_bytes, icon_content_type) =
            extract_and_normalize_icon(&mut archive, &app_prefix, &icon_hints);

        Ok(ParsedPackage {
            platform: Platform::Ios,
            app_name,
            bundle_id,
            version_name,
            version_code,
            min_os_version,
            icon_bytes,
            icon_content_type,
            metadata: serde_json::Value::Object(meta),
        })
    }
}

struct ParsedMobileProvision {
    name: Option<String>,
    team_name: Option<String>,
    expiration_date: Option<String>,
    provisions_all_devices: bool,
    provisioned_devices_count: usize,
    provisioned_devices: Vec<String>,
    profile_type: &'static str,
}

fn locate_app_info_plist(archive: &ZipArchive<File>) -> Option<(String, String)> {
    for name in archive.file_names() {
        let mut parts = name.split('/');
        let first = parts.next();
        let second = parts.next();
        let third = parts.next();
        let fourth = parts.next();

        if first == Some("Payload")
            && second.is_some_and(|s| s.ends_with(".app"))
            && third == Some("Info.plist")
            && fourth.is_none()
        {
            let app_dir = second?;
            return Some((format!("Payload/{app_dir}/"), name.to_string()));
        }
    }
    None
}

fn parse_mobileprovision(raw: &[u8]) -> DomainResult<ParsedMobileProvision> {
    let start = find_subslice(raw, b"<plist").ok_or_else(|| {
        DomainError::package_parse(
            "embedded.mobileprovision does not contain an XML <plist> payload.",
            "Ensure the provisioning profile is a valid CMS-signed mobileprovision file.",
        )
    })?;
    let end_tag = b"</plist>";
    let end_rel = find_subslice(&raw[start..], end_tag).ok_or_else(|| {
        DomainError::package_parse(
            "embedded.mobileprovision is missing closing </plist> tag.",
            "The provisioning profile appears truncated.",
        )
    })?;
    let plist_slice = &raw[start..start + end_rel + end_tag.len()];

    let val = PlistValue::from_reader_xml(Cursor::new(plist_slice)).map_err(|e| {
        DomainError::package_parse(
            format!("Failed to parse embedded.mobileprovision XML plist: {e}"),
            "Check that embedded.mobileprovision is not corrupted.",
        )
    })?;
    let dict = val.as_dictionary().ok_or_else(|| {
        DomainError::package_parse(
            "embedded.mobileprovision plist root is not a dictionary.",
            "Malformed provisioning profile.",
        )
    })?;

    let name = plist_str(dict, "Name");
    let team_name = plist_str(dict, "TeamName");
    let expiration_date = dict
        .get("ExpirationDate")
        .and_then(PlistValue::as_date)
        .map(|d| d.to_xml_format());
    let provisions_all_devices = dict
        .get("ProvisionsAllDevices")
        .and_then(PlistValue::as_boolean)
        .unwrap_or(false);

    let all_devices: Vec<String> = dict
        .get("ProvisionedDevices")
        .and_then(PlistValue::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(PlistValue::as_string)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();
    let provisioned_devices_count = all_devices.len();
    let provisioned_devices: Vec<String> = all_devices
        .into_iter()
        .take(MAX_PROVISIONED_DEVICES)
        .collect();

    let get_task_allow = dict
        .get("Entitlements")
        .and_then(PlistValue::as_dictionary)
        .and_then(|ent| ent.get("get-task-allow"))
        .and_then(PlistValue::as_boolean)
        .unwrap_or(false);

    let profile_type = if provisions_all_devices {
        "enterprise"
    } else if provisioned_devices_count > 0 {
        if get_task_allow {
            "development"
        } else {
            "ad_hoc"
        }
    } else {
        "app_store"
    };

    Ok(ParsedMobileProvision {
        name,
        team_name,
        expiration_date,
        provisions_all_devices,
        provisioned_devices_count,
        provisioned_devices,
        profile_type,
    })
}

fn extract_device_families(dict: &plist::Dictionary) -> Vec<String> {
    let Some(arr) = dict.get("UIDeviceFamily").and_then(PlistValue::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|v| {
            v.as_unsigned_integer()
                .or_else(|| v.as_signed_integer().and_then(|n| u64::try_from(n).ok()))
        })
        .map(|code| match code {
            1 => "iPhone".to_string(),
            2 => "iPad".to_string(),
            3 => "Apple TV".to_string(),
            4 => "Apple Watch".to_string(),
            7 => "Apple Vision".to_string(),
            other => format!("Family-{other}"),
        })
        .collect()
}

fn extract_icon_name_hints(dict: &plist::Dictionary) -> Vec<String> {
    let mut hints = Vec::new();

    for key in ["CFBundleIcons", "CFBundleIcons~ipad"] {
        if let Some(files) = dict
            .get(key)
            .and_then(PlistValue::as_dictionary)
            .and_then(|icons| icons.get("CFBundlePrimaryIcon"))
            .and_then(PlistValue::as_dictionary)
            .and_then(|primary| primary.get("CFBundleIconFiles"))
            .and_then(PlistValue::as_array)
        {
            for item in files {
                if let Some(s) = item.as_string() {
                    hints.push(s.to_ascii_lowercase());
                }
            }
        }
    }

    if let Some(files) = dict.get("CFBundleIconFiles").and_then(PlistValue::as_array) {
        for item in files {
            if let Some(s) = item.as_string() {
                hints.push(s.to_ascii_lowercase());
            }
        }
    }
    if let Some(single) = plist_str(dict, "CFBundleIconFile") {
        hints.push(single.to_ascii_lowercase());
    }
    hints
}

fn extract_and_normalize_icon(
    archive: &mut ZipArchive<File>,
    app_prefix: &str,
    icon_hints: &[String],
) -> (Option<Vec<u8>>, Option<String>) {
    let mut best: Option<(i32, u64, String)> = None;

    for idx in 0..archive.len() {
        let Ok(entry) = archive.by_index_raw(idx) else {
            continue;
        };
        let name = entry.name().to_string();
        let size = entry.size();
        if size == 0 || size > MAX_ICON_BYTES {
            continue;
        }
        let Some(rel) = name.strip_prefix(app_prefix) else {
            continue;
        };
        // Only inspect top-level assets inside Payload/<App>.app/.
        if rel.contains('/') {
            continue;
        }
        let lower = rel.to_ascii_lowercase();
        if !lower.ends_with(".png") {
            continue;
        }

        let matches_hint = icon_hints.iter().any(|h| lower.starts_with(h));
        let matches_default = lower.starts_with("appicon") || lower.starts_with("icon");
        if !matches_hint && !matches_default {
            continue;
        }

        let priority = if matches_hint {
            200
        } else if lower.starts_with("appicon") {
            150
        } else {
            100
        };
        let scale_bonus = if lower.contains("@3x") {
            30
        } else if lower.contains("@2x") {
            20
        } else {
            0
        };
        let score = priority + scale_bonus;

        let replace = match &best {
            None => true,
            Some((best_score, best_size, _)) => (score, size) > (*best_score, *best_size),
        };
        if replace {
            best = Some((score, size, name));
        }
    }

    let Some((_, _, best_path)) = best else {
        return (None, None);
    };
    let Ok(raw_png) = read_entry_capped(archive, &best_path, MAX_ICON_BYTES) else {
        return (None, None);
    };
    let normalized = normalize_apple_png(&raw_png).unwrap_or(raw_png);
    (Some(normalized), Some("image/png".to_string()))
}

fn plist_str(dict: &plist::Dictionary, key: &str) -> Option<String> {
    dict.get(key)
        .and_then(PlistValue::as_string)
        .map(str::trim)
        .map(ToString::to_string)
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn read_entry_capped(
    archive: &mut ZipArchive<File>,
    entry_name: &str,
    max_bytes: u64,
) -> DomainResult<Vec<u8>> {
    let entry = archive.by_name(entry_name).map_err(|e| {
        DomainError::package_parse(
            format!("Entry '{entry_name}' not found in IPA: {e}"),
            "Ensure the IPA archive is complete.",
        )
    })?;
    let mut buf = Vec::new();
    entry
        .take(max_bytes + 1)
        .read_to_end(&mut buf)
        .map_err(|e| {
            DomainError::package_parse(
                format!("Failed to read '{entry_name}' from IPA: {e}"),
                "The IPA archive appears corrupted.",
            )
        })?;
    if buf.len() as u64 > max_bytes {
        return Err(DomainError::package_parse(
            format!("Entry '{entry_name}' exceeds safety limit."),
            "IPA metadata entry is unexpectedly large.",
        ));
    }
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icon::test_helpers::build_cgbi_png;
    use std::io::Write;
    use tempfile::NamedTempFile;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    fn build_synthetic_ipa(profile_xml: &str) -> NamedTempFile {
        let tmp = NamedTempFile::new().unwrap();
        let mut zip = ZipWriter::new(tmp.reopen().unwrap());
        let opts = SimpleFileOptions::default();

        let info_plist = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key>
  <string>com.acme.stribe.ios</string>
  <key>CFBundleDisplayName</key>
  <string>Acme iOS</string>
  <key>CFBundleShortVersionString</key>
  <string>3.1.0</string>
  <key>CFBundleVersion</key>
  <string>31042</string>
  <key>MinimumOSVersion</key>
  <string>15.0</string>
  <key>UIDeviceFamily</key>
  <array>
    <integer>1</integer>
    <integer>2</integer>
  </array>
  <key>CFBundleIcons</key>
  <dict>
    <key>CFBundlePrimaryIcon</key>
    <dict>
      <key>CFBundleIconFiles</key>
      <array>
        <string>AppIcon60x60</string>
      </array>
    </dict>
  </dict>
</dict>
</plist>"#;

        zip.start_file("Payload/Acme.app/Info.plist", opts).unwrap();
        zip.write_all(info_plist.as_bytes()).unwrap();

        // Wrap XML plist in fake CMS DER prefix/suffix bytes.
        let mut cms_envelope = vec![0x30, 0x82, 0x05, 0x00, 0x06, 0x09, 0x2A, 0x86];
        cms_envelope.extend_from_slice(profile_xml.as_bytes());
        cms_envelope.extend_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x01]);
        zip.start_file("Payload/Acme.app/embedded.mobileprovision", opts)
            .unwrap();
        zip.write_all(&cms_envelope).unwrap();

        // Nested extension Info.plist must be ignored.
        zip.start_file("Payload/Acme.app/PlugIns/Widget.appex/Info.plist", opts)
            .unwrap();
        zip.write_all(
            b"<plist><dict><key>CFBundleIdentifier</key><string>wrong</string></dict></plist>",
        )
        .unwrap();

        // Crushed CgBI PNG icons (@2x smaller, @3x larger).
        let icon_2x = build_cgbi_png(&[255, 100, 20, 255], 1, 1, &[0]);
        let icon_3x = build_cgbi_png(
            &[
                255, 100, 20, 255, 20, 200, 100, 255, 10, 20, 240, 255, 0, 0, 0, 0,
            ],
            2,
            2,
            &[0, 1],
        );
        zip.start_file("Payload/Acme.app/AppIcon60x60@2x.png", opts)
            .unwrap();
        zip.write_all(&icon_2x).unwrap();
        zip.start_file("Payload/Acme.app/AppIcon60x60@3x.png", opts)
            .unwrap();
        zip.write_all(&icon_3x).unwrap();

        zip.finish().unwrap();
        tmp
    }

    #[test]
    fn parses_enterprise_ipa_with_cgbi_icon_conversion() {
        let profile = r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0">
<dict>
  <key>Name</key><string>Acme In-House Dist</string>
  <key>TeamName</key><string>Acme Holdings Inc.</string>
  <key>ExpirationDate</key><date>2027-06-30T12:00:00Z</date>
  <key>ProvisionsAllDevices</key><true/>
</dict>
</plist>"#;
        let tmp = build_synthetic_ipa(profile);
        let parsed = IpaParser.parse_file(tmp.path(), "acme.ipa").unwrap();

        assert_eq!(parsed.platform, Platform::Ios);
        assert_eq!(parsed.bundle_id, "com.acme.stribe.ios");
        assert_eq!(parsed.app_name.as_deref(), Some("Acme iOS"));
        assert_eq!(parsed.version_name, "3.1.0");
        assert_eq!(parsed.version_code, "31042");
        assert_eq!(parsed.min_os_version.as_deref(), Some("15.0"));
        assert_eq!(parsed.metadata["profile_type"], "enterprise");
        assert_eq!(parsed.metadata["team_name"], "Acme Holdings Inc.");
        assert_eq!(parsed.metadata["profile_name"], "Acme In-House Dist");
        assert_eq!(parsed.metadata["expiration_date"], "2027-06-30T12:00:00Z");
        assert_eq!(parsed.metadata["provisions_all_devices"], true);
        assert_eq!(
            parsed.metadata["device_families"],
            json!(["iPhone", "iPad"])
        );

        // Verify icon was converted out of CgBI into a standard PNG.
        let icon = parsed.icon_bytes.expect("icon should be extracted");
        assert_eq!(parsed.icon_content_type.as_deref(), Some("image/png"));
        assert!(!icon.windows(4).any(|w| w == b"CgBI"));
    }

    #[test]
    fn classifies_ad_hoc_and_development_profiles_and_caps_devices() {
        let mut udid_xml = String::new();
        for i in 0..210 {
            udid_xml.push_str(&format!("<string>UDID-{i:04}</string>"));
        }
        let adhoc_profile = format!(
            r#"<plist version="1.0"><dict>
            <key>Name</key><string>QA AdHoc</string>
            <key>TeamName</key><string>Acme QA</string>
            <key>ProvisionedDevices</key><array>{udid_xml}</array>
            <key>Entitlements</key><dict><key>get-task-allow</key><false/></dict>
            </dict></plist>"#
        );
        let tmp = build_synthetic_ipa(&adhoc_profile);
        let parsed = IpaParser.parse_file(tmp.path(), "qa.ipa").unwrap();
        assert_eq!(parsed.metadata["profile_type"], "ad_hoc");
        assert_eq!(parsed.metadata["provisioned_devices_count"], 210);
        assert_eq!(
            parsed.metadata["provisioned_devices"]
                .as_array()
                .unwrap()
                .len(),
            200
        );

        let dev_profile = r#"<plist version="1.0"><dict>
            <key>Name</key><string>Dev Profile</string>
            <key>ProvisionedDevices</key><array><string>UDID-DEV-1</string></array>
            <key>Entitlements</key><dict><key>get-task-allow</key><true/></dict>
            </dict></plist>"#;
        let tmp_dev = build_synthetic_ipa(dev_profile);
        let parsed_dev = IpaParser.parse_file(tmp_dev.path(), "dev.ipa").unwrap();
        assert_eq!(parsed_dev.metadata["profile_type"], "development");

        let appstore_profile = r#"<plist version="1.0"><dict>
            <key>Name</key><string>App Store Dist</string>
            <key>TeamName</key><string>Acme Corp</string>
            <key>ProvisionsAllDevices</key><false/>
            </dict></plist>"#;
        let tmp_store = build_synthetic_ipa(appstore_profile);
        let parsed_store = IpaParser.parse_file(tmp_store.path(), "store.ipa").unwrap();
        assert_eq!(parsed_store.metadata["profile_type"], "app_store");
    }

    #[test]
    fn parses_binary_info_plist_ipa() {
        let tmp = NamedTempFile::new().unwrap();
        let mut zip = ZipWriter::new(tmp.reopen().unwrap());
        let opts = SimpleFileOptions::default();

        let mut dict = plist::Dictionary::new();
        dict.insert(
            "CFBundleIdentifier".into(),
            PlistValue::String("com.acme.binplist".into()),
        );
        dict.insert(
            "CFBundleName".into(),
            PlistValue::String("BinPlistApp".into()),
        );
        dict.insert(
            "CFBundleShortVersionString".into(),
            PlistValue::String("4.0.0".into()),
        );
        dict.insert("CFBundleVersion".into(), PlistValue::String("400".into()));
        dict.insert("MinimumOSVersion".into(), PlistValue::String("16.0".into()));
        let mut bin = Vec::new();
        plist::to_writer_binary(&mut bin, &PlistValue::Dictionary(dict)).unwrap();

        zip.start_file("Payload/Bin.app/Info.plist", opts).unwrap();
        zip.write_all(&bin).unwrap();
        zip.finish().unwrap();

        let parsed = IpaParser.parse_file(tmp.path(), "bin.ipa").unwrap();
        assert_eq!(parsed.bundle_id, "com.acme.binplist");
        assert_eq!(parsed.app_name.as_deref(), Some("BinPlistApp"));
        assert_eq!(parsed.version_name, "4.0.0");
        assert_eq!(parsed.version_code, "400");
        assert_eq!(parsed.min_os_version.as_deref(), Some("16.0"));
    }
}
