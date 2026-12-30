//! Song row layout, current/selected highlights and event targets.

use super::list::SongList;
use super::row_actions::{SongDrag, SongRowTarget};
use crate::app::prelude::*;
use crate::app::shell::view_helpers::{
    item_instance_key, song_row_click_action, SongRowClickAction, SONG_ROW_HEIGHT,
};
use crate::playlist::can_edit;

struct SongDragPreview {
    label: SharedString,
}

impl Render for SongDragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        div()
            .px_3()
            .py_1p5()
            .rounded(px(tokens::radius::CONTROL))
            .bg(p.raised.opacity(0.96))
            .border_1()
            .border_color(p.brand.opacity(0.55))
            .text_size(px(tokens::CAPTION))
            .text_color(p.text)
            .child(self.label.clone())
    }
}

impl NavidromeApp {
    /// Resolve the live scoped row or queue occurrence when handling an event.
    pub(in crate::app) fn render_song_row(
        &self,
        scope: SongScope,
        index: usize,
        compact_columns: bool,
        playback: &PlaybackState,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let editable = scope == SongScope::Queue;
        let Some(target) = SongRowTarget::capture(&self.state, scope, index) else {
            return div().into_any_element();
        };
        let queue_drawer = scope.is_drawer() && self.state.queue_drawer_open;
        let recommendation_label = (scope == SongScope::Queue)
            .then(|| self.state.queue.origin(index))
            .flatten()
            .and_then(|origin| match origin {
                QueueOrigin::DailyMix => Some(t!("Daily Mix")),
                QueueOrigin::SongRadio => Some(t!("Song radio")),
                QueueOrigin::ArtistRadio => Some(t!("Artist radio")),
                QueueOrigin::AutoContinue => Some(t!("Auto")),
                QueueOrigin::Manual | QueueOrigin::Playlist => None,
            });
        let Some(song) = self.song_for_scope(scope, index) else {
            return div().into_any_element();
        };
        let total = self.state.songs_for_scope(scope).map_or(0, SongList::len);
        let media_id = song
            .media_key()
            .map(|key| key.cache_key())
            .unwrap_or_else(|| song.id.clone());
        let original_index = self
            .state
            .songs_for_scope(scope)
            .and_then(|songs| songs.original_index(index))
            .unwrap_or(index);
        let key = item_instance_key(scope.id(), "song", original_index, &media_id);
        let menu_app = cx.entity().downgrade();
        let button_menu_app = menu_app.clone();
        let current_song = self
            .state
            .now_playing
            .as_ref()
            .is_some_and(|playing| playing.id == song.id && playing.source == song.source);
        let current = if scope == SongScope::History {
            index == 0 && current_song
        } else {
            current_song && (!editable || self.state.queue_index == Some(index))
        };
        let animated = current && playback.active && !playback.paused;
        let p = palette(cx);
        let album = if song.album.trim().is_empty() {
            t!("Unknown album").to_string()
        } else {
            song.album.clone()
        };
        let keyboard_selected =
            self.state
                .song_selection
                .cursor()
                .is_some_and(|(selected_scope, selected_index)| {
                    selected_scope == scope && selected_index == index
                });
        let multi_selected = self.state.song_selection.contains(scope, index);
        // 高亮优先级：多选 > 列表光标 > 正在播放，三者都用品牌淡底；
        // 已带状态的行悬浮时不再变色，文字对比度始终有保证。
        let highlighted = multi_selected || keyboard_selected || current;
        // uniform_list 把每行当作独立根元素布局（Definite 可用宽度），
        // 不会像普通容器那样横向拉伸，必须显式 w_full：否则行宽收缩为
        // 内容宽度，行尾按钮、悬停/正在播放高亮都无法纵向对齐。
        let dark = cx.theme().is_dark();
        let hover_bg = if dark {
            hsla(0.0, 0.0, 1.0, 0.045)
        } else {
            p.sunken.opacity(0.82)
        };
        let cover_border = if dark {
            hsla(0.0, 0.0, 1.0, 0.08)
        } else {
            p.border.opacity(0.75)
        };
        let row_group: SharedString = format!("song-row-{key}").into();
        let reorderable = match scope {
            SongScope::Queue => true,
            SongScope::LocalPlaylist => self.state.reorderable_local_playlist_id().is_some(),
            SongScope::PlaylistDetail => {
                !self.state.playlists.search.filtered()
                    && !self.state.song_sort.is_sorted(scope)
                    && !self.state.playlists.editing()
                    && !self.state.playlists.detail_loading()
                    && self
                        .state
                        .playlists
                        .playlist()
                        .is_some_and(|playlist| can_edit(playlist, &self.config.username))
            }
            _ => false,
        };
        let drag_label: SharedString = format!("{} — {}", song.title, song.artist).into();
        let row = h_flex()
            .id(SharedString::from(key.clone()))
            .group(row_group.clone())
            .w_full()
            .h(px(SONG_ROW_HEIGHT))
            .px_3()
            .gap(if queue_drawer { px(8.0) } else { px(12.0) })
            .relative()
            .rounded(px(tokens::radius::ROW))
            .when(highlighted, |this| this.bg(p.brand_soft))
            .when(!highlighted, |this| {
                this.hover(move |style| style.bg(hover_bg))
            })
            // 当前播放歌曲使用内收圆角强调竖条，不破坏行容器圆角。
            .when(current, |this| {
                this.child(
                    div()
                        .absolute()
                        .left(px(3.0))
                        .top(px(11.0))
                        .bottom(px(11.0))
                        .w(px(3.0))
                        .rounded_full()
                        .bg(p.brand),
                )
            })
            .cursor_pointer()
            .aria_label(drag_label.clone())
            .aria_selected(highlighted)
            .when(reorderable, |this| {
                this.on_drag(
                    SongDrag {
                        target,
                        local_playlist_id: if scope == SongScope::LocalPlaylist {
                            self.state
                                .reorderable_local_playlist_id()
                                .map(str::to_owned)
                        } else {
                            None
                        },
                        label: drag_label.clone(),
                    },
                    |drag, _, _, cx| {
                        cx.new(|_| SongDragPreview {
                            label: drag.label.clone(),
                        })
                    },
                )
                .on_drop(cx.listener(move |this, drag: &SongDrag, _, cx| {
                    this.drop_song_on_row(drag, target, cx);
                }))
            });
        let position_text = if scope == SongScope::AlbumDetail {
            let track = song
                .track
                .filter(|t| *t > 0)
                .map(|t| t as usize)
                .unwrap_or(original_index + 1);
            match song.disc.filter(|d| *d > 1) {
                Some(disc) => format!("{disc}-{track}"),
                None => track.to_string(),
            }
        } else {
            (original_index + 1).to_string()
        };
        let position_indicator = if multi_selected {
            div()
                .size(px(22.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(tokens::radius::CONTROL))
                .bg(p.brand)
                .child(
                    Icon::new(KitIcon::Check)
                        .with_size(px(13.0))
                        .text_color(p.on_brand),
                )
                .into_any_element()
        } else if current {
            self.render_playing_indicator(&key, true, animated, cx)
        } else {
            div()
                .w_full()
                .whitespace_nowrap()
                .text_size(px(tokens::CAPTION))
                .font_family(cx.theme().mono_font_family.clone())
                .text_center()
                .font_weight(if keyboard_selected {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if keyboard_selected {
                    p.brand
                } else {
                    p.text_muted
                })
                .child(position_text)
                .into_any_element()
        };
        row.child(
            div()
                .w(px(32.0))
                .h_full()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(position_indicator),
        )
        .when(scope.shows_row_cover(), |row| {
            row.child(
                div()
                    .w(px(42.0))
                    .h(px(42.0))
                    .flex_none()
                    .rounded(px(tokens::radius::CONTROL))
                    .border_1()
                    .border_color(cover_border)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(self.render_song_cover_styled(
                        song,
                        40.0,
                        tokens::radius::CONTROL - 1.0,
                        Vec::new(),
                    )),
            )
        })
        .child(
            h_flex()
                .flex_1()
                .flex_grow(3.0)
                .min_w_0()
                .gap_2()
                .text_color(if current { p.brand } else { p.text })
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.0))
                        .child(
                            h_flex()
                                .min_w_0()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(tokens::BODY))
                                        .font_weight(if current {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::MEDIUM
                                        })
                                        .line_height(rems(1.25))
                                        .truncate()
                                        .child(song.title.clone()),
                                )
                                .when_some(recommendation_label, |this, label| {
                                    this.child(
                                        div()
                                            .flex_none()
                                            .px_1p5()
                                            .py_0p5()
                                            .rounded_full()
                                            .bg(p.brand_soft)
                                            .text_size(px(tokens::CAPTION))
                                            .text_color(p.brand)
                                            .child(label),
                                    )
                                })
                                .when(
                                    matches!(
                                        self.song_offline_status(song),
                                        crate::offline::OfflineTrackStatus::Ready
                                            | crate::offline::OfflineTrackStatus::Downloading
                                    ),
                                    |this| {
                                        let ready = self.song_offline_status(song)
                                            == crate::offline::OfflineTrackStatus::Ready;
                                        this.child(
                                            div()
                                                .flex_none()
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded_full()
                                                .bg(if ready {
                                                    p.online.opacity(0.14)
                                                } else {
                                                    p.brand_soft
                                                })
                                                .text_size(px(10.0))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(if ready { p.online } else { p.brand })
                                                .child(if ready {
                                                    t!("Offline")
                                                } else {
                                                    t!("Downloading")
                                                }),
                                        )
                                    },
                                ),
                        )
                        .when(
                            scope != SongScope::AlbumDetail
                                || compact_columns
                                || song.bilibili_part.is_some(),
                            |this| {
                                let show_artist = (queue_drawer
                                    || (scope == SongScope::AlbumDetail && compact_columns))
                                    && song.bilibili_part.is_none();
                                this.child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(tokens::META))
                                        .text_color(p.text_secondary)
                                        .line_height(rems(1.2))
                                        .when(show_artist, |this| {
                                            this.child(self.song_artist_link(
                                                SharedString::from(format!(
                                                    "song-row-artist-{key}"
                                                )),
                                                song,
                                                cx,
                                            ))
                                        })
                                        .when(!show_artist, |this| {
                                            this.child(self.song_album_link(
                                                SharedString::from(format!("song-row-album-{key}")),
                                                album,
                                                song,
                                                cx,
                                            ))
                                        }),
                                )
                            },
                        ),
                ),
        )
        .when(!compact_columns, |row| {
            row.child(
                div()
                    .flex_1()
                    .flex_grow(2.0)
                    .max_w(px(200.0))
                    .min_w_0()
                    .text_size(px(tokens::META))
                    .text_color(p.text_secondary)
                    .child(self.song_artist_link(
                        SharedString::from(format!("song-row-artist-{key}")),
                        song,
                        cx,
                    )),
            )
        })
        .when(!queue_drawer, |row| {
            row.child(
                div()
                    .w(px(if compact_columns { 48.0 } else { 64.0 }))
                    .text_size(px(tokens::CAPTION))
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_right()
                    .text_color(p.text_muted)
                    .child(format_duration(song.duration)),
            )
        })
        .child({
            let actions = h_flex()
                .flex_none()
                .h_full()
                .w(px(match (editable, compact_columns) {
                    (true, true) | (false, true) => 56.0,
                    (true, false) => 124.0,
                    (false, false) => 100.0,
                }))
                .items_center()
                .justify_end()
                .gap_0p5()
                .when(editable && !compact_columns, |slot| {
                    slot.child(
                        icon_button(
                            SharedString::from(format!("queue-up-{key}")),
                            AppIcon::ChevronUp,
                            t!("Move up"),
                            tokens::ICON_BUTTON_XS,
                        )
                        .disabled(index == 0)
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.move_queue_row(target, -1);
                            cx.notify();
                        })),
                    )
                    .child(
                        icon_button(
                            SharedString::from(format!("queue-down-{key}")),
                            AppIcon::ChevronDown,
                            t!("Move down"),
                            tokens::ICON_BUTTON_XS,
                        )
                        .disabled(index + 1 >= total)
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.move_queue_row(target, 1);
                            cx.notify();
                        })),
                    )
                })
                .when(editable, |slot| {
                    slot.child(
                        icon_button(
                            SharedString::from(format!("queue-remove-{key}")),
                            AppIcon::Close,
                            t!("Remove from queue"),
                            tokens::ICON_BUTTON_XS,
                        )
                        .text_color(p.text_secondary)
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.remove_queue_row(target);
                            cx.notify();
                        })),
                    )
                })
                .when(
                    !editable
                        && !compact_columns
                        && self.browsing_owns_song(song)
                        && self
                            .api
                            .as_ref()
                            .is_some_and(|api| api.capabilities().favorite_write),
                    |slot| {
                        let starred = self
                            .state
                            .favorites
                            .is_starred(&FavoriteKey::new(FavoriteKind::Song, &song.id));
                        slot.child(
                            div()
                                .flex_none()
                                .when(!starred, |this| {
                                    this.opacity(0.0)
                                        .group_hover(row_group.clone(), |style| style.opacity(1.0))
                                })
                                .child(self.favorite_button(FavoriteKind::Song, &song.id, cx)),
                        )
                    },
                )
                .when(!editable, |slot| {
                    slot.child(
                        div()
                            .flex_none()
                            .when(!queue_drawer, |this| {
                                this.opacity(0.0)
                                    .group_hover(row_group.clone(), |style| style.opacity(1.0))
                            })
                            .child(
                                icon_button(
                                    SharedString::from(format!("play-song-{key}")),
                                    PlayerIcon::Play,
                                    t!("Play"),
                                    tokens::ICON_BUTTON_XS,
                                )
                                .disabled(!self.state.song_scope_ready(scope))
                                .text_color(if current { p.brand } else { p.text_secondary })
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.click_song_row(target, SongRowClickAction::Play);
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                })
                .child(
                    div()
                        .id(SharedString::from(format!("song-actions-trigger-{key}")))
                        .opacity(0.6)
                        .group_hover(row_group.clone(), |style| style.opacity(1.0))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            icon_button(
                                SharedString::from(format!("song-menu-{key}")),
                                IconName::Ellipsis,
                                t!("Song actions"),
                                tokens::ICON_BUTTON_XS,
                            )
                            .text_color(p.text_secondary)
                            .dropdown_menu(move |menu, _, cx| {
                                button_menu_app
                                    .update(cx, |this, cx| {
                                        let Some((scope, index)) = target.resolve(&this.state)
                                        else {
                                            return menu;
                                        };
                                        let Some(context) = this.song_menu_context(scope, index)
                                        else {
                                            return menu;
                                        };
                                        this.song_menu(menu, context, cx)
                                    })
                                    .expect("app owns song menu")
                            }),
                        ),
                );
            if queue_drawer {
                div()
                    .relative()
                    .flex_none()
                    .w(px(56.0))
                    .h_full()
                    .child(
                        h_flex()
                            .size_full()
                            .items_center()
                            .justify_end()
                            .text_size(px(tokens::CAPTION))
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(p.text_muted)
                            .group_hover(row_group.clone(), |style| style.opacity(0.0))
                            .child(format_duration(song.duration)),
                    )
                    .child(
                        h_flex()
                            .absolute()
                            .inset_0()
                            .items_center()
                            .justify_end()
                            .opacity(0.0)
                            .group_hover(row_group, |style| style.opacity(1.0))
                            .child(actions),
                    )
                    .into_any_element()
            } else {
                actions.into_any_element()
            }
        })
        .on_click(
            cx.listener(move |this, event: &gpui_kit::ClickEvent, _, cx| {
                this.click_song_row(
                    target,
                    song_row_click_action(event.modifiers(), event.click_count()),
                );
                cx.notify();
            }),
        )
        .context_menu(move |menu, _, cx| {
            menu_app
                .update(cx, |this, cx| {
                    let Some((scope, index)) = target.resolve(&this.state) else {
                        return menu;
                    };
                    let context = this.song_menu_context(scope, index);
                    let Some(context) = context else {
                        return menu;
                    };
                    this.song_menu(menu, context, cx)
                })
                .unwrap_or_else(|_| unreachable!("app outlives its rows"))
        })
        .into_any_element()
    }

    pub(in crate::app) fn render_playing_indicator(
        &self,
        song_id: &str,
        current: bool,
        animated: bool,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        if !current {
            if self.state.hovered_item.as_deref() == Some(song_id) {
                return Icon::new(PlayerIcon::Play)
                    .size(px(15.0))
                    .text_color(palette(cx).text_muted)
                    .into_any_element();
            }
            return div().w(px(16.0)).h(px(16.0)).flex_none().into_any_element();
        }

        let bar_heights = [7.0_f32, 13.0_f32, 9.0_f32];
        h_flex()
            .w(px(16.0))
            .h(px(16.0))
            .flex_none()
            .items_end()
            .justify_center()
            .gap(px(2.0))
            .children(bar_heights.into_iter().enumerate().map(|(index, height)| {
                let bar = div()
                    .w(px(3.0))
                    .h(px(height))
                    .rounded_full()
                    .bg(palette(cx).brand);

                if animated {
                    let phase = index as f32 * 0.23;
                    bar.with_animation(
                        SharedString::from(format!("playing-{song_id}-{index}")),
                        Animation::new(Duration::from_millis(720))
                            .repeat()
                            .with_easing(move |delta| {
                                let shifted = (delta + phase) % 1.0;
                                1.0 - (shifted * 2.0 - 1.0).abs()
                            }),
                        |bar, delta| bar.h(px(4.0 + delta * 10.0)),
                    )
                    .into_any_element()
                } else {
                    bar.opacity(0.7).into_any_element()
                }
            }))
            .into_any_element()
    }
}
