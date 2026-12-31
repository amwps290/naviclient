use prelude::*;

#[cfg(test)]
mod tests;

pub(in crate::app) mod prelude;

mod bilibili;
pub(crate) mod covers;
mod desktop;
mod home;
mod import;
mod insights;
mod library;
mod offline;
mod playback;
mod player;
mod playlists;
mod queue;
mod recommendations;
mod search;
mod server;
pub(crate) mod settings;
mod shell;
mod shortcuts;
mod songs;
mod sound;
mod style;
mod widgets;

pub(crate) use covers::state::CoverRequest;
pub(crate) use desktop::mini_frame::init_ui;
pub(crate) use home::albums::HomeAlbumSection;
pub(crate) use library::favorites::FavoriteChange;
pub(crate) use library::paged_collection::PageRequest;
pub(crate) use library::playback::LibraryPlaybackRequest;
pub(crate) use library::requests::LibraryRequest;
pub(crate) use playback::resolution_state::PlaybackResolveRequest;
pub(crate) use playlists::search_index::PlaylistSearchIndex;
pub(crate) use playlists::search_state::PlaylistSearchRequest;
pub(crate) use recommendations::auto_continue_state::AutoContinueRequest;
pub(crate) use recommendations::daily_mix_state::DailyMixRequest;
pub(crate) use recommendations::radio_state::RadioRequest;
pub(crate) use style::theme::apply_app_theme;

pub struct NavidromeApp {
    logs: settings::logs::LogViewer,
    lyrics_cache: crate::lyrics::cache::LyricsCache,
    lyrics_gate: HashMap<crate::lyrics::provider::ProviderId, crate::lyrics::lrclib::RequestGate>,
    lyrics_client: Option<(
        crate::models::network::NetworkRoute,
        Vec<crate::lyrics::online::Provider>,
    )>,
    lyrics_ui: player::lyrics_search::LyricsUi,
    bilibili_accounts: HashMap<crate::source::SourceId, settings::bilibili_state::AccountStatus>,
    proxy_url_input: Entity<InputState>,
    proxy_name_input: Entity<InputState>,
    local_folder_name_input: Entity<InputState>,
    local_folder_path_input: Entity<InputState>,
    webdav_name_input: Entity<InputState>,
    webdav_url_input: Entity<InputState>,
    webdav_root_input: Entity<InputState>,
    webdav_username_input: Entity<InputState>,
    webdav_password_input: Entity<InputState>,
    runtime: Runtime,
    api: Option<MusicSource>,
    /// Browsing requests use `api`; transport and reporting retain this handle.
    playback_source: Option<MusicSource>,
    playback_server: Option<ServerInfo>,
    config: Config,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    audio: AudioHandle,
    preload: PreloadState,
    start_resolution: playback::resolution_state::ResolutionState<playback::start::UnresolvedStart>,
    preload_resolution:
        playback::resolution_state::ResolutionState<playback::resolution::PreloadPlan>,
    media_session: MediaSession,
    global_shortcuts: GlobalShortcutManager,
    default_cover: Arc<GpuiImage>,
    default_cover_thumbnails: std::rc::Rc<RefCell<covers::default_image::DefaultCoverThumbnails>>,
    cover_thumbnails: std::rc::Rc<RefCell<covers::thumbnails::CoverThumbnails>>,
    vinyl_cover: VinylCover,
    turntable: covers::turntable::Turntable,
    ambient_palette: style::cover_tint::AmbientPaletteTransition,
    state: AppState,
    playlist_ui: PlaylistUi,
    favorite_ui: bilibili::favorite_state::FavoriteUi,
    favorite_writes: Arc<std::sync::atomic::AtomicUsize>,
    /// Tracks the most recently starred item so only a freshly tapped heart pops.
    recent_favorite_pop: Option<(FavoriteKey, std::time::Instant, u64)>,
    favorite_pop_revision: u64,
    import_ui: ImportUi,
    search_input: Entity<InputState>,
    reset_search_input: bool,
    settings_search_input: Entity<InputState>,
    settings_focus: shell::overlays::OverlayFocus,
    drawer_focus: shell::overlays::OverlayFocus,
    bilibili_folder_search: Entity<InputState>,
    bilibili_search_input: Entity<InputState>,
    bilibili_parts_scroll: UniformListScrollHandle,
    playlist_search_input: Entity<InputState>,
    playlist_list_focus: gpui_kit::FocusHandle,
    server_input: Entity<InputState>,
    username_input: Entity<InputState>,
    password_input: Entity<InputState>,
    /// 当前服务器的显示名输入框（可选）。
    name_input: Entity<InputState>,
    playback_slider: Entity<SliderState>,
    seek_preview: player::seek::SeekPreview,
    volume_slider: Entity<SliderState>,
    /// Volume interactions survive library/server state resets.
    volume: VolumeState,
    lyrics_scroll_handle: ScrollHandle,
    content_scroll_handle: ScrollHandle,
    /// 设置卡片内容区的滚动句柄。
    settings_scroll: ScrollHandle,
    /// 每个歌曲列表作用域的 uniform_list 滚动句柄：视口虚拟化 + 按需预取封面。
    song_list_scrolls: RefCell<HashMap<SongScope, UniformListScrollHandle>>,
    /// 专辑/艺术家网格的虚拟列表滚动句柄（按来源隔离）。
    album_grid_scrolls: RefCell<HashMap<AlbumGridSource, UniformListScrollHandle>>,
    artist_grid_scrolls: RefCell<HashMap<ArtistGridSource, UniformListScrollHandle>>,
    /// 详情页顶部大封面是否因向下滚动而收起为紧凑吸顶栏（按作用域记录以带滞回防抖）。
    detail_hero_collapsed: RefCell<HashMap<SongScope, bool>>,
    /// 待发出的 Toast 通知：错误站点大多拿不到 Window，先入队，
    /// 由 UI 循环统一用 window.push_notification 冲刷。
    pending_notifications: Vec<(NotificationType, SharedString)>,
    cover_slots: Arc<tokio::sync::Semaphore>,
    folder_cover_slots: Arc<tokio::sync::Semaphore>,
    offline_slots: Arc<tokio::sync::Semaphore>,
    offline_store: crate::offline::OfflineStore,
    offline_outbox: crate::offline::OfflineOutbox,
    local_playlists: crate::local_playlists::LocalPlaylistStore,
    local_playlist_ui: playlists::local::LocalPlaylistUi,
    listening_log: crate::listening_stats::ListeningLog,
    /// 渲染时发现"该显示但缓存里没有"的封面，由轮询统一补拉。
    /// 渲染只能读缓存，没有这一层，被大列表挤出缓存的封面永远不会回来。
    /// key -> 是否需要同时提取调色板（调色板只在前台用途才补提）。
    cover_demand: RefCell<HashMap<crate::source::MediaKey, bool>>,
    /// 本帧实际绘制出来的封面。轮询取走后转成淘汰保护集。
    cover_visible: RefCell<Option<HashSet<crate::source::MediaKey>>>,
    /// Retention and pending texture/asset releases survive server state resets.
    cover_textures: RefCell<CoverTextures>,
    text_width_cache: RefCell<TextWidthCache>,
    tray_rx: Receiver<TrayCommand>,
    /// 切歌系统通知发送器（同 ID 替换防堆积）。
    track_notifier: notify::TrackNotifier,
    /// Track notification and tray deduplication survive library state resets.
    desktop: DesktopState,
    session_shutdown: desktop::session_shutdown::SessionShutdownMonitor,
    main_hwnd: Option<isize>,
    /// Repeated-key suppression survives library/server state resets.
    shortcut_repeat: ShortcutRepeatGuard,
    session: SessionState,
    server_cache_writer: config::ServerCacheWriter,
    /// 播放因网络/服务端问题中断后的自动重连计划。
    reconnect: PlaybackReconnect,
    _subscriptions: Vec<Subscription>,
    mini_window: MiniWindowState,
    overlay_lyrics: player::overlay_lyrics::OverlayLyricsState,
    fullscreen: player::fullscreen::window::FullscreenUi,
    /// 均衡器前级增益与 10 段滑杆状态。
    eq_preamp_slider: Entity<SliderState>,
    eq_sliders: Vec<Entity<SliderState>>,
    eq_preset_name_input: Entity<InputState>,
    /// Equalizer edits and persistence survive library/server state resets.
    equalizer: EqualizerState,
    /// Consecutive 404/not-found skips in the current queue pass.
    consecutive_missing_skips: u8,
    /// 最近一次中途落库响度时的 `(occurrence_id, measured_blocks)`，用于节流写盘。
    loudness_checkpoint: Option<(crate::models::PlaybackId, u32)>,
    /// 专辑与流派分页请求编号；切服务器时保留以隔离迟到响应。
    album_page_requests: PageRequests,
    /// 媒体库请求编号；切服务器时保留以隔离迟到响应。
    library_requests: LibraryRequests,
    /// 删除确认目标独立保存，不随服务器和页面状态重建而丢失。
    server_removal: ServerRemovalState,
}

impl NavidromeApp {
    fn spawn_future<F>(&self, future: F)
    where
        F: std::future::Future<Output = ()> + Send + 'static,
    {
        self.runtime.spawn(future);
    }

    /// 弹出错误 Toast。错误发生处通常没有 Window（后台消息、设置回写等），
    /// 因此先入队，由 UI 循环用 window.push_notification 发出。
    fn notify_error(&mut self, message: impl Into<SharedString>) {
        self.pending_notifications
            .push((NotificationType::Error, message.into()));
    }

    fn notify_warning(&mut self, message: impl Into<SharedString>) {
        self.pending_notifications
            .push((NotificationType::Warning, message.into()));
    }

    fn notify_success(&mut self, message: impl Into<SharedString>) {
        self.pending_notifications
            .push((NotificationType::Success, message.into()));
    }

    /// 记录 hover 中的列表项 id，供 hover 时浮现的交互元素使用。
    fn set_hovered(&mut self, id: &str, hovering: bool, cx: &mut Context<Self>) {
        if hovering && self.state.hovered_item.as_deref() != Some(id) {
            self.state.hovered_item = Some(id.to_string());
            cx.notify();
        } else if !hovering && self.state.hovered_item.as_deref() == Some(id) {
            self.state.hovered_item = None;
            cx.notify();
        }
    }
}
