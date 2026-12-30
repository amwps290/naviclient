//! 应用内按键分发与系统全局快捷键事件处理。

use super::bindings::match_shortcut;
use crate::app::prelude::*;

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
            || window.has_focused_input(cx)
            || self
                .playlist_ui
                .menu_focus
                .as_ref()
                .is_some_and(|focus| focus.contains_focused(window, cx))
        {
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
        if !self.state.settings.open
            && keystroke.modifiers.alt
            && !keystroke.modifiers.control
            && !keystroke.modifiers.shift
            && !keystroke.modifiers.platform
        {
            match keystroke.key.as_str() {
                "left" if self.navigate_back() => {
                    cx.notify();
                    return;
                }
                "right" if self.navigate_forward() => {
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }
        let Some(shortcut) = match_shortcut(&self.config.shortcuts, keystroke) else {
            return;
        };
        if self.fullscreen.is_active()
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
            ShortcutAction::ToggleQueue => {
                self.exit_fullscreen_player(window, cx);
                self.state.queue_drawer_open = !self.state.queue_drawer_open;
                cx.notify();
            }
            ShortcutAction::OpenSettings => {
                self.exit_fullscreen_player(window, cx);
                if self.state.settings.open {
                    self.state.settings.close();
                } else {
                    self.state.settings.open = true;
                }
                cx.notify();
            }
            ShortcutAction::CloseOverlays => {
                if self.fullscreen.is_active() {
                    self.exit_fullscreen_player(window, cx);
                } else {
                    self.state.close_top_overlay();
                }
                cx.notify();
            }
            ShortcutAction::FocusSearch => {
                self.exit_fullscreen_player(window, cx);
                self.focus_search(window, cx);
            }
        }
    }

    pub(in crate::app) fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.view == View::PlaylistDetail && !self.state.settings.open {
            self.focus_playlist_search(window, cx);
            return;
        }
        if self.browsing_bilibili() {
            if self.state.view == View::Playlists && !self.state.settings.open {
                self.bilibili_folder_search
                    .update(cx, |input, cx| input.focus(window, cx));
            } else {
                self.navigate_to(View::Search);
                self.bilibili_search_input
                    .update(cx, |input, cx| input.focus(window, cx));
            }
            cx.notify();
            return;
        }
        self.state.navigate_to(View::Search);
        cx.notify();
        let mut async_cx = window.to_async(cx);
        let _ = self
            .search_input
            .update_in(&mut async_cx, |input, window, cx| input.focus(window, cx));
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
