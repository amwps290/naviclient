//! 主内容区视图路由。

use crate::app::prelude::*;

impl NavidromeApp {
    pub(in crate::app) fn render_content(
        &self,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        if self.api.is_none()
            && !self.browsing_bilibili()
            && matches!(
                self.state.view,
                View::Home
                    | View::Favorites
                    | View::Artists
                    | View::Albums
                    | View::Genres
                    | View::Folders
                    | View::Search
            )
        {
            let setup = self.source_setup_panel(cx);
            if self.state.view == View::Home && self.state.now_playing.is_some() {
                return v_flex()
                    .gap_5()
                    .children(self.render_home_feature(self.shell_layout(window).compact, cx))
                    .child(setup)
                    .into_any_element();
            }
            return setup;
        }
        match self.state.view {
            View::Home if self.browsing_bilibili() => self.render_bilibili_home(window, cx),
            View::Home => self.render_home(window, cx),
            view @ (View::Favorites
            | View::Artists
            | View::Albums
            | View::Genres
            | View::GenreDetail) => self.render_library_browse(view, window, cx),
            View::Folders => self.render_folders_view(window, cx),
            View::Playlists if self.browsing_bilibili() => self.render_bilibili_folders(window, cx),
            View::Playlists => self.render_playlists(window, cx),
            View::Insights => self.render_insights(window, cx),
            View::Search if self.browsing_bilibili() && self.offline_mode_active() => empty_panel(
                AppIcon::Video,
                t!("Video search is unavailable offline"),
                Some(
                    t!("Go online to search Bilibili or open your downloaded favorite folders.")
                        .into(),
                ),
                cx,
            )
            .child(self.go_online_button("online-video-search", cx))
            .into_any_element(),
            View::Search if self.browsing_bilibili() => self.render_bilibili_discovery(window, cx),
            View::Search => self.render_search(window, cx),
            View::ArtistDetail => self.render_artist_detail(window, cx),
            View::AlbumDetail => self.render_album_detail(window, cx),
            View::PlaylistDetail => self.render_playlist_detail(window, cx),
            View::LocalPlaylistDetail => self.render_local_playlist_detail(window, cx),
            View::NowPlaying => self.render_now_playing(window, cx),
        }
    }
}
