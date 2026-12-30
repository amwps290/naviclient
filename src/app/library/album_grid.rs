//! Album artwork cards, playback actions and metadata links.

use crate::app::library::playback::LibraryQueueAction;
use crate::app::prelude::*;
use crate::app::shell::state::AppState;
use crate::app::shell::view_helpers::item_instance_key;
use crate::app::style::grid::GRID_GAP;
use crate::app::widgets::shelf::cover_grid;
use gpui_kit::component::menu::PopupMenuItem;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::app) enum AlbumGridSource {
    Albums,
    Favorites,
    Search,
    GenreDetail,
}

impl AlbumGridSource {
    pub(in crate::app) fn id(self) -> &'static str {
        match self {
            Self::Albums => "albums",
            Self::Favorites => "favorites",
            Self::Search => "search",
            Self::GenreDetail => "genre-detail",
        }
    }

    pub(in crate::app) fn items(self, state: &AppState) -> &[Album] {
        match self {
            Self::Albums => state.albums.items(),
            Self::Favorites => state.favorites.items().albums.as_slice(),
            Self::Search => state
                .search
                .results()
                .map_or(&[][..], |results| results.albums.as_slice()),
            Self::GenreDetail => state
                .genres
                .detail()
                .map_or(&[][..], |detail| detail.albums().items()),
        }
    }
}

impl NavidromeApp {
    pub(in crate::app) fn render_album_grid(
        &self,
        scope: &str,
        albums: &[Album],
        cx: &Context<Self>,
        window: &mut Window,
    ) -> gpui_kit::AnyElement {
        let grid_start = std::time::Instant::now();
        let columns = self.content_columns(window);
        let cards = albums
            .iter()
            .enumerate()
            .map(|(index, album)| {
                self.render_album_card(scope, index, album, columns.width, cx, window)
            })
            .collect::<Vec<_>>();
        let grid = cover_grid(columns, cards);
        let grid_elapsed = grid_start.elapsed();
        if grid_elapsed > Duration::from_millis(8) {
            log::warn!(
                "render_album_grid built {} albums in {grid_elapsed:?}",
                albums.len()
            );
        }
        grid.into_any_element()
    }

    pub(in crate::app) fn render_virtual_album_grid(
        &self,
        source: AlbumGridSource,
        cx: &Context<Self>,
        window: &mut Window,
    ) -> gpui_kit::AnyElement {
        let columns = self.content_columns(window);
        let count = source.items(&self.state).len();
        if count == 0 {
            return div().into_any_element();
        }
        let columns_count = columns.count.max(1);
        let rows = count.div_ceil(columns_count);
        // Cover width plus title/meta rows and the shared grid gap.
        let row_height = columns.width + 64.0;
        let viewport = self.content_scroll_handle.bounds().size.height;
        let cap = if viewport > px(0.0) {
            (viewport - px(32.0)).max(px(300.0))
        } else {
            px(600.0)
        };
        let height = px((rows as f32 * row_height).min(f32::from(cap)));
        let scroll = self
            .album_grid_scrolls
            .borrow_mut()
            .entry(source)
            .or_default()
            .clone();
        let list = uniform_list(
            SharedString::from(format!("album-grid-{}", source.id())),
            rows,
            cx.processor(move |this, range: Range<usize>, window, cx| {
                let albums = source.items(&this.state);
                range
                    .map(|row| {
                        let start = row * columns_count;
                        let end = (start + columns_count).min(albums.len());
                        let cards = (start..end)
                            .map(|index| {
                                this.render_album_card(
                                    source.id(),
                                    index,
                                    &albums[index],
                                    columns.width,
                                    cx,
                                    window,
                                )
                            })
                            .collect::<Vec<_>>();
                        h_flex()
                            .w_full()
                            .items_start()
                            .gap(px(GRID_GAP))
                            .h(px(row_height))
                            .children(cards)
                            .into_any_element()
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&scroll)
        .on_scroll(cx.listener(move |this, _, _, _| {
            let (offset, viewport) = {
                let state = scroll.0.borrow();
                let offset = f32::from(-state.base_handle.offset().y).max(0.0);
                let viewport = f32::from(state.base_handle.bounds().size.height).max(0.0);
                (offset, viewport)
            };
            // 虚拟列表只渲染可见行，但封面请求必须由可见范围驱动：
            // 否则超出首批预取的专辑永远拿不到封面，滚动到时显示默认图。
            this.load_visible_album_covers(source, offset, viewport, row_height, columns_count);
            let near_bottom = {
                let state = scroll.0.borrow();
                let max = state.base_handle.max_offset().y;
                let offset = -state.base_handle.offset().y;
                max > px(0.0) && f32::from(max - offset) < 600.0
            };
            if !near_bottom {
                return;
            }
            match source {
                AlbumGridSource::Albums => this.load_more_albums(),
                AlbumGridSource::GenreDetail => this.load_more_genre_albums(),
                _ => {}
            }
        }))
        .h(height);
        list.into_any_element()
    }

    fn render_album_card(
        &self,
        scope: &str,
        index: usize,
        album: &Album,
        width: f32,
        cx: &Context<Self>,
        window: &mut Window,
    ) -> gpui_kit::AnyElement {
        let p = palette(cx);
        let key = item_instance_key(scope, "album", index, &album.id);
        let hovered = self.state.hovered_item.as_deref() == Some(key.as_str());
        let starred = self
            .state
            .favorites
            .is_starred(&FavoriteKey::new(FavoriteKind::Album, &album.id));
        let album_for_click = album.clone();
        let album_for_play = album.clone();
        let album_for_cover = album.clone();
        let album_for_menu = album.clone();
        let album_id_for_hover = key.clone();
        let menu_app = cx.entity().downgrade();
        let key_cover = SharedString::from(format!("{key}-cover"));
        let key_play = SharedString::from(format!("{key}-play"));
        let key_open = SharedString::from(format!("{key}-open"));
        let key_title = SharedString::from(format!("{key}-title"));
        let key_artist = SharedString::from(format!("{key}-artist"));
        v_flex()
            .id(SharedString::from(key))
            .w(px(width))
            .min_w_0()
            .gap_1()
            .child(
                div()
                    .id(key_cover)
                    .relative()
                    .w(px(width))
                    .h(px(width))
                    .mb_1()
                    .cursor_pointer()
                    .aria_label(SharedString::from(format!(
                        "{} — {}",
                        album.name, album.artist
                    )))
                    .on_hover(cx.listener(move |this, hovering, _, cx| {
                        this.set_hovered(&album_id_for_hover, *hovering, cx);
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_album(album_for_cover.clone());
                        cx.notify();
                    }))
                    .child(self.render_cover_styled(
                        album.cover_art.as_deref(),
                        width,
                        tokens::radius::COVER,
                        cover_shadow(hovered, cx),
                    ))
                    .when(hovered || starred, |this| {
                        this.child(
                            div()
                                .absolute()
                                .top_2()
                                .right_2()
                                .rounded_full()
                                .bg(p.raised.opacity(0.84))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(self.favorite_button(FavoriteKind::Album, &album.id, cx)),
                        )
                    })
                    .when(hovered, |this| {
                        this.child(
                            div()
                                .absolute()
                                .right_2()
                                .bottom_2()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(
                                    round_play_button(
                                        key_play,
                                        PlayerIcon::Play,
                                        t!("Play album"),
                                        tokens::HOVER_PLAY_BUTTON,
                                        cx,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.play_album(album_for_play.clone());
                                            cx.notify();
                                        },
                                    )),
                                ),
                        )
                    }),
            )
            .child(
                div()
                    .id(key_open)
                    .min_w_0()
                    .cursor_pointer()
                    .aria_label(SharedString::from(album.name.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_album(album_for_click.clone());
                        cx.notify();
                    }))
                    .child(self.render_scrolling_title(
                        album.name.clone().into(),
                        width,
                        key_title,
                        window,
                    )),
            )
            .child(
                h_flex()
                    .w(px(width))
                    .overflow_hidden()
                    .text_size(px(tokens::META))
                    .text_color(p.text_secondary)
                    .min_w_0()
                    .gap_1()
                    .child(self.artist_name_link(
                        key_artist,
                        album.artist.clone(),
                        album.artist_id.clone(),
                        album.cover_art.clone(),
                        cx,
                    ))
                    .when_some(album.year, |this, year| {
                        this.child(t!("- %{year}", year = year))
                    }),
            )
            .context_menu(move |menu, _, cx| {
                let album = album_for_menu.clone();
                menu_app
                    .update(cx, |this, cx| {
                        let play = album.clone();
                        let next = album.clone();
                        let append = album.clone();
                        let key = FavoriteKey::new(FavoriteKind::Album, &album.id);
                        let fav_label = if this.state.favorites.is_starred(&key) {
                            t!("Remove from favorites")
                        } else {
                            t!("Add to favorites")
                        };
                        let fav_id = album.id.clone();
                        let mut menu = menu
                            .item(PopupMenuItem::new(t!("Play album")).on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.queue_album(
                                        play.clone(),
                                        LibraryQueueAction::ReplaceAndPlay,
                                    );
                                    cx.notify();
                                },
                            )))
                            .item(PopupMenuItem::new(t!("Play next")).on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.queue_album(next.clone(), LibraryQueueAction::PlayNext);
                                    cx.notify();
                                },
                            )))
                            .item(PopupMenuItem::new(t!("Add to queue")).on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.queue_album(append.clone(), LibraryQueueAction::Append);
                                    cx.notify();
                                },
                            )))
                            .separator()
                            .item(
                                PopupMenuItem::new(fav_label)
                                    .disabled(this.state.favorites.is_pending(&key))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.toggle_favorite(FavoriteKey::new(
                                            FavoriteKind::Album,
                                            &fav_id,
                                        ));
                                        cx.notify();
                                    })),
                            );
                        if let Some(artist_id) = album.artist_id.clone().filter(|id| !id.is_empty())
                        {
                            let artist = Artist {
                                id: artist_id,
                                name: album.artist.clone(),
                                album_count: None,
                                cover_art: album.cover_art.clone(),
                            };
                            menu = menu.item(PopupMenuItem::new(t!("Go to artist")).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.open_artist(artist.clone());
                                    cx.notify();
                                }),
                            ));
                        }
                        menu
                    })
                    .expect("app owns album menu")
            })
            .into_any_element()
    }
}
