//! Presentation transitions shared by toolbar, sidebar and keyboard actions.

use crate::app::prelude::*;
use gpui_kit::FocusHandle;

/// An overlay must not leave an underlying text input consuming queue shortcuts.
/// Only restore a still-mounted target, and never override an explicit new focus.
pub(in crate::app) struct OverlayFocus {
    pub(in crate::app) handle: FocusHandle,
    previous: Option<FocusHandle>,
    visible: bool,
}

impl OverlayFocus {
    pub(in crate::app) fn new(cx: &App) -> Self {
        Self {
            handle: cx.focus_handle(),
            previous: None,
            visible: false,
        }
    }

    /// Returns true exactly once per opening, including automatic settings opens.
    fn sync(&mut self, visible: bool, window: &mut Window, cx: &mut App) -> bool {
        if self.visible == visible {
            return false;
        }
        self.visible = visible;
        if visible {
            self.previous = window.focused(cx);
            if !window.has_active_dialog(cx) {
                self.handle.focus(window, cx);
            }
            return true;
        }
        let previous = self.previous.take();
        if !window.has_active_dialog(cx)
            && (self.handle.contains_focused(window, cx) || window.focused(cx).is_none())
        {
            if let Some(focus) = previous.filter(|focus| focus.is_rendered(window)) {
                focus.focus(window, cx);
            } else {
                window.blur(cx);
            }
        }
        false
    }
}

impl AppState {
    pub(in crate::app) fn close_queue_drawer(&mut self) {
        self.queue_drawer_open = false;
        self.clear_drawer_selection();
    }

    fn clear_drawer_selection(&mut self) {
        if self
            .song_selection
            .multi()
            .is_some_and(|selection| selection.scope.is_drawer())
        {
            self.song_selection.clear_multi();
        }
    }

    fn toggle_queue_drawer(&mut self) {
        // Settings can cover an already open drawer. Reveal it instead of
        // closing two layers and silently clearing the underlying selection.
        if self.queue_drawer_open && !self.settings.open {
            self.close_queue_drawer();
        } else {
            self.settings.close();
            self.queue_drawer_open = true;
        }
    }

    pub(in crate::app) fn select_drawer_tab(&mut self, tab: QueueDrawerTab) {
        if self.queue_drawer_tab != tab {
            self.queue_drawer_tab = tab;
            self.clear_drawer_selection();
        }
    }
}

impl NavidromeApp {
    pub(in crate::app) fn sync_shell_overlays(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Unwind the upper layer first. Source connection errors and page
        // navigation can also change settings visibility without a Window.
        let main_window = !self.fullscreen.is_active() && !self.mini_window.is_mini();
        let settings = main_window && self.state.settings.open;
        if !settings && self.settings_focus.visible {
            self.cancel_shortcut_recording();
            self.clear_settings_search(window, cx);
            self.settings_focus.sync(false, window, cx);
        }
        self.drawer_focus
            .sync(main_window && self.state.queue_drawer_open, window, cx);
        if settings && self.settings_focus.sync(true, window, cx) {
            self.refresh_output_devices(cx);
            if self.state.settings.section == SettingsSection::Logs {
                self.logs.refresh();
            }
        }
    }

    pub(in crate::app) fn toggle_queue_drawer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.exit_fullscreen_player(window, cx);
        self.exit_mini_mode(window, cx);
        self.state.toggle_queue_drawer();
        cx.notify();
    }

    pub(in crate::app) fn toggle_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.exit_fullscreen_player(window, cx);
        self.exit_mini_mode(window, cx);
        if self.state.settings.open {
            self.close_settings(cx);
        } else {
            self.state.settings.open = true;
            cx.notify();
        }
    }

    pub(in crate::app) fn open_source_settings(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.settings.open = true;
        self.select_settings_section(SettingsSection::Sources, window, cx);
    }

    pub(in crate::app) fn close_settings(&mut self, cx: &mut Context<Self>) {
        self.cancel_shortcut_recording();
        self.state.settings.close();
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
