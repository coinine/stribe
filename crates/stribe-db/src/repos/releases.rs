//! `releases`: SQLite persistence adapter for the `ReleaseRepo` port (SRP).

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::sqlite::SqliteRow;
use sqlx::{QueryBuilder, Sqlite, SqlitePool};

use stribe_core::{
    DomainResult, Platform, PlatformLatestSummary, RecentReleaseItem, Release, ReleaseFilter,
    ReleaseRepo,
};

use crate::codec::{
    col, decode_bool, decode_dt, decode_enum, decode_json, encode_bool, encode_dt, encode_json,
    map_sqlx_err,
};

/// SQLite implementation of `ReleaseRepo`.
#[derive(Debug, Clone)]
pub struct SqliteReleaseRepo {
    pool: SqlitePool,
}

impl SqliteReleaseRepo {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

const RELEASE_SELECT_COLS: &str = "id, app_id, channel_id, platform, release_number, version_name, version_code, bundle_id, min_os_version, file_name, file_size, sha256, storage_key, icon_key, changelog, metadata, download_count, is_enabled, uploaded_by, created_at, updated_at";

fn decode_release(row: &SqliteRow) -> DomainResult<Release> {
    let platform_str: String = col(row, "platform")?;
    let metadata_raw: String = col(row, "metadata")?;
    let is_enabled: i64 = col(row, "is_enabled")?;
    let created_at: String = col(row, "created_at")?;
    let updated_at: String = col(row, "updated_at")?;

    Ok(Release {
        id: col(row, "id")?,
        app_id: col(row, "app_id")?,
        channel_id: col(row, "channel_id")?,
        platform: decode_enum::<Platform>(&platform_str, "releases.platform")?,
        release_number: col(row, "release_number")?,
        version_name: col(row, "version_name")?,
        version_code: col(row, "version_code")?,
        bundle_id: col(row, "bundle_id")?,
        min_os_version: col(row, "min_os_version")?,
        file_name: col(row, "file_name")?,
        file_size: col(row, "file_size")?,
        sha256: col(row, "sha256")?,
        storage_key: col(row, "storage_key")?,
        icon_key: col(row, "icon_key")?,
        changelog: col(row, "changelog")?,
        metadata: decode_json(&metadata_raw, "releases.metadata")?,
        download_count: col(row, "download_count")?,
        is_enabled: decode_bool(is_enabled),
        uploaded_by: col(row, "uploaded_by")?,
        created_at: decode_dt(&created_at, "releases.created_at")?,
        updated_at: decode_dt(&updated_at, "releases.updated_at")?,
    })
}

fn decode_platform_latest(row: &SqliteRow) -> DomainResult<PlatformLatestSummary> {
    let platform_str: String = col(row, "platform")?;
    let created_at: String = col(row, "created_at")?;
    Ok(PlatformLatestSummary {
        platform: decode_enum::<Platform>(&platform_str, "releases.platform")?,
        release_id: col(row, "release_id")?,
        channel_id: col(row, "channel_id")?,
        channel_slug: col(row, "channel_slug")?,
        release_number: col(row, "release_number")?,
        version_name: col(row, "version_name")?,
        version_code: col(row, "version_code")?,
        file_size: col(row, "file_size")?,
        download_count: col(row, "download_count")?,
        created_at: decode_dt(&created_at, "releases.created_at")?,
    })
}

#[async_trait]
impl ReleaseRepo for SqliteReleaseRepo {
    async fn next_release_number(
        &self,
        app_id: &str,
        channel_id: &str,
        platform: Platform,
    ) -> DomainResult<i64> {
        sqlx::query_scalar::<_, i64>(
            "SELECT COALESCE(MAX(release_number), 0) + 1
             FROM releases
             WHERE app_id = ?1 AND channel_id = ?2 AND platform = ?3",
        )
        .bind(app_id)
        .bind(channel_id)
        .bind(platform.as_str())
        .fetch_one(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("releases.next_release_number", e))
    }

    async fn insert_release(&self, release: &Release) -> DomainResult<()> {
        let metadata_json = encode_json(&release.metadata, "releases.metadata")?;
        sqlx::query(
            "INSERT INTO releases (
                id, app_id, channel_id, platform, release_number, version_name, version_code,
                bundle_id, min_os_version, file_name, file_size, sha256, storage_key, icon_key,
                changelog, metadata, download_count, is_enabled, uploaded_by, created_at, updated_at
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21
             )",
        )
        .bind(&release.id)
        .bind(&release.app_id)
        .bind(&release.channel_id)
        .bind(release.platform.as_str())
        .bind(release.release_number)
        .bind(&release.version_name)
        .bind(&release.version_code)
        .bind(&release.bundle_id)
        .bind(&release.min_os_version)
        .bind(&release.file_name)
        .bind(release.file_size)
        .bind(&release.sha256)
        .bind(&release.storage_key)
        .bind(&release.icon_key)
        .bind(&release.changelog)
        .bind(metadata_json)
        .bind(release.download_count)
        .bind(encode_bool(release.is_enabled))
        .bind(&release.uploaded_by)
        .bind(encode_dt(release.created_at))
        .bind(encode_dt(release.updated_at))
        .execute(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("releases.insert_release", e))?;
        Ok(())
    }

    async fn find_by_id(&self, id: &str) -> DomainResult<Option<Release>> {
        let sql = format!("SELECT {RELEASE_SELECT_COLS} FROM releases WHERE id = ?1");
        let row = sqlx::query(&sql)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("releases.find_by_id", e))?;
        row.as_ref().map(decode_release).transpose()
    }

    async fn list_releases(
        &self,
        app_id: &str,
        filter: &ReleaseFilter,
    ) -> DomainResult<Vec<Release>> {
        let mut qb: QueryBuilder<'_, Sqlite> = QueryBuilder::new(format!(
            "SELECT {RELEASE_SELECT_COLS} FROM releases WHERE app_id = "
        ));
        qb.push_bind(app_id);

        if let Some(ref channel_id) = filter.channel_id {
            qb.push(" AND channel_id = ");
            qb.push_bind(channel_id);
        }
        if let Some(platform) = filter.platform {
            qb.push(" AND platform = ");
            qb.push_bind(platform.as_str());
        }
        if !filter.include_disabled {
            qb.push(" AND is_enabled = 1");
        }

        let limit = if filter.limit <= 0 { 50 } else { filter.limit };
        let offset = filter.offset.max(0);
        qb.push(" ORDER BY created_at DESC, release_number DESC LIMIT ");
        qb.push_bind(limit);
        qb.push(" OFFSET ");
        qb.push_bind(offset);

        let rows = qb
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("releases.list_releases", e))?;
        rows.iter().map(decode_release).collect()
    }

    async fn latest_by_app_platforms(
        &self,
        app_id: &str,
        channel_id: Option<&str>,
    ) -> DomainResult<Vec<PlatformLatestSummary>> {
        let rows = sqlx::query(
            "WITH ranked AS (
                SELECT
                    r.platform,
                    r.id AS release_id,
                    r.channel_id,
                    c.slug AS channel_slug,
                    r.release_number,
                    r.version_name,
                    r.version_code,
                    r.file_size,
                    r.download_count,
                    r.created_at,
                    ROW_NUMBER() OVER (
                        PARTITION BY r.platform
                        ORDER BY r.created_at DESC, r.release_number DESC, r.id DESC
                    ) AS rn
                FROM releases r
                INNER JOIN channels c ON c.id = r.channel_id
                WHERE r.app_id = ?1
                  AND r.is_enabled = 1
                  AND (?2 IS NULL OR r.channel_id = ?2)
            )
            SELECT platform, release_id, channel_id, channel_slug, release_number,
                   version_name, version_code, file_size, download_count, created_at
            FROM ranked
            WHERE rn = 1
            ORDER BY CASE platform
                WHEN 'android' THEN 1
                WHEN 'ios' THEN 2
                WHEN 'harmony' THEN 3
                ELSE 4
            END",
        )
        .bind(app_id)
        .bind(channel_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("releases.latest_by_app_platforms", e))?;

        rows.iter().map(decode_platform_latest).collect()
    }

    async fn list_recent_releases(&self, limit: i64) -> DomainResult<Vec<RecentReleaseItem>> {
        let rows = sqlx::query(
            "SELECT
                r.id, r.app_id, r.channel_id, r.platform, r.release_number,
                r.version_name, r.version_code, r.bundle_id, r.min_os_version,
                r.file_name, r.file_size, r.sha256, r.storage_key, r.icon_key,
                r.changelog, r.metadata, r.download_count, r.is_enabled,
                r.uploaded_by, r.created_at, r.updated_at,
                a.slug AS app_slug,
                a.name AS app_name,
                c.slug AS channel_slug,
                c.name AS channel_name
             FROM releases r
             INNER JOIN apps a ON a.id = r.app_id
             INNER JOIN channels c ON c.id = r.channel_id
             ORDER BY r.created_at DESC, r.release_number DESC
             LIMIT ?1",
        )
        .bind(limit.clamp(1, 200))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("releases.list_recent_releases", e))?;

        rows.iter()
            .map(|r| {
                Ok(RecentReleaseItem {
                    release: decode_release(r)?,
                    app_slug: col(r, "app_slug")?,
                    app_name: col(r, "app_name")?,
                    channel_slug: col(r, "channel_slug")?,
                    channel_name: col(r, "channel_name")?,
                })
            })
            .collect()
    }

    async fn update_release(
        &self,
        id: &str,
        changelog: &str,
        is_enabled: bool,
        updated_at: DateTime<Utc>,
    ) -> DomainResult<()> {
        sqlx::query(
            "UPDATE releases
             SET changelog = ?2, is_enabled = ?3, updated_at = ?4
             WHERE id = ?1",
        )
        .bind(id)
        .bind(changelog)
        .bind(encode_bool(is_enabled))
        .bind(encode_dt(updated_at))
        .execute(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("releases.update_release", e))?;
        Ok(())
    }

    async fn increment_downloads(&self, id: &str) -> DomainResult<()> {
        sqlx::query("UPDATE releases SET download_count = download_count + 1 WHERE id = ?1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("releases.increment_downloads", e))?;
        Ok(())
    }

    async fn delete_release(&self, id: &str) -> DomainResult<()> {
        sqlx::query("DELETE FROM releases WHERE id = ?1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| map_sqlx_err("releases.delete_release", e))?;
        Ok(())
    }

    async fn count_and_downloads_for_app(&self, app_id: &str) -> DomainResult<(i64, i64)> {
        let row = sqlx::query(
            "SELECT COUNT(*) AS release_count, COALESCE(SUM(download_count), 0) AS total_downloads
             FROM releases
             WHERE app_id = ?1",
        )
        .bind(app_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("releases.count_and_downloads_for_app", e))?;

        Ok((col(&row, "release_count")?, col(&row, "total_downloads")?))
    }

    async fn platform_totals(&self) -> DomainResult<(i64, i64, i64, i64)> {
        let row = sqlx::query(
            "SELECT
                (SELECT COUNT(*) FROM apps) AS total_apps,
                (SELECT COUNT(*) FROM releases) AS total_releases,
                (SELECT COALESCE(SUM(download_count), 0) FROM releases) AS total_downloads,
                (SELECT COUNT(*) FROM short_links) AS total_short_links",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| map_sqlx_err("releases.platform_totals", e))?;

        Ok((
            col(&row, "total_apps")?,
            col(&row, "total_releases")?,
            col(&row, "total_downloads")?,
            col(&row, "total_short_links")?,
        ))
    }
}
