//! The header shared by album, artist and playlist detail pages. It bleeds to
//! the content edges, so these pages pad the content below it themselves.

use crate::app::prelude::*;
use crate::app::shell::view_helpers::SONG_HEADER_HEIGHT;
use crate::app::style::cover_tint::{tint_background, TintSurface};
use gpui_kit::{point, ObjectFit, ScrollEvent, SpringAnimation, SpringConfig};

pub(in crate::app) struct DetailHero {
    pub(in crate::app) kind: SharedString,
    pub(in crate::app) title: SharedString,
    pub(in crate::app) cover_id: Option<String>,
    pub(in crate::app) round_cover: bool,
    pub(in crate::app) wide_cover: bool,
    pub(in crate::app) meta: gpui_kit::AnyElement,
    pub(in crate::app) actions: gpui_kit::AnyElement,
    /// Optional compact metadata shown when the sticky header collapses on scroll.
    pub(in crate::app) collapsed_meta: Option<gpui_kit::AnyElement>,
    /// Optional compact actions shown when the sticky header collapses on scroll.
    pub(in crate::app) collapsed_actions: Option<gpui_kit::AnyElement>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct HeroSizes {
    cover: f32,
    title: f32,
    top: f32,
    bottom: f32,
    gap: f32,
    text_gap: f32,
    stack_actions: bool,
}

fn hero_sizes(content_width: f32, viewport_height: f32, artist: bool, video: bool) -> HeroSizes {
    // Size against the actual text + artwork lane, not the window behind the
    // sidebar. Grow continuously so a one-pixel resize never adds 80px of art.
    let width = (content_width - tokens::DETAIL_COMPACT_WIDTH)
        / (tokens::DETAIL_FULL_WIDTH - tokens::DETAIL_COMPACT_WIDTH);
    let height = (viewport_height - tokens::DETAIL_COMPACT_HEIGHT)
        / (tokens::DETAIL_FULL_HEIGHT - tokens::DETAIL_COMPACT_HEIGHT);
    let scale = width.min(height).clamp(0.0, 1.0);
    let blend = |small, large| lerp(small, large, scale).round();
    let cover = if artist {
        blend(
            tokens::DETAIL_ARTIST_COVER_COMPACT,
            tokens::DETAIL_ARTIST_COVER,
        )
    } else if video {
        blend(
            tokens::DETAIL_VIDEO_COVER_COMPACT,
            tokens::DETAIL_VIDEO_COVER,
        )
    } else {
        blend(tokens::DETAIL_COVER_COMPACT, tokens::DETAIL_COVER)
    };
    HeroSizes {
        cover: cover.min((content_width * if video { 0.4 } else { 0.32 }).round()),
        title: blend(tokens::DETAIL_TITLE_COMPACT, tokens::DETAIL_TITLE),
        top: blend(12.0, 32.0),
        bottom: blend(10.0, 19.0),
        gap: blend(16.0, 24.0),
        text_gap: blend(4.0, 8.0),
        stack_actions: content_width < tokens::DETAIL_STACK_WIDTH,
    }
}

impl HeroSizes {
    fn space_header<T: Styled>(self, header: T, t: f32) -> T {
        header
            .pt(px(lerp(self.top, 10.0, t)))
            .pb(px(lerp(self.bottom, 10.0, t)))
            .gap(px(lerp(self.gap, 12.0, t)))
    }

    fn size_artwork(self, artwork: gpui_kit::Div, wide: bool, progress: f32) -> gpui_kit::Div {
        let t = progress.clamp(0.0, 1.0);
        let width = lerp(self.cover, if wide { 72.0 } else { 44.0 }, t);
        let height = if wide { width * 9.0 / 16.0 } else { width };
        artwork.w(px(width)).h(px(height)).rounded(px(lerp(
            tokens::radius::COVER,
            tokens::radius::CONTROL,
            t,
        )))
    }
}

const HERO_COLLAPSE_OFFSET: f32 = 48.0;
const HERO_EXPAND_OFFSET: f32 = 12.0;
// The smaller sticky cover is a 72 × 40.5 thumbnail with 10px padding per side.
const MIN_STICKY_HEIGHT: f32 = 60.0;
const HERO_COLLAPSE_SPRING: SpringConfig = SpringConfig::new(420.0, 41.0, 1.0);

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn next_hero_collapsed(
    currently_collapsed: bool,
    scroll_offset: f32,
    max_scroll_offset: f32,
    space_above_rows: f32,
    search_open: bool,
) -> bool {
    if search_open {
        // Ctrl+F may open the editor while the list is already scrolled.
        false
    } else if currently_collapsed {
        scroll_offset > HERO_EXPAND_OFFSET
    } else {
        // Expanding the list must not clamp its offset back across the
        // re-open threshold. Include wrapped controls in the estimate and
        // conservatively ignore any extra status or selection bars.
        let growth = (space_above_rows - SONG_HEADER_HEIGHT - MIN_STICKY_HEIGHT).max(0.0);
        scroll_offset >= HERO_COLLAPSE_OFFSET && max_scroll_offset - growth >= HERO_COLLAPSE_OFFSET
    }
}

impl NavidromeApp {
    /// Update and return whether the detail hero for `scope` transitioned
    /// between expanded and collapsed states based on the current scroll offset.
    pub(in crate::app) fn sync_detail_hero_collapse(&self, scope: SongScope) -> bool {
        let Some(handle) = self.song_list_scrolls.borrow().get(&scope).cloned() else {
            return self
                .detail_hero_collapsed
                .borrow_mut()
                .remove(&scope)
                .unwrap_or(false);
        };
        let base = handle.0.borrow().base_handle.clone();
        let offset = f32::from(-base.offset().y).max(0.0);
        let max_offset = f32::from(base.max_offset().y).max(0.0);
        let mut map = self.detail_hero_collapsed.borrow_mut();
        let prev = map.get(&scope).copied().unwrap_or(false);
        let above_rows = base.bounds().top() - self.content_scroll_handle.bounds().top();
        let next = next_hero_collapsed(
            prev,
            offset,
            max_offset,
            f32::from(above_rows),
            scope == SongScope::PlaylistDetail && self.state.playlists.search.expanded,
        );
        if next != prev {
            map.insert(scope, next);
            true
        } else {
            false
        }
    }

    pub(in crate::app) fn is_detail_hero_collapsed(&self, scope: SongScope) -> bool {
        let _ = self.sync_detail_hero_collapse(scope);
        self.detail_hero_collapsed
            .borrow()
            .get(&scope)
            .copied()
            .unwrap_or(false)
    }

    /// Forward scroll wheel events over the hero area into the song list so
    /// the user can scroll from anywhere on the detail page.
    pub(in crate::app) fn scroll_detail_list_by(
        &mut self,
        scope: SongScope,
        event: &ScrollEvent,
        cx: &mut Context<Self>,
    ) {
        // Pages that stack sections (the artist page) scroll with the window
        // content instead of an inner song-list scroller.
        if !self.state.view.scrolls_internally() {
            let current = self.content_scroll_handle.offset();
            let delta_y = event.delta.pixel_delta(px(24.0)).y;
            let max_y = self.content_scroll_handle.max_offset().y;
            let next_y = (current.y + delta_y).clamp(-max_y, px(0.0));
            if next_y == current.y {
                return;
            }
            self.content_scroll_handle
                .set_offset(point(current.x, next_y));
            self.maybe_load_more_content();
            cx.notify();
            return;
        }
        let Some(handle) = self.song_list_scrolls.borrow().get(&scope).cloned() else {
            return;
        };
        let base = handle.0.borrow().base_handle.clone();
        let current = base.offset();
        let delta_y = event.delta.pixel_delta(px(24.0)).y;
        let max_y = base.max_offset().y;
        let next_y = (current.y + delta_y).clamp(-max_y, px(0.0));
        if next_y == current.y {
            return;
        }
        base.set_offset(point(current.x, next_y));
        self.maybe_load_visible_song_covers();
        let _ = self.sync_detail_hero_collapse(scope);
        cx.notify();
    }

    pub(in crate::app) fn render_detail_hero_for_scope(
        &self,
        scope: SongScope,
        hero: DetailHero,
        window: &Window,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let collapsed = self.is_detail_hero_collapsed(scope);
        let target = if collapsed { 1.0_f32 } else { 0.0_f32 };
        let p = palette(cx);
        let dark = cx.theme().is_dark();
        let layout = self.shell_layout(window);
        let sizes = hero_sizes(
            layout.content_width,
            f32::from(window.viewport_size().height),
            hero.round_cover,
            hero.wide_cover,
        );
        let padding = layout.page_padding;
        let tint = self
            .tint_for_cover(TintSurface::DetailHeader, hero.cover_id.as_deref(), cx)
            .map(|(start, _)| (start, cx.theme().background));

        let wide = hero.wide_cover;
        let cover_image = hero
            .cover_id
            .as_deref()
            .and_then(|id| self.browsing_cover_image(id))
            .cloned()
            .unwrap_or_else(|| self.default_cover.clone());

        let animated_artwork = div()
            .flex_none()
            .overflow_hidden()
            .shadow(cover_shadow(false, cx))
            .child(
                img(self.native_cover(cover_image))
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            )
            .with_spring(
                SharedString::from(format!("hero-cover-{scope}")),
                SpringAnimation::new(HERO_COLLAPSE_SPRING)
                    .to(target)
                    .from(0.0),
                move |this, progress| sizes.size_artwork(this, wide, progress),
            );

        let border_base = if dark {
            hsla(0.0, 0.0, 1.0, 0.07)
        } else {
            p.border.opacity(0.65)
        };

        hero.header(sizes, padding, animated_artwork, collapsed, cx)
            .id(SharedString::from(format!("detail-hero-{scope}")))
            .border_b_1()
            .bg(tint_background(tint, cx.theme().background, 180.0))
            .on_scroll(cx.listener(move |this, event: &ScrollEvent, _, cx| {
                this.scroll_detail_list_by(scope, event, cx);
            }))
            .with_spring(
                SharedString::from(format!("hero-container-{scope}")),
                SpringAnimation::new(HERO_COLLAPSE_SPRING)
                    .to(target)
                    .from(0.0),
                move |this, progress| {
                    let t = progress.clamp(0.0, 1.0);
                    sizes
                        .space_header(this, t)
                        .border_color(border_base.opacity(t))
                },
            )
            .into_any_element()
    }

    pub(in crate::app) fn render_detail_hero(
        &self,
        hero: DetailHero,
        window: &Window,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let layout = self.shell_layout(window);
        let sizes = hero_sizes(
            layout.content_width,
            f32::from(window.viewport_size().height),
            hero.round_cover,
            hero.wide_cover,
        );
        let padding = layout.page_padding;
        let tint = self
            .tint_for_cover(TintSurface::DetailHeader, hero.cover_id.as_deref(), cx)
            .map(|(start, _)| (start, cx.theme().background));
        let artwork = if hero.wide_cover {
            self.render_bilibili_thumbnail_styled(
                hero.cover_id
                    .as_deref()
                    .and_then(|id| self.browsing_cover_image(id))
                    .cloned(),
                sizes.cover,
                tokens::radius::COVER,
                false,
                cx,
            )
        } else {
            self.render_cover_styled(
                hero.cover_id.as_deref(),
                sizes.cover,
                tokens::radius::COVER,
                cover_shadow(false, cx),
            )
        };
        sizes
            .space_header(hero.header(sizes, padding, artwork, false, cx), 0.0)
            .bg(tint_background(tint, cx.theme().background, 180.0))
            .into_any_element()
    }
}

impl DetailHero {
    fn header(
        self,
        sizes: HeroSizes,
        padding: f32,
        artwork: impl IntoElement,
        collapsed: bool,
        cx: &App,
    ) -> gpui_kit::Div {
        let p = palette(cx);
        let title = serif_heading(
            self.title.clone(),
            if collapsed { 18.0 } else { sizes.title },
            cx,
        )
        .id("detail-title")
        .debug_selector(|| "detail-title".into())
        .min_w_0()
        .truncate()
        .tooltip(move |window, cx| Tooltip::new(self.title.clone()).build(window, cx));
        let mut footer = None;
        let body: gpui_kit::AnyElement = if collapsed {
            let compact_meta = self.collapsed_meta.unwrap_or(self.meta);
            let compact_actions = self.collapsed_actions.unwrap_or(self.actions);
            // Compact single-row sticky bar: title + meta on the left, actions on the right.
            h_flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    v_flex().flex_1().min_w_0().gap_0p5().child(title).child(
                        div()
                            .min_w_0()
                            .max_h(px(18.0))
                            .overflow_hidden()
                            .text_xs()
                            .text_color(p.text_muted)
                            .truncate()
                            .child(compact_meta),
                    ),
                )
                .child(
                    h_flex()
                        .flex_none()
                        .max_w_full()
                        .overflow_hidden()
                        .items_center()
                        .gap_2()
                        .child(compact_actions),
                )
                .into_any_element()
        } else {
            let info = v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(sizes.text_gap))
                .child(
                    div()
                        .truncate()
                        .text_size(px(tokens::META))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text_secondary)
                        .child(self.kind),
                )
                .child(title)
                .child(
                    div()
                        .min_w_0()
                        .text_size(px(tokens::BODY))
                        .text_color(p.text_secondary)
                        .child(self.meta),
                );
            if sizes.stack_actions {
                footer = Some(div().w_full().min_w_0().child(self.actions));
                info.into_any_element()
            } else {
                info.child(div().w_full().pt(px(sizes.text_gap)).child(self.actions))
                    .into_any_element()
            }
        };

        h_flex()
            .debug_selector(|| "detail-header".into())
            .w_full()
            .flex_none()
            .when(footer.is_some(), |this| this.flex_wrap())
            .when(collapsed, |this| this.items_center())
            .when(!collapsed, |this| this.items_end())
            .px(px(padding))
            .child(artwork)
            .child(body)
            .children(footer)
    }
}

#[cfg(test)]
mod tests;
