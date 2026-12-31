use super::*;
use crate::models::network::{SourceConnection, SourceProxy};
use crate::offline::OfflineTrackStatus::{Downloading, NotPinned, Ready};

fn song(provider: ProviderKind) -> Song {
    Song {
        source: Some(SourceId::new(provider, "same")),
        id: "42".into(),
        ..Default::default()
    }
}

#[test]
fn inactive_sources_work_but_colliding_ids_and_missing_routes_do_not() {
    let song = song(ProviderKind::OpenSubsonic);
    let mut config = Config {
        active_source: Some(SourceId::new(ProviderKind::WebDav, "same")),
        ..Default::default()
    };
    let check = |config: &Config| source_issue(config, &HashMap::new(), &song, NotPinned);
    assert_eq!(check(&config), Some(SourceIssue::Removed));
    config.servers.push(ServerProfile {
        id: "same".into(),
        ..Default::default()
    });
    assert_eq!(check(&config), Some(SourceIssue::Unconfigured));
    config.servers[0].username = "listener".into();
    config.servers[0].url = "https://example.org".into();
    assert_eq!(check(&config), None);
    config.network.source_proxies.push(SourceProxy {
        source: song.source.clone().unwrap(),
        connection: SourceConnection::Proxy("deleted".into()),
    });
    assert_eq!(check(&config), Some(SourceIssue::MissingProxy));
}

#[test]
fn offline_checks_apply_to_the_track_owner_not_the_active_library() {
    let config = Config {
        offline_mode: true,
        active_source: Some(SourceId::new(ProviderKind::LocalFolder, "same")),
        sources: vec![
            SourceProfile::LocalFolder {
                id: "same".into(),
                name: "Disk".into(),
                roots: vec!["music".into()],
            },
            SourceProfile::WebDav {
                id: "same".into(),
                name: "Cloud".into(),
                base_url: "https://example.org".into(),
                root_path: "/".into(),
                username: String::new(),
                password: String::new(),
                password_in_keyring: false,
            },
        ],
        ..Default::default()
    };
    let check =
        |provider, offline| source_issue(&config, &HashMap::new(), &song(provider), offline);
    assert_eq!(check(ProviderKind::LocalFolder, NotPinned), None);
    assert_eq!(check(ProviderKind::WebDav, Ready), None);
    assert_eq!(
        check(ProviderKind::WebDav, NotPinned),
        Some(SourceIssue::NotDownloaded)
    );
    assert_eq!(
        check(ProviderKind::WebDav, Downloading),
        Some(SourceIssue::NotDownloaded)
    );
    assert_eq!(
        check(ProviderKind::OpenSubsonic, Ready),
        Some(SourceIssue::Removed)
    );
}

#[test]
fn standalone_imports_are_not_deleted_profiles_and_require_a_path() {
    let mut song = song(ProviderKind::LocalFolder);
    song.source = Some(crate::local_playlists::external_files_source_id());
    let check = |track: &Song| source_issue(&Config::default(), &HashMap::new(), track, NotPinned);
    assert_eq!(check(&song), Some(SourceIssue::MissingPath));
    song.path = Some("/music/track.flac".into());
    assert_eq!(check(&song), None);
    song.source = Some(SourceId::new(ProviderKind::LocalFolder, "removed"));
    assert_eq!(check(&song), Some(SourceIssue::Removed));
}

#[test]
fn bilibili_account_readiness_distinguishes_checking_failure_and_removal() {
    let song = song(ProviderKind::Bilibili);
    let config = Config {
        sources: vec![SourceProfile::Bilibili {
            id: "same".into(),
            name: "Video".into(),
            account_id: Some(123),
            credential_key: None,
            proxy: None,
        }],
        ..Default::default()
    };
    let id = song.source.as_ref().unwrap();
    let check = |account| configured(&config, id, account, &song).err();
    assert_eq!(check(None), Some(SourceIssue::SignIn));
    assert_eq!(
        check(Some(&AccountStatus::Checking { request: 1 })),
        Some(SourceIssue::Checking)
    );
    assert_eq!(
        check(Some(&AccountStatus::Failed(LoginError::Config))),
        Some(SourceIssue::Account(LoginError::Config))
    );
    assert_eq!(
        check(Some(&AccountStatus::Removing)),
        Some(SourceIssue::Removing)
    );
}

#[test]
fn local_and_webdav_profiles_distinguish_missing_configuration_from_removed_owners() {
    let mut config = Config::default();
    let local = song(ProviderKind::LocalFolder);
    let web = song(ProviderKind::WebDav);
    config.sources.push(SourceProfile::LocalFolder {
        id: "same".into(),
        name: "Empty".into(),
        roots: vec![],
    });
    let accounts = HashMap::new();
    assert_eq!(
        source_issue(&config, &accounts, &local, NotPinned),
        Some(SourceIssue::NoFolders)
    );
    assert_eq!(
        source_issue(&config, &accounts, &web, NotPinned),
        Some(SourceIssue::Removed)
    );
    config.sources.push(SourceProfile::WebDav {
        id: "same".into(),
        name: "Documents".into(),
        base_url: "file:///music".into(),
        root_path: "/".into(),
        username: String::new(),
        password: String::new(),
        password_in_keyring: false,
    });
    assert_eq!(
        source_issue(&config, &accounts, &web, NotPinned),
        Some(SourceIssue::Unconfigured)
    );
}
