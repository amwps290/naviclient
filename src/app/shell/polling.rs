//! Background polling orchestration, independent of application construction.

use super::redraw::{PlaybackPresentation, PlaybackRedrawState, RedrawRequest, POLL_INTERVAL};
use crate::app::prelude::*;

impl NavidromeApp {
    pub(in crate::app) fn start_polling(window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let mut redraw = PlaybackRedrawState::new(std::time::Instant::now());
            loop {
                Timer::after(POLL_INTERVAL).await;
                if this
                    .update_in(cx, |this, window, cx| {
                        this.poll_background(window, cx, &mut redraw);
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn poll_background(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        redraw: &mut PlaybackRedrawState,
    ) {
        self.sync_gapless_transition();
        let mut changed = self.poll_tray_commands(window, cx);
        changed |= self.poll_global_shortcuts(window, cx);
        changed |= self.poll_media_commands(window, cx);
        // 单实例激活信号：显示并置前窗口。
        if single_instance::poll_activation() {
            if let Some(hwnd) = self.main_hwnd {
                show_main_window(hwnd);
            } else {
                window.activate_window();
            }
        }
        self.maybe_save_session();
        changed |= self.state.queue_undo.prune(std::time::Instant::now());
        // 先发布分区保护，再处理消息里的封面完成/淘汰。
        self.sync_cover_partitions();
        changed |= self.poll_messages(window, cx);
        changed |= self.poll_playlist_detail();
        changed |= self.poll_playlist_search(window, cx);
        changed |= self.poll_bilibili_workspace(window, cx);
        changed |= self.poll_logs(window, cx);
        self.flush_cover_demand();
        self.release_unused_cover_textures(window, cx);
        // 冲刷排队的 Toast：gpui-component 的通知系统由窗口 Root
        // 托管（自动消失、可关闭、主题化），需要 Window 句柄。
        for (kind, message) in self.pending_notifications.drain(..) {
            window.push_notification(
                match kind {
                    NotificationType::Error => Notification::error(message),
                    NotificationType::Info => Notification::info(message),
                    NotificationType::Success => Notification::success(message),
                    NotificationType::Warning => Notification::warning(message),
                },
                cx,
            );
        }
        self.handle_playback_end();
        self.poll_playback_reconnect();
        self.maybe_preload_next();
        self.maybe_scrobble_current();
        self.poll_listening_history();
        self.poll_loudness();
        self.maybe_notify_track_started();
        self.sync_tray_paused();
        changed |= self.poll_fullscreen(window, cx);
        let scrolling = self.state.lyrics.scroll_target.is_some();
        self.update_active_lyric();
        self.sync_overlay_lyrics(cx);
        changed |= self.vinyl_cover.poll_ready();
        let playback = self.audio.state();
        self.sync_media_session(&playback);
        // 可见但未聚焦的窗口仍应更新进度、歌词和动画。只有真正
        // 隐藏/最小化时才暂停重绘，避免切到别的应用后界面“冻住”。
        let visible = window.is_visible();
        let presentation = self.playback_presentation();
        let display_playback = self.playback_for_display();
        let now = std::time::Instant::now();
        self.ambient_palette
            .set_target(self.raw_now_playing_cover_palette(), now);
        changed |= self.ambient_palette.tick(now, visible);
        changed |= self.tick_turntable(
            now,
            &display_playback,
            self.turntable_visible(window),
            window,
        );
        changed |= self.vinyl_cover.tick(
            now,
            presentation.animate_cover(&playback, visible) && !self.turntable.motion.exchanging(),
        );
        if !visible {
            self.vinyl_cover.cancel_pending();
        }
        if redraw.should_redraw(
            std::time::Instant::now(),
            RedrawRequest {
                playback,
                presentation,
                visible,
                changed,
                scrolling,
            },
        ) {
            cx.notify();
        }
    }

    pub(in crate::app) fn playback_presentation(&self) -> PlaybackPresentation {
        if self.fullscreen.is_active() {
            return PlaybackPresentation::Fullscreen;
        }
        PlaybackPresentation::for_view(
            self.state.view,
            self.state.settings.open,
            self.mini_window.is_mini(),
        )
    }
}
