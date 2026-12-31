//! Known playback blockers only. Rendering a row must not open a provider,
//! resolve credentials, stat the filesystem or probe the network.

use crate::app::prelude::*;
use crate::app::settings::bilibili_state::{AccountStatus, LoginError};
use crate::local_playlists::EXTERNAL_FILES_PROFILE_ID;
use crate::offline::OfflineTrackStatus;
use crate::source::{ProviderKind, SourceId, SourceProfile};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum SourceIssue {
    Removed,
    Unconfigured,
    MissingProxy,
    MissingPath,
    NoFolders,
    Checking,
    Removing,
    SignIn,
    Account(LoginError),
    NotDownloaded,
    Unknown,
}

impl SourceIssue {
    pub(in crate::app) fn message(self) -> SharedString {
        match self {
            Self::Removed => t!("Source removed"),
            Self::Unconfigured => t!("Not configured yet"),
            Self::MissingProxy => t!("Proxy unavailable"),
            Self::MissingPath => t!("Missing file path"),
            Self::NoFolders => t!("No folders configured"),
            Self::Checking => t!("Verifying Bilibili account…"),
            Self::Removing => t!("Removing Bilibili account…"),
            Self::SignIn => t!("Sign in to Bilibili"),
            Self::Account(error) => return error.message(),
            Self::NotDownloaded => t!("Not downloaded"),
            Self::Unknown => t!("Unknown source"),
        }
        .into()
    }
}

fn configured(
    config: &Config,
    id: &SourceId,
    account: Option<&AccountStatus>,
    song: &Song,
) -> Result<(), SourceIssue> {
    // An inactive but configured library is a valid handoff target. The
    // connection status of the library being browsed says nothing about it.
    match id.provider {
        ProviderKind::OpenSubsonic => {
            let server = config
                .servers
                .iter()
                .find(|s| s.id == id.profile_id)
                .ok_or(SourceIssue::Removed)?;
            if !server.is_configured() {
                return Err(SourceIssue::Unconfigured);
            }
        }
        ProviderKind::LocalFolder => {
            let has_path = song
                .path
                .as_deref()
                .is_some_and(|path| !path.trim().is_empty());
            if id.profile_id == EXTERNAL_FILES_PROFILE_ID {
                return has_path.then_some(()).ok_or(SourceIssue::MissingPath);
            }
            let roots = config
                .sources
                .iter()
                .find_map(|profile| match profile {
                    SourceProfile::LocalFolder { id: key, roots, .. } if *key == id.profile_id => {
                        Some(roots)
                    }
                    _ => None,
                })
                .ok_or(SourceIssue::Removed)?;
            // M3U8 imports can still play a direct file with no indexed roots.
            if roots.is_empty() && !has_path {
                return Err(SourceIssue::NoFolders);
            }
            return Ok(());
        }
        ProviderKind::WebDav => {
            let url = config
                .sources
                .iter()
                .find_map(|profile| match profile {
                    SourceProfile::WebDav {
                        id: key, base_url, ..
                    } if *key == id.profile_id => Some(base_url),
                    _ => None,
                })
                .ok_or(SourceIssue::Removed)?;
            if crate::source::webdav::normalize_webdav_url(url).is_err() {
                return Err(SourceIssue::Unconfigured);
            }
        }
        ProviderKind::Bilibili => {
            let owner = config
                .sources
                .iter()
                .find_map(|profile| match profile {
                    SourceProfile::Bilibili {
                        id: key,
                        account_id,
                        ..
                    } if *key == id.profile_id => Some(*account_id),
                    _ => None,
                })
                .ok_or(SourceIssue::Removed)?;
            match account {
                Some(AccountStatus::Checking { .. }) => return Err(SourceIssue::Checking),
                Some(AccountStatus::Removing) => return Err(SourceIssue::Removing),
                Some(AccountStatus::Failed(error)) => return Err(SourceIssue::Account(*error)),
                Some(AccountStatus::Ready(session)) if owner == Some(session.account_id()) => {}
                _ => return Err(SourceIssue::SignIn),
            }
        }
    }
    config
        .route_for(id)
        .map_err(|_| SourceIssue::MissingProxy)?;
    Ok(())
}

pub(in crate::app) fn source_issue(
    config: &Config,
    accounts: &HashMap<SourceId, AccountStatus>,
    song: &Song,
    offline: OfflineTrackStatus,
) -> Option<SourceIssue> {
    let id = song.source.as_ref()?;
    if let Err(reason) = configured(config, id, accounts.get(id), song) {
        return Some(reason);
    }
    (config.offline_mode
        && id.provider != ProviderKind::LocalFolder
        && offline != OfflineTrackStatus::Ready)
        .then_some(SourceIssue::NotDownloaded)
}

impl NavidromeApp {
    pub(in crate::app) fn report_source_issue(&mut self, song: &Song, issue: SourceIssue) {
        self.notify_warning(t!(
            "Cannot play “%{title}”: %{reason}",
            title = &song.title,
            reason = issue.message()
        ));
    }

    pub(in crate::app) fn track_issue(
        &self,
        song: &Song,
        offline: OfflineTrackStatus,
    ) -> Option<SourceIssue> {
        source_issue(&self.config, &self.bilibili_accounts, song, offline)
    }
}

#[cfg(test)]
mod tests;
