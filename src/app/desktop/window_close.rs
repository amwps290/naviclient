//! Main-window close policy and shared application shutdown preparation.

use crate::app::prelude::*;

impl NavidromeApp {
    pub(in crate::app) fn set_close_minimizes(&mut self, minimize: bool, cx: &mut Context<Self>) {
        self.config.close_minimizes = minimize;
        if let Err(error) = config::save(&self.config) {
            self.notify_error(t!(
                "Close behavior save failed: %{error}",
                error = format!("{error:#}")
            ));
        }
        cx.notify();
    }

    pub(in crate::app) fn install_main_window_close_handler(window: &Window, cx: &Context<Self>) {
        // The window root belongs to gpui-kit, not to NavidromeApp.
        let app = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            app.update(cx, |this, cx| this.should_close_main_window(window, cx))
                .unwrap_or(true)
        });
    }

    /// Client-side title bar (Linux); native window controls use the hook above.
    pub(in crate::app) fn close_button_handler(
        cx: &Context<Self>,
    ) -> impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static {
        let app = cx.weak_entity();
        move |_, window, cx| {
            let _ = app.update(cx, |this, cx| {
                if this.should_close_main_window(window, cx) {
                    window.remove_window();
                }
            });
        }
    }

    fn should_close_main_window(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(hwnd) = self.main_hwnd {
            hide_main_window(hwnd);
            return false;
        }
        if self.config.close_minimizes {
            window.minimize_window();
            return false;
        }
        self.prepare_to_quit(cx)
    }

    pub(in crate::app) fn prepare_to_quit(&mut self, cx: &mut Context<Self>) -> bool {
        if self.favorite_writes.load(Ordering::SeqCst) > 0 {
            self.notify_warning(t!(
                "Wait for the favorite operation to finish before closing."
            ));
            return false;
        }
        // The desktop lyrics window is independent. Leaving it open prevents
        // GPUI from quitting when the main window closes.
        self.close_overlay_lyrics(cx);
        self.save_playback_before_exit();
        true
    }
}
