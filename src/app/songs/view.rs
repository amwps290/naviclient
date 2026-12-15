//! Virtualized song lists, headers, scroll layout and multi-selection toolbar.

use crate::app::prelude::*;
use crate::app::shell::view_helpers::{compact_song_columns, SONG_ROW_HEIGHT};

impl NavidromeApp {
    pub(in crate::app) fn render_song_list(
        &self,
        scope: SongScope,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let editable = scope == SongScope::Queue;
        // uniform_list 视口虚拟化：只构建可见行，长列表不再一次性挂载全部元素，
        // 滚动多久元素树就只有多大，与列表总长度无关。
        let Some(songs) = self.state.songs_for_scope(scope) else {
            return div().into_any_element();
        };
        if songs.is_empty() {
            if scope == SongScope::PlaylistDetail {
                return div()
                    .flex_1()
                    .min_h_0()
                    .track_focus(&self.playlist_list_focus)
                    .tab_index(0)
                    .child(
                        crate::app::playlists::search_view::render_playlist_search_empty(
                            &self.state.playlists,
                            cx,
                        ),
                    )
                    .into_any_element();
            }
            return render_empty_song_list(
                t!("No tracks here yet").to_string(),
                t!("Tracks will appear here when they are available.").to_string(),
                cx,
            );
        }
        let handle = self.song_list_scroll(scope);
        let list_width = f32::from(self.content_scroll_handle.bounds().size.width);
        let queue_drawer = scope.is_drawer() && self.state.queue_drawer_open;
        let compact_columns = queue_drawer || compact_song_columns(list_width);
        // 专辑 / 播放列表详情和队列页中表格占满剩余高度（表头固定，列表内部滚动）；
        // 收藏与搜索页的歌曲表格与其他分区共存，限制高度独立滚动。
        let fill = scope.fills_viewport();
        let rows = cx.processor(move |this, range: Range<usize>, _window, cx| {
            let playback = this.audio.state();
            range
                .map(|index| this.render_song_row(scope, index, compact_columns, &playback, cx))
                .collect::<Vec<_>>()
        });
        // 限高模式：显式给出列表高度 min(行数×行高, 视口)，不依赖 max_h。
        // taffy 计算自动高度父容器的内容尺寸时会忽略 max 约束（ContentSize
        // 模式不套用 min/max），Infer+max_h 会让列表按全部内容高度参与布局。
        let viewport = self.content_scroll_handle.bounds().size.height;
        let cap = if viewport > px(0.0) {
            (viewport - px(32.0)).max(px(300.0))
        } else {
            px(600.0)
        };
        let capped_height = px((songs.len() as f32 * SONG_ROW_HEIGHT).min(f32::from(cap)));
        let list = uniform_list(
            SharedString::from(format!("song-list-{scope}")),
            songs.len(),
            rows,
        )
        .track_scroll(&handle)
        .on_scroll_wheel(cx.listener(move |this, _: &ScrollWheelEvent, _, cx| {
            this.maybe_load_visible_song_covers();
            if matches!(
                scope,
                SongScope::PlaylistDetail | SongScope::LocalPlaylist | SongScope::AlbumDetail
            ) {
                let entity = cx.entity().downgrade();
                cx.defer(move |cx| {
                    let _ = entity.update(cx, |this, cx| {
                        if this.sync_detail_hero_collapse(scope) {
                            cx.notify();
                        }
                    });
                });
            }
        }))
        .when(fill, |list| list.flex_1().min_h_0())
        .when(!fill, |list| list.h(capped_height));
        v_flex()
            .relative()
            .w_full()
            .overflow_hidden()
            .when(scope == SongScope::PlaylistDetail, |this| {
                this.track_focus(&self.playlist_list_focus)
                    .tab_index(0)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            this.playlist_list_focus.focus(window, cx);
                        }),
                    )
            })
            .when(fill, |this| this.flex_1().min_h_0())
            .when(self.multi_selection_count(scope) > 0, |this| {
                this.child(self.render_multi_action_bar(scope, cx))
            })
            .when(!queue_drawer, |this| {
                let p = palette(cx);
                let dark = cx.theme().is_dark();
                let header_border = if dark {
                    hsla(0.0, 0.0, 1.0, 0.07)
                } else {
                    p.border.opacity(0.8)
                };
                let active_sort = self.state.song_sort.active(scope);
                let sortable = scope.is_sortable();
                let sort_header =
                    |column: super::sort::SongSortColumn, label: SharedString, right_align: bool| {
                        let active = active_sort.filter(|s| s.column == column);
                        let indicator = active.map(|s| match s.direction {
                            super::sort::SortDirection::Asc => AppIcon::ChevronUp,
                            super::sort::SortDirection::Desc => AppIcon::ChevronDown,
                        });
                        h_flex()
                            .id(SharedString::from(format!(
                                "song-sort-{scope}-{}",
                                column.id()
                            )))
                            .items_center()
                            .gap_1()
                            .when(right_align, |el| el.justify_end())
                            .when(active.is_some(), |el| {
                                el.text_color(p.brand).font_weight(FontWeight::SEMIBOLD)
                            })
                            .when(sortable, |el| {
                                el.cursor_pointer()
                                    .rounded(px(4.0))
                                    .hover(|style| style.text_color(p.text))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.state.toggle_song_sort(scope, column);
                                        cx.notify();
                                    }))
                            })
                            .child(label)
                            .when_some(indicator, |el, icon| {
                                el.child(Icon::new(icon).with_size(px(12.0)))
                            })
                    };
                this.child(
                    h_flex()
                        .h(px(34.0))
                        .flex_none()
                        .px_3()
                        .mb_1()
                        .gap_3()
                        .items_center()
                        .border_b_1()
                        .border_color(header_border)
                        .text_size(px(tokens::CAPTION))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text_muted)
                        .child(
                            div()
                                .w(px(32.0))
                                .flex()
                                .justify_center()
                                .font_family(cx.theme().mono_font_family.clone())
                                .child(sort_header(
                                    super::sort::SongSortColumn::Track,
                                    "#".into(),
                                    false,
                                )),
                        )
                        .when(scope.shows_row_cover(), |this| {
                            this.child(div().w(px(42.0)))
                        })
                        .child(
                            div()
                                .flex_1()
                                .flex_grow(3.0)
                                .min_w_0()
                                .child(sort_header(
                                    super::sort::SongSortColumn::Title,
                                    t!("Title").into(),
                                    false,
                                )),
                        )
                        .when(!compact_columns, |this| {
                            this.child(
                                div()
                                    .flex_1()
                                    .flex_grow(2.0)
                                    .max_w(px(200.0))
                                    .min_w_0()
                                    .child(sort_header(
                                        super::sort::SongSortColumn::Artist,
                                        if self.browsing_bilibili() {
                                            t!("Uploader")
                                        } else {
                                            t!("Artist")
                                        }
                                        .into(),
                                        false,
                                    )),
                            )
                        })
                        .child(
                            div()
                                .w(px(if compact_columns { 48.0 } else { 64.0 }))
                                .child(sort_header(
                                    super::sort::SongSortColumn::Duration,
                                    t!("Time").into(),
                                    true,
                                )),
                        )
                        .child(div().w(px(match (editable, compact_columns) {
                            (true, true) | (false, true) => 60.0,
                            (true, false) => 124.0,
                            (false, false) => 100.0,
                        }))),
                )
            })
            .child(list)
            .child(Scrollbar::vertical(&handle))
            .when(
                scope == SongScope::PlaylistDetail
                    && (!self.state.playlists.search.ready()
                        || (self.state.playlists.search.filtered()
                            && !self.state.playlists.detail_ready())),
                |this| {
                    this.child(
                        div()
                            .absolute()
                            .inset_0()
                            .occlude()
                            .bg(palette(cx).page.opacity(0.45)),
                    )
                },
            )
            .into_any_element()
    }

    /// 多选操作条：显示所选数量与批量动作。收藏按钮按“是否全部
    /// 已收藏”智能切换方向。所有动作复用单曲操作的批量版本。
    pub(in crate::app) fn render_multi_action_bar(
        &self,
        scope: SongScope,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let summary = self.state.selection_summary(scope);
        let favorite_icon = if summary.all_favorited {
            AppIcon::HeartFilled
        } else {
            AppIcon::Heart
        };
        let favorite_label = if summary.all_favorited {
            t!("Unfavorite selected")
        } else {
            t!("Favorite selected")
        };
        let selected_owner = self
            .state
            .selected_song_iter(scope)
            .all(|song| self.browsing_owns_song(song));
        let capabilities = self
            .api
            .as_ref()
            .map(MusicSource::capabilities)
            .unwrap_or_default();
        let add_disabled =
            self.state.playlists.editing() || !selected_owner || !capabilities.playlist_write;
        raised_surface(
            h_flex()
                .relative()
                .h(px(44.0))
                .flex_none()
                .m_2()
                .px_3()
                .gap_2()
                .items_center(),
            tokens::radius::LARGE,
            cx,
        )
        .child(
            div()
                .text_size(px(tokens::BODY))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette(cx).brand)
                .child(t!("%{count} selected", count = summary.count)),
        )
        .child(div().flex_1())
        .child(
            icon_button(
                SharedString::from(format!("multi-play-{scope}")),
                PlayerIcon::Play,
                t!("Play selected (Enter)"),
                tokens::ICON_BUTTON_SM,
            )
            .disabled(!self.state.song_scope_ready(scope))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.play_selected_songs(scope);
                cx.notify();
            })),
        )
        .child(
            icon_button(
                SharedString::from(format!("multi-next-{scope}")),
                PlayerIcon::Next,
                t!("Play selected next"),
                tokens::ICON_BUTTON_SM,
            )
            .disabled(!self.state.song_scope_ready(scope))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected_play_next(scope);
                cx.notify();
            })),
        )
        .child(
            icon_button(
                SharedString::from(format!("multi-queue-{scope}")),
                AppIcon::Queue,
                t!("Add selected to queue"),
                tokens::ICON_BUTTON_SM,
            )
            .disabled(!self.state.song_scope_ready(scope))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected_to_queue(scope);
                cx.notify();
            })),
        )
        .child(
            ghost_button(SharedString::from(format!("multi-local-playlist-{scope}")))
                .label(t!("Add to local playlist…"))
                .compact_action()
                .on_click(cx.listener(move |this, _, window, cx| {
                    let songs = this.selected_songs(scope);
                    this.choose_local_playlist(songs, window, cx);
                })),
        )
        .when(capabilities.playlist_write, |this| {
            this.child(
                ghost_button(SharedString::from(format!("multi-playlist-{scope}")))
                    .label(t!("Add to playlist…"))
                    .disabled(add_disabled)
                    .compact_action()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this
                            .state
                            .selected_song_iter(scope)
                            .all(|song| this.browsing_owns_song(song))
                        {
                            let ids = this.state.selected_song_ids(scope);
                            this.choose_playlist(ids, window, cx);
                        }
                    })),
            )
        })
        .when(capabilities.favorite_write, |this| {
            this.child(
                icon_button(
                    SharedString::from(format!("multi-favorite-{scope}")),
                    favorite_icon,
                    favorite_label,
                    tokens::ICON_BUTTON_SM,
                )
                .disabled(!selected_owner || !capabilities.favorite_write)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.favorite_selected(scope);
                    cx.notify();
                })),
            )
        })
        .when(scope == SongScope::Queue, |this| {
            this.child(
                icon_button(
                    "multi-remove-queue",
                    AppIcon::Trash,
                    t!("Remove selected from queue (Delete)"),
                    tokens::ICON_BUTTON_SM,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.remove_selected_from_queue();
                    cx.notify();
                })),
            )
        })
        .child(
            icon_button(
                SharedString::from(format!("multi-clear-{scope}")),
                AppIcon::Close,
                t!("Clear selection (Esc)"),
                tokens::ICON_BUTTON_SM,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.clear_song_multi();
                cx.notify();
            })),
        )
        .with_animation(
            SharedString::from(format!("multi-action-bar-{scope}")),
            Animation::new(motion::FAST).with_easing(ease_out_quint()),
            |this, delta| {
                this.top(px(motion::lerp(-8.0, 0.0, delta)))
                    .opacity(delta)
            },
        )
        .into_any_element()
    }
}

pub(in crate::app) fn render_empty_song_list(
    title: String,
    description: String,
    cx: &App,
) -> gpui_kit::AnyElement {
    v_flex()
        .id("song-empty-state")
        .debug_selector(|| "song-empty-state".into())
        .w_full()
        .flex_1()
        .min_h(px(180.0))
        .items_center()
        .justify_center()
        .gap_2()
        .px_6()
        .text_center()
        .child(
            Icon::new(AppIcon::Playlists)
                .with_size(px(28.0))
                .text_color(cx.theme().muted_foreground.opacity(0.72)),
        )
        .child(
            div()
                .id("song-empty-title")
                .debug_selector(|| "song-empty-title".into())
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .max_w(px(360.0))
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(description),
        )
        .into_any_element()
}
