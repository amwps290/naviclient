//! 应用内按键分发与系统全局快捷键事件处理。

use super::bindings::match_shortcut;
use crate::app::prelude::*;
use crate::app::shell::navigation::BackIntent;
use gpui_kit::Focusable;

impl NavidromeApp {
    pub(in crate::app) fn poll_global_shortcuts(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut changed = false;
        for _ in 0..32 {
            let Some(event) = self.global_shortcuts.try_recv() else {
                break;
            };
            changed = true;
            match event {
                GlobalShortcutEvent::Triggered(action) => {
                    self.execute_playback_shortcut(action, window, cx);
                }
                GlobalShortcutEvent::RegistrationReport { failures } => {
                    self.state.settings.global_shortcut_failures = failures.into_iter().collect();
                }
            }
        }
        changed
    }

    /// 处理窗口内快捷键；录制优先，普通操作遵守输入框、弹窗和菜单焦点边界。
    pub(in crate::app) fn handle_keystroke(
        &mut self,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.lyrics_ui.dialog == Some(crate::app::player::lyrics_search::LyricsDialog::Search)
            && !window.has_focused_input(cx)
        {
            match keystroke.key.as_str() {
                "up" | "down" if !self.lyrics_ui.records.is_empty() => {
                    let count = self.lyrics_ui.records.len();
                    let index = match (self.lyrics_ui.selected, keystroke.key.as_str()) {
                        (Some(index), "up") => index.saturating_sub(1),
                        (Some(index), _) => (index + 1).min(count - 1),
                        _ => 0,
                    };
                    self.lyrics_ui.selected = Some(index);
                    self.lyrics_ui.candidates_scroll.scroll_to_item(index);
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }
        let can_record_shortcut =
            self.state.settings.open && self.state.settings.section == SettingsSection::Shortcuts;
        if !can_record_shortcut {
            self.cancel_shortcut_recording();
        }
        if let Some(recording) = self.state.settings.recording() {
            if keystroke.key == "escape" {
                self.cancel_shortcut_recording();
                cx.notify();
                return;
            }
            if !matches!(
                keystroke.key.as_str(),
                "control" | "shift" | "alt" | "platform" | "function"
            ) {
                match recording {
                    ShortcutRecording::Local(action) => self.assign_shortcut(action, keystroke, cx),
                    ShortcutRecording::Global(action) => {
                        self.assign_global_shortcut(action, keystroke, cx)
                    }
                }
            }
            return;
        }
        if window.has_active_dialog(cx)
            || self
                .playlist_ui
                .menu_focus
                .as_ref()
                .is_some_and(|focus| focus.contains_focused(window, cx))
        {
            return;
        }
        // Global search auto-focuses. Its history keys must still work, but
        // ordinary typing and all other editors retain their input boundary.
        let input_focused = window.has_focused_input(cx);
        if !self.fullscreen.is_active()
            && !self.mini_window.is_mini()
            && keystroke.modifiers.alt
            && !keystroke.modifiers.control
            && !keystroke.modifiers.shift
            && !keystroke.modifiers.platform
            && (!input_focused
                || self
                    .search_input
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(window)
                || self
                    .bilibili_search_input
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(window))
        {
            match keystroke.key.as_str() {
                "left" if self.state.can_go_back() => {
                    self.navigate_back(BackIntent::Back, window, cx);
                    return;
                }
                "right" if self.state.can_go_forward() => {
                    self.navigate_forward(window, cx);
                    return;
                }
                _ => {}
            }
        }
        if input_focused {
            return;
        }
        if self.handle_fullscreen_key(keystroke, window, cx) {
            return;
        }
        if !self.state.settings.open
            && self.state.queue_drawer_open
            && self.state.queue_drawer_tab == QueueDrawerTab::UpNext
        {
            if keystroke.key == "z"
                && (keystroke.modifiers.control || keystroke.modifiers.platform)
                && !keystroke.modifiers.shift
                && !keystroke.modifiers.alt
                && self.undo_queue_edit()
            {
                cx.notify();
                return;
            }
            if matches!(keystroke.key.as_str(), "delete" | "backspace")
                && !keystroke.modifiers.control
                && !keystroke.modifiers.alt
                && !keystroke.modifiers.platform
                && !keystroke.modifiers.shift
                && self.remove_selected_from_queue()
            {
                cx.notify();
                return;
            }
        }
        let Some(shortcut) = match_shortcut(&self.config.shortcuts, keystroke) else {
            return;
        };
        if (self.fullscreen.is_active() || self.mini_window.is_mini())
            && matches!(
                shortcut,
                ShortcutAction::SelectPrevious
                    | ShortcutAction::SelectNext
                    | ShortcutAction::SelectAll
                    | ShortcutAction::PlaySelected
            )
        {
            return;
        }
        if !self
            .shortcut_repeat
            .allows(keystroke, shortcut, std::time::Instant::now())
        {
            return;
        }
        match shortcut {
            ShortcutAction::SelectPrevious => {
                self.move_song_selection(-1, cx);
            }
            ShortcutAction::SelectNext => {
                self.move_song_selection(1, cx);
            }
            ShortcutAction::SelectAll => {
                self.select_all_songs(cx);
            }
            ShortcutAction::PlaySelected => {
                self.play_selected_song(cx);
            }
            ShortcutAction::TogglePlayback
            | ShortcutAction::Previous
            | ShortcutAction::Next
            | ShortcutAction::SeekBack
            | ShortcutAction::SeekForward
            | ShortcutAction::VolumeUp
            | ShortcutAction::VolumeDown
            | ShortcutAction::ToggleMute => {
                self.execute_playback_shortcut(shortcut, window, cx);
            }
            ShortcutAction::ToggleFavorite => {
                if let Some(target) = self.favoritable_now_playing().and_then(Song::media_key) {
                    self.toggle_favorite(
                        Some(&target.source),
                        FavoriteKey::new(FavoriteKind::Song, target.remote_id),
                    );
                    cx.notify();
                } else if let Some(source) = self.other_playback_label() {
                    if self
                        .state
                        .now_playing
                        .as_ref()
                        .and_then(|song| song.source.as_ref())
                        .is_some_and(|id| id.provider.capabilities().favorite_write)
                    {
                        self.notify_warning(t!(
                            "Browse “%{source}” to change favorites.",
                            source = source
                        ));
                    }
                }
            }
            ShortcutAction::ToggleShuffle => {
                self.toggle_shuffle(cx);
            }
            ShortcutAction::CycleRepeat => {
                self.cycle_repeat(cx);
            }
            ShortcutAction::ToggleNowPlaying => {
                self.exit_mini_mode(window, cx);
                if self.fullscreen.is_active() {
                    self.exit_fullscreen_player(window, cx);
                    self.open_now_playing();
                } else if self.state.view == View::NowPlaying {
                    self.leave_now_playing();
                } else {
                    self.open_now_playing();
                }
                cx.notify();
            }
            ShortcutAction::ToggleFullscreen => self.toggle_fullscreen_player(window, cx),
            ShortcutAction::ToggleMiniPlayer => {
                self.exit_fullscreen_player(window, cx);
                self.toggle_mini_mode(window, cx);
            }
            ShortcutAction::ToggleQueue => self.toggle_queue_drawer(window, cx),
            ShortcutAction::OpenSettings => self.toggle_settings(window, cx),
            ShortcutAction::CloseOverlays => {
                if self.fullscreen.is_active() {
                    self.exit_fullscreen_player(window, cx);
                } else if !self.mini_window.is_mini() {
                    self.navigate_back(BackIntent::Escape, window, cx);
                }
            }
            ShortcutAction::FocusSearch => self.focus_search(window, cx),
        }
    }

    pub(in crate::app) fn execute_playback_shortcut(
        &mut self,
        action: ShortcutAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            ShortcutAction::TogglePlayback => self.toggle_playback(),
            ShortcutAction::Previous => self.skip(-1),
            ShortcutAction::Next => self.skip(1),
            ShortcutAction::SeekBack => self.seek_by(-5),
            ShortcutAction::SeekForward => self.seek_by(5),
            ShortcutAction::VolumeUp => self.adjust_volume(0.05, window, cx),
            ShortcutAction::VolumeDown => self.adjust_volume(-0.05, window, cx),
            ShortcutAction::ToggleMute => self.toggle_mute(window, cx),
            _ => return,
        }
        cx.notify();
    }
}
