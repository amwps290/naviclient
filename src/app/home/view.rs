//! Home page composition: a greeting above a stack of shelves.

use super::greeting::current_greeting;
use crate::app::prelude::*;
use crate::app::widgets::shelf::hero_shelf;

impl NavidromeApp {
    pub(in crate::app) fn render_home(
        &self,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let columns = self.content_columns(window).count;
        let compact = self.shell_layout(window).compact;
        let shelves = &self.state.home_albums;
        if self.offline_mode_active() {
            let albums = self.state.albums.items();
            return v_flex()
                .gap_5()
                .child(serif_heading(current_greeting(), tokens::PAGE_TITLE, cx))
                .children(self.render_home_feature(compact, cx))
                .child(self.offline_panel("online-home", albums.is_empty(), cx))
                .when(!albums.is_empty(), |this| {
                    this.child(self.render_home_primary_section(
                        t!("Downloaded albums"),
                        self.render_album_grid(
                            "newest",
                            &albums[..columns.min(albums.len())],
                            cx,
                            window,
                        ),
                        cx,
                    ))
                })
                .into_any_element();
        }
        let recent = shelves.albums(HomeAlbumSection::Recent);
        let frequent = shelves.albums(HomeAlbumSection::Frequent);
        let newest = shelves.albums(HomeAlbumSection::Newest);
        let random = shelves.albums(HomeAlbumSection::Random);
        let feature_uses_recent = self.state.now_playing.is_none() && !recent.is_empty();
        let recent_start = usize::from(feature_uses_recent);
        let recent_end = (recent_start + columns).min(recent.len());
        let recent_preview = &recent[recent_start..recent_end];
        let frequent_preview = &frequent[..frequent.len().min(columns)];
        let newest_preview = &newest[..newest.len().min(columns)];
        let random_preview = &random[..random.len().min(columns)];
        let mut cards = Vec::with_capacity(2);
        cards.extend(self.render_home_feature(compact, cx));
        if self
            .api
            .as_ref()
            .is_none_or(|api| api.capabilities().recommendations)
        {
            cards.push(self.render_daily_mix_card(compact, cx));
        }

        let browsing_local = self.browsing_local_folder();
        let sections = HomeAlbumSection::ALL.into_iter().filter(|section| {
            !browsing_local
                || matches!(section, HomeAlbumSection::Newest | HomeAlbumSection::Random)
        });
        let failed = self.state.connection.failed()
            || sections.clone().any(|section| shelves.failed(section));
        let has_albums = sections
            .clone()
            .any(|section| !shelves.albums(section).is_empty());
        let loading = self.state.connection.loading()
            || sections.clone().any(|section| shelves.loading(section));
        let header = v_flex()
            .gap_6()
            .child(serif_heading(current_greeting(), tokens::PAGE_TITLE, cx))
            .when(!cards.is_empty(), |this| this.child(hero_shelf(cards)));
        if !has_albums {
            let status =
                if loading {
                    self.render_album_skeleton_grid(window, cx)
                } else if failed {
                    self.page_failure(PageState::Failed, "retry-home", Self::refresh_library, cx)
                } else {
                    empty_panel(
                        AppIcon::Albums,
                        t!("No albums in your library yet."),
                        Some(t!("Refresh your library or check the active music source.").into()),
                        cx,
                    )
                    .child(
                        surface_button("home-source-settings")
                            .label(t!("Music sources"))
                            .compact_action()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_source_settings(window, cx)
                            })),
                    )
                    .into_any_element()
                };
            return v_flex()
                .gap_5()
                .child(header)
                .child(status)
                .into_any_element();
        }
        let visible = |section| !shelves.failed(section) || !shelves.albums(section).is_empty();
        v_flex()
            .gap(px(tokens::SECTION_GAP))
            .child(header)
            .when(failed, |this| {
                this.child(self.page_failure(
                    PageState::RefreshFailed,
                    "retry-home",
                    Self::refresh_library,
                    cx,
                ))
            })
            .when(
                !browsing_local
                    && (!recent_preview.is_empty()
                        || shelves.loading(HomeAlbumSection::Recent)),
                |this| {
                    this.child(self.render_home_primary_section(
                        t!("Recently played"),
                        self.render_home_album_content(
                            "recent",
                            recent_preview,
                            shelves.loading(HomeAlbumSection::Recent),
                            t!("Nothing played yet — recently played albums will appear here."),
                            cx,
                            window,
                        ),
                        cx,
                    ))
                },
            )
            .when(!browsing_local && visible(HomeAlbumSection::Frequent), |this| {
                this.child(self.render_home_section(
                    "frequent",
                    t!("Frequently played"),
                    || {
                        self.render_home_album_content(
                            "frequent",
                            frequent_preview,
                            shelves.loading(HomeAlbumSection::Frequent),
                            t!("Nothing frequently played yet — your most-played albums will appear here."),
                            cx,
                            window,
                        )
                    },
                    cx,
                ))
            })
            .when(visible(HomeAlbumSection::Newest), |this| {
                this.child(self.render_home_section(
                "newest",
                t!("Newest albums"),
                || {
                    self.render_home_album_content(
                        "newest",
                        newest_preview,
                        shelves.loading(HomeAlbumSection::Newest),
                        t!("No albums in your library yet."),
                        cx,
                        window,
                    )
                },
                cx,
                ))
            })
            .when(visible(HomeAlbumSection::Random), |this| {
                this.child(self.render_home_section(
                "random",
                t!("Random albums"),
                || {
                    self.render_home_album_content(
                        "random",
                        random_preview,
                        shelves.loading(HomeAlbumSection::Random),
                        t!("No random albums to show — refresh the library for a fresh pick."),
                        cx,
                        window,
                    )
                },
                cx,
                ))
            })
            .into_any_element()
    }
}
