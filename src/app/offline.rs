//! Application orchestration for offline pinning, offline browsing/playback mode, and outbox sync.

use crate::app::playback::display::format_file_size;
use crate::app::prelude::*;
use crate::offline::{download_track, OfflineDownloadOutcome, OfflineStats, OfflineTrackStatus};
use crate::source::{HttpResource, MediaKey, PlaybackResource, ProviderKind, SourceId};

mod sync;

impl NavidromeApp {
    /// Whether offline mode is active for the currently browsed network source.
    /// LocalFolder sources are inherently offline and never restricted by this flag.
    pub(in crate::app) fn offline_mode_active(&self) -> bool {
        self.config.offline_mode
            && self
                .api
                .as_ref()
                .is_some_and(|api| api.id().provider != ProviderKind::LocalFolder)
    }

    pub(in crate::app) fn offline_mode_for_source(&self, source: &SourceId) -> bool {
        self.config.offline_mode && source.provider != ProviderKind::LocalFolder
    }

    pub(in crate::app) fn set_offline_mode(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.config.offline_mode == enabled {
            return;
        }
        let previous = self.offline_mode_active();
        self.config.offline_mode = enabled;
        if let Err(error) = config::save(&self.config) {
            self.notify_error(t!(
                "Config save failed: %{error}",
                error = format!("{error:#}")
            ));
        }
        if enabled {
            self.notify_success(t!("Offline mode enabled — showing downloaded tracks only."));
        } else {
            self.notify_success(t!("Back online — refreshing library."));
        }
        let changed = previous != self.offline_mode_active();
        if changed {
            // A submitted online search must not replace offline results (or
            // be automatically sent to a server when leaving offline mode).
            // Keep the editable draft and invalidate the request and snapshot.
            self.state.library_playback.cancel();
            if self.browsing_bilibili() {
                self.state.bilibili_discovery = Default::default();
            }
            self.state.clear_library_search();
            self.state.folders.invalidate_listing();
            self.state.clear_song_selection_for_scope(SongScope::Folder);
        }
        self.refresh_library();
        if changed && !enabled {
            self.reload_detail_for_mode();
        }
        cx.notify();
    }

    fn reload_detail_for_mode(&mut self) {
        let view = if self.state.view == View::NowPlaying {
            self.state.view_before_now_playing
        } else {
            self.state.view
        };
        match view {
            View::Folders => self.load_current_folder(),
            View::GenreDetail => {
                if let Some(detail) = self.state.genres.detail() {
                    self.state.genres.select(detail.name().to_owned());
                    self.load_more_genre_albums();
                }
            }
            View::AlbumDetail => self.load_album_details(),
            View::ArtistDetail => {
                self.load_artist_albums();
                self.load_artist_top_songs();
            }
            View::PlaylistDetail if !self.state.playlists.editing() => {
                if let Some(playlist) = self.state.playlists.playlist().cloned() {
                    self.state.playlists.select(playlist);
                    self.state
                        .clear_song_selection_for_scope(SongScope::PlaylistDetail);
                    self.load_playlist_detail();
                }
            }
            _ => {}
        }
    }

    pub(in crate::app) fn song_media_key(&self, song: &Song) -> Option<MediaKey> {
        song.media_key().or_else(|| {
            self.source_for_song(song)
                .map(|api| MediaKey::new(api.id().clone(), &song.id))
        })
    }

    pub(in crate::app) fn song_offline_status(&self, song: &Song) -> OfflineTrackStatus {
        let Some(media) = self.song_media_key(song) else {
            return OfflineTrackStatus::NotPinned;
        };
        if media.source.provider == ProviderKind::LocalFolder {
            return OfflineTrackStatus::NotPinned;
        }
        self.offline_store.status(&media)
    }

    pub(in crate::app) fn song_is_pinned_offline(&self, song: &Song) -> bool {
        self.song_offline_status(song) == OfflineTrackStatus::Ready
    }

    /// Resolve a song to its protected offline local file if pinned on disk.
    pub(in crate::app) fn offline_playback_resource(
        &self,
        song: &Song,
        source: &MusicSource,
    ) -> Option<PlaybackResource> {
        let media = MediaKey::new(source.id().clone(), &song.id);
        let path = self.offline_store.audio_path(&media)?;
        let mime_hint = crate::source::local::mime_for_path(&path)
            .map(str::to_string)
            .or_else(|| song.content_type.clone());
        let http = HttpResource::local_file(path).with_mime_hint(mime_hint);
        let duration = song
            .duration
            .and_then(|secs| u64::try_from(secs).ok())
            .filter(|secs| *secs > 0)
            .map(Duration::from_secs);
        Some(PlaybackResource {
            media,
            representation: "offline".to_string(),
            http,
            backups: Vec::new(),
            quality: crate::source::AudioQuality {
                codec: song.suffix.as_deref().map(|s| s.to_ascii_uppercase()),
                bandwidth: song
                    .bit_rate
                    .and_then(|b| u64::try_from(b).ok())
                    .map(|b| b.saturating_mul(1_000)),
                sample_rate: None,
                channels: None,
            },
            duration,
        })
    }

    pub(in crate::app) fn offline_stats(&self) -> OfflineStats {
        self.offline_store.stats(None)
    }

    pub(in crate::app) fn offline_downloading_count(&self) -> usize {
        self.offline_store.downloading_count()
    }

    pub(in crate::app) fn sync_offline_store_dir(&mut self) {
        let dir = config::offline_audio_dir(&self.config);
        self.offline_store.set_dir(dir.clone());
        self.offline_outbox.set_dir(&dir);
    }

    pub(in crate::app) fn pin_song_offline(&mut self, song: Song) {
        self.pin_songs_offline(vec![song], None);
    }

    pub(in crate::app) fn pin_songs_offline(
        &mut self,
        songs: Vec<Song>,
        playlist_snapshot: Option<Playlist>,
    ) {
        if self.config.offline_mode {
            self.notify_warning(t!("Disable offline mode to download new tracks."));
            return;
        }
        let Some(api) = self.api.clone() else {
            return;
        };
        if api.id().provider == ProviderKind::LocalFolder {
            return;
        }
        if let Some(playlist) = playlist_snapshot {
            let _ = self
                .offline_store
                .record_playlist_snapshot(api.id().clone(), playlist, &songs);
        }
        let mut queued = 0usize;
        for song in songs {
            let media = MediaKey::new(api.id().clone(), &song.id);
            if !self.offline_store.mark_downloading(media) {
                continue;
            }
            queued += 1;
            let api = api.clone();
            let quality = self.config.transcoding_quality;
            let config = self.config.clone();
            let offline_dir = self.offline_store.dir().to_path_buf();
            let audio_cache_dir = config::audio_cache_dir(&self.config);
            let slots = self.offline_slots.clone();
            let tx = self.tx.clone();
            self.spawn_future(async move {
                let _permit = slots.acquire_owned().await;
                let outcome =
                    download_track(api, song, quality, config, offline_dir, audio_cache_dir).await;
                let _ = tx.send(Msg::OfflineDownloaded {
                    outcome: Box::new(outcome),
                });
            });
        }
        if queued > 0 {
            self.notify_success(t!(
                "Queued %{count} track(s) for offline download",
                count = queued
            ));
        }
    }

    pub(in crate::app) fn unpin_song_offline(&mut self, song: &Song) {
        let Some(media) = self.song_media_key(song) else {
            return;
        };
        match self.offline_store.remove_track(&media) {
            Ok(true) => {
                self.notify_success(t!("Removed offline copy of “%{title}”", title = song.title));
                if self.offline_mode_active() {
                    self.refresh_library();
                }
            }
            Ok(false) => {}
            Err(error) => {
                self.notify_error(t!(
                    "Could not remove offline file: %{error}",
                    error = format!("{error:#}")
                ));
            }
        }
    }

    pub(in crate::app) fn unpin_songs_offline(&mut self, songs: &[Song]) {
        let keys: Vec<MediaKey> = songs
            .iter()
            .filter_map(|song| self.song_media_key(song))
            .collect();
        match self.offline_store.remove_tracks(&keys) {
            Ok(count) if count > 0 => {
                self.notify_success(t!("Removed %{count} offline track(s)", count = count));
                if self.offline_mode_active() {
                    self.refresh_library();
                }
            }
            Ok(_) => {}
            Err(error) => {
                self.notify_error(t!(
                    "Could not remove offline file: %{error}",
                    error = format!("{error:#}")
                ));
            }
        }
    }

    pub(in crate::app) fn clear_all_offline_action(&mut self, cx: &mut Context<Self>) {
        match self.offline_store.clear_all() {
            Ok((count, bytes)) => {
                self.notify_success(t!(
                    "Removed %{count} offline tracks (%{size})",
                    count = count,
                    size = format_file_size(bytes)
                ));
                if self.offline_mode_active() {
                    self.refresh_library();
                }
            }
            Err(error) => {
                self.notify_error(t!(
                    "Could not remove offline file: %{error}",
                    error = format!("{error:#}")
                ));
            }
        }
        cx.notify();
    }

    pub(in crate::app) fn finish_offline_download(&mut self, outcome: OfflineDownloadOutcome) {
        match outcome.result {
            Ok(entry) => {
                let title = entry.song.title.clone();
                if let Err(error) = self
                    .offline_store
                    .finish_download(&outcome.media, Some(entry))
                {
                    self.notify_error(t!(
                        "Could not save offline track: %{error}",
                        error = format!("{error:#}")
                    ));
                } else if self.offline_store.downloading_count() == 0 {
                    self.notify_success(t!("Offline download complete: %{title}", title = title));
                }
            }
            Err(error) => {
                let _ = self.offline_store.finish_download(&outcome.media, None);
                self.notify_error(t!("Offline download failed: %{error}", error = error));
            }
        }
    }

    /// Populate all browsing views from the protected offline manifest without network I/O.
    pub(in crate::app) fn load_offline_library(&mut self) {
        let Some(source) = self.api.as_ref().map(|api| api.id().clone()) else {
            return;
        };
        self.load_favorites();
        // Removing downloads while browsing a result must not leave hidden
        // rows available to keyboard shortcuts. Only rerun a committed local
        // search, never a draft or a previous online request.
        if let Some(query) = self.state.search.result_query().map(str::to_owned) {
            let results = self.offline_store.search(&source, &query);
            let request = self.state.search.begin(&query, &mut self.library_requests);
            self.finish_search(request, Ok(results));
        }
        let stats = self.offline_store.stats(Some(&source));
        let mut info = ServerInfo {
            app_name: Some(t!("Offline mode").to_string()),
            server_version: Some(t!("%{count} tracks", count = stats.track_count).to_string()),
            protocol_version: "offline".into(),
            extensions_discovered: true,
            ..Default::default()
        };
        info.refresh_capabilities();
        let ping_req = self.state.connection.begin(&mut self.library_requests);
        let _ = self
            .state
            .connection
            .complete_ping(ping_req, Ok(info), &mut self.library_requests);
        self.state.status =
            t!("Offline mode · %{count} tracks", count = stats.track_count).to_string();

        self.load_artists();
        self.load_albums();
        self.load_genres();
        self.load_playlists();

        // Invalidate pending online shelves. Offline Home reads the one complete
        // album snapshot, not four copies labeled as online recommendations.
        self.state.home_albums = Default::default();
        self.reload_detail_for_mode();
    }
}
