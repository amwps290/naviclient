//! Virtualized song lists, headers, scroll layout and multi-selection toolbar.

use crate::app::prelude::*;
use crate::app::shell::view_helpers::{compact_song_columns, SONG_HEADER_HEIGHT, SONG_ROW_HEIGHT};

impl NavidromeApp {
    pub(in crate::app) fn render_song_list(
        &self,
        scope: SongScope,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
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
        let selected = self.multi_selection_count(scope);
        let handle = self.song_list_scroll(scope);
        let list_width = f32::from(self.content_scroll_handle.bounds().size.width);
        let queue_drawer = scope.is_drawer() && self.state.queue_drawer_open;
        let compact_columns = queue_drawer || compact_song_columns(list_width);
        // 专辑 / 播放列表详情和队列页中表格占满剩余高度（表头固定，列表内部滚动）；
        // 收藏与搜索页的歌曲表格与其他分区共存，限制高度独立滚动。
        let fill = scope.fills_viewport();
        let rows = cx.processor(move |this, range: Range<usize>, window, cx| {
            let keyboard = window.last_input_was_keyboard()
                && window.is_window_active()
                && !window.has_focused_input(cx)
                && !window.has_active_dialog(cx)
                && !this.state.settings.open
                && !this
                    .playlist_ui
                    .menu_focus
                    .as_ref()
                    .is_some_and(|focus| focus.contains_focused(window, cx))
                && this.state.active_song_list_scope() == Some(scope);
            let playback = this.audio.state();
            range
                .map(|index| {
                    this.render_song_row(scope, index, compact_columns, keyboard, &playback, cx)
                })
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
        .on_scroll(cx.listener(move |this, _: &ScrollEvent, _, cx| {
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
            .when(selected > 0, |this| {
                this.child(self.render_multi_action_bar(scope, selected, cx))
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
                let sort_header = |column: super::sort::SongSortColumn,
                                   label: SharedString,
                                   right_align: bool| {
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
                        .h(px(SONG_HEADER_HEIGHT))
                        .flex_none()
                        .px_3()
                        .mb_1()
                        .gap(px(12.0))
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
                        .child(div().flex_1().flex_grow(3.0).min_w_0().child(sort_header(
                            super::sort::SongSortColumn::Title,
                            t!("Title").into(),
                            false,
                        )))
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
                        .child(
                            div()
                                .flex_none()
                                .w(px(scope.action_column_width(compact_columns))),
                        ),
                )
            })
            .child(
                v_flex()
                    .relative()
                    .w_full()
                    .when(fill, |this| this.flex_1().min_h_0())
                    .child(list)
                    .child(Scrollbar::vertical(&handle)),
            )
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
}

pub(in crate::app) fn render_empty_song_list(
    title: String,
    description: String,
    cx: &App,
) -> gpui_kit::AnyElement {
    let p = palette(cx);
    let _ = &p;
    v_flex()
        .id("song-empty-state")
        .debug_selector(|| "song-empty-state".into())
        .w_full()
        .flex_1()
        .min_h(px(180.0))
        .items_center()
        .justify_center()
        .gap_2p5()
        .px_6()
        .text_center()
        .child(
            Icon::new(AppIcon::Playlists)
                .with_size(px(30.0))
                .text_color(p.text_muted.opacity(0.6)),
        )
        .child(
            div()
                .id("song-empty-title")
                .debug_selector(|| "song-empty-title".into())
                .max_w(px(380.0))
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .max_w(px(400.0))
                .text_xs()
                .text_color(p.text_muted)
                .child(description),
        )
        .into_any_element()
}
