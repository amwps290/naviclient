//! Main-window close policy and shared application shutdown preparation.

use gpui_kit::Decorations;

use crate::app::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CloseSource {
    /// Click on our client-side title bar's close button.
    TitleBarButton,
    /// Platform/compositor close request (`WM_CLOSE`, `WM_DELETE_WINDOW`,
    /// Wayland `xdg_toplevel::close`, including desktop session shutdown).
    PlatformRequest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MainWindowCloseAction {
    HideToTray,
    Minimize,
    Quit { force: bool },
}

fn decide_main_window_close(
    source: CloseSource,
    has_windows_hwnd: bool,
    close_minimizes: bool,
    client_decorated: bool,
    session_ending: bool,
) -> MainWindowCloseAction {
    // Never refuse a close request while the desktop session or OS is shutting
    // down; returning `false` stalls Wayland/X11 logout managers (e.g. KDE's
    // `KWin.Session.closeWaylandWindows`).
    if session_ending {
        return MainWindowCloseAction::Quit { force: true };
    }
    if has_windows_hwnd {
        return MainWindowCloseAction::HideToTray;
    }
    if close_minimizes {
        match source {
            CloseSource::TitleBarButton => return MainWindowCloseAction::Minimize,
            // Under client-side decorations our own title bar owns the close
            // button (`TitleBarButton`), so a platform close event only comes
            // from the compositor/WM or session shutdown. Never convert it into
            // a minimize or Linux shutdown will hang waiting for the window.
            CloseSource::PlatformRequest if !client_decorated => {
                return MainWindowCloseAction::Minimize;
            }
            CloseSource::PlatformRequest => {}
        }
    }
    MainWindowCloseAction::Quit { force: false }
}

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
            app.update(cx, |this, cx| {
                this.should_close_main_window(CloseSource::PlatformRequest, window, cx)
            })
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
                if this.should_close_main_window(CloseSource::TitleBarButton, window, cx) {
                    window.remove_window();
                }
            });
        }
    }

    fn should_close_main_window(
        &mut self,
        source: CloseSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let client_decorated = matches!(window.window_decorations(), Decorations::Client { .. });
        let session_ending = self.session_shutdown.is_ending();
        match decide_main_window_close(
            source,
            self.main_hwnd.is_some(),
            self.config.close_minimizes,
            client_decorated,
            session_ending,
        ) {
            MainWindowCloseAction::HideToTray => {
                if let Some(hwnd) = self.main_hwnd {
                    hide_main_window(hwnd);
                }
                false
            }
            MainWindowCloseAction::Minimize => {
                window.minimize_window();
                false
            }
            MainWindowCloseAction::Quit { force } => self.prepare_to_quit_with_policy(force, cx),
        }
    }

    pub(in crate::app) fn prepare_to_quit(&mut self, cx: &mut Context<Self>) -> bool {
        self.prepare_to_quit_with_policy(false, cx)
    }

    fn prepare_to_quit_with_policy(&mut self, force: bool, cx: &mut Context<Self>) -> bool {
        if !force && self.favorite_writes.load(Ordering::SeqCst) > 0 {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_csd_titlebar_close_minimizes_when_enabled() {
        assert_eq!(
            decide_main_window_close(CloseSource::TitleBarButton, false, true, true, false),
            MainWindowCloseAction::Minimize
        );
    }

    #[test]
    fn linux_csd_platform_close_quits_even_when_close_minimizes_is_enabled() {
        assert_eq!(
            decide_main_window_close(CloseSource::PlatformRequest, false, true, true, false),
            MainWindowCloseAction::Quit { force: false }
        );
    }

    #[test]
    fn linux_ssd_platform_close_minimizes_normally_but_quits_on_session_shutdown() {
        assert_eq!(
            decide_main_window_close(CloseSource::PlatformRequest, false, true, false, false),
            MainWindowCloseAction::Minimize
        );
        assert_eq!(
            decide_main_window_close(CloseSource::PlatformRequest, false, true, false, true),
            MainWindowCloseAction::Quit { force: true }
        );
    }

    #[test]
    fn session_shutdown_forces_quit_for_every_close_source() {
        assert_eq!(
            decide_main_window_close(CloseSource::TitleBarButton, false, true, true, true),
            MainWindowCloseAction::Quit { force: true }
        );
        assert_eq!(
            decide_main_window_close(CloseSource::PlatformRequest, false, false, true, true),
            MainWindowCloseAction::Quit { force: true }
        );
    }

    #[test]
    fn windows_hides_to_tray_outside_session_shutdown() {
        assert_eq!(
            decide_main_window_close(CloseSource::PlatformRequest, true, false, true, false),
            MainWindowCloseAction::HideToTray
        );
    }

    #[test]
    fn close_quits_when_close_minimizes_is_disabled() {
        assert_eq!(
            decide_main_window_close(CloseSource::TitleBarButton, false, false, true, false),
            MainWindowCloseAction::Quit { force: false }
        );
        assert_eq!(
            decide_main_window_close(CloseSource::PlatformRequest, false, false, false, false),
            MainWindowCloseAction::Quit { force: false }
        );
    }
}
