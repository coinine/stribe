//! `sigv4`: Pure, zero-IO RFC-compliant AWS Signature Version 4 signer (HMAC-SHA256).
//!
//! Single responsibility: compute canonical requests, `Authorization` headers, and query-string
//! presigned URLs compatible with AWS S3, Aliyun OSS, Tencent COS, MinIO, and Cloudflare R2.

use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

type HmacSha256 = Hmac<Sha256>;

/// SHA-256 hex digest of an empty payload (`""`).
pub const EMPTY_PAYLOAD_SHA256: &str =
    "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// Payload hash marker used for streaming uploads and query-string presigned URLs.
pub const UNSIGNED_PAYLOAD: &str = "UNSIGNED-PAYLOAD";

/// Maximum SigV4 presigned URL lifetime (7 days in seconds).
pub const MAX_PRESIGN_EXPIRES_SECS: u64 = 604_800;

/// RFC 3986 unreserved set excluded from percent-encoding (`A-Z a-z 0-9 - _ . ~`).
const AWS_COMPONENT_ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

/// Path encoding set preserving forward slashes `/`.
const AWS_PATH_ENCODE_SET: &AsciiSet = &AWS_COMPONENT_ENCODE_SET.remove(b'/');

/// Immutable credentials and scope metadata for SigV4 signing.
#[derive(Clone)]
pub struct SigV4Credentials<'a> {
    pub access_key_id: &'a str,
    pub secret_access_key: &'a str,
    pub region: &'a str,
    pub service: &'a str,
}

/// Signed request headers produced by [`sign_headers`].
#[derive(Debug, Clone)]
pub struct SignedHeaders {
    pub amz_date: String,
    pub payload_hash: String,
    pub authorization: String,
    pub canonical_request: String,
    pub signature: String,
}

/// Percent-encode a single URI component per AWS SigV4 rules (uppercase hex).
pub fn aws_uri_encode_component(input: &str) -> String {
    utf8_percent_encode(input, AWS_COMPONENT_ENCODE_SET).to_string()
}

/// Percent-encode a URI path while preserving `/` separators and ensuring a leading `/`.
pub fn aws_uri_encode_path(path: &str) -> String {
    let encoded = utf8_percent_encode(path, AWS_PATH_ENCODE_SET).to_string();
    if encoded.starts_with('/') {
        encoded
    } else {
        format!("/{encoded}")
    }
}

/// Lowercase hex SHA-256 digest helper.
pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

/// Sign an HTTP request using AWS Signature Version 4 `Authorization` header.
///
/// `extra_headers` should contain lowercase header names (e.g. `host`, `content-type`, `range`).
/// `x-amz-date` and `x-amz-content-sha256` are added automatically.
pub fn sign_headers(
    creds: &SigV4Credentials<'_>,
    method: &str,
    canonical_uri: &str,
    query_params: &[(&str, &str)],
    extra_headers: &[(&str, &str)],
    payload_hash: &str,
    now: DateTime<Utc>,
) -> SignedHeaders {
    let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
    let date_stamp = now.format("%Y%m%d").to_string();
    let credential_scope = format!(
        "{date_stamp}/{}/{}/aws4_request",
        creds.region, creds.service
    );

    let mut headers: BTreeMap<String, String> = BTreeMap::new();
    for &(k, v) in extra_headers {
        headers.insert(k.to_ascii_lowercase(), normalize_header_value(v));
    }
    headers.insert("x-amz-date".to_string(), amz_date.clone());
    headers.insert("x-amz-content-sha256".to_string(), payload_hash.to_string());

    let mut canonical_headers = String::new();
    let mut signed_header_names = Vec::with_capacity(headers.len());
    for (k, v) in &headers {
        canonical_headers.push_str(k);
        canonical_headers.push(':');
        canonical_headers.push_str(v);
        canonical_headers.push('\n');
        signed_header_names.push(k.as_str());
    }
    let signed_headers = signed_header_names.join(";");
    let canonical_query = build_canonical_query(query_params);
    let canonical_uri = if canonical_uri.starts_with('/') {
        canonical_uri.to_string()
    } else {
        format!("/{canonical_uri}")
    };

    let canonical_request = format!(
        "{method}\n{canonical_uri}\n{canonical_query}\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
    );

    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{credential_scope}\n{}",
        sha256_hex(canonical_request.as_bytes())
    );

    let signing_key = derive_signing_key(
        creds.secret_access_key,
        &date_stamp,
        creds.region,
        creds.service,
    );
    let signature = hex::encode(hmac_sha256(&signing_key, string_to_sign.as_bytes()));

    let authorization = format!(
        "AWS4-HMAC-SHA256 Credential={}/{credential_scope}, SignedHeaders={signed_headers}, Signature={signature}",
        creds.access_key_id
    );

    SignedHeaders {
        amz_date,
        payload_hash: payload_hash.to_string(),
        authorization,
        canonical_request,
        signature,
    }
}

/// Generate a query-string SigV4 presigned URL (`X-Amz-SignedHeaders=host`).
#[allow(clippy::too_many_arguments)]
pub fn presign_url(
    creds: &SigV4Credentials<'_>,
    scheme: &str,
    host_header: &str,
    method: &str,
    canonical_uri: &str,
    extra_query_params: &[(&str, &str)],
    expires_secs: u64,
    now: DateTime<Utc>,
) -> String {
    let clamped_expires = expires_secs.clamp(1, MAX_PRESIGN_EXPIRES_SECS);
    let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
    let date_stamp = now.format("%Y%m%d").to_string();
    let credential_scope = format!(
        "{date_stamp}/{}/{}/aws4_request",
        creds.region, creds.service
    );
    let credential = format!("{}/{credential_scope}", creds.access_key_id);
    let expires_str = clamped_expires.to_string();

    let mut all_params: Vec<(&str, &str)> = Vec::with_capacity(extra_query_params.len() + 5);
    all_params.extend_from_slice(extra_query_params);
    all_params.push(("X-Amz-Algorithm", "AWS4-HMAC-SHA256"));
    all_params.push(("X-Amz-Credential", &credential));
    all_params.push(("X-Amz-Date", &amz_date));
    all_params.push(("X-Amz-Expires", &expires_str));
    all_params.push(("X-Amz-SignedHeaders", "host"));

    let canonical_query = build_canonical_query(&all_params);
    let canonical_uri = if canonical_uri.starts_with('/') {
        canonical_uri.to_string()
    } else {
        format!("/{canonical_uri}")
    };
    let canonical_headers = format!("host:{}\n", normalize_header_value(host_header));

    let canonical_request = format!(
        "{method}\n{canonical_uri}\n{canonical_query}\n{canonical_headers}\nhost\n{UNSIGNED_PAYLOAD}"
    );
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{credential_scope}\n{}",
        sha256_hex(canonical_request.as_bytes())
    );

    let signing_key = derive_signing_key(
        creds.secret_access_key,
        &date_stamp,
        creds.region,
        creds.service,
    );
    let signature = hex::encode(hmac_sha256(&signing_key, string_to_sign.as_bytes()));

    format!("{scheme}://{host_header}{canonical_uri}?{canonical_query}&X-Amz-Signature={signature}")
}

fn build_canonical_query(params: &[(&str, &str)]) -> String {
    let mut encoded: Vec<(String, String)> = params
        .iter()
        .map(|&(k, v)| (aws_uri_encode_component(k), aws_uri_encode_component(v)))
        .collect();
    encoded.sort();
    encoded
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&")
}

fn normalize_header_value(value: &str) -> String {
    let trimmed = value.trim();
    let mut out = String::with_capacity(trimmed.len());
    let mut prev_space = false;
    for ch in trimmed.chars() {
        if ch == ' ' || ch == '\t' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out
}

fn derive_signing_key(secret: &str, date_stamp: &str, region: &str, service: &str) -> Vec<u8> {
    let k_secret = format!("AWS4{secret}");
    let k_date = hmac_sha256(k_secret.as_bytes(), date_stamp.as_bytes());
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, service.as_bytes());
    hmac_sha256(&k_service, b"aws4_request")
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac =
        HmacSha256::new_from_slice(key).expect("HMAC-SHA256 accepts keys of arbitrary length");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    /// Verifies against the official AWS S3 SigV4 GET Object reference vector.
    #[test]
    fn matches_aws_official_s3_header_signing_vector() {
        let creds = SigV4Credentials {
            access_key_id: "AKIAIOSFODNN7EXAMPLE",
            secret_access_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
            region: "us-east-1",
            service: "s3",
        };
        let dt = Utc.with_ymd_and_hms(2013, 5, 24, 0, 0, 0).unwrap();
        let signed = sign_headers(
            &creds,
            "GET",
            "/test.txt",
            &[],
            &[
                ("host", "examplebucket.s3.amazonaws.com"),
                ("range", "bytes=0-9"),
            ],
            EMPTY_PAYLOAD_SHA256,
            dt,
        );

        assert_eq!(
            sha256_hex(signed.canonical_request.as_bytes()),
            "7344ae5b7ee6c3e7e6b0fe0640412a37625d1fbfff95c48bbb2dc43964946972"
        );
        assert_eq!(
            signed.signature,
            "f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"
        );
        assert_eq!(
            signed.authorization,
            "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request, SignedHeaders=host;range;x-amz-content-sha256;x-amz-date, Signature=f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"
        );
    }

    /// Verifies against the official AWS S3 SigV4 Presigned GET Object reference vector.
    #[test]
    fn matches_aws_official_s3_presign_get_vector() {
        let creds = SigV4Credentials {
            access_key_id: "AKIAIOSFODNN7EXAMPLE",
            secret_access_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
            region: "us-east-1",
            service: "s3",
        };
        let dt = Utc.with_ymd_and_hms(2013, 5, 24, 0, 0, 0).unwrap();
        let url = presign_url(
            &creds,
            "https",
            "examplebucket.s3.amazonaws.com",
            "GET",
            "/test.txt",
            &[],
            86_400,
            dt,
        );

        assert_eq!(
            url,
            "https://examplebucket.s3.amazonaws.com/test.txt?X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Credential=AKIAIOSFODNN7EXAMPLE%2F20130524%2Fus-east-1%2Fs3%2Faws4_request&X-Amz-Date=20130524T000000Z&X-Amz-Expires=86400&X-Amz-SignedHeaders=host&X-Amz-Signature=aeeed9bbccd4d02ee5c0109b86d86835f995330da4c265957d157751f604d404"
        );
    }
}
