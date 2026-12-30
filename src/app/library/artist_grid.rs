//! Artist artwork cards and library actions.

use crate::app::prelude::*;
use crate::app::shell::state::AppState;
use crate::app::shell::view_helpers::item_instance_key;
use crate::app::style::grid::GRID_GAP;
use gpui_kit::component::menu::PopupMenuItem;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::app) enum ArtistGridSource {
    Artists,
    Favorites,
    Search,
}

impl ArtistGridSource {
    pub(in crate::app) fn id(self) -> &'static str {
        match self {
            Self::Artists => "artists",
            Self::Favorites => "favorites",
            Self::Search => "search",
        }
    }

    pub(in crate::app) fn items(self, state: &AppState) -> &[Artist] {
        match self {
            Self::Artists => state.artists.visible_items(),
            Self::Favorites => state.favorites.items().artists.as_slice(),
            Self::Search => state
                .search
                .results()
                .map_or(&[][..], |results| results.artists.as_slice()),
        }
    }
}

impl NavidromeApp {
    pub(in crate::app) fn render_virtual_artist_grid(
        &self,
        source: ArtistGridSource,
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
        let row_height = columns.width + 64.0;
        let viewport = self.content_scroll_handle.bounds().size.height;
        let cap = if viewport > px(0.0) {
            (viewport - px(32.0)).max(px(300.0))
        } else {
            px(600.0)
        };
        let height = px((rows as f32 * row_height).min(f32::from(cap)));
        let scroll = self
            .artist_grid_scrolls
            .borrow_mut()
            .entry(source)
            .or_default()
            .clone();
        let list = uniform_list(
            SharedString::from(format!("artist-grid-{}", source.id())),
            rows,
            cx.processor(move |this, range: Range<usize>, window, cx| {
                let artists = source.items(&this.state);
                range
                    .map(|row| {
                        let start = row * columns_count;
                        let end = (start + columns_count).min(artists.len());
                        let cards = (start..end)
                            .map(|index| {
                                this.render_artist_card(
                                    index,
                                    &artists[index],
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
        .on_scroll(cx.listener(move |this, _, _, cx| {
            {
                let state = scroll.0.borrow();
                let offset = f32::from(-state.base_handle.offset().y).max(0.0);
                let viewport = f32::from(state.base_handle.bounds().size.height).max(0.0);
                drop(state);
                this.load_visible_artist_covers(
                    source,
                    offset,
                    viewport,
                    row_height,
                    columns_count,
                );
            }
            let near_bottom = {
                let state = scroll.0.borrow();
                let max = state.base_handle.max_offset().y;
                let offset = -state.base_handle.offset().y;
                max > px(0.0) && f32::from(max - offset) < 600.0
            };
            if near_bottom && matches!(source, ArtistGridSource::Artists) {
                this.state.artists.show_more();
                cx.notify();
            }
        }))
        .h(height);
        list.into_any_element()
    }

    fn render_artist_card(
        &self,
        index: usize,
        artist: &Artist,
        width: f32,
        cx: &Context<Self>,
        window: &mut Window,
    ) -> gpui_kit::AnyElement {
        let p = palette(cx);
        let key = item_instance_key("artists", "artist", index, &artist.id);
        let hovered = self.state.hovered_item.as_deref() == Some(key.as_str());
        let starred = self
            .state
            .favorites
            .is_starred(&FavoriteKey::new(FavoriteKind::Artist, &artist.id));
        let artist_for_click = artist.clone();
        let artist_for_play = artist.clone();
        let artist_for_cover = artist.clone();
        let artist_for_menu = artist.clone();
        let artist_id_for_hover = key.clone();
        let menu_app = cx.entity().downgrade();
        let key_cover = SharedString::from(format!("{key}-cover"));
        let key_play = SharedString::from(format!("{key}-play"));
        let key_open = SharedString::from(format!("{key}-open"));
        let key_title = SharedString::from(format!("{key}-title"));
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
                    .aria_label(artist.name.clone())
                    .on_hover(cx.listener(move |this, hovering, _, cx| {
                        this.set_hovered(&artist_id_for_hover, *hovering, cx);
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_artist(artist_for_cover.clone());
                        cx.notify();
                    }))
                    .child(self.render_cover_styled(
                        artist.cover_art.as_deref(),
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
                                .child(self.favorite_button(FavoriteKind::Artist, &artist.id, cx)),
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
                                        t!("Play all"),
                                        tokens::HOVER_PLAY_BUTTON,
                                        cx,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.play_artist(artist_for_play.clone());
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
                    .aria_label(artist.name.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_artist(artist_for_click.clone());
                        cx.notify();
                    }))
                    .child(self.render_scrolling_title(
                        artist.name.clone().into(),
                        width,
                        key_title,
                        window,
                    )),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(tokens::META))
                    .text_color(p.text_secondary)
                    .child(
                        artist
                            .album_count
                            .map(|count| t!("%{count} albums", count = count))
                            .unwrap_or_else(|| t!("Artist")),
                    ),
            )
            .context_menu(move |menu, _, cx| {
                let artist = artist_for_menu.clone();
                menu_app
                    .update(cx, |this, cx| {
                        let play = artist.clone();
                        let open = artist.clone();
                        let key = FavoriteKey::new(FavoriteKind::Artist, &artist.id);
                        let fav_label = if this.state.favorites.is_starred(&key) {
                            t!("Remove from favorites")
                        } else {
                            t!("Add to favorites")
                        };
                        let fav_id = artist.id.clone();
                        menu.item(PopupMenuItem::new(t!("Play all")).on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.play_artist(play.clone());
                                cx.notify();
                            },
                        )))
                        .item(PopupMenuItem::new(t!("Go to artist")).on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.open_artist(open.clone());
                                cx.notify();
                            },
                        )))
                        .separator()
                        .item(
                            PopupMenuItem::new(fav_label)
                                .disabled(this.state.favorites.is_pending(&key))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_favorite(FavoriteKey::new(
                                        FavoriteKind::Artist,
                                        &fav_id,
                                    ));
                                    cx.notify();
                                })),
                        )
                    })
                    .expect("app owns artist menu")
            })
            .into_any_element()
    }
}
