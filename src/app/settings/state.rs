//! Settings overlay state and mutually exclusive shortcut recording sessions.

use std::collections::HashSet;
use std::path::PathBuf;

use crate::global_shortcuts::ValidationError;
use crate::models::network::{NetworkError, SourceConnection};
use crate::models::{Config, ServerProfile, ShortcutAction};
use crate::source::SourceId;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::app) enum SettingsSection {
    #[default]
    Sources,
    Proxies,
    Playback,
    Lyrics,
    Desktop,
    Appearance,
    Shortcuts,
    Logs,
}

impl SettingsSection {
    pub(in crate::app) const ALL: [Self; 8] = [
        Self::Sources,
        Self::Proxies,
        Self::Playback,
        Self::Lyrics,
        Self::Desktop,
        Self::Appearance,
        Self::Shortcuts,
        Self::Logs,
    ];
}

/// Adding or editing a Navidrome server. A new server has no target yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::app) struct ServerDialog {
    pub(in crate::app) target: Option<String>,
    pub(in crate::app) connection: SourceConnection,
}

/// Adding or editing a proxy, with its inline validation error.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::app) struct ProxyDialog {
    pub(in crate::app) target: Option<String>,
    pub(in crate::app) error: Option<NetworkError>,
}

/// Adding or editing a local music folder source.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::app) struct LocalFolderDialog {
    pub(in crate::app) target: Option<String>,
    pub(in crate::app) roots: Vec<PathBuf>,
    pub(in crate::app) error: Option<String>,
}

/// Adding or editing a WebDAV / Alist storage source.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::app) struct WebDavDialog {
    pub(in crate::app) target: Option<String>,
    pub(in crate::app) connection: SourceConnection,
    pub(in crate::app) error: Option<String>,
}

/// Previewing and selecting items before restoring a `.navibackup.json` archive.
#[derive(Clone)]
pub(in crate::app) struct RestoreBackupDialog {
    pub(in crate::app) file_name: String,
    pub(in crate::app) bundle: crate::backup::BackupBundle,
    pub(in crate::app) selection: crate::backup::BackupSelection,
    pub(in crate::app) mode: crate::backup::RestoreMode,
}

impl std::fmt::Debug for RestoreBackupDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RestoreBackupDialog")
            .field("file_name", &self.file_name)
            .field("selection", &self.selection)
            .field("mode", &self.mode)
            .finish()
    }
}

impl PartialEq for RestoreBackupDialog {
    fn eq(&self, other: &Self) -> bool {
        self.file_name == other.file_name
            && self.selection == other.selection
            && self.mode == other.mode
            && self.bundle.exported_at == other.bundle.exported_at
    }
}

impl Eq for RestoreBackupDialog {}

/// The one settings dialog that may be open. The window owns the dialog
/// itself; this state decides its content and whether it should stay open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::app) enum SettingsDialog {
    Server(ServerDialog),
    Proxy(ProxyDialog),
    BilibiliLogin,
    RemoveBilibili(SourceId),
    LocalFolder(LocalFolderDialog),
    RemoveLocalFolder(SourceId),
    WebDav(WebDavDialog),
    RemoveWebDav(SourceId),
    RestoreBackup(Box<RestoreBackupDialog>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum ShortcutRecording {
    Local(ShortcutAction),
    Global(ShortcutAction),
}

#[derive(Default)]
pub(in crate::app) struct SettingsUi {
    pub(in crate::app) bilibili_login: super::bilibili_state::LoginState,
    pub(in crate::app) open: bool,
    pub(in crate::app) section: SettingsSection,
    pub(in crate::app) search: super::search::SettingsSearch,
    recording: Option<ShortcutRecording>,
    /// The action being edited and the action already using its binding.
    pub(in crate::app) shortcut_conflict: Option<(ShortcutAction, ShortcutAction)>,
    pub(in crate::app) global_shortcut_conflict: Option<(ShortcutAction, ShortcutAction)>,
    pub(in crate::app) global_shortcut_validation: Option<(ShortcutAction, ValidationError)>,
    /// Registration failures survive changes of the recording target.
    pub(in crate::app) global_shortcut_failures: HashSet<ShortcutAction>,
    pub(in crate::app) dialog: Option<SettingsDialog>,
    /// Background work finished the dialog; the next render closes it.
    close_requested: bool,
    pub(in crate::app) proxy_probes: super::proxy_probe::ProxyProbes,
    pub(in crate::app) cache_usage: Option<crate::config::CacheUsage>,
    pub(in crate::app) cache_busy: bool,
    pub(in crate::app) backup_selection: crate::backup::BackupSelection,
}

impl SettingsUi {
    pub(in crate::app) fn close(&mut self) {
        self.open = false;
        self.search.reset();
        self.bilibili_login.cancel();
        self.dismiss_dialog();
    }

    pub(in crate::app) fn open_dialog(&mut self, dialog: SettingsDialog) {
        self.dialog = Some(dialog);
        self.close_requested = false;
    }

    /// The app finished the dialog's task (saved, signed in, removed).
    pub(in crate::app) fn dismiss_dialog(&mut self) {
        if self.dialog.take().is_some() {
            self.close_requested = true;
        }
    }

    /// The user closed the window dialog (Cancel, Escape, close button).
    pub(in crate::app) fn dialog_closed(&mut self) {
        self.dialog = None;
        self.close_requested = false;
    }

    pub(in crate::app) fn take_close_request(&mut self) -> bool {
        std::mem::take(&mut self.close_requested)
    }

    /// The Save action must address the profile shown in the dialog. An
    /// obsolete edit target must never fall back to another server.
    pub(in crate::app) fn server_form_target<'a>(
        &self,
        config: &'a Config,
    ) -> Option<&'a ServerProfile> {
        let Some(SettingsDialog::Server(ServerDialog {
            target: Some(id), ..
        })) = &self.dialog
        else {
            return None;
        };
        config.servers.iter().find(|profile| &profile.id == id)
    }

    pub(in crate::app) fn recording(&self) -> Option<ShortcutRecording> {
        self.recording
    }

    pub(in crate::app) fn is_recording(&self, action: ShortcutAction, global: bool) -> bool {
        self.recording
            == Some(if global {
                ShortcutRecording::Global(action)
            } else {
                ShortcutRecording::Local(action)
            })
    }

    pub(in crate::app) fn start_recording(&mut self, recording: ShortcutRecording) {
        self.clear_recording_messages();
        self.recording = Some(recording);
    }

    /// Return whether the global shortcut backend needs to resume registration.
    pub(in crate::app) fn cancel_recording(&mut self) -> bool {
        let was_recording = self.recording.take().is_some();
        self.clear_recording_messages();
        was_recording
    }

    fn clear_recording_messages(&mut self) {
        self.shortcut_conflict = None;
        self.global_shortcut_conflict = None;
        self.global_shortcut_validation = None;
    }
}

#[cfg(test)]
mod tests;
