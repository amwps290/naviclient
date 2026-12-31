//! Navigation state transitions, overlay priority, and library-loading dispatch.

use super::history::{NavEntry, NavLocation};
use crate::app::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum BackIntent {
    Back,
    Escape,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SearchTarget {
    Settings,
    Playlist,
    FavoriteFolders,
    Global,
}

impl AppState {
    fn shortcut_search_target(&self, bilibili: bool) -> SearchTarget {
        match (self.settings.open, self.view) {
            (true, _) => SearchTarget::Settings,
            (_, View::PlaylistDetail) => SearchTarget::Playlist,
            (_, View::Playlists) if bilibili => SearchTarget::FavoriteFolders,
            _ => SearchTarget::Global,
        }
    }

    /// A fresh visit records the previous offset; a restored history entry
    /// already owns its position and must not clear the forward stack.
    fn enter_top_level(&mut self, view: View, previous_scroll: Option<f32>) {
        if let (Some(y), Some(location)) = (previous_scroll, top_level_nav_location(view)) {
            self.nav_history.push(location, y);
        }
        if view == View::Search {
            self.close_queue_drawer();
        }
        self.navigate_to(view);
    }

    /// Change the browsing page without dismissing the queue or its selection.
    pub(in crate::app) fn navigate_to(&mut self, view: View) {
        self.settings.close();
        self.view = view;
    }

    pub(in crate::app) fn open_now_playing(&mut self) {
        if self.view != View::NowPlaying {
            self.view_before_now_playing = self.view;
        }
        self.navigate_to(View::NowPlaying);
        self.lyrics.reset_follow();
    }

    pub(in crate::app) fn leave_now_playing(&mut self) {
        self.view = self.view_before_now_playing;
        self.lyrics.reset_follow();
    }

    pub(in crate::app) fn can_go_back(&self) -> bool {
        self.settings.open
            || self.queue_drawer_open
            || self.view == View::NowPlaying
            || self.nav_history.can_go_back()
            || self.view.detail_parent().is_some()
    }

    pub(in crate::app) fn can_go_forward(&self) -> bool {
        !self.settings.open
            && !self.queue_drawer_open
            && self.view != View::NowPlaying
            && self.nav_history.can_go_forward()
    }

    /// Back and Escape unwind one layer. Only Escape clears a selection first,
    /// and it never walks history on an ordinary top-level page. A returned
    /// entry needs the app's loader and scroll restoration, not another push.
    pub(in crate::app) fn step_back(
        &mut self,
        intent: BackIntent,
        scroll_y: f32,
    ) -> Option<NavEntry> {
        if intent == BackIntent::Escape && self.song_selection.multi().is_some() {
            self.song_selection.clear_multi();
        } else if self.settings.open {
            self.settings.close();
        } else if self.queue_drawer_open {
            self.close_queue_drawer();
        } else if self.view == View::NowPlaying {
            self.leave_now_playing();
        } else if intent == BackIntent::Back || self.view.detail_parent().is_some() {
            if let Some(entry) = self.nav_history.go_back(scroll_y) {
                return Some(entry);
            }
            // Directly opened details have no recorded caller.
            let parent = self.view.detail_parent()?;
            let location = top_level_nav_location(parent)?;
            self.nav_history.push(location.clone(), scroll_y);
            self.view = parent;
            return Some(NavEntry {
                location,
                scroll_y: 0.0,
            });
        }
        None
    }
}

impl NavidromeApp {
    fn current_scroll_y(&self) -> f32 {
        f32::from(self.content_scroll_handle.offset().y)
    }

    pub(in crate::app) fn record_nav_location(&mut self, location: NavLocation) {
        let scroll_y = self.current_scroll_y();
        self.state.nav_history.push(location, scroll_y);
    }

    pub(in crate::app) fn navigate_to(&mut self, view: View) {
        let view = if self.browsing_bilibili()
            && !matches!(
                view,
                View::Home
                    | View::Playlists
                    | View::PlaylistDetail
                    | View::LocalPlaylistDetail
                    | View::Insights
                    | View::Search
                    | View::NowPlaying
            ) {
            View::Playlists
        } else {
            view
        };
        self.enter_top_level_view(view, Some(self.current_scroll_y()));
    }

    fn enter_top_level_view(&mut self, view: View, previous_scroll: Option<f32>) {
        self.state.enter_top_level(view, previous_scroll);
        match view {
            View::Artists if self.state.artists.is_empty() => self.load_artists(),
            View::Albums if self.state.albums.is_empty() => self.load_albums(),
            View::Genres if self.state.genres.is_empty() => self.load_genres(),
            View::Folders if !self.state.folders.loaded_once() => self.load_current_folder(),
            View::Playlists
                if self.state.playlists.items().is_empty()
                    && self
                        .api
                        .as_ref()
                        .is_some_and(|api| api.capabilities().playlist_read) =>
            {
                self.load_playlists()
            }
            View::Favorites => self.load_favorites(),
            View::Insights if self.state.insights.needs_refresh() => {
                self.refresh_listening_insights()
            }
            _ => {}
        }
    }

    pub(in crate::app) fn navigate_back(
        &mut self,
        intent: BackIntent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(entry) = self.state.step_back(intent, self.current_scroll_y()) {
            if window.has_focused_input(cx) {
                window.blur(cx);
            }
            self.restore_nav_entry(entry);
        }
        cx.notify();
    }

    pub(in crate::app) fn navigate_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.state.can_go_forward() {
            return;
        }
        if let Some(entry) = self.state.nav_history.go_forward(self.current_scroll_y()) {
            if window.has_focused_input(cx) {
                window.blur(cx);
            }
            self.restore_nav_entry(entry);
            cx.notify();
        }
    }

    /// Both sidebar densities and the global search shortcut record history
    /// before focusing the correct provider's search field.
    pub(super) fn activate_sidebar(
        &mut self,
        view: View,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.navigate_to(view);
        if view == View::Search
            && self.api.is_some()
            && !(self.browsing_bilibili() && self.offline_mode_active())
        {
            self.content_scroll_handle.set_offset(point(px(0.), px(0.)));
            let input = if self.browsing_bilibili() {
                &self.bilibili_search_input
            } else {
                &self.search_input
            };
            input.update(cx, |input, cx| input.focus(window, cx));
        } else if window.has_focused_input(cx) {
            window.blur(cx);
        }
        cx.notify();
    }

    pub(in crate::app) fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.exit_fullscreen_player(window, cx);
        self.exit_mini_mode(window, cx);
        match self.state.shortcut_search_target(self.browsing_bilibili()) {
            SearchTarget::Settings => self
                .settings_search_input
                .update(cx, |input, cx| input.focus(window, cx)),
            SearchTarget::Playlist => self.focus_playlist_search(window, cx),
            SearchTarget::FavoriteFolders => {
                self.state.close_queue_drawer();
                self.bilibili_folder_search
                    .update(cx, |input, cx| input.focus(window, cx));
                cx.notify();
            }
            SearchTarget::Global => self.activate_sidebar(View::Search, window, cx),
        }
    }

    fn restore_nav_entry(&mut self, entry: NavEntry) {
        match entry.location {
            NavLocation::Home => self.enter_top_level_view(View::Home, None),
            NavLocation::Favorites => self.enter_top_level_view(View::Favorites, None),
            NavLocation::Artists => self.enter_top_level_view(View::Artists, None),
            NavLocation::Albums => self.enter_top_level_view(View::Albums, None),
            NavLocation::Genres => self.enter_top_level_view(View::Genres, None),
            NavLocation::Folders => self.enter_top_level_view(View::Folders, None),
            NavLocation::Playlists => self.enter_top_level_view(View::Playlists, None),
            NavLocation::Insights => self.enter_top_level_view(View::Insights, None),
            NavLocation::Search => self.enter_top_level_view(View::Search, None),
            NavLocation::ArtistDetail { artist, .. } => {
                if self
                    .state
                    .artist_details
                    .artist()
                    .is_some_and(|current| current.id == artist.id)
                {
                    self.state.navigate_to(View::ArtistDetail);
                } else {
                    self.open_artist_without_history(artist);
                }
            }
            NavLocation::AlbumDetail { album, .. } => {
                if self
                    .state
                    .album_details
                    .album()
                    .is_some_and(|current| current.id == album.id)
                {
                    self.state.navigate_to(View::AlbumDetail);
                } else {
                    self.open_album_without_history(album);
                }
            }
            NavLocation::GenreDetail(genre) => {
                if self
                    .state
                    .genres
                    .detail()
                    .is_some_and(|detail| detail.name() == genre)
                {
                    self.state.navigate_to(View::GenreDetail);
                } else {
                    self.open_genre_without_history(genre);
                }
            }
            NavLocation::PlaylistDetail { playlist, .. } => {
                if self
                    .state
                    .playlists
                    .playlist()
                    .is_some_and(|current| current.id == playlist.id)
                {
                    self.state.navigate_to(View::PlaylistDetail);
                } else {
                    self.open_playlist_without_history(playlist);
                }
            }
            NavLocation::LocalPlaylistDetail { id } => {
                self.open_local_playlist_without_history(&id);
            }
        }
        self.content_scroll_handle
            .set_offset(point(px(0.0), px(entry.scroll_y)));
    }

    pub(in crate::app) fn open_now_playing(&mut self) {
        self.state.open_now_playing();
    }

    pub(in crate::app) fn leave_now_playing(&mut self) {
        self.state.leave_now_playing();
    }
}

fn top_level_nav_location(view: View) -> Option<NavLocation> {
    Some(match view {
        View::Home => NavLocation::Home,
        View::Favorites => NavLocation::Favorites,
        View::Artists => NavLocation::Artists,
        View::Albums => NavLocation::Albums,
        View::Genres => NavLocation::Genres,
        View::Folders => NavLocation::Folders,
        View::Playlists => NavLocation::Playlists,
        View::Insights => NavLocation::Insights,
        View::Search => NavLocation::Search,
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
