//! `stribe-parser`: Pure-Rust mobile package parser implementing [`stribe_core::PackageParser`].
//!
//! Architectural design (OCP / SRP):
//! - Each mobile format lives in its own focused module (`apk`, `ipa`, `hap`, `icon`).
//! - [`CompositeParser`] dispatches by file extension with ZIP archive inspection fallback so
//!   new platform formats can be plugged in without modifying core domain services.

pub mod apk;
pub mod hap;
pub mod icon;
pub mod ipa;

pub use apk::ApkParser;
pub use hap::HapParser;
pub use icon::normalize_apple_png;
pub use ipa::IpaParser;

use std::fs::File;
use std::io::Read;
use std::path::Path;
use stribe_core::{DomainError, DomainResult, PackageParser, ParsedPackage};
use zip::ZipArchive;

/// Composite OCP dispatcher routing `.apk`, `.ipa`, `.hap`, `.app` (and magic-detected ZIPs) to platform parsers.
pub struct CompositeParser {
    parsers: Vec<Box<dyn PackageParser>>,
}

impl Default for CompositeParser {
    fn default() -> Self {
        Self::new()
    }
}

impl CompositeParser {
    /// Construct the default tri-platform parser (Android `.apk`, iOS `.ipa`, HarmonyOS `.hap`/`.app`).
    pub fn new() -> Self {
        Self {
            parsers: vec![
                Box::new(ApkParser),
                Box::new(IpaParser),
                Box::new(HapParser),
            ],
        }
    }

    /// Construct a composite parser with a custom list of platform parsers (OCP extension point).
    pub fn with_parsers(parsers: Vec<Box<dyn PackageParser>>) -> Self {
        Self { parsers }
    }

    fn detect_extension_by_archive_inspection(&self, path: &Path) -> Option<&'static str> {
        let mut file = File::open(path).ok()?;
        let mut magic = [0u8; 4];
        file.read_exact(&mut magic).ok()?;
        // ZIP local file header / empty archive / spanned archive magic bytes.
        if !matches!(&magic, b"PK\x03\x04" | b"PK\x05\x06" | b"PK\x07\x08") {
            return None;
        }

        let file = File::open(path).ok()?;
        let archive = ZipArchive::new(file).ok()?;

        let mut is_apk = false;
        let mut is_ipa = false;
        let mut is_hap = false;

        for name in archive.file_names() {
            if name == "AndroidManifest.xml" {
                is_apk = true;
                break;
            }
            if is_ipa_info_plist(name) {
                is_ipa = true;
                break;
            }
            if matches!(
                name,
                "module.json" | "module.json5" | "config.json" | "pack.info"
            ) || name.to_ascii_lowercase().ends_with(".hap")
            {
                is_hap = true;
            }
        }

        if is_apk {
            Some("apk")
        } else if is_ipa {
            Some("ipa")
        } else if is_hap {
            Some("hap")
        } else {
            None
        }
    }
}

impl PackageParser for CompositeParser {
    fn supports_extension(&self, ext: &str) -> bool {
        let clean = ext.trim_start_matches('.');
        self.parsers.iter().any(|p| p.supports_extension(clean))
    }

    fn parse_file(&self, path: &Path, original_file_name: &str) -> DomainResult<ParsedPackage> {
        let candidate_ext = extract_extension(original_file_name)
            .or_else(|| path.extension().and_then(|e| e.to_str()));

        if let Some(ext) = candidate_ext {
            if let Some(parser) = self.parsers.iter().find(|p| p.supports_extension(ext)) {
                return parser.parse_file(path, original_file_name);
            }
        }

        // Magic/archive inspection fallback for renamed or extensionless uploads.
        if let Some(detected_ext) = self.detect_extension_by_archive_inspection(path) {
            if let Some(parser) = self
                .parsers
                .iter()
                .find(|p| p.supports_extension(detected_ext))
            {
                return parser.parse_file(path, original_file_name);
            }
        }

        Err(DomainError::package_parse(
            format!("Unsupported package format for '{original_file_name}'."),
            "Upload a valid Android (.apk), iOS (.ipa), or HarmonyOS (.hap / .app) package.",
        ))
    }
}

fn extract_extension(file_name: &str) -> Option<&str> {
    Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| !e.is_empty())
}

fn is_ipa_info_plist(name: &str) -> bool {
    let mut parts = name.split('/');
    parts.next() == Some("Payload")
        && parts.next().is_some_and(|s| s.ends_with(".app"))
        && parts.next() == Some("Info.plist")
        && parts.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apk::test_helpers::build_binary_axml;
    use std::io::Write;
    use stribe_core::Platform;
    use tempfile::NamedTempFile;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    #[test]
    fn supports_all_expected_extensions() {
        let parser = CompositeParser::new();
        for ext in ["apk", ".apk", "APK", "ipa", ".IPA", "hap", "app", ".APP"] {
            assert!(parser.supports_extension(ext), "expected {ext} supported");
        }
        assert!(!parser.supports_extension("exe"));
        assert!(!parser.supports_extension("zip"));
    }

    #[test]
    fn falls_back_to_archive_magic_inspection_when_extension_missing() {
        let tmp = NamedTempFile::new().unwrap();
        let mut zip = ZipWriter::new(tmp.reopen().unwrap());
        let opts = SimpleFileOptions::default();

        let axml = build_binary_axml(true, "com.acme.magic", 10, "1.0.0", 26, 34, Some("Magic"));
        zip.start_file("AndroidManifest.xml", opts).unwrap();
        zip.write_all(&axml).unwrap();
        zip.finish().unwrap();

        let parser = CompositeParser::new();
        let parsed = parser
            .parse_file(tmp.path(), "uploaded_artifact_without_ext")
            .unwrap();
        assert_eq!(parsed.platform, Platform::Android);
        assert_eq!(parsed.bundle_id, "com.acme.magic");
        assert_eq!(parsed.app_name.as_deref(), Some("Magic"));
    }

    #[test]
    fn rejects_non_package_binary() {
        let mut tmp = NamedTempFile::new().unwrap();
        tmp.write_all(b"not a zip archive at all").unwrap();
        let parser = CompositeParser::new();
        let err = parser.parse_file(tmp.path(), "random.bin").unwrap_err();
        assert_eq!(err.code(), "PACKAGE_PARSE_FAILED");
    }
}
