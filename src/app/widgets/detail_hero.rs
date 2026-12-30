//! The header shared by album, artist and playlist detail pages. It bleeds to
//! the content edges, so these pages pad the content below it themselves.

use crate::app::prelude::*;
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
}

fn hero_sizes(
    viewport_width: f32,
    viewport_height: f32,
    round_cover: bool,
    wide_cover: bool,
) -> HeroSizes {
    let compact = viewport_width < tokens::DETAIL_COMPACT_WIDTH
        || viewport_height < tokens::DETAIL_COMPACT_HEIGHT;
    HeroSizes {
        cover: match (round_cover, wide_cover, compact) {
            (true, _, false) => tokens::DETAIL_ARTIST_COVER,
            (true, _, true) => tokens::DETAIL_ARTIST_COVER_COMPACT,
            (false, true, false) => tokens::DETAIL_VIDEO_COVER,
            (false, true, true) => tokens::DETAIL_VIDEO_COVER_COMPACT,
            (false, false, false) => tokens::DETAIL_COVER,
            (false, false, true) => tokens::DETAIL_COVER_COMPACT,
        },
        title: if compact {
            tokens::DETAIL_TITLE_COMPACT
        } else {
            tokens::DETAIL_TITLE
        },
    }
}

const HERO_COLLAPSE_OFFSET: f32 = 48.0;
const HERO_EXPAND_OFFSET: f32 = 12.0;
const HERO_MIN_SCROLL_OVERFLOW: f32 = 180.0;
const HERO_COLLAPSE_SPRING: SpringConfig = SpringConfig::new(420.0, 41.0, 1.0);

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub(in crate::app) fn next_hero_collapsed(
    currently_collapsed: bool,
    scroll_offset: f32,
    max_scroll_offset: f32,
) -> bool {
    if currently_collapsed {
        scroll_offset > HERO_EXPAND_OFFSET
    } else {
        scroll_offset >= HERO_COLLAPSE_OFFSET && max_scroll_offset >= HERO_MIN_SCROLL_OVERFLOW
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
        let next = next_hero_collapsed(prev, offset, max_offset);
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
        let viewport = window.viewport_size();
        let sizes = hero_sizes(
            f32::from(viewport.width),
            f32::from(viewport.height),
            hero.round_cover,
            hero.wide_cover,
        );
        let padding = self.shell_layout(window).page_padding;
        let tint = self
            .tint_for_cover(TintSurface::DetailHeader, hero.cover_id.as_deref(), cx)
            .map(|(start, _)| (start, cx.theme().background));

        let (expanded_w, expanded_h, collapsed_w, collapsed_h) = if hero.wide_cover {
            let ew = sizes.cover;
            let cw = 72.0_f32;
            (ew, ew * 9.0 / 16.0, cw, cw * 9.0 / 16.0)
        } else {
            (sizes.cover, sizes.cover, 44.0_f32, 44.0_f32)
        };
        // Artist covers use the same rounded-square treatment as album covers.
        // Circular covers exposed a square shadow/backdrop behind the image.
        let cover_radius = tokens::radius::COVER;
        let cover_image = hero
            .cover_id
            .as_deref()
            .and_then(|id| self.browsing_cover_image(id))
            .cloned()
            .unwrap_or_else(|| self.default_cover.clone());
        self.mark_cover_image_used(&cover_image);

        let animated_artwork = div()
            .flex_none()
            .overflow_hidden()
            .rounded(px(cover_radius))
            .shadow(cover_shadow(false, cx))
            .child(img(cover_image).size_full().object_fit(ObjectFit::Cover))
            .with_spring(
                SharedString::from(format!("hero-cover-{scope}")),
                SpringAnimation::new(HERO_COLLAPSE_SPRING)
                    .to(target)
                    .from(0.0),
                move |this, progress| {
                    let t = progress.clamp(0.0, 1.0);
                    let w = lerp(expanded_w, collapsed_w, t);
                    let h = lerp(expanded_h, collapsed_h, t);
                    let r = lerp(tokens::radius::COVER, tokens::radius::CONTROL, t);
                    this.w(px(w)).h(px(h)).rounded(px(r))
                },
            );

        let border_base = if dark {
            hsla(0.0, 0.0, 1.0, 0.07)
        } else {
            p.border.opacity(0.65)
        };

        let body: gpui_kit::AnyElement = if collapsed {
            let compact_meta = hero.collapsed_meta.unwrap_or(hero.meta);
            let compact_actions = hero.collapsed_actions.unwrap_or(hero.actions);
            // Compact single-row sticky bar: title + meta on the left, actions on the right.
            h_flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(serif_heading(hero.title, 18.0, cx).truncate())
                        .child(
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
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .child(
                    div()
                        .text_size(px(tokens::META))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text_secondary)
                        .child(hero.kind),
                )
                .child(serif_heading(hero.title, sizes.title, cx).truncate())
                .child(
                    div()
                        .min_w_0()
                        .text_size(px(tokens::BODY))
                        .text_color(p.text_secondary)
                        .child(hero.meta),
                )
                .child(
                    h_flex()
                        .pt_2()
                        .gap_2()
                        .flex_wrap()
                        .items_center()
                        .child(hero.actions),
                )
                .into_any_element()
        };

        h_flex()
            .id(SharedString::from(format!("detail-hero-{scope}")))
            .w_full()
            .flex_none()
            .when(collapsed, |this| this.items_center())
            .when(!collapsed, |this| this.items_end())
            .px(px(padding))
            .border_b_1()
            .bg(tint_background(tint, cx.theme().background, 180.0))
            .on_scroll(cx.listener(move |this, event: &ScrollEvent, _, cx| {
                this.scroll_detail_list_by(scope, event, cx);
            }))
            .child(animated_artwork)
            .child(body)
            .with_spring(
                SharedString::from(format!("hero-container-{scope}")),
                SpringAnimation::new(HERO_COLLAPSE_SPRING)
                    .to(target)
                    .from(0.0),
                move |this, progress| {
                    let t = progress.clamp(0.0, 1.0);
                    this.pt(px(lerp(padding, 10.0, t)))
                        .pb(px(lerp((padding * 0.6).max(14.0), 10.0, t)))
                        .gap(px(lerp(24.0, 12.0, t)))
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
        let p = palette(cx);
        let viewport = window.viewport_size();
        let sizes = hero_sizes(
            f32::from(viewport.width),
            f32::from(viewport.height),
            hero.round_cover,
            hero.wide_cover,
        );
        let padding = self.shell_layout(window).page_padding;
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
        h_flex()
            .w_full()
            .flex_none()
            .items_end()
            .gap_6()
            .p(px(padding))
            .bg(tint_background(tint, cx.theme().background, 180.0))
            .child(artwork)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(tokens::META))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_secondary)
                            .child(hero.kind),
                    )
                    .child(serif_heading(hero.title, sizes.title, cx).truncate())
                    .child(
                        div()
                            .min_w_0()
                            .text_size(px(tokens::BODY))
                            .text_color(p.text_secondary)
                            .child(hero.meta),
                    )
                    .child(
                        h_flex()
                            .pt_2()
                            .gap_2()
                            .flex_wrap()
                            .items_center()
                            .child(hero.actions),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests;
