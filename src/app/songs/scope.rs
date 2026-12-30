//! Typed song-list identity, stable element IDs, and shared presentation rules.

use std::fmt;

use crate::app::shell::view_state::{QueueDrawerTab, View};
use crate::models::QueueOrigin;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::app) enum SongScope {
    AlbumDetail,
    ArtistTop,
    PlaylistDetail,
    LocalPlaylist,
    Favorites,
    Folder,
    Search,
    Queue,
    History,
}

impl SongScope {
    pub(in crate::app) const fn id(self) -> &'static str {
        match self {
            Self::AlbumDetail => "album-detail",
            Self::ArtistTop => "artist-top",
            Self::PlaylistDetail => "playlist-detail",
            Self::LocalPlaylist => "local-playlist",
            Self::Favorites => "favorites",
            Self::Folder => "folder",
            Self::Search => "search",
            Self::Queue => "queue",
            Self::History => "history",
        }
    }

    pub(in crate::app) fn active(
        view: View,
        drawer_open: bool,
        tab: QueueDrawerTab,
    ) -> Option<Self> {
        if drawer_open {
            return Some(match tab {
                QueueDrawerTab::UpNext => Self::Queue,
                QueueDrawerTab::History => Self::History,
            });
        }
        match view {
            View::AlbumDetail => Some(Self::AlbumDetail),
            View::ArtistDetail => Some(Self::ArtistTop),
            View::PlaylistDetail => Some(Self::PlaylistDetail),
            View::LocalPlaylistDetail => Some(Self::LocalPlaylist),
            View::Favorites => Some(Self::Favorites),
            View::Folders => Some(Self::Folder),
            View::Search => Some(Self::Search),
            _ => None,
        }
    }

    pub(in crate::app) fn is_drawer(self) -> bool {
        matches!(self, Self::Queue | Self::History)
    }

    /// Browsing lists support non-destructive column sorting; playback queue and
    /// chronological listening history keep their fixed order.
    pub(in crate::app) fn is_sortable(self) -> bool {
        !self.is_drawer()
    }

    /// The play target shares the number slot. Reserve identical space for
    /// actions in the header and rows, including a drawer's resting timestamp.
    pub(super) fn action_column_width(self, compact: bool) -> f32 {
        match (self, compact) {
            (Self::Queue, false) => 124.0,
            (Self::Queue | Self::History, true) | (_, false) => 60.0,
            (_, true) => 28.0,
        }
    }

    /// Every row on an album page has the same cover, so showing it repeats noise.
    pub(in crate::app) fn shows_row_cover(self) -> bool {
        self != Self::AlbumDetail
    }

    pub(in crate::app) fn fills_viewport(self) -> bool {
        matches!(
            self,
            Self::AlbumDetail
                | Self::PlaylistDetail
                | Self::LocalPlaylist
                | Self::Queue
                | Self::History
        )
    }

    pub(in crate::app) fn queue_origin(self) -> QueueOrigin {
        match self {
            Self::PlaylistDetail | Self::LocalPlaylist => QueueOrigin::Playlist,
            _ => QueueOrigin::Manual,
        }
    }

    #[cfg(test)]
    pub(in crate::app) const ALL: [Self; 9] = [
        Self::AlbumDetail,
        Self::ArtistTop,
        Self::PlaylistDetail,
        Self::LocalPlaylist,
        Self::Favorites,
        Self::Folder,
        Self::Search,
        Self::Queue,
        Self::History,
    ];
}

/// Existing list and toolbar element IDs use this stable spelling, not Debug.
impl fmt::Display for SongScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

#[cfg(test)]
mod tests;
