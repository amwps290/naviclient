//! Dock geometry is based on the space inside the window frame, independently
//! of the sidebar. Both browsing and Now Playing reserve this exact height.

use crate::app::prelude::*;
use gpui_kit::component::popover::Popover;
use gpui_kit::{Anchor, AnyElement};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum PlayerBarLayout {
    Wide,
    Medium,
    Compact,
    Stacked,
    Narrow,
}

impl PlayerBarLayout {
    pub(in crate::app) fn for_width(width: f32) -> Self {
        match width {
            w if w >= 1200.0 => Self::Wide,
            w if w >= 960.0 => Self::Medium,
            w if w >= 760.0 => Self::Compact,
            w if w >= 480.0 => Self::Stacked,
            _ => Self::Narrow,
        }
    }

    fn stacked(self) -> bool {
        matches!(self, Self::Stacked | Self::Narrow)
    }

    pub(in crate::app) fn height(self) -> f32 {
        match self {
            Self::Wide => tokens::PLAYER_HEIGHT,
            Self::Medium | Self::Compact => tokens::PLAYER_COMPACT_HEIGHT,
            Self::Stacked | Self::Narrow => tokens::PLAYER_STACKED_HEIGHT,
        }
    }

    pub(in crate::app) fn margin(self) -> f32 {
        if self == Self::Wide {
            tokens::PLAYER_MARGIN
        } else {
            tokens::PLAYER_COMPACT_MARGIN
        }
    }

    pub(super) fn cover_size(self) -> Option<f32> {
        match self {
            Self::Wide => Some(48.0),
            Self::Narrow => None,
            _ => Some(40.0),
        }
    }

    fn gap(self) -> f32 {
        match self {
            Self::Wide => 16.0,
            Self::Medium => 12.0,
            Self::Narrow => 4.0,
            _ => 8.0,
        }
    }

    // Equal wings keep the play button centered even when favorite is absent.
    // In two-row mode only the action buttons have a hard minimum width.
    fn wing(self) -> gpui_kit::Div {
        let slot = h_flex().min_w_0();
        match self {
            Self::Wide => slot.w(px(260.0)).flex_none(),
            Self::Medium => slot.w(px(216.0)).flex_none(),
            Self::Compact => slot.w(px(172.0)).flex_none(),
            _ => slot.flex_1(),
        }
    }
}

/// Controls are built once and moved, not duplicated, at each breakpoint.
pub(super) struct DockContent {
    pub track: AnyElement,
    pub transport: [Button; 3],
    pub shuffle: Button,
    pub repeat: Button,
    pub lyrics: Button,
    pub equalizer: AnyElement,
    pub favorite: Option<Button>,
    pub queue: Button,
    pub volume: AnyElement,
    pub progress: AnyElement,
}

impl DockContent {
    pub(super) fn render(
        self,
        layout: PlayerBarLayout,
        tint: Option<Hsla>,
        cx: &App,
    ) -> AnyElement {
        use PlayerBarLayout::*;
        let stacked = layout.stacked();
        let action_gap = match layout {
            Wide => 8.0,
            Medium => 6.0,
            _ => 4.0,
        };
        let mut transport = h_flex()
            .debug_selector(|| "dock-transport".into())
            .gap(px(if layout == Wide { 12.0 } else { 6.0 }))
            .flex_none();
        let mut secondary = h_flex().flex_none().gap(px(action_gap));
        if stacked {
            transport = transport.children(self.transport);
            secondary = secondary.child(self.shuffle).child(self.repeat);
        } else {
            transport = transport
                .child(self.shuffle)
                .children(self.transport)
                .child(self.repeat);
        }
        secondary = secondary.child(self.lyrics).child(self.equalizer);
        let mut favorite = self.favorite;
        if layout == Narrow {
            secondary = secondary.children(favorite.take());
        }
        let tools = if matches!(layout, Wide | Medium) {
            secondary.into_any_element()
        } else {
            Popover::new("player-tools")
                .anchor(Anchor::BottomRight)
                .trigger(
                    icon_button(
                        "player-more",
                        AppIcon::More,
                        t!("More actions"),
                        tokens::ICON_BUTTON_MD,
                    )
                    .debug_selector(|| "dock-more".into()),
                )
                .p_2()
                .child(secondary)
                .into_any_element()
        };
        let actions = layout
            .wing()
            .debug_selector(|| "dock-actions".into())
            .group("player-bar-actions")
            .h(px(40.0))
            .justify_end()
            .gap(px(action_gap))
            .when(stacked, |row| {
                let count = if favorite.is_some() { 4.0 } else { 3.0 };
                row.min_w(px(
                    count * tokens::ICON_BUTTON_MD + (count - 1.0) * action_gap
                ))
            })
            .child(tools)
            .children(favorite)
            .child(self.queue)
            .child(self.volume);
        let row = h_flex()
            .w_full()
            .min_w_0()
            .gap(px(layout.gap()))
            .justify_between()
            .child(
                layout
                    .wing()
                    .debug_selector(|| "dock-track".into())
                    .child(self.track),
            );
        let dock = translucent_surface(
            v_flex()
                .debug_selector(|| "player-dock".into())
                .flex_none()
                .justify_center()
                .h(px(layout.height()))
                .mx(px(layout.margin()))
                .mb(px(layout.margin()))
                .px(px(layout.margin()))
                .occlude(),
            tokens::radius::LARGE,
            tint,
            cx,
        );
        if stacked {
            dock.child(row.child(transport).child(actions))
                .child(self.progress)
        } else {
            dock.child(
                row.child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .max_w(px(760.0))
                        .items_center()
                        .child(transport)
                        .child(self.progress),
                )
                .child(actions),
            )
        }
        .into_any_element()
    }
}
