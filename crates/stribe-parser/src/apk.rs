//! `apk`: Pure-Rust Android `.apk` parser with binary AXML `AndroidManifest.xml` decoding.
//!
//! Single responsibility: extract Android package metadata, SDK versions, ABIs, and best
//! launcher icon directly from an on-disk `.apk` ZIP archive without full-file RAM buffering.

use serde_json::json;
use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use stribe_core::{DomainError, DomainResult, PackageParser, ParsedPackage, Platform};
use zip::ZipArchive;

const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;
const MAX_ICON_BYTES: u64 = 8 * 1024 * 1024;

// Android ResChunk_header types
const RES_STRING_POOL_TYPE: u16 = 0x0001;
const RES_XML_TYPE: u16 = 0x0003;
const RES_XML_START_ELEMENT_TYPE: u16 = 0x0102;
const RES_XML_END_ELEMENT_TYPE: u16 = 0x0103;
const RES_XML_RESOURCE_MAP_TYPE: u16 = 0x0180;

// StringPool flags
const UTF8_FLAG: u32 = 1 << 8;

// Android Res_value data types
const TYPE_NULL: u8 = 0x00;
const TYPE_REFERENCE: u8 = 0x01;
const TYPE_ATTRIBUTE: u8 = 0x02;
const TYPE_STRING: u8 = 0x03;
const TYPE_FLOAT: u8 = 0x04;
const TYPE_DIMENSION: u8 = 0x05;
const TYPE_FRACTION: u8 = 0x06;
const TYPE_DYNAMIC_REFERENCE: u8 = 0x07;
const TYPE_INT_DEC: u8 = 0x10;
const TYPE_INT_HEX: u8 = 0x11;
const TYPE_INT_BOOLEAN: u8 = 0x12;

// Standard android.R.attr resource IDs
const ATTR_LABEL: u32 = 0x0101_0001;
const ATTR_MIN_SDK_VERSION: u32 = 0x0101_020c;
const ATTR_VERSION_CODE: u32 = 0x0101_021b;
const ATTR_VERSION_NAME: u32 = 0x0101_021c;
const ATTR_TARGET_SDK_VERSION: u32 = 0x0101_0270;
const ATTR_VERSION_CODE_MAJOR: u32 = 0x0101_0576;

/// Pure-Rust Android `.apk` package parser implementing [`PackageParser`].
#[derive(Debug, Default, Clone, Copy)]
pub struct ApkParser;

impl PackageParser for ApkParser {
    fn supports_extension(&self, ext: &str) -> bool {
        ext.trim_start_matches('.').eq_ignore_ascii_case("apk")
    }

    fn parse_file(&self, path: &Path, _original_file_name: &str) -> DomainResult<ParsedPackage> {
        let file = File::open(path).map_err(|e| {
            DomainError::package_parse(
                format!("Failed to open APK file: {e}"),
                "Ensure the uploaded APK file exists and is readable.",
            )
        })?;
        let mut archive = ZipArchive::new(file).map_err(|e| {
            DomainError::package_parse(
                format!("Invalid APK ZIP archive: {e}"),
                "Verify the uploaded file is a valid Android .apk package.",
            )
        })?;

        let manifest_bytes =
            read_zip_entry_capped(&mut archive, "AndroidManifest.xml", MAX_MANIFEST_BYTES)?;
        let manifest = parse_axml_manifest(&manifest_bytes)?;

        let package_name = manifest.package.filter(|s| !s.is_empty()).ok_or_else(|| {
            DomainError::package_parse(
                "AndroidManifest.xml is missing required 'package' attribute.",
                "Ensure the APK contains a valid compiled AndroidManifest.xml.",
            )
        })?;

        let version_code = match (manifest.version_code_major, manifest.version_code) {
            (Some(major), Some(minor)) if major != 0 => {
                let combined = ((i64::from(major)) << 32) | i64::from(minor as u32);
                combined.to_string()
            }
            (_, Some(code)) => code.to_string(),
            _ => "0".to_string(),
        };
        let version_name = manifest
            .version_name
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| version_code.clone());

        let min_os_version = manifest.min_sdk_version.map(|v| format!("API {v}"));
        let abis = extract_abis(&archive);
        let (icon_bytes, icon_content_type) = extract_best_icon(&mut archive);

        let mut meta = serde_json::Map::new();
        if let Some(min_sdk) = manifest.min_sdk_version {
            meta.insert("min_sdk_version".to_string(), json!(min_sdk));
        }
        if let Some(target_sdk) = manifest.target_sdk_version {
            meta.insert("target_sdk_version".to_string(), json!(target_sdk));
        }
        meta.insert("abis".to_string(), json!(abis));
        if let Some(res_id) = manifest.label_res_id {
            meta.insert("label_res_id".to_string(), json!(format!("0x{res_id:08x}")));
        }

        Ok(ParsedPackage {
            platform: Platform::Android,
            app_name: manifest.label,
            bundle_id: package_name,
            version_name,
            version_code,
            min_os_version,
            icon_bytes,
            icon_content_type,
            metadata: serde_json::Value::Object(meta),
        })
    }
}

#[derive(Debug, Default)]
struct ParsedAndroidManifest {
    package: Option<String>,
    version_code: Option<i32>,
    version_code_major: Option<i32>,
    version_name: Option<String>,
    min_sdk_version: Option<i32>,
    target_sdk_version: Option<i32>,
    label: Option<String>,
    label_res_id: Option<u32>,
}

#[derive(Debug, Clone)]
enum AxmlAttrValue {
    Null,
    String(String),
    Int(i32),
    Hex(u32),
    Bool(bool),
    Float(f32),
    Dimension(String),
    Fraction(String),
    Reference(u32),
}

impl AxmlAttrValue {
    fn as_string(&self) -> Option<String> {
        match self {
            Self::String(s) => Some(s.clone()),
            Self::Int(n) => Some(n.to_string()),
            Self::Hex(n) => Some(format!("0x{n:x}")),
            Self::Bool(b) => Some(b.to_string()),
            Self::Float(f) => Some(f.to_string()),
            Self::Dimension(d) | Self::Fraction(d) => Some(d.clone()),
            Self::Reference(_) | Self::Null => None,
        }
    }

    fn as_i32(&self) -> Option<i32> {
        match self {
            Self::Int(n) => Some(*n),
            Self::Hex(n) => Some(*n as i32),
            Self::String(s) => s.trim().parse::<i32>().ok(),
            _ => None,
        }
    }
}

fn parse_axml_manifest(data: &[u8]) -> DomainResult<ParsedAndroidManifest> {
    if data.len() < 8 {
        return Err(DomainError::package_parse(
            "AndroidManifest.xml is too small to be valid binary AXML.",
            "Ensure the APK contains a compiled AndroidManifest.xml.",
        ));
    }

    let root_type = read_u16(data, 0)?;
    let root_header_size = read_u16(data, 2)? as usize;
    let root_chunk_size = read_u32(data, 4)? as usize;

    if root_type != RES_XML_TYPE || root_header_size < 8 || root_header_size > data.len() {
        return Err(DomainError::package_parse(
            format!("AndroidManifest.xml has invalid AXML header (type 0x{root_type:04x})."),
            "Ensure the APK contains a standard compiled Android binary XML manifest.",
        ));
    }

    let limit = root_chunk_size.min(data.len());
    let mut offset = root_header_size;
    let mut string_pool: Vec<String> = Vec::new();
    let mut resource_map: Vec<u32> = Vec::new();
    let mut manifest = ParsedAndroidManifest::default();
    let mut element_depth: usize = 0;

    while offset + 8 <= limit {
        let chunk_type = read_u16(data, offset)?;
        let header_size = read_u16(data, offset + 2)? as usize;
        let chunk_size = read_u32(data, offset + 4)? as usize;

        if chunk_size < 8 || offset + chunk_size > limit {
            break;
        }
        let chunk = &data[offset..offset + chunk_size];

        match chunk_type {
            RES_STRING_POOL_TYPE => {
                string_pool = parse_string_pool(chunk, header_size)?;
            }
            RES_XML_RESOURCE_MAP_TYPE => {
                resource_map = parse_resource_map(chunk, header_size);
            }
            RES_XML_START_ELEMENT_TYPE => {
                element_depth += 1;
                parse_start_element(
                    chunk,
                    header_size,
                    element_depth,
                    &string_pool,
                    &resource_map,
                    &mut manifest,
                )?;
            }
            RES_XML_END_ELEMENT_TYPE => {
                element_depth = element_depth.saturating_sub(1);
            }
            _ => {}
        }

        offset += chunk_size;
    }

    Ok(manifest)
}

fn parse_string_pool(chunk: &[u8], header_size: usize) -> DomainResult<Vec<String>> {
    if chunk.len() < 28 || header_size < 28 || header_size > chunk.len() {
        return Err(DomainError::package_parse(
            "Malformed AXML string pool header.",
            "AndroidManifest.xml string pool is truncated.",
        ));
    }

    let string_count = read_u32(chunk, 8)? as usize;
    let flags = read_u32(chunk, 16)?;
    let strings_start = read_u32(chunk, 20)? as usize;
    let is_utf8 = (flags & UTF8_FLAG) != 0;

    let offsets_end = header_size.saturating_add(string_count.saturating_mul(4));
    if offsets_end > chunk.len() || strings_start > chunk.len() {
        return Err(DomainError::package_parse(
            "Malformed AXML string pool offsets.",
            "AndroidManifest.xml string table is out of bounds.",
        ));
    }

    let mut strings = Vec::with_capacity(string_count);
    for i in 0..string_count {
        let rel_offset = read_u32(chunk, header_size + i * 4)? as usize;
        let abs_offset = match strings_start.checked_add(rel_offset) {
            Some(pos) if pos < chunk.len() => pos,
            _ => {
                strings.push(String::new());
                continue;
            }
        };

        let decoded = if is_utf8 {
            decode_axml_utf8(chunk, abs_offset)
        } else {
            decode_axml_utf16(chunk, abs_offset)
        };
        strings.push(decoded);
    }

    Ok(strings)
}

fn decode_axml_utf8(chunk: &[u8], mut pos: usize) -> String {
    // 1. UTF-16 character length (1 or 2 bytes)
    if pos >= chunk.len() {
        return String::new();
    }
    let first = chunk[pos];
    pos += 1;
    if (first & 0x80) != 0 {
        if pos >= chunk.len() {
            return String::new();
        }
        pos += 1;
    }

    // 2. UTF-8 byte length (1 or 2 bytes)
    if pos >= chunk.len() {
        return String::new();
    }
    let b0 = chunk[pos];
    pos += 1;
    let byte_len = if (b0 & 0x80) != 0 {
        if pos >= chunk.len() {
            return String::new();
        }
        let b1 = chunk[pos];
        pos += 1;
        (((b0 & 0x7F) as usize) << 8) | (b1 as usize)
    } else {
        b0 as usize
    };

    let end = pos.saturating_add(byte_len).min(chunk.len());
    String::from_utf8_lossy(&chunk[pos..end]).into_owned()
}

fn decode_axml_utf16(chunk: &[u8], mut pos: usize) -> String {
    if pos + 2 > chunk.len() {
        return String::new();
    }
    let u0 = u16::from_le_bytes([chunk[pos], chunk[pos + 1]]);
    pos += 2;

    let char_len = if (u0 & 0x8000) != 0 {
        if pos + 2 > chunk.len() {
            return String::new();
        }
        let u1 = u16::from_le_bytes([chunk[pos], chunk[pos + 1]]);
        pos += 2;
        (((u0 & 0x7FFF) as usize) << 16) | (u1 as usize)
    } else {
        u0 as usize
    };

    let max_units = (chunk.len() - pos) / 2;
    let count = char_len.min(max_units);
    let mut units = Vec::with_capacity(count);
    for i in 0..count {
        let off = pos + i * 2;
        units.push(u16::from_le_bytes([chunk[off], chunk[off + 1]]));
    }
    String::from_utf16_lossy(&units)
}

fn parse_resource_map(chunk: &[u8], header_size: usize) -> Vec<u32> {
    if header_size > chunk.len() {
        return Vec::new();
    }
    let body = &chunk[header_size..];
    body.chunks_exact(4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

fn parse_start_element(
    chunk: &[u8],
    header_size: usize,
    element_depth: usize,
    string_pool: &[String],
    resource_map: &[u32],
    manifest: &mut ParsedAndroidManifest,
) -> DomainResult<()> {
    if header_size + 20 > chunk.len() {
        return Ok(());
    }

    let body = &chunk[header_size..];
    let elem_name_idx = read_i32(body, 4)?;
    let attr_start = read_u16(body, 8)? as usize;
    let attr_size = read_u16(body, 10)? as usize;
    let attr_count = read_u16(body, 12)? as usize;

    let elem_name = get_pool_str(string_pool, elem_name_idx).unwrap_or("");
    let is_manifest = elem_name == "manifest" && element_depth == 1;
    let is_uses_sdk = elem_name == "uses-sdk" && element_depth == 2;
    let is_application = elem_name == "application" && element_depth == 2;

    if !is_manifest && !is_uses_sdk && !is_application {
        return Ok(());
    }
    if attr_size < 20 {
        return Ok(());
    }

    for i in 0..attr_count {
        let off = match attr_start.checked_add(i.saturating_mul(attr_size)) {
            Some(o) if o + 20 <= body.len() => o,
            _ => break,
        };

        let attr_name_idx = read_i32(body, off + 4)?;
        let raw_value_idx = read_i32(body, off + 8)?;
        let data_type = body[off + 15];
        let data = read_u32(body, off + 16)?;

        let attr_name = get_pool_str(string_pool, attr_name_idx).unwrap_or("");
        let attr_res_id = usize::try_from(attr_name_idx)
            .ok()
            .and_then(|idx| resource_map.get(idx).copied());
        let value = decode_attr_value(data_type, data, raw_value_idx, string_pool);

        if is_manifest {
            if attr_name == "package" {
                manifest.package = value.as_string();
            } else if attr_res_id == Some(ATTR_VERSION_CODE) || attr_name == "versionCode" {
                manifest.version_code = value.as_i32();
            } else if attr_res_id == Some(ATTR_VERSION_CODE_MAJOR)
                || attr_name == "versionCodeMajor"
            {
                manifest.version_code_major = value.as_i32();
            } else if attr_res_id == Some(ATTR_VERSION_NAME) || attr_name == "versionName" {
                manifest.version_name = value.as_string();
            }
        } else if is_uses_sdk {
            if attr_res_id == Some(ATTR_MIN_SDK_VERSION) || attr_name == "minSdkVersion" {
                manifest.min_sdk_version = value.as_i32();
            } else if attr_res_id == Some(ATTR_TARGET_SDK_VERSION)
                || attr_name == "targetSdkVersion"
            {
                manifest.target_sdk_version = value.as_i32();
            }
        } else if is_application && (attr_res_id == Some(ATTR_LABEL) || attr_name == "label") {
            match value {
                AxmlAttrValue::Reference(res_id) => {
                    manifest.label_res_id = Some(res_id);
                }
                other => {
                    if let Some(s) = other.as_string().filter(|s| !s.trim().is_empty()) {
                        manifest.label = Some(s);
                    }
                }
            }
        }
    }

    Ok(())
}

fn decode_attr_value(
    data_type: u8,
    data: u32,
    raw_value_idx: i32,
    string_pool: &[String],
) -> AxmlAttrValue {
    match data_type {
        TYPE_NULL => AxmlAttrValue::Null,
        TYPE_REFERENCE | TYPE_ATTRIBUTE | TYPE_DYNAMIC_REFERENCE => AxmlAttrValue::Reference(data),
        TYPE_STRING => {
            let resolved = get_pool_str(string_pool, data as i32)
                .or_else(|| get_pool_str(string_pool, raw_value_idx))
                .unwrap_or("")
                .to_string();
            AxmlAttrValue::String(resolved)
        }
        TYPE_FLOAT => AxmlAttrValue::Float(f32::from_bits(data)),
        TYPE_DIMENSION => {
            let val = decode_complex(data);
            let unit = match data & 0x0f {
                0 => "px",
                1 => "dp",
                2 => "sp",
                3 => "pt",
                4 => "in",
                5 => "mm",
                _ => "",
            };
            AxmlAttrValue::Dimension(format!("{val}{unit}"))
        }
        TYPE_FRACTION => {
            let val = decode_complex(data) * 100.0;
            let unit = match data & 0x0f {
                0 => "%",
                1 => "%p",
                _ => "%",
            };
            AxmlAttrValue::Fraction(format!("{val}{unit}"))
        }
        TYPE_INT_DEC => AxmlAttrValue::Int(data as i32),
        TYPE_INT_HEX => AxmlAttrValue::Hex(data),
        TYPE_INT_BOOLEAN => AxmlAttrValue::Bool(data != 0),
        _ => {
            if let Some(raw) = get_pool_str(string_pool, raw_value_idx) {
                AxmlAttrValue::String(raw.to_string())
            } else {
                AxmlAttrValue::Hex(data)
            }
        }
    }
}

fn decode_complex(complex: u32) -> f32 {
    const RADIX_MULTS: [f32; 4] = [
        1.0 / 256.0,
        1.0 / (256.0 * 128.0),
        1.0 / (256.0 * 32768.0),
        1.0 / (256.0 * 8388608.0),
    ];
    let mantissa = ((complex & 0xFFFF_FF00) as i32) as f32;
    let radix = ((complex >> 4) & 0x03) as usize;
    mantissa * RADIX_MULTS[radix]
}

fn get_pool_str(pool: &[String], idx: i32) -> Option<&str> {
    usize::try_from(idx)
        .ok()
        .and_then(|i| pool.get(i).map(String::as_str))
}

fn read_u16(data: &[u8], offset: usize) -> DomainResult<u16> {
    let bytes: [u8; 2] = data
        .get(offset..offset + 2)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| {
            DomainError::package_parse("Truncated AXML u16.", "Invalid AndroidManifest.xml.")
        })?;
    Ok(u16::from_le_bytes(bytes))
}

fn read_u32(data: &[u8], offset: usize) -> DomainResult<u32> {
    let bytes: [u8; 4] = data
        .get(offset..offset + 4)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| {
            DomainError::package_parse("Truncated AXML u32.", "Invalid AndroidManifest.xml.")
        })?;
    Ok(u32::from_le_bytes(bytes))
}

fn read_i32(data: &[u8], offset: usize) -> DomainResult<i32> {
    Ok(read_u32(data, offset)? as i32)
}

fn extract_abis(archive: &ZipArchive<File>) -> Vec<String> {
    let mut abis = BTreeSet::new();
    for name in archive.file_names() {
        if let Some(rest) = name.strip_prefix("lib/") {
            if let Some((abi, file_part)) = rest.split_once('/') {
                if !abi.is_empty() && !file_part.is_empty() {
                    abis.insert(abi.to_string());
                }
            }
        }
    }
    abis.into_iter().collect()
}

fn extract_best_icon(archive: &mut ZipArchive<File>) -> (Option<Vec<u8>>, Option<String>) {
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
        if !lower.starts_with("res/") || lower.ends_with(".9.png") {
            continue;
        }
        let content_type = if lower.ends_with(".png") {
            "image/png"
        } else if lower.ends_with(".webp") {
            "image/webp"
        } else {
            continue;
        };

        let Some(score) = score_apk_icon(&lower, content_type) else {
            continue;
        };

        let replace = match &best {
            None => true,
            Some((best_score, best_size, _, _)) => (score, size) > (*best_score, *best_size),
        };
        if replace {
            best = Some((score, size, name, content_type));
        }
    }

    let Some((_, _, best_name, content_type)) = best else {
        return (None, None);
    };
    match read_zip_entry_capped(archive, &best_name, MAX_ICON_BYTES) {
        Ok(bytes) if !bytes.is_empty() => (Some(bytes), Some(content_type.to_string())),
        _ => (None, None),
    }
}

fn score_apk_icon(lower_path: &str, content_type: &str) -> Option<i32> {
    let parts: Vec<&str> = lower_path.split('/').collect();
    if parts.len() < 3 {
        return None;
    }
    let dir = parts[1];
    let file = parts.last().copied().unwrap_or("");
    let stem = file
        .strip_suffix(".png")
        .or_else(|| file.strip_suffix(".webp"))
        .unwrap_or(file);

    let name_score = if stem == "ic_launcher" {
        1000
    } else if stem == "ic_launcher_round" {
        920
    } else if stem == "app_icon" || stem == "ic_app_icon" {
        860
    } else if stem.contains("ic_launcher")
        && !stem.contains("background")
        && !stem.contains("monochrome")
    {
        720
    } else if stem.contains("launcher") || stem.contains("app_icon") {
        500
    } else {
        return None;
    };

    let dir_score = if dir.starts_with("mipmap-xxxhdpi") {
        600
    } else if dir.starts_with("mipmap-xxhdpi") {
        520
    } else if dir.starts_with("mipmap-xhdpi") {
        440
    } else if dir.starts_with("mipmap-hdpi") {
        360
    } else if dir.starts_with("mipmap-mdpi") {
        260
    } else if dir.starts_with("mipmap") {
        200
    } else if dir.starts_with("drawable-xxxhdpi") {
        380
    } else if dir.starts_with("drawable-xxhdpi") {
        320
    } else if dir.starts_with("drawable-xhdpi") {
        260
    } else if dir.starts_with("drawable-hdpi") {
        200
    } else if dir.starts_with("drawable-mdpi") {
        140
    } else if dir.starts_with("drawable") {
        100
    } else {
        return None;
    };

    let format_score = if content_type == "image/png" { 40 } else { 20 };
    Some(name_score + dir_score + format_score)
}

fn read_zip_entry_capped(
    archive: &mut ZipArchive<File>,
    entry_name: &str,
    max_bytes: u64,
) -> DomainResult<Vec<u8>> {
    let entry = archive.by_name(entry_name).map_err(|e| {
        DomainError::package_parse(
            format!("Required entry '{entry_name}' not found in APK: {e}"),
            "Ensure the uploaded file is a valid Android .apk package.",
        )
    })?;
    let mut buf = Vec::new();
    entry
        .take(max_bytes + 1)
        .read_to_end(&mut buf)
        .map_err(|e| {
            DomainError::package_parse(
                format!("Failed to read '{entry_name}' from APK: {e}"),
                "The APK archive appears corrupted.",
            )
        })?;
    if buf.len() as u64 > max_bytes {
        return Err(DomainError::package_parse(
            format!("Entry '{entry_name}' exceeds safety limit."),
            "APK metadata entry is unexpectedly large.",
        ));
    }
    Ok(buf)
}

#[cfg(test)]
pub(crate) mod test_helpers {
    use super::*;

    /// Build a real binary AXML `AndroidManifest.xml` supporting both UTF-8 and UTF-16LE string pools.
    pub fn build_binary_axml(
        utf8_pool: bool,
        package: &str,
        version_code: i32,
        version_name: &str,
        min_sdk: i32,
        target_sdk: i32,
        label: Option<&str>,
    ) -> Vec<u8> {
        let mut strings: Vec<String> = vec![
            "versionCode".into(),      // 0 -> ATTR_VERSION_CODE
            "versionName".into(),      // 1 -> ATTR_VERSION_NAME
            "minSdkVersion".into(),    // 2 -> ATTR_MIN_SDK_VERSION
            "targetSdkVersion".into(), // 3 -> ATTR_TARGET_SDK_VERSION
            "label".into(),            // 4 -> ATTR_LABEL
            "package".into(),          // 5
            "manifest".into(),         // 6
            "uses-sdk".into(),         // 7
            "application".into(),      // 8
            "activity".into(),         // 9
            "ActivityTitle".into(),    // 10
            package.into(),            // 11
            version_name.into(),       // 12
        ];
        let label_idx = if let Some(lbl) = label {
            strings.push(lbl.into());
            Some((strings.len() - 1) as u32)
        } else {
            None
        };

        let sp_chunk = encode_string_pool(&strings, utf8_pool);
        let res_map_chunk = encode_resource_map(&[
            ATTR_VERSION_CODE,
            ATTR_VERSION_NAME,
            ATTR_MIN_SDK_VERSION,
            ATTR_TARGET_SDK_VERSION,
            ATTR_LABEL,
        ]);

        let manifest_start = encode_start_element(
            6,
            &[
                (5, 11, TYPE_STRING, 11),
                (0, -1, TYPE_INT_DEC, version_code as u32),
                (1, 12, TYPE_STRING, 12),
            ],
        );
        let uses_sdk_start = encode_start_element(
            7,
            &[
                (2, -1, TYPE_INT_DEC, min_sdk as u32),
                (3, -1, TYPE_INT_DEC, target_sdk as u32),
            ],
        );
        let uses_sdk_end = encode_end_element(7);

        let app_attrs = match label_idx {
            Some(idx) => vec![(4, idx as i32, TYPE_STRING, idx)],
            None => vec![(4, -1, TYPE_REFERENCE, 0x7f0e_0001)],
        };
        let app_start = encode_start_element(8, &app_attrs);
        // Nested activity with its own label — must NOT overwrite application label.
        let act_start = encode_start_element(9, &[(4, 10, TYPE_STRING, 10)]);
        let act_end = encode_end_element(9);
        let app_end = encode_end_element(8);
        let manifest_end = encode_end_element(6);

        let mut body = Vec::new();
        body.extend_from_slice(&sp_chunk);
        body.extend_from_slice(&res_map_chunk);
        body.extend_from_slice(&manifest_start);
        body.extend_from_slice(&uses_sdk_start);
        body.extend_from_slice(&uses_sdk_end);
        body.extend_from_slice(&app_start);
        body.extend_from_slice(&act_start);
        body.extend_from_slice(&act_end);
        body.extend_from_slice(&app_end);
        body.extend_from_slice(&manifest_end);

        let total_size = (8 + body.len()) as u32;
        let mut doc = Vec::with_capacity(total_size as usize);
        doc.extend_from_slice(&RES_XML_TYPE.to_le_bytes());
        doc.extend_from_slice(&8u16.to_le_bytes());
        doc.extend_from_slice(&total_size.to_le_bytes());
        doc.extend_from_slice(&body);
        doc
    }

    fn encode_string_pool(strings: &[String], utf8: bool) -> Vec<u8> {
        let mut offsets = Vec::with_capacity(strings.len());
        let mut data = Vec::new();

        for s in strings {
            offsets.push(data.len() as u32);
            if utf8 {
                let utf16_len = s.encode_utf16().count();
                let bytes = s.as_bytes();
                push_utf8_len(&mut data, utf16_len);
                push_utf8_len(&mut data, bytes.len());
                data.extend_from_slice(bytes);
                data.push(0);
            } else {
                let units: Vec<u16> = s.encode_utf16().collect();
                data.extend_from_slice(&(units.len() as u16).to_le_bytes());
                for u in units {
                    data.extend_from_slice(&u.to_le_bytes());
                }
                data.extend_from_slice(&0u16.to_le_bytes());
            }
        }
        while data.len() % 4 != 0 {
            data.push(0);
        }

        let header_size: u16 = 28;
        let strings_start: u32 = u32::from(header_size) + (strings.len() as u32) * 4;
        let chunk_size: u32 = strings_start + data.len() as u32;
        let flags: u32 = if utf8 { UTF8_FLAG } else { 0 };

        let mut chunk = Vec::with_capacity(chunk_size as usize);
        chunk.extend_from_slice(&RES_STRING_POOL_TYPE.to_le_bytes());
        chunk.extend_from_slice(&header_size.to_le_bytes());
        chunk.extend_from_slice(&chunk_size.to_le_bytes());
        chunk.extend_from_slice(&(strings.len() as u32).to_le_bytes());
        chunk.extend_from_slice(&0u32.to_le_bytes()); // style_count
        chunk.extend_from_slice(&flags.to_le_bytes());
        chunk.extend_from_slice(&strings_start.to_le_bytes());
        chunk.extend_from_slice(&0u32.to_le_bytes()); // styles_start
        for off in offsets {
            chunk.extend_from_slice(&off.to_le_bytes());
        }
        chunk.extend_from_slice(&data);
        chunk
    }

    fn push_utf8_len(out: &mut Vec<u8>, len: usize) {
        if len < 0x80 {
            out.push(len as u8);
        } else {
            out.push(((len >> 8) as u8) | 0x80);
            out.push((len & 0xFF) as u8);
        }
    }

    fn encode_resource_map(ids: &[u32]) -> Vec<u8> {
        let chunk_size = (8 + ids.len() * 4) as u32;
        let mut chunk = Vec::with_capacity(chunk_size as usize);
        chunk.extend_from_slice(&RES_XML_RESOURCE_MAP_TYPE.to_le_bytes());
        chunk.extend_from_slice(&8u16.to_le_bytes());
        chunk.extend_from_slice(&chunk_size.to_le_bytes());
        for id in ids {
            chunk.extend_from_slice(&id.to_le_bytes());
        }
        chunk
    }

    fn encode_start_element(name_idx: i32, attrs: &[(i32, i32, u8, u32)]) -> Vec<u8> {
        let header_size: u16 = 16;
        let chunk_size = (16 + 20 + attrs.len() * 20) as u32;
        let mut chunk = Vec::with_capacity(chunk_size as usize);
        chunk.extend_from_slice(&RES_XML_START_ELEMENT_TYPE.to_le_bytes());
        chunk.extend_from_slice(&header_size.to_le_bytes());
        chunk.extend_from_slice(&chunk_size.to_le_bytes());
        chunk.extend_from_slice(&1u32.to_le_bytes()); // line
        chunk.extend_from_slice(&(-1i32).to_le_bytes()); // comment

        // ResXMLTree_attrExt
        chunk.extend_from_slice(&(-1i32).to_le_bytes()); // ns
        chunk.extend_from_slice(&name_idx.to_le_bytes());
        chunk.extend_from_slice(&20u16.to_le_bytes()); // attr_start
        chunk.extend_from_slice(&20u16.to_le_bytes()); // attr_size
        chunk.extend_from_slice(&(attrs.len() as u16).to_le_bytes());
        chunk.extend_from_slice(&0u16.to_le_bytes()); // id
        chunk.extend_from_slice(&0u16.to_le_bytes()); // class
        chunk.extend_from_slice(&0u16.to_le_bytes()); // style

        for &(attr_name, raw_val, data_type, data) in attrs {
            chunk.extend_from_slice(&(-1i32).to_le_bytes()); // ns
            chunk.extend_from_slice(&attr_name.to_le_bytes());
            chunk.extend_from_slice(&raw_val.to_le_bytes());
            chunk.extend_from_slice(&8u16.to_le_bytes()); // Res_value.size
            chunk.push(0); // res0
            chunk.push(data_type);
            chunk.extend_from_slice(&data.to_le_bytes());
        }
        chunk
    }

    fn encode_end_element(name_idx: i32) -> Vec<u8> {
        let mut chunk = Vec::with_capacity(24);
        chunk.extend_from_slice(&RES_XML_END_ELEMENT_TYPE.to_le_bytes());
        chunk.extend_from_slice(&16u16.to_le_bytes());
        chunk.extend_from_slice(&24u32.to_le_bytes());
        chunk.extend_from_slice(&1u32.to_le_bytes());
        chunk.extend_from_slice(&(-1i32).to_le_bytes());
        chunk.extend_from_slice(&(-1i32).to_le_bytes());
        chunk.extend_from_slice(&name_idx.to_le_bytes());
        chunk
    }
}

#[cfg(test)]
mod tests {
    use super::test_helpers::*;
    use super::*;
    use crate::icon::test_helpers::build_standard_png;
    use std::io::Write;
    use tempfile::NamedTempFile;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    fn write_synthetic_apk(utf8_pool: bool, label: Option<&str>) -> NamedTempFile {
        let tmp = NamedTempFile::new().unwrap();
        let mut zip = ZipWriter::new(tmp.reopen().unwrap());
        let opts = SimpleFileOptions::default();

        let axml = build_binary_axml(
            utf8_pool,
            "com.acme.stribe.android",
            20401,
            "2.4.1",
            24,
            35,
            label,
        );
        zip.start_file("AndroidManifest.xml", opts).unwrap();
        zip.write_all(&axml).unwrap();

        let low_icon = build_standard_png(&[1, 2, 3, 255], 1, 1);
        let high_icon = build_standard_png(
            &[9, 8, 7, 255, 4, 5, 6, 255, 1, 1, 1, 255, 2, 2, 2, 255],
            2,
            2,
        );

        zip.start_file("res/mipmap-hdpi-v4/ic_launcher.png", opts)
            .unwrap();
        zip.write_all(&low_icon).unwrap();

        zip.start_file("res/mipmap-xxxhdpi-v4/ic_launcher.png", opts)
            .unwrap();
        zip.write_all(&high_icon).unwrap();

        zip.start_file("lib/arm64-v8a/libcore.so", opts).unwrap();
        zip.write_all(b"elf64").unwrap();
        zip.start_file("lib/armeabi-v7a/libcore.so", opts).unwrap();
        zip.write_all(b"elf32").unwrap();

        zip.finish().unwrap();
        tmp
    }

    #[test]
    fn parses_apk_with_utf8_and_utf16_axml_icons_and_abis() {
        for utf8 in [true, false] {
            let tmp = write_synthetic_apk(utf8, Some("Acme Mobile 中文"));
            let parsed = ApkParser
                .parse_file(tmp.path(), "acme-release.apk")
                .unwrap();

            assert_eq!(parsed.platform, Platform::Android);
            assert_eq!(parsed.bundle_id, "com.acme.stribe.android");
            assert_eq!(parsed.version_name, "2.4.1");
            assert_eq!(parsed.version_code, "20401");
            assert_eq!(parsed.min_os_version.as_deref(), Some("API 24"));
            assert_eq!(parsed.app_name.as_deref(), Some("Acme Mobile 中文"));
            assert_eq!(parsed.icon_content_type.as_deref(), Some("image/png"));
            assert!(parsed.icon_bytes.as_ref().unwrap().len() > 60);
            assert_eq!(parsed.metadata["min_sdk_version"], 24);
            assert_eq!(parsed.metadata["target_sdk_version"], 35);
            assert_eq!(parsed.metadata["abis"], json!(["arm64-v8a", "armeabi-v7a"]));
        }
    }

    #[test]
    fn handles_resource_reference_label_cleanly() {
        let tmp = write_synthetic_apk(true, None);
        let parsed = ApkParser.parse_file(tmp.path(), "ref.apk").unwrap();
        assert_eq!(parsed.app_name, None);
        assert_eq!(parsed.metadata["label_res_id"], "0x7f0e0001");
    }

    #[test]
    fn extracts_webp_launcher_icon_and_decodes_dimension_attributes() {
        let tmp = NamedTempFile::new().unwrap();
        let mut zip = ZipWriter::new(tmp.reopen().unwrap());
        let opts = SimpleFileOptions::default();

        let axml = build_binary_axml(true, "com.acme.webp", 7, "1.0.7", 23, 34, Some("WebP App"));
        zip.start_file("AndroidManifest.xml", opts).unwrap();
        zip.write_all(&axml).unwrap();
        zip.start_file("res/drawable-xxhdpi/ic_launcher.webp", opts)
            .unwrap();
        zip.write_all(b"RIFF\x10\x00\x00\x00WEBPVP8 ").unwrap();
        zip.finish().unwrap();

        let parsed = ApkParser.parse_file(tmp.path(), "webp.apk").unwrap();
        assert_eq!(parsed.icon_content_type.as_deref(), Some("image/webp"));
        assert!(parsed.icon_bytes.unwrap().starts_with(b"RIFF"));

        // Verify dimension & boolean decoding helper directly.
        let dim = decode_attr_value(TYPE_DIMENSION, (16u32 << 8) | 1, -1, &[]);
        assert_eq!(dim.as_string().as_deref(), Some("16dp"));
        let flag = decode_attr_value(TYPE_INT_BOOLEAN, 1, -1, &[]);
        assert_eq!(flag.as_string().as_deref(), Some("true"));
    }
}
