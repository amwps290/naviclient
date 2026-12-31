//! Resolve visible row events before applying selection or queue operations.

use super::scope::SongScope;
use crate::app::shell::state::AppState;
use crate::app::shell::view_helpers::SongRowClickAction;
use crate::app::NavidromeApp;
use crate::models::QueueEntryId;

#[derive(Clone, Copy)]
enum RowPosition {
    Queue { entry: QueueEntryId, index: usize },
    Local { revision: u64, index: usize },
    List(usize),
}

/// Ordinary lists keep their live scoped projection. Queue events follow the
/// captured occurrence instead of a row index that can refer to another copy.
#[derive(Clone, Copy)]
pub(in crate::app) struct SongRowTarget {
    scope: SongScope,
    position: RowPosition,
    source: Option<[u8; 16]>,
    playlist_snapshot: Option<crate::app::PlaylistSearchRequest>,
}

impl SongRowTarget {
    pub(in crate::app) fn capture(
        state: &AppState,
        scope: SongScope,
        index: usize,
    ) -> Option<Self> {
        let song = state.songs_for_scope(scope)?.get(index)?;
        let source = song.source.as_ref().map(|source| source.fingerprint());
        let playlist_snapshot = if scope == SongScope::PlaylistDetail {
            Some(state.playlists.search_identity()?)
        } else {
            None
        };
        let position = match scope {
            SongScope::Queue => RowPosition::Queue {
                entry: state.queue.entry_id(index)?,
                index,
            },
            SongScope::LocalPlaylist => RowPosition::Local {
                revision: state.active_local_revision,
                index,
            },
            _ => RowPosition::List(index),
        };
        Some(Self {
            scope,
            position,
            source,
            playlist_snapshot,
        })
    }

    pub(in crate::app) fn resolve(self, state: &AppState) -> Option<(SongScope, usize)> {
        if self.scope == SongScope::PlaylistDetail
            && (self.playlist_snapshot != state.playlists.search_identity()
                || !state.playlists.search.ready()
                || (state.playlists.search.filtered() && !state.playlists.detail_ready()))
        {
            return None;
        }
        let index = match self.position {
            RowPosition::Queue { .. } => self.queue_index(state)?,
            RowPosition::Local { revision, index } => {
                (state.active_local_revision == revision).then_some(index)?
            }
            RowPosition::List(index) => index,
        };
        let song = state.songs_for_scope(self.scope)?.get(index)?;
        if song.source.as_ref().map(|source| source.fingerprint()) != self.source {
            return None;
        }
        Some((self.scope, index))
    }

    fn queue_index(self, state: &AppState) -> Option<usize> {
        match self.position {
            RowPosition::Queue { entry, index } if state.queue.entry_id(index) == Some(entry) => {
                Some(index)
            }
            RowPosition::Queue { entry, .. } => state.queue.index_of(entry),
            _ => None,
        }
    }

    fn queue_move(self, state: &AppState, delta: isize) -> Option<(usize, usize)> {
        let from = self.queue_index(state)?;
        let to = from.checked_add_signed(delta)?;
        (to < state.queue.len() && from != to).then_some((from, to))
    }
}

impl NavidromeApp {
    pub(in crate::app) fn click_song_row(
        &mut self,
        target: SongRowTarget,
        action: SongRowClickAction,
    ) {
        let Some((scope, index)) = target.resolve(&self.state) else {
            return;
        };
        match action {
            SongRowClickAction::Select => self.select_song_row(scope, index),
            SongRowClickAction::ToggleMulti => self.toggle_song_multi(scope, index),
            SongRowClickAction::RangeMulti => self.range_song_multi(scope, index),
            SongRowClickAction::Play => self.activate_song_row(scope, index),
        }
    }

    pub(in crate::app) fn move_queue_row(&mut self, target: SongRowTarget, delta: isize) {
        if let Some((from, to)) = target.queue_move(&self.state, delta) {
            self.move_queue_item(from, to);
        }
    }

    pub(in crate::app) fn remove_queue_row(&mut self, target: SongRowTarget) {
        if let Some(index) = target.queue_index(&self.state) {
            self.remove_from_queue(index);
        }
    }
}

#[cfg(test)]
mod tests;
