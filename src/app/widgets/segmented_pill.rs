//! Physics-driven sliding pill segmented control shared by queue tabs,
//! listening insights range switches, and equalizer toggles.

use gpui_kit::{
    div, hsla, px, relative, ClickEvent, ElementId, FontWeight, Hsla, InteractiveElement,
    IntoElement, ParentElement, SharedString, SpringAnimation, SpringConfig,
    StatefulInteractiveElement, Styled, Window,
};

use crate::app::prelude::*;

/// Snappy, near-critically damped spring: ~220ms settle with a whisper of feel.
const SLIDING_PILL_SPRING: SpringConfig = SpringConfig::new(520.0, 38.0, 1.0);

/// Visual sizing & surface options for a sliding segmented control.
#[derive(Clone, Copy, Debug)]
pub(in crate::app) struct SegmentedStyle {
    pub(in crate::app) height: f32,
    pub(in crate::app) tab_width: f32,
    pub(in crate::app) text_size: f32,
    pub(in crate::app) track_bg: Hsla,
    pub(in crate::app) track_border: Option<Hsla>,
    pub(in crate::app) indicator_bg: Hsla,
    pub(in crate::app) indicator_border: Hsla,
}

impl SegmentedStyle {
    /// Default queue-drawer / soft rose-tinted sliding pill style.
    pub(in crate::app) fn soft(height: f32, tab_width: f32, text_size: f32, cx: &App) -> Self {
        let p = palette(cx);
        let dark = cx.theme().is_dark();
        Self {
            height,
            tab_width,
            text_size,
            track_bg: p.sunken,
            track_border: None,
            indicator_bg: p.brand_soft,
            indicator_border: p.brand.opacity(if dark { 0.28 } else { 0.18 }),
        }
    }

    /// Subtle elevated-pill style for dashboard headers (e.g. Listening Insights).
    pub(in crate::app) fn subtle(height: f32, tab_width: f32, text_size: f32, cx: &App) -> Self {
        let p = palette(cx);
        let dark = cx.theme().is_dark();
        let track_bg = if dark {
            hsla(0.0, 0.0, 1.0, 0.035)
        } else {
            p.sunken.opacity(0.65)
        };
        let track_border = if dark {
            hsla(0.0, 0.0, 1.0, 0.08)
        } else {
            p.border.opacity(0.75)
        };
        Self {
            height,
            tab_width,
            text_size,
            track_bg,
            track_border: Some(track_border),
            indicator_bg: if dark { p.brand_soft } else { p.raised },
            indicator_border: if dark {
                p.brand.opacity(0.26)
            } else {
                p.border.opacity(0.75)
            },
        }
    }
}

pub(in crate::app) struct SegmentedItem {
    pub(in crate::app) id: ElementId,
    pub(in crate::app) label: SharedString,
    pub(in crate::app) tooltip: Option<SharedString>,
    pub(in crate::app) on_click: Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
}

/// Renders an equal-width segmented control whose active pill glides smoothly
/// between indices using a physics spring.
pub(in crate::app) fn sliding_segmented_control(
    spring_id: impl Into<SharedString>,
    items: Vec<SegmentedItem>,
    selected_index: usize,
    style: SegmentedStyle,
    cx: &App,
) -> gpui_kit::AnyElement {
    let count = items.len().max(1);
    let clamped_index = selected_index.min(count - 1);
    let p = palette(cx);
    let dark = cx.theme().is_dark();
    let hover_bg = if dark {
        hsla(0.0, 0.0, 1.0, 0.05)
    } else {
        p.raised.opacity(0.45)
    };
    let count_f = count as f32;
    let total_width = style.tab_width * count_f;

    let indicator = div()
        .absolute()
        .top_0()
        .bottom_0()
        .w(relative(1.0 / count_f))
        .rounded_full()
        .bg(style.indicator_bg)
        .border_1()
        .border_color(style.indicator_border)
        .with_spring(
            spring_id.into(),
            SpringAnimation::new(SLIDING_PILL_SPRING)
                .to(clamped_index as f32)
                .from(clamped_index as f32),
            move |this, pos| {
                let clamped = pos.clamp(0.0, (count - 1) as f32);
                this.left(relative(clamped / count_f))
            },
        );

    let tabs = h_flex()
        .relative()
        .w(px(total_width))
        .h(px(style.height))
        .items_center()
        .overflow_hidden()
        .rounded_full()
        .child(indicator)
        .children(items.into_iter().enumerate().map(|(index, item)| {
            let active = index == clamped_index;
            let on_click = item.on_click;
            div()
                .id(item.id)
                .flex_1()
                .min_w_0()
                .h_full()
                .px_2()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .text_size(px(style.text_size))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if active { p.brand } else { p.text_secondary })
                .when(!active, |this| {
                    this.hover(move |s| s.bg(hover_bg).text_color(p.text))
                })
                .when_some(item.tooltip, |this, tip| {
                    this.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                })
                .on_click(move |event, window, cx| on_click(event, window, cx))
                .child(div().truncate().child(item.label))
        }));

    div()
        .flex_none()
        .p(px(2.0))
        .rounded_full()
        .bg(style.track_bg)
        .when_some(style.track_border, |this, border| {
            this.border_1().border_color(border)
        })
        .child(tabs)
        .into_any_element()
}
