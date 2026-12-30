use super::*;
use crate::models::{LyricLine, Lyrics};

const VIEWS: [View; 14] = [
    View::Home,
    View::Favorites,
    View::Artists,
    View::Albums,
    View::Genres,
    View::GenreDetail,
    View::Playlists,
    View::Insights,
    View::Search,
    View::ArtistDetail,
    View::AlbumDetail,
    View::PlaylistDetail,
    View::LocalPlaylistDetail,
    View::NowPlaying,
];

fn set_follow(state: &mut AppState) {
    state.lyrics.active_index = Some(2);
    state.lyrics.scroll_target = Some(px(-120.0));
}

fn assert_follow(state: &AppState, reset: bool) {
    assert_eq!(state.lyrics.active_index, (!reset).then_some(2));
    assert_eq!(state.lyrics.scroll_target, (!reset).then_some(px(-120.0)));
}

fn lyrics() -> Lyrics {
    Lyrics {
        lines: vec![LyricLine {
            text: "cached lyrics".into(),
            start_ms: Some(0),
            translation: None,
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn browsing_navigation_closes_only_settings_and_preserves_drawer_selection_and_follow() {
    for view in VIEWS {
        let mut state = AppState {
            view: View::NowPlaying,
            view_before_now_playing: View::AlbumDetail,
            queue_drawer_open: true,
            queue_drawer_tab: QueueDrawerTab::History,
            ..Default::default()
        };
        state.settings.open = true;
        state.settings.section = SettingsSection::Shortcuts;
        let recording = ShortcutRecording::Global(ShortcutAction::TogglePlayback);
        state.settings.start_recording(recording);
        state.song_selection.toggle(SongScope::History, 1, 3);
        let selection = state.song_selection.clone();
        set_follow(&mut state);

        state.navigate_to(view);

        assert_eq!(state.view, view);
        assert!(!state.settings.open);
        assert_eq!(state.settings.section, SettingsSection::Shortcuts);
        assert_eq!(state.settings.recording(), Some(recording));
        assert!(state.queue_drawer_open);
        assert_eq!(state.queue_drawer_tab, QueueDrawerTab::History);
        assert_eq!(state.song_selection, selection);
        assert_eq!(state.view_before_now_playing, View::AlbumDetail);
        assert_follow(&state, false);
    }
}

#[test]
fn repeated_now_playing_entry_retains_the_original_return_page_and_pending_lyrics() {
    for view in VIEWS {
        let mut state = AppState {
            view,
            view_before_now_playing: View::Search,
            queue_drawer_open: true,
            ..Default::default()
        };
        let mut requests = LibraryRequests::default();
        let request = state
            .lyrics
            .begin(
                &crate::source::MediaKey::new(
                    crate::source::SourceId::new(
                        crate::source::ProviderKind::OpenSubsonic,
                        "fixture",
                    ),
                    "song",
                ),
                &mut requests,
            )
            .unwrap();
        let expected_return = if view == View::NowPlaying {
            View::Search
        } else {
            view
        };
        state.song_selection.toggle(SongScope::Queue, 2, 3);
        let selection = state.song_selection.clone();

        for _ in 0..3 {
            state.settings.open = true;
            set_follow(&mut state);
            state.open_now_playing();
            assert_eq!(state.view, View::NowPlaying);
            assert_eq!(state.view_before_now_playing, expected_return);
            assert!(!state.settings.open);
            assert!(state.queue_drawer_open);
            assert_eq!(state.song_selection, selection);
            assert!(state.lyrics.loading());
            assert_follow(&state, true);
        }

        state.leave_now_playing();
        assert_eq!(state.view, expected_return);
        assert!(state.lyrics.complete(request, Ok(lyrics())));
        assert_eq!(state.lyrics.lyrics(), Some(&lyrics()));
    }
}

#[test]
fn leaving_now_playing_restores_each_page_without_closing_settings_or_the_drawer() {
    for return_view in VIEWS {
        let mut state = AppState {
            view: View::NowPlaying,
            view_before_now_playing: return_view,
            queue_drawer_open: true,
            queue_drawer_tab: QueueDrawerTab::History,
            ..Default::default()
        };
        state.settings.open = true;
        state.song_selection.toggle(SongScope::History, 1, 3);
        let selection = state.song_selection.clone();
        set_follow(&mut state);

        state.leave_now_playing();

        assert_eq!(state.view, return_view);
        assert_eq!(state.view_before_now_playing, return_view);
        assert!(state.settings.open);
        assert!(state.queue_drawer_open);
        assert_eq!(state.queue_drawer_tab, QueueDrawerTab::History);
        assert_eq!(state.song_selection, selection);
        assert_follow(&state, true);
    }
}

#[test]
fn escape_closes_exactly_one_layer_for_every_view_scope_and_overlay_combination() {
    for view in VIEWS {
        for scope in SongScope::ALL {
            for mask in 0..8 {
                let selected = mask & 1 != 0;
                let settings = mask & 2 != 0;
                let drawer = mask & 4 != 0;
                let mut state = AppState {
                    view,
                    view_before_now_playing: View::GenreDetail,
                    queue_drawer_open: drawer,
                    queue_drawer_tab: QueueDrawerTab::History,
                    ..Default::default()
                };
                state.settings.open = settings;
                state.song_selection.select(scope, 1, 3);
                if selected {
                    state.song_selection.toggle(scope, 1, 3);
                }
                set_follow(&mut state);

                state.step_back(BackIntent::Escape, 0.0);

                let navigating = !selected && !settings && !drawer;
                let expected_view = if navigating {
                    match view {
                        View::ArtistDetail => View::Artists,
                        View::AlbumDetail => View::Albums,
                        View::GenreDetail => View::Genres,
                        View::PlaylistDetail | View::LocalPlaylistDetail => View::Playlists,
                        View::NowPlaying => View::GenreDetail,
                        _ => view,
                    }
                } else {
                    view
                };
                assert_eq!(state.view, expected_view, "{view:?}, {scope:?}, {mask}");
                assert_eq!(state.settings.open, settings && selected);
                assert_eq!(state.queue_drawer_open, drawer && (selected || settings));
                assert!(state.song_selection.multi().is_none());
                assert_eq!(state.song_selection.cursor(), Some((scope, 1)));
                assert_eq!(state.view_before_now_playing, View::GenreDetail);
                assert_eq!(state.queue_drawer_tab, QueueDrawerTab::History);
                assert_follow(&state, navigating && view == View::NowPlaying);
            }
        }
    }
}

#[test]
fn successive_escape_events_unwind_selection_settings_drawer_player_and_detail_page() {
    let mut state = AppState {
        view: View::NowPlaying,
        view_before_now_playing: View::AlbumDetail,
        queue_drawer_open: true,
        ..Default::default()
    };
    state.settings.open = true;
    state.song_selection.toggle(SongScope::Queue, 1, 3);
    set_follow(&mut state);

    for (view, settings, drawer, reset_follow) in [
        (View::NowPlaying, true, true, false),
        (View::NowPlaying, false, true, false),
        (View::NowPlaying, false, false, false),
        (View::AlbumDetail, false, false, true),
        (View::Albums, false, false, true),
        (View::Albums, false, false, true),
    ] {
        state.step_back(BackIntent::Escape, 0.0);
        assert_eq!(state.view, view);
        assert_eq!(state.settings.open, settings);
        assert_eq!(state.queue_drawer_open, drawer);
        assert!(state.song_selection.multi().is_none());
        assert_eq!(state.song_selection.cursor(), Some((SongScope::Queue, 1)));
        assert_follow(&state, reset_follow);
    }
}

#[test]
fn now_playing_transitions_reset_follow_without_discarding_cached_lyrics_or_errors() {
    for succeeded in [false, true] {
        let mut state = AppState::default();
        let mut requests = LibraryRequests::default();
        let request = state
            .lyrics
            .begin(
                &crate::source::MediaKey::new(
                    crate::source::SourceId::new(
                        crate::source::ProviderKind::OpenSubsonic,
                        "fixture",
                    ),
                    "song",
                ),
                &mut requests,
            )
            .unwrap();
        assert!(state.lyrics.complete(
            request,
            if succeeded {
                Ok(lyrics())
            } else {
                Err("offline".into())
            },
        ));

        for step in 0..3 {
            set_follow(&mut state);
            match step {
                0 => state.open_now_playing(),
                1 => state.leave_now_playing(),
                _ => {
                    state.open_now_playing();
                    set_follow(&mut state);
                    state.step_back(BackIntent::Escape, 0.0);
                }
            }
            assert_follow(&state, true);
            assert!(!state.lyrics.loading());
            if succeeded {
                assert_eq!(state.lyrics.lyrics(), Some(&lyrics()));
                assert!(state.lyrics.error().is_none());
            } else {
                assert!(state.lyrics.lyrics().is_none());
                assert_eq!(state.lyrics.error(), Some("offline"));
            }
        }
    }
}

#[test]
fn back_and_escape_from_a_detail_return_to_the_recorded_search_with_forward_history() {
    for intent in [BackIntent::Back, BackIntent::Escape] {
        let mut state = AppState::default();
        state.enter_top_level(View::Search, Some(-32.0));
        state.nav_history.push(
            NavLocation::album(Album {
                id: "album".into(),
                ..Default::default()
            }),
            -172.0,
        );
        state.navigate_to(View::AlbumDetail);
        let target = state.step_back(intent, -51.0).unwrap();
        assert_eq!(target.location, NavLocation::Search);
        assert_eq!(target.scroll_y, -172.0);
        state.enter_top_level(View::Search, None);
        assert!(state.can_go_forward());
        assert!(state.step_back(BackIntent::Escape, 0.).is_none());
        let forward = state.nav_history.go_forward(-91.0).unwrap();
        assert!(matches!(forward.location, NavLocation::AlbumDetail { id, .. } if id == "album"));
        assert_eq!(forward.scroll_y, -51.0);
    }
}

#[test]
fn back_unwinds_settings_drawer_and_now_playing_before_using_page_history() {
    let mut state = AppState::default();
    state.nav_history.push(NavLocation::Search, -44.0);
    state.navigate_to(View::Search);
    state.open_now_playing();
    state.queue_drawer_open = true;
    state.settings.open = true;
    for (drawer, view) in [
        (true, View::NowPlaying),
        (false, View::NowPlaying),
        (false, View::Search),
    ] {
        assert!(state.can_go_back());
        assert!(state.step_back(BackIntent::Back, -999.).is_none());
        assert!(!state.settings.open);
        assert_eq!(state.queue_drawer_open, drawer);
        assert_eq!(state.view, view);
        assert!(state.nav_history.can_go_back());
    }
    let target = state.step_back(BackIntent::Back, -32.).unwrap();
    assert_eq!(target.location, NavLocation::Home);
    assert_eq!(target.scroll_y, -44.0);
    assert!(state.can_go_forward());
    state.settings.open = true;
    assert!(!state.can_go_forward());
}

#[test]
fn global_search_dismisses_the_drawer_and_records_exactly_one_return_target() {
    let mut state = AppState::default();
    state.enter_top_level(View::Artists, Some(0.));
    state.queue_drawer_open = true;
    state.song_selection.toggle(SongScope::Queue, 0, 1);
    assert_eq!(state.shortcut_search_target(false), SearchTarget::Global);
    state.enter_top_level(View::Search, Some(-87.));
    assert!(!state.queue_drawer_open);
    assert!(state.song_selection.multi().is_none());
    state.enter_top_level(View::Search, Some(-12.));
    let entry = state.step_back(BackIntent::Back, -16.).unwrap();
    assert_eq!(entry.location, NavLocation::Artists);
    assert_eq!(entry.scroll_y, -87.);
    state.enter_top_level(View::Artists, None);
    let forward = state.nav_history.go_forward(0.).unwrap();
    assert_eq!(forward.location, NavLocation::Search);
    assert_eq!(forward.scroll_y, -16.);
}

#[test]
fn search_shortcut_respects_settings_playlists_and_bilibili_folder_context() {
    let mut state = AppState::default();
    for (view, bilibili, expected) in [
        (View::Playlists, true, SearchTarget::FavoriteFolders),
        (View::Playlists, false, SearchTarget::Global),
        (View::PlaylistDetail, false, SearchTarget::Playlist),
        (View::PlaylistDetail, true, SearchTarget::Playlist),
        (View::Home, true, SearchTarget::Global),
    ] {
        state.view = view;
        state.settings.open = false;
        assert_eq!(state.shortcut_search_target(bilibili), expected);
        state.settings.open = true;
        assert_eq!(
            state.shortcut_search_target(bilibili),
            SearchTarget::Settings
        );
    }
}
