//! 主界面壳层：自绘标题栏、可折叠侧边栏、主内容路由、音乐源面板与右侧队列抽屉。

use cpui::{Bitmap, Color, CursorIcon, IconName as CpuiIcon, Response, Sizing, Ui, Widget};
use rust_i18n::t;

use crate::models::ThemePreference;

use super::covers::render_cover_art;
use super::state::{format_time, ConnectionStatus, NavView, SettingsSection};
use super::theme::{metrics, AppPalette};
use super::CpuiNavidromeApp;

#[derive(Clone, Copy, Debug)]
pub(super) struct ShellLayout {
    pub(super) compact: bool,
    pub(super) sidebar_collapsed: bool,
    pub(super) auto_collapsed: bool,
    pub(super) sidebar_width: f32,
    pub(super) queue_drawer_width: f32,
    pub(super) player_margin: f32,
    pub(super) player_height: f32,
    pub(super) page_padding: f32,
}

impl ShellLayout {
    /// 底部悬浮半透明播放控制条占用的安全留白高度，避免滚动到底时最后一行被遮挡。
    pub(super) fn player_clearance(&self) -> f32 {
        self.player_height + self.player_margin * 2.0 + 4.0
    }

    pub(super) fn compute(window_width: f32, sidebar_pref_collapsed: bool) -> Self {
        let compact = window_width > 0.0 && window_width < metrics::COMPACT_BREAKPOINT;
        let sidebar_collapsed = sidebar_pref_collapsed || compact;
        Self {
            compact,
            sidebar_collapsed,
            auto_collapsed: compact,
            sidebar_width: if sidebar_collapsed {
                metrics::SIDEBAR_COLLAPSED_WIDTH
            } else {
                metrics::SIDEBAR_WIDTH
            },
            queue_drawer_width: if compact {
                metrics::QUEUE_DRAWER_COMPACT_WIDTH
            } else {
                metrics::QUEUE_DRAWER_WIDTH
            },
            player_margin: if compact {
                metrics::PLAYER_COMPACT_MARGIN
            } else {
                metrics::PLAYER_MARGIN
            },
            player_height: if compact {
                metrics::PLAYER_COMPACT_HEIGHT
            } else {
                metrics::PLAYER_HEIGHT
            },
            page_padding: if compact {
                metrics::PAGE_PADDING_COMPACT
            } else {
                metrics::PAGE_PADDING
            },
        }
    }
}

impl CpuiNavidromeApp {
    /// 自绘顶部标题栏：应用图标、浏览历史、当前页标题、工具按钮与最小化/最大化/关闭按钮。
    pub(super) fn render_top_bar(
        &mut self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        layout: &ShellLayout,
        bg_color: Color,
    ) {
        let maximized = ui.window_maximized();
        let danger_bg = ui.theme().danger;
        let danger_fg = ui.theme().danger_foreground;
        let is_now_playing = self.state.view == NavView::NowPlaying;

        ui.row()
            .w_fill()
            .h(metrics::TOPBAR_HEIGHT)
            .pl(12)
            .pr(6)
            .gap(8)
            .items_center()
            .bg(bg_color)
            .drag_window()
            .children(|ui| {
                if let Some(ref icon) = self.app_icon {
                    ui.row()
                        .size(20, 20)
                        .rounded(5)
                        .overflow_hidden()
                        .center()
                        .children(|ui| {
                            ui.image(icon).size(20, 20).alt("Navidrome Client");
                        });
                }

                if is_now_playing {
                    if ui
                        .button(t!("Back to library"))
                        .icon(CpuiIcon::ArrowLeft)
                        .ghost()
                        .small()
                        .clicked()
                    {
                        self.state.leave_now_playing();
                    }
                } else {
                    if ui
                        .button(t!("Back"))
                        .icon(CpuiIcon::ChevronLeft)
                        .ghost()
                        .small()
                        .icon_only()
                        .disabled(!self.state.can_go_back())
                        .tooltip(t!("Back (Alt+Left)"))
                        .clicked()
                    {
                        self.state.go_back();
                    }
                    if ui
                        .button(t!("Forward"))
                        .icon(CpuiIcon::ChevronRight)
                        .ghost()
                        .small()
                        .icon_only()
                        .disabled(!self.state.can_go_forward())
                        .tooltip(t!("Forward (Alt+Right)"))
                        .clicked()
                    {
                        self.state.go_forward();
                    }
                    ui.text(self.state.view.label())
                        .text_size(14)
                        .font_semibold()
                        .text_color(palette.text);
                }

                ui.spacer();

                if is_now_playing {
                    if let Some(song) = self.state.current_song() {
                        ui.text(format_args!("{} · {}", song.title, song.artist))
                            .text_size(12)
                            .text_color(palette.text_secondary)
                            .truncate();
                        ui.spacer();
                    }
                } else if !layout.compact {
                    match &self.state.connection {
                        ConnectionStatus::Connected(info) => {
                            let label = format!(
                                "{} {}",
                                info.app_name.as_deref().unwrap_or("Navidrome"),
                                info.display_version()
                            );
                            ui.badge(label);
                        }
                        ConnectionStatus::Connecting => {
                            ui.row().gap(6).items_center().children(|ui| {
                                ui.spinner();
                                ui.text(t!("Connecting…"))
                                    .text_size(12)
                                    .text_color(palette.text_muted);
                            });
                        }
                        _ => {}
                    }
                }

                let (theme_icon, theme_tooltip) = match self.state.theme_preference {
                    ThemePreference::Light => (CpuiIcon::Sun, t!("Theme: Light (click to switch)")),
                    ThemePreference::Dark => (CpuiIcon::Moon, t!("Theme: Dark (click to switch)")),
                    ThemePreference::System => {
                        (CpuiIcon::Contrast, t!("Theme: System (click to switch)"))
                    }
                };
                if ui
                    .button(t!("Fullscreen player"))
                    .icon(CpuiIcon::Expand)
                    .ghost()
                    .small()
                    .icon_only()
                    .tooltip(t!("Fullscreen player (F11)"))
                    .clicked()
                {
                    self.enter_fullscreen(ui);
                }
                if ui
                    .button(t!("Mini player"))
                    .icon(CpuiIcon::FloatingWindow)
                    .ghost()
                    .small()
                    .icon_only()
                    .tooltip(t!("Switch to mini player"))
                    .clicked()
                {
                    self.enter_mini_mode(ui);
                }
                if ui
                    .button(t!("Theme"))
                    .icon(theme_icon)
                    .ghost()
                    .small()
                    .icon_only()
                    .tooltip(theme_tooltip)
                    .clicked()
                {
                    self.cycle_theme();
                }

                let mut settings_open = self.state.settings_open;
                if ui
                    .toggle(&mut settings_open, t!("Settings"))
                    .icon(CpuiIcon::Gear)
                    .small()
                    .icon_only()
                    .tooltip(t!("Settings"))
                    .changed()
                {
                    if settings_open {
                        self.open_settings(self.state.settings_section);
                    } else {
                        self.state.settings_open = false;
                    }
                }

                ui.column().w(1).h(16).bg(palette.border.alpha(0.75));

                ui.row().gap(2).items_center().children(|ui| {
                    if ui
                        .add(WindowControlButton {
                            icon: CpuiIcon::Minus,
                            hover_bg: palette.sunken,
                            icon_color: palette.text_secondary,
                            hover_icon_color: palette.text,
                        })
                        .tooltip(t!("Minimize"))
                        .clicked()
                    {
                        ui.minimize_window();
                    }

                    let max_icon = if maximized {
                        CpuiIcon::WindowRestore
                    } else {
                        CpuiIcon::WindowMaximize
                    };
                    if ui
                        .add(WindowControlButton {
                            icon: max_icon,
                            hover_bg: palette.sunken,
                            icon_color: palette.text_secondary,
                            hover_icon_color: palette.text,
                        })
                        .tooltip(if maximized {
                            t!("Restore")
                        } else {
                            t!("Maximize")
                        })
                        .clicked()
                    {
                        ui.set_window_maximized(!maximized);
                    }

                    if ui
                        .add(WindowControlButton {
                            icon: CpuiIcon::Close,
                            hover_bg: danger_bg,
                            icon_color: palette.text_secondary,
                            hover_icon_color: danger_fg,
                        })
                        .tooltip(t!("Close"))
                        .clicked()
                    {
                        ui.close_window();
                    }
                });
            });

        if !is_now_playing {
            ui.column().w_fill().h(1).bg(palette.border.alpha(0.55));
        }
    }

    /// 左侧导航边栏：主导航、曲库分组、离线开关、音乐源状态与折叠按钮。
    pub(super) fn render_sidebar(
        &mut self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        layout: &ShellLayout,
    ) {
        let collapsed = layout.sidebar_collapsed;
        let pad = if collapsed { 8 } else { 10 };

        ui.column()
            .w(layout.sidebar_width)
            .h_fill()
            .p(pad)
            .gap(4)
            .bg(palette.page)
            .children(|ui| {
                for view in NavView::PRIMARY_NAV {
                    let count = match view {
                        NavView::Favorites => {
                            let c = self.state.favorites_total();
                            (c > 0).then_some(c)
                        }
                        _ => None,
                    };
                    self.render_nav_item(ui, palette, view, count, collapsed);
                }

                if collapsed {
                    ui.column().h(8);
                } else {
                    ui.row().w_fill().px(10).pt(12).pb(4).children(|ui| {
                        ui.text(t!("Library"))
                            .text_size(12)
                            .font_medium()
                            .text_color(palette.text_muted);
                    });
                }

                for view in NavView::LIBRARY_NAV {
                    let count = match view {
                        NavView::Artists => {
                            let n = self.state.artists.len();
                            (n > 0).then_some(n)
                        }
                        NavView::Albums => self
                            .state
                            .albums_exhausted
                            .then_some(self.state.albums.len())
                            .filter(|&n| n > 0),
                        NavView::Genres => {
                            let n = self.state.genres.len();
                            (n > 0).then_some(n)
                        }
                        NavView::Playlists => {
                            let n = self.state.playlists.len();
                            (n > 0).then_some(n)
                        }
                        _ => None,
                    };
                    self.render_nav_item(ui, palette, view, count, collapsed);
                }

                ui.spacer();
                self.render_sidebar_footer(ui, palette, layout);
                ui.column().h(layout.player_clearance());
            });
    }

    fn render_nav_item(
        &mut self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        view: NavView,
        count: Option<usize>,
        collapsed: bool,
    ) {
        let selected = view.is_selected_for(self.state.view);
        let label = view.label();
        let icon = view.icon();

        if collapsed {
            let btn = ui
                .button(&label)
                .icon(icon)
                .icon_only()
                .w_fill()
                .tooltip(&label);
            let clicked = if selected {
                btn.primary().clicked()
            } else {
                btn.ghost().clicked()
            };
            if clicked {
                self.navigate_to(view);
            }
            return;
        }

        let text_color = if selected {
            palette.brand
        } else {
            palette.text_secondary
        };

        let (_, resp) = ui
            .row()
            .w_fill()
            .h(34)
            .px(10)
            .gap(8)
            .items_center()
            .rounded(8)
            .when(selected, |c| c.bg(palette.brand_soft))
            .when(!selected, |c| c.hover(|s| s.bg(palette.sunken)))
            .children_with_response(|ui| {
                ui.column()
                    .w(3)
                    .h(18)
                    .rounded(2)
                    .bg(if selected {
                        palette.brand
                    } else {
                        palette.page.alpha(0.0)
                    });

                ui.icon(icon).size(16).text_color(text_color);

                if selected {
                    ui.text(&label)
                        .text_size(14)
                        .text_color(text_color)
                        .font_semibold()
                        .truncate();
                } else {
                    ui.text(&label)
                        .text_size(14)
                        .text_color(text_color)
                        .truncate();
                }

                ui.spacer();

                if let Some(n) = count {
                    ui.text(n)
                        .text_size(12)
                        .text_color(palette.text_muted);
                }
            });

        if resp.hovered() {
            ui.set_cursor(CursorIcon::Pointer);
        }
        if resp.clicked() {
            self.navigate_to(view);
        }
    }

    fn render_sidebar_footer(
        &mut self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        layout: &ShellLayout,
    ) {
        let collapsed = layout.sidebar_collapsed;

        ui.column().w_fill().h(1).bg(palette.border.alpha(0.55));
        ui.column().h(6);

        let connected = self.state.connection.is_connected();

        if collapsed {
            let server_icon = if self.state.offline_mode || !connected {
                CpuiIcon::WifiOff
            } else {
                CpuiIcon::Server
            };
            if ui
                .button(t!("Music sources"))
                .icon(server_icon)
                .ghost()
                .icon_only()
                .w_fill()
                .tooltip(format_args!(
                    "{} — {}",
                    self.state.active_source_label,
                    self.connection_status_text()
                ))
                .clicked()
            {
                if self.state.settings_open {
                    self.state.settings_open = false;
                } else {
                    self.open_settings(SettingsSection::Sources);
                }
            }

            if !layout.auto_collapsed
                && ui
                    .button(t!("Expand sidebar"))
                    .icon(CpuiIcon::Sidebar)
                    .ghost()
                    .small()
                    .icon_only()
                    .w_fill()
                    .tooltip(t!("Expand sidebar"))
                    .clicked()
            {
                self.state.sidebar_collapsed = false;
                self.persist_config();
            }
            return;
        }

        let offline = self.state.offline_mode;
        let (_, offline_resp) = ui
            .row()
            .w_fill()
            .h(28)
            .px(8)
            .gap(8)
            .items_center()
            .rounded(8)
            .when(offline, |c| c.bg(palette.brand_soft))
            .hover(|s| s.bg(palette.sunken))
            .children_with_response(|ui| {
                ui.icon(if offline {
                    CpuiIcon::WifiOff
                } else {
                    CpuiIcon::Download
                })
                .size(14)
                .text_color(if offline {
                    palette.brand
                } else {
                    palette.text_muted
                });
                ui.text(t!("Offline mode"))
                    .text_size(12)
                    .text_color(if offline {
                        palette.brand
                    } else {
                        palette.text_secondary
                    })
                    .truncate();
            });
        if offline_resp.hovered() {
            ui.set_cursor(CursorIcon::Pointer);
        }
        if offline_resp.clicked() {
            self.state.offline_mode = !self.state.offline_mode;
            self.persist_config();
        }

        let dot_color = if self.state.offline_mode {
            palette.warning
        } else if connected {
            palette.online
        } else if self.state.connection.is_connecting() {
            palette.warning
        } else {
            palette.text_muted
        };

        ui.row().w_fill().gap(4).items_center().children(|ui| {
            let (_, server_resp) = ui
                .row()
                .w(Sizing::FILL)
                .h(32)
                .px(8)
                .gap(8)
                .items_center()
                .rounded(8)
                .hover(|s| s.bg(palette.sunken))
                .children_with_response(|ui| {
                    ui.column().size(7, 7).rounded_full().bg(dot_color);
                    ui.text(&self.state.active_source_label)
                        .text_size(12)
                        .text_color(palette.text_secondary)
                        .truncate();
                });
            if server_resp.hovered() {
                ui.set_cursor(CursorIcon::Pointer);
            }
            if server_resp.clicked() {
                if self.state.settings_open {
                    self.state.settings_open = false;
                } else {
                    self.open_settings(SettingsSection::Sources);
                }
            }

            if !layout.auto_collapsed
                && ui
                    .button(t!("Collapse sidebar"))
                    .icon(CpuiIcon::SidebarCollapsed)
                    .ghost()
                    .small()
                    .icon_only()
                    .tooltip(t!("Collapse sidebar"))
                    .clicked()
            {
                self.state.sidebar_collapsed = true;
                self.persist_config();
            }
        });
    }

    fn connection_status_text(&self) -> std::borrow::Cow<'static, str> {
        if self.state.offline_mode {
            t!("Offline mode")
        } else {
            match &self.state.connection {
                ConnectionStatus::Connected(_) => t!("Connected"),
                ConnectionStatus::Connecting => t!("Connecting…"),
                ConnectionStatus::Failed(_) => t!("Connection failed"),
                ConnectionStatus::Disconnected => t!("Not connected"),
            }
        }
    }

    /// 中间主内容区：完整页面路由。
    pub(super) fn render_main_content(
        &mut self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        layout: &ShellLayout,
    ) {
        // 正在播放页独立占满主内容区（右栏歌词自带滚动），底部预留半透明播放条高度。
        if self.state.view == NavView::NowPlaying {
            ui.column()
                .fill()
                .pb(layout.player_clearance())
                .children(|ui| {
                    self.render_now_playing_stage(ui, palette, layout.compact, false);
                });
            return;
        }

        ui.scroll()
            .fill()
            .pt(layout.page_padding)
            .px(layout.page_padding)
            .pb(layout.page_padding + layout.player_clearance())
            .gap(24)
            .children(|ui| match self.state.view {
                NavView::Home => self.render_home_view(ui, palette),
                NavView::Favorites => self.render_favorites_view(ui, palette),
                NavView::Artists => self.render_artists_view(ui, palette),
                NavView::ArtistDetail => self.render_artist_detail_view(ui, palette),
                NavView::Albums => self.render_albums_view(ui, palette),
                NavView::AlbumDetail => self.render_album_detail_view(ui, palette),
                NavView::Genres => self.render_genres_view(ui, palette),
                NavView::GenreDetail => self.render_genre_detail_view(ui, palette),
                NavView::Folders => self.render_folders_view(ui, palette),
                NavView::Playlists => self.render_playlists_view(ui, palette),
                NavView::PlaylistDetail => self.render_playlist_detail_view(ui, palette),
                NavView::Search => self.render_search_view(ui, palette),
                NavView::NowPlaying => {
                    self.render_now_playing_stage(ui, palette, layout.compact, false);
                }
                NavView::Insights => self.render_section_placeholder(ui, palette, NavView::Insights),
            });
    }

    fn render_section_placeholder(
        &self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        view: NavView,
    ) {
        ui.column().w_fill().gap(16).children(|ui| {
            ui.text(view.label())
                .text_size(28)
                .font_bold()
                .text_color(palette.text);

            ui.column()
                .w_fill()
                .p(32)
                .gap(10)
                .items_center()
                .bg(palette.raised)
                .border(1, palette.border)
                .rounded(14)
                .children(|ui| {
                    ui.icon(view.icon()).size(32).text_color(palette.brand);
                    ui.text(view.label())
                        .text_size(16)
                        .font_semibold()
                        .text_color(palette.text);
                    ui.text(t!(
                        "This view is scheduled for the next CPUI migration step."
                    ))
                    .text_size(13)
                    .text_color(palette.text_muted);
                });
        });
    }

    /// 右侧播放队列抽屉：带真实封面、支持切歌与关闭。
    pub(super) fn render_queue_drawer(
        &mut self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        layout: &ShellLayout,
    ) {
        let current_idx = self.state.current_index;
        let queue_songs = self.state.queue.clone();
        let bitmaps: Vec<Option<Bitmap>> = queue_songs
            .iter()
            .map(|s| self.song_cover_bitmap(s))
            .collect();
        let mut clicked_index = None;

        ui.column()
            .w(layout.queue_drawer_width)
            .h_fill()
            .bg(palette.raised)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .px(16)
                    .py(12)
                    .items_center()
                    .children(|ui| {
                        ui.text(t!("Queue"))
                            .text_size(15)
                            .font_semibold()
                            .text_color(palette.text);
                        ui.spacer();
                        ui.text(format_args!("{}", queue_songs.len()))
                            .text_size(12)
                            .text_color(palette.text_muted);
                        if ui
                            .button(t!("Close"))
                            .icon(CpuiIcon::Close)
                            .ghost()
                            .small()
                            .icon_only()
                            .tooltip(t!("Close"))
                            .clicked()
                        {
                            self.state.queue_drawer_open = false;
                        }
                    });

                ui.column().w_fill().h(1).bg(palette.border.alpha(0.55));

                ui.scroll()
                    .fill()
                    .pt(8)
                    .px(8)
                    .pb(8.0 + layout.player_clearance())
                    .gap(4)
                    .children(|ui| {
                    if queue_songs.is_empty() {
                        ui.column().w_fill().p(24).items_center().children(|ui| {
                            ui.text(t!("Queue is empty"))
                                .text_size(13)
                                .text_color(palette.text_muted);
                        });
                        return;
                    }

                    for (idx, (song, bmp)) in queue_songs.iter().zip(bitmaps.iter()).enumerate() {
                        let active = current_idx == Some(idx);
                        ui.key((&song.id, idx), |ui| {
                            let (_, resp) = ui
                                .row()
                                .w_fill()
                                .px(10)
                                .py(8)
                                .gap(10)
                                .items_center()
                                .rounded(8)
                                .when(active, |c| c.bg(palette.brand_soft))
                                .when(!active, |c| c.hover(|s| s.bg(palette.sunken)))
                                .children_with_response(|ui| {
                                    render_cover_art(
                                        ui,
                                        bmp.as_ref(),
                                        &song.id,
                                        34.0,
                                        6.0,
                                        14.0,
                                        palette,
                                    );
                                    ui.column().w(Sizing::FILL).gap(2).children(|ui| {
                                        ui.text(&song.title)
                                            .text_size(13)
                                            .font_medium()
                                            .text_color(if active {
                                                palette.brand
                                            } else {
                                                palette.text
                                            })
                                            .truncate();
                                        ui.text(&song.artist)
                                            .text_size(11)
                                            .text_color(palette.text_muted)
                                            .truncate();
                                    });
                                    let dur = song.duration.unwrap_or_default().max(0) as f32;
                                    ui.text(format_time(dur))
                                        .text_size(11)
                                        .mono()
                                        .text_color(palette.text_muted);
                                });

                            if resp.hovered() {
                                ui.set_cursor(CursorIcon::Pointer);
                            }
                            if resp.clicked() {
                                clicked_index = Some(idx);
                            }
                        });
                    }
                });
            });

        if let Some(idx) = clicked_index {
            self.select_queue_index(idx);
        }
    }
}

/// 自绘标题栏窗口控制按钮（最小化 / 最大化 / 关闭）。
struct WindowControlButton {
    icon: CpuiIcon,
    hover_bg: Color,
    icon_color: Color,
    hover_icon_color: Color,
}

impl Widget for WindowControlButton {
    fn show(self, ui: &mut Ui<'_>) -> Response {
        let hover_bg = self.hover_bg;
        let hovered_prev = ui.local("win_btn_hover", || false);
        let icon_color = if hovered_prev {
            self.hover_icon_color
        } else {
            self.icon_color
        };

        let (_, resp) = ui
            .row()
            .size(30, 28)
            .rounded(6)
            .hover(|s| s.bg(hover_bg))
            .center()
            .children_with_response(|ui| {
                ui.icon(self.icon).size(14).text_color(icon_color);
            });

        ui.local_mut("win_btn_hover", || false, |h| *h = resp.hovered());
        if resp.hovered() {
            ui.set_cursor(CursorIcon::Pointer);
        }
        resp
    }
}
