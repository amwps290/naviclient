//! 后台异步运行时、音乐源构造、曲库查询、封面加载与真实 `AudioHandle` 音频播放桥接。

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cpui::Waker;
use rust_i18n::t;

use crate::audio::{AudioHandle, PlaybackStart, PlaybackState};
use crate::config;
use crate::lyrics::cache::LyricsCache;
use crate::lyrics::online::Provider as LyricsOnlineProvider;
use crate::lyrics::provider::{ProviderError, ProviderId};
use crate::lyrics::service::{LyricsService, LyricsStatus};
use crate::lyrics::transport::RequestGate;
use crate::lyrics::Document as LyricsDocument;
use crate::models::{
    Album, AlbumSort, Artist, CapabilitySupport, Config, EqSettings, FavoriteKey, Favorites,
    FolderListing, Genre, Playlist, SearchResults, ServerCapabilities, ServerInfo, Song,
    TranscodingQuality,
};
use crate::playlist::PlaylistDetails;
use crate::source::{
    MediaKey, MusicSource, PlaybackResource, ProviderKind, SourceId, SourceProfile,
};

use super::covers::{decode_cover_asset, CoverKey, DecodedCoverAsset};

pub(super) enum BackendEvent {
    Connected {
        source_id: SourceId,
        result: Result<ServerInfo, String>,
    },
    HomeLoaded {
        source_id: SourceId,
        recent_albums: Vec<Album>,
        frequent_albums: Vec<Album>,
        newest_albums: Vec<Album>,
        random_albums: Vec<Album>,
        favorites: Option<Favorites>,
        playlists: Option<Vec<Playlist>>,
    },
    FavoritesLoaded {
        source_id: SourceId,
        result: Result<Favorites, String>,
    },
    ArtistsLoaded {
        source_id: SourceId,
        result: Result<Vec<Artist>, String>,
    },
    ArtistDetailLoaded {
        source_id: SourceId,
        artist: Artist,
        albums: Result<Vec<Album>, String>,
        top_songs: Result<Vec<Song>, String>,
    },
    AlbumsLoaded {
        source_id: SourceId,
        sort: AlbumSort,
        append: bool,
        result: Result<Vec<Album>, String>,
    },
    AlbumSongsLoaded {
        source_id: SourceId,
        album: Album,
        result: Result<Vec<Song>, String>,
    },
    GenresLoaded {
        source_id: SourceId,
        result: Result<Vec<Genre>, String>,
    },
    GenreDetailLoaded {
        source_id: SourceId,
        genre: String,
        albums: Result<Vec<Album>, String>,
        songs: Result<Vec<Song>, String>,
    },
    FolderLoaded {
        source_id: SourceId,
        result: Result<FolderListing, String>,
    },
    PlaylistsLoaded {
        source_id: SourceId,
        result: Result<Vec<Playlist>, String>,
    },
    PlaylistDetailLoaded {
        source_id: SourceId,
        result: Result<PlaylistDetails, String>,
    },
    SearchLoaded {
        source_id: SourceId,
        query: String,
        result: Result<SearchResults, String>,
    },
    CoverLoaded {
        key: CoverKey,
        asset: Option<DecodedCoverAsset>,
    },
    LyricsProgress {
        media: MediaKey,
        status: LyricsStatus,
    },
    LyricsLoaded {
        media: MediaKey,
        document: Option<LyricsDocument>,
        status: LyricsStatus,
    },
    PlaybackResolved {
        generation: u64,
        song: Song,
        result: Result<PlaybackResource, String>,
    },
    FavoriteUpdated {
        key: FavoriteKey,
        starred: bool,
        result: Result<(), String>,
    },
}

pub(super) struct Backend {
    runtime: Option<tokio::runtime::Runtime>,
    audio: Option<AudioHandle>,
    audio_init_error: Option<String>,
    lyrics_cache: LyricsCache,
    lyrics_gates: HashMap<ProviderId, RequestGate>,
    tx: Sender<BackendEvent>,
    rx: Receiver<BackendEvent>,
    waker: Arc<Mutex<Option<Waker>>>,
}

impl Backend {
    /// 启动真实后台运行时与音频播放线程。
    pub(super) fn start(config: &Config) -> Self {
        let (tx, rx) = mpsc::channel();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(3)
            .enable_all()
            .thread_name("cpui-io")
            .build()
            .ok();

        let (audio, audio_init_error) = match config::prepare_audio_cache_dir(config) {
            Ok(cache_dir) => match AudioHandle::start(cache_dir, config.output_device.clone()) {
                Ok(handle) => {
                    handle.set_volume(config.volume.clamp(0.0, 1.0));
                    handle.set_cache_limit_mb(config.audio_cache_limit_mb);
                    handle.set_pause_on_output_disconnect(config.pause_on_output_disconnect);
                    handle.set_equalizer(config.equalizer.clone());
                    (Some(handle), None)
                }
                Err(err) => {
                    log::error!("failed to start audio worker: {err:#}");
                    (None, Some(format!("{err:#}")))
                }
            },
            Err(err) => {
                log::error!("failed to prepare audio cache dir: {err:#}");
                (None, Some(format!("{err:#}")))
            }
        };

        let lyrics_cache = LyricsCache::at(config::config_dir().join("lyrics-cache.json"));

        Self {
            runtime,
            audio,
            audio_init_error,
            lyrics_cache,
            lyrics_gates: HashMap::new(),
            tx,
            rx,
            waker: Arc::new(Mutex::new(None)),
        }
    }

    /// 供无头测试使用：不创建音频输出线程和网络线程池。
    #[cfg(test)]
    pub(super) fn disabled() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            runtime: None,
            audio: None,
            audio_init_error: None,
            lyrics_cache: LyricsCache::at(
                std::env::temp_dir().join("navidrome-cpui-test-lyrics.json"),
            ),
            lyrics_gates: HashMap::new(),
            tx,
            rx,
            waker: Arc::new(Mutex::new(None)),
        }
    }

    pub(super) fn set_waker(&self, waker: Waker) {
        if let Ok(mut slot) = self.waker.lock() {
            *slot = Some(waker);
        }
    }

    pub(super) fn drain_events(&self) -> Vec<BackendEvent> {
        let mut events = Vec::new();
        while let Ok(event) = self.rx.try_recv() {
            events.push(event);
        }
        events
    }

    pub(super) fn audio_init_error(&self) -> Option<&str> {
        self.audio_init_error.as_deref()
    }

    pub(super) fn playback_state(&self) -> PlaybackState {
        self.audio
            .as_ref()
            .map(AudioHandle::state)
            .unwrap_or_default()
    }

    pub(super) fn play_resource(
        &self,
        resource: &PlaybackResource,
        song: &Song,
        start: PlaybackStart,
    ) -> bool {
        let Some(audio) = &self.audio else {
            return false;
        };
        let duration_hint = resource
            .duration
            .or_else(|| song.duration.filter(|&d| d > 0).map(|d| Duration::from_secs(d as u64)));
        audio.play(
            resource.http.clone(),
            resource.cache_key(),
            duration_hint,
            1.0,
            start,
        )
    }

    pub(super) fn pause(&self) {
        if let Some(audio) = &self.audio {
            audio.pause();
        }
    }

    pub(super) fn resume(&self) {
        if let Some(audio) = &self.audio {
            audio.resume();
        }
    }

    pub(super) fn seek(&self, position: Duration) {
        if let Some(audio) = &self.audio {
            audio.seek(position);
        }
    }

    pub(super) fn set_volume(&self, volume: f32) {
        if let Some(audio) = &self.audio {
            audio.set_volume(volume.clamp(0.0, 1.0));
        }
    }

    pub(super) fn set_equalizer(&self, settings: EqSettings) {
        if let Some(audio) = &self.audio {
            audio.set_equalizer(settings);
        }
    }

    pub(super) fn set_output_device(&self, name: Option<String>) {
        if let Some(audio) = &self.audio {
            audio.set_output_device(name);
        }
    }

    pub(super) fn set_cache_limit_mb(&self, limit_mb: u64) {
        if let Some(audio) = &self.audio {
            audio.set_cache_limit_mb(limit_mb);
        }
    }

    pub(super) fn set_pause_on_output_disconnect(&self, enabled: bool) {
        if let Some(audio) = &self.audio {
            audio.set_pause_on_output_disconnect(enabled);
        }
    }

    fn emit(tx: &Sender<BackendEvent>, waker: &Arc<Mutex<Option<Waker>>>, event: BackendEvent) {
        let _ = tx.send(event);
        if let Ok(guard) = waker.lock() {
            if let Some(waker) = guard.as_ref() {
                waker.wake();
            }
        }
    }

    /// 连接音乐源并加载首页 4 个专辑货架、收藏与歌单概览。
    pub(super) fn connect_and_load_home(&self, source: MusicSource) {
        let Some(rt) = &self.runtime else {
            return;
        };
        let tx = self.tx.clone();
        let waker = Arc::clone(&self.waker);
        let source_id = source.id().clone();

        rt.spawn(async move {
            let ping = source.ping().await.map_err(|err| format!("{err:#}"));
            let ok = ping.is_ok();
            Self::emit(
                &tx,
                &waker,
                BackendEvent::Connected {
                    source_id: source_id.clone(),
                    result: ping,
                },
            );
            if !ok {
                return;
            }

            let (recent, frequent, newest, random, favorites, playlists) = tokio::join!(
                source.albums_recent(12),
                source.albums_frequent(12),
                source.albums_newest(12),
                source.albums_random(12),
                source.favorites(),
                source.playlists(),
            );

            Self::emit(
                &tx,
                &waker,
                BackendEvent::HomeLoaded {
                    source_id,
                    recent_albums: recent.unwrap_or_default(),
                    frequent_albums: frequent.unwrap_or_default(),
                    newest_albums: newest.unwrap_or_default(),
                    random_albums: random.unwrap_or_default(),
                    favorites: favorites.ok(),
                    playlists: playlists.ok(),
                },
            );
        });
    }

    pub(super) fn load_favorites(&self, source: MusicSource) {
        let Some(rt) = &self.runtime else {
            return;
        };
        let tx = self.tx.clone();
        let waker = Arc::clone(&self.waker);
        let source_id = source.id().clone();
        rt.spawn(async move {
            let result = source.favorites().await.map_err(|e| format!("{e:#}"));
            Self::emit(
                &tx,
                &waker,
                BackendEvent::FavoritesLoaded { source_id, result },
            );
        });
    }

    pub(super) fn load_artists(&self, source: MusicSource) {
        let Some(rt) = &self.runtime else {
            return;
        };
        let tx = self.tx.clone();
        let waker = Arc::clone(&self.waker);
        let source_id = source.id().clone();
        rt.spawn(async move {
            let result = source.artists().await.map_err(|e| format!("{e:#}"));
            Self::emit(
                &tx,
                &waker,
                BackendEvent::ArtistsLoaded { source_id, result },
            );
        });
    }

    pub(super) fn load_artist_detail(&self, source: MusicSource, artist: Artist) {
        let Some(rt) = &self.runtime else {
            return;
        };
        let tx = self.tx.clone();
        let waker = Arc::clone(&self.waker);
        let source_id = source.id().clone();
        rt.spawn(async move {
            let (albums, top_songs) = tokio::join!(
                source.artist_albums(&artist.id),
                source.artist_top_songs(&artist, 20, CapabilitySupport::Unknown),
            );
            Self::emit(
                &tx,
                &waker,
                BackendEvent::ArtistDetailLoaded {
                    source_id,
                    artist,
                    albums: albums.map_err(|e| format!("{e:#}")),
                    top_songs: top_songs.map_err(|e| format!("{e:#}")),
                },
            );
        });
    }

    pub(super) fn load_albums(
        &self,
        source: MusicSource,
        sort: AlbumSort,
        size: u32,
        offset: u32,
        append: bool,
    ) {
        let Some(rt) = &self.runtime else {
            return;
        };
        let tx = self.tx.clone();
        let waker = Arc::clone(&self.waker);
        let source_id = source.id().clone();
        rt.spawn(async move {
            let result = source
                .albums(size, offset, sort)
                .await
                .map_err(|e| format!("{e:#}"));
            Self::emit(
                &tx,
                &waker,
                BackendEvent::AlbumsLoaded {
                    source_id,
                    sort,
                    append,
                    result,
                },
            );
        });
    }

    pub(super) fn load_album_songs(&self, source: MusicSource, album: Album) {
        let Some(rt) = &self.runtime else {
            return;
        };
        let tx = self.tx.clone();
        let waker = Arc::clone(&self.waker);
        let source_id = source.id().clone();
        rt.spawn(async move {
            let result = source
                .album_songs(&album.id)
                .await
                .map_err(|err| format!("{err:#}"));
            Self::emit(
                &tx,
                &waker,
                BackendEvent::AlbumSongsLoaded {
                    source_id,
                    album,
                    result,
                },
            );
        });
    }

    pub(super) fn load_genres(&self, source: MusicSource) {
        let Some(rt) = &self.runtime else {
            return;
        };
        let tx = self.tx.clone();
        let waker = Arc::clone(&self.waker);
        let source_id = source.id().clone();
        rt.spawn(async move {
            let result = source.genres().await.map_err(|e| format!("{e:#}"));
            Self::emit(
                &tx,
                &waker,
                BackendEvent::GenresLoaded { source_id, result },
            );
        });
    }

    pub(super) fn load_genre_detail(&self, source: MusicSource, genre: String) {
        let Some(rt) = &self.runtime else {
            return;
        };
        let tx = self.tx.clone();
        let waker = Arc::clone(&self.waker);
        let source_id = source.id().clone();
        rt.spawn(async move {
            let (albums, songs) = tokio::join!(
                source.albums_by_genre(&genre, 40, 0),
                source.songs_by_genre(&genre, 50, 0),
            );
            Self::emit(
                &tx,
                &waker,
                BackendEvent::GenreDetailLoaded {
                    source_id,
                    genre,
                    albums: albums.map_err(|e| format!("{e:#}")),
                    songs: songs.map_err(|e| format!("{e:#}")),
                },
            );
        });
    }

    pub(super) fn load_folder(&self, source: MusicSource, folder_id: String) {
        let Some(rt) = &self.runtime else {
            return;
        };
        let tx = self.tx.clone();
        let waker = Arc::clone(&self.waker);
        let source_id = source.id().clone();
        rt.spawn(async move {
            let result = source
                .folder_listing(&folder_id)
                .await
                .map_err(|e| format!("{e:#}"));
            Self::emit(
                &tx,
                &waker,
                BackendEvent::FolderLoaded { source_id, result },
            );
        });
    }

    pub(super) fn load_playlists(&self, source: MusicSource) {
        let Some(rt) = &self.runtime else {
            return;
        };
        let tx = self.tx.clone();
        let waker = Arc::clone(&self.waker);
        let source_id = source.id().clone();
        rt.spawn(async move {
            let result = source.playlists().await.map_err(|e| format!("{e:#}"));
            Self::emit(
                &tx,
                &waker,
                BackendEvent::PlaylistsLoaded { source_id, result },
            );
        });
    }

    pub(super) fn load_playlist_detail(&self, source: MusicSource, playlist_id: String) {
        let Some(rt) = &self.runtime else {
            return;
        };
        let tx = self.tx.clone();
        let waker = Arc::clone(&self.waker);
        let source_id = source.id().clone();
        rt.spawn(async move {
            let result = source
                .playlist(&playlist_id)
                .await
                .map_err(|e| format!("{e:#}"));
            Self::emit(
                &tx,
                &waker,
                BackendEvent::PlaylistDetailLoaded { source_id, result },
            );
        });
    }

    pub(super) fn search(&self, source: MusicSource, query: String) {
        let Some(rt) = &self.runtime else {
            return;
        };
        let tx = self.tx.clone();
        let waker = Arc::clone(&self.waker);
        let source_id = source.id().clone();
        rt.spawn(async move {
            let result = source
                .search(&query, 50, 24, 24)
                .await
                .map_err(|e| format!("{e:#}"));
            Self::emit(
                &tx,
                &waker,
                BackendEvent::SearchLoaded {
                    source_id,
                    query,
                    result,
                },
            );
        });
    }

    /// 异步加载封面：优先读磁盘缓存，未命中则从音源拉取并落盘缓存，再解码为 `cpui::Bitmap`。
    pub(super) fn load_cover(&self, config: Config, source: MusicSource, key: CoverKey) {
        let Some(rt) = &self.runtime else {
            return;
        };
        let tx = self.tx.clone();
        let waker = Arc::clone(&self.waker);
        rt.spawn(async move {
            let cached =
                config::read_source_cover_cache(&config, &key.source, &key.cover_id);
            let bytes = match cached {
                Some(bytes) => Some(bytes),
                None => match source.cover_url(&key.cover_id, 384) {
                    Ok(url) => match source.get_bytes(&url).await {
                        Ok(bytes) => {
                            config::write_source_cover_cache(
                                &config,
                                &key.source,
                                &key.cover_id,
                                &bytes,
                            );
                            Some(bytes)
                        }
                        Err(err) => {
                            log::debug!("cover fetch failed ({}): {err:#}", key.cover_id);
                            None
                        }
                    },
                    Err(_) => None,
                },
            };

            let asset = match bytes {
                Some(bytes) => tokio::task::spawn_blocking(move || decode_cover_asset(&bytes, 320))
                    .await
                    .ok()
                    .flatten(),
                None => None,
            };

            Self::emit(&tx, &waker, BackendEvent::CoverLoaded { key, asset });
        });
    }

    /// 异步加载歌词（复用项目既有的 `LyricsService`：支持服务端原生歌词、在线回退与磁盘缓存）。
    pub(super) fn load_lyrics(
        &mut self,
        config: &Config,
        song: Song,
        media: MediaKey,
        source: Option<MusicSource>,
        capabilities: ServerCapabilities,
        refresh: bool,
    ) {
        let Some(rt) = &self.runtime else {
            return;
        };
        let sources = config.lyrics.enabled_sources();
        let provider = config
            .resolve_connection(&config.lyrics.connection)
            .map_err(|_| ProviderError::Unavailable)
            .and_then(|route| {
                sources
                    .iter()
                    .map(|id| {
                        LyricsOnlineProvider::new(
                            *id,
                            &route,
                            self.lyrics_gates.entry(*id).or_default().clone(),
                        )
                    })
                    .collect::<Result<Vec<_>, _>>()
            });
        let service = LyricsService {
            settings: config.lyrics.clone(),
            provider,
            cache: self.lyrics_cache.clone(),
        };
        let tx = self.tx.clone();
        let waker = Arc::clone(&self.waker);

        rt.spawn(async move {
            let progress_tx = tx.clone();
            let progress_waker = Arc::clone(&waker);
            let progress_media = media.clone();
            let outcome = service
                .load(
                    &song,
                    &media,
                    source.as_ref(),
                    capabilities,
                    refresh,
                    move |status, _| {
                        Self::emit(
                            &progress_tx,
                            &progress_waker,
                            BackendEvent::LyricsProgress {
                                media: progress_media.clone(),
                                status,
                            },
                        );
                    },
                )
                .await;
            Self::emit(
                &tx,
                &waker,
                BackendEvent::LyricsLoaded {
                    media,
                    document: outcome.document,
                    status: outcome.status,
                },
            );
        });
    }

    /// 异步解析单曲播放资源。
    pub(super) fn resolve_playback(
        &self,
        generation: u64,
        source: MusicSource,
        song: Song,
        quality: TranscodingQuality,
    ) {
        let Some(rt) = &self.runtime else {
            return;
        };
        let tx = self.tx.clone();
        let waker = Arc::clone(&self.waker);

        rt.spawn(async move {
            let result = source
                .resolve_playback(&song, quality)
                .await
                .map_err(|err| format!("{err:#}"));
            Self::emit(
                &tx,
                &waker,
                BackendEvent::PlaybackResolved {
                    generation,
                    song,
                    result,
                },
            );
        });
    }

    /// 更新远端/本地音源的收藏状态。
    pub(super) fn set_favorite(&self, source: MusicSource, key: FavoriteKey, starred: bool) {
        let Some(rt) = &self.runtime else {
            return;
        };
        let tx = self.tx.clone();
        let waker = Arc::clone(&self.waker);

        rt.spawn(async move {
            let result = source
                .set_favorite(&key, starred)
                .await
                .map_err(|err| format!("{err:#}"));
            Self::emit(
                &tx,
                &waker,
                BackendEvent::FavoriteUpdated {
                    key,
                    starred,
                    result,
                },
            );
        });
    }
}

/// 根据 `Config` 中的配置项构造对应的 `MusicSource`。
pub(super) fn build_source(config: &Config, id: &SourceId) -> Result<MusicSource, String> {
    match id.provider {
        ProviderKind::OpenSubsonic => {
            let server = config
                .servers
                .iter()
                .find(|s| s.id == id.profile_id)
                .ok_or_else(|| t!("Server profile not found").to_string())?;
            if !server.is_configured() {
                return Err(t!("Enter the server address and account").to_string());
            }
            let route = config
                .route_for(id)
                .map_err(|_| t!("Selected proxy profile is missing").to_string())?;
            MusicSource::opensubsonic_with_route(
                &server.id,
                &server.url,
                &server.username,
                &server.resolved_password(),
                route,
            )
            .map_err(|err| format!("{err:#}"))
        }
        ProviderKind::LocalFolder => {
            let Some(SourceProfile::LocalFolder {
                id: profile_id,
                name,
                roots,
            }) = config.sources.iter().find(|p| p.id() == *id)
            else {
                return Err(t!("Local folder source not found").to_string());
            };
            if roots.is_empty() {
                return Err(t!("Add folders to this local music source").to_string());
            }
            Ok(MusicSource::local_folder(
                profile_id.clone(),
                name.clone(),
                roots.clone(),
            ))
        }
        ProviderKind::WebDav => {
            let Some(SourceProfile::WebDav {
                id: profile_id,
                name,
                base_url,
                root_path,
                username,
                password,
                password_in_keyring,
            }) = config.sources.iter().find(|p| p.id() == *id)
            else {
                return Err(t!("WebDAV source not found").to_string());
            };
            if base_url.trim().is_empty() {
                return Err(t!("Enter a valid WebDAV server address").to_string());
            }
            let route = config
                .route_for(id)
                .map_err(|_| t!("Selected proxy profile is missing").to_string())?;
            let resolved_pw = crate::source::webdav::resolve_webdav_password(
                profile_id,
                password,
                *password_in_keyring,
            );
            MusicSource::webdav(
                profile_id.clone(),
                name.clone(),
                base_url.clone(),
                root_path.clone(),
                username.clone(),
                resolved_pw,
                route,
            )
            .map_err(|err| format!("{err:#}"))
        }
        ProviderKind::Bilibili => Err(t!(
            "Bilibili login & source integration is scheduled for a dedicated step."
        )
        .to_string()),
    }
}

/// 返回配置中单个音乐源的显示名与类型标签。
pub(super) fn source_display_info(config: &Config, profile: &SourceProfile) -> (String, &'static str) {
    match profile {
        SourceProfile::OpenSubsonic { server_id } => {
            let name = config
                .servers
                .iter()
                .find(|s| &s.id == server_id)
                .map(|s| s.label())
                .unwrap_or_else(|| t!("Unnamed server").to_string());
            (name, "OpenSubsonic")
        }
        SourceProfile::LocalFolder { name, roots, .. } => {
            let label = if !name.trim().is_empty() {
                name.trim().to_string()
            } else if let Some(first) = roots.first() {
                first
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_string)
                    .unwrap_or_else(|| first.display().to_string())
            } else {
                t!("Local music").to_string()
            };
            (label, "Local")
        }
        SourceProfile::WebDav { name, base_url, .. } => {
            let label = if !name.trim().is_empty() {
                name.trim().to_string()
            } else if !base_url.trim().is_empty() {
                base_url.trim().to_string()
            } else {
                "WebDAV".to_string()
            };
            (label, "WebDAV")
        }
        SourceProfile::Bilibili { name, .. } => {
            let label = if !name.trim().is_empty() {
                format!("Bilibili · {}", name.trim())
            } else {
                "Bilibili".to_string()
            };
            (label, "Bilibili")
        }
    }
}

/// 返回当前激活音乐源的显示名。
pub(super) fn active_source_label(config: &Config) -> String {
    if let Some(active_id) = config.active_source.as_ref() {
        if let Some(profile) = config.sources.iter().find(|p| p.id() == *active_id) {
            return source_display_info(config, profile).0;
        }
    }
    config
        .active_profile()
        .map(|p| p.label())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| t!("Not connected").to_string())
}
