//! Scoped playback plans and dispatch for row, detail and multi-selection queue actions.

use super::list::SongList;
use super::scope::SongScope;
use super::selection::SongSelection;
use crate::app::queue::logic::ShuffleHistory;
use crate::app::shell::state::AppState;
use crate::app::NavidromeApp;
use crate::models::{QueueOrigin, Song};

#[derive(Debug)]
pub(in crate::app) enum SongPlayback {
    /// Keep all existing queue occurrences and their origins.
    QueueIndex(usize),
    /// The selected songs are owned and consumed once by queue replacement.
    Replace {
        songs: Vec<Song>,
        index: usize,
        origin: QueueOrigin,
    },
}

impl SongPlayback {
    fn row(scope: SongScope, songs: SongList<'_>, index: usize) -> Option<Self> {
        let song = songs.get(index)?;
        Some(match scope {
            SongScope::Queue => Self::QueueIndex(index),
            SongScope::History => Self::Replace {
                songs: vec![song.clone()],
                index: 0,
                origin: scope.queue_origin(),
            },
            _ => Self::Replace {
                songs: songs.to_vec(),
                index,
                origin: scope.queue_origin(),
            },
        })
    }

    fn selected(scope: SongScope, songs: SongList<'_>, selection: &SongSelection) -> Option<Self> {
        let mut indices = selection.selected_indices(scope, songs.len());
        let first = indices.next()?;
        Some(if scope == SongScope::Queue {
            Self::QueueIndex(first)
        } else {
            Self::Replace {
                songs: std::iter::once(first)
                    .chain(indices)
                    .map(|index| songs[index].clone())
                    .collect(),
                index: 0,
                origin: scope.queue_origin(),
            }
        })
    }
}

impl AppState {
    pub(in crate::app) fn song_scope_ready(&self, scope: SongScope) -> bool {
        scope != SongScope::PlaylistDetail
            || (self.playlists.detail_ready()
                && self.playlists.search.ready()
                && !self.playlists.editing())
    }

    pub(in crate::app) fn song_playback_at(
        &self,
        scope: SongScope,
        index: usize,
    ) -> Option<SongPlayback> {
        if !self.song_scope_ready(scope) {
            return None;
        }
        if scope == SongScope::PlaylistDetail {
            let original = self.songs_for_scope(scope)?.original_index(index)?;
            return Some(SongPlayback::Replace {
                songs: self.playlists.songs().to_vec(),
                index: original,
                origin: QueueOrigin::Playlist,
            });
        }
        SongPlayback::row(scope, self.songs_for_scope(scope)?, index)
    }

    pub(in crate::app) fn selected_playback(&self, scope: SongScope) -> Option<SongPlayback> {
        if !self.song_scope_ready(scope) {
            return None;
        }
        SongPlayback::selected(scope, self.songs_for_scope(scope)?, &self.song_selection)
    }
}

impl NavidromeApp {
    pub(in crate::app) fn play_playlist_all(&mut self) {
        if self.state.playlists.detail_ready() && !self.state.playlists.editing() {
            self.replace_queue_and_play(
                self.state.playlists.songs().to_vec(),
                0,
                QueueOrigin::Playlist,
            );
        }
    }

    pub(in crate::app) fn append_playlist_all(&mut self) {
        if self.state.playlists.detail_ready() && !self.state.playlists.editing() {
            self.append_all_with_origin(
                self.state.playlists.songs().to_vec(),
                QueueOrigin::Playlist,
            );
        }
    }

    /// Append the current list with its scope's origin, without starting playback.
    pub(in crate::app) fn append_songs_at_scope(&mut self, scope: SongScope) {
        if !self.state.song_scope_ready(scope) {
            return;
        }
        if let Some(songs) = self.state.songs_for_scope(scope) {
            let songs = songs.to_vec();
            self.append_all_with_origin(songs, scope.queue_origin());
        }
    }

    /// Insert selected songs as one block, preserving row order and remapping
    /// shuffle history once.
    pub(in crate::app) fn selected_play_next(&mut self, scope: SongScope) {
        if !self.state.song_scope_ready(scope) {
            return;
        }
        let songs = self.selected_songs(scope);
        self.insert_next_many(songs);
    }

    /// Selected additions use Manual origin, including playlist selections.
    pub(in crate::app) fn selected_to_queue(&mut self, scope: SongScope) {
        if !self.state.song_scope_ready(scope) {
            return;
        }
        let songs = self.selected_songs(scope);
        self.append_all(songs);
    }

    /// Explicit single-row actions share readiness, selection and queue semantics.
    /// A page's Play all button, in contrast, must not change its row cursor.
    pub(super) fn activate_song_row(&mut self, scope: SongScope, index: usize) {
        if let Some(playback) = self.state.song_playback_at(scope, index) {
            self.select_song_row(scope, index);
            self.apply_song_playback(playback);
        }
    }

    /// Ordinary lists replace the queue; History row playback uses just that
    /// event's song. Queue rows only select the existing occurrence.
    pub(in crate::app) fn play_song_at_scope(&mut self, scope: SongScope, index: usize) {
        if let Some(playback) = self.state.song_playback_at(scope, index) {
            self.apply_song_playback(playback);
        }
    }

    /// Multi-selection preserves row order. Queue selection starts its first
    /// selected occurrence without replacing the queue with a selected subset.
    pub(in crate::app) fn play_selected_songs(&mut self, scope: SongScope) {
        if let Some(playback) = self.state.selected_playback(scope) {
            self.apply_song_playback(playback);
        }
    }

    fn apply_song_playback(&mut self, playback: SongPlayback) {
        match playback {
            SongPlayback::QueueIndex(index) => {
                let mut history = ShuffleHistory::default();
                history.start(index);
                self.prepare_manual_queue_change();
                if self.play_queue_index_with_history(index, history) {
                    self.save_session();
                }
            }
            SongPlayback::Replace {
                songs,
                index,
                origin,
            } => {
                let is_mixed = {
                    let mut first = None;
                    songs
                        .iter()
                        .filter_map(|song| song.source.as_ref())
                        .any(|source| match first {
                            None => {
                                first = Some(source);
                                false
                            }
                            Some(existing) => existing != source,
                        })
                };
                if is_mixed {
                    self.replace_queue_and_play_mixed(songs, index, origin);
                } else {
                    self.replace_queue_and_play(songs, index, origin);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
