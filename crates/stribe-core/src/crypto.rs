//! `crypto`: Pure cryptographic, identifier, slug, and short-code helpers.
//!
//! Single responsibility: password hashing (Argon2id), opaque token generation, SHA-256 digests,
//! and strict input normalization for slugs and short link codes.

use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher as _, PasswordVerifier, SaltString};
use rand_core::{OsRng, RngCore};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::{DomainError, DomainResult};
use crate::ports::PasswordHasher;

/// Production Argon2id password hasher.
#[derive(Debug, Default, Clone)]
pub struct Argon2PasswordHasher;

impl PasswordHasher for Argon2PasswordHasher {
    fn hash(&self, plaintext: &str) -> DomainResult<String> {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(plaintext.as_bytes(), &salt)
            .map(|h| h.to_string())
            .map_err(|e| DomainError::internal(format!("Failed to hash password: {e}")))
    }

    fn verify(&self, plaintext: &str, hash: &str) -> DomainResult<bool> {
        let parsed = PasswordHash::new(hash)
            .map_err(|e| DomainError::internal(format!("Invalid stored password hash: {e}")))?;
        Ok(Argon2::default()
            .verify_password(plaintext.as_bytes(), &parsed)
            .is_ok())
    }
}

/// Generate a time-ordered UUIDv7 string ID.
pub fn new_id() -> String {
    Uuid::now_v7().to_string()
}

/// Compute lowercase hex SHA-256 digest of bytes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Generate a URL-safe high-entropy opaque token with a human-recognizable prefix (e.g. `stb_`, `stbs_`).
pub fn generate_opaque_token(prefix: &str) -> String {
    let mut raw = [0u8; 32];
    OsRng.fill_bytes(&mut raw);
    format!("{prefix}{}", hex::encode(raw))
}

const SHORT_CODE_ALPHABET: &[u8] = b"23456789abcdefghjkmnpqrstuvwxyz";

/// Generate an unambiguous, URL-safe short code (no 0/O/1/l/I confusion).
pub fn generate_short_code(len: usize) -> String {
    let mut out = String::with_capacity(len);
    let mut buf = vec![0u8; len];
    OsRng.fill_bytes(&mut buf);
    for b in buf {
        let idx = (b as usize) % SHORT_CODE_ALPHABET.len();
        out.push(SHORT_CODE_ALPHABET[idx] as char);
    }
    out
}

/// Normalize and validate an app or channel slug (`a-z0-9-`, 2..=64 chars).
pub fn normalize_and_validate_slug(raw: &str, field: &str) -> DomainResult<String> {
    let s = raw.trim().to_ascii_lowercase();
    if s.len() < 2 || s.len() > 64 {
        return Err(DomainError::validation_with_hint(
            "INVALID_SLUG",
            format!("{field} must be between 2 and 64 characters."),
            "Use lowercase letters, numbers, and hyphens (e.g. 'acme-mobile').",
        ));
    }
    if s.starts_with('-') || s.ends_with('-') || s.contains("--") {
        return Err(DomainError::validation_with_hint(
            "INVALID_SLUG",
            format!("{field} cannot start/end with '-' or contain '--'."),
            "Use lowercase letters, numbers, and single hyphens.",
        ));
    }
    if !s
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(DomainError::validation_with_hint(
            "INVALID_SLUG",
            format!("{field} may only contain lowercase letters, digits, and '-'."),
            "Example: 'acme-app', 'beta-2'.",
        ));
    }
    Ok(s)
}

/// Normalize and validate a short-link code (`a-z0-9-_`, 2..=48 chars, not colliding with reserved paths).
pub fn normalize_and_validate_short_code(raw: &str) -> DomainResult<String> {
    let s = raw.trim().to_ascii_lowercase();
    if s.len() < 2 || s.len() > 48 {
        return Err(DomainError::validation_with_hint(
            "INVALID_SHORT_CODE",
            "Short code must be between 2 and 48 characters.",
            "Use lowercase letters, digits, '-', or '_' (e.g. 'app', 'crm-ios').",
        ));
    }
    if !s
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
    {
        return Err(DomainError::validation_with_hint(
            "INVALID_SHORT_CODE",
            "Short code may only contain lowercase letters, digits, '-' and '_'.",
            "Example: 'erp-beta' or 'x7k2m9'.",
        ));
    }
    const RESERVED: &[&str] = &["api", "assets", "dl", "ota", "mcp", "healthz", "readyz"];
    if RESERVED.contains(&s.as_str()) {
        return Err(DomainError::validation(
            "RESERVED_SHORT_CODE",
            format!("Short code '{s}' is reserved."),
        ));
    }
    Ok(s)
}

/// Validate username (`a-z0-9._-`, 2..=40 chars).
pub fn normalize_and_validate_username(raw: &str) -> DomainResult<String> {
    let s = raw.trim().to_ascii_lowercase();
    if s.len() < 2 || s.len() > 40 {
        return Err(DomainError::validation(
            "INVALID_USERNAME",
            "Username must be between 2 and 40 characters.",
        ));
    }
    if !s
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err(DomainError::validation(
            "INVALID_USERNAME",
            "Username may only contain letters, digits, '.', '_', and '-'.",
        ));
    }
    Ok(s)
}

/// Validate minimum password policy (8..=128 chars).
pub fn validate_password(password: &str) -> DomainResult<()> {
    if password.len() < 8 || password.len() > 128 {
        return Err(DomainError::validation_with_hint(
            "WEAK_PASSWORD",
            "Password must be between 8 and 128 characters.",
            "Choose a strong password of at least 8 characters.",
        ));
    }
    Ok(())
}

/// Convert an arbitrary display name into a valid slug candidate.
pub fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = true;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.len() >= 2 {
        trimmed.chars().take(48).collect()
    } else {
        format!("app-{}", generate_short_code(6))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argon2_roundtrip() {
        let hasher = Argon2PasswordHasher;
        let h = hasher.hash("SuperSecret#2026").unwrap();
        assert!(hasher.verify("SuperSecret#2026", &h).unwrap());
        assert!(!hasher.verify("wrong-pass", &h).unwrap());
    }

    #[test]
    fn slug_validation_rules() {
        assert_eq!(
            normalize_and_validate_slug(" Acme-Mobile ", "slug").unwrap(),
            "acme-mobile"
        );
        assert!(normalize_and_validate_slug("-bad", "slug").is_err());
        assert!(normalize_and_validate_slug("a", "slug").is_err());
        assert!(normalize_and_validate_slug("bad--slug", "slug").is_err());
    }

    #[test]
    fn short_code_generation_is_valid() {
        let code = generate_short_code(6);
        assert_eq!(code.len(), 6);
        assert!(normalize_and_validate_short_code(&code).is_ok());
    }
}
