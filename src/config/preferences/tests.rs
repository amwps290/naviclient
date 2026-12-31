use super::*;

#[test]
fn loading_clamps_equalizer_gains_without_losing_other_config_data() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    let mut saved = Config {
        server_url: "https://music.example".into(),
        username: "listener".into(),
        password: "secret".into(),
        volume: 0.42,
        ..Default::default()
    };
    saved.equalizer.enabled = true;
    saved.equalizer.gains_db = [-24.0, -12.0, -3.5, 0.0, 4.25, 12.0, 24.0, 1.0, 2.0, 3.0];
    fs::write(&path, serde_json::to_string(&saved).unwrap()).unwrap();
    let restored = read_config_at(&path);
    assert!(restored.equalizer.enabled);
    assert_eq!(
        restored.equalizer.gains_db,
        [-12.0, -12.0, -3.5, 0.0, 4.25, 12.0, 12.0, 1.0, 2.0, 3.0]
    );
    assert_eq!(restored.server_url, saved.server_url);
    assert_eq!(restored.username, saved.username);
    assert_eq!(restored.password, saved.password);
    assert_eq!(restored.volume, saved.volume);
    assert!(restored.active_profile().unwrap().is_configured());
}

#[test]
fn missing_invalid_and_unreadable_settings_restore_a_usable_default_profile() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    let mut expected = Config::default();
    expected.sync_active_profile();
    assert_eq!(
        serde_json::to_value(read_config_at(&path)).unwrap(),
        serde_json::to_value(&expected).unwrap()
    );
    for text in ["{broken", "[]", "null", r#"{"server_url":false}"#] {
        fs::write(&path, text).unwrap();
        let restored = read_config_at(&path);
        assert_eq!(
            serde_json::to_value(restored).unwrap(),
            serde_json::to_value(&expected).unwrap()
        );
    }
    assert_eq!(
        serde_json::to_value(read_config_at(dir.path())).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
}

#[test]
fn legacy_global_settings_upgrade_playback_modes_and_normalize_volume() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    for (volume, normalized) in [(-1.0, 0.0), (2.0, 1.0)] {
        let value = serde_json::json!({
            "server_url": "https://music.example",
            "username": "listener",
            "password": "secret",
            "playback_mode": "repeat_one",
            "volume": volume,
        });
        fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        let restored = read_config_at(&path);
        assert_eq!(restored.volume, normalized);
        assert_eq!(
            restored.playback_modes.repeat,
            crate::models::RepeatMode::One
        );
        assert!(!restored.playback_modes.shuffle);
        assert_eq!(restored.active_profile().unwrap().username, "listener");
        assert_eq!(restored.password, "secret");
    }
}

#[test]
fn bilibili_only_settings_load_without_creating_a_subsonic_server() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    fs::write(
        &path,
        r#"{"sources":[{"provider":"bilibili","id":"bili-account","credential_key":"credential-store/bili-account"}]}"#,
    ).unwrap();
    let restored = read_config_at(&path);
    assert!(restored.servers.is_empty());
    assert!(restored.active_profile().is_none());
    assert_eq!(
        restored.active_source,
        Some(crate::source::SourceId::new(
            crate::source::ProviderKind::Bilibili,
            "bili-account"
        ))
    );
    let json = serde_json::to_value(&restored).unwrap();
    assert_eq!(
        json["sources"][0]["credential_key"],
        "credential-store/bili-account"
    );
    assert!(json["sources"][0].get("password").is_none());
    assert!(json["sources"][0].get("cookie").is_none());
    super::super::json::write_json_atomic(&path, &restored, "config").unwrap();
    assert_eq!(serde_json::to_value(read_config_at(&path)).unwrap(), json);
}

#[test]
fn lyrics_settings_upgrade_disabled_and_survive_reload() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("config.json");
    fs::write(&path, r#"{"show_lyrics_translation":false}"#).unwrap();
    let mut config = read_config_at(&path);
    assert!(!config.lyrics.enabled);
    assert_eq!(
        config.lyrics.sources,
        [crate::lyrics::provider::ProviderId::Lrclib]
    );
    assert_eq!(
        config.lyrics.policy,
        crate::lyrics::LyricsPolicy::SourceFirst
    );
    assert_eq!(
        config.lyrics.connection,
        crate::models::network::SourceConnection::System
    );
    assert!(!config.show_lyrics_translation);
    config.lyrics.enabled = true;
    config.lyrics.policy = crate::lyrics::LyricsPolicy::Manual;
    config.lyrics.sources = vec![
        crate::lyrics::provider::ProviderId::Kugou,
        crate::lyrics::provider::ProviderId::Netease,
    ];
    config.lyrics.connection = crate::models::network::SourceConnection::Direct;
    super::super::json::write_json_atomic(&path, &config, "config").unwrap();
    let restored = read_config_at(&path);
    assert_eq!(restored.lyrics, config.lyrics);
    assert!(!restored.show_lyrics_translation);
}

#[test]
fn restoring_recent_searches_keeps_order_deduplicates_and_bounds_history() {
    let mut config = Config::default();
    config.sync_active_profile();
    let owner = config.active_source.clone().unwrap();
    config.recent_searches = vec![
        "  first  ".into(),
        "".into(),
        "SECOND".into(),
        "first".into(),
        "third".into(),
        "fourth".into(),
        "fifth".into(),
        "sixth".into(),
        "seventh".into(),
        "eighth".into(),
        "ninth".into(),
    ];
    config.migrate_recent_searches();
    assert_eq!(
        config.searches_for(&owner),
        ["first", "SECOND", "third", "fourth", "fifth", "sixth", "seventh", "eighth"]
    );
}

#[test]
fn legacy_searches_migrate_once_to_the_browsed_library_and_reload_independently() {
    use crate::models::ServerProfile;
    use crate::source::{ProviderKind, SourceId};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    let a = ServerProfile::new("https://a.example", "alice", "");
    let b = ServerProfile::new("https://b.example", "bob", "");
    let first = SourceId::new(ProviderKind::OpenSubsonic, &a.id);
    let other = SourceId::new(ProviderKind::OpenSubsonic, &b.id);
    fs::write(
        &path,
        serde_json::to_vec(&serde_json::json!({
            "servers": [a, b], "active_source": first, "playback_source": other,
            "recent_searches": ["  Jazz ", "JAZZ", "古典"]
        }))
        .unwrap(),
    )
    .unwrap();
    let mut config = read_config_at(&path);
    assert_eq!(config.searches_for(&first), ["Jazz", "古典"]);
    assert!(config.recent_searches.is_empty());
    assert!(config.switch_source(&other));
    assert!(config.searches_for(&other).is_empty());
    assert!(config.remember_search(&other, " Blues "));
    assert!(!config.remember_search(&other, "Blues"));
    write_json_atomic(&path, &config, "config").unwrap();
    let mut restored = read_config_at(&path);
    assert_eq!(restored.active_source.as_ref(), Some(&other));
    assert_eq!(restored.searches_for(&other), ["Blues"]);
    assert!(restored.switch_source(&first));
    assert_eq!(restored.searches_for(&first), ["Jazz", "古典"]);
    assert!(restored.clear_searches_for(&first));
    assert!(!restored.clear_searches_for(&first));
    write_json_atomic(&path, &restored, "config").unwrap();
    let restored = read_config_at(&path);
    assert!(restored.searches_for(&first).is_empty());
    assert_eq!(restored.searches_for(&other), ["Blues"]);
}

#[test]
fn history_namespaces_include_provider_and_bad_entries_do_not_reset_preferences() {
    use crate::source::{ProviderKind, SourceId};
    let local = SourceId::new(ProviderKind::LocalFolder, "same");
    let dav = SourceId::new(ProviderKind::WebDav, "same");
    let video = SourceId::new(ProviderKind::Bilibili, "same");
    let mut config = Config {
        volume: 0.42,
        ..Default::default()
    };
    for i in 0..12 {
        assert!(config.remember_search(&local, &format!("Item {i}")));
    }
    assert!(!config.remember_search(&local, "   "));
    assert!(config.remember_search(&local, "item 8"));
    assert!(config.remember_search(&dav, "NAS"));
    assert!(!config.remember_search(&video, "video"));
    let mut json = serde_json::to_value(&config).unwrap();
    json["recent_searches_by_source"]["damaged"] = serde_json::json!([false]);
    let restored: Config = serde_json::from_value(json).unwrap();
    assert_eq!(restored.volume, 0.42);
    assert_eq!(
        restored.searches_for(&local),
        ["item 8", "Item 11", "Item 10", "Item 9", "Item 7", "Item 6", "Item 5", "Item 4"]
    );
    assert_eq!(restored.searches_for(&dav), ["NAS"]);
    assert!(restored.searches_for(&video).is_empty());
    let backup = crate::backup::sanitize_config_for_backup(&restored);
    assert!(backup.searches_for(&local).is_empty());
    assert!(backup.searches_for(&dav).is_empty());
}

#[test]
fn video_search_does_not_receive_or_duplicate_legacy_library_history() {
    use crate::models::ServerProfile;
    use crate::source::{ProviderKind, SourceId, SourceProfile};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    let server = ServerProfile::new("https://music.example", "user", "");
    let library = SourceId::new(ProviderKind::OpenSubsonic, &server.id);
    let video = SourceId::new(ProviderKind::Bilibili, "video");
    let config = Config {
        active_source: Some(video.clone()),
        servers: vec![server],
        sources: vec![SourceProfile::Bilibili {
            id: "video".into(),
            name: "Video".into(),
            account_id: None,
            credential_key: None,
            proxy: None,
        }],
        recent_searches: vec!["旧搜索".into()],
        ..Default::default()
    };
    write_json_atomic(&path, &config, "config").unwrap();
    let mut loaded = read_config_at(&path);
    assert!(loaded.searches_for(&video).is_empty());
    assert_eq!(loaded.searches_for(&library), ["旧搜索"]);
    assert!(loaded.recent_searches.is_empty());
    loaded.remember_search(&library, "new");
    loaded.recent_searches = vec!["do not overwrite newer records".into()];
    loaded.migrate_recent_searches();
    assert_eq!(loaded.searches_for(&library), ["new", "旧搜索"]);
}

#[test]
fn song_list_density_is_backward_compatible_and_round_trips() {
    use crate::models::SongListDensity;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    for text in [
        r#"{"volume":0.25}"#,
        r#"{"volume":0.25,"song_list_density":"future"}"#,
    ] {
        fs::write(&path, text).unwrap();
        let config = read_config_at(&path);
        assert_eq!(config.song_list_density, SongListDensity::Standard);
        assert_eq!(config.volume, 0.25);
    }
    for density in SongListDensity::ALL {
        let config = Config {
            song_list_density: density,
            ..Config::default()
        };
        write_json_atomic(&path, &config, "config").unwrap();
        assert_eq!(read_config_at(&path).song_list_density, density);
    }
}
