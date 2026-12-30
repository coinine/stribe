//! `hap`: Pure-Rust HarmonyOS `.hap` and `.app` (App Pack) package parser.
//!
//! Single responsibility: extract HarmonyOS bundle metadata (`module.json`/`module.json5`,
//! `pack.info`, nested `.hap` inside `.app`) and media icon directly from on-disk archives.

use serde_json::{Value, json};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use stribe_core::{DomainError, DomainResult, PackageParser, ParsedPackage, Platform};
use tempfile::NamedTempFile;
use zip::ZipArchive;

const MAX_META_BYTES: u64 = 16 * 1024 * 1024;
const MAX_ICON_BYTES: u64 = 8 * 1024 * 1024;

/// Pure-Rust HarmonyOS `.hap` / `.app` package parser implementing [`PackageParser`].
#[derive(Debug, Default, Clone, Copy)]
pub struct HapParser;

impl PackageParser for HapParser {
    fn supports_extension(&self, ext: &str) -> bool {
        let clean = ext.trim_start_matches('.');
        clean.eq_ignore_ascii_case("hap") || clean.eq_ignore_ascii_case("app")
    }

    fn parse_file(&self, path: &Path, _original_file_name: &str) -> DomainResult<ParsedPackage> {
        let file = File::open(path).map_err(|e| {
            DomainError::package_parse(
                format!("Failed to open HarmonyOS package: {e}"),
                "Ensure the uploaded .hap/.app file exists and is readable.",
            )
        })?;
        let mut archive = ZipArchive::new(file).map_err(|e| {
            DomainError::package_parse(
                format!("Invalid HarmonyOS ZIP archive: {e}"),
                "Verify the uploaded file is a valid HarmonyOS .hap or .app package.",
            )
        })?;

        let pack_info = read_json5_if_present(&mut archive, "pack.info")?;
        let module_json = read_json5_if_present(&mut archive, "module.json")?
            .or(read_json5_if_present(&mut archive, "module.json5")?)
            .or(read_json5_if_present(&mut archive, "config.json")?);

        if let Some(module_doc) = module_json {
            return build_parsed_from_hap(&mut archive, &module_doc, pack_info.as_ref());
        }

        // HarmonyOS `.app` App Pack: check for nested `.hap` entry (preferring `entry` module).
        if let Some(nested_hap_name) = find_preferred_nested_hap(&archive, pack_info.as_ref()) {
            let tmp_hap = extract_nested_hap_to_temp(&mut archive, &nested_hap_name)?;
            let mut nested_parsed = self.parse_file(tmp_hap.path(), &nested_hap_name)?;
            if let Some(pi) = pack_info.as_ref() {
                enrich_from_pack_info(&mut nested_parsed, pi);
            }
            return Ok(nested_parsed);
        }

        // Fallback: `.app` archive containing only `pack.info`.
        if let Some(pi) = pack_info {
            return build_parsed_from_pack_info_only(&mut archive, &pi);
        }

        Err(DomainError::package_parse(
            "HarmonyOS archive contains neither module.json/module.json5 nor pack.info.",
            "Ensure the uploaded file is a valid HarmonyOS .hap or .app package.",
        ))
    }
}

fn build_parsed_from_hap(
    archive: &mut ZipArchive<File>,
    doc: &Value,
    pack_info: Option<&Value>,
) -> DomainResult<ParsedPackage> {
    let app = doc.get("app").unwrap_or(&Value::Null);
    let module = doc.get("module").unwrap_or(&Value::Null);
    let pi_app = pack_info
        .and_then(|p| p.get("summary"))
        .and_then(|s| s.get("app"));

    let bundle_id = json_str(app, "bundleName")
        .or_else(|| pi_app.and_then(|a| json_str(a, "bundleName")))
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            DomainError::package_parse(
                "HarmonyOS module manifest is missing app.bundleName.",
                "Ensure app.bundleName is defined in module.json5 or app.json5.",
            )
        })?;

    let version_code_num = json_i64(app, "versionCode").or_else(|| {
        pi_app
            .and_then(|a| a.get("version"))
            .and_then(|v| json_i64(v, "code"))
    });
    let version_code = version_code_num
        .map(|v| v.to_string())
        .or_else(|| json_str(app, "versionCode"))
        .unwrap_or_else(|| "0".to_string());

    let version_name = json_str(app, "versionName")
        .or_else(|| {
            pi_app
                .and_then(|a| a.get("version"))
                .and_then(|v| json_str(v, "name"))
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| version_code.clone());

    let min_compatible_version_code = json_i64(app, "minCompatibleVersionCode");

    let min_os_version = json_i64(app, "minAPIVersion")
        .map(|api| format!("API {api}"))
        .or_else(|| json_str(app, "minAPIVersion"))
        .or_else(|| {
            app.get("apiVersion")
                .and_then(|a| json_i64(a, "compatible"))
                .map(|api| format!("API {api}"))
        })
        .or_else(|| json_str(app, "compatibleSdkVersion"));

    let module_name = json_str(module, "name")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "entry".to_string());
    let module_type = json_str(module, "type")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "entry".to_string());

    let device_types = extract_string_array(module, "deviceTypes")
        .or_else(|| extract_string_array(module, "deviceType"))
        .or_else(|| extract_pack_info_device_types(pack_info, &module_name))
        .unwrap_or_default();

    let raw_label = json_str(app, "label").or_else(|| json_str(module, "label"));
    let app_name = resolve_harmony_label(archive, raw_label.as_deref(), &bundle_id);

    let icon_hint = json_str(app, "icon")
        .or_else(|| json_str(module, "icon"))
        .and_then(|s| s.strip_prefix("$media:").map(ToString::to_string));

    let (icon_bytes, icon_content_type) = extract_best_icon(archive, icon_hint.as_deref());

    let mut meta = serde_json::Map::new();
    meta.insert("module_name".to_string(), json!(module_name));
    meta.insert("module_type".to_string(), json!(module_type));
    meta.insert("device_types".to_string(), json!(device_types));
    if let Some(min_compat) = min_compatible_version_code {
        meta.insert("min_compatible_version_code".to_string(), json!(min_compat));
    }

    Ok(ParsedPackage {
        platform: Platform::Harmony,
        app_name: Some(app_name),
        bundle_id,
        version_name,
        version_code,
        min_os_version,
        icon_bytes,
        icon_content_type,
        metadata: Value::Object(meta),
    })
}

fn build_parsed_from_pack_info_only(
    archive: &mut ZipArchive<File>,
    pack_info: &Value,
) -> DomainResult<ParsedPackage> {
    let summary = pack_info.get("summary").unwrap_or(&Value::Null);
    let app = summary.get("app").unwrap_or(&Value::Null);

    let bundle_id = json_str(app, "bundleName")
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            DomainError::package_parse(
                "HarmonyOS pack.info is missing summary.app.bundleName.",
                "Ensure pack.info is generated by Hvigor / DevEco Studio.",
            )
        })?;

    let version_code = app
        .get("version")
        .and_then(|v| json_i64(v, "code"))
        .map(|n| n.to_string())
        .unwrap_or_else(|| "0".to_string());
    let version_name = app
        .get("version")
        .and_then(|v| json_str(v, "name"))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| version_code.clone());
    let min_compatible_version_code = app
        .get("version")
        .and_then(|v| json_i64(v, "minCompatibleVersionCode"));

    let first_module = summary
        .get("modules")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first());
    let distro = first_module.and_then(|m| m.get("distro"));
    let module_name = distro
        .and_then(|d| json_str(d, "moduleName"))
        .unwrap_or_else(|| "entry".to_string());
    let module_type = distro
        .and_then(|d| json_str(d, "moduleType"))
        .unwrap_or_else(|| "entry".to_string());
    let device_types = first_module
        .and_then(|m| extract_string_array(m, "deviceType"))
        .unwrap_or_default();
    let min_os_version = first_module
        .and_then(|m| m.get("apiVersion"))
        .and_then(|a| json_i64(a, "compatible"))
        .map(|api| format!("API {api}"));

    let (icon_bytes, icon_content_type) = extract_best_icon(archive, None);

    let mut meta = serde_json::Map::new();
    meta.insert("module_name".to_string(), json!(module_name));
    meta.insert("module_type".to_string(), json!(module_type));
    meta.insert("device_types".to_string(), json!(device_types));
    if let Some(min_compat) = min_compatible_version_code {
        meta.insert("min_compatible_version_code".to_string(), json!(min_compat));
    }

    Ok(ParsedPackage {
        platform: Platform::Harmony,
        app_name: Some(bundle_id.clone()),
        bundle_id,
        version_name,
        version_code,
        min_os_version,
        icon_bytes,
        icon_content_type,
        metadata: Value::Object(meta),
    })
}

fn enrich_from_pack_info(parsed: &mut ParsedPackage, pack_info: &Value) {
    let Some(obj) = parsed.metadata.as_object_mut() else {
        return;
    };
    if !obj.contains_key("min_compatible_version_code") {
        if let Some(min_compat) = pack_info
            .get("summary")
            .and_then(|s| s.get("app"))
            .and_then(|a| a.get("version"))
            .and_then(|v| json_i64(v, "minCompatibleVersionCode"))
        {
            obj.insert("min_compatible_version_code".to_string(), json!(min_compat));
        }
    }
}

fn find_preferred_nested_hap(
    archive: &ZipArchive<File>,
    pack_info: Option<&Value>,
) -> Option<String> {
    let preferred_name = pack_info
        .and_then(|p| p.get("packages"))
        .and_then(Value::as_array)
        .and_then(|pkgs| {
            pkgs.iter()
                .find(|pkg| json_str(pkg, "moduleType").as_deref() == Some("entry"))
                .or_else(|| pkgs.first())
                .and_then(|pkg| json_str(pkg, "name"))
        })
        .map(|n| {
            if n.ends_with(".hap") {
                n
            } else {
                format!("{n}.hap")
            }
        });

    let mut fallback: Option<String> = None;
    for name in archive.file_names() {
        if !name.to_ascii_lowercase().ends_with(".hap") {
            continue;
        }
        if preferred_name.as_deref() == Some(name) {
            return Some(name.to_string());
        }
        if fallback.is_none() || name.to_ascii_lowercase().contains("entry") {
            fallback = Some(name.to_string());
        }
    }
    fallback
}

fn extract_nested_hap_to_temp(
    archive: &mut ZipArchive<File>,
    entry_name: &str,
) -> DomainResult<NamedTempFile> {
    let mut entry = archive.by_name(entry_name).map_err(|e| {
        DomainError::package_parse(
            format!("Failed to locate nested HAP '{entry_name}': {e}"),
            "Ensure the HarmonyOS .app archive is intact.",
        )
    })?;
    let mut tmp = NamedTempFile::new().map_err(|e| {
        DomainError::package_parse(
            format!("Failed to allocate temp file for nested HAP: {e}"),
            "Check system temporary directory permissions and free disk space.",
        )
    })?;
    io::copy(&mut entry, tmp.as_file_mut()).map_err(|e| {
        DomainError::package_parse(
            format!("Failed to extract nested HAP '{entry_name}': {e}"),
            "The HarmonyOS .app archive appears corrupted.",
        )
    })?;
    Ok(tmp)
}

fn resolve_harmony_label(
    archive: &mut ZipArchive<File>,
    raw_label: Option<&str>,
    bundle_name: &str,
) -> String {
    let Some(label) = raw_label.map(str::trim).filter(|s| !s.is_empty()) else {
        return bundle_name.to_string();
    };
    let Some(res_key) = label.strip_prefix("$string:") else {
        return label.to_string();
    };

    for candidate in [
        "resources/base/element/string.json",
        "resources/zh_CN/element/string.json",
        "resources/en_US/element/string.json",
    ] {
        if let Ok(Some(doc)) = read_json5_if_present(archive, candidate) {
            if let Some(arr) = doc.get("string").and_then(Value::as_array) {
                for item in arr {
                    if json_str(item, "name").as_deref() == Some(res_key) {
                        if let Some(val) = json_str(item, "value").filter(|v| !v.is_empty()) {
                            return val;
                        }
                    }
                }
            }
        }
    }

    bundle_name.to_string()
}

fn extract_best_icon(
    archive: &mut ZipArchive<File>,
    preferred_stem: Option<&str>,
) -> (Option<Vec<u8>>, Option<String>) {
    let preferred_lower = preferred_stem.map(str::to_ascii_lowercase);
    let mut best: Option<(i32, u64, String, &'static str)> = None;

    for idx in 0..archive.len() {
        let Ok(entry) = archive.by_index_raw(idx) else {
            continue;
        };
        let name = entry.name().to_string();
        let size = entry.size();
        if size == 0 || size > MAX_ICON_BYTES {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if !lower.starts_with("resources/") || !lower.contains("/media/") {
            continue;
        }

        let content_type = if lower.ends_with(".png") {
            "image/png"
        } else if lower.ends_with(".webp") {
            "image/webp"
        } else {
            continue;
        };

        let file_name = lower.rsplit('/').next().unwrap_or("");
        let stem = file_name
            .strip_suffix(".png")
            .or_else(|| file_name.strip_suffix(".webp"))
            .unwrap_or(file_name);

        let name_score = if preferred_lower.as_deref() == Some(stem) {
            1000
        } else if stem == "app_icon" {
            900
        } else if stem == "icon" {
            820
        } else if stem == "layered_image" || stem == "foreground" {
            740
        } else if stem.contains("app_icon") || stem.contains("icon") {
            500
        } else {
            100
        };

        let dir_score = if lower.starts_with("resources/base/media/") {
            300
        } else {
            150
        };
        let fmt_score = if content_type == "image/png" { 40 } else { 20 };
        let total = name_score + dir_score + fmt_score;

        let replace = match &best {
            None => true,
            Some((best_score, best_size, _, _)) => (total, size) > (*best_score, *best_size),
        };
        if replace {
            best = Some((total, size, name, content_type));
        }
    }

    let Some((_, _, best_name, content_type)) = best else {
        return (None, None);
    };
    match read_entry_capped(archive, &best_name, MAX_ICON_BYTES) {
        Ok(Some(bytes)) if !bytes.is_empty() => (Some(bytes), Some(content_type.to_string())),
        _ => (None, None),
    }
}

fn extract_pack_info_device_types(
    pack_info: Option<&Value>,
    module_name: &str,
) -> Option<Vec<String>> {
    let modules = pack_info?.get("summary")?.get("modules")?.as_array()?;
    let target = modules
        .iter()
        .find(|m| {
            m.get("distro")
                .and_then(|d| json_str(d, "moduleName"))
                .as_deref()
                == Some(module_name)
        })
        .or_else(|| modules.first())?;
    extract_string_array(target, "deviceType")
}

fn read_json5_if_present(
    archive: &mut ZipArchive<File>,
    entry_name: &str,
) -> DomainResult<Option<Value>> {
    let Some(bytes) = read_entry_capped(archive, entry_name, MAX_META_BYTES)? else {
        return Ok(None);
    };
    let text = String::from_utf8_lossy(&bytes);
    let parsed: Value = json5::from_str(&text).map_err(|e| {
        DomainError::package_parse(
            format!("Failed to parse HarmonyOS '{entry_name}' as JSON5: {e}"),
            "Ensure the HarmonyOS manifest file is valid JSON or JSON5.",
        )
    })?;
    Ok(Some(parsed))
}

fn read_entry_capped(
    archive: &mut ZipArchive<File>,
    entry_name: &str,
    max_bytes: u64,
) -> DomainResult<Option<Vec<u8>>> {
    let entry = match archive.by_name(entry_name) {
        Ok(e) => e,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(e) => {
            return Err(DomainError::package_parse(
                format!("Failed to access '{entry_name}' in HarmonyOS archive: {e}"),
                "The HarmonyOS package appears corrupted.",
            ));
        }
    };
    let mut buf = Vec::new();
    entry
        .take(max_bytes + 1)
        .read_to_end(&mut buf)
        .map_err(|e| {
            DomainError::package_parse(
                format!("Failed to read '{entry_name}' from HarmonyOS archive: {e}"),
                "The HarmonyOS package appears corrupted.",
            )
        })?;
    if buf.len() as u64 > max_bytes {
        return Err(DomainError::package_parse(
            format!("Entry '{entry_name}' exceeds safety limit."),
            "HarmonyOS metadata file is unexpectedly large.",
        ));
    }
    Ok(Some(buf))
}

fn json_str(obj: &Value, key: &str) -> Option<String> {
    obj.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .map(ToString::to_string)
}

fn json_i64(obj: &Value, key: &str) -> Option<i64> {
    obj.get(key).and_then(|v| {
        v.as_i64()
            .or_else(|| v.as_u64().and_then(|u| i64::try_from(u).ok()))
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
    })
}

fn extract_string_array(obj: &Value, key: &str) -> Option<Vec<String>> {
    let arr = obj.get(key)?.as_array()?;
    let vals: Vec<String> = arr
        .iter()
        .filter_map(Value::as_str)
        .map(ToString::to_string)
        .collect();
    if vals.is_empty() { None } else { Some(vals) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icon::test_helpers::build_standard_png;
    use std::io::Write;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    fn build_synthetic_hap(label: &str) -> NamedTempFile {
        let tmp = NamedTempFile::new().unwrap();
        let mut zip = ZipWriter::new(tmp.reopen().unwrap());
        let opts = SimpleFileOptions::default();

        // JSON5 with comments and trailing commas
        let module_json5 = format!(
            r#"{{
              // HarmonyOS NEXT stage-model manifest
              app: {{
                bundleName: "com.acme.stribe.harmony",
                versionName: "1.5.2",
                versionCode: 10502,
                minCompatibleVersionCode: 10000,
                minAPIVersion: 12,
                label: "{label}",
                icon: "$media:app_icon",
              }},
              module: {{
                name: "entry",
                type: "entry",
                deviceTypes: ["phone", "tablet", "2in1",],
              }},
            }}"#
        );
        zip.start_file("module.json5", opts).unwrap();
        zip.write_all(module_json5.as_bytes()).unwrap();

        let pack_info = r#"{
          "summary": {
            "app": {
              "bundleName": "com.acme.stribe.harmony",
              "version": { "code": 10502, "name": "1.5.2" }
            }
          }
        }"#;
        zip.start_file("pack.info", opts).unwrap();
        zip.write_all(pack_info.as_bytes()).unwrap();

        let icon = build_standard_png(&[255, 128, 0, 255], 1, 1);
        zip.start_file("resources/base/media/app_icon.png", opts)
            .unwrap();
        zip.write_all(&icon).unwrap();

        zip.finish().unwrap();
        tmp
    }

    #[test]
    fn parses_hap_with_module_json5_pack_info_and_icon() {
        let tmp = build_synthetic_hap("Acme HarmonyOS");
        let parsed = HapParser.parse_file(tmp.path(), "acme-entry.hap").unwrap();

        assert_eq!(parsed.platform, Platform::Harmony);
        assert_eq!(parsed.bundle_id, "com.acme.stribe.harmony");
        assert_eq!(parsed.app_name.as_deref(), Some("Acme HarmonyOS"));
        assert_eq!(parsed.version_name, "1.5.2");
        assert_eq!(parsed.version_code, "10502");
        assert_eq!(parsed.min_os_version.as_deref(), Some("API 12"));
        assert_eq!(parsed.icon_content_type.as_deref(), Some("image/png"));
        assert!(parsed.icon_bytes.is_some());
        assert_eq!(parsed.metadata["module_name"], "entry");
        assert_eq!(parsed.metadata["module_type"], "entry");
        assert_eq!(
            parsed.metadata["device_types"],
            json!(["phone", "tablet", "2in1"])
        );
        assert_eq!(parsed.metadata["min_compatible_version_code"], 10000);
    }

    #[test]
    fn falls_back_to_bundle_name_when_label_is_unresolved_resource_ref() {
        let tmp = build_synthetic_hap("$string:missing_label");
        let parsed = HapParser.parse_file(tmp.path(), "acme.hap").unwrap();
        assert_eq!(parsed.app_name.as_deref(), Some("com.acme.stribe.harmony"));
    }

    #[test]
    fn parses_nested_hap_inside_harmony_app_pack() {
        let inner_hap = build_synthetic_hap("Acme Pack App");
        let inner_bytes = std::fs::read(inner_hap.path()).unwrap();

        let app_tmp = NamedTempFile::new().unwrap();
        let mut zip = ZipWriter::new(app_tmp.reopen().unwrap());
        let opts = SimpleFileOptions::default();

        zip.start_file("entry-default-signed.hap", opts).unwrap();
        zip.write_all(&inner_bytes).unwrap();
        zip.start_file("pack.info", opts).unwrap();
        zip.write_all(
            br#"{
              "packages": [{ "name": "entry-default-signed", "moduleType": "entry" }],
              "summary": { "app": { "bundleName": "com.acme.stribe.harmony" } }
            }"#,
        )
        .unwrap();
        zip.finish().unwrap();

        let parsed = HapParser
            .parse_file(app_tmp.path(), "acme-release.app")
            .unwrap();
        assert_eq!(parsed.platform, Platform::Harmony);
        assert_eq!(parsed.bundle_id, "com.acme.stribe.harmony");
        assert_eq!(parsed.app_name.as_deref(), Some("Acme Pack App"));
        assert_eq!(parsed.version_code, "10502");
        assert!(parsed.icon_bytes.is_some());
    }
}
