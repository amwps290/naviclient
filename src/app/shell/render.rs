//! GPUI 主窗口渲染循环与顶层布局。

use crate::app::prelude::*;
use crate::app::style::cover_tint::{cover_tint, tint_background, TintSurface};

impl Render for NavidromeApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Advance the native-image protection set on rendered frames only,
        // not on every background poll while the window is hidden.
        // Some(empty) is a rendered scene with no artwork; None means no
        // new frame since the last poll, so the previous scene still owns it.
        self.cover_visible.get_mut().get_or_insert_default().clear();
        self.cover_textures.borrow_mut().release(window, cx);
        for image in self.default_cover_thumbnails.borrow_mut().take_releases() {
            if let Err(error) = window.drop_image(image) {
                log::warn!("failed to release default cover thumbnail: {error}");
            }
        }
        for image in self.cover_thumbnails.borrow_mut().take_releases() {
            if let Err(error) = window.drop_image(image) {
                log::warn!("failed to release cover thumbnail: {error}");
            }
        }
        // Reconnect also runs without a Window. Clear both draft and text undo
        // history before painting a different library, even if the field looks empty.
        if std::mem::take(&mut self.reset_search_input) {
            self.search_input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.sync_shell_overlays(window, cx);
        self.sync_lyrics_dialog(window, cx);
        self.sync_fullscreen_viewport(window);
        let playback = self.playback_for_display();
        let turntable_needed = self.fullscreen.is_active()
            || self.mini_window.is_mini()
            || self.turntable_visible(window);
        if turntable_needed {
            let cover = self
                .state
                .now_playing
                .as_ref()
                .and_then(|song| self.song_cover_image(song))
                .cloned()
                .unwrap_or_else(|| self.default_cover.clone());
            self.sync_turntable(cover.clone(), &playback, window);
            let animate_cover = self
                .playback_presentation()
                .animate_cover(&playback, window.is_visible());
            self.vinyl_cover
                .prepare(cover, animate_cover, &self.runtime, window);
        }
        self.ambient_palette.set_target(
            self.raw_now_playing_cover_palette(),
            std::time::Instant::now(),
        );
        self.sync_seek_slider(&playback, window, cx);

        if self.fullscreen.is_active() {
            return self.render_fullscreen_player(window, cx);
        }

        if self.mini_window.is_mini() {
            self.sync_mini_window_size(window);
            return self.render_mini(window, cx);
        }

        let settings_open = self.state.settings.open;
        let layout = self.shell_layout(window);

        if self.state.view == View::NowPlaying {
            let tint = cover_tint(
                TintSurface::NowPlaying,
                self.now_playing_cover_palette(),
                cx.theme().background,
                cx.theme().is_dark(),
            );

            return v_flex()
                .size_full()
                .text_color(cx.theme().foreground)
                .bg(tint_background(tint, cx.theme().background, 120.0))
                .child(
                    TitleBar::new()
                        .on_close_window(Self::close_button_handler(cx))
                        .bg(cx.theme().transparent)
                        .border_color(cx.theme().transparent)
                        .child(self.render_now_playing_titlebar(cx)),
                )
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .child(
                            div()
                                .relative()
                                .size_full()
                                .child(self.render_now_playing(window, cx))
                                .with_animation(
                                    "view-enter-now-playing",
                                    Animation::new(motion::STANDARD).with_easing(ease_out_quint()),
                                    |this, delta| {
                                        this.top(px(motion::lerp(10.0, 0.0, delta)))
                                            .opacity(motion::lerp(0.76, 1.0, delta))
                                    },
                                ),
                        )
                        .when(self.state.queue_drawer_open, |this| {
                            this.child(self.render_queue_drawer(
                                layout.queue_drawer_width,
                                layout.player_clearance(),
                                cx,
                            ))
                        })
                        .when(settings_open, |this| {
                            this.child(self.render_settings_overlay(
                                layout.auto_collapsed,
                                layout.player_clearance(),
                                cx,
                            ))
                        })
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom_0()
                                .child(self.render_player(layout.player, cx)),
                        ),
                )
                .into_any_element();
        }

        let player_clearance = layout.player_clearance();
        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                TitleBar::new()
                    .on_close_window(Self::close_button_handler(cx))
                    .child(self.render_main_titlebar(cx)),
            )
            .child(
                h_flex()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_sidebar(&layout, cx))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(
                                div()
                                    .id("content")
                                    .size_full()
                                    .overflow_y_scroll()
                                    .track_scroll(&self.content_scroll_handle)
                                    .on_scroll(cx.listener(|this, _, _, _| {
                                        this.maybe_load_more_content();
                                    }))
                                    .when(!self.state.view.has_detail_hero(), |this| {
                                        this.px(px(layout.page_padding))
                                            .pt(px(layout.page_padding))
                                            .pb(px(layout.page_padding + player_clearance))
                                    })
                                    .child(
                                        div()
                                            .w_full()
                                            .when(self.state.view.scrolls_internally(), |this| {
                                                this.h_full()
                                            })
                                            .child(self.render_content(window, cx))
                                            .with_animation(
                                                SharedString::from(format!(
                                                    "view-enter-{:?}",
                                                    self.state.view
                                                )),
                                                Animation::new(motion::FAST)
                                                    .with_easing(motion::ease_out_cubic),
                                                |this, delta| {
                                                    this.opacity(motion::lerp(0.72, 1.0, delta))
                                                },
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top_0()
                                    .bottom_0()
                                    .w(px(1.0))
                                    .bg(palette(cx).border.opacity(0.45)),
                            ),
                    )
                    .when(self.state.queue_drawer_open, |row| {
                        // 全站统一为右侧半透明悬浮抽屉：不挤压重排主内容，点击外部自动关闭。
                        row.child(self.render_queue_drawer(
                            layout.queue_drawer_width,
                            player_clearance,
                            cx,
                        ))
                    })
                    // 设置为内容区覆盖层：点击背景关闭，标题栏与播放条保持可操作。
                    .when(settings_open, |row| {
                        row.child(self.render_settings_overlay(
                            layout.auto_collapsed,
                            player_clearance,
                            cx,
                        ))
                    })
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .child(self.render_player(layout.player, cx)),
                    ),
            )
            .into_any_element()
    }
}
