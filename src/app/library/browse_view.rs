//! 收藏、艺术家、专辑和流派集合页渲染。

use gpui_kit::component::menu::PopupMenuItem;

use crate::app::prelude::*;
use crate::app::style::genre_color::genre_swatch;
use crate::app::widgets::shelf::{cover_grid, shelf_section};

impl NavidromeApp {
    pub(in crate::app) fn render_library_browse(
        &self,
        view: View,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let empty_library = |icon, title: SharedString| {
            let tip = t!("Refresh your library or check the active music source.");
            empty_state(icon, title, Some(tip.into()), cx)
        };
        match view {
            View::Favorites => {
                let favorites = self.state.favorites.items();
                let total = self.state.favorites.total();
                let mut content = v_flex().w_full().gap(px(tokens::SECTION_GAP)).child(
                    h_flex()
                        .w_full()
                        .items_end()
                        .gap_3()
                        .child(div().flex_1().child(self.page_header(
                            t!("Favorites"),
                            if self.browsing_local_folder() {
                                t!(
                                    "%{total} starred items in your local library",
                                    total = total
                                )
                            } else {
                                t!(
                                    "%{total} starred items from your Navidrome library",
                                    total = total
                                )
                            },
                            cx,
                        )))
                        .child(self.header_refresh_button(
                            "refresh-favorites",
                            t!("Refresh favorites"),
                            self.state.favorites.loading(),
                            cx,
                            |this, _cx| this.load_favorites(),
                        )),
                );

                let state = PageState::new(
                    total == 0,
                    self.state.favorites.loading(),
                    self.state.favorites.failed(),
                );
                if total == 0 {
                    let body = self.collection_body(
                        state,
                        "retry-favorites",
                        Self::load_favorites,
                        cx,
                        || {
                            if state == PageState::Loading {
                                self.render_list_skeleton(6, cx)
                            } else {
                                let tip =
                                    t!("Click a heart on a song, album, or artist to add it here.");
                                empty_state(
                                    AppIcon::Heart,
                                    t!("No favorites yet"),
                                    Some(tip.into()),
                                    cx,
                                )
                            }
                        },
                    );
                    return content.child(body).into_any_element();
                }
                if state == PageState::RefreshFailed {
                    content = content.child(self.page_failure(
                        state,
                        "retry-favorites",
                        Self::load_favorites,
                        cx,
                    ));
                }
                if !favorites.artists.is_empty() {
                    content = content.child(shelf_section(
                        section_title(t!("Artists"), cx).into_any_element(),
                        self.render_virtual_artist_grid(ArtistGridSource::Favorites, cx, window),
                    ));
                }
                if !favorites.albums.is_empty() {
                    content = content.child(shelf_section(
                        section_title(t!("Albums"), cx).into_any_element(),
                        self.render_virtual_album_grid(AlbumGridSource::Favorites, cx, window),
                    ));
                }
                if !favorites.songs.is_empty() {
                    content = content.child(shelf_section(
                        section_title(t!("Songs"), cx).into_any_element(),
                        self.render_song_list(SongScope::Favorites, cx),
                    ));
                }

                content.into_any_element()
            }
            View::Artists => {
                let state = PageState::new(
                    self.state.artists.is_empty(),
                    self.state.artists.loading(),
                    self.state.artists.failed(),
                );
                v_flex()
                    .gap_6()
                    .child(
                        h_flex()
                            .w_full()
                            .items_end()
                            .gap_3()
                            .child(div().flex_1().min_w_0().child(self.page_header(
                                t!("Artists"),
                                t!(
                                    "%{count} artists in your library",
                                    count = self.state.artists.len()
                                ),
                                cx,
                            )))
                            .child(self.render_artist_sort_button(cx))
                            .child(self.header_refresh_button(
                                "refresh-artists",
                                t!("Refresh artists"),
                                self.state.artists.loading(),
                                cx,
                                |this, _cx| this.load_artists(),
                            )),
                    )
                    .child(self.collection_body(
                        state,
                        "retry-artists",
                        Self::load_artists,
                        cx,
                        || match state {
                            PageState::Loading => self.render_artist_skeleton_grid(window, cx),
                            PageState::Empty => {
                                empty_library(AppIcon::Artists, t!("No artists yet").into())
                            }
                            _ => self.render_virtual_artist_grid(
                                ArtistGridSource::Artists,
                                cx,
                                window,
                            ),
                        },
                    ))
                    .into_any_element()
            }
            View::Albums => {
                let state = PageState::paged(&self.state.albums);
                v_flex()
                    .gap_6()
                    .child(
                        h_flex()
                            .w_full()
                            .items_end()
                            .gap_3()
                            .child(div().flex_1().min_w_0().child(self.page_header(
                                t!("Albums"),
                                t!(
                                    "%{count} albums in your library",
                                    count = self.state.albums.len()
                                ),
                                cx,
                            )))
                            .child(self.render_album_sort_button(cx))
                            .child(self.header_refresh_button(
                                "refresh-albums",
                                t!("Refresh albums"),
                                self.state.albums.loading(),
                                cx,
                                |this, _cx| this.load_albums(),
                            )),
                    )
                    .child(self.collection_body(
                        state,
                        "retry-albums",
                        Self::load_more_albums,
                        cx,
                        || match state {
                            PageState::Loading => self.render_album_skeleton_grid(window, cx),
                            PageState::Empty => {
                                empty_library(AppIcon::Albums, t!("No albums yet").into())
                            }
                            _ => {
                                self.render_virtual_album_grid(AlbumGridSource::Albums, cx, window)
                            }
                        },
                    ))
                    .into_any_element()
            }
            View::Genres => {
                // 有旧数据（磁盘缓存）时直接渲染，仅在后台重验证中提示；
                // 首次无缓存才显示骨架屏。
                let subtitle = if self.state.genres.loading() && !self.state.genres.is_empty() {
                    t!(
                        "%{count} genres — refreshing…",
                        count = self.state.genres.len()
                    )
                } else {
                    t!(
                        "%{count} genres in your library",
                        count = self.state.genres.len()
                    )
                };

                let state = PageState::new(
                    self.state.genres.is_empty(),
                    self.state.genres.loading(),
                    self.state.genres.failed(),
                );
                v_flex()
                    .gap_6()
                    .child(
                        h_flex()
                            .w_full()
                            .items_end()
                            .gap_3()
                            .child(div().flex_1().child(self.page_header(
                                t!("Genres"),
                                subtitle,
                                cx,
                            )))
                            .child(self.header_refresh_button(
                                "refresh-genres",
                                t!("Refresh genres"),
                                self.state.genres.loading(),
                                cx,
                                |this, _cx| this.load_genres(),
                            )),
                    )
                    .child(self.collection_body(
                        state,
                        "retry-genres",
                        Self::load_genres,
                        cx,
                        || match state {
                            PageState::Loading => self.render_album_skeleton_grid(window, cx),
                            PageState::Empty => empty_library(
                                AppIcon::Genres,
                                t!("No genres in your library yet.").into(),
                            ),
                            _ => self.render_genre_grid(window, cx),
                        },
                    ))
                    .into_any_element()
            }
            View::GenreDetail => {
                let Some(detail) = self.state.genres.detail() else {
                    return div().child(t!("Genre not found")).into_any_element();
                };

                let state = PageState::paged(detail.albums());
                v_flex()
                    .gap_6()
                    .child(self.page_header(
                        detail.name().to_string(),
                        t!("%{count} albums", count = detail.albums().len()),
                        cx,
                    ))
                    .child(self.collection_body(
                        state,
                        "retry-genre-albums",
                        Self::load_more_genre_albums,
                        cx,
                        || match state {
                            PageState::Loading => self.render_album_skeleton_grid(window, cx),
                            PageState::Empty => empty_library(
                                AppIcon::Albums,
                                t!("No albums in this genre yet.").into(),
                            ),
                            _ => self.render_virtual_album_grid(
                                AlbumGridSource::GenreDetail,
                                cx,
                                window,
                            ),
                        },
                    ))
                    .into_any_element()
            }
            _ => unreachable!("non-library view passed to render_library_browse"),
        }
    }

    /// 专辑页排序菜单：当前方式打勾；切换后持久化并从第一页重新加载。
    fn render_album_sort_button(&self, cx: &Context<Self>) -> gpui_kit::AnyElement {
        let app = cx.entity().downgrade();
        ghost_button("albums-sort")
            .label(t!("Sort: %{mode}", mode = self.state.albums_sort.label()))
            .icon(AppIcon::ChevronDown)
            .tooltip(t!("Album sort order"))
            .compact_action()
            .dropdown_menu(move |menu, _, cx| {
                app.update(cx, |this, cx| {
                    let mut menu = menu;
                    for sort in AlbumSort::ALL {
                        let checked = this.state.albums_sort == sort;
                        menu =
                            menu.item(PopupMenuItem::new(sort.label()).checked(checked).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.set_album_sort(sort, cx);
                                }),
                            ));
                    }
                    menu
                })
                .expect("app owns album sort menu")
            })
            .into_any_element()
    }

    /// 艺术家页排序菜单：全量列表在客户端重排，切换立即生效。
    fn render_artist_sort_button(&self, cx: &Context<Self>) -> gpui_kit::AnyElement {
        let app = cx.entity().downgrade();
        ghost_button("artists-sort")
            .label(t!(
                "Sort: %{mode}",
                mode = self.state.artists.sort().label()
            ))
            .icon(AppIcon::ChevronDown)
            .tooltip(t!("Artist sort order"))
            .compact_action()
            .dropdown_menu(move |menu, _, cx| {
                app.update(cx, |this, cx| {
                    let mut menu = menu;
                    for sort in ArtistSort::ALL {
                        let checked = this.state.artists.sort() == sort;
                        menu =
                            menu.item(PopupMenuItem::new(sort.label()).checked(checked).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.set_artist_sort(sort, cx);
                                }),
                            ));
                    }
                    menu
                })
                .expect("app owns artist sort menu")
            })
            .into_any_element()
    }

    /// 流派色块网格：同名流派永远同色，显示流派名与专辑/歌曲数，点击进入详情。
    fn render_genre_grid(&self, window: &Window, cx: &Context<Self>) -> gpui_kit::AnyElement {
        let columns = self.content_columns(window);
        let p = palette(cx);
        let dark = cx.theme().is_dark();
        let genres = self.state.genres.items();
        cover_grid(
            columns,
            genres
                .iter()
                .enumerate()
                .map(|(index, genre)| {
                    let genre_for_click = genre.value.clone();
                    let counts = match (genre.album_count, genre.song_count) {
                        (Some(albums), Some(songs)) => t!(
                            "%{albums} albums · %{songs} songs",
                            albums = albums,
                            songs = songs
                        ),
                        (Some(albums), None) => t!("%{albums} albums", albums = albums),
                        (None, Some(songs)) => t!("%{songs} songs", songs = songs),
                        (None, None) => t!("—"),
                    };
                    let swatch = genre_swatch(&genre.value, dark);
                    let highlight = if dark {
                        swatch.blend(hsla(0.0, 0.0, 1.0, 0.09))
                    } else {
                        swatch.blend(hsla(0.0, 0.0, 1.0, 0.36))
                    };
                    let card_border = if dark {
                        hsla(0.0, 0.0, 1.0, 0.09)
                    } else {
                        hsla(0.0, 0.0, 0.0, 0.07)
                    };
                    v_flex()
                        .id(SharedString::from(format!("genre-card-{index}")))
                        .h(px(102.0))
                        .min_w_0()
                        .p_4()
                        .justify_end()
                        .gap_1()
                        .rounded(px(tokens::radius::COVER))
                        .bg(linear_gradient(
                            135.0,
                            linear_color_stop(highlight, 0.0),
                            linear_color_stop(swatch, 1.0),
                        ))
                        .border_1()
                        .border_color(card_border)
                        .cursor_pointer()
                        .hover(|style| style.shadow(cover_shadow(true, cx)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_genre(genre_for_click.clone());
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_size(px(tokens::BODY))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text)
                                .truncate()
                                .child(genre.value.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(tokens::CAPTION))
                                .text_color(p.text_secondary)
                                .truncate()
                                .child(counts),
                        )
                        .into_any_element()
                })
                .collect::<Vec<_>>(),
        )
        .into_any_element()
    }
}
