//! Consistent empty-state presentation shared across browse and detail views.

use crate::app::prelude::*;

pub(in crate::app) fn empty_state(
    icon: AppIcon,
    title: impl Into<SharedString>,
    description: Option<SharedString>,
    cx: &App,
) -> gpui_kit::AnyElement {
    let p = palette(cx);
    v_flex()
        .w_full()
        .min_h(px(220.0))
        .items_center()
        .justify_center()
        .gap_2p5()
        .px_6()
        .text_center()
        .child(
            Icon::new(icon)
                .with_size(px(32.0))
                .text_color(p.text_muted.opacity(0.6)),
        )
        .child(
            div()
                .max_w(px(380.0))
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text_secondary)
                .child(title.into()),
        )
        .when_some(description, |this, desc| {
            this.child(
                div()
                    .max_w(px(400.0))
                    .text_xs()
                    .text_color(p.text_muted)
                    .child(desc),
            )
        })
        .into_any_element()
}

/// Empty state used inside a flexible content column (queue drawer, song
/// lists): fills the remaining space instead of only its natural height.
pub(in crate::app) fn flexible_empty_state(
    icon: AppIcon,
    title: impl Into<SharedString>,
    description: Option<SharedString>,
    cx: &App,
) -> gpui_kit::AnyElement {
    let p = palette(cx);
    v_flex()
        .w_full()
        .flex_1()
        .min_h(px(180.0))
        .items_center()
        .justify_center()
        .gap_2p5()
        .px_6()
        .text_center()
        .child(
            Icon::new(icon)
                .with_size(px(30.0))
                .text_color(p.text_muted.opacity(0.6)),
        )
        .child(
            div()
                .max_w(px(380.0))
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .child(title.into()),
        )
        .when_some(description, |this, desc| {
            this.child(
                div()
                    .max_w(px(400.0))
                    .text_xs()
                    .text_color(p.text_muted)
                    .child(desc),
            )
        })
        .into_any_element()
}
