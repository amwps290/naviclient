//! 1:1 复刻曲库核心页面：首页、收藏、艺人/详情、专辑/详情、流派/详情、文件夹、歌单/详情、搜索。

use cpui::{Bitmap, CursorIcon, IconName as CpuiIcon, Sizing, Ui};
use rust_i18n::t;

use crate::models::{
    Album, AlbumSort, Artist, ArtistSort, FavoriteKind, Genre, Playlist, Song,
};

use super::covers::render_cover_art;
use super::state::{
    current_greeting, format_time, swatch_for_key, ConnectionStatus, NavView, SearchFilter,
};
use super::theme::AppPalette;
use super::CpuiNavidromeApp;

impl CpuiNavidromeApp {
    /// 1:1 首页：问候语 + 精选 Hero 卡片 + 最近播放 / 常听 / 最新 / 随机 四个专辑货架。
    pub(super) fn render_home_view(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let mut open_sources = false;
        let mut refresh_source = false;

        ui.row().w_fill().items_end().gap(12).children(|ui| {
            ui.column().w(Sizing::FILL).gap(4).children(|ui| {
                ui.text(current_greeting())
                    .text_size(30)
                    .font_bold()
                    .text_color(palette.text);
                let subtitle = match &self.state.connection {
                    ConnectionStatus::Connected(info) => format!(
                        "{} · {} {}",
                        self.state.active_source_label,
                        info.app_name.as_deref().unwrap_or("Music Source"),
                        info.display_version()
                    ),
                    ConnectionStatus::Connecting => format!(
                        "{} — {}",
                        self.state.active_source_label,
                        t!("Connecting…")
                    ),
                    ConnectionStatus::Failed(err) => err.clone(),
                    ConnectionStatus::Disconnected => {
                        t!("Configure a Navidrome server or local folder to start listening.")
                            .to_string()
                    }
                };
                ui.text(subtitle)
                    .text_size(13)
                    .text_color(palette.text_secondary);
            });

            if ui
                .button(t!("Refresh"))
                .icon(CpuiIcon::Refresh)
                .outline()
                .small()
                .clicked()
            {
                refresh_source = true;
            }
            if ui
                .button(t!("Sources"))
                .icon(CpuiIcon::Server)
                .outline()
                .small()
                .clicked()
            {
                open_sources = true;
            }
        });

        if refresh_source {
            self.reconnect_active_source();
        }
        if open_sources {
            self.state.settings_open = !self.state.settings_open;
        }

        // 未连接且无任何缓存数据时展示引导卡片
        let has_any_album = !self.state.recent_albums.is_empty()
            || !self.state.frequent_albums.is_empty()
            || !self.state.newest_albums.is_empty()
            || !self.state.random_albums.is_empty();

        if matches!(
            self.state.connection,
            ConnectionStatus::Disconnected | ConnectionStatus::Failed(_)
        ) && !has_any_album
        {
            ui.column()
                .w_fill()
                .p(36)
                .gap(12)
                .items_center()
                .bg(palette.raised)
                .border(1, palette.border)
                .rounded(16)
                .children(|ui| {
                    ui.icon(CpuiIcon::Server).size(36).text_color(palette.brand);
                    ui.text(t!("Connect a music source"))
                        .text_size(18)
                        .font_semibold()
                        .text_color(palette.text);
                    ui.text(t!(
                        "Open Sources to connect your Navidrome / OpenSubsonic server, WebDAV library, or add a local music folder."
                    ))
                    .text_size(13)
                    .text_color(palette.text_muted);
                    if ui
                        .button(t!("Configure music sources"))
                        .icon(CpuiIcon::Gear)
                        .primary()
                        .clicked()
                    {
                        self.state.settings_open = true;
                    }
                });
            return;
        }

        // 顶部 Hero 精选卡片（正在播放或最近第一张专辑）
        self.render_home_hero_card(ui, palette);

        if self.state.home_loading && !has_any_album {
            ui.row().p(24).gap(10).items_center().children(|ui| {
                ui.spinner();
                ui.text(t!("Loading library…"))
                    .text_size(13)
                    .text_color(palette.text_muted);
            });
            return;
        }

        let recent = self.state.recent_albums.clone();
        if !recent.is_empty() {
            self.render_album_shelf(ui, palette, &t!("Recently played"), &recent);
        }

        let frequent = self.state.frequent_albums.clone();
        if !frequent.is_empty() {
            self.render_album_shelf(ui, palette, &t!("Frequently played"), &frequent);
        }

        let newest = self.state.newest_albums.clone();
        if !newest.is_empty() {
            self.render_album_shelf(ui, palette, &t!("Newest albums"), &newest);
        }

        let random = self.state.random_albums.clone();
        if !random.is_empty() {
            self.render_album_shelf(ui, palette, &t!("Random albums"), &random);
        }
    }

    fn render_home_hero_card(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        enum HeroTarget {
            NowPlaying(Song),
            Album(Album),
        }
        let target = if let Some(song) = self.state.current_song().cloned() {
            Some(HeroTarget::NowPlaying(song))
        } else if let Some(album) = self
            .state
            .recent_albums
            .first()
            .or_else(|| self.state.newest_albums.first())
            .cloned()
        {
            Some(HeroTarget::Album(album))
        } else {
            None
        };
        let Some(target) = target else { return };

        match target {
            HeroTarget::NowPlaying(song) => {
                let bmp = self.song_cover_bitmap(&song);
                let playing = self.state.is_playing();
                let mut open_np = false;
                let mut toggle_play = false;

                ui.row()
                    .w_fill()
                    .p(20)
                    .gap(20)
                    .items_center()
                    .rounded(16)
                    .bg(palette.raised)
                    .border(1, palette.border)
                    .children(|ui| {
                        render_cover_art(ui, bmp.as_ref(), &song.id, 108.0, 12.0, 32.0, palette);
                        ui.column().w(Sizing::FILL).gap(6).children(|ui| {
                            ui.text(t!("Continue listening"))
                                .text_size(12)
                                .font_medium()
                                .text_color(palette.brand);
                            ui.text(&song.title)
                                .text_size(22)
                                .font_bold()
                                .text_color(palette.text)
                                .truncate();
                            ui.text(format_args!("{} · {}", song.artist, song.album))
                                .text_size(13)
                                .text_color(palette.text_secondary)
                                .truncate();
                            ui.row().pt(6).gap(8).children(|ui| {
                                if ui
                                    .button(if playing { t!("Pause") } else { t!("Resume") })
                                    .icon(if playing { CpuiIcon::Pause } else { CpuiIcon::Play })
                                    .primary()
                                    .small()
                                    .clicked()
                                {
                                    toggle_play = true;
                                }
                                if ui.button(t!("Now Playing")).outline().small().clicked() {
                                    open_np = true;
                                }
                            });
                        });
                    });

                if toggle_play {
                    self.toggle_playback();
                }
                if open_np {
                    self.navigate_to(NavView::NowPlaying);
                }
            }
            HeroTarget::Album(album) => {
                let bmp = self.browsing_cover_bitmap(album.cover_art.as_deref());
                let mut open_album = false;

                ui.row()
                    .w_fill()
                    .p(20)
                    .gap(20)
                    .items_center()
                    .rounded(16)
                    .bg(palette.raised)
                    .border(1, palette.border)
                    .children(|ui| {
                        render_cover_art(ui, bmp.as_ref(), &album.id, 108.0, 12.0, 32.0, palette);
                        ui.column().w(Sizing::FILL).gap(6).children(|ui| {
                            ui.text(t!("Featured album"))
                                .text_size(12)
                                .font_medium()
                                .text_color(palette.brand);
                            ui.text(&album.name)
                                .text_size(22)
                                .font_bold()
                                .text_color(palette.text)
                                .truncate();
                            ui.text(&album.artist)
                                .text_size(13)
                                .text_color(palette.text_secondary)
                                .truncate();
                            ui.row().pt(6).gap(8).children(|ui| {
                                if ui
                                    .button(t!("Open album"))
                                    .icon(CpuiIcon::Play)
                                    .primary()
                                    .small()
                                    .clicked()
                                {
                                    open_album = true;
                                }
                            });
                        });
                    });

                if open_album {
                    self.open_album_detail(album);
                }
            }
        }
    }

    fn render_album_shelf(
        &mut self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        title: &str,
        albums: &[Album],
    ) {
        ui.column().w_fill().gap(12).children(|ui| {
            ui.text(title)
                .text_size(18)
                .font_semibold()
                .text_color(palette.text);
            self.render_album_grid(ui, palette, albums);
        });
    }

    /// 收藏页（已收藏艺人 + 已收藏专辑 + 已收藏歌曲）。
    pub(super) fn render_favorites_view(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let total = self.state.favorites_total();
        let mut refresh = false;

        ui.row().w_fill().items_end().gap(12).children(|ui| {
            ui.column().w(Sizing::FILL).gap(4).children(|ui| {
                ui.text(t!("Favorites"))
                    .text_size(28)
                    .font_bold()
                    .text_color(palette.text);
                ui.text(format_args!("{total} {}", t!("starred items")))
                    .text_size(13)
                    .text_color(palette.text_secondary);
            });
            if ui
                .button(t!("Refresh"))
                .icon(CpuiIcon::Refresh)
                .outline()
                .small()
                .clicked()
            {
                refresh = true;
            }
        });
        if refresh {
            self.load_favorites();
        }

        if self.state.favorites_loading && total == 0 {
            self.render_loading_row(ui, palette, &t!("Loading favorites…"));
            return;
        }

        let fav_artists = self.state.favorites.artists.clone();
        let fav_albums = self.state.favorites.albums.clone();
        let fav_songs = self.state.favorites.songs.clone();

        if fav_artists.is_empty() && fav_albums.is_empty() && fav_songs.is_empty() {
            self.render_empty_card(
                ui,
                palette,
                CpuiIcon::Heart,
                &t!("Favorites"),
                &t!("Click a heart on a song, album, or artist to add it here."),
            );
            return;
        }

        if !fav_artists.is_empty() {
            ui.column().w_fill().gap(10).children(|ui| {
                ui.text(t!("Artists"))
                    .text_size(18)
                    .font_semibold()
                    .text_color(palette.text);
                self.render_artist_grid(ui, palette, &fav_artists);
            });
        }

        if !fav_albums.is_empty() {
            self.render_album_shelf(ui, palette, &t!("Albums"), &fav_albums);
        }

        if !fav_songs.is_empty() {
            ui.column().w_fill().gap(10).children(|ui| {
                let mut play_all = false;
                ui.row().w_fill().items_center().children(|ui| {
                    ui.text(t!("Songs"))
                        .text_size(18)
                        .font_semibold()
                        .text_color(palette.text);
                    ui.spacer();
                    if ui
                        .button(t!("Play all"))
                        .icon(CpuiIcon::Play)
                        .primary()
                        .small()
                        .clicked()
                    {
                        play_all = true;
                    }
                });
                if play_all {
                    self.play_queue(fav_songs.clone(), 0);
                }
                self.render_song_list(ui, palette, &fav_songs);
            });
        }
    }

    /// 艺人列表页（支持按名称正序/倒序/专辑数排序）。
    pub(super) fn render_artists_view(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let count = self.state.artists.len();
        let mut refresh = false;
        let mut new_sort = None;
        let current_sort = self.state.artist_sort;

        ui.row().w_fill().items_end().gap(10).children(|ui| {
            ui.column().w(Sizing::FILL).gap(4).children(|ui| {
                ui.text(t!("Artists"))
                    .text_size(28)
                    .font_bold()
                    .text_color(palette.text);
                ui.text(format_args!("{count} {}", t!("artists")))
                    .text_size(13)
                    .text_color(palette.text_secondary);
            });

            ui.row().gap(4).children(|ui| {
                for sort in ArtistSort::ALL {
                    let active = sort == current_sort;
                    let btn = ui.button(sort.label()).small();
                    let clicked = if active {
                        btn.primary().clicked()
                    } else {
                        btn.outline().clicked()
                    };
                    if clicked {
                        new_sort = Some(sort);
                    }
                }
            });

            if ui
                .button(t!("Refresh"))
                .icon(CpuiIcon::Refresh)
                .outline()
                .small()
                .clicked()
            {
                refresh = true;
            }
        });

        if let Some(sort) = new_sort {
            self.state.artist_sort = sort;
            self.config.artists_sort = sort;
            self.persist_config();
        }
        if refresh {
            self.load_artists();
        }

        if let Some(err) = self.state.artists_error.clone() {
            let danger = ui.theme().danger;
            ui.text(err).text_size(13).text_color(danger);
        }

        if self.state.artists_loading && self.state.artists.is_empty() {
            self.render_loading_row(ui, palette, &t!("Loading artists…"));
            return;
        }

        let artists = self.state.sorted_artists();
        if artists.is_empty() {
            self.render_empty_card(
                ui,
                palette,
                CpuiIcon::Users,
                &t!("Artists"),
                &t!("No artists found in this library."),
            );
            return;
        }
        self.render_artist_grid(ui, palette, &artists);
    }

    /// 艺人详情页（Hero 头像 + 热门歌曲 + 专辑列表 + 收藏按钮）。
    pub(super) fn render_artist_detail_view(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let Some(artist) = self.state.detail_artist.clone() else {
            self.render_empty_card(
                ui,
                palette,
                CpuiIcon::Users,
                &t!("Artist"),
                &t!("Select an artist to view their discography."),
            );
            return;
        };

        let bmp = self.browsing_cover_bitmap(artist.cover_art.as_deref());
        let starred = self.state.is_starred(FavoriteKind::Artist, &artist.id);
        let top_songs = self.state.detail_artist_songs.clone();
        let albums = self.state.detail_artist_albums.clone();

        let mut play_top = false;
        let mut toggle_fav = false;

        ui.row()
            .w_fill()
            .p(22)
            .gap(22)
            .items_center()
            .rounded(16)
            .bg(palette.raised)
            .border(1, palette.border)
            .children(|ui| {
                render_cover_art(ui, bmp.as_ref(), &artist.id, 132.0, 66.0, 40.0, palette);
                ui.column().w(Sizing::FILL).gap(6).children(|ui| {
                    ui.text(t!("Artist"))
                        .text_size(12)
                        .font_medium()
                        .text_color(palette.brand);
                    ui.text(&artist.name)
                        .text_size(28)
                        .font_bold()
                        .text_color(palette.text);
                    if let Some(album_count) = artist.album_count {
                        ui.text(format_args!("{album_count} {}", t!("albums")))
                            .text_size(13)
                            .text_color(palette.text_secondary);
                    }
                    ui.row().pt(6).gap(8).children(|ui| {
                        if !top_songs.is_empty()
                            && ui
                                .button(t!("Play top songs"))
                                .icon(CpuiIcon::Play)
                                .primary()
                                .small()
                                .clicked()
                        {
                            play_top = true;
                        }
                        if ui
                            .button(if starred {
                                t!("Favorited")
                            } else {
                                t!("Favorite")
                            })
                            .icon(CpuiIcon::Heart)
                            .outline()
                            .small()
                            .clicked()
                        {
                            toggle_fav = true;
                        }
                    });
                });
            });

        if play_top {
            self.play_queue(top_songs.clone(), 0);
        }
        if toggle_fav {
            self.toggle_favorite_item(FavoriteKind::Artist, &artist.id);
        }

        if self.state.detail_artist_loading && top_songs.is_empty() && albums.is_empty() {
            self.render_loading_row(ui, palette, &t!("Loading artist…"));
            return;
        }
        if let Some(err) = self.state.detail_artist_error.clone() {
            let danger = ui.theme().danger;
            ui.text(err).text_size(13).text_color(danger);
        }

        if !top_songs.is_empty() {
            ui.column().w_fill().gap(10).children(|ui| {
                ui.text(t!("Top songs"))
                    .text_size(18)
                    .font_semibold()
                    .text_color(palette.text);
                self.render_song_list(ui, palette, &top_songs);
            });
        }

        if !albums.is_empty() {
            self.render_album_shelf(ui, palette, &t!("Albums"), &albums);
        }
    }

    /// 专辑列表页（支持服务端排序与分页“加载更多”）。
    pub(super) fn render_albums_view(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let count = self.state.albums.len();
        let exhausted = self.state.albums_exhausted;
        let current_sort = self.state.album_sort;
        let mut new_sort = None;
        let mut refresh = false;
        let mut load_more = false;

        ui.row().w_fill().items_end().gap(10).children(|ui| {
            ui.column().w(Sizing::FILL).gap(4).children(|ui| {
                ui.text(t!("Albums"))
                    .text_size(28)
                    .font_bold()
                    .text_color(palette.text);
                let subtitle = if exhausted {
                    format!("{count} {}", t!("albums"))
                } else {
                    format!("{count}+ {}", t!("albums"))
                };
                ui.text(subtitle)
                    .text_size(13)
                    .text_color(palette.text_secondary);
            });

            ui.row().gap(4).children(|ui| {
                for sort in AlbumSort::ALL {
                    let active = sort == current_sort;
                    let btn = ui.button(sort.label()).small();
                    let clicked = if active {
                        btn.primary().clicked()
                    } else {
                        btn.outline().clicked()
                    };
                    if clicked {
                        new_sort = Some(sort);
                    }
                }
            });

            if ui
                .button(t!("Refresh"))
                .icon(CpuiIcon::Refresh)
                .outline()
                .small()
                .clicked()
            {
                refresh = true;
            }
        });

        if let Some(sort) = new_sort {
            self.state.album_sort = sort;
            self.config.albums_sort = sort;
            self.persist_config();
            self.load_albums(false);
        } else if refresh {
            self.load_albums(false);
        }

        if let Some(err) = self.state.albums_error.clone() {
            let danger = ui.theme().danger;
            ui.text(err).text_size(13).text_color(danger);
        }

        if self.state.albums_loading && self.state.albums.is_empty() {
            self.render_loading_row(ui, palette, &t!("Loading albums…"));
            return;
        }

        let albums = self.state.albums.clone();
        if albums.is_empty() {
            self.render_empty_card(
                ui,
                palette,
                CpuiIcon::Layers,
                &t!("Albums"),
                &t!("No albums in your library yet."),
            );
            return;
        }

        self.render_album_grid(ui, palette, &albums);

        if !exhausted {
            ui.row().w_fill().py(8).justify_center().children(|ui| {
                if ui
                    .button(if self.state.albums_loading {
                        t!("Loading…")
                    } else {
                        t!("Load more albums")
                    })
                    .outline()
                    .disabled(self.state.albums_loading)
                    .clicked()
                {
                    load_more = true;
                }
            });
        }
        if load_more {
            self.load_albums(true);
        }
    }

    /// 专辑详情页（大封面 Hero + 元数据 + 全部播放 + 收藏 + 完整曲目列表）。
    pub(super) fn render_album_detail_view(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let Some(album) = self.state.detail_album.clone() else {
            self.render_empty_card(
                ui,
                palette,
                CpuiIcon::Layers,
                &t!("Album"),
                &t!("Select an album to view its tracks."),
            );
            return;
        };

        let bmp = self.browsing_cover_bitmap(album.cover_art.as_deref());
        let songs = self.state.detail_album_songs.clone();
        let starred = self.state.is_starred(FavoriteKind::Album, &album.id);

        let mut play_all = false;
        let mut shuffle_play = false;
        let mut toggle_fav = false;
        let mut open_artist = false;

        ui.row()
            .w_fill()
            .p(22)
            .gap(22)
            .items_center()
            .rounded(16)
            .bg(palette.raised)
            .border(1, palette.border)
            .children(|ui| {
                render_cover_art(ui, bmp.as_ref(), &album.id, 172.0, 14.0, 44.0, palette);
                ui.column().w(Sizing::FILL).gap(6).children(|ui| {
                    ui.text(t!("Album"))
                        .text_size(12)
                        .font_medium()
                        .text_color(palette.brand);
                    ui.text(&album.name)
                        .text_size(28)
                        .font_bold()
                        .text_color(palette.text);

                    // 艺人名可点击跳转艺人详情
                    let (_, artist_resp) = ui
                        .row()
                        .gap(6)
                        .items_center()
                        .children_with_response(|ui| {
                            ui.text(&album.artist)
                                .text_size(14)
                                .font_medium()
                                .text_color(palette.text_secondary);
                        });
                    if album.artist_id.is_some() {
                        if artist_resp.hovered() {
                            ui.set_cursor(CursorIcon::Pointer);
                        }
                        if artist_resp.clicked() {
                            open_artist = true;
                        }
                    }

                    // 年份 / 流派 / 曲目数 / 总时长
                    let mut meta_parts = Vec::new();
                    if let Some(year) = album.year.filter(|&y| y > 0) {
                        meta_parts.push(year.to_string());
                    }
                    if let Some(ref genre) = album.genre {
                        if !genre.trim().is_empty() {
                            meta_parts.push(genre.clone());
                        }
                    }
                    let track_count = if !songs.is_empty() {
                        songs.len() as i32
                    } else {
                        album.song_count.unwrap_or(0)
                    };
                    if track_count > 0 {
                        meta_parts.push(format!("{track_count} {}", t!("tracks")));
                    }
                    if let Some(dur) = album.duration.filter(|&d| d > 0) {
                        meta_parts.push(format_time(dur as f32));
                    }
                    if !meta_parts.is_empty() {
                        ui.text(meta_parts.join(" · "))
                            .text_size(12)
                            .text_color(palette.text_muted);
                    }

                    ui.row().pt(8).gap(8).children(|ui| {
                        if !songs.is_empty() {
                            if ui
                                .button(t!("Play all"))
                                .icon(CpuiIcon::Play)
                                .primary()
                                .small()
                                .clicked()
                            {
                                play_all = true;
                            }
                            if ui
                                .button(t!("Shuffle"))
                                .icon(CpuiIcon::Shuffle)
                                .outline()
                                .small()
                                .clicked()
                            {
                                shuffle_play = true;
                            }
                        }
                        if ui
                            .button(if starred {
                                t!("Favorited")
                            } else {
                                t!("Favorite")
                            })
                            .icon(CpuiIcon::Heart)
                            .outline()
                            .small()
                            .clicked()
                        {
                            toggle_fav = true;
                        }
                    });
                });
            });

        if play_all {
            self.play_queue(songs.clone(), 0);
        }
        if shuffle_play {
            self.state.player.shuffle = true;
            self.persist_config();
            self.play_queue(songs.clone(), 0);
        }
        if toggle_fav {
            self.toggle_favorite_item(FavoriteKind::Album, &album.id);
        }
        if open_artist {
            if let Some(artist_id) = album.artist_id.clone() {
                self.open_artist_detail(Artist {
                    id: artist_id,
                    name: album.artist.clone(),
                    album_count: None,
                    cover_art: None,
                });
            }
        }

        if self.state.detail_album_loading && songs.is_empty() {
            self.render_loading_row(ui, palette, &t!("Loading tracks…"));
            return;
        }
        if let Some(err) = self.state.detail_album_error.clone() {
            let danger = ui.theme().danger;
            ui.text(err).text_size(13).text_color(danger);
            return;
        }

        self.render_song_list(ui, palette, &songs);
    }

    /// 流派列表页（彩色流派卡片）。
    pub(super) fn render_genres_view(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let mut refresh = false;
        ui.row().w_fill().items_end().gap(10).children(|ui| {
            ui.column().w(Sizing::FILL).gap(4).children(|ui| {
                ui.text(t!("Genres"))
                    .text_size(28)
                    .font_bold()
                    .text_color(palette.text);
                ui.text(format_args!("{} {}", self.state.genres.len(), t!("genres")))
                    .text_size(13)
                    .text_color(palette.text_secondary);
            });
            if ui
                .button(t!("Refresh"))
                .icon(CpuiIcon::Refresh)
                .outline()
                .small()
                .clicked()
            {
                refresh = true;
            }
        });
        if refresh {
            self.load_genres();
        }

        if self.state.genres_loading && self.state.genres.is_empty() {
            self.render_loading_row(ui, palette, &t!("Loading genres…"));
            return;
        }
        if let Some(err) = self.state.genres_error.clone() {
            let danger = ui.theme().danger;
            ui.text(err).text_size(13).text_color(danger);
        }

        let genres: Vec<Genre> = self.state.genres.clone();
        if genres.is_empty() {
            self.render_empty_card(
                ui,
                palette,
                CpuiIcon::Tag,
                &t!("Genres"),
                &t!("No genres found in this library."),
            );
            return;
        }

        let mut clicked_genre: Option<String> = None;
        ui.flow().w_fill().gap(12).children(|ui| {
            for genre in &genres {
                let swatch = swatch_for_key(&genre.value);
                ui.key(&genre.value, |ui| {
                    let (_, resp) = ui
                        .column()
                        .w(180)
                        .h(84)
                        .p(14)
                        .gap(6)
                        .rounded(12)
                        .bg(swatch)
                        .hover(|s| s.opacity(0.92))
                        .children_with_response(|ui| {
                            ui.text(&genre.value)
                                .text_size(16)
                                .font_bold()
                                .text_color(palette.on_brand)
                                .truncate();
                            ui.spacer();
                            let meta = match (genre.album_count, genre.song_count) {
                                (Some(a), Some(s)) => format!("{a} albums · {s} songs"),
                                (None, Some(s)) => format!("{s} songs"),
                                (Some(a), None) => format!("{a} albums"),
                                (None, None) => String::new(),
                            };
                            if !meta.is_empty() {
                                ui.text(meta)
                                    .text_size(11)
                                    .text_color(palette.on_brand.alpha(0.85))
                                    .truncate();
                            }
                        });
                    if resp.hovered() {
                        ui.set_cursor(CursorIcon::Pointer);
                    }
                    if resp.clicked() {
                        clicked_genre = Some(genre.value.clone());
                    }
                });
            }
        });

        if let Some(genre) = clicked_genre {
            self.open_genre_detail(genre);
        }
    }

    /// 流派详情页（专辑网格 + 歌曲列表）。
    pub(super) fn render_genre_detail_view(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let Some(genre) = self.state.detail_genre.clone() else {
            return;
        };
        let albums = self.state.detail_genre_albums.clone();
        let songs = self.state.detail_genre_songs.clone();

        let mut play_all = false;
        ui.row().w_fill().items_end().gap(12).children(|ui| {
            ui.column().w(Sizing::FILL).gap(4).children(|ui| {
                ui.text(t!("Genre"))
                    .text_size(12)
                    .font_medium()
                    .text_color(palette.brand);
                ui.text(&genre)
                    .text_size(28)
                    .font_bold()
                    .text_color(palette.text);
            });
            if !songs.is_empty()
                && ui
                    .button(t!("Play all"))
                    .icon(CpuiIcon::Play)
                    .primary()
                    .small()
                    .clicked()
            {
                play_all = true;
            }
        });
        if play_all {
            self.play_queue(songs.clone(), 0);
        }

        if self.state.detail_genre_loading && albums.is_empty() && songs.is_empty() {
            self.render_loading_row(ui, palette, &t!("Loading genre…"));
            return;
        }
        if let Some(err) = self.state.detail_genre_error.clone() {
            let danger = ui.theme().danger;
            ui.text(err).text_size(13).text_color(danger);
        }

        if !albums.is_empty() {
            self.render_album_shelf(ui, palette, &t!("Albums"), &albums);
        }
        if !songs.is_empty() {
            ui.column().w_fill().gap(10).children(|ui| {
                ui.text(t!("Songs"))
                    .text_size(18)
                    .font_semibold()
                    .text_color(palette.text);
                self.render_song_list(ui, palette, &songs);
            });
        }
    }

    /// 文件夹浏览页（支持层级面包屑、子目录进入与当前目录歌曲播放）。
    pub(super) fn render_folders_view(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let stack = self.state.folder_stack.clone();
        let listing = self.state.folder_listing.clone();
        let mut jump_to_root = false;
        let mut jump_to_depth: Option<usize> = None;
        let mut enter_folder: Option<(String, String)> = None;
        let mut refresh = false;
        let mut play_all = false;

        ui.row().w_fill().items_end().gap(10).children(|ui| {
            ui.column().w(Sizing::FILL).gap(4).children(|ui| {
                ui.text(t!("Folders"))
                    .text_size(28)
                    .font_bold()
                    .text_color(palette.text);
                ui.row().gap(4).items_center().children(|ui| {
                    if ui.button(t!("Root")).ghost().small().clicked() {
                        jump_to_root = true;
                    }
                    for (idx, (_id, name)) in stack.iter().enumerate() {
                        ui.text("/").text_size(12).text_color(palette.text_muted);
                        if ui.button(name).ghost().small().clicked() {
                            jump_to_depth = Some(idx);
                        }
                    }
                });
            });
            if !listing.songs.is_empty()
                && ui
                    .button(t!("Play all"))
                    .icon(CpuiIcon::Play)
                    .primary()
                    .small()
                    .clicked()
            {
                play_all = true;
            }
            if ui
                .button(t!("Refresh"))
                .icon(CpuiIcon::Refresh)
                .outline()
                .small()
                .clicked()
            {
                refresh = true;
            }
        });

        if play_all {
            self.play_queue(listing.songs.clone(), 0);
        }
        if jump_to_root {
            self.state.folder_stack.clear();
            self.load_folder(String::new());
            return;
        }
        if let Some(depth) = jump_to_depth {
            self.state.folder_stack.truncate(depth + 1);
            if let Some((id, _)) = self.state.folder_stack.last().cloned() {
                self.load_folder(id);
            }
            return;
        }
        if refresh {
            let current_id = self
                .state
                .folder_stack
                .last()
                .map(|(id, _)| id.clone())
                .unwrap_or_default();
            self.load_folder(current_id);
        }

        if self.state.folder_loading && listing.folders.is_empty() && listing.songs.is_empty() {
            self.render_loading_row(ui, palette, &t!("Loading folders…"));
            return;
        }
        if let Some(err) = self.state.folder_error.clone() {
            let danger = ui.theme().danger;
            ui.text(err).text_size(13).text_color(danger);
            return;
        }

        if !listing.folders.is_empty() {
            ui.column()
                .w_fill()
                .bg(palette.raised)
                .border(1, palette.border)
                .rounded(12)
                .p(6)
                .gap(2)
                .children(|ui| {
                    for folder in &listing.folders {
                        ui.key(&folder.id, |ui| {
                            let (_, resp) = ui
                                .row()
                                .w_fill()
                                .h(44)
                                .px(10)
                                .gap(10)
                                .items_center()
                                .rounded(8)
                                .hover(|s| s.bg(palette.sunken))
                                .children_with_response(|ui| {
                                    ui.icon(CpuiIcon::Folder)
                                        .size(18)
                                        .text_color(palette.brand);
                                    ui.text(&folder.name)
                                        .text_size(14)
                                        .font_medium()
                                        .text_color(palette.text)
                                        .truncate();
                                    ui.spacer();
                                    if let Some(n) = folder.song_count {
                                        ui.text(format_args!("{n}"))
                                            .text_size(12)
                                            .text_color(palette.text_muted);
                                    }
                                    ui.icon(CpuiIcon::ChevronRight)
                                        .size(14)
                                        .text_color(palette.text_muted);
                                });
                            if resp.hovered() {
                                ui.set_cursor(CursorIcon::Pointer);
                            }
                            if resp.clicked() {
                                enter_folder = Some((folder.id.clone(), folder.name.clone()));
                            }
                        });
                    }
                });
        }

        if let Some((id, name)) = enter_folder {
            self.state.folder_stack.push((id.clone(), name));
            self.load_folder(id);
            return;
        }

        if !listing.songs.is_empty() {
            self.render_song_list(ui, palette, &listing.songs);
        } else if listing.folders.is_empty() {
            self.render_empty_card(
                ui,
                palette,
                CpuiIcon::Folder,
                &t!("Folders"),
                &t!("This folder is empty."),
            );
        }
    }

    /// 歌单列表页。
    pub(super) fn render_playlists_view(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let mut refresh = false;
        ui.row().w_fill().items_end().gap(10).children(|ui| {
            ui.column().w(Sizing::FILL).gap(4).children(|ui| {
                ui.text(t!("Playlists"))
                    .text_size(28)
                    .font_bold()
                    .text_color(palette.text);
                ui.text(format_args!(
                    "{} {}",
                    self.state.playlists.len(),
                    t!("playlists")
                ))
                .text_size(13)
                .text_color(palette.text_secondary);
            });
            if ui
                .button(t!("Refresh"))
                .icon(CpuiIcon::Refresh)
                .outline()
                .small()
                .clicked()
            {
                refresh = true;
            }
        });
        if refresh {
            self.load_playlists();
        }

        if self.state.playlists_loading && self.state.playlists.is_empty() {
            self.render_loading_row(ui, palette, &t!("Loading playlists…"));
            return;
        }
        if let Some(err) = self.state.playlists_error.clone() {
            let danger = ui.theme().danger;
            ui.text(err).text_size(13).text_color(danger);
        }

        let playlists: Vec<Playlist> = self.state.playlists.clone();
        if playlists.is_empty() {
            self.render_empty_card(
                ui,
                palette,
                CpuiIcon::ListOrdered,
                &t!("Playlists"),
                &t!("No playlists found."),
            );
            return;
        }

        let mut clicked_playlist: Option<String> = None;
        ui.flow().w_fill().gap(14).children(|ui| {
            for pl in &playlists {
                let bmp = self.browsing_cover_bitmap(pl.cover_art.as_deref());
                ui.key(&pl.id, |ui| {
                    let (_, resp) = ui
                        .column()
                        .w(168)
                        .p(10)
                        .gap(8)
                        .rounded(12)
                        .bg(palette.raised)
                        .border(1, palette.border)
                        .hover(|s| s.bg(palette.sunken))
                        .children_with_response(|ui| {
                            render_cover_art(
                                ui,
                                bmp.as_ref(),
                                &pl.id,
                                146.0,
                                10.0,
                                34.0,
                                palette,
                            );
                            ui.text(&pl.name)
                                .text_size(13)
                                .font_semibold()
                                .text_color(palette.text)
                                .truncate();
                            let subtitle = match (pl.song_count, pl.duration) {
                                (Some(c), Some(d)) if d > 0 => {
                                    format!("{c} {} · {}", t!("tracks"), format_time(d as f32))
                                }
                                (Some(c), _) => format!("{c} {}", t!("tracks")),
                                _ => pl.owner.clone().unwrap_or_default(),
                            };
                            ui.text(subtitle)
                                .text_size(11)
                                .text_color(palette.text_muted)
                                .truncate();
                        });
                    if resp.hovered() {
                        ui.set_cursor(CursorIcon::Pointer);
                    }
                    if resp.clicked() {
                        clicked_playlist = Some(pl.id.clone());
                    }
                });
            }
        });

        if let Some(id) = clicked_playlist {
            self.open_playlist_detail(id);
        }
    }

    /// 歌单详情页。
    pub(super) fn render_playlist_detail_view(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        if self.state.detail_playlist_loading && self.state.detail_playlist.is_none() {
            self.render_loading_row(ui, palette, &t!("Loading playlist…"));
            return;
        }
        if let Some(err) = self.state.detail_playlist_error.clone() {
            let danger = ui.theme().danger;
            ui.text(err).text_size(13).text_color(danger);
            return;
        }
        let Some(details) = self.state.detail_playlist.clone() else {
            return;
        };

        let bmp = self.browsing_cover_bitmap(details.playlist.cover_art.as_deref());
        let mut play_all = false;
        let mut shuffle_play = false;

        ui.row()
            .w_fill()
            .p(22)
            .gap(22)
            .items_center()
            .rounded(16)
            .bg(palette.raised)
            .border(1, palette.border)
            .children(|ui| {
                render_cover_art(
                    ui,
                    bmp.as_ref(),
                    &details.playlist.id,
                    160.0,
                    14.0,
                    40.0,
                    palette,
                );
                ui.column().w(Sizing::FILL).gap(6).children(|ui| {
                    ui.text(t!("Playlist"))
                        .text_size(12)
                        .font_medium()
                        .text_color(palette.brand);
                    ui.text(&details.playlist.name)
                        .text_size(28)
                        .font_bold()
                        .text_color(palette.text);
                    ui.text(format_args!(
                        "{} {}",
                        details.songs.len(),
                        t!("tracks")
                    ))
                    .text_size(13)
                    .text_color(palette.text_secondary);
                    ui.row().pt(6).gap(8).children(|ui| {
                        if !details.songs.is_empty() {
                            if ui
                                .button(t!("Play all"))
                                .icon(CpuiIcon::Play)
                                .primary()
                                .small()
                                .clicked()
                            {
                                play_all = true;
                            }
                            if ui
                                .button(t!("Shuffle"))
                                .icon(CpuiIcon::Shuffle)
                                .outline()
                                .small()
                                .clicked()
                            {
                                shuffle_play = true;
                            }
                        }
                    });
                });
            });

        if play_all {
            self.play_queue(details.songs.clone(), 0);
        }
        if shuffle_play {
            self.state.player.shuffle = true;
            self.persist_config();
            self.play_queue(details.songs.clone(), 0);
        }

        self.render_song_list(ui, palette, &details.songs);
    }

    /// 全库搜索页（输入框 + 分类筛选 + 歌曲/专辑/艺人结果）。
    pub(super) fn render_search_view(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let mut submit = false;
        let mut clear = false;

        ui.column().w_fill().gap(12).children(|ui| {
            ui.text(t!("Search"))
                .text_size(28)
                .font_bold()
                .text_color(palette.text);
            ui.text(t!("Find music across the entire server library."))
                .text_size(13)
                .text_color(palette.text_secondary);

            ui.row().w_fill().max_w(720).gap(8).items_center().children(|ui| {
                let input = ui
                    .text_input(&mut self.state.search_query)
                    .icon(CpuiIcon::Search)
                    .placeholder(t!("Search songs, albums, artists…"))
                    .w(Sizing::FILL);
                if input.submitted() {
                    submit = true;
                }
                if !self.state.search_query.is_empty()
                    && ui
                        .button(t!("Clear"))
                        .icon(CpuiIcon::Close)
                        .ghost()
                        .icon_only()
                        .tooltip(t!("Clear"))
                        .clicked()
                {
                    clear = true;
                }
                if ui
                    .button(t!("Search"))
                    .primary()
                    .loading(self.state.search_loading)
                    .clicked()
                {
                    submit = true;
                }
            });
        });

        if clear {
            self.state.search_query.clear();
            self.state.search_results = None;
            self.state.search_error = None;
        }
        if submit {
            self.submit_search();
        }

        if let Some(err) = self.state.search_error.clone() {
            let danger = ui.theme().danger;
            ui.text(err).text_size(13).text_color(danger);
        }

        let Some(results) = self.state.search_results.clone() else {
            if !self.state.search_loading {
                self.render_empty_card(
                    ui,
                    palette,
                    CpuiIcon::Search,
                    &t!("Search your library"),
                    &t!("Type a song title, artist name, or album and press Enter."),
                );
            }
            return;
        };

        // 分类筛选栏
        let filter = self.state.search_filter;
        ui.row().gap(6).children(|ui| {
            for item in SearchFilter::ALL {
                let active = item == filter;
                let count = match item {
                    SearchFilter::All => {
                        results.songs.len() + results.albums.len() + results.artists.len()
                    }
                    SearchFilter::Songs => results.songs.len(),
                    SearchFilter::Albums => results.albums.len(),
                    SearchFilter::Artists => results.artists.len(),
                };
                let label = format!("{} ({count})", item.label());
                let btn = ui.button(label).small();
                let clicked = if active {
                    btn.primary().clicked()
                } else {
                    btn.outline().clicked()
                };
                if clicked {
                    self.state.search_filter = item;
                }
            }
        });

        let show_artists = matches!(self.state.search_filter, SearchFilter::All | SearchFilter::Artists);
        let show_albums = matches!(self.state.search_filter, SearchFilter::All | SearchFilter::Albums);
        let show_songs = matches!(self.state.search_filter, SearchFilter::All | SearchFilter::Songs);

        if show_artists && !results.artists.is_empty() {
            ui.column().w_fill().gap(10).children(|ui| {
                ui.text(t!("Artists"))
                    .text_size(18)
                    .font_semibold()
                    .text_color(palette.text);
                self.render_artist_grid(ui, palette, &results.artists);
            });
        }

        if show_albums && !results.albums.is_empty() {
            self.render_album_shelf(ui, palette, &t!("Albums"), &results.albums);
        }

        if show_songs && !results.songs.is_empty() {
            ui.column().w_fill().gap(10).children(|ui| {
                ui.text(t!("Songs"))
                    .text_size(18)
                    .font_semibold()
                    .text_color(palette.text);
                self.render_song_list(ui, palette, &results.songs);
            });
        }

        if results.songs.is_empty() && results.albums.is_empty() && results.artists.is_empty() {
            self.render_empty_card(
                ui,
                palette,
                CpuiIcon::Search,
                &t!("No matches"),
                &t!("Try another keyword or check spelling."),
            );
        }
    }

    // ─── 通用网格与歌曲列表组件 ──────────────────────────────────────────────────

    pub(super) fn render_album_grid(
        &mut self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        albums: &[Album],
    ) {
        let mut clicked_album: Option<Album> = None;
        let bitmaps: Vec<Option<Bitmap>> = albums
            .iter()
            .map(|a| self.browsing_cover_bitmap(a.cover_art.as_deref()))
            .collect();

        ui.flow().w_fill().gap(14).children(|ui| {
            for (album, bmp) in albums.iter().zip(bitmaps.iter()) {
                ui.key(&album.id, |ui| {
                    let (_, resp) = ui
                        .column()
                        .w(168)
                        .p(10)
                        .gap(8)
                        .rounded(12)
                        .bg(palette.raised)
                        .border(1, palette.border)
                        .hover(|s| s.bg(palette.sunken))
                        .children_with_response(|ui| {
                            render_cover_art(
                                ui,
                                bmp.as_ref(),
                                &album.id,
                                146.0,
                                10.0,
                                34.0,
                                palette,
                            );
                            ui.text(&album.name)
                                .text_size(13)
                                .font_semibold()
                                .text_color(palette.text)
                                .truncate();
                            let artist = if album.artist.trim().is_empty() {
                                "Unknown artist"
                            } else {
                                album.artist.as_str()
                            };
                            ui.text(artist)
                                .text_size(11)
                                .text_color(palette.text_muted)
                                .truncate();
                        });
                    if resp.hovered() {
                        ui.set_cursor(CursorIcon::Pointer);
                    }
                    if resp.clicked() {
                        clicked_album = Some(album.clone());
                    }
                });
            }
        });

        if let Some(album) = clicked_album {
            self.open_album_detail(album);
        }
    }

    pub(super) fn render_artist_grid(
        &mut self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        artists: &[Artist],
    ) {
        let mut clicked_artist: Option<Artist> = None;
        let bitmaps: Vec<Option<Bitmap>> = artists
            .iter()
            .map(|a| self.browsing_cover_bitmap(a.cover_art.as_deref()))
            .collect();

        ui.flow().w_fill().gap(14).children(|ui| {
            for (artist, bmp) in artists.iter().zip(bitmaps.iter()) {
                ui.key(&artist.id, |ui| {
                    let (_, resp) = ui
                        .column()
                        .w(152)
                        .p(12)
                        .gap(8)
                        .items_center()
                        .rounded(12)
                        .bg(palette.raised)
                        .border(1, palette.border)
                        .hover(|s| s.bg(palette.sunken))
                        .children_with_response(|ui| {
                            render_cover_art(
                                ui,
                                bmp.as_ref(),
                                &artist.id,
                                104.0,
                                52.0,
                                30.0,
                                palette,
                            );
                            ui.text(&artist.name)
                                .text_size(13)
                                .font_semibold()
                                .text_color(palette.text)
                                .truncate();
                            if let Some(albums) = artist.album_count {
                                ui.text(format_args!("{albums} {}", t!("albums")))
                                    .text_size(11)
                                    .text_color(palette.text_muted);
                            }
                        });
                    if resp.hovered() {
                        ui.set_cursor(CursorIcon::Pointer);
                    }
                    if resp.clicked() {
                        clicked_artist = Some(artist.clone());
                    }
                });
            }
        });

        if let Some(artist) = clicked_artist {
            self.open_artist_detail(artist);
        }
    }

    fn render_loading_row(&self, ui: &mut Ui<'_>, palette: &AppPalette, message: &str) {
        ui.row().p(24).gap(10).items_center().children(|ui| {
            ui.spinner();
            ui.text(message)
                .text_size(13)
                .text_color(palette.text_muted);
        });
    }

    fn render_empty_card(
        &self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        icon: CpuiIcon,
        title: &str,
        description: &str,
    ) {
        ui.column()
            .w_fill()
            .p(36)
            .gap(10)
            .items_center()
            .bg(palette.raised)
            .border(1, palette.border)
            .rounded(14)
            .children(|ui| {
                ui.icon(icon).size(32).text_color(palette.brand);
                ui.text(title)
                    .text_size(16)
                    .font_semibold()
                    .text_color(palette.text);
                ui.text(description)
                    .text_size(13)
                    .text_color(palette.text_muted);
            });
    }
}
