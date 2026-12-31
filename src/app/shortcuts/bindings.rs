//! Shortcut matching, labels, display formatting, and binding conflicts.

use gpui_kit::Keystroke;
use rust_i18n::t;

use crate::models::ShortcutAction;

/// 按用户配置匹配快捷键动作。配置缺少新增动作时由 `binding` 回退默认值。
pub(in crate::app) fn match_shortcut(
    settings: &crate::models::ShortcutSettings,
    keystroke: &Keystroke,
) -> Option<ShortcutAction> {
    let os = crate::operating_system();
    ShortcutAction::ALL.into_iter().find(|action| {
        Keystroke::parse_with_os(settings.binding(*action), os).is_ok_and(|binding| {
            binding.key == keystroke.key && binding.modifiers == keystroke.modifiers
        })
    })
}

pub(in crate::app) fn shortcut_label(action: ShortcutAction) -> std::borrow::Cow<'static, str> {
    shortcut_label_in(action, &rust_i18n::locale())
}

pub(in crate::app) fn shortcut_label_in(
    action: ShortcutAction,
    locale: &str,
) -> std::borrow::Cow<'static, str> {
    match action {
        ShortcutAction::TogglePlayback => t!("Play / pause", locale = locale),
        ShortcutAction::Previous => t!("Previous track", locale = locale),
        ShortcutAction::Next => t!("Next track", locale = locale),
        ShortcutAction::SeekBack => t!("Seek backward 5 seconds", locale = locale),
        ShortcutAction::SeekForward => t!("Seek forward 5 seconds", locale = locale),
        ShortcutAction::VolumeUp => t!("Volume up", locale = locale),
        ShortcutAction::VolumeDown => t!("Volume down", locale = locale),
        ShortcutAction::ToggleMute => t!("Mute / unmute", locale = locale),
        ShortcutAction::ToggleFavorite => {
            t!("Favorite / unfavorite current track", locale = locale)
        }
        ShortcutAction::ToggleShuffle => t!("Toggle shuffle", locale = locale),
        ShortcutAction::CycleRepeat => t!("Cycle repeat mode", locale = locale),
        ShortcutAction::ToggleNowPlaying => t!("Open / close now playing", locale = locale),
        ShortcutAction::ToggleFullscreen => t!("Open / close fullscreen player", locale = locale),
        ShortcutAction::ToggleMiniPlayer => t!("Toggle mini player", locale = locale),
        ShortcutAction::ToggleQueue => t!("Open / close queue", locale = locale),
        ShortcutAction::FocusSearch => t!("Focus search", locale = locale),
        ShortcutAction::OpenSettings => t!("Open / close settings", locale = locale),
        ShortcutAction::CloseOverlays => t!("Close overlay / go back", locale = locale),
        ShortcutAction::SelectPrevious => t!("Select previous song", locale = locale),
        ShortcutAction::SelectNext => t!("Select next song", locale = locale),
        ShortcutAction::SelectAll => t!("Select all songs", locale = locale),
        ShortcutAction::PlaySelected => t!("Play selected song", locale = locale),
    }
}

pub(in crate::app) fn shortcut_display(binding: &str) -> String {
    let os = crate::operating_system();
    Keystroke::parse_with_os(binding, os)
        .map(|keystroke| keystroke.display(os).to_string())
        .unwrap_or_else(|_| binding.to_string())
}

pub(in crate::app) fn shortcut_conflict(
    settings: &crate::models::ShortcutSettings,
    target: ShortcutAction,
    binding: &str,
) -> Option<ShortcutAction> {
    let os = crate::operating_system();
    let normalized = Keystroke::parse_with_os(binding, os).ok()?.unparse(os);
    ShortcutAction::ALL.into_iter().find(|action| {
        *action != target
            && Keystroke::parse_with_os(settings.binding(*action), os)
                .is_ok_and(|candidate| candidate.unparse(os) == normalized)
    })
}

pub(in crate::app) fn global_shortcut_conflict(
    settings: &crate::models::GlobalShortcutSettings,
    target: ShortcutAction,
    binding: &str,
) -> Option<ShortcutAction> {
    let os = crate::operating_system();
    let normalized = Keystroke::parse_with_os(binding, os).ok()?.unparse(os);
    ShortcutAction::GLOBAL_PLAYBACK.into_iter().find(|action| {
        *action != target
            && Keystroke::parse_with_os(settings.binding(*action), os)
                .is_ok_and(|candidate| candidate.unparse(os) == normalized)
    })
}

#[cfg(test)]
mod tests;
