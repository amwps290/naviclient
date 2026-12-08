//! CPUI 渲染后端的 Navidrome Client 实现。
//!
//! 迁移进度：
//! - 第 1 步：主界面壳层（自绘标题栏、可折叠侧边栏、内容区、右侧队列抽屉）与底部播放控制条。
//! - 第 2 步：接入真实音乐源（OpenSubsonic / 本地目录 / WebDAV）与真实 `AudioHandle` 音频播放引擎。
//! - 第 3 步（当前）：真实封面异步加载与磁盘/LRU 缓存 + 1:1 首页四货架 + 收藏/艺人/专辑/流派/文件夹/歌单/搜索及详情页。

mod backend;
mod covers;
mod library;
mod now_playing;
mod player_bar;
mod settings;
mod shell;
mod song_list;
mod state;
mod theme;

use std::path::PathBuf;
use std::time::Duration;

use cpui::{App, Appearance, Bitmap, Frame, Key, Locale, Options, Rect, Shortcut, Ui, Window};
use image::imageops::FilterType;
use rust_i18n::t;

use crate::audio::PlaybackStart;
use crate::config;
use crate::models::{
    Album, Artist, Config, FavoriteKey, FavoriteKind, RepeatMode, ServerCapabilities, Song,
    ThemePreference,
};
use crate::source::{MediaKey, MusicSource, ProviderKind, SourceId, SourceProfile};

use backend::{active_source_label, build_source, Backend, BackendEvent};
use covers::{CoverStore, DecodedCoverAsset};
use now_playing::{
    ambient_page_color, overlay_lyrics_window, overlay_lyrics_window_options, TurntableVisual,
    PAINT_VINYL_TURNTABLE,
};
use state::{
    AppState, ConnectionStatus, NavView, ServerFormState, SettingsSection, WindowMode,
    ALBUM_PAGE_SIZE,
};
use theme::app_themes;

const DEFAULT_WINDOW_WIDTH: f32 = 1280.0;
const DEFAULT_WINDOW_HEIGHT: f32 = 820.0;
const MIN_WINDOW_WIDTH: f32 = 720.0;
const MIN_WINDOW_HEIGHT: f32 = 520.0;
const PLAYBACK_POLL_INTERVAL: Duration = Duration::from_millis(150);
const WINDOW_ICON_EDGE: u32 = 128;
const APP_ID: &str = "com.navidrome.client.cpui";

const APP_ICON_PNG: &[u8] = include_bytes!("../assets/app-icon.png");

fn load_window_icon() -> Option<Bitmap> {
    let decoded = match image::load_from_memory(APP_ICON_PNG) {
        Ok(img) => img,
        Err(err) => {
            log::warn!("failed to decode embedded app icon: {err}");
            return None;
        }
    };
    let resized = decoded.resize_exact(WINDOW_ICON_EDGE, WINDOW_ICON_EDGE, FilterType::Lanczos3);
    let rgba = resized.to_rgba8();
    Bitmap::from_rgba(rgba.width(), rgba.height(), rgba.into_raw())
}

/// Wayland 合成器不接收窗口推送的像素图标，而是按 `app_id` 查找对应的 `.desktop` 文件。
/// 在 Linux 桌面启动时自动写入用户级图标与隐藏的 `.desktop` 入口，使任务栏/Dock 立即生效。
#[cfg(target_os = "linux")]
fn ensure_linux_desktop_icon() {
    let Some(base_dirs) = directories::BaseDirs::new() else {
        return;
    };
    let data_dir = base_dirs.data_local_dir();
    let icon_dir = data_dir.join("icons/hicolor/256x256/apps");
    let icon_path = icon_dir.join(format!("{APP_ID}.png"));
    let desktop_dir = data_dir.join("applications");
    let desktop_path = desktop_dir.join(format!("{APP_ID}.desktop"));

    if !icon_path.exists() {
        if let Err(err) = std::fs::create_dir_all(&icon_dir) {
            log::warn!("failed to create icon dir {}: {err}", icon_dir.display());
            return;
        }
        let icon_bytes = image::load_from_memory(APP_ICON_PNG)
            .ok()
            .and_then(|img| {
                let resized = img.resize_exact(256, 256, FilterType::Lanczos3);
                let mut buf = Vec::new();
                resized
                    .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
                    .ok()
                    .map(|_| buf)
            })
            .unwrap_or_else(|| APP_ICON_PNG.to_vec());
        if let Err(err) = std::fs::write(&icon_path, icon_bytes) {
            log::warn!("failed to write desktop icon {}: {err}", icon_path.display());
            return;
        }
    }

    let exec_path = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "navidrome-client".to_string());
    let desktop_content = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Navidrome Client\n\
         Exec={exec_path}\n\
         Icon={}\n\
         StartupWMClass={APP_ID}\n\
         Categories=AudioVideo;Audio;Player;\n\
         NoDisplay=true\n",
        icon_path.display()
    );
    let needs_write = std::fs::read_to_string(&desktop_path)
        .map(|existing| existing != desktop_content)
        .unwrap_or(true);
    if needs_write {
        if let Err(err) = std::fs::create_dir_all(&desktop_dir) {
            log::warn!(
                "failed to create applications dir {}: {err}",
                desktop_dir.display()
            );
            return;
        }
        if let Err(err) = std::fs::write(&desktop_path, desktop_content) {
            log::warn!(
                "failed to write desktop entry {}: {err}",
                desktop_path.display()
            );
        }
    }
}

/// 启动 CPUI 主窗口。
pub(crate) fn run() -> anyhow::Result<()> {
    let config = config::load();
    let resolved_locale = config.language.resolve();
    rust_i18n::set_locale(resolved_locale);

    #[cfg(target_os = "linux")]
    ensure_linux_desktop_icon();

    let cpui_locale = if resolved_locale.starts_with("zh") {
        Locale::zh_cn()
    } else {
        Locale::en()
    };

    let (light, dark) = app_themes();
    let appearance = to_cpui_appearance(config.theme);
    let icon = load_window_icon();
    let mut options = Options::new("Navidrome Client")
        .app_id(APP_ID)
        .decorations(false)
        .size(DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT)
        .min_size(MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT)
        .appearance(appearance)
        .themes(light, dark)
        .locale(cpui_locale);
    if let Some(ref icon) = icon {
        options = options.icon(icon.clone());
    }

    let backend = Backend::start(&config);
    let mut app = CpuiNavidromeApp::new(config, icon, backend);
    app.reconnect_active_source();
    cpui::run(options, app).map_err(|err| anyhow::anyhow!("cpui run failed: {err}"))
}

pub(crate) fn to_cpui_appearance(pref: ThemePreference) -> Appearance {
    match pref {
        ThemePreference::Light => Appearance::Light,
        ThemePreference::Dark => Appearance::Dark,
        ThemePreference::System => Appearance::System,
    }
}

pub(crate) struct CpuiNavidromeApp {
    config: Config,
    state: AppState,
    backend: Backend,
    covers: CoverStore,
    turntable: TurntableVisual,
    browsing_source: Option<MusicSource>,
    playback_source: Option<MusicSource>,
    pub(super) app_icon: Option<Bitmap>,
    appearance_dirty: bool,
    waker_installed: bool,
}

impl CpuiNavidromeApp {
    #[cfg(test)]
    pub(crate) fn from_config(config: Config) -> Self {
        Self::new(config, load_window_icon(), Backend::disabled())
    }

    fn new(config: Config, app_icon: Option<Bitmap>, backend: Backend) -> Self {
        let mut state = AppState::from_config(&config);
        if let Some(err) = backend.audio_init_error() {
            state.player.resolve_error = Some(format!("Audio init failed: {err}"));
        }
        Self {
            config,
            state,
            backend,
            covers: CoverStore::new(),
            turntable: TurntableVisual::default(),
            browsing_source: None,
            playback_source: None,
            app_icon,
            appearance_dirty: false,
            waker_installed: false,
        }
    }

    pub(super) fn persist_config(&mut self) {
        self.config.sidebar_collapsed = self.state.sidebar_collapsed;
        self.config.theme = self.state.theme_preference;
        self.config.offline_mode = self.state.offline_mode;
        self.config.volume = self.state.player.volume;
        self.config.playback_modes.shuffle = self.state.player.shuffle;
        self.config.playback_modes.repeat = self.state.player.repeat;
        self.config.show_remaining_time = self.state.player.show_remaining_time;
        self.config.equalizer.enabled = self.state.player.eq_enabled;
        if let Err(err) = config::save(&self.config) {
            log::warn!("failed to save cpui config: {err:#}");
        }
    }

    pub(super) fn cycle_theme(&mut self) {
        self.state.theme_preference = match self.state.theme_preference {
            ThemePreference::Light => ThemePreference::Dark,
            ThemePreference::Dark => ThemePreference::System,
            ThemePreference::System => ThemePreference::Light,
        };
        self.appearance_dirty = true;
        self.persist_config();
    }

    // ─── 封面查询与懒加载 ────────────────────────────────────────────────────────

    pub(super) fn browsing_cover_bitmap(&mut self, cover_id: Option<&str>) -> Option<Bitmap> {
        let Some(cover_id) = cover_id else {
            return None;
        };
        let Some(source) = self.browsing_source.clone() else {
            return None;
        };
        self.cover_bitmap_for(&source, cover_id)
    }

    pub(super) fn song_cover_bitmap(&mut self, song: &Song) -> Option<Bitmap> {
        let Some(cover_id) = song.cover_art.as_deref() else {
            return None;
        };
        let Some(source) = self.source_for_song(song) else {
            return None;
        };
        self.cover_bitmap_for(&source, cover_id)
    }

    fn song_cover_asset(&mut self, song: &Song) -> Option<DecodedCoverAsset> {
        let Some(cover_id) = song.cover_art.as_deref() else {
            return None;
        };
        let Some(source) = self.source_for_song(song) else {
            return None;
        };
        let source_id = source.id();
        if let Some(asset) = self.covers.get_asset(source_id, cover_id) {
            return Some(asset.clone());
        }
        if let Some(key) = self.covers.mark_needed(source_id, cover_id) {
            self.backend
                .load_cover(self.config.clone(), source.clone(), key);
        }
        None
    }

    pub(super) fn default_cover_bitmap(&self) -> Option<Bitmap> {
        self.covers.default_cover().cloned()
    }

    fn cover_bitmap_for(&mut self, source: &MusicSource, cover_id: &str) -> Option<Bitmap> {
        let source_id = source.id();
        if let Some(bmp) = self.covers.get(source_id, cover_id) {
            return Some(bmp.clone());
        }
        if let Some(key) = self.covers.mark_needed(source_id, cover_id) {
            self.backend
                .load_cover(self.config.clone(), source.clone(), key);
        }
        None
    }

    // ─── 导航与按需加载 ──────────────────────────────────────────────────────────

    fn navigate_to(&mut self, view: NavView) {
        self.state.navigate_to(view);
        self.ensure_view_loaded(view);
    }

    fn ensure_view_loaded(&mut self, view: NavView) {
        if self.browsing_source.is_none() {
            return;
        }
        match view {
            NavView::Favorites => {
                if self.state.favorites_total() == 0 && !self.state.favorites_loading {
                    self.load_favorites();
                }
            }
            NavView::Artists => {
                if !self.state.artists_loaded && !self.state.artists_loading {
                    self.load_artists();
                }
            }
            NavView::Albums => {
                if !self.state.albums_loaded && !self.state.albums_loading {
                    self.load_albums(false);
                }
            }
            NavView::Genres => {
                if !self.state.genres_loaded && !self.state.genres_loading {
                    self.load_genres();
                }
            }
            NavView::Folders => {
                if !self.state.folder_loaded && !self.state.folder_loading {
                    let current = self
                        .state
                        .folder_stack
                        .last()
                        .map(|(id, _)| id.clone())
                        .unwrap_or_default();
                    self.load_folder(current);
                }
            }
            NavView::Playlists => {
                if !self.state.playlists_loaded && !self.state.playlists_loading {
                    self.load_playlists();
                }
            }
            _ => {}
        }
    }

    pub(super) fn load_favorites(&mut self) {
        let Some(source) = self.browsing_source.clone() else {
            return;
        };
        self.state.favorites_loading = true;
        self.backend.load_favorites(source);
    }

    pub(super) fn load_artists(&mut self) {
        let Some(source) = self.browsing_source.clone() else {
            return;
        };
        self.state.artists_loading = true;
        self.state.artists_error = None;
        self.backend.load_artists(source);
    }

    pub(super) fn open_artist_detail(&mut self, artist: Artist) {
        let Some(source) = self.browsing_source.clone() else {
            return;
        };
        self.state.detail_artist = Some(artist.clone());
        self.state.detail_artist_albums.clear();
        self.state.detail_artist_songs.clear();
        self.state.detail_artist_loading = true;
        self.state.detail_artist_error = None;
        self.state.navigate_to(NavView::ArtistDetail);
        self.backend.load_artist_detail(source, artist);
    }

    pub(super) fn load_albums(&mut self, append: bool) {
        let Some(source) = self.browsing_source.clone() else {
            return;
        };
        let offset = if append {
            self.state.albums.len() as u32
        } else {
            self.state.albums_exhausted = false;
            0
        };
        self.state.albums_loading = true;
        self.state.albums_error = None;
        self.backend
            .load_albums(source, self.state.album_sort, ALBUM_PAGE_SIZE, offset, append);
    }

    pub(super) fn open_album_detail(&mut self, album: Album) {
        let Some(source) = self.browsing_source.clone() else {
            return;
        };
        self.state.detail_album = Some(album.clone());
        self.state.detail_album_songs.clear();
        self.state.detail_album_loading = true;
        self.state.detail_album_error = None;
        self.state.navigate_to(NavView::AlbumDetail);
        self.backend.load_album_songs(source, album);
    }

    pub(super) fn load_genres(&mut self) {
        let Some(source) = self.browsing_source.clone() else {
            return;
        };
        self.state.genres_loading = true;
        self.state.genres_error = None;
        self.backend.load_genres(source);
    }

    pub(super) fn open_genre_detail(&mut self, genre: String) {
        let Some(source) = self.browsing_source.clone() else {
            return;
        };
        self.state.detail_genre = Some(genre.clone());
        self.state.detail_genre_albums.clear();
        self.state.detail_genre_songs.clear();
        self.state.detail_genre_loading = true;
        self.state.detail_genre_error = None;
        self.state.navigate_to(NavView::GenreDetail);
        self.backend.load_genre_detail(source, genre);
    }

    pub(super) fn load_folder(&mut self, folder_id: String) {
        let Some(source) = self.browsing_source.clone() else {
            return;
        };
        self.state.folder_loading = true;
        self.state.folder_error = None;
        self.backend.load_folder(source, folder_id);
    }

    pub(super) fn load_playlists(&mut self) {
        let Some(source) = self.browsing_source.clone() else {
            return;
        };
        self.state.playlists_loading = true;
        self.state.playlists_error = None;
        self.backend.load_playlists(source);
    }

    pub(super) fn open_playlist_detail(&mut self, playlist_id: String) {
        let Some(source) = self.browsing_source.clone() else {
            return;
        };
        self.state.detail_playlist = None;
        self.state.detail_playlist_loading = true;
        self.state.detail_playlist_error = None;
        self.state.navigate_to(NavView::PlaylistDetail);
        self.backend.load_playlist_detail(source, playlist_id);
    }

    pub(super) fn submit_search(&mut self) {
        let query = self.state.search_query.trim().to_string();
        if query.is_empty() {
            return;
        }
        let Some(source) = self.browsing_source.clone() else {
            self.state.search_error = Some(t!("Connect a music source first").to_string());
            return;
        };
        self.state.search_loading = true;
        self.state.search_error = None;
        self.backend.search(source, query);
    }

    // ─── 音源连接与切换 ──────────────────────────────────────────────────────────

    pub(super) fn reconnect_active_source(&mut self) {
        self.state.active_source_id = self.config.active_source.clone();
        self.state.active_source_label = active_source_label(&self.config);
        self.state.reset_browsing_library();
        self.covers.clear_failures();
        self.browsing_source = None;

        let Some(active_id) = self.config.active_source.clone() else {
            self.state.connection = ConnectionStatus::Disconnected;
            return;
        };

        match build_source(&self.config, &active_id) {
            Ok(source) => {
                self.browsing_source = Some(source.clone());
                if self.playback_source.is_none() {
                    self.playback_source = Some(source.clone());
                }
                self.state.connection = ConnectionStatus::Connecting;
                self.state.home_loading = true;
                self.backend.connect_and_load_home(source);
            }
            Err(message) => {
                self.state.connection = ConnectionStatus::Failed(message);
            }
        }
    }

    pub(super) fn switch_source(&mut self, id: SourceId) {
        if self.config.active_source.as_ref() == Some(&id) && self.browsing_source.is_some() {
            return;
        }
        if !self.config.switch_source(&id) {
            return;
        }
        self.state.server_form = ServerFormState::from_config(&self.config);
        self.persist_config();
        self.reconnect_active_source();
    }

    pub(super) fn save_and_connect_subsonic(&mut self) {
        let url = self.state.server_form.url.trim().to_string();
        let username = self.state.server_form.username.trim().to_string();
        let password = self.state.server_form.password.clone();
        if url.is_empty() || username.is_empty() {
            self.state.server_form.feedback =
                Some(t!("Enter the server address and account").to_string());
            return;
        }
        self.state.server_form.feedback = None;
        let server_id = self.config.store_active(&url, &username, &password);
        let source_id = SourceId::new(ProviderKind::OpenSubsonic, server_id);
        self.config.switch_source(&source_id);
        self.persist_config();
        self.reconnect_active_source();
    }

    pub(super) fn add_local_folder_source(&mut self) {
        let raw_path = self.state.local_folder_form.path.trim().to_string();
        if raw_path.is_empty() {
            self.state.local_folder_form.feedback =
                Some(t!("Enter a local folder path").to_string());
            return;
        }
        let path = PathBuf::from(&raw_path);
        if !path.is_dir() {
            self.state.local_folder_form.feedback = Some(format!(
                "{}: {}",
                t!("Folder does not exist"),
                path.display()
            ));
            return;
        }

        let name = if self.state.local_folder_form.name.trim().is_empty() {
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Local Music")
                .to_string()
        } else {
            self.state.local_folder_form.name.trim().to_string()
        };

        let profile_id = format!("local-{}", rand::random::<u32>());
        let source_id = SourceId::new(ProviderKind::LocalFolder, &profile_id);
        self.config.sources.push(SourceProfile::LocalFolder {
            id: profile_id,
            name,
            roots: vec![path],
        });
        self.config.sync_active_profile();
        self.config.switch_source(&source_id);
        self.state.local_folder_form.name.clear();
        self.state.local_folder_form.path.clear();
        self.state.local_folder_form.feedback = None;
        self.persist_config();
        self.reconnect_active_source();
    }

    // ─── 真实音频播放与队列控制 ──────────────────────────────────────────────────

    fn open_settings(&mut self, section: SettingsSection) {
        self.state.settings_section = section;
        self.state.settings_open = true;
        if section == SettingsSection::Playback {
            self.refresh_output_devices_and_cache();
        }
    }

    pub(super) fn refresh_output_devices_and_cache(&mut self) {
        if let Ok(devices) = crate::audio::list_output_devices() {
            self.state.output_devices = devices;
        }
        self.state.cache_usage = config::cache_usage(&self.config);
    }

    pub(super) fn play_song_next(&mut self, song: Song) {
        if self.state.queue.is_empty() {
            self.play_queue(vec![song], 0);
            return;
        }
        let insert_at = self
            .state
            .current_index
            .map(|idx| (idx + 1).min(self.state.queue.len()))
            .unwrap_or(0);
        self.state.queue.insert(insert_at, song);
    }

    pub(super) fn enqueue_song(&mut self, song: Song) {
        if self.state.queue.is_empty() {
            self.play_queue(vec![song], 0);
        } else {
            self.state.queue.push(song);
        }
    }

    pub(super) fn play_queue(&mut self, songs: Vec<Song>, index: usize) {
        if songs.is_empty() || index >= songs.len() {
            return;
        }
        self.state.queue = songs;
        self.state.current_index = Some(index);
        if self.browsing_source.is_some() {
            self.playback_source = self.browsing_source.clone();
        }
        self.start_current_track();
    }

    pub(super) fn select_queue_index(&mut self, index: usize) {
        if index >= self.state.queue.len() {
            return;
        }
        self.state.current_index = Some(index);
        self.start_current_track();
    }

    fn source_for_song(&self, song: &Song) -> Option<MusicSource> {
        if let Some(song_source) = song.source.as_ref() {
            if let Some(ref src) = self.playback_source {
                if src.id() == song_source {
                    return Some(src.clone());
                }
            }
            if let Some(ref src) = self.browsing_source {
                if src.id() == song_source {
                    return Some(src.clone());
                }
            }
            if let Ok(src) = build_source(&self.config, song_source) {
                return Some(src);
            }
        }
        self.playback_source
            .clone()
            .or_else(|| self.browsing_source.clone())
    }

    pub(super) fn start_current_track(&mut self) {
        let Some(song) = self.state.current_song().cloned() else {
            return;
        };
        let Some(source) = self.source_for_song(&song) else {
            self.state.player.resolve_error =
                Some(t!("No connected music source available for playback").to_string());
            return;
        };
        self.playback_source = Some(source.clone());
        self.state.playback_generation = self.state.playback_generation.wrapping_add(1);
        let generation = self.state.playback_generation;
        self.state.player.resolve_error = None;
        self.state.player.last_ended_handled = false;
        self.state.player.active_quality = None;

        let quality = self.config.transcoding_quality;
        if let Some(immediate) = source.try_resolve_immediate(&song, quality) {
            self.state.player.resolving = false;
            match immediate {
                Ok(resource) => {
                    self.state.player.active_quality = Some(resource.quality.clone());
                    if !self
                        .backend
                        .play_resource(&resource, &song, PlaybackStart::default())
                    {
                        self.state.player.resolve_error =
                            Some(t!("Audio output is unavailable").to_string());
                    }
                }
                Err(err) => {
                    self.state.player.resolve_error = Some(format!("{err:#}"));
                }
            }
        } else {
            self.state.player.resolving = true;
            self.backend
                .resolve_playback(generation, source, song, quality);
        }

        self.load_lyrics_for_current_track(false);
    }

    pub(super) fn load_lyrics_for_current_track(&mut self, refresh: bool) {
        let Some(song) = self.state.current_song().cloned() else {
            self.state.lyrics.clear();
            return;
        };
        let source = self.source_for_song(&song);
        let Some(media) = song.media_key().or_else(|| {
            source
                .as_ref()
                .map(|src| MediaKey::new(src.id().clone(), &song.id))
        }) else {
            self.state.lyrics.clear();
            return;
        };
        if !refresh && self.state.lyrics.media.as_ref() == Some(&media) && self.state.lyrics.document.is_some() {
            return;
        }
        let capabilities = match &self.state.connection {
            ConnectionStatus::Connected(info) => info.capabilities,
            _ => ServerCapabilities::default(),
        };
        self.state.lyrics.begin(media.clone());
        self.backend
            .load_lyrics(&self.config, song, media, source, capabilities, refresh);
    }

    pub(super) fn enter_fullscreen(&mut self, ui: &mut Ui<'_>) {
        if let WindowMode::Mini { saved_size } = self.state.window_mode {
            ui.set_always_on_top(false);
            ui.set_window_size(saved_size.0, saved_size.1);
        }
        self.state.window_mode = WindowMode::Fullscreen;
        ui.set_fullscreen(true);
    }

    pub(super) fn exit_fullscreen(&mut self, ui: &mut Ui<'_>) {
        if self.state.window_mode == WindowMode::Fullscreen {
            self.state.window_mode = WindowMode::Normal;
            ui.set_fullscreen(false);
        }
    }

    pub(super) fn toggle_fullscreen(&mut self, ui: &mut Ui<'_>) {
        if self.state.window_mode == WindowMode::Fullscreen {
            self.exit_fullscreen(ui);
        } else {
            self.enter_fullscreen(ui);
        }
    }

    pub(super) fn enter_mini_mode(&mut self, ui: &mut Ui<'_>) {
        if matches!(self.state.window_mode, WindowMode::Mini { .. }) {
            return;
        }
        if self.state.window_mode == WindowMode::Fullscreen {
            ui.set_fullscreen(false);
        }
        let saved_size = ui.window_size();
        self.state.window_mode = WindowMode::Mini { saved_size };
        ui.set_window_maximized(false);
        ui.set_window_size(368, 148);
        ui.set_always_on_top(true);
    }

    pub(super) fn exit_mini_mode(&mut self, ui: &mut Ui<'_>) {
        if let WindowMode::Mini { saved_size } = self.state.window_mode {
            self.state.window_mode = WindowMode::Normal;
            ui.set_always_on_top(false);
            ui.set_window_size(saved_size.0.max(MIN_WINDOW_WIDTH), saved_size.1.max(MIN_WINDOW_HEIGHT));
        }
    }

    pub(super) fn toggle_overlay_lyrics(&mut self, ui: &mut Ui<'_>) {
        let win = overlay_lyrics_window();
        if ui.is_window_open(win) {
            self.state.player.desktop_lyrics_open = false;
        } else {
            self.state.player.desktop_lyrics_open = true;
            ui.open_window(win, overlay_lyrics_window_options());
        }
    }

    pub(super) fn toggle_playback(&mut self) {
        if self.state.player.playback.active {
            if self.state.player.playback.paused {
                self.backend.resume();
            } else {
                self.backend.pause();
            }
            return;
        }
        if self.state.current_index.is_some() {
            self.start_current_track();
        }
    }

    pub(super) fn skip_next(&mut self) {
        if let Some(next) = self.state.next_index() {
            self.select_queue_index(next);
        } else if !self.state.queue.is_empty() {
            self.select_queue_index(0);
        }
    }

    pub(super) fn skip_previous(&mut self) {
        if self.state.current_position_secs() > 3.0 && self.state.player.playback.active {
            self.seek_to(0.0);
            return;
        }
        if let Some(prev) = self.state.prev_index() {
            self.select_queue_index(prev);
        }
    }

    pub(super) fn seek_to(&mut self, secs: f32) {
        let dur = self.state.current_duration_secs();
        let target = if dur > 0.0 {
            secs.clamp(0.0, dur)
        } else {
            secs.max(0.0)
        };
        self.backend.seek(Duration::from_secs_f32(target));
    }

    pub(super) fn set_volume(&mut self, volume: f32) {
        let vol = self.state.set_volume(volume);
        self.backend.set_volume(vol);
        self.persist_config();
    }

    pub(super) fn toggle_mute(&mut self) {
        let vol = self.state.toggle_mute();
        self.backend.set_volume(vol);
        self.persist_config();
    }

    pub(super) fn toggle_favorite_item(&mut self, kind: FavoriteKind, id: &str) {
        let key = FavoriteKey::new(kind, id);
        let next_starred = !self.state.starred_keys.contains(&key);
        if next_starred {
            self.state.starred_keys.insert(key.clone());
        } else {
            self.state.starred_keys.remove(&key);
        }
        if let Some(source) = self.browsing_source.clone().or_else(|| self.playback_source.clone()) {
            self.backend.set_favorite(source, key, next_starred);
        }
    }

    pub(super) fn toggle_current_favorite(&mut self) {
        let Some(song) = self.state.current_song().cloned() else {
            return;
        };
        let key = FavoriteKey::new(FavoriteKind::Song, &song.id);
        let next_starred = !self.state.starred_keys.contains(&key);
        if next_starred {
            self.state.starred_keys.insert(key.clone());
        } else {
            self.state.starred_keys.remove(&key);
        }
        if let Some(source) = self.source_for_song(&song) {
            self.backend.set_favorite(source, key, next_starred);
        }
    }

    // ─── 后台事件消费 ────────────────────────────────────────────────────────────

    fn drain_backend_events(&mut self) {
        for event in self.backend.drain_events() {
            match event {
                BackendEvent::Connected { source_id, result } => {
                    if self.state.active_source_id.as_ref() != Some(&source_id) {
                        continue;
                    }
                    match result {
                        Ok(info) => {
                            self.state.connection = ConnectionStatus::Connected(info);
                            // 如果用户已切到非首页视图，连上后补加载当前页
                            let current = self.state.view;
                            self.ensure_view_loaded(current);
                        }
                        Err(err) => {
                            self.state.home_loading = false;
                            self.state.connection = ConnectionStatus::Failed(err);
                        }
                    }
                }
                BackendEvent::HomeLoaded {
                    source_id,
                    recent_albums,
                    frequent_albums,
                    newest_albums,
                    random_albums,
                    favorites,
                    playlists,
                } => {
                    if self.state.active_source_id.as_ref() != Some(&source_id) {
                        continue;
                    }
                    self.state.home_loading = false;
                    self.state.recent_albums = recent_albums;
                    self.state.frequent_albums = frequent_albums;
                    self.state.newest_albums = newest_albums;
                    self.state.random_albums = random_albums;
                    if let Some(fav) = favorites {
                        self.state.apply_favorites(fav);
                    }
                    if let Some(pls) = playlists {
                        self.state.playlists = pls;
                        self.state.playlists_loaded = true;
                        self.state.playlists_loading = false;
                    }
                }
                BackendEvent::FavoritesLoaded { source_id, result } => {
                    if self.state.active_source_id.as_ref() != Some(&source_id) {
                        continue;
                    }
                    self.state.favorites_loading = false;
                    if let Ok(fav) = result {
                        self.state.apply_favorites(fav);
                    }
                }
                BackendEvent::ArtistsLoaded { source_id, result } => {
                    if self.state.active_source_id.as_ref() != Some(&source_id) {
                        continue;
                    }
                    self.state.artists_loading = false;
                    match result {
                        Ok(list) => {
                            self.state.artists = list;
                            self.state.artists_loaded = true;
                            self.state.artists_error = None;
                        }
                        Err(err) => self.state.artists_error = Some(err),
                    }
                }
                BackendEvent::ArtistDetailLoaded {
                    source_id,
                    artist,
                    albums,
                    top_songs,
                } => {
                    if self.state.active_source_id.as_ref() != Some(&source_id) {
                        continue;
                    }
                    if self
                        .state
                        .detail_artist
                        .as_ref()
                        .is_none_or(|a| a.id != artist.id)
                    {
                        continue;
                    }
                    self.state.detail_artist_loading = false;
                    match albums {
                        Ok(list) => self.state.detail_artist_albums = list,
                        Err(err) => self.state.detail_artist_error = Some(err),
                    }
                    if let Ok(songs) = top_songs {
                        self.state.detail_artist_songs = songs;
                    }
                }
                BackendEvent::AlbumsLoaded {
                    source_id,
                    sort,
                    append,
                    result,
                } => {
                    if self.state.active_source_id.as_ref() != Some(&source_id)
                        || self.state.album_sort != sort
                    {
                        continue;
                    }
                    self.state.albums_loading = false;
                    match result {
                        Ok(page) => {
                            if page.len() < ALBUM_PAGE_SIZE as usize {
                                self.state.albums_exhausted = true;
                            }
                            if append {
                                self.state.albums.extend(page);
                            } else {
                                self.state.albums = page;
                            }
                            self.state.albums_loaded = true;
                            self.state.albums_error = None;
                        }
                        Err(err) => self.state.albums_error = Some(err),
                    }
                }
                BackendEvent::AlbumSongsLoaded {
                    source_id,
                    album,
                    result,
                } => {
                    if self.state.active_source_id.as_ref() != Some(&source_id) {
                        continue;
                    }
                    if self
                        .state
                        .detail_album
                        .as_ref()
                        .is_none_or(|a| a.id != album.id)
                    {
                        continue;
                    }
                    self.state.detail_album_loading = false;
                    match result {
                        Ok(songs) => {
                            self.state.detail_album_songs = songs;
                            self.state.detail_album_error = None;
                        }
                        Err(err) => self.state.detail_album_error = Some(err),
                    }
                }
                BackendEvent::GenresLoaded { source_id, result } => {
                    if self.state.active_source_id.as_ref() != Some(&source_id) {
                        continue;
                    }
                    self.state.genres_loading = false;
                    match result {
                        Ok(list) => {
                            self.state.genres = list;
                            self.state.genres_loaded = true;
                            self.state.genres_error = None;
                        }
                        Err(err) => self.state.genres_error = Some(err),
                    }
                }
                BackendEvent::GenreDetailLoaded {
                    source_id,
                    genre,
                    albums,
                    songs,
                } => {
                    if self.state.active_source_id.as_ref() != Some(&source_id)
                        || self.state.detail_genre.as_deref() != Some(genre.as_str())
                    {
                        continue;
                    }
                    self.state.detail_genre_loading = false;
                    match albums {
                        Ok(list) => self.state.detail_genre_albums = list,
                        Err(err) => self.state.detail_genre_error = Some(err),
                    }
                    if let Ok(list) = songs {
                        self.state.detail_genre_songs = list;
                    }
                }
                BackendEvent::FolderLoaded { source_id, result } => {
                    if self.state.active_source_id.as_ref() != Some(&source_id) {
                        continue;
                    }
                    self.state.folder_loading = false;
                    match result {
                        Ok(listing) => {
                            self.state.folder_listing = listing;
                            self.state.folder_loaded = true;
                            self.state.folder_error = None;
                        }
                        Err(err) => self.state.folder_error = Some(err),
                    }
                }
                BackendEvent::PlaylistsLoaded { source_id, result } => {
                    if self.state.active_source_id.as_ref() != Some(&source_id) {
                        continue;
                    }
                    self.state.playlists_loading = false;
                    match result {
                        Ok(list) => {
                            self.state.playlists = list;
                            self.state.playlists_loaded = true;
                            self.state.playlists_error = None;
                        }
                        Err(err) => self.state.playlists_error = Some(err),
                    }
                }
                BackendEvent::PlaylistDetailLoaded { source_id, result } => {
                    if self.state.active_source_id.as_ref() != Some(&source_id) {
                        continue;
                    }
                    self.state.detail_playlist_loading = false;
                    match result {
                        Ok(details) => {
                            self.state.detail_playlist = Some(details);
                            self.state.detail_playlist_error = None;
                        }
                        Err(err) => self.state.detail_playlist_error = Some(err),
                    }
                }
                BackendEvent::SearchLoaded {
                    source_id,
                    query,
                    result,
                } => {
                    if self.state.active_source_id.as_ref() != Some(&source_id)
                        || self.state.search_query.trim() != query
                    {
                        continue;
                    }
                    self.state.search_loading = false;
                    match result {
                        Ok(res) => {
                            self.state.search_results = Some(res);
                            self.state.search_error = None;
                        }
                        Err(err) => self.state.search_error = Some(err),
                    }
                }
                BackendEvent::CoverLoaded { key, asset } => {
                    self.covers.finish(key, asset);
                }
                BackendEvent::LyricsProgress { media, status } => {
                    if self.state.lyrics.media.as_ref() == Some(&media) {
                        self.state.lyrics.status = status;
                    }
                }
                BackendEvent::LyricsLoaded {
                    media,
                    document,
                    status,
                } => {
                    if self.state.lyrics.media.as_ref() == Some(&media) {
                        self.state.lyrics.loading = false;
                        self.state.lyrics.status = status;
                        self.state.lyrics.offset_ms =
                            document.as_ref().map(|d| d.offset_ms).unwrap_or(0);
                        self.state.lyrics.document = document;
                        self.state.lyrics.last_scrolled_line = None;
                    }
                }
                BackendEvent::PlaybackResolved {
                    generation,
                    song,
                    result,
                } => {
                    if generation != self.state.playback_generation {
                        continue;
                    }
                    self.state.player.resolving = false;
                    match result {
                        Ok(resource) => {
                            self.state.player.active_quality = Some(resource.quality.clone());
                            if !self
                                .backend
                                .play_resource(&resource, &song, PlaybackStart::default())
                            {
                                self.state.player.resolve_error =
                                    Some(t!("Audio output is unavailable").to_string());
                            }
                        }
                        Err(err) => {
                            self.state.player.resolve_error = Some(err);
                        }
                    }
                }
                BackendEvent::FavoriteUpdated {
                    key,
                    starred,
                    result,
                } => {
                    if result.is_err() {
                        if starred {
                            self.state.starred_keys.remove(&key);
                        } else {
                            self.state.starred_keys.insert(key);
                        }
                    }
                }
            }
        }
    }

    fn sync_audio_state(&mut self, ui: &mut Ui<'_>) {
        let playback = self.backend.playback_state();
        let ended = playback.ended;
        let should_poll = (playback.active && !playback.paused)
            || playback.stall.is_some()
            || self.state.player.resolving
            || self.state.connection.is_connecting();
        self.state.player.playback = playback;

        if ended && !self.state.player.last_ended_handled {
            self.state.player.last_ended_handled = true;
            match self.state.player.repeat {
                RepeatMode::One => self.start_current_track(),
                RepeatMode::All | RepeatMode::Off => {
                    if let Some(next) = self.state.next_index() {
                        self.select_queue_index(next);
                    }
                }
            }
        } else if !ended {
            self.state.player.last_ended_handled = false;
        }

        if should_poll {
            ui.request_repaint_after(PLAYBACK_POLL_INTERVAL);
        }
    }

    fn handle_shortcuts(&mut self, ui: &mut Ui<'_>) {
        if ui.key_pressed(Key::Space) {
            self.toggle_playback();
        }
        if ui.key_pressed(Key::F11) {
            self.toggle_fullscreen(ui);
        }
        if ui.shortcut_pressed(Shortcut::new(Key::Left).alt()) {
            self.state.go_back();
        }
        if ui.shortcut_pressed(Shortcut::new(Key::Right).alt()) {
            self.state.go_forward();
        }
        if ui.shortcut_pressed(Shortcut::command('f')) {
            if self.state.window_mode == WindowMode::Fullscreen {
                self.exit_fullscreen(ui);
            }
            self.navigate_to(NavView::Search);
        }
        if ui.key_pressed(Key::Escape) {
            if self.state.window_mode == WindowMode::Fullscreen {
                self.exit_fullscreen(ui);
            } else if self.state.settings_open {
                self.state.settings_open = false;
            } else if self.state.queue_drawer_open {
                self.state.queue_drawer_open = false;
            } else if self.state.view == NavView::NowPlaying {
                self.state.leave_now_playing();
            }
        }
    }

    fn update_window_title(&self, ui: &mut Ui<'_>) {
        if let Some(song) = self.state.current_song() {
            if self.state.is_playing() {
                ui.set_title(format_args!(
                    "{} — {} · Navidrome Client",
                    song.title, song.artist
                ));
                return;
            }
        }
        ui.set_title(t!("Navidrome Client"));
    }
}

impl App for CpuiNavidromeApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if !self.waker_installed {
            self.waker_installed = true;
            self.backend.set_waker(ui.waker());
        }

        if self.appearance_dirty {
            self.appearance_dirty = false;
            ui.set_appearance(to_cpui_appearance(self.state.theme_preference));
        }

        self.drain_backend_events();
        self.sync_audio_state(ui);

        let palette = theme::palette_for(ui.theme().is_dark());

        // 独立桌面悬浮歌词窗口
        if ui.window() == overlay_lyrics_window() {
            if !self.state.player.desktop_lyrics_open {
                ui.close_window();
                return;
            }
            self.render_overlay_lyrics_window(ui, &palette);
            return;
        }

        // 同步桌面歌词窗口打开状态（若由系统关闭则同步回 false）
        let overlay_open = ui.is_window_open(overlay_lyrics_window());
        let was_open = ui.local("overlay_lyrics_was_open", || false);
        if was_open && !overlay_open {
            self.state.player.desktop_lyrics_open = false;
        }
        ui.local_mut("overlay_lyrics_was_open", || false, |flag| {
            *flag = overlay_open;
        });

        self.handle_shortcuts(ui);
        self.update_window_title(ui);

        let (window_width, _) = ui.window_size();
        match self.state.window_mode {
            WindowMode::Fullscreen => {
                self.render_fullscreen_window(ui, &palette, window_width);
                return;
            }
            WindowMode::Mini { .. } => {
                self.render_mini_window(ui, &palette);
                return;
            }
            WindowMode::Normal => {}
        }

        let maximized = ui.window_maximized();
        let layout = shell::ShellLayout::compute(window_width, self.state.sidebar_collapsed);
        let is_now_playing = self.state.view == NavView::NowPlaying;
        let cover_palette = self.current_cover_palette();
        let stage_bg = if is_now_playing {
            let is_dark = ui.theme().is_dark();
            ambient_page_color(palette.page, cover_palette, is_dark)
        } else {
            palette.page
        };

        ui.column()
            .fill()
            .bg(stage_bg)
            .when(!maximized, |c| c.border(1, palette.border))
            .children(|ui| {
                self.render_top_bar(ui, &palette, &layout, stage_bg);
                // 使用 Stack 让半透明播放控制条真正悬浮在主内容与侧边栏上方，滚动内容从其下方透出
                ui.stack().fill().children(|ui| {
                    if is_now_playing {
                        ui.row().fill().children(|ui| {
                            self.render_main_content(ui, &palette, &layout);
                            if self.state.queue_drawer_open {
                                ui.column()
                                    .w(1)
                                    .h_fill()
                                    .bg(palette.border.alpha(0.55));
                                self.render_queue_drawer(ui, &palette, &layout);
                            }
                        });
                    } else {
                        ui.row().fill().children(|ui| {
                            self.render_sidebar(ui, &palette, &layout);
                            ui.column()
                                .w(1)
                                .h_fill()
                                .bg(palette.border.alpha(0.65));
                            self.render_main_content(ui, &palette, &layout);
                            if self.state.queue_drawer_open {
                                ui.column()
                                    .w(1)
                                    .h_fill()
                                    .bg(palette.border.alpha(0.65));
                                self.render_queue_drawer(ui, &palette, &layout);
                            }
                        });
                    }
                    if self.state.settings_open {
                        self.render_settings_overlay(ui, &palette, &layout);
                    }
                    self.render_player_bar(
                        ui,
                        &palette,
                        &layout,
                        window_width,
                        cover_palette.map(|(p, _)| p),
                    );
                });
                self.render_song_info_dialog(ui, &palette);
            });
    }

    fn paint(&mut self, tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        if tag == PAINT_VINYL_TURNTABLE {
            self.turntable.paint(frame, rect);
        }
    }

    fn close_requested(&mut self, window: Window) -> bool {
        if window == overlay_lyrics_window() {
            self.state.player.desktop_lyrics_open = false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use cpui::{Context, Offscreen};

    use super::state::NavView;
    use super::theme::app_themes;
    use super::*;

    fn sample_song(id: &str, title: &str) -> Song {
        Song {
            id: id.into(),
            title: title.into(),
            artist: "Test Artist".into(),
            album: "Test Album".into(),
            duration: Some(210),
            suffix: Some("flac".into()),
            bit_rate: Some(980),
            ..Default::default()
        }
    }

    fn sample_album(id: &str, name: &str) -> Album {
        Album {
            id: id.into(),
            name: name.into(),
            artist: "Test Artist".into(),
            artist_id: Some("art-1".into()),
            year: Some(2025),
            song_count: Some(10),
            duration: Some(2400),
            ..Default::default()
        }
    }

    #[test]
    fn shell_and_player_bar_render_offscreen_in_light_and_dark() {
        let (light, dark) = app_themes();

        for (theme, width, height) in [
            (light, 1280.0, 820.0),
            (dark, 1280.0, 820.0),
            (light, 800.0, 600.0),
        ] {
            let mut app = CpuiNavidromeApp::from_config(Config::default());
            app.state.queue = vec![sample_song("1", "Track One"), sample_song("2", "Track Two")];
            app.state.current_index = Some(0);
            let mut target = Offscreen::new(width, height, 1.0).expect("offscreen renderer");
            let mut ctx = Context::new(theme);
            let output = ctx.frame(&mut target, &mut app);
            assert!(output.drawn, "first frame should draw");
            assert_eq!(target.snapshot().width, width as u32);
            assert_eq!(target.snapshot().height, height as u32);
        }
    }

    #[test]
    fn all_library_and_detail_views_render_cleanly_offscreen() {
        let (light, _) = app_themes();
        let mut app = CpuiNavidromeApp::from_config(Config::default());
        app.state.newest_albums = vec![sample_album("alb-1", "Warm Stone")];
        app.state.albums = vec![sample_album("alb-1", "Warm Stone")];
        app.state.artists = vec![Artist {
            id: "art-1".into(),
            name: "Test Artist".into(),
            album_count: Some(3),
            cover_art: None,
        }];
        app.state.detail_album = Some(sample_album("alb-1", "Warm Stone"));
        app.state.detail_album_songs = vec![sample_song("1", "Opening")];
        app.state.detail_artist = Some(app.state.artists[0].clone());
        app.state.detail_artist_albums = vec![sample_album("alb-1", "Warm Stone")];
        app.state.detail_artist_songs = vec![sample_song("1", "Opening")];
        app.state.detail_genre = Some("Jazz".into());
        app.state.genres = vec![crate::models::Genre {
            value: "Jazz".into(),
            song_count: Some(42),
            album_count: Some(5),
        }];

        let mut target = Offscreen::new(1280.0, 820.0, 1.0).expect("offscreen renderer");
        let mut ctx = Context::new(light);

        for view in [
            NavView::Home,
            NavView::Favorites,
            NavView::Artists,
            NavView::ArtistDetail,
            NavView::Albums,
            NavView::AlbumDetail,
            NavView::Genres,
            NavView::GenreDetail,
            NavView::Folders,
            NavView::Playlists,
            NavView::Search,
            NavView::NowPlaying,
        ] {
            app.state.view = view;
            let _ = ctx.frame(&mut target, &mut app);
        }
    }

    #[test]
    fn navigation_history_and_queue_controls_work() {
        let mut app = CpuiNavidromeApp::from_config(Config::default());
        assert_eq!(app.state.view, NavView::Home);
        assert!(!app.state.can_go_back());

        app.state.navigate_to(NavView::Albums);
        assert_eq!(app.state.view, NavView::Albums);
        assert!(app.state.can_go_back());
        assert!(!app.state.can_go_forward());

        assert!(app.state.go_back());
        assert_eq!(app.state.view, NavView::Home);
        assert!(app.state.can_go_forward());

        assert!(app.state.go_forward());
        assert_eq!(app.state.view, NavView::Albums);

        app.state.queue = vec![sample_song("1", "A"), sample_song("2", "B")];
        app.state.current_index = Some(0);
        assert_eq!(app.state.next_index(), Some(1));
        assert_eq!(app.state.prev_index(), Some(1));

        app.state.cycle_repeat();
        assert_eq!(app.state.player.repeat, RepeatMode::All);
        app.state.cycle_repeat();
        assert_eq!(app.state.player.repeat, RepeatMode::One);
        app.state.cycle_repeat();
        assert_eq!(app.state.player.repeat, RepeatMode::Off);
    }

    #[test]
    fn embedded_window_icon_and_default_cover_decode() {
        let icon = load_window_icon().expect("embedded app-icon.png should decode");
        assert_eq!(icon.size(), (WINDOW_ICON_EDGE, WINDOW_ICON_EDGE));
        let app = CpuiNavidromeApp::from_config(Config::default());
        assert!(app.default_cover_bitmap().is_some());
    }

    #[test]
    fn now_playing_lyrics_fullscreen_and_mini_modes_render_cleanly() {
        let (light, dark) = app_themes();
        let mut app = CpuiNavidromeApp::from_config(Config::default());
        app.state.queue = vec![sample_song("1", "Midnight Vinyl")];
        app.state.current_index = Some(0);
        app.state.lyrics.document = Some(crate::lyrics::Document::native(crate::models::Lyrics {
            display_artist: Some("Test Artist".into()),
            display_title: Some("Midnight Vinyl".into()),
            lines: vec![
                crate::models::LyricLine {
                    start_ms: Some(0),
                    end_ms: Some(15_000),
                    text: "First synced lyric line".into(),
                    translation: Some("第一句同步歌词翻译".into()),
                    word_timing: Some(crate::models::WordTimedLine {
                        text: "First synced lyric line".into(),
                        start_ms: 0,
                        end_ms: Some(15_000),
                        segments: vec![
                            crate::models::LyricSegment {
                                text_range: 0..5,
                                start_ms: 0,
                                end_ms: Some(3_000),
                            },
                            crate::models::LyricSegment {
                                text_range: 6..12,
                                start_ms: 3_000,
                                end_ms: Some(7_000),
                            },
                            crate::models::LyricSegment {
                                text_range: 13..23,
                                start_ms: 7_000,
                                end_ms: Some(15_000),
                            },
                        ],
                    }),
                },
                crate::models::LyricLine {
                    start_ms: Some(15_000),
                    end_ms: Some(30_000),
                    text: "Second synced lyric line".into(),
                    translation: None,
                    word_timing: None,
                },
            ],
        }));

        let mut target = Offscreen::new(1280.0, 820.0, 1.0).expect("offscreen renderer");
        let mut ctx = Context::new(dark);

        app.state.view = NavView::NowPlaying;
        app.state.window_mode = WindowMode::Normal;
        assert!(ctx.frame(&mut target, &mut app).drawn);

        app.state.window_mode = WindowMode::Fullscreen;
        let _ = ctx.frame(&mut target, &mut app);

        let mut mini_target = Offscreen::new(368.0, 148.0, 1.0).expect("mini offscreen");
        let mut mini_ctx = Context::new(light);
        app.state.window_mode = WindowMode::Mini {
            saved_size: (1280.0, 820.0),
        };
        assert!(mini_ctx.frame(&mut mini_target, &mut app).drawn);
    }

    #[test]
    fn settings_overlay_all_sections_and_song_list_sort_render_cleanly() {
        let (light, _) = app_themes();
        let mut app = CpuiNavidromeApp::from_config(Config::default());
        app.state.settings_open = true;

        let mut target = Offscreen::new(1280.0, 820.0, 1.0).expect("offscreen renderer");
        let mut ctx = Context::new(light);

        for section in SettingsSection::ALL {
            app.state.settings_section = section;
            let _ = ctx.frame(&mut target, &mut app);
        }

        // 测试歌曲列表列排序与队列插入逻辑
        app.state.toggle_song_sort(state::SongSortColumn::Title);
        assert_eq!(
            app.state.song_sort,
            Some((state::SongSortColumn::Title, state::SongSortOrder::Asc))
        );
        app.state.toggle_song_sort(state::SongSortColumn::Title);
        assert_eq!(
            app.state.song_sort,
            Some((state::SongSortColumn::Title, state::SongSortOrder::Desc))
        );
        app.state.toggle_song_sort(state::SongSortColumn::Title);
        assert_eq!(app.state.song_sort, None);
    }
}
