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
