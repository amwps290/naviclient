//! Queue drawer chrome and controls. Song-list virtualization stays in
//! `views.rs`; this module owns the drawer-specific header, tabs, empty states
//! and queue actions so the main view router does not absorb another large UI.

use crate::app::prelude::*;
use crate::app::widgets::segmented_pill::{
    sliding_segmented_control, SegmentedItem, SegmentedStyle,
};
use gpui_kit::component::menu::PopupMenuItem;

impl NavidromeApp {
    pub(in crate::app) fn render_queue_drawer(
        &self,
        width: f32,
        player_clearance: f32,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let tab = self.state.queue_drawer_tab;
        let visible_count = match tab {
            QueueDrawerTab::UpNext => self.state.queue.len(),
            QueueDrawerTab::History => self.state.listening.recent_songs().len(),
        };
        let dim = if cx.theme().is_dark() { 0.28 } else { 0.12 };

        let drawer = translucent_surface(
            v_flex()
                .id("queue-drawer")
                .relative()
                .w(px(width))
                .h_full()
                .min_w_0()
                .flex_none()
                .occlude()
                .overflow_hidden(),
            tokens::radius::LARGE,
            self.now_playing_cover_palette().map(|(base, _)| base),
            cx,
        )
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(self.render_queue_drawer_header(tab, visible_count, cx))
        .when(tab == QueueDrawerTab::UpNext, |this| {
            this.children(self.render_queue_undo_banner(cx))
        })
        .when(
            tab == QueueDrawerTab::UpNext && self.state.queue.is_empty(),
            |this| this.child(self.render_queue_empty_state(false, cx)),
        )
        .when(
            tab == QueueDrawerTab::UpNext && !self.state.queue.is_empty(),
            |this| {
                this.child(
                    v_flex()
                        .flex_1()
                        .min_h(px(200.0))
                        .pt_1()
                        .child(self.render_song_list(SongScope::Queue, cx)),
                )
            },
        )
        .when(
            tab == QueueDrawerTab::History && self.state.listening.recent_songs().is_empty(),
            |this| this.child(self.render_queue_empty_state(true, cx)),
        )
        .when(
            tab == QueueDrawerTab::History && !self.state.listening.recent_songs().is_empty(),
            |this| {
                this.child(
                    v_flex()
                        .flex_1()
                        .min_h(px(200.0))
                        .pt_1()
                        .child(self.render_song_list(SongScope::History, cx)),
                )
            },
        )
        .with_animation(
            "queue-drawer-enter",
            Animation::new(motion::STANDARD).with_easing(ease_out_quint()),
            |this, delta| {
                this.left(px(motion::lerp(28.0, 0.0, delta)))
                    .opacity(motion::lerp(0.65, 1.0, delta))
            },
        );

        div()
            .id("queue-backdrop")
            .absolute()
            .inset_0()
            .pt(px(tokens::QUEUE_DRAWER_MARGIN))
            .pr(px(tokens::QUEUE_DRAWER_MARGIN))
            .pb(px(player_clearance))
            .occlude()
            .flex()
            .justify_end()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.state.queue_drawer_open = false;
                    this.clear_song_multi();
                    cx.notify();
                }),
            )
            .child(drawer)
            .with_animation(
                "queue-backdrop-enter",
                Animation::new(motion::FAST).with_easing(motion::ease_out_cubic),
                move |this, delta| this.bg(hsla(0.0, 0.0, 0.0, dim * delta)),
            )
            .into_any_element()
    }

    pub(in crate::app) fn render_queue_drawer_header(
        &self,
        tab: QueueDrawerTab,
        visible_count: usize,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let p = palette(cx);
        let dark = cx.theme().is_dark();
        let divider = if dark {
            hsla(0.0, 0.0, 1.0, 0.07)
        } else {
            p.border.opacity(0.6)
        };
        let has_current = self
            .state
            .queue_index
            .is_some_and(|index| index < self.state.queue.len());
        let subtitle = if tab == QueueDrawerTab::UpNext && self.state.auto_continue.loading() {
            t!("Finding more music…").to_string()
        } else {
            self.queue_drawer_subtitle(tab, visible_count)
        };

        v_flex()
            .flex_none()
            .w_full()
            .px_3p5()
            .pt_3()
            .pb_2p5()
            .gap_2()
            .border_b_1()
            .border_color(divider)
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child({
                        let selected = QueueDrawerTab::ALL
                            .iter()
                            .position(|&c| c == tab)
                            .unwrap_or(0);
                        let items = QueueDrawerTab::ALL
                            .into_iter()
                            .map(|choice| {
                                let handler = cx.listener(move |this, _, _, cx| {
                                    this.state.queue_drawer_tab = choice;
                                    this.clear_song_multi();
                                    cx.notify();
                                });
                                SegmentedItem {
                                    id: match choice {
                                        QueueDrawerTab::UpNext => "queue-tab-up-next".into(),
                                        QueueDrawerTab::History => "queue-tab-history".into(),
                                    },
                                    label: choice.label().into(),
                                    tooltip: None,
                                    on_click: Box::new(handler),
                                }
                            })
                            .collect();
                        sliding_segmented_control(
                            "queue-drawer-tabs-spring",
                            items,
                            selected,
                            SegmentedStyle::soft(30.0, 96.0, 13.0, cx),
                            cx,
                        )
                    })
                    .child(
                        h_flex()
                            .flex_none()
                            .items_center()
                            .gap_0p5()
                            .when(tab == QueueDrawerTab::UpNext && has_current, |this| {
                                this.child(
                                    icon_button(
                                        "drawer-queue-locate-current",
                                        AppIcon::VinylGrooves,
                                        t!("Jump to current track"),
                                        tokens::ICON_BUTTON_XS,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.scroll_queue_to_current();
                                        cx.notify();
                                    })),
                                )
                            })
                            .when(tab == QueueDrawerTab::UpNext, |this| {
                                this.child(self.render_queue_menu_button(cx))
                            })
                            .child(
                                icon_button(
                                    "close-queue-drawer",
                                    AppIcon::Close,
                                    t!("Close"),
                                    tokens::ICON_BUTTON_XS,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.queue_drawer_open = false;
                                    this.clear_song_multi();
                                    cx.notify();
                                })),
                            ),
                    ),
            )
            .child(
                div()
                    .px_0p5()
                    .text_xs()
                    .text_color(p.text_muted)
                    .truncate()
                    .child(subtitle),
            )
            .into_any_element()
    }

    fn render_queue_menu_button(&self, cx: &Context<Self>) -> gpui_kit::AnyElement {
        let app = cx.entity().downgrade();
        let auto_continue = self.config.auto_continue;
        let has_queue = !self.state.queue.is_empty();
        let has_after = self
            .state
            .queue_index
            .is_some_and(|index| index + 1 < self.state.queue.len());
        let can_save_playlist = has_queue
            && !self.state.playlists.editing()
            && self.api.as_ref().is_some_and(|api| {
                api.capabilities().playlist_write
                    && self
                        .state
                        .queue
                        .songs()
                        .all(|song| song.belongs_to(api.id()))
            });
        let split_save_scope = can_save_playlist
            && self
                .state
                .queue_index
                .is_some_and(|index| index > 0 && index < self.state.queue.len());

        icon_button(
            "drawer-queue-actions",
            AppIcon::More,
            t!("More actions"),
            tokens::ICON_BUTTON_XS,
        )
        .dropdown_menu(move |menu, _, cx| {
            app.update(cx, |this, cx| {
                let mut menu = menu.item(
                    PopupMenuItem::new(t!("Automatic continuation"))
                        .checked(auto_continue)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_auto_continue(!auto_continue, cx);
                        })),
                );
                if has_queue {
                    menu = menu.separator().item(
                        PopupMenuItem::new(t!("Play all")).on_click(cx.listener(
                            |this, _, _, cx| {
                                if !this.state.queue.is_empty() {
                                    this.play_song_at_scope(SongScope::Queue, 0);
                                }
                                cx.notify();
                            },
                        )),
                    );
                    if split_save_scope {
                        let total = this.state.queue.len();
                        let current = this.state.queue_index.unwrap_or(0).min(total);
                        let remaining = total.saturating_sub(current);
                        menu = menu
                            .item(
                                PopupMenuItem::new(t!(
                                    "Save entire queue (%{count})",
                                    count = total
                                ))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.name_playlist(
                                        None,
                                        this.state.queue.song_ids(),
                                        window,
                                        cx,
                                    );
                                })),
                            )
                            .item(
                                PopupMenuItem::new(t!(
                                    "Save current & upcoming (%{count})",
                                    count = remaining
                                ))
                                .disabled(remaining == 0)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if let Some(index) = this.state.queue_index {
                                        let ids = this.state.queue.song_ids_from(index);
                                        if !ids.is_empty() {
                                            this.name_playlist(None, ids, window, cx);
                                        }
                                    }
                                })),
                            );
                    } else if can_save_playlist {
                        menu = menu.item(
                            PopupMenuItem::new(t!("Save as playlist")).on_click(cx.listener(
                                |this, _, window, cx| {
                                    if this.api.as_ref().is_some_and(|api| {
                                        api.capabilities().playlist_write
                                            && this
                                                .state
                                                .queue
                                                .songs()
                                                .all(|song| song.belongs_to(api.id()))
                                    }) {
                                        this.name_playlist(
                                            None,
                                            this.state.queue.song_ids(),
                                            window,
                                            cx,
                                        );
                                    }
                                },
                            )),
                        );
                    }
                    menu = menu.separator();
                    if has_after {
                        menu = menu.item(
                            PopupMenuItem::new(t!("Clear after current")).on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.clear_queue_after_current();
                                    cx.notify();
                                },
                            )),
                        );
                    }
                    menu = menu.item(
                        PopupMenuItem::new(t!("Clear queue")).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.clear_queue();
                                cx.notify();
                            },
                        )),
                    );
                }
                menu
            })
            .expect("app owns queue menu")
        })
        .into_any_element()
    }

    pub(in crate::app) fn render_queue_empty_state(
        &self,
        history: bool,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let (title, description) = if history {
            (
                t!("No listening history yet"),
                t!("Tracks appear here when playback starts."),
            )
        } else {
            (
                t!("Queue is empty"),
                t!("Start playing an album or playlist to build a queue."),
            )
        };
        v_flex()
            .flex_1()
            .items_center()
            .justify_center()
            .px_6()
            .gap_2()
            .text_center()
            .child(
                Icon::new(AppIcon::Queue)
                    .with_size(px(28.0))
                    .text_color(cx.theme().muted_foreground),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(description),
            )
            .into_any_element()
    }

    fn queue_drawer_subtitle(&self, tab: QueueDrawerTab, visible_count: usize) -> String {
        let mut parts = vec![
            self.playback_source_label(),
            t!("%{count} tracks", count = visible_count).to_string(),
        ];
        if tab == QueueDrawerTab::UpNext && visible_count > 0 {
            let total_secs = self.state.queue.total_duration_secs();
            if total_secs > 0 {
                parts.push(format_duration(
                    Some(total_secs.min(i32::MAX as u64) as i32),
                ));
            }
        }
        parts.join(" · ")
    }

    fn render_queue_undo_banner(&self, cx: &Context<Self>) -> Option<gpui_kit::AnyElement> {
        let now = std::time::Instant::now();
        let entry = self.state.queue_undo.active(now)?;
        let revision = self.state.queue_undo.revision();
        let remaining = entry.expires_at.saturating_duration_since(now);
        let initial_ratio = (remaining.as_secs_f32()
            / super::undo::QUEUE_UNDO_TTL.as_secs_f32())
        .clamp(0.0, 1.0);
        let p = palette(cx);
        let label = entry.kind.label();
        Some(
            div()
                .flex_none()
                .px_3()
                .pb_2()
                .child(
                    v_flex()
                        .id(SharedString::from(format!("queue-undo-banner-{revision}")))
                        .relative()
                        .w_full()
                        .overflow_hidden()
                        .rounded(px(tokens::radius::ROW))
                        .bg(p.brand_soft)
                        .border_1()
                        .border_color(p.brand.opacity(0.22))
                        .child(
                            h_flex()
                                .w_full()
                                .px_3()
                                .py_1p5()
                                .gap_2()
                                .items_center()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_xs()
                                        .text_color(p.text)
                                        .truncate()
                                        .child(label),
                                )
                                .child(
                                    ghost_button("queue-undo-action")
                                        .icon(KitIcon::Undo2)
                                        .label(t!("Undo"))
                                        .tooltip(t!("Undo (Ctrl+Z)"))
                                        .dense_action()
                                        .text_color(p.brand)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.undo_queue_edit();
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    icon_button(
                                        "queue-undo-dismiss",
                                        AppIcon::Close,
                                        t!("Dismiss"),
                                        tokens::ICON_BUTTON_XS,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.queue_undo.clear();
                                        cx.notify();
                                    })),
                                ),
                        )
                        .child(
                            div().w_full().h(px(2.0)).bg(p.brand.opacity(0.10)).child(
                                div()
                                    .h_full()
                                    .bg(p.brand.opacity(0.65))
                                    .with_animation(
                                        SharedString::from(format!(
                                            "queue-undo-progress-{revision}"
                                        )),
                                        Animation::new(remaining.max(Duration::from_millis(1))),
                                        move |this, delta| {
                                            this.w(relative(
                                                (initial_ratio * (1.0 - delta)).clamp(0.0, 1.0),
                                            ))
                                        },
                                    ),
                            ),
                        )
                        .with_animation(
                            SharedString::from(format!("queue-undo-enter-{revision}")),
                            Animation::new(motion::FAST).with_easing(ease_out_quint()),
                            |this, delta| {
                                this.top(px(motion::lerp(-6.0, 0.0, delta)))
                                    .opacity(delta)
                            },
                        ),
                )
                .into_any_element(),
        )
    }
}
