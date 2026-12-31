use super::*;
use crate::source::SourceProfile;

#[test]
fn healthy_uniform_lists_are_quiet_and_unavailable_rows_keep_an_explanation() {
    let owner = SourceId::new(ProviderKind::WebDav, "deleted-profile-id");
    let config = Config::default();
    assert!(SourceBadge::for_row(&config, Some(&owner), false, None).is_none());
    let badge =
        SourceBadge::for_row(&config, Some(&owner), false, Some(SourceIssue::Removed)).unwrap();
    assert!(badge.description.contains("WebDAV"));
    assert!(badge
        .description
        .contains(SourceIssue::Removed.message().as_ref()));
    assert!(!badge.description.contains(&owner.profile_id));
}

#[test]
fn equal_profile_names_are_distinct_without_exposing_ids_or_credentials() {
    let mut config = Config::default();
    for id in ["private-id-1", "private-id-2"] {
        config.servers.push(ServerProfile {
            id: id.into(),
            name: "Home".into(),
            username: "listener".into(),
            url: "https://example.org/path".into(),
            ..Default::default()
        });
    }
    let names = config
        .servers
        .iter()
        .map(|server| {
            let id = SourceId::new(ProviderKind::OpenSubsonic, &server.id);
            let badge = SourceBadge::for_row(&config, Some(&id), true, None).unwrap();
            assert!(badge.description.contains("Navidrome"));
            for private in ["private-id", "listener", "/path"] {
                assert!(!badge.description.contains(private));
            }
            badge.title
        })
        .collect::<Vec<_>>();
    assert_ne!(names[0], names[1]);
    assert!(names.iter().all(|name| name.contains("Home")));
}

#[test]
fn provider_icons_and_tooltips_survive_shared_profile_ids() {
    let config = Config {
        sources: vec![
            SourceProfile::LocalFolder {
                id: "same".into(),
                name: "Library".into(),
                roots: vec![],
            },
            SourceProfile::WebDav {
                id: "same".into(),
                name: String::new(),
                base_url: "https://listener@example.org:8443/private?key=value".into(),
                root_path: "/".into(),
                username: String::new(),
                password: String::new(),
                password_in_keyring: false,
            },
            SourceProfile::Bilibili {
                id: "same".into(),
                name: "Library".into(),
                account_id: None,
                credential_key: None,
                proxy: None,
            },
        ],
        ..Default::default()
    };
    let badge = |kind| {
        SourceBadge::for_row(&config, Some(&SourceId::new(kind, "same")), true, None).unwrap()
    };
    assert!(matches!(
        badge(ProviderKind::LocalFolder).icon,
        AppIcon::Folder
    ));
    let video = badge(ProviderKind::Bilibili);
    assert!(matches!(video.icon, AppIcon::Video));
    assert_eq!(video.description.as_ref(), "Bilibili · Library");
    let web = badge(ProviderKind::WebDav);
    assert!(matches!(web.icon, AppIcon::Cloud));
    assert_eq!(web.description.as_ref(), "WebDAV · example.org:8443");
}
