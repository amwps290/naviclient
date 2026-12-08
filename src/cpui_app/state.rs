//! CPUI 客户端完整导航状态、曲库集合、详情页状态与真实播放状态。

use std::borrow::Cow;
use std::collections::HashSet;

use chrono::Timelike;
use cpui::{Color, IconName as CpuiIcon};
use rust_i18n::t;

use crate::audio::{OutputDevice, PlaybackState};
use crate::config::CacheUsage;
use crate::lyrics::service::LyricsStatus;
use crate::lyrics::Document as LyricsDocument;
use crate::models::{
    Album, AlbumSort, Artist, ArtistSort, Config, FavoriteKey, FavoriteKind, Favorites,
    FolderListing, Genre, Playlist, RepeatMode, SearchResults, ServerInfo, Song, ThemePreference,
};
use crate::playlist::PlaylistDetails;
use crate::source::{AudioQuality, MediaKey, SourceId};

use super::backend::active_source_label;

pub(super) const ALBUM_PAGE_SIZE: u32 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum NavView {
    Home,
    Favorites,
    Artists,
    ArtistDetail,
    Albums,
    AlbumDetail,
    Genres,
    GenreDetail,
    Folders,
    Playlists,
    PlaylistDetail,
    Insights,
    Search,
    NowPlaying,
}

impl NavView {
    pub(super) const PRIMARY_NAV: [Self; 2] = [Self::Home, Self::Favorites];

    pub(super) const LIBRARY_NAV: [Self; 7] = [
        Self::Artists,
        Self::Albums,
        Self::Genres,
        Self::Folders,
        Self::Playlists,
        Self::Insights,
        Self::Search,
    ];

    /// 判断侧边栏条目在当前视图下是否应处于高亮状态（详情页高亮其所属父级）。
    pub(super) fn is_selected_for(self, current: Self) -> bool {
        match self {
            Self::Artists => matches!(current, Self::Artists | Self::ArtistDetail),
            Self::Albums => matches!(current, Self::Albums | Self::AlbumDetail),
            Self::Genres => matches!(current, Self::Genres | Self::GenreDetail),
            Self::Playlists => matches!(current, Self::Playlists | Self::PlaylistDetail),
            other => other == current,
        }
    }

    pub(super) fn detail_parent(self) -> Option<Self> {
        match self {
            Self::ArtistDetail => Some(Self::Artists),
            Self::AlbumDetail => Some(Self::Albums),
            Self::GenreDetail => Some(Self::Genres),
            Self::PlaylistDetail => Some(Self::Playlists),
            _ => None,
        }
    }

    pub(super) fn label(self) -> Cow<'static, str> {
        match self {
            Self::Home => t!("Home"),
            Self::Favorites => t!("Favorites"),
            Self::Artists | Self::ArtistDetail => t!("Artists"),
            Self::Albums | Self::AlbumDetail => t!("Albums"),
            Self::Genres | Self::GenreDetail => t!("Genres"),
            Self::Folders => t!("Folders"),
            Self::Playlists | Self::PlaylistDetail => t!("Playlists"),
            Self::Insights => t!("Insights"),
            Self::Search => t!("Search"),
            Self::NowPlaying => t!("Now Playing"),
        }
    }

    pub(super) fn icon(self) -> CpuiIcon {
        match self {
            Self::Home => CpuiIcon::Home,
            Self::Favorites => CpuiIcon::Heart,
            Self::Artists | Self::ArtistDetail => CpuiIcon::Users,
            Self::Albums | Self::AlbumDetail => CpuiIcon::Layers,
            Self::Genres | Self::GenreDetail => CpuiIcon::Tag,
            Self::Folders => CpuiIcon::Folder,
            Self::Playlists | Self::PlaylistDetail => CpuiIcon::ListOrdered,
            Self::Insights => CpuiIcon::Sparkle,
            Self::Search => CpuiIcon::Search,
            Self::NowPlaying => CpuiIcon::Music,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SongSortColumn {
    Title,
    Album,
    Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SongSortOrder {
    Asc,
    Desc,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum SettingsSection {
    #[default]
    Sources,
    Playback,
    Lyrics,
    Appearance,
    Desktop,
    Shortcuts,
    Logs,
}

impl SettingsSection {
    pub(super) const ALL: [Self; 7] = [
        Self::Sources,
        Self::Playback,
        Self::Lyrics,
        Self::Appearance,
        Self::Desktop,
        Self::Shortcuts,
        Self::Logs,
    ];

    pub(super) fn title(self) -> Cow<'static, str> {
        match self {
            Self::Sources => t!("Music sources"),
            Self::Playback => t!("Playback & audio"),
            Self::Lyrics => t!("Lyrics"),
            Self::Appearance => t!("Appearance"),
            Self::Desktop => t!("Desktop & system"),
            Self::Shortcuts => t!("Shortcuts"),
            Self::Logs => t!("Logs & diagnostics"),
        }
    }

    pub(super) fn description(self) -> Cow<'static, str> {
        match self {
            Self::Sources => t!("Manage Navidrome, WebDAV and local folder music libraries."),
            Self::Playback => t!("Output device, streaming quality, ReplayGain, equalizer and cache."),
            Self::Lyrics => t!("Online lyric providers, karaoke word timing and desktop overlay."),
            Self::Appearance => t!("Theme mode, interface language and layout preferences."),
            Self::Desktop => t!("Notifications, tray behavior and offline mode."),
            Self::Shortcuts => t!("Keyboard shortcuts for playback and navigation."),
            Self::Logs => t!("Diagnostic log file and recent runtime events."),
        }
    }

    pub(super) fn icon(self) -> CpuiIcon {
        match self {
            Self::Sources => CpuiIcon::Server,
            Self::Playback => CpuiIcon::VolumeHigh,
            Self::Lyrics => CpuiIcon::Quote,
            Self::Appearance => CpuiIcon::Palette,
            Self::Desktop => CpuiIcon::Monitor,
            Self::Shortcuts => CpuiIcon::Keyboard,
            Self::Logs => CpuiIcon::FileText,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum SearchFilter {
    #[default]
    All,
    Songs,
    Albums,
    Artists,
}

impl SearchFilter {
    pub(super) const ALL: [Self; 4] = [Self::All, Self::Songs, Self::Albums, Self::Artists];

    pub(super) fn label(self) -> Cow<'static, str> {
        match self {
            Self::All => t!("All"),
            Self::Songs => t!("Songs"),
            Self::Albums => t!("Albums"),
            Self::Artists => t!("Artists"),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) enum ConnectionStatus {
    #[default]
    Disconnected,
    Connecting,
    Connected(ServerInfo),
    Failed(String),
}

impl ConnectionStatus {
    pub(super) fn is_connected(&self) -> bool {
        matches!(self, Self::Connected(_))
    }

    pub(super) fn is_connecting(&self) -> bool {
        matches!(self, Self::Connecting)
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct ServerFormState {
    pub(super) url: String,
    pub(super) username: String,
    pub(super) password: String,
    pub(super) feedback: Option<String>,
}

impl ServerFormState {
    pub(super) fn from_config(config: &Config) -> Self {
        if let Some(profile) = config.active_profile() {
            Self {
                url: profile.url.clone(),
                username: profile.username.clone(),
                password: profile.resolved_password(),
                feedback: None,
            }
        } else {
            Self {
                url: config.server_url.clone(),
                username: config.username.clone(),
                password: config.password.clone(),
                feedback: None,
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct LocalFolderFormState {
    pub(super) name: String,
    pub(super) path: String,
    pub(super) feedback: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum WindowMode {
    #[default]
    Normal,
    Fullscreen,
    Mini {
        saved_size: (f32, f32),
    },
}

#[derive(Clone, Debug, Default)]
pub(super) struct LyricsUiState {
    pub(super) media: Option<MediaKey>,
    pub(super) document: Option<LyricsDocument>,
    pub(super) status: LyricsStatus,
    pub(super) loading: bool,
    pub(super) last_scrolled_line: Option<usize>,
    pub(super) offset_ms: i64,
}

impl LyricsUiState {
    pub(super) fn begin(&mut self, media: MediaKey) {
        if self.media.as_ref() != Some(&media) {
            self.document = None;
            self.offset_ms = 0;
            self.last_scrolled_line = None;
        }
        self.media = Some(media);
        self.loading = true;
        self.status = LyricsStatus::ReadingSource;
    }

    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }
}

#[derive(Clone, Debug)]
pub(super) struct PlayerState {
    pub(super) shuffle: bool,
    pub(super) repeat: RepeatMode,
    pub(super) volume: f32,
    pub(super) muted: bool,
    pub(super) last_nonzero_volume: f32,
    pub(super) show_remaining_time: bool,
    pub(super) desktop_lyrics_open: bool,
    pub(super) eq_enabled: bool,
    pub(super) resolving: bool,
    pub(super) resolve_error: Option<String>,
    pub(super) last_ended_handled: bool,
    pub(super) active_quality: Option<AudioQuality>,
    pub(super) playback: PlaybackState,
}

pub(super) struct AppState {
    pub(super) view: NavView,
    back_stack: Vec<NavView>,
    forward_stack: Vec<NavView>,
    previous_non_now_playing: NavView,
    pub(super) sidebar_collapsed: bool,
    pub(super) queue_drawer_open: bool,
    pub(super) settings_open: bool,
    pub(super) settings_section: SettingsSection,
    pub(super) theme_preference: ThemePreference,
    pub(super) offline_mode: bool,

    // 歌曲列表排序 & 歌曲信息弹窗目标
    pub(super) song_sort: Option<(SongSortColumn, SongSortOrder)>,
    pub(super) song_info_target: Option<Song>,
    pub(super) output_devices: Vec<OutputDevice>,
    pub(super) cache_usage: CacheUsage,

    // 音源与连接状态
    pub(super) active_source_id: Option<SourceId>,
    pub(super) active_source_label: String,
    pub(super) connection: ConnectionStatus,
    pub(super) server_form: ServerFormState,
    pub(super) local_folder_form: LocalFolderFormState,

    // 首页四个货架
    pub(super) home_loading: bool,
    pub(super) recent_albums: Vec<Album>,
    pub(super) frequent_albums: Vec<Album>,
    pub(super) newest_albums: Vec<Album>,
    pub(super) random_albums: Vec<Album>,

    // 收藏
    pub(super) favorites: Favorites,
    pub(super) favorites_loading: bool,
    pub(super) starred_keys: HashSet<FavoriteKey>,

    // 艺人 & 详情
    pub(super) artists: Vec<Artist>,
    pub(super) artist_sort: ArtistSort,
    pub(super) artists_loaded: bool,
    pub(super) artists_loading: bool,
    pub(super) artists_error: Option<String>,
    pub(super) detail_artist: Option<Artist>,
    pub(super) detail_artist_albums: Vec<Album>,
    pub(super) detail_artist_songs: Vec<Song>,
    pub(super) detail_artist_loading: bool,
    pub(super) detail_artist_error: Option<String>,

    // 专辑 & 详情
    pub(super) albums: Vec<Album>,
    pub(super) album_sort: AlbumSort,
    pub(super) albums_loaded: bool,
    pub(super) albums_loading: bool,
    pub(super) albums_exhausted: bool,
    pub(super) albums_error: Option<String>,
    pub(super) detail_album: Option<Album>,
    pub(super) detail_album_songs: Vec<Song>,
    pub(super) detail_album_loading: bool,
    pub(super) detail_album_error: Option<String>,

    // 流派 & 详情
    pub(super) genres: Vec<Genre>,
    pub(super) genres_loaded: bool,
    pub(super) genres_loading: bool,
    pub(super) genres_error: Option<String>,
    pub(super) detail_genre: Option<String>,
    pub(super) detail_genre_albums: Vec<Album>,
    pub(super) detail_genre_songs: Vec<Song>,
    pub(super) detail_genre_loading: bool,
    pub(super) detail_genre_error: Option<String>,

    // 文件夹浏览
    pub(super) folder_stack: Vec<(String, String)>,
    pub(super) folder_listing: FolderListing,
    pub(super) folder_loaded: bool,
    pub(super) folder_loading: bool,
    pub(super) folder_error: Option<String>,

    // 歌单 & 详情
    pub(super) playlists: Vec<Playlist>,
    pub(super) playlists_loaded: bool,
    pub(super) playlists_loading: bool,
    pub(super) playlists_error: Option<String>,
    pub(super) detail_playlist: Option<PlaylistDetails>,
    pub(super) detail_playlist_loading: bool,
    pub(super) detail_playlist_error: Option<String>,

    // 搜索
    pub(super) search_query: String,
    pub(super) search_filter: SearchFilter,
    pub(super) search_loading: bool,
    pub(super) search_results: Option<SearchResults>,
    pub(super) search_error: Option<String>,

    // 播放队列与真实音频状态
    pub(super) queue: Vec<Song>,
    pub(super) current_index: Option<usize>,
    pub(super) playback_generation: u64,
    pub(super) player: PlayerState,
    pub(super) lyrics: LyricsUiState,
    pub(super) window_mode: WindowMode,
}

impl AppState {
    pub(super) fn from_config(config: &Config) -> Self {
        let volume = config.volume.clamp(0.0, 1.0);
        Self {
            view: NavView::Home,
            back_stack: Vec::new(),
            forward_stack: Vec::new(),
            previous_non_now_playing: NavView::Home,
            sidebar_collapsed: config.sidebar_collapsed,
            queue_drawer_open: false,
            settings_open: false,
            settings_section: SettingsSection::Sources,
            theme_preference: config.theme,
            offline_mode: config.offline_mode,
            song_sort: None,
            song_info_target: None,
            output_devices: Vec::new(),
            cache_usage: CacheUsage::default(),
            active_source_id: config.active_source.clone(),
            active_source_label: active_source_label(config),
            connection: ConnectionStatus::Disconnected,
            server_form: ServerFormState::from_config(config),
            local_folder_form: LocalFolderFormState::default(),
            home_loading: false,
            recent_albums: Vec::new(),
            frequent_albums: Vec::new(),
            newest_albums: Vec::new(),
            random_albums: Vec::new(),
            favorites: Favorites::default(),
            favorites_loading: false,
            starred_keys: HashSet::new(),
            artists: Vec::new(),
            artist_sort: config.artists_sort,
            artists_loaded: false,
            artists_loading: false,
            artists_error: None,
            detail_artist: None,
            detail_artist_albums: Vec::new(),
            detail_artist_songs: Vec::new(),
            detail_artist_loading: false,
            detail_artist_error: None,
            albums: Vec::new(),
            album_sort: config.albums_sort,
            albums_loaded: false,
            albums_loading: false,
            albums_exhausted: false,
            albums_error: None,
            detail_album: None,
            detail_album_songs: Vec::new(),
            detail_album_loading: false,
            detail_album_error: None,
            genres: Vec::new(),
            genres_loaded: false,
            genres_loading: false,
            genres_error: None,
            detail_genre: None,
            detail_genre_albums: Vec::new(),
            detail_genre_songs: Vec::new(),
            detail_genre_loading: false,
            detail_genre_error: None,
            folder_stack: Vec::new(),
            folder_listing: FolderListing::default(),
            folder_loaded: false,
            folder_loading: false,
            folder_error: None,
            playlists: Vec::new(),
            playlists_loaded: false,
            playlists_loading: false,
            playlists_error: None,
            detail_playlist: None,
            detail_playlist_loading: false,
            detail_playlist_error: None,
            search_query: String::new(),
            search_filter: SearchFilter::All,
            search_loading: false,
            search_results: None,
            search_error: None,
            queue: Vec::new(),
            current_index: None,
            playback_generation: 0,
            player: PlayerState {
                shuffle: config.playback_modes.shuffle,
                repeat: config.playback_modes.repeat,
                volume,
                muted: volume <= 0.001,
                last_nonzero_volume: if volume > 0.05 { volume } else { 0.8 },
                show_remaining_time: config.show_remaining_time,
                desktop_lyrics_open: false,
                eq_enabled: config.equalizer.enabled,
                resolving: false,
                resolve_error: None,
                last_ended_handled: false,
                active_quality: None,
                playback: PlaybackState::default(),
            },
            lyrics: LyricsUiState::default(),
            window_mode: WindowMode::Normal,
        }
    }

    pub(super) fn reset_browsing_library(&mut self) {
        self.home_loading = false;
        self.recent_albums.clear();
        self.frequent_albums.clear();
        self.newest_albums.clear();
        self.random_albums.clear();

        self.favorites = Favorites::default();
        self.favorites_loading = false;
        self.starred_keys.clear();

        self.artists.clear();
        self.artists_loaded = false;
        self.artists_loading = false;
        self.artists_error = None;
        self.detail_artist = None;
        self.detail_artist_albums.clear();
        self.detail_artist_songs.clear();

        self.albums.clear();
        self.albums_loaded = false;
        self.albums_loading = false;
        self.albums_exhausted = false;
        self.albums_error = None;
        self.detail_album = None;
        self.detail_album_songs.clear();

        self.genres.clear();
        self.genres_loaded = false;
        self.genres_loading = false;
        self.genres_error = None;
        self.detail_genre = None;
        self.detail_genre_albums.clear();
        self.detail_genre_songs.clear();

        self.folder_stack.clear();
        self.folder_listing = FolderListing::default();
        self.folder_loaded = false;
        self.folder_loading = false;
        self.folder_error = None;

        self.playlists.clear();
        self.playlists_loaded = false;
        self.playlists_loading = false;
        self.playlists_error = None;
        self.detail_playlist = None;

        self.search_results = None;
        self.search_loading = false;
        self.search_error = None;
    }

    pub(super) fn apply_favorites(&mut self, favorites: Favorites) {
        self.starred_keys.clear();
        for a in &favorites.artists {
            self.starred_keys.insert(FavoriteKey::new(FavoriteKind::Artist, &a.id));
        }
        for a in &favorites.albums {
            self.starred_keys.insert(FavoriteKey::new(FavoriteKind::Album, &a.id));
        }
        for s in &favorites.songs {
            self.starred_keys.insert(FavoriteKey::new(FavoriteKind::Song, &s.id));
        }
        self.favorites = favorites;
        self.favorites_loading = false;
    }

    pub(super) fn is_starred(&self, kind: FavoriteKind, id: &str) -> bool {
        self.starred_keys.contains(&FavoriteKey::new(kind, id))
    }

    pub(super) fn favorites_total(&self) -> usize {
        self.starred_keys.len()
    }

    pub(super) fn sorted_artists(&self) -> Vec<Artist> {
        let mut list = self.artists.clone();
        match self.artist_sort {
            ArtistSort::Name => list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
            ArtistSort::NameDesc => list.sort_by(|a, b| b.name.to_lowercase().cmp(&a.name.to_lowercase())),
            ArtistSort::AlbumCount => list.sort_by(|a, b| {
                b.album_count
                    .unwrap_or(0)
                    .cmp(&a.album_count.unwrap_or(0))
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            }),
        }
        list
    }

    pub(super) fn current_song(&self) -> Option<&Song> {
        self.current_index.and_then(|idx| self.queue.get(idx))
    }

    pub(super) fn is_playing(&self) -> bool {
        self.player.playback.active && !self.player.playback.paused
    }

    pub(super) fn current_position_secs(&self) -> f32 {
        self.player.playback.position.as_secs_f32()
    }

    pub(super) fn current_buffered_secs(&self) -> f32 {
        self.player.playback.buffered.as_secs_f32()
    }

    pub(super) fn current_duration_secs(&self) -> f32 {
        self.player
            .playback
            .duration
            .filter(|d| !d.is_zero())
            .map(|d| d.as_secs_f32())
            .or_else(|| {
                self.current_song()
                    .and_then(|s| s.duration)
                    .filter(|&d| d > 0)
                    .map(|d| d as f32)
            })
            .unwrap_or(0.0)
    }

    pub(super) fn playback_error(&self) -> Option<&str> {
        self.player
            .resolve_error
            .as_deref()
            .or(self.player.playback.error.as_deref())
    }

    pub(super) fn current_format_chip(&self) -> Option<(String, String)> {
        let song = self.current_song()?;
        let fmt = song
            .suffix
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().to_ascii_uppercase())
            .or_else(|| {
                self.player
                    .active_quality
                    .as_ref()
                    .and_then(|q| q.codec.clone())
                    .map(|c| c.to_ascii_uppercase())
            })?;

        let mut parts = vec![fmt.clone()];
        if let Some(bitrate) = song.bit_rate.filter(|&b| b > 0) {
            parts.push(format!("{bitrate} kbps"));
        } else if let Some(bw) = self
            .player
            .active_quality
            .as_ref()
            .and_then(|q| q.bandwidth)
            .filter(|&b| b > 0)
        {
            parts.push(format!("{} kbps", bw / 1000));
        }
        if self.player.playback.output_sample_rate > 0 {
            let khz = self.player.playback.output_sample_rate as f32 / 1000.0;
            parts.push(format!("{khz:.1} kHz"));
        }
        Some((fmt, parts.join(" · ")))
    }

    pub(super) fn toggle_song_sort(&mut self, col: SongSortColumn) {
        self.song_sort = match self.song_sort {
            Some((c, SongSortOrder::Asc)) if c == col => Some((col, SongSortOrder::Desc)),
            Some((c, SongSortOrder::Desc)) if c == col => None,
            _ => Some((col, SongSortOrder::Asc)),
        };
    }

    pub(super) fn navigate_to(&mut self, target: NavView) {
        if self.view == target {
            return;
        }
        if self.view != NavView::NowPlaying {
            self.previous_non_now_playing = self.view;
        }
        self.back_stack.push(self.view);
        self.forward_stack.clear();
        self.view = target;
    }

    pub(super) fn toggle_now_playing(&mut self) {
        if self.view == NavView::NowPlaying {
            self.leave_now_playing();
        } else {
            self.navigate_to(NavView::NowPlaying);
        }
    }

    pub(super) fn leave_now_playing(&mut self) {
        if self.view == NavView::NowPlaying {
            let target = self.previous_non_now_playing;
            self.navigate_to(target);
        }
    }

    pub(super) fn can_go_back(&self) -> bool {
        !self.back_stack.is_empty() || self.view.detail_parent().is_some()
    }

    pub(super) fn can_go_forward(&self) -> bool {
        !self.forward_stack.is_empty()
    }

    pub(super) fn go_back(&mut self) -> bool {
        if let Some(prev) = self.back_stack.pop() {
            self.forward_stack.push(self.view);
            self.view = prev;
            if prev != NavView::NowPlaying {
                self.previous_non_now_playing = prev;
            }
            return true;
        }
        if let Some(parent) = self.view.detail_parent() {
            self.view = parent;
            self.previous_non_now_playing = parent;
            return true;
        }
        false
    }

    pub(super) fn go_forward(&mut self) -> bool {
        let Some(next) = self.forward_stack.pop() else {
            return false;
        };
        self.back_stack.push(self.view);
        self.view = next;
        if next != NavView::NowPlaying {
            self.previous_non_now_playing = next;
        }
        true
    }

    pub(super) fn next_index(&self) -> Option<usize> {
        let len = self.queue.len();
        if len == 0 {
            return None;
        }
        match self.current_index {
            Some(idx) if self.player.shuffle && len > 1 => Some((idx + 2) % len),
            Some(idx) if idx + 1 < len => Some(idx + 1),
            Some(_) if self.player.repeat == RepeatMode::All => Some(0),
            Some(_) => None,
            None => Some(0),
        }
    }

    pub(super) fn prev_index(&self) -> Option<usize> {
        let len = self.queue.len();
        if len == 0 {
            return None;
        }
        match self.current_index {
            Some(0) | None => Some(len - 1),
            Some(idx) => Some(idx - 1),
        }
    }

    pub(super) fn toggle_shuffle(&mut self) {
        self.player.shuffle = !self.player.shuffle;
    }

    pub(super) fn cycle_repeat(&mut self) {
        self.player.repeat = self.player.repeat.next();
    }

    pub(super) fn toggle_mute(&mut self) -> f32 {
        if self.player.muted || self.player.volume <= 0.001 {
            self.player.muted = false;
            self.player.volume = self.player.last_nonzero_volume.clamp(0.1, 1.0);
        } else {
            self.player.last_nonzero_volume = self.player.volume;
            self.player.muted = true;
            self.player.volume = 0.0;
        }
        self.player.volume
    }

    pub(super) fn set_volume(&mut self, value: f32) -> f32 {
        let clamped = value.clamp(0.0, 1.0);
        self.player.volume = clamped;
        if clamped <= 0.001 {
            self.player.muted = true;
        } else {
            self.player.muted = false;
            self.player.last_nonzero_volume = clamped;
        }
        self.player.volume
    }
}

pub(super) fn current_greeting() -> Cow<'static, str> {
    let hour = chrono::Local::now().hour();
    match hour {
        5..=11 => t!("Good morning"),
        12..=17 => t!("Good afternoon"),
        _ => t!("Good evening"),
    }
}

pub(super) fn format_time(secs: f32) -> String {
    let total = secs.max(0.0).floor() as u64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let seconds = total % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

pub(super) fn format_duration_or_remaining(
    position_secs: f32,
    duration_secs: f32,
    show_remaining: bool,
) -> String {
    if show_remaining && duration_secs > 0.0 {
        let remaining = (duration_secs - position_secs).max(0.0);
        format!("-{}", format_time(remaining))
    } else {
        format_time(duration_secs)
    }
}

/// 根据曲目/专辑/流派 ID 生成稳定的低饱和暖色封面底色。
pub(super) fn swatch_for_key(key: &str) -> Color {
    const SWATCHES: [u32; 8] = [
        0xB53660, 0x4A6B5D, 0x52648B, 0x9C6B3B, 0x7A4E73, 0x3D6D79, 0x8F4D44, 0x5E6B47,
    ];
    let hash = key
        .bytes()
        .fold(2166136261_u32, |acc, b| acc.wrapping_mul(16777619) ^ u32::from(b));
    Color::hex(SWATCHES[(hash as usize) % SWATCHES.len()])
}
