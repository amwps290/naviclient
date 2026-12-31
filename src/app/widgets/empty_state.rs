//! Consistent empty-state presentation shared across browse and detail views.

use crate::app::prelude::*;

pub(in crate::app) fn empty_panel(
    icon: AppIcon,
    title: impl Into<SharedString>,
    description: Option<SharedString>,
    cx: &App,
) -> gpui_kit::Div {
    let p = palette(cx);
    v_flex()
        .w_full()
        .min_w_0()
        .min_h(px(180.0))
        .items_center()
        .justify_center()
        .gap_2p5()
        .px_6()
        .py_3()
        .text_center()
        .child(
            Icon::new(icon)
                .with_size(px(30.0))
                .text_color(p.text_muted.opacity(0.6)),
        )
        .child(
            div()
                .debug_selector(|| "empty-title".into())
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
                    .text_color(p.text_secondary)
                    .child(desc),
            )
        })
}

pub(in crate::app) fn empty_state(
    icon: AppIcon,
    title: impl Into<SharedString>,
    description: Option<SharedString>,
    cx: &App,
) -> gpui_kit::AnyElement {
    empty_panel(icon, title, description, cx)
        .min_h(px(220.))
        .into_any_element()
}

pub(in crate::app) fn flexible_empty_state(
    icon: AppIcon,
    title: impl Into<SharedString>,
    description: Option<SharedString>,
    cx: &App,
) -> gpui_kit::AnyElement {
    empty_panel(icon, title, description, cx)
        .flex_1()
        .into_any_element()
}
