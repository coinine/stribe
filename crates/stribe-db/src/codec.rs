//! `codec`: Shared SQLite column encoding/decoding and error-translation helpers (SRP).

use chrono::{DateTime, SecondsFormat, Utc};
use serde::Serialize;
use serde::de::DeserializeOwned;
use sqlx::Row;
use sqlx::sqlite::SqliteRow;
use std::str::FromStr;

use stribe_core::{DomainError, DomainResult, GlobalRole, User};

/// Encode a UTC timestamp as fixed-width RFC3339 with nanosecond precision for exact SQLite ordering.
pub(crate) fn encode_dt(dt: DateTime<Utc>) -> String {
    dt.to_rfc3339_opts(SecondsFormat::Nanos, true)
}

/// Encode an optional UTC timestamp.
pub(crate) fn encode_opt_dt(dt: Option<DateTime<Utc>>) -> Option<String> {
    dt.map(encode_dt)
}

/// Decode a stored RFC3339 UTC timestamp string.
pub(crate) fn decode_dt(raw: &str, field: &str) -> DomainResult<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| DomainError::database(format!("Invalid timestamp in column '{field}': {e}")))
}

/// Decode an optional RFC3339 UTC timestamp string.
pub(crate) fn decode_opt_dt(
    raw: Option<String>,
    field: &str,
) -> DomainResult<Option<DateTime<Utc>>> {
    raw.as_deref().map(|s| decode_dt(s, field)).transpose()
}

/// Convert boolean to SQLite integer flag (`0` or `1`).
pub(crate) fn encode_bool(value: bool) -> i64 {
    i64::from(value)
}

/// Convert SQLite integer flag to boolean.
pub(crate) fn decode_bool(value: i64) -> bool {
    value != 0
}

/// Parse an enum implementing `FromStr<Err = DomainError>` from a database column.
pub(crate) fn decode_enum<T>(raw: &str, field: &str) -> DomainResult<T>
where
    T: FromStr<Err = DomainError>,
{
    T::from_str(raw).map_err(|e| {
        DomainError::database(format!(
            "Invalid enum value '{raw}' in column '{field}': {e}"
        ))
    })
}

/// Serialize a value to JSON for storage in a TEXT column.
pub(crate) fn encode_json<T: Serialize>(value: &T, field: &str) -> DomainResult<String> {
    serde_json::to_string(value)
        .map_err(|e| DomainError::database(format!("Failed to serialize column '{field}': {e}")))
}

/// Deserialize a JSON TEXT column into a typed domain value.
pub(crate) fn decode_json<T: DeserializeOwned>(raw: &str, field: &str) -> DomainResult<T> {
    serde_json::from_str(raw)
        .map_err(|e| DomainError::database(format!("Failed to deserialize column '{field}': {e}")))
}

/// Map a `sqlx::Error` into a stable `DomainError` (preserving UNIQUE conflicts as 409).
pub(crate) fn map_sqlx_err(context: &str, err: sqlx::Error) -> DomainError {
    if let sqlx::Error::Database(ref db_err) = err {
        if matches!(db_err.code().as_deref(), Some("2067") | Some("1555")) {
            return DomainError::conflict(
                "UNIQUE_CONSTRAINT_VIOLATION",
                format!("{context}: {}", db_err.message()),
            );
        }
    }
    DomainError::database(format!("{context}: {err}"))
}

/// Read a column safely by name, converting `sqlx::Error` into `DomainError::Database`.
pub(crate) fn col<'r, T>(row: &'r SqliteRow, name: &str) -> DomainResult<T>
where
    T: sqlx::Decode<'r, sqlx::Sqlite> + sqlx::Type<sqlx::Sqlite>,
{
    row.try_get(name)
        .map_err(|e| DomainError::database(format!("Failed to read column '{name}': {e}")))
}

/// Decode a `User` from prefixed columns (e.g. `""` for `users` table or `"u_"` for JOINs).
pub(crate) fn decode_user(row: &SqliteRow, prefix: &str) -> DomainResult<User> {
    let k = |name: &str| {
        if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix}{name}")
        }
    };
    let role_str: String = col(row, &k("role"))?;
    let is_active: i64 = col(row, &k("is_active"))?;
    let created_at: String = col(row, &k("created_at"))?;
    let updated_at: String = col(row, &k("updated_at"))?;
    let last_login_at: Option<String> = col(row, &k("last_login_at"))?;

    Ok(User {
        id: col(row, &k("id"))?,
        username: col(row, &k("username"))?,
        email: col(row, &k("email"))?,
        display_name: col(row, &k("display_name"))?,
        password_hash: col(row, &k("password_hash"))?,
        role: decode_enum::<GlobalRole>(&role_str, "users.role")?,
        is_active: decode_bool(is_active),
        created_at: decode_dt(&created_at, "users.created_at")?,
        updated_at: decode_dt(&updated_at, "users.updated_at")?,
        last_login_at: decode_opt_dt(last_login_at, "users.last_login_at")?,
    })
}
