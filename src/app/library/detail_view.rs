//! 艺术家、专辑与播放列表详情页渲染。

use crate::app::prelude::*;
use crate::app::widgets::detail_hero::DetailHero;
use crate::app::widgets::shelf::shelf_section;

impl NavidromeApp {
    pub(in crate::app) fn render_artist_detail(
        &self,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let Some(artist) = self.state.artist_details.artist() else {
            return div().child(t!("Artist not found")).into_any_element();
        };
        let popular_count = self.state.artist_details.top_songs().len();
        let popular_disabled = self.state.artist_details.top_songs_loading() || popular_count == 0;
        let artist_for_play_all = artist.clone();
        let artist_radio_loading = self.artist_radio_loading(&artist.id);
        let layout = self.shell_layout(window);
        let padding = layout.page_padding;
        let player_clearance = layout.player_clearance();
        let p = palette(cx);
        let hero = self.render_detail_hero(
            DetailHero {
                kind: t!("Artist").into(),
                title: artist.name.clone().into(),
                cover_id: artist.cover_art.clone(),
                round_cover: true,
                wide_cover: false,
                meta: div()
                    .child(t!(
                        "%{albums} albums",
                        albums = self.state.artist_details.albums().len()
                    ))
                    .into_any_element(),
                actions: h_flex()
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .child(
                        round_play_button(
                            "play-artist-all",
                            PlayerIcon::Play,
                            t!("Play all"),
                            tokens::DETAIL_PLAY_BUTTON,
                            cx,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.play_artist(artist_for_play_all.clone());
                            cx.notify();
                        })),
                    )
                    .child(
                        capsule_button("play-artist-popular")
                            .label(t!("Play popular"))
                            .disabled_tonal(popular_disabled)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.play_song_at_scope(SongScope::ArtistTop, 0);
                                cx.notify();
                            })),
                    )
                    .child(
                        capsule_button("start-artist-radio")
                            .label(if artist_radio_loading {
                                t!("Building artist radio…")
                            } else {
                                t!("Start artist radio")
                            })
                            .disabled_tonal(popular_disabled || artist_radio_loading)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.start_artist_radio();
                                cx.notify();
                            })),
                    )
                    .child(self.favorite_button_sized(
                        FavoriteKind::Artist,
                        &artist.id,
                        tokens::ICON_BUTTON_LG,
                        cx,
                    ))
                    .into_any_element(),
                collapsed_meta: None,
                collapsed_actions: None,
            },
            window,
            cx,
        );
        let popular: gpui_kit::AnyElement = if self.state.artist_details.top_songs_loading() {
            h_flex()
                .h(px(96.0))
                .w_full()
                .items_center()
                .justify_center()
                .text_size(px(tokens::BODY))
                .text_color(p.text_secondary)
                .child(t!("Loading popular songs…"))
                .into_any_element()
        } else if let Some(error) = self.state.artist_details.top_songs_error() {
            h_flex()
                .w_full()
                .gap_3()
                .items_center()
                .rounded(px(tokens::radius::COVER))
                .bg(p.sunken)
                .p_3()
                .child(
                    div()
                        .flex_1()
                        .text_size(px(tokens::BODY))
                        .text_color(p.text_secondary)
                        .child(t!("Popular songs are unavailable: %{error}", error = error)),
                )
                .child(
                    surface_button("retry-artist-popular")
                        .icon(AppIcon::Refresh)
                        .label(t!("Retry"))
                        .compact_action()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.load_artist_top_songs();
                            cx.notify();
                        })),
                )
                .into_any_element()
        } else if self.state.artist_details.top_songs().is_empty() {
            div()
                .py_4()
                .text_size(px(tokens::BODY))
                .text_color(p.text_secondary)
                .child(t!("No popular songs were returned for this artist."))
                .into_any_element()
        } else {
            self.render_song_list(SongScope::ArtistTop, cx)
        };
        let albums = if self.state.artist_details.albums_loading() {
            self.render_album_skeleton_grid(window, cx)
        } else {
            self.render_album_grid(
                "artist-detail",
                self.state.artist_details.albums(),
                cx,
                window,
            )
        };
        v_flex()
            .w_full()
            .child(hero)
            .child(
                v_flex()
                    .w_full()
                    .px(px(padding))
                    .pb(px(padding + player_clearance))
                    .gap(px(tokens::SECTION_GAP))
                    .child(shelf_section(
                        section_title(t!("Popular songs"), cx).into_any_element(),
                        popular,
                    ))
                    .child(shelf_section(
                        section_title(t!("Albums"), cx).into_any_element(),
                        v_flex()
                            .gap_3()
                            .when(self.state.artist_details.albums_error().is_some(), |this| {
                                this.child(self.render_retry_row(
                                    "retry-artist-albums",
                                    cx,
                                    |this, cx| {
                                        this.load_artist_albums();
                                        cx.notify();
                                    },
                                ))
                            })
                            .child(albums),
                    )),
            )
            .into_any_element()
    }

    pub(in crate::app) fn render_album_detail(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let Some(album) = self.state.album_details.album() else {
            return div().child(t!("Album not found")).into_any_element();
        };
        let songs = self.state.album_details.songs();
        let actions_disabled = self.state.album_details.loading() || songs.is_empty();
        let track_count = if !songs.is_empty() {
            Some(songs.len())
        } else {
            album.song_count.filter(|c| *c > 0).map(|c| c as usize)
        };
        let total_duration = album.duration.filter(|d| *d > 0).or_else(|| {
            let sum: i32 = songs
                .iter()
                .filter_map(|song| song.duration.filter(|d| *d > 0))
                .sum();
            (sum > 0).then_some(sum)
        });
        let uniform_format = songs.first().and_then(|first| {
            let suffix = first.suffix.as_deref().filter(|s| !s.is_empty())?;
            songs
                .iter()
                .all(|song| {
                    song.suffix
                        .as_deref()
                        .is_some_and(|other| other.eq_ignore_ascii_case(suffix))
                })
                .then(|| suffix.to_uppercase())
        });
        let genre = album
            .genre
            .as_deref()
            .map(str::trim)
            .filter(|genre| !genre.is_empty())
            .map(str::to_string);
        let layout = self.shell_layout(window);
        let padding = layout.page_padding;
        let player_clearance = layout.player_clearance();
        let p = palette(cx);
        let album_app = cx.entity().downgrade();
        let show_album_offline = !self.browsing_local_folder();
        let all_pinned =
            !songs.is_empty() && songs.iter().all(|song| self.song_is_pinned_offline(song));
        let any_downloading = songs.iter().any(|song| {
            self.song_offline_status(song) == crate::offline::OfflineTrackStatus::Downloading
        });
        let offline_label: SharedString = if any_downloading {
            t!("Downloading…")
        } else if all_pinned {
            t!("Saved offline")
        } else {
            t!("Download offline")
        }
        .into();
        let offline_disabled =
            actions_disabled || any_downloading || (self.offline_mode_active() && !all_pinned);
        let playlists_editing = self.state.playlists.editing();
        let collapsed_meta_parts = {
            let mut parts = Vec::new();
            if !album.artist.trim().is_empty() {
                parts.push(album.artist.clone());
            }
            if let Some(year) = album.year {
                parts.push(year.to_string());
            }
            if let Some(count) = track_count {
                parts.push(t!("%{count} tracks", count = count).to_string());
            }
            if let Some(duration) = total_duration {
                parts.push(format_duration(Some(duration)));
            }
            parts.join(" · ")
        };
        let hero = self.render_detail_hero_for_scope(
            SongScope::AlbumDetail,
            DetailHero {
                kind: t!("Album").into(),
                title: album.name.clone().into(),
                cover_id: album.cover_art.clone(),
                round_cover: false,
                wide_cover: false,
                meta: h_flex()
                    .gap_1p5()
                    .flex_wrap()
                    .items_center()
                    .min_w_0()
                    .child(
                        div()
                            .min_w_0()
                            .max_w_full()
                            .text_color(p.brand)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.artist_name_link(
                                "album-detail-artist",
                                album.artist.clone(),
                                album.artist_id.clone(),
                                album.cover_art.clone(),
                                cx,
                            )),
                    )
                    .when_some(album.year, |this, year| this.child(format!("· {year}")))
                    .when_some(track_count, |this, count| {
                        this.child(format!("· {}", t!("%{count} tracks", count = count)))
                    })
                    .when_some(total_duration, |this, duration| {
                        this.child(format!("· {}", format_duration(Some(duration))))
                    })
                    .when_some(genre, |this, genre| {
                        let genre_click = genre.clone();
                        this.child("·").child(
                            div()
                                .id("album-detail-genre")
                                .min_w_0()
                                .max_w_full()
                                .truncate()
                                .cursor_pointer()
                                .px_2()
                                .py_0p5()
                                .rounded_full()
                                .bg(p.sunken)
                                .text_xs()
                                .text_color(p.text_secondary)
                                .hover(move |style| style.text_color(p.brand).bg(p.brand_soft))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_genre(genre_click.clone());
                                    cx.notify();
                                }))
                                .child(genre),
                        )
                    })
                    .when_some(uniform_format, |this, format| {
                        this.child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded_full()
                                .bg(p.brand_soft)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.brand)
                                .child(format),
                        )
                    })
                    .into_any_element(),
                actions: h_flex()
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .child(
                        round_play_button(
                            "play-album",
                            PlayerIcon::Play,
                            t!("Play album"),
                            tokens::DETAIL_PLAY_BUTTON,
                            cx,
                        )
                        .disabled(actions_disabled)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.play_song_at_scope(SongScope::AlbumDetail, 0);
                            cx.notify();
                        })),
                    )
                    .child(
                        capsule_button("append-album")
                            .icon(AppIcon::Queue)
                            .label(t!("Append all"))
                            .disabled_tonal(actions_disabled)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.append_songs_at_scope(SongScope::AlbumDetail);
                                cx.notify();
                            })),
                    )
                    .child(self.favorite_button_sized(
                        FavoriteKind::Album,
                        &album.id,
                        tokens::ICON_BUTTON_LG,
                        cx,
                    ))
                    .child(
                        icon_button(
                            "album-more-actions",
                            AppIcon::More,
                            t!("More actions"),
                            tokens::ICON_BUTTON_LG,
                        )
                        .dropdown_menu(move |menu, _, cx| {
                            let offline_label = offline_label.clone();
                            album_app
                                .update(cx, |_, cx| {
                                    let mut menu =
                                        menu.item(
                                            gpui_kit::component::menu::PopupMenuItem::new(t!(
                                                "Add to playlist…"
                                            ))
                                            .disabled(playlists_editing || actions_disabled)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.choose_playlist(
                                                    crate::playlist::song_ids(
                                                        this.state.album_details.songs(),
                                                    ),
                                                    window,
                                                    cx,
                                                );
                                            })),
                                        );
                                    if show_album_offline {
                                        menu =
                                            menu.item(
                                                gpui_kit::component::menu::PopupMenuItem::new(
                                                    offline_label,
                                                )
                                                .disabled(offline_disabled)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    let tracks =
                                                        this.state.album_details.songs().to_vec();
                                                    if all_pinned {
                                                        this.unpin_songs_offline(&tracks);
                                                    } else {
                                                        this.pin_songs_offline(tracks, None);
                                                    }
                                                    cx.notify();
                                                })),
                                            );
                                    }
                                    menu
                                })
                                .expect("app owns album actions menu")
                        }),
                    )
                    .into_any_element(),
                collapsed_meta: Some(
                    div()
                        .truncate()
                        .child(collapsed_meta_parts)
                        .into_any_element(),
                ),
                collapsed_actions: Some(
                    h_flex()
                        .gap_1p5()
                        .items_center()
                        .child(
                            round_play_button(
                                "play-album-collapsed",
                                PlayerIcon::Play,
                                t!("Play album"),
                                tokens::PLAY_BUTTON_COMPACT,
                                cx,
                            )
                            .disabled(actions_disabled)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.play_song_at_scope(SongScope::AlbumDetail, 0);
                                cx.notify();
                            })),
                        )
                        .child(
                            icon_button(
                                "append-album-collapsed",
                                AppIcon::Queue,
                                t!("Append all"),
                                tokens::ICON_BUTTON_MD,
                            )
                            .disabled(actions_disabled)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.append_songs_at_scope(SongScope::AlbumDetail);
                                cx.notify();
                            })),
                        )
                        .child(self.favorite_button_sized(
                            FavoriteKind::Album,
                            &album.id,
                            tokens::ICON_BUTTON_MD,
                            cx,
                        ))
                        .into_any_element(),
                ),
            },
            window,
            cx,
        );
        v_flex()
            .h_full()
            .min_h_0()
            .child(hero)
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .px(px(padding))
                    .pb(px(player_clearance))
                    .gap_3()
                    .when(self.state.album_details.failed(), |this| {
                        this.child(
                            self.render_retry_row("retry-album-details", cx, |this, cx| {
                                this.load_album_details();
                                cx.notify();
                            }),
                        )
                    })
                    .child(if self.state.album_details.loading() {
                        self.render_list_skeleton(6, cx)
                    } else {
                        self.render_song_list(SongScope::AlbumDetail, cx)
                    }),
            )
            .into_any_element()
    }

    pub(in crate::app) fn render_playlist_detail(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let Some(playlist) = self.state.playlists.playlist() else {
            return div().child(t!("Playlist not found")).into_any_element();
        };
        let rename = playlist.clone();
        let delete = playlist.clone();
        let bilibili = self.browsing_bilibili();
        let read_only = bilibili || !crate::playlist::can_edit(playlist, &self.config.username);
        let edit_disabled =
            read_only || self.state.playlists.editing() || self.state.playlists.detail_loading();
        let playback_disabled =
            self.state.playlists.songs().is_empty() || !self.state.playlists.detail_ready();
        let layout = self.shell_layout(window);
        let padding = layout.page_padding;
        let player_clearance = layout.player_clearance();
        let app = cx.entity().downgrade();
        let show_offline_action = !self.browsing_local_folder();
        let songs = self.state.playlists.songs();
        let all_pinned =
            !songs.is_empty() && songs.iter().all(|song| self.song_is_pinned_offline(song));
        let any_downloading = songs.iter().any(|song| {
            self.song_offline_status(song) == crate::offline::OfflineTrackStatus::Downloading
        });
        let offline_label = if any_downloading {
            t!("Downloading…")
        } else if all_pinned {
            t!("Saved offline")
        } else {
            t!("Download offline")
        };
        let offline_disabled =
            playback_disabled || any_downloading || (self.offline_mode_active() && !all_pinned);
        let pl_snapshot = playlist.clone();
        let refresh_disabled =
            self.state.playlists.editing() || self.state.playlists.detail_loading();
        let show_load_status = self.state.playlists.editing()
            || !self.state.playlists.detail_ready()
            || self.state.playlists.detail_error().is_some()
            || read_only;

        let hero = self.render_detail_hero_for_scope(
            SongScope::PlaylistDetail,
            DetailHero {
                kind: if bilibili {
                    t!("Bilibili favorite folder")
                } else {
                    t!("Playlist")
                }
                .into(),
                title: playlist.name.clone().into(),
                cover_id: playlist.cover_art.clone(),
                round_cover: false,
                wide_cover: bilibili,
                meta: div()
                    .child(crate::app::playlists::detail_view::playlist_track_label(
                        &self.state.playlists,
                        bilibili,
                    ))
                    .into_any_element(),
                actions: h_flex()
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .child(
                        round_play_button(
                            "play-playlist",
                            PlayerIcon::Play,
                            t!("Play all"),
                            tokens::DETAIL_PLAY_BUTTON,
                            cx,
                        )
                        .disabled(playback_disabled)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.play_playlist_all();
                            cx.notify();
                        })),
                    )
                    .child(
                        icon_button(
                            "playlist-more-actions",
                            AppIcon::More,
                            t!("More actions"),
                            tokens::ICON_BUTTON_LG,
                        )
                        .dropdown_menu(move |menu, _, cx| {
                            let rename = rename.clone();
                            let delete = delete.clone();
                            let pl_snapshot = pl_snapshot.clone();
                            let offline_label = offline_label.clone();
                            app.update(cx, |_, cx| {
                                let mut menu = menu.item(
                                    gpui_kit::component::menu::PopupMenuItem::new(t!("Append all"))
                                        .disabled(playback_disabled)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.append_playlist_all();
                                            cx.notify();
                                        })),
                                );
                                if show_offline_action {
                                    menu = menu.item(
                                        gpui_kit::component::menu::PopupMenuItem::new(
                                            offline_label,
                                        )
                                        .disabled(offline_disabled)
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                let tracks = this.state.playlists.songs().to_vec();
                                                if all_pinned {
                                                    this.unpin_songs_offline(&tracks);
                                                } else {
                                                    this.pin_songs_offline(
                                                        tracks,
                                                        Some(pl_snapshot.clone()),
                                                    );
                                                }
                                                cx.notify();
                                            }),
                                        ),
                                    );
                                }
                                menu = menu.item(
                                    gpui_kit::component::menu::PopupMenuItem::new(t!(
                                        "Refresh playlist"
                                    ))
                                    .disabled(refresh_disabled)
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.load_playlist_detail();
                                            cx.notify();
                                        },
                                    )),
                                );
                                if !bilibili {
                                    menu = menu
                                        .separator()
                                        .item(
                                            gpui_kit::component::menu::PopupMenuItem::new(t!(
                                                "Rename"
                                            ))
                                            .disabled(edit_disabled)
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.name_playlist(
                                                    Some(rename.clone()),
                                                    vec![],
                                                    window,
                                                    cx,
                                                )
                                            })),
                                        )
                                        .item(
                                            gpui_kit::component::menu::PopupMenuItem::new(t!(
                                                "Delete"
                                            ))
                                            .disabled(edit_disabled)
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.delete_playlist(delete.clone(), window, cx)
                                            })),
                                        );
                                }
                                menu
                            })
                            .expect("app owns playlist actions menu")
                        }),
                    )
                    .child(self.render_playlist_search(window, cx))
                    .when(self.state.playlists.search.expanded, |this| {
                        this.child(self.render_playlist_search_feedback(cx))
                    })
                    .into_any_element(),
                collapsed_meta: None,
                collapsed_actions: Some(
                    h_flex()
                        .gap_1p5()
                        .items_center()
                        .child(
                            round_play_button(
                                "play-playlist-collapsed",
                                PlayerIcon::Play,
                                t!("Play all"),
                                tokens::PLAY_BUTTON_COMPACT,
                                cx,
                            )
                            .disabled(playback_disabled)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.play_playlist_all();
                                cx.notify();
                            })),
                        )
                        .child(
                            icon_button(
                                "append-playlist-collapsed",
                                AppIcon::Queue,
                                t!("Append all"),
                                tokens::ICON_BUTTON_MD,
                            )
                            .disabled(playback_disabled)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.append_playlist_all();
                                cx.notify();
                            })),
                        )
                        .into_any_element(),
                ),
            },
            window,
            cx,
        );
        v_flex()
            .h_full()
            .min_h_0()
            .child(hero)
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .px(px(padding))
                    .pb(px(player_clearance))
                    .gap_2()
                    .when(show_load_status, |this| {
                        this.child(self.render_playlist_status(bilibili, read_only, cx))
                    })
                    .child(self.render_song_list(SongScope::PlaylistDetail, cx)),
            )
            .into_any_element()
    }
}
