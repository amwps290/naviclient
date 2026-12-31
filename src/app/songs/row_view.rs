//! Song row layout, current/selected highlights and event targets.

use super::row_actions::{SongDrag, SongRowTarget};
use super::source_badge::SourceBadge;
use crate::app::prelude::*;
use crate::app::shell::view_helpers::item_instance_key;
use crate::offline::OfflineTrackStatus;
use crate::playlist::can_edit;
use interaction::RowState;

mod interaction;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
pub(super) struct RowLayout {
    pub(super) compact_columns: bool,
    pub(super) keyboard: bool,
    pub(super) mixed: bool,
}

struct TrackBadges {
    origin: Option<SharedString>,
    offline: OfflineTrackStatus,
    source: Option<SourceBadge>,
}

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
    fn row_subtitle(
        &self,
        scope: SongScope,
        compact: bool,
        song: &Song,
        key: &str,
        cx: &Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if !compact && scope == SongScope::AlbumDetail && song.bilibili_part.is_none() {
            return None;
        }
        // In compact lists there is no separate artist column. Keep the
        // original navigation targets, but don't repeat the album in its own list.
        let artist = compact && song.bilibili_part.is_none() && !song.artist.trim().is_empty();
        let album = !artist
            || (!scope.is_drawer()
                && scope != SongScope::AlbumDetail
                && !song.album.trim().is_empty());
        Some(
            h_flex()
                .min_w_0()
                .gap(px(4.0))
                .when(artist, |this| {
                    this.child(self.song_artist_link(format!("song-row-artist-{key}"), song, cx))
                })
                .when(artist && album, |this| {
                    this.child(div().flex_none().child("·"))
                })
                .when(album, |this| {
                    let name = if song.album.trim().is_empty() {
                        t!("Unknown album").to_string()
                    } else {
                        song.album.clone()
                    };
                    this.child(self.song_album_link(
                        format!("song-row-album-{key}"),
                        name,
                        song,
                        cx,
                    ))
                })
                .into_any_element(),
        )
    }

    /// Resolve the live scoped row or queue occurrence when handling an event.
    pub(super) fn render_song_row(
        &self,
        scope: SongScope,
        index: usize,
        layout: RowLayout,
        playback: &PlaybackState,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let RowLayout {
            compact_columns,
            keyboard,
            mixed,
        } = layout;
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
        let Some(songs) = self.state.songs_for_scope(scope) else {
            return div().into_any_element();
        };
        let Some(song) = songs.get(index) else {
            return div().into_any_element();
        };
        let total = songs.len();
        let media_id = song
            .media_key()
            .map(|key| key.cache_key())
            .unwrap_or_else(|| song.id.clone());
        let original_index = songs.original_index(index).unwrap_or(index);
        let key = item_instance_key(scope.id(), "song", original_index, &media_id);
        let menu_app = cx.entity().downgrade();
        let button_menu_app = menu_app.clone();
        let density = self.config.song_list_density;
        let offline = self.song_offline_status(song);
        let badge = self.row_source_badge(scope, song, mixed, offline);
        let row_state = RowState::new(&self.state, scope, index, song, playback, keyboard, density)
            .with_badge(badge.as_ref());
        let current = row_state.current;
        let p = palette(cx);
        let dark = cx.theme().is_dark();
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
                !self.offline_mode_active()
                    && !self.state.playlists.search.filtered()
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
        let row = row_state
            .surface(
                &key,
                row_group.clone(),
                drag_label.clone(),
                position_text,
                cx,
                move |this, action, cx| {
                    this.click_song_row(target, action);
                    cx.notify();
                },
            )
            .gap(if queue_drawer { px(8.0) } else { px(12.0) })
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
        row.when(scope.shows_row_cover(), |row| {
            row.child(
                div()
                    .size(px(density.cover_column()))
                    .flex_none()
                    .rounded(px(tokens::radius::CONTROL))
                    .border_1()
                    .border_color(cover_border)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(self.render_song_cover_styled(
                        song,
                        density.cover_size(),
                        tokens::radius::CONTROL - 1.0,
                        Vec::new(),
                    )),
            )
        })
        .child(track_text(
            song.title.clone(),
            current,
            compact_columns,
            self.row_subtitle(scope, compact_columns, song, &key, cx),
            TrackBadges {
                origin: recommendation_label.map(Into::into),
                offline,
                source: badge,
            },
            cx,
        ))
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
                .w(px(scope.action_column_width(compact_columns)))
                .items_center()
                .justify_end()
                .gap(px(2.0))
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
                        && (scope != SongScope::LocalPlaylist || song.source.is_some())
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
                    .w(px(scope.action_column_width(compact_columns)))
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
}

/// Keep the title and offline status on the first line. The source and
/// recommendation chips share a bounded portion of the second line.
fn track_text(
    title: String,
    current: bool,
    compact: bool,
    subtitle: Option<gpui_kit::AnyElement>,
    badges: TrackBadges,
    cx: &App,
) -> gpui_kit::Div {
    let TrackBadges {
        origin,
        offline,
        source,
    } = badges;
    let has_source = source.is_some();
    let p = palette(cx);
    v_flex()
        .flex_1()
        .flex_grow(3.0)
        .min_w_0()
        .gap(px(2.0))
        .child(
            h_flex()
                .min_w_0()
                .gap(px(6.0))
                .child(
                    div()
                        .debug_selector(|| "row-title".into())
                        .flex_1()
                        .min_w_0()
                        .text_size(px(tokens::BODY))
                        .font_weight(if current {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if current { p.brand } else { p.text })
                        .line_height(px(20.0))
                        .truncate()
                        .child(title),
                )
                .when(offline != OfflineTrackStatus::NotPinned, |this| {
                    let ready = offline == OfflineTrackStatus::Ready;
                    let color = if ready { p.online } else { p.brand };
                    let label: SharedString = if ready {
                        t!("Saved offline")
                    } else {
                        t!("Downloading")
                    }
                    .into();
                    let badge = div()
                        .id("song-offline")
                        .flex_none()
                        .text_color(color)
                        .aria_label(label.clone())
                        .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx));
                    if compact {
                        let icon = if ready {
                            Icon::new(AppIcon::Download)
                        } else {
                            Icon::new(KitIcon::LoaderCircle)
                        };
                        this.child(badge.child(icon.with_size(px(14.0))))
                    } else {
                        this.child(
                            badge
                                .px_1p5()
                                .py_0p5()
                                .rounded_full()
                                .bg(color.opacity(0.12))
                                .text_size(px(10.0))
                                .font_weight(FontWeight::MEDIUM)
                                .child(if ready {
                                    t!("Offline")
                                } else {
                                    t!("Downloading")
                                }),
                        )
                    }
                }),
        )
        .when_some(subtitle, |this, subtitle| {
            this.child(
                h_flex()
                    .min_w_0()
                    .gap(px(4.0))
                    .text_size(px(tokens::META))
                    .line_height(px(18.0))
                    .text_color(p.text_secondary)
                    .child(
                        div().flex_1().min_w_0().overflow_hidden().child(
                            match source.as_ref().and_then(SourceBadge::reason_view) {
                                Some((reason, detail)) => div()
                                    .id("row-unavailable")
                                    .debug_selector(|| "row-unavailable".into())
                                    .text_color(cx.theme().danger)
                                    .truncate()
                                    .child(reason)
                                    .tooltip(move |window, cx| {
                                        Tooltip::new(detail.clone()).build(window, cx)
                                    })
                                    .into_any_element(),
                                None => subtitle,
                            },
                        ),
                    )
                    .when_some(source, |this, badge| {
                        this.child(badge.render(origin.is_some(), cx))
                    })
                    .when_some(origin, |this, label| {
                        this.child(
                            div()
                                .id("song-origin")
                                .debug_selector(|| "row-origin".into())
                                .max_w(relative(if has_source { 0.24 } else { 0.5 }))
                                .min_w_0()
                                .truncate()
                                .px(px(5.0))
                                .rounded_full()
                                .bg(p.brand_soft)
                                .text_size(px(11.0))
                                .line_height(px(16.0))
                                .text_color(p.brand)
                                .child(label.clone())
                                .tooltip(move |window, cx| {
                                    Tooltip::new(label.clone()).build(window, cx)
                                }),
                        )
                    }),
            )
        })
}
