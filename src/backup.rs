//! One-click backup and migration bundle for personal preferences, music sources & proxies,
//! equalizer presets, lyrics selections/timing offsets (and optional cached bodies),
//! local/WebDAV favorites, cross-source local playlists, playback sessions, and listening history.
//!
//! Credentials (server passwords, WebDAV passwords, Bilibili session keys, and proxy
//! userinfo) are always stripped on export and preserved locally on restore.

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::listening_stats::log_store::ListeningLogEntry;
use crate::local_playlists::LocalPlaylist;
use crate::lyrics::cache::LyricsPreferencesBackup;
use crate::models::network::NetworkSettings;
use crate::models::{Config, EqSettings, PlaybackSession, ServerProfile};
use crate::source::{ProviderKind, SourceId, SourceProfile};

pub const BACKUP_SCHEMA_VERSION: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreMode {
    Merge,
    Overwrite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackupSelection {
    pub config: bool,
    pub sources: bool,
    pub equalizer: bool,
    pub lyrics_preferences: bool,
    pub lyrics_cached_bodies: bool,
    pub local_favorites: bool,
    pub local_playlists: bool,
    pub playback_sessions: bool,
    pub listening_log: bool,
}

impl Default for BackupSelection {
    fn default() -> Self {
        Self {
            config: true,
            sources: true,
            equalizer: true,
            lyrics_preferences: true,
            lyrics_cached_bodies: false,
            local_favorites: true,
            local_playlists: true,
            playback_sessions: true,
            listening_log: true,
        }
    }
}

impl BackupSelection {
    pub fn any(self) -> bool {
        self.config
            || self.sources
            || self.equalizer
            || self.lyrics_preferences
            || self.local_favorites
            || self.local_playlists
            || self.playback_sessions
            || self.listening_log
    }
}

/// Sanitized server list, source profiles, and proxy definitions.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourcesBackup {
    #[serde(default)]
    pub servers: Vec<ServerProfile>,
    #[serde(default)]
    pub sources: Vec<SourceProfile>,
    #[serde(default)]
    pub network: NetworkSettings,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_server: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_source: Option<SourceId>,
}

/// Starred items persisted locally for a `LocalFolder` or `WebDav` source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceFavoritesBackup {
    pub source: SourceId,
    #[serde(default)]
    pub songs: BTreeSet<String>,
    #[serde(default)]
    pub albums: BTreeSet<String>,
    #[serde(default)]
    pub artists: BTreeSet<String>,
}

impl SourceFavoritesBackup {
    pub fn total(&self) -> usize {
        self.songs.len() + self.albums.len() + self.artists.len()
    }
}

/// Saved queue & playback position for one music source.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceSessionBackup {
    pub source: SourceId,
    pub session: PlaybackSession,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupBundle {
    pub schema_version: u32,
    pub exported_at: u64,
    #[serde(default)]
    pub app_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<Config>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sources: Option<SourcesBackup>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equalizer: Option<EqSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lyrics_preferences: Option<LyricsPreferencesBackup>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_favorites: Option<Vec<SourceFavoritesBackup>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_playlists: Option<Vec<LocalPlaylist>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playback_sessions: Option<Vec<SourceSessionBackup>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listening_log: Option<Vec<ListeningLogEntry>>,
}

impl BackupBundle {
    /// Returns the effective `SourcesBackup`: uses the dedicated v2 `sources` block
    /// when present, or falls back to extracting sources from a v1 `config` block.
    pub fn effective_sources(&self) -> Option<SourcesBackup> {
        if let Some(ref sources) = self.sources {
            return Some(sources.clone());
        }
        self.config.as_ref().map(extract_sources_backup)
    }

    pub fn selection_from_contents(&self) -> BackupSelection {
        BackupSelection {
            config: self.config.is_some(),
            sources: self.effective_sources().is_some(),
            equalizer: self.equalizer.is_some(),
            lyrics_preferences: self.lyrics_preferences.is_some(),
            lyrics_cached_bodies: self
                .lyrics_preferences
                .as_ref()
                .is_some_and(|l| !l.bodies.is_empty()),
            local_favorites: self.local_favorites.as_ref().is_some_and(|f| !f.is_empty()),
            local_playlists: self.local_playlists.as_ref().is_some_and(|p| !p.is_empty()),
            playback_sessions: self
                .playback_sessions
                .as_ref()
                .is_some_and(|s| !s.is_empty()),
            listening_log: self.listening_log.as_ref().is_some_and(|l| !l.is_empty()),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RestoreSummary {
    pub config_restored: bool,
    pub sources_restored: usize,
    pub equalizer_restored: bool,
    pub lyrics_restored: usize,
    pub local_favorites_restored: usize,
    pub playlists_restored: usize,
    pub sessions_restored: usize,
    pub listening_entries_restored: usize,
    pub safety_snapshot: Option<PathBuf>,
}

/// Strip all plaintext passwords, OS keyring flags, Bilibili credential references,
/// and proxy userinfo so backups can be safely stored in cloud storage or shared across machines.
pub fn sanitize_config_for_backup(config: &Config) -> Config {
    let mut sanitized = config.clone();
    sanitized.password.clear();
    // Search terms are local activity, not portable preferences.
    sanitized.recent_searches.clear();
    sanitized.recent_searches_by_source.clear();
    for server in &mut sanitized.servers {
        server.password.clear();
        server.password_in_keyring = false;
    }
    for source in &mut sanitized.sources {
        match source {
            SourceProfile::WebDav {
                password,
                password_in_keyring,
                ..
            } => {
                password.clear();
                *password_in_keyring = false;
            }
            SourceProfile::Bilibili {
                account_id,
                credential_key,
                ..
            } => {
                *account_id = None;
                *credential_key = None;
            }
            SourceProfile::OpenSubsonic { .. } | SourceProfile::LocalFolder { .. } => {}
        }
    }
    for proxy in &mut sanitized.network.proxies {
        proxy.url = strip_url_userinfo(&proxy.url);
    }
    sanitized
}

pub fn extract_sources_backup(config: &Config) -> SourcesBackup {
    let sanitized = sanitize_config_for_backup(config);
    SourcesBackup {
        servers: sanitized.servers,
        sources: sanitized.sources,
        network: sanitized.network,
        active_server: sanitized.active_server,
        active_source: sanitized.active_source,
    }
}

/// Apply only preferences & shortcuts from `incoming`, keeping the current machine's
/// servers, sources, proxies, and credentials intact.
pub fn apply_preferences_backup(current: &Config, incoming: &Config) -> Config {
    let incoming = sanitize_config_for_backup(incoming);
    let mut next = current.clone();
    next.theme = incoming.theme;
    next.song_list_density = incoming.song_list_density;
    next.language = incoming.language;
    next.transcoding_quality = incoming.transcoding_quality;
    next.audio_cache_limit_mb = incoming.audio_cache_limit_mb;
    next.playback_modes = incoming.playback_modes;
    next.auto_continue = incoming.auto_continue;
    next.volume_normalization = incoming.volume_normalization;
    next.pause_on_output_disconnect = incoming.pause_on_output_disconnect;
    next.sidebar_collapsed = incoming.sidebar_collapsed;
    next.show_lyrics_translation = incoming.show_lyrics_translation;
    next.show_track_notifications = incoming.show_track_notifications;
    next.close_minimizes = incoming.close_minimizes;
    next.show_remaining_time = incoming.show_remaining_time;
    next.mini_show_lyrics = incoming.mini_show_lyrics;
    next.shortcuts = incoming.shortcuts;
    next.global_shortcuts = incoming.global_shortcuts;
    next.lyrics = incoming.lyrics;
    next.albums_sort = incoming.albums_sort;
    next.artists_sort = incoming.artists_sort;
    next.log_to_file = incoming.log_to_file;
    next
}

/// Apply sanitized servers, source profiles, and proxy definitions while preserving
/// existing local credentials for matching servers/sources.
pub fn apply_sources_backup(
    current: &Config,
    incoming: &SourcesBackup,
    mode: RestoreMode,
) -> (Config, usize) {
    let mut sanitized_holder = Config {
        servers: incoming.servers.clone(),
        sources: incoming.sources.clone(),
        network: incoming.network.clone(),
        active_server: incoming.active_server.clone(),
        active_source: incoming.active_source.clone(),
        ..Default::default()
    };
    sanitized_holder = sanitize_config_for_backup(&sanitized_holder);

    let mut next = current.clone();
    let mut touched = 0usize;

    match mode {
        RestoreMode::Overwrite => {
            touched = sanitized_holder
                .sources
                .len()
                .max(sanitized_holder.servers.len());
            next.servers = sanitized_holder.servers;
            next.sources = sanitized_holder.sources;
            next.network = sanitized_holder.network;
            next.active_server = sanitized_holder.active_server;
            next.active_source = sanitized_holder.active_source;
            reattach_credentials(&mut next, current);
        }
        RestoreMode::Merge => {
            for server in sanitized_holder.servers {
                if let Some(existing) = next.servers.iter_mut().find(|s| s.id == server.id) {
                    if existing.name.trim().is_empty() && !server.name.trim().is_empty() {
                        existing.name = server.name;
                        touched += 1;
                    }
                } else {
                    next.servers.push(server);
                    touched += 1;
                }
            }
            for source in sanitized_holder.sources {
                let id = source.id();
                if !next.sources.iter().any(|existing| existing.id() == id) {
                    if !matches!(source, SourceProfile::OpenSubsonic { .. }) {
                        touched += 1;
                    }
                    next.sources.push(source);
                }
            }
            for proxy in sanitized_holder.network.proxies {
                if !next
                    .network
                    .proxies
                    .iter()
                    .any(|existing| existing.id == proxy.id)
                {
                    next.network.proxies.push(proxy);
                }
            }
            for route in sanitized_holder.network.source_proxies {
                if !next
                    .network
                    .source_proxies
                    .iter()
                    .any(|existing| existing.source == route.source)
                {
                    next.network.source_proxies.push(route);
                }
            }
        }
    }

    next.sync_active_profile();
    (next, touched)
}

/// Apply an imported config onto the current config (both preferences and sources) while
/// preserving existing local credentials for matching servers/sources.
#[cfg_attr(not(test), allow(dead_code))]
pub fn apply_config_backup(current: &Config, incoming: &Config, mode: RestoreMode) -> Config {
    let prefs = apply_preferences_backup(current, incoming);
    let sources_backup = extract_sources_backup(incoming);
    apply_sources_backup(&prefs, &sources_backup, mode).0
}

pub fn apply_equalizer_backup(
    current: &EqSettings,
    incoming: &EqSettings,
    mode: RestoreMode,
) -> EqSettings {
    match mode {
        RestoreMode::Overwrite => incoming.clone(),
        RestoreMode::Merge => {
            let mut merged = incoming.clone();
            for preset in &current.custom_presets {
                if !merged
                    .custom_presets
                    .iter()
                    .any(|p| p.name.eq_ignore_ascii_case(&preset.name))
                {
                    merged.custom_presets.push(preset.clone());
                }
            }
            merged
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct DiskFavorites {
    songs: BTreeSet<String>,
    albums: BTreeSet<String>,
    artists: BTreeSet<String>,
}

/// Collect local `favorites.json` snapshots for all `LocalFolder` and `WebDav` sources.
pub fn export_local_favorites(config: &Config) -> Vec<SourceFavoritesBackup> {
    let mut out = Vec::new();
    for profile in &config.sources {
        let id = profile.id();
        if !matches!(
            id.provider,
            ProviderKind::LocalFolder | ProviderKind::WebDav
        ) {
            continue;
        }
        let path = crate::config::source_data_dir(&id).join("favorites.json");
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(disk) = serde_json::from_str::<DiskFavorites>(&text) else {
            continue;
        };
        let entry = SourceFavoritesBackup {
            source: id,
            songs: disk.songs,
            albums: disk.albums,
            artists: disk.artists,
        };
        if entry.total() > 0 {
            out.push(entry);
        }
    }
    out
}

pub fn count_local_favorites(config: &Config) -> usize {
    export_local_favorites(config)
        .iter()
        .map(SourceFavoritesBackup::total)
        .sum()
}

/// Restore local/WebDAV `favorites.json` files on disk.
pub fn import_local_favorites(
    entries: &[SourceFavoritesBackup],
    mode: RestoreMode,
) -> Result<usize> {
    let mut restored_items = 0usize;
    for entry in entries {
        let dir = crate::config::source_data_dir(&entry.source);
        let path = dir.join("favorites.json");
        let mut disk = match mode {
            RestoreMode::Overwrite => DiskFavorites::default(),
            RestoreMode::Merge => fs::read_to_string(&path)
                .ok()
                .and_then(|t| serde_json::from_str::<DiskFavorites>(&t).ok())
                .unwrap_or_default(),
        };
        let before = disk.songs.len() + disk.albums.len() + disk.artists.len();
        disk.songs.extend(entry.songs.iter().cloned());
        disk.albums.extend(entry.albums.iter().cloned());
        disk.artists.extend(entry.artists.iter().cloned());
        let after = disk.songs.len() + disk.albums.len() + disk.artists.len();
        let added = if mode == RestoreMode::Overwrite {
            after
        } else {
            after.saturating_sub(before)
        };
        crate::config::write_json_atomic(&path, &disk, "restored local favorites")?;
        restored_items += added;
    }
    Ok(restored_items)
}

/// Collect saved playback queue/position sessions for configured sources.
pub fn export_playback_sessions(config: &Config) -> Vec<SourceSessionBackup> {
    let mut out = Vec::new();
    for profile in &config.sources {
        let id = profile.id();
        let server_url = match profile {
            SourceProfile::OpenSubsonic { server_id } => config
                .servers
                .iter()
                .find(|s| &s.id == server_id)
                .map(|s| s.url.as_str()),
            _ => None,
        };
        if let Some(session) = crate::config::load_source_session(&id, server_url) {
            if !session.queue.is_empty() {
                out.push(SourceSessionBackup {
                    source: id,
                    session,
                });
            }
        }
    }
    out
}

pub fn count_playback_sessions(config: &Config) -> usize {
    export_playback_sessions(config).len()
}

pub fn import_playback_sessions(
    entries: &[SourceSessionBackup],
    mode: RestoreMode,
) -> Result<usize> {
    let mut restored = 0usize;
    for entry in entries {
        if mode == RestoreMode::Merge
            && crate::config::load_source_session(&entry.source, None)
                .is_some_and(|existing| !existing.queue.is_empty())
        {
            continue;
        }
        crate::config::save_source_session(&entry.source, &entry.session)?;
        restored += 1;
    }
    Ok(restored)
}

pub fn build_bundle(
    selection: BackupSelection,
    config: &Config,
    lyrics_cache: &crate::lyrics::cache::LyricsCache,
    local_playlists: &crate::local_playlists::LocalPlaylistStore,
    listening_log: &crate::listening_stats::ListeningLog,
) -> BackupBundle {
    let exported_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let local_favorites = selection
        .local_favorites
        .then(|| export_local_favorites(config))
        .filter(|list| !list.is_empty());
    let playback_sessions = selection
        .playback_sessions
        .then(|| export_playback_sessions(config))
        .filter(|list| !list.is_empty());

    BackupBundle {
        schema_version: BACKUP_SCHEMA_VERSION,
        exported_at,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        config: selection.config.then(|| sanitize_config_for_backup(config)),
        sources: selection.sources.then(|| extract_sources_backup(config)),
        equalizer: selection.equalizer.then(|| config.equalizer.clone()),
        lyrics_preferences: selection
            .lyrics_preferences
            .then(|| lyrics_cache.export_backup(selection.lyrics_cached_bodies)),
        local_favorites,
        local_playlists: selection
            .local_playlists
            .then(|| local_playlists.list().to_vec()),
        playback_sessions,
        listening_log: selection.listening_log.then(|| listening_log.export_all()),
    }
}

pub fn write_bundle(path: &Path, bundle: &BackupBundle) -> Result<()> {
    crate::config::write_json_atomic(path, bundle, "backup bundle")
}

pub fn read_bundle(path: &Path) -> Result<BackupBundle> {
    let raw = fs::read_to_string(path)
        .with_context(|| format!("failed to read backup file {}", path.display()))?;
    let bundle: BackupBundle = serde_json::from_str(&raw)
        .with_context(|| format!("invalid backup file {}", path.display()))?;
    if bundle.schema_version == 0 || bundle.schema_version > BACKUP_SCHEMA_VERSION {
        bail!(
            "unsupported backup schema version {} (expected 1..={})",
            bundle.schema_version,
            BACKUP_SCHEMA_VERSION
        );
    }
    Ok(bundle)
}

pub fn write_safety_snapshot(
    backups_dir: &Path,
    config: &Config,
    lyrics_cache: &crate::lyrics::cache::LyricsCache,
    local_playlists: &crate::local_playlists::LocalPlaylistStore,
    listening_log: &crate::listening_stats::ListeningLog,
) -> Result<PathBuf> {
    fs::create_dir_all(backups_dir)
        .with_context(|| format!("failed to create {}", backups_dir.display()))?;
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let path = backups_dir.join(format!("pre-restore-{ts}.navibackup.json"));
    let bundle = build_bundle(
        BackupSelection::default(),
        config,
        lyrics_cache,
        local_playlists,
        listening_log,
    );
    write_bundle(&path, &bundle)?;
    Ok(path)
}

pub fn default_backups_dir() -> PathBuf {
    crate::config::config_dir().join("backups")
}

fn reattach_credentials(target: &mut Config, existing: &Config) {
    if !existing.password.is_empty()
        && existing.server_url == target.server_url
        && existing.username == target.username
    {
        target.password = existing.password.clone();
    }
    for server in &mut target.servers {
        if let Some(old) = existing.servers.iter().find(|s| s.id == server.id) {
            preserve_server_secret(server, old);
        }
    }
    for source in &mut target.sources {
        let id = source.id();
        let Some(old) = existing.sources.iter().find(|s| s.id() == id) else {
            continue;
        };
        match (source, old) {
            (
                SourceProfile::WebDav {
                    password,
                    password_in_keyring,
                    ..
                },
                SourceProfile::WebDav {
                    password: old_pw,
                    password_in_keyring: old_kr,
                    ..
                },
            ) => {
                *password = old_pw.clone();
                *password_in_keyring = *old_kr;
            }
            (
                SourceProfile::Bilibili {
                    account_id,
                    credential_key,
                    ..
                },
                SourceProfile::Bilibili {
                    account_id: old_acc,
                    credential_key: old_key,
                    ..
                },
            ) => {
                *account_id = *old_acc;
                *credential_key = old_key.clone();
            }
            _ => {}
        }
    }
}

fn preserve_server_secret(target: &mut ServerProfile, existing: &ServerProfile) {
    target.password = existing.password.clone();
    target.password_in_keyring = existing.password_in_keyring;
}

fn strip_url_userinfo(raw: &str) -> String {
    let Ok(mut url) = url::Url::parse(raw) else {
        return raw.to_string();
    };
    if !url.username().is_empty() || url.password().is_some() {
        let _ = url.set_username("");
        let _ = url.set_password(None);
    }
    url.to_string()
}
