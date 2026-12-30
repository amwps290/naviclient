//! Idempotent source-profile migration while legacy server storage is retained.

use std::collections::HashSet;

use super::{Config, ProviderKind, SourceId, SourceProfile};
use rust_i18n::t;
use serde::Deserialize;

/// A damaged new source entry must not discard legacy server credentials or
/// unrelated global settings when loading an otherwise valid configuration.
pub(super) fn deserialize_profiles<'de, D>(deserializer: D) -> Result<Vec<SourceProfile>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    let Some(items) = value.as_array() else {
        return Ok(Vec::new());
    };
    Ok(items
        .iter()
        .filter_map(|item| match serde_json::from_value(item.clone()) {
            Ok(profile) => Some(profile),
            Err(_) => {
                log::warn!("ignoring an unsupported or invalid source profile");
                None
            }
        })
        .collect())
}

pub(super) fn deserialize_active<'de, D>(deserializer: D) -> Result<Option<SourceId>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or(None))
}

impl Config {
    /// Resolve the requested profile, never the active profile by accident.
    pub(crate) fn source_label(&self, source: &SourceId) -> String {
        let id = &source.profile_id;
        match source.provider {
            ProviderKind::OpenSubsonic => self
                .servers
                .iter()
                .find(|server| server.id == *id)
                .map(|server| server.label())
                .unwrap_or_else(|| "OpenSubsonic".into()),
            ProviderKind::Bilibili => self
                .sources
                .iter()
                .find_map(|profile| match profile {
                    SourceProfile::Bilibili { id: key, name, .. } if key == id => {
                        let name = name.trim();
                        (!name.is_empty() && !name.eq_ignore_ascii_case("Bilibili"))
                            .then(|| format!("Bilibili · {name}"))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| "Bilibili".into()),
            ProviderKind::LocalFolder => self
                .sources
                .iter()
                .find_map(|profile| match profile {
                    SourceProfile::LocalFolder { id: key, name, .. }
                        if key == id && !name.trim().is_empty() =>
                    {
                        Some(name.trim().to_owned())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| t!("Local music").into_owned()),
            ProviderKind::WebDav => self
                .sources
                .iter()
                .find_map(|profile| match profile {
                    SourceProfile::WebDav {
                        id: key,
                        name,
                        base_url,
                        ..
                    } if key == id => {
                        if name.trim().is_empty() {
                            super::display_host(base_url)
                        } else {
                            Some(name.trim().to_owned())
                        }
                    }
                    _ => None,
                })
                .unwrap_or_else(|| "WebDAV".into()),
        }
    }

    /// Compare the complete identity, even if the two profiles have the same name.
    pub(crate) fn other_source_label(&self, owner: &SourceId) -> Option<String> {
        (self.active_source.as_ref()? != owner).then(|| self.source_label(owner))
    }

    pub(crate) fn sync_sources(&mut self) {
        let mut identities = HashSet::new();
        self.sources.retain(|source| {
            let id = source.id();
            let valid = match source {
                SourceProfile::OpenSubsonic { server_id } => {
                    self.servers.iter().any(|server| &server.id == server_id)
                }
                SourceProfile::Bilibili { id, .. }
                | SourceProfile::LocalFolder { id, .. }
                | SourceProfile::WebDav { id, .. } => !id.trim().is_empty(),
            };
            valid && identities.insert(id)
        });
        for server in &self.servers {
            let id = SourceId::new(ProviderKind::OpenSubsonic, &server.id);
            if identities.insert(id) {
                self.sources.push(SourceProfile::OpenSubsonic {
                    server_id: server.id.clone(),
                });
            }
        }
        if self.playback_source.as_ref().is_some_and(|source| {
            !identities.contains(source)
                && source != &crate::local_playlists::external_files_source_id()
        }) {
            self.playback_source = None;
        }
        if self.playback_source.is_none() {
            self.resume_mixed_queue = false;
        }
        if !self
            .active_source
            .as_ref()
            .is_some_and(|source| identities.contains(source))
        {
            self.active_source = self
                .active_server
                .as_ref()
                .map(|id| SourceId::new(ProviderKind::OpenSubsonic, id))
                .filter(|id| identities.contains(id))
                .or_else(|| self.sources.first().map(SourceProfile::id));
        }
        if let Some(source) = self
            .active_source
            .as_ref()
            .filter(|source| source.provider == ProviderKind::OpenSubsonic)
        {
            self.active_server = Some(source.profile_id.clone());
        }
    }

    /// Select a browsing source. Bilibili never populates server credentials.
    pub fn switch_source(&mut self, id: &SourceId) -> bool {
        if !self.sources.iter().any(|source| &source.id() == id) {
            return false;
        }
        if id.provider == ProviderKind::OpenSubsonic {
            return self.activate_server(&id.profile_id);
        }
        self.active_source = Some(id.clone());
        true
    }
}

#[cfg(test)]
mod tests;
