use super::*;
use crate::app::songs::sort::SongSortColumn;

fn songs(titles: &[&str]) -> Vec<Song> {
    titles
        .iter()
        .map(|title| Song {
            id: "duplicate".into(),
            title: title.to_string(),
            ..Default::default()
        })
        .collect()
}

fn visible(state: &AppState) -> Vec<&str> {
    state
        .songs_for_scope(SongScope::LocalPlaylist)
        .unwrap()
        .iter()
        .map(|song| song.title.as_str())
        .collect()
}

#[test]
fn sorted_and_stale_drops_do_not_change_persisted_occurrences() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = LocalPlaylistStore::open(dir.path().to_owned());
    let first = store.create("First", songs(&["C", "A", "B"])).unwrap();
    let second = store.create("Second", songs(&["X", "Z", "Y"])).unwrap();
    let mut state = AppState::default();
    state.set_active_local_playlist(Some(first));
    let captured = state.reorderable_local_playlist_id().unwrap().to_owned();
    let persisted = || {
        let reopened = LocalPlaylistStore::open(dir.path().to_owned());
        reopened
            .get(&captured)
            .unwrap()
            .songs
            .iter()
            .map(|song| song.title.clone())
            .collect::<Vec<_>>()
    };
    let scope = SongScope::LocalPlaylist;
    for order in [["A", "B", "C"], ["C", "B", "A"]] {
        state.toggle_song_sort(scope, SongSortColumn::Title);
        assert_eq!(visible(&state), order);
        assert_eq!(state.reorderable_local_playlist_id(), None);
        state
            .reorder_local_playlist(&mut store, &captured, 0, 2)
            .unwrap();
        assert_eq!(persisted(), ["C", "A", "B"]);
    }
    state.toggle_song_sort(scope, SongSortColumn::Title);
    state.set_active_local_playlist(Some(second));
    state
        .reorder_local_playlist(&mut store, &captured, 0, 2)
        .unwrap();
    assert_eq!(persisted(), ["C", "A", "B"]);
    assert_eq!(visible(&state), ["X", "Z", "Y"]);
    state.set_active_local_playlist(store.get(&captured).cloned());
    state
        .reorder_local_playlist(&mut store, &captured, 0, 2)
        .unwrap();
    assert_eq!(persisted(), ["A", "B", "C"]);
    assert_eq!(visible(&state), ["A", "B", "C"]);
}

#[test]
fn sorted_projection_uses_new_data_after_switching_or_removing_songs() {
    let mut state = AppState::default();
    let playlist = |titles: &[&str]| LocalPlaylist {
        songs: songs(titles),
        ..Default::default()
    };
    state.set_active_local_playlist(Some(playlist(&["C", "A", "B"])));
    state.toggle_song_sort(SongScope::LocalPlaylist, SongSortColumn::Title);
    state.set_active_local_playlist(Some(playlist(&["X", "Z", "Y"])));
    assert_eq!(visible(&state), ["X", "Y", "Z"]);
    state.set_active_local_playlist(Some(playlist(&["Z", "Y"])));
    assert_eq!(visible(&state), ["Y", "Z"]);
}

#[test]
fn removed_sources_stay_in_their_sorted_rows_and_in_the_saved_playlist() {
    use crate::app::playback::availability::{source_issue, SourceIssue};
    use crate::source::{ProviderKind, SourceId};
    let dir = tempfile::tempdir().unwrap();
    let mut store = LocalPlaylistStore::open(dir.path().to_owned());
    let a = SourceId::new(ProviderKind::OpenSubsonic, "same");
    let b = SourceId::new(ProviderKind::WebDav, "same");
    let mut tracks = songs(&["C", "A", "B"]);
    for (song, owner) in tracks.iter_mut().zip([&a, &b, &a]) {
        song.source = Some(owner.clone());
    }
    let playlist = store.create("Mixed", tracks).unwrap();
    let id = playlist.id.clone();
    let scope = SongScope::LocalPlaylist;
    let mut state = AppState::default();
    state.set_active_local_playlist(Some(playlist));
    assert!(state.mixed_song_list(scope));
    state.toggle_song_sort(scope, SongSortColumn::Title);
    let projected = state.songs_for_scope(scope).unwrap();
    assert_eq!(projected.original_index(0), Some(1));
    assert_eq!(projected[0].source.as_ref(), Some(&b));
    let config = Config {
        servers: vec![ServerProfile {
            id: "same".into(),
            url: "https://example.org".into(),
            username: "listener".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let check = |song| {
        source_issue(
            &config,
            &HashMap::new(),
            song,
            crate::offline::OfflineTrackStatus::NotPinned,
        )
    };
    assert_eq!(check(&projected[0]), Some(SourceIssue::Removed));
    assert_eq!(check(&projected[1]), None);
    let reopened = LocalPlaylistStore::open(dir.path().to_owned());
    let saved = reopened.get(&id).unwrap();
    assert_eq!(
        saved
            .songs
            .iter()
            .map(|s| s.source.as_ref().unwrap())
            .collect::<Vec<_>>(),
        [&a, &b, &a]
    );
    state.set_active_local_playlist(Some(store.remove_song(&id, 1).unwrap()));
    assert!(!state.mixed_song_list(scope));
}

#[test]
fn playback_copy_does_not_assign_unowned_rows_to_a_different_occurrence() {
    let mut tracks = songs(&["unknown", "first", "unknown", "second"]);
    tracks[1].source = Some(crate::local_playlists::external_files_source_id());
    tracks[3].source = tracks[1].source.clone();
    let mut copy = tracks.clone();
    let index = qualified_local_index(&mut copy, 3);
    assert_eq!(index, 1);
    assert_eq!(copy[index].title, "second");
    assert_eq!(tracks.len(), 4);
    assert!(tracks[0].source.is_none());
}
