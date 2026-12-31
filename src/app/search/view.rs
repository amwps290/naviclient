//! 全库搜索输入、分类筛选及结果渲染。

use super::state::SearchState;
use crate::app::prelude::*;
use crate::app::widgets::shelf::shelf_section;
use gpui_kit::Focusable;

impl NavidromeApp {
    pub(in crate::app) fn render_search(
        &self,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let p = palette(cx);
        let dark = cx.theme().is_dark();
        let focused = self
            .search_input
            .read(cx)
            .focus_handle(cx)
            .is_focused(window);
        let draft = self.search_input.read(cx).value();
        let query = draft.trim();
        let has_query = !query.is_empty();
        let search = &self.state.search;
        let feedback = search_feedback(
            search,
            query,
            |this, failed, cx| {
                this.retry_search(failed);
                cx.notify();
            },
            cx,
        );
        let card_bg = tokens::card_surface(cx);
        let card_border = tokens::card_border(cx);
        let mut content = v_flex().w_full().gap(px(tokens::SECTION_GAP)).child(
            v_flex()
                .w_full()
                .gap_5()
                .child(serif_heading(t!("Search"), tokens::PAGE_TITLE, cx))
                .child(
                    h_flex()
                        .w_full()
                        .max_w(px(tokens::SEARCH_MAX_WIDTH))
                        .gap_2()
                        .items_center()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .h(px(tokens::SEARCH_CONTROL_HEIGHT))
                                .pl_4()
                                .pr_1p5()
                                .gap_2()
                                .items_center()
                                .rounded(px(tokens::radius::FULL))
                                .bg(p.sunken)
                                .border_1()
                                .border_color(if focused {
                                    cx.theme().ring
                                } else {
                                    card_border
                                })
                                .child(
                                    Input::new(&self.search_input)
                                        .appearance(false)
                                        .w_full()
                                        .min_w_0()
                                        .px_0()
                                        .gap_3()
                                        .text_size(px(tokens::BODY))
                                        .prefix(Icon::new(KitIcon::Search).small().text_color(
                                            if focused { p.brand } else { p.text_muted },
                                        )),
                                )
                                .when(has_query, |this| {
                                    this.child(
                                        icon_button(
                                            "clear-search-input",
                                            AppIcon::Close,
                                            t!("Clear"),
                                            tokens::ICON_BUTTON_XS,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, window, cx| {
                                                this.search_input.update(cx, |input, cx| {
                                                    input.set_value("", window, cx);
                                                });
                                                this.state.clear_library_search();
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                })
                                .child(
                                    primary_button("run-search")
                                        .label(t!("Search"))
                                        .h(px(tokens::SEARCH_CONTROL_HEIGHT - 8.0))
                                        .px_5()
                                        .rounded(px(tokens::radius::FULL))
                                        .disabled(!has_query || self.api.is_none())
                                        .loading(search.loading_query() == Some(query))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.submit_search(cx);
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
                .children(feedback),
        );
        if self.offline_mode_active() {
            let empty = self.state.albums.is_empty();
            content = content.child(self.offline_panel("online-search", empty, cx));
            if empty {
                return content.into_any_element();
            }
        }
        if search.loading() && search.results().is_none() {
            // Align the loading rows with the search column and the result
            // lists instead of stretching them across a very wide window.
            content = content.child(
                div()
                    .w_full()
                    .max_w(px(tokens::SEARCH_MAX_WIDTH))
                    .child(self.render_list_skeleton(6, cx)),
            );
        }
        if search.results().is_none() && !search.loading() && search.failure().is_none() {
            let recent = self
                .config
                .active_source
                .as_ref()
                .map(|owner| (owner, self.config.searches_for(owner)));
            if let Some((source, queries)) = recent.filter(|(_, queries)| !queries.is_empty()) {
                let clear_owner = source.clone();
                content = content.child(
                    v_flex()
                        .w_full()
                        .max_w(px(tokens::SEARCH_MAX_WIDTH))
                        .p_4()
                        .gap_3()
                        .rounded(px(tokens::radius::COVER))
                        .bg(card_bg)
                        .border_1()
                        .border_color(card_border)
                        .child(
                            h_flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_muted)
                                        .child(t!("Recent searches")),
                                )
                                .child(
                                    ghost_button("clear-recent-searches")
                                        .label(t!("Clear"))
                                        .dense_action()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.clear_recent_searches(&clear_owner, cx);
                                        })),
                                ),
                        )
                        .child(h_flex().flex_wrap().gap_2().children(
                            queries.iter().enumerate().map(|(index, query)| {
                                let owner = source.clone();
                                let query_click = query.clone();
                                pill_filter_button(
                                    SharedString::from(format!("recent-search-{index}")),
                                    query.clone(),
                                    false,
                                    cx,
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        if this.config.active_source.as_ref() != Some(&owner) {
                                            return;
                                        }
                                        let q = query_click.clone();
                                        this.search_input.update(cx, |input, cx| {
                                            input.set_value(q, window, cx);
                                        });
                                        this.submit_search(cx);
                                        cx.notify();
                                    },
                                ))
                            }),
                        )),
                );
            } else {
                let empty = empty_state(
                    AppIcon::Albums,
                    t!("Search your library"),
                    Some(
                        t!("Find songs, albums, and artists across the active music source.")
                            .into(),
                    ),
                    cx,
                );
                content = content.child(
                    div()
                        .w_full()
                        .max_w(px(tokens::SEARCH_MAX_WIDTH))
                        .child(empty),
                );
            }
        }
        if let Some(results) = search.results() {
            // 过滤只在有结果后出现；会话内状态，不持久化。
            content = content.child(h_flex().flex_wrap().items_center().gap_2().children(
                SearchFilter::ALL.map(|filter| {
                    let selected = search.filter() == filter;
                    let count = match filter {
                        SearchFilter::All => {
                            results.artists.len() + results.albums.len() + results.songs.len()
                        }
                        SearchFilter::Artists => results.artists.len(),
                        SearchFilter::Albums => results.albums.len(),
                        SearchFilter::Songs => results.songs.len(),
                    };
                    let badge_bg = if selected {
                        p.brand.opacity(if dark { 0.24 } else { 0.14 })
                    } else if dark {
                        hsla(0.0, 0.0, 1.0, 0.06)
                    } else {
                        p.sunken
                    };
                    Button::new(SharedString::from(format!("search-filter-{filter:?}")))
                        .custom(soft_toggle_style(selected, cx))
                        .selected(selected)
                        .rounded(px(tokens::radius::FULL))
                        .h(px(32.0))
                        .px_3p5()
                        .cursor_pointer()
                        .when(selected, |this| {
                            this.border_1().border_color(p.brand.opacity(if dark {
                                0.30
                            } else {
                                0.20
                            }))
                        })
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(filter.label()),
                                )
                                .child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_full()
                                        .bg(badge_bg)
                                        .text_xs()
                                        .font_family(cx.theme().mono_font_family.clone())
                                        .text_color(if selected { p.brand } else { p.text_muted })
                                        .child(count.to_string()),
                                ),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_search_filter(filter, cx);
                        }))
                }),
            ));
            let filter = search.filter();
            let show_artists = filter == SearchFilter::All || filter == SearchFilter::Artists;
            let show_albums = filter == SearchFilter::All || filter == SearchFilter::Albums;
            let show_songs = filter.shows_songs();
            if show_artists && !results.artists.is_empty() {
                content = content.child(shelf_section(
                    section_title(t!("Artists"), cx).into_any_element(),
                    self.render_virtual_artist_grid(ArtistGridSource::Search, cx, window),
                ));
            }
            if show_albums && !results.albums.is_empty() {
                content = content.child(shelf_section(
                    section_title(t!("Albums"), cx).into_any_element(),
                    self.render_virtual_album_grid(AlbumGridSource::Search, cx, window),
                ));
            }
            if show_songs && !results.songs.is_empty() {
                content = content.child(shelf_section(
                    section_title(t!("Songs"), cx).into_any_element(),
                    self.render_song_list(SongScope::Search, cx),
                ));
            }
            if let Some(action) = empty_search_action(search) {
                let (icon, title) = match filter {
                    SearchFilter::Artists => {
                        (AppIcon::Artists, t!("No artists matched your search."))
                    }
                    SearchFilter::Albums => (AppIcon::Albums, t!("No albums matched your search.")),
                    SearchFilter::Songs => {
                        (AppIcon::Playlists, t!("No songs matched your search."))
                    }
                    SearchFilter::All => (AppIcon::Albums, t!("No results matched your search.")),
                };
                let (description, label) = match action {
                    EmptySearchAction::All => {
                        (t!("Other categories have matches."), t!("Show all results"))
                    }
                    EmptySearchAction::Edit => (
                        t!("Try adjusting your search terms or check spelling."),
                        t!("Edit search"),
                    ),
                };
                content = content.child(
                    empty_panel(icon, title, Some(description.into()), cx).child(
                        surface_button("search-recover")
                            .label(label)
                            .compact_action()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if this.state.view != View::Search
                                    || empty_search_action(&this.state.search) != Some(action)
                                {
                                    return;
                                }
                                this.content_scroll_handle.set_offset(point(px(0.), px(0.)));
                                match action {
                                    EmptySearchAction::All => {
                                        this.set_search_filter(SearchFilter::All, cx)
                                    }
                                    EmptySearchAction::Edit => this
                                        .search_input
                                        .update(cx, |input, cx| input.focus(window, cx)),
                                }
                                cx.notify();
                            })),
                    ),
                );
            }
        }
        content.into_any_element()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EmptySearchAction {
    Edit,
    All,
}

fn empty_search_action(search: &SearchState) -> Option<EmptySearchAction> {
    if search.loading() || search.failure().is_some() {
        return None;
    }
    let results = search.results()?;
    if results.artists.is_empty() && results.albums.is_empty() && results.songs.is_empty() {
        return Some(EmptySearchAction::Edit);
    }
    let hidden = match search.filter() {
        SearchFilter::All => false,
        SearchFilter::Artists => results.artists.is_empty(),
        SearchFilter::Albums => results.albums.is_empty(),
        SearchFilter::Songs => results.songs.is_empty(),
    };
    hidden.then_some(EmptySearchAction::All)
}

/// Keep the failed request and the visible snapshot independently identifiable,
/// even when a new draft has already been typed into the search field.
fn search_feedback<V: 'static>(
    search: &SearchState,
    draft: &str,
    retry: impl Fn(&mut V, LibraryRequest, &mut Context<V>) + 'static,
    cx: &Context<V>,
) -> Option<gpui_kit::AnyElement> {
    let failure = search.failure();
    let loading = search.loading_query();
    let previous = search.result_label(draft);
    if failure.is_none() && loading.is_none() && previous.is_none() {
        return None;
    }
    let p = palette(cx);
    let line = |id: &'static str, text: String| {
        div()
            .id(id)
            .debug_selector(move || id.into())
            .min_w_0()
            .truncate()
            .aria_label(text.clone())
            .child(text.clone())
            .tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx))
    };
    let mut content = v_flex()
        .w_full()
        .min_w_0()
        .max_w(px(tokens::SEARCH_MAX_WIDTH))
        .gap_1p5()
        .text_sm()
        .text_color(p.text_secondary);
    if let Some((request, query, error)) = failure {
        content = content.child(
            h_flex()
                .w_full()
                .gap_3()
                .items_center()
                .child(
                    v_flex()
                        .min_w_0()
                        .flex_1()
                        .gap_1()
                        .child(
                            line(
                                "search-failed-query",
                                t!("Search failed for “%{query}”", query = query).to_string(),
                            )
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(cx.theme().danger),
                        )
                        .child(line("search-failure-reason", error.to_owned()).text_xs()),
                )
                .child(
                    ghost_button("retry-library-search")
                        .debug_selector(|| "retry-library-search".into())
                        .label(t!("Retry"))
                        .dense_action()
                        .flex_none()
                        .on_click(cx.listener(move |this, _, _, cx| retry(this, request, cx))),
                ),
        );
    } else if let Some(query) = loading {
        content = content.child(line(
            "search-loading-query",
            t!("Searching for “%{query}”…", query = query).to_string(),
        ));
    }
    if let Some(query) = previous {
        content = content.child(
            line(
                "search-result-query",
                t!("Showing results for “%{query}”", query = query).to_string(),
            )
            .font_weight(FontWeight::MEDIUM),
        );
    }
    Some(content.into_any_element())
}

#[cfg(test)]
mod tests;
