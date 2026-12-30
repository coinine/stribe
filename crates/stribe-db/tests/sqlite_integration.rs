//! Integration tests exercising all SQLite repository adapters, WAL setup, and FK cascades.

use chrono::{Duration, Utc};
use serde_json::json;
use stribe_core::{
    ApiToken, App, AppMember, AppRole, AppVisibility, AuditLog, Channel, GlobalRole, Platform,
    Release, ReleaseFilter, Session, ShortLink, ShortLinkTargetType, TokenScope, User,
};
use stribe_db::SqliteDatabase;

fn sample_user(id: &str, username: &str, role: GlobalRole) -> User {
    let now = Utc::now();
    User {
        id: id.to_string(),
        username: username.to_string(),
        email: Some(format!("{username}@example.com")),
        display_name: format!("User {username}"),
        password_hash: "argon2-hash".to_string(),
        role,
        is_active: true,
        created_at: now,
        updated_at: now,
        last_login_at: None,
    }
}

fn sample_app(id: &str, slug: &str, created_by: Option<&str>) -> App {
    let now = Utc::now();
    App {
        id: id.to_string(),
        slug: slug.to_string(),
        name: format!("App {slug}"),
        description: "Internal test app".to_string(),
        icon_key: None,
        visibility: AppVisibility::PublicLink,
        download_password_hash: None,
        default_channel_slug: "release".to_string(),
        android_package_name: None,
        ios_bundle_id: None,
        harmony_bundle_name: None,
        created_by: created_by.map(ToString::to_string),
        created_at: now,
        updated_at: now,
    }
}

fn sample_channel(id: &str, app_id: &str, slug: &str, is_default: bool) -> Channel {
    Channel {
        id: id.to_string(),
        app_id: app_id.to_string(),
        slug: slug.to_string(),
        name: slug.to_uppercase(),
        description: String::new(),
        is_default,
        created_at: Utc::now(),
    }
}

#[allow(clippy::too_many_arguments)]
fn sample_release(
    id: &str,
    app_id: &str,
    channel_id: &str,
    platform: Platform,
    release_number: i64,
    version_name: &str,
    uploaded_by: Option<&str>,
    created_at: chrono::DateTime<Utc>,
) -> Release {
    Release {
        id: id.to_string(),
        app_id: app_id.to_string(),
        channel_id: channel_id.to_string(),
        platform,
        release_number,
        version_name: version_name.to_string(),
        version_code: (release_number * 100).to_string(),
        bundle_id: format!("com.example.{}", platform.as_str()),
        min_os_version: Some("14.0".to_string()),
        file_name: format!("build-{release_number}.{}", platform.file_extension()),
        file_size: 1024 * release_number,
        sha256: format!("sha256-{id}"),
        storage_key: format!("apps/{app_id}/{}/{id}/pkg", platform.as_str()),
        icon_key: None,
        changelog: format!("Release #{release_number}"),
        metadata: json!({"abi": ["arm64-v8a"], "release": release_number}),
        download_count: 0,
        is_enabled: true,
        uploaded_by: uploaded_by.map(ToString::to_string),
        created_at,
        updated_at: created_at,
    }
}

#[tokio::test]
async fn file_connect_creates_parent_dirs_enables_wal_and_foreign_keys() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("nested/sub/stribe.db");
    let url = format!("sqlite://{}?mode=rwc", db_path.display());

    let db = SqliteDatabase::connect(&url).await.unwrap();
    db.health_check().await.unwrap();
    assert!(db_path.exists());

    let journal_mode: String = sqlx::query_scalar("PRAGMA journal_mode;")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(journal_mode.to_ascii_lowercase(), "wal");

    let fk_enabled: i64 = sqlx::query_scalar("PRAGMA foreign_keys;")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(fk_enabled, 1);
}

#[tokio::test]
async fn user_session_and_api_token_repositories_full_lifecycle() {
    let db = SqliteDatabase::connect_in_memory().await.unwrap();
    db.health_check().await.unwrap();
    let repos = db.repositories();

    // Users
    assert_eq!(repos.users.count_users().await.unwrap(), 0);
    let admin = sample_user("u-admin", "admin", GlobalRole::Admin);
    let viewer = sample_user("u-viewer", "viewer", GlobalRole::Viewer);
    repos.users.insert_user(&admin).await.unwrap();
    repos.users.insert_user(&viewer).await.unwrap();
    assert_eq!(repos.users.count_users().await.unwrap(), 2);

    // Duplicate username returns conflict
    let dup = sample_user("u-dup", "admin", GlobalRole::Viewer);
    assert_eq!(
        repos
            .users
            .insert_user(&dup)
            .await
            .unwrap_err()
            .status_code(),
        409
    );

    let fetched = repos
        .users
        .find_by_username("admin")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(fetched.id, "u-admin");
    assert_eq!(fetched.role, GlobalRole::Admin);

    let now = Utc::now();
    repos
        .users
        .update_user(
            "u-viewer",
            "QA Viewer",
            Some("qa@example.com"),
            GlobalRole::Maintainer,
            false,
            now,
        )
        .await
        .unwrap();
    repos
        .users
        .update_password("u-viewer", "new-hash", now)
        .await
        .unwrap();
    repos.users.touch_last_login("u-viewer", now).await.unwrap();

    let updated = repos.users.find_by_id("u-viewer").await.unwrap().unwrap();
    assert_eq!(updated.display_name, "QA Viewer");
    assert_eq!(updated.email.as_deref(), Some("qa@example.com"));
    assert_eq!(updated.role, GlobalRole::Maintainer);
    assert!(!updated.is_active);
    assert_eq!(updated.password_hash, "new-hash");
    assert!(updated.last_login_at.is_some());
    assert_eq!(repos.users.list_users().await.unwrap().len(), 2);

    // Sessions (including single-query INNER JOIN + purge_expired)
    let active_sess = Session {
        id: "s-1".to_string(),
        user_id: "u-admin".to_string(),
        token_hash: "hash-active".to_string(),
        remember_me: true,
        ip_address: Some("127.0.0.1".to_string()),
        user_agent: Some("StribeTest".to_string()),
        expires_at: now + Duration::hours(24),
        last_seen_at: now,
        created_at: now,
    };
    let expired_sess = Session {
        id: "s-2".to_string(),
        user_id: "u-admin".to_string(),
        token_hash: "hash-expired".to_string(),
        remember_me: false,
        ip_address: None,
        user_agent: None,
        expires_at: now - Duration::minutes(5),
        last_seen_at: now - Duration::hours(1),
        created_at: now - Duration::hours(2),
    };
    repos.sessions.insert_session(&active_sess).await.unwrap();
    repos.sessions.insert_session(&expired_sess).await.unwrap();

    let (joined_sess, joined_user) = repos
        .sessions
        .find_session_with_user_by_hash("hash-active")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(joined_sess.id, "s-1");
    assert!(joined_sess.remember_me);
    assert_eq!(joined_user.username, "admin");

    assert_eq!(
        repos
            .sessions
            .list_user_sessions("u-admin")
            .await
            .unwrap()
            .len(),
        2
    );

    let extended = now + Duration::days(30);
    repos
        .sessions
        .touch_session("s-1", now + Duration::minutes(1), extended)
        .await
        .unwrap();
    let (touched, _) = repos
        .sessions
        .find_session_with_user_by_hash("hash-active")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(touched.expires_at, extended);

    let purged = repos.sessions.purge_expired(now).await.unwrap();
    assert_eq!(purged, 1);
    assert_eq!(
        repos
            .sessions
            .list_user_sessions("u-admin")
            .await
            .unwrap()
            .len(),
        1
    );

    repos.sessions.delete_session("s-1").await.unwrap();
    assert!(
        repos
            .sessions
            .find_session_with_user_by_hash("hash-active")
            .await
            .unwrap()
            .is_none()
    );

    // delete_user_sessions clears all sessions for a user
    let s3 = Session {
        id: "s-3".to_string(),
        user_id: "u-admin".to_string(),
        token_hash: "hash-s3".to_string(),
        remember_me: false,
        ip_address: None,
        user_agent: None,
        expires_at: now + Duration::hours(12),
        last_seen_at: now,
        created_at: now,
    };
    repos.sessions.insert_session(&s3).await.unwrap();
    repos
        .sessions
        .delete_user_sessions("u-admin")
        .await
        .unwrap();
    assert!(
        repos
            .sessions
            .list_user_sessions("u-admin")
            .await
            .unwrap()
            .is_empty()
    );

    // API Tokens (single-query INNER JOIN + scopes/app_ids roundtrip + revoke)
    let token = ApiToken {
        id: "tok-1".to_string(),
        user_id: "u-admin".to_string(),
        name: "CI Bot".to_string(),
        token_prefix: "stb_12345678".to_string(),
        token_hash: "tok-hash-1".to_string(),
        scopes: vec![
            TokenScope::AppsRead,
            TokenScope::ReleasesWrite,
            TokenScope::Mcp,
        ],
        app_ids: Some(vec!["app-1".to_string()]),
        expires_at: Some(now + Duration::days(90)),
        last_used_at: None,
        revoked_at: None,
        created_at: now,
    };
    repos.tokens.insert_token(&token).await.unwrap();

    let (joined_tok, tok_user) = repos
        .tokens
        .find_token_with_user_by_hash("tok-hash-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(joined_tok.id, "tok-1");
    assert_eq!(joined_tok.scopes.len(), 3);
    assert_eq!(joined_tok.app_ids, Some(vec!["app-1".to_string()]));
    assert_eq!(tok_user.username, "admin");

    repos.tokens.touch_last_used("tok-1", now).await.unwrap();
    repos.tokens.revoke_token("tok-1", now).await.unwrap();

    let tok_after = repos.tokens.find_by_id("tok-1").await.unwrap().unwrap();
    assert!(tok_after.last_used_at.is_some());
    assert!(tok_after.revoked_at.is_some());
    assert_eq!(repos.tokens.list_by_user("u-admin").await.unwrap().len(), 1);
    assert_eq!(repos.tokens.list_all().await.unwrap().len(), 1);
}

#[tokio::test]
async fn apps_channels_releases_short_links_and_aggregations() {
    let db = SqliteDatabase::connect_in_memory().await.unwrap();
    let repos = db.repositories();

    let u1 = sample_user("u-1", "alice", GlobalRole::Maintainer);
    let u2 = sample_user("u-2", "bob", GlobalRole::Viewer);
    repos.users.insert_user(&u1).await.unwrap();
    repos.users.insert_user(&u2).await.unwrap();

    let mut app1 = sample_app("app-1", "acme", Some("u-1"));
    let app2 = sample_app("app-2", "hidden", Some("u-1"));
    repos.apps.insert_app(&app1).await.unwrap();
    repos.apps.insert_app(&app2).await.unwrap();

    // Update app metadata
    app1.android_package_name = Some("com.acme.android".to_string());
    app1.ios_bundle_id = Some("com.acme.ios".to_string());
    app1.harmony_bundle_name = Some("com.acme.harmony".to_string());
    app1.updated_at = Utc::now();
    repos.apps.update_app(&app1).await.unwrap();

    assert_eq!(
        repos
            .apps
            .find_by_slug("acme")
            .await
            .unwrap()
            .unwrap()
            .ios_bundle_id
            .as_deref(),
        Some("com.acme.ios")
    );
    assert_eq!(repos.apps.list_all_apps().await.unwrap().len(), 2);

    // Memberships & list_apps_for_user
    assert_eq!(repos.apps.list_apps_for_user("u-1").await.unwrap().len(), 2);
    assert_eq!(repos.apps.list_apps_for_user("u-2").await.unwrap().len(), 0);

    let now = Utc::now();
    repos
        .apps
        .upsert_member(&AppMember {
            app_id: "app-1".to_string(),
            user_id: "u-2".to_string(),
            role: AppRole::Viewer,
            created_at: now,
        })
        .await
        .unwrap();
    // Upsert role upgrade
    repos
        .apps
        .upsert_member(&AppMember {
            app_id: "app-1".to_string(),
            user_id: "u-2".to_string(),
            role: AppRole::Maintainer,
            created_at: now,
        })
        .await
        .unwrap();

    assert_eq!(
        repos
            .apps
            .find_member("app-1", "u-2")
            .await
            .unwrap()
            .unwrap()
            .role,
        AppRole::Maintainer
    );
    let members = repos.apps.list_members("app-1").await.unwrap();
    assert_eq!(members.len(), 1);
    assert_eq!(members[0].username, "bob");
    assert_eq!(members[0].role, AppRole::Maintainer);

    let bob_apps = repos.apps.list_apps_for_user("u-2").await.unwrap();
    assert_eq!(bob_apps.len(), 1);
    assert_eq!(bob_apps[0].id, "app-1");

    // remove_member removes membership cleanly
    repos.apps.remove_member("app-1", "u-2").await.unwrap();
    assert!(
        repos
            .apps
            .find_member("app-1", "u-2")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        repos
            .apps
            .list_apps_for_user("u-2")
            .await
            .unwrap()
            .is_empty()
    );

    // Channels
    let ch_rel = sample_channel("ch-rel", "app-1", "release", true);
    let ch_beta = sample_channel("ch-beta", "app-1", "beta", false);
    repos.channels.insert_channel(&ch_beta).await.unwrap();
    repos.channels.insert_channel(&ch_rel).await.unwrap();

    assert_eq!(
        repos
            .channels
            .find_by_id("ch-rel")
            .await
            .unwrap()
            .unwrap()
            .slug,
        "release"
    );

    let channels = repos.channels.list_by_app("app-1").await.unwrap();
    assert_eq!(channels.len(), 2);
    assert_eq!(channels[0].slug, "release"); // default channel first
    assert_eq!(
        repos
            .channels
            .find_by_slug("app-1", "beta")
            .await
            .unwrap()
            .unwrap()
            .id,
        "ch-beta"
    );

    // Releases across Android, iOS, HarmonyOS
    let t0 = now - Duration::minutes(10);
    let t1 = now - Duration::minutes(5);
    let t2 = now - Duration::minutes(1);

    assert_eq!(
        repos
            .releases
            .next_release_number("app-1", "ch-rel", Platform::Android)
            .await
            .unwrap(),
        1
    );

    let r_and_1 = sample_release(
        "r-and-1",
        "app-1",
        "ch-rel",
        Platform::Android,
        1,
        "1.0.0",
        Some("u-1"),
        t0,
    );
    let r_and_2 = sample_release(
        "r-and-2",
        "app-1",
        "ch-rel",
        Platform::Android,
        2,
        "1.1.0",
        Some("u-1"),
        t1,
    );
    let r_and_3_disabled = sample_release(
        "r-and-3",
        "app-1",
        "ch-rel",
        Platform::Android,
        3,
        "1.2.0",
        Some("u-1"),
        t2,
    );
    let r_ios_1 = sample_release(
        "r-ios-1",
        "app-1",
        "ch-beta",
        Platform::Ios,
        1,
        "1.0.0-beta",
        Some("u-1"),
        t1,
    );
    let r_hm_1 = sample_release(
        "r-hm-1",
        "app-1",
        "ch-rel",
        Platform::Harmony,
        1,
        "1.0.0",
        Some("u-1"),
        t2,
    );

    for r in [&r_and_1, &r_and_2, &r_and_3_disabled, &r_ios_1, &r_hm_1] {
        repos.releases.insert_release(r).await.unwrap();
    }
    assert_eq!(
        repos
            .releases
            .next_release_number("app-1", "ch-rel", Platform::Android)
            .await
            .unwrap(),
        4
    );

    // Disable r-and-3 so latest enabled Android is r-and-2
    repos
        .releases
        .update_release("r-and-3", "Pulled due to regression", false, Utc::now())
        .await
        .unwrap();
    let fetched_r3 = repos.releases.find_by_id("r-and-3").await.unwrap().unwrap();
    assert!(!fetched_r3.is_enabled);
    assert_eq!(fetched_r3.changelog, "Pulled due to regression");
    repos.releases.increment_downloads("r-and-2").await.unwrap();
    repos.releases.increment_downloads("r-and-2").await.unwrap();
    repos.releases.increment_downloads("r-hm-1").await.unwrap();

    // latest_by_app_platforms (all channels)
    let latest_all = repos
        .releases
        .latest_by_app_platforms("app-1", None)
        .await
        .unwrap();
    assert_eq!(latest_all.len(), 3);
    assert_eq!(latest_all[0].platform, Platform::Android);
    assert_eq!(latest_all[0].release_id, "r-and-2");
    assert_eq!(latest_all[0].channel_slug, "release");
    assert_eq!(latest_all[0].download_count, 2);
    assert_eq!(latest_all[1].platform, Platform::Ios);
    assert_eq!(latest_all[1].channel_slug, "beta");
    assert_eq!(latest_all[2].platform, Platform::Harmony);
    assert_eq!(latest_all[2].release_id, "r-hm-1");

    // latest_by_app_platforms (scoped to beta channel)
    let latest_beta = repos
        .releases
        .latest_by_app_platforms("app-1", Some("ch-beta"))
        .await
        .unwrap();
    assert_eq!(latest_beta.len(), 1);
    assert_eq!(latest_beta[0].platform, Platform::Ios);

    // Filtered list_releases
    let enabled_android = repos
        .releases
        .list_releases(
            "app-1",
            &ReleaseFilter {
                channel_id: Some("ch-rel".to_string()),
                platform: Some(Platform::Android),
                include_disabled: false,
                limit: 10,
                offset: 0,
            },
        )
        .await
        .unwrap();
    assert_eq!(enabled_android.len(), 2);
    assert_eq!(enabled_android[0].id, "r-and-2");

    let all_android = repos
        .releases
        .list_releases(
            "app-1",
            &ReleaseFilter {
                channel_id: Some("ch-rel".to_string()),
                platform: Some(Platform::Android),
                include_disabled: true,
                limit: 10,
                offset: 0,
            },
        )
        .await
        .unwrap();
    assert_eq!(all_android.len(), 3);

    // list_recent_releases (JOIN apps + channels)
    let recent = repos.releases.list_recent_releases(5).await.unwrap();
    assert_eq!(recent.len(), 5);
    assert_eq!(recent[0].app_slug, "acme");
    assert_eq!(recent[0].app_name, "App acme");
    assert_eq!(recent[0].channel_slug, "release");

    // Short links
    let primary_link = ShortLink {
        id: "sl-1".to_string(),
        code: "acme".to_string(),
        target_type: ShortLinkTargetType::App,
        app_id: "app-1".to_string(),
        channel_id: None,
        release_id: None,
        platform_filter: None,
        title: "Acme".to_string(),
        password_hash: None,
        has_password: false,
        expires_at: None,
        click_count: 0,
        is_active: true,
        created_by: Some("u-1".to_string()),
        created_at: t0,
        updated_at: t0,
    };
    let ios_link = ShortLink {
        id: "sl-2".to_string(),
        code: "acme-ios".to_string(),
        target_type: ShortLinkTargetType::Release,
        app_id: "app-1".to_string(),
        channel_id: Some("ch-beta".to_string()),
        release_id: Some("r-ios-1".to_string()),
        platform_filter: Some(Platform::Ios),
        title: "Acme iOS Beta".to_string(),
        password_hash: Some("pw-hash".to_string()),
        has_password: true,
        expires_at: Some(now + Duration::days(7)),
        click_count: 0,
        is_active: true,
        created_by: Some("u-1".to_string()),
        created_at: t1,
        updated_at: t1,
    };
    repos
        .short_links
        .insert_short_link(&ios_link)
        .await
        .unwrap();
    repos
        .short_links
        .insert_short_link(&primary_link)
        .await
        .unwrap();

    let found_primary = repos
        .short_links
        .find_primary_for_app("app-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found_primary.code, "acme");
    assert!(!found_primary.has_password);

    let fetched_ios_link = repos
        .short_links
        .find_by_code("acme-ios")
        .await
        .unwrap()
        .unwrap();
    assert!(fetched_ios_link.has_password);
    assert_eq!(fetched_ios_link.platform_filter, Some(Platform::Ios));

    repos.short_links.increment_clicks("sl-1").await.unwrap();
    assert_eq!(
        repos
            .short_links
            .find_by_id("sl-1")
            .await
            .unwrap()
            .unwrap()
            .click_count,
        1
    );
    assert_eq!(repos.short_links.list_all().await.unwrap().len(), 2);
    assert_eq!(
        repos.short_links.list_by_app("app-1").await.unwrap().len(),
        2
    );

    // update_short_link & delete_short_link
    let mut updated_ios_link = fetched_ios_link;
    updated_ios_link.title = "Acme iOS Updated".to_string();
    updated_ios_link.is_active = false;
    updated_ios_link.updated_at = Utc::now();
    repos
        .short_links
        .update_short_link(&updated_ios_link)
        .await
        .unwrap();
    let reloaded_link = repos.short_links.find_by_id("sl-2").await.unwrap().unwrap();
    assert_eq!(reloaded_link.title, "Acme iOS Updated");
    assert!(!reloaded_link.is_active);

    let temp_link = ShortLink {
        id: "sl-temp".to_string(),
        code: "temp-del".to_string(),
        target_type: ShortLinkTargetType::App,
        app_id: "app-2".to_string(),
        channel_id: None,
        release_id: None,
        platform_filter: None,
        title: "Temp".to_string(),
        password_hash: None,
        has_password: false,
        expires_at: None,
        click_count: 0,
        is_active: true,
        created_by: None,
        created_at: now,
        updated_at: now,
    };
    repos
        .short_links
        .insert_short_link(&temp_link)
        .await
        .unwrap();
    repos
        .short_links
        .delete_short_link("sl-temp")
        .await
        .unwrap();
    assert!(
        repos
            .short_links
            .find_by_id("sl-temp")
            .await
            .unwrap()
            .is_none()
    );

    // Aggregations
    let (rel_cnt, dl_sum) = repos
        .releases
        .count_and_downloads_for_app("app-1")
        .await
        .unwrap();
    assert_eq!(rel_cnt, 5);
    assert_eq!(dl_sum, 3);

    let (total_apps, total_releases, total_downloads, total_links) =
        repos.releases.platform_totals().await.unwrap();
    assert_eq!(
        (total_apps, total_releases, total_downloads, total_links),
        (2, 5, 3, 2)
    );

    // Audits
    repos
        .audits
        .insert_audit(&AuditLog {
            id: "aud-1".to_string(),
            actor_user_id: Some("u-1".to_string()),
            actor_token_id: None,
            action: "release.uploaded".to_string(),
            resource_type: "release".to_string(),
            resource_id: "r-hm-1".to_string(),
            summary: "Uploaded HarmonyOS 1.0.0".to_string(),
            ip_address: Some("10.0.0.1".to_string()),
            created_at: now,
        })
        .await
        .unwrap();
    assert_eq!(repos.audits.list_recent(10).await.unwrap().len(), 1);
}

#[tokio::test]
async fn foreign_key_cascades_and_set_null_work_strictly() {
    let db = SqliteDatabase::connect_in_memory().await.unwrap();
    let repos = db.repositories();
    let now = Utc::now();

    let u1 = sample_user("u-owner", "owner", GlobalRole::Admin);
    repos.users.insert_user(&u1).await.unwrap();
    repos
        .sessions
        .insert_session(&Session {
            id: "sess-1".to_string(),
            user_id: "u-owner".to_string(),
            token_hash: "th-1".to_string(),
            remember_me: false,
            ip_address: None,
            user_agent: None,
            expires_at: now + Duration::hours(1),
            last_seen_at: now,
            created_at: now,
        })
        .await
        .unwrap();

    let app = sample_app("app-cascade", "cascade", Some("u-owner"));
    repos.apps.insert_app(&app).await.unwrap();
    repos
        .apps
        .upsert_member(&AppMember {
            app_id: "app-cascade".to_string(),
            user_id: "u-owner".to_string(),
            role: AppRole::Owner,
            created_at: now,
        })
        .await
        .unwrap();

    let ch = sample_channel("ch-1", "app-cascade", "release", true);
    repos.channels.insert_channel(&ch).await.unwrap();

    let rel = sample_release(
        "rel-1",
        "app-cascade",
        "ch-1",
        Platform::Android,
        1,
        "1.0.0",
        Some("u-owner"),
        now,
    );
    repos.releases.insert_release(&rel).await.unwrap();

    let link = ShortLink {
        id: "sl-rel".to_string(),
        code: "cas-rel".to_string(),
        target_type: ShortLinkTargetType::Release,
        app_id: "app-cascade".to_string(),
        channel_id: Some("ch-1".to_string()),
        release_id: Some("rel-1".to_string()),
        platform_filter: None,
        title: "Cascade Release".to_string(),
        password_hash: None,
        has_password: false,
        expires_at: None,
        click_count: 0,
        is_active: true,
        created_by: Some("u-owner".to_string()),
        created_at: now,
        updated_at: now,
    };
    repos.short_links.insert_short_link(&link).await.unwrap();

    // 1. Deleting release sets short_links.release_id to NULL (ON DELETE SET NULL)
    repos.releases.delete_release("rel-1").await.unwrap();
    let link_after_rel_del = repos
        .short_links
        .find_by_id("sl-rel")
        .await
        .unwrap()
        .unwrap();
    assert!(link_after_rel_del.release_id.is_none());
    assert_eq!(link_after_rel_del.channel_id.as_deref(), Some("ch-1"));

    // 2. Deleting channel sets short_links.channel_id to NULL
    repos.channels.delete_channel("ch-1").await.unwrap();
    let link_after_ch_del = repos
        .short_links
        .find_by_id("sl-rel")
        .await
        .unwrap()
        .unwrap();
    assert!(link_after_ch_del.channel_id.is_none());

    // 3. Deleting user cascades sessions & app_members, sets apps.created_by & short_links.created_by NULL
    sqlx::query("DELETE FROM users WHERE id = 'u-owner'")
        .execute(db.pool())
        .await
        .unwrap();
    assert!(
        repos
            .sessions
            .list_user_sessions("u-owner")
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        repos
            .apps
            .list_members("app-cascade")
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        repos
            .apps
            .find_by_id("app-cascade")
            .await
            .unwrap()
            .unwrap()
            .created_by
            .is_none()
    );
    assert!(
        repos
            .short_links
            .find_by_id("sl-rel")
            .await
            .unwrap()
            .unwrap()
            .created_by
            .is_none()
    );

    // 4. Deleting app cascades remaining short_links
    repos.apps.delete_app("app-cascade").await.unwrap();
    assert!(
        repos
            .short_links
            .find_by_id("sl-rel")
            .await
            .unwrap()
            .is_none()
    );
}
