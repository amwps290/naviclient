//! 1:1 歌曲列表：固定列头、点击列排序、宽屏独立专辑列、悬停与正在播放强调竖条、
//! 右键上下文菜单、更多操作菜单、队列插入与歌曲详情弹窗。

use cpui::{Bitmap, Color, CursorIcon, IconName as CpuiIcon, Side, Sizing, Ui};
use rust_i18n::t;

use crate::models::{Album, Artist, FavoriteKind, Song};

use super::covers::render_cover_art;
use super::state::{format_time, SongSortColumn, SongSortOrder};
use super::theme::AppPalette;
use super::CpuiNavidromeApp;

pub(super) const SONG_INFO_DIALOG_KEY: &str = "song-info";

impl CpuiNavidromeApp {
    /// 渲染 1:1 歌曲列表（带列头排序、封面缩略图、宽屏专辑列、收藏、右键/更多菜单）。
    pub(super) fn render_song_list(
        &mut self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        songs: &[Song],
    ) {
        if songs.is_empty() {
            return;
        }

        let is_dark = ui.theme().is_dark();
        let avail_w = ui.available_width();
        let show_album_col = avail_w >= 680.0;

        // 按当前列排序生成展示顺序（保留原索引，点击播放时按当前展示顺序入队）
        let mut ordered: Vec<Song> = songs.to_vec();
        if let Some((col, dir)) = self.state.song_sort {
            ordered.sort_by(|a, b| {
                let ord = match col {
                    SongSortColumn::Title => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
                    SongSortColumn::Album => a.album.to_lowercase().cmp(&b.album.to_lowercase()),
                    SongSortColumn::Duration => {
                        a.duration.unwrap_or(0).cmp(&b.duration.unwrap_or(0))
                    }
                };
                match dir {
                    SongSortOrder::Asc => ord,
                    SongSortOrder::Desc => ord.reverse(),
                }
            });
        }

        let current_song_id = self.state.current_song().map(|s| s.id.clone());
        let is_playing = self.state.is_playing();
        let bitmaps: Vec<Option<Bitmap>> = ordered
            .iter()
            .map(|s| self.song_cover_bitmap(s))
            .collect();
        let starred_flags: Vec<bool> = ordered
            .iter()
            .map(|s| self.state.is_starred(FavoriteKind::Song, &s.id))
            .collect();

        let header_border = if is_dark {
            Color::hex(0xFFFFFF).alpha(0.08)
        } else {
            palette.border.alpha(0.85)
        };
        let hover_bg = if is_dark {
            Color::hex(0xFFFFFF).alpha(0.045)
        } else {
            palette.sunken.opacity_fallback(0.82)
        };

        enum RowAction {
            PlayIndex(usize),
            PlayNext(Song),
            AddToQueue(Song),
            ToggleFavorite(String),
            OpenArtist(Artist),
            OpenAlbum(Album),
            CopyText(String),
            ShowInfo(Song),
        }

        let mut action: Option<RowAction> = None;
        let mut toggle_sort: Option<SongSortColumn> = None;
        let active_sort = self.state.song_sort;

        ui.column()
            .w_fill()
            .bg(palette.raised)
            .border(1, palette.border)
            .rounded(14)
            .p(8)
            .gap(2)
            .children(|ui| {
                // ── 固定列头（可点击切换排序） ─────────────────────────────────
                ui.row()
                    .w_fill()
                    .h(32)
                    .px(10)
                    .gap(12)
                    .items_center()
                    .children(|ui| {
                        ui.row().w(28).justify_center().children(|ui| {
                            ui.text("#").text_size(11).text_color(palette.text_muted);
                        });

                        // Title 列头
                        let (_, title_h) = ui
                            .row()
                            .w(Sizing::Grow(2.2))
                            .gap(4)
                            .items_center()
                            .children_with_response(|ui| {
                                render_sort_label(
                                    ui,
                                    palette,
                                    &t!("Title"),
                                    active_sort,
                                    SongSortColumn::Title,
                                );
                            });
                        if title_h.hovered() {
                            ui.set_cursor(CursorIcon::Pointer);
                        }
                        if title_h.clicked() {
                            toggle_sort = Some(SongSortColumn::Title);
                        }

                        // Album 列头（宽屏显示）
                        if show_album_col {
                            let (_, album_h) = ui
                                .row()
                                .w(Sizing::Grow(1.3))
                                .gap(4)
                                .items_center()
                                .children_with_response(|ui| {
                                    render_sort_label(
                                        ui,
                                        palette,
                                        &t!("Album"),
                                        active_sort,
                                        SongSortColumn::Album,
                                    );
                                });
                            if album_h.hovered() {
                                ui.set_cursor(CursorIcon::Pointer);
                            }
                            if album_h.clicked() {
                                toggle_sort = Some(SongSortColumn::Album);
                            }
                        }

                        // 操作列占位（收藏 + 更多）
                        ui.row().w(62);

                        // Duration 列头
                        let (_, dur_h) = ui
                            .row()
                            .w(52)
                            .gap(4)
                            .items_center()
                            .justify_end()
                            .children_with_response(|ui| {
                                render_sort_label(
                                    ui,
                                    palette,
                                    &t!("Duration"),
                                    active_sort,
                                    SongSortColumn::Duration,
                                );
                            });
                        if dur_h.hovered() {
                            ui.set_cursor(CursorIcon::Pointer);
                        }
                        if dur_h.clicked() {
                            toggle_sort = Some(SongSortColumn::Duration);
                        }
                    });

                ui.column().w_fill().h(1).bg(header_border);

                // ── 歌曲行 ────────────────────────────────────────────────────
                for (idx, ((song, bmp), &is_fav)) in ordered
                    .iter()
                    .zip(bitmaps.iter())
                    .zip(starred_flags.iter())
                    .enumerate()
                {
                    let active = current_song_id.as_deref() == Some(song.id.as_str());
                    let position_label = {
                        let track = song.track.filter(|&t| t > 0).unwrap_or((idx + 1) as i32);
                        match song.disc.filter(|&d| d > 1) {
                            Some(disc) => format!("{disc}-{track}"),
                            None => track.to_string(),
                        }
                    };

                    ui.key((&song.id, idx), |ui| {
                        let (_, row_resp) = ui
                            .row()
                            .w_fill()
                            .h(54)
                            .px(10)
                            .gap(12)
                            .items_center()
                            .rounded(10)
                            .when(active, |c| c.bg(palette.brand_soft))
                            .when(!active, |c| c.hover(|s| s.bg(hover_bg)))
                            .children_with_response(|ui| {
                                // 左侧当前播放强调竖条 + 序号/播放指示
                                ui.row().w(28).gap(4).items_center().children(|ui| {
                                    ui.column()
                                        .w(3)
                                        .h(22)
                                        .rounded_full()
                                        .bg(if active {
                                            palette.brand
                                        } else {
                                            palette.page.alpha(0.0)
                                        });
                                    ui.row().w(21).justify_center().children(|ui| {
                                        if active {
                                            ui.icon(if is_playing {
                                                CpuiIcon::Pause
                                            } else {
                                                CpuiIcon::Play
                                            })
                                            .size(13)
                                            .text_color(palette.brand);
                                        } else {
                                            ui.text(&position_label)
                                                .text_size(12)
                                                .mono()
                                                .text_color(palette.text_muted);
                                        }
                                    });
                                });

                                // Title 列：封面 + 歌名 + 艺人（+ 格式徽章）
                                ui.row()
                                    .w(Sizing::Grow(2.2))
                                    .gap(10)
                                    .items_center()
                                    .children(|ui| {
                                        render_cover_art(
                                            ui,
                                            bmp.as_ref(),
                                            &song.id,
                                            38.0,
                                            7.0,
                                            15.0,
                                            palette,
                                        );
                                        ui.column().w(Sizing::FILL).gap(2).children(|ui| {
                                            ui.row().w_fill().gap(6).items_center().children(|ui| {
                                                ui.text(&song.title)
                                                    .text_size(14)
                                                    .font_semibold()
                                                    .text_color(if active {
                                                        palette.brand
                                                    } else {
                                                        palette.text
                                                    })
                                                    .truncate();
                                                if let Some(ref suffix) = song.suffix {
                                                    if !suffix.trim().is_empty() {
                                                        ui.row()
                                                            .px(6)
                                                            .py(1)
                                                            .rounded_full()
                                                            .bg(palette.sunken)
                                                            .children(|ui| {
                                                                ui.text(suffix.to_ascii_uppercase())
                                                                    .text_size(10)
                                                                    .font_medium()
                                                                    .text_color(palette.text_muted);
                                                            });
                                                    }
                                                }
                                            });
                                            let subtitle = if show_album_col {
                                                song.artist.clone()
                                            } else if song.album.trim().is_empty() {
                                                song.artist.clone()
                                            } else {
                                                format!("{} · {}", song.artist, song.album)
                                            };
                                            ui.text(subtitle)
                                                .text_size(12)
                                                .text_color(palette.text_muted)
                                                .truncate();
                                        });
                                    });

                                // Album 独立列（宽屏显示，可点击跳转专辑详情）
                                if show_album_col {
                                    let album_text = if song.album.trim().is_empty() {
                                        t!("Unknown album").to_string()
                                    } else {
                                        song.album.clone()
                                    };
                                    let (_, alb_resp) = ui
                                        .row()
                                        .w(Sizing::Grow(1.3))
                                        .px(4)
                                        .py(2)
                                        .rounded(6)
                                        .hover(|s| s.bg(palette.sunken))
                                        .children_with_response(|ui| {
                                            ui.text(album_text)
                                                .text_size(13)
                                                .text_color(palette.text_secondary)
                                                .truncate();
                                        });
                                    if song.album_id.is_some() {
                                        if alb_resp.hovered() {
                                            ui.set_cursor(CursorIcon::Pointer);
                                        }
                                        if alb_resp.clicked() {
                                            if let Some(album_id) = song.album_id.clone() {
                                                action = Some(RowAction::OpenAlbum(Album {
                                                    id: album_id,
                                                    name: song.album.clone(),
                                                    artist: song.artist.clone(),
                                                    artist_id: song.artist_id.clone(),
                                                    cover_art: song.cover_art.clone(),
                                                    ..Default::default()
                                                }));
                                            }
                                        }
                                    }
                                }

                                // 操作列：收藏心形 + 更多菜单 `...`
                                ui.row().w(62).gap(4).items_center().justify_end().children(|ui| {
                                    let (_, fav_resp) = ui
                                        .row()
                                        .size(28, 28)
                                        .rounded(6)
                                        .hover(|s| s.bg(palette.sunken))
                                        .center()
                                        .children_with_response(|ui| {
                                            ui.icon(CpuiIcon::Heart).size(14).text_color(if is_fav {
                                                palette.brand
                                            } else {
                                                palette.text_muted
                                            });
                                        });
                                    if fav_resp.hovered() {
                                        ui.set_cursor(CursorIcon::Pointer);
                                    }
                                    if fav_resp.clicked() {
                                        action = Some(RowAction::ToggleFavorite(song.id.clone()));
                                    }

                                    let more_btn = ui
                                        .button(t!("More"))
                                        .icon(CpuiIcon::More)
                                        .ghost()
                                        .small()
                                        .icon_only()
                                        .tooltip(t!("More actions"))
                                        .response();
                                    ui.dropdown_menu(&more_btn)
                                        .side(Side::Bottom)
                                        .children(|ui| {
                                            if ui.menu_item(t!("Play now")).icon(CpuiIcon::Play).clicked() {
                                                action = Some(RowAction::PlayIndex(idx));
                                            }
                                            if ui.menu_item(t!("Play next")).icon(CpuiIcon::SkipForward).clicked() {
                                                action = Some(RowAction::PlayNext(song.clone()));
                                            }
                                            if ui.menu_item(t!("Add to queue")).icon(CpuiIcon::Plus).clicked() {
                                                action = Some(RowAction::AddToQueue(song.clone()));
                                            }
                                            ui.menu_separator();
                                            if ui
                                                .menu_item(if is_fav {
                                                    t!("Remove from favorites")
                                                } else {
                                                    t!("Add to favorites")
                                                })
                                                .icon(CpuiIcon::Heart)
                                                .clicked()
                                            {
                                                action = Some(RowAction::ToggleFavorite(song.id.clone()));
                                            }
                                            if song.artist_id.is_some()
                                                && ui.menu_item(t!("Go to artist")).icon(CpuiIcon::Users).clicked()
                                            {
                                                if let Some(artist_id) = song.artist_id.clone() {
                                                    action = Some(RowAction::OpenArtist(Artist {
                                                        id: artist_id,
                                                        name: song.artist.clone(),
                                                        album_count: None,
                                                        cover_art: None,
                                                    }));
                                                }
                                            }
                                            if song.album_id.is_some()
                                                && ui.menu_item(t!("Go to album")).icon(CpuiIcon::Layers).clicked()
                                            {
                                                if let Some(album_id) = song.album_id.clone() {
                                                    action = Some(RowAction::OpenAlbum(Album {
                                                        id: album_id,
                                                        name: song.album.clone(),
                                                        artist: song.artist.clone(),
                                                        artist_id: song.artist_id.clone(),
                                                        cover_art: song.cover_art.clone(),
                                                        ..Default::default()
                                                    }));
                                                }
                                            }
                                            ui.menu_separator();
                                            if ui.menu_item(t!("Copy title & artist")).icon(CpuiIcon::Copy).clicked() {
                                                let text = if song.artist.trim().is_empty() {
                                                    song.title.clone()
                                                } else {
                                                    format!("{} - {}", song.title, song.artist)
                                                };
                                                action = Some(RowAction::CopyText(text));
                                            }
                                            if ui.menu_item(t!("Song info…")).icon(CpuiIcon::Info).clicked() {
                                                action = Some(RowAction::ShowInfo(song.clone()));
                                            }
                                        });
                                });

                                // 时长列
                                let dur = song.duration.unwrap_or_default().max(0) as f32;
                                ui.row().w(52).justify_end().children(|ui| {
                                    ui.text(format_time(dur))
                                        .text_size(12)
                                        .mono()
                                        .text_color(palette.text_muted);
                                });
                            });

                        // 右键上下文菜单
                        ui.context_menu(&row_resp).children(|ui| {
                            if ui.menu_item(t!("Play now")).icon(CpuiIcon::Play).clicked() {
                                action = Some(RowAction::PlayIndex(idx));
                            }
                            if ui.menu_item(t!("Play next")).icon(CpuiIcon::SkipForward).clicked() {
                                action = Some(RowAction::PlayNext(song.clone()));
                            }
                            if ui.menu_item(t!("Add to queue")).icon(CpuiIcon::Plus).clicked() {
                                action = Some(RowAction::AddToQueue(song.clone()));
                            }
                            ui.menu_separator();
                            if ui
                                .menu_item(if is_fav {
                                    t!("Remove from favorites")
                                } else {
                                    t!("Add to favorites")
                                })
                                .icon(CpuiIcon::Heart)
                                .clicked()
                            {
                                action = Some(RowAction::ToggleFavorite(song.id.clone()));
                            }
                            if ui.menu_item(t!("Song info…")).icon(CpuiIcon::Info).clicked() {
                                action = Some(RowAction::ShowInfo(song.clone()));
                            }
                        });

                        if row_resp.hovered() {
                            ui.set_cursor(CursorIcon::Pointer);
                        }
                        if row_resp.clicked() && action.is_none() {
                            action = Some(RowAction::PlayIndex(idx));
                        }
                    });
                }
            });

        if let Some(col) = toggle_sort {
            self.state.toggle_song_sort(col);
        }

        if let Some(act) = action {
            match act {
                RowAction::PlayIndex(idx) => {
                    let clicked_id = ordered[idx].id.clone();
                    if current_song_id.as_deref() == Some(clicked_id.as_str()) {
                        self.toggle_playback();
                    } else {
                        self.play_queue(ordered, idx);
                    }
                }
                RowAction::PlayNext(song) => {
                    self.play_song_next(song);
                }
                RowAction::AddToQueue(song) => {
                    self.enqueue_song(song);
                }
                RowAction::ToggleFavorite(id) => {
                    self.toggle_favorite_item(FavoriteKind::Song, &id);
                }
                RowAction::OpenArtist(artist) => {
                    self.open_artist_detail(artist);
                }
                RowAction::OpenAlbum(album) => {
                    self.open_album_detail(album);
                }
                RowAction::CopyText(text) => {
                    ui.copy_text(text);
                }
                RowAction::ShowInfo(song) => {
                    self.state.song_info_target = Some(song);
                    ui.open_dialog(SONG_INFO_DIALOG_KEY);
                }
            }
        }
    }

    /// 歌曲元数据详情弹窗（由歌曲右键菜单 / 更多菜单「Song info…」打开）。
    pub(super) fn render_song_info_dialog(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let Some(song) = self.state.song_info_target.clone() else {
            return;
        };
        let cover_bmp = self.song_cover_bitmap(&song);

        ui.dialog(SONG_INFO_DIALOG_KEY)
            .title(t!("Song info"))
            .children(|ui| {
                ui.column().w_fill().gap(14).children(|ui| {
                    ui.row().w_fill().gap(14).items_center().children(|ui| {
                        render_cover_art(ui, cover_bmp.as_ref(), &song.id, 68.0, 10.0, 22.0, palette);
                        ui.column().w(Sizing::FILL).gap(3).children(|ui| {
                            ui.text(&song.title)
                                .text_size(16)
                                .font_semibold()
                                .text_color(palette.text);
                            ui.text(&song.artist)
                                .text_size(13)
                                .text_color(palette.text_secondary);
                            if !song.album.trim().is_empty() {
                                ui.text(&song.album)
                                    .text_size(12)
                                    .text_color(palette.text_muted);
                            }
                        });
                    });

                    ui.separator();

                    let rows: Vec<(&str, String)> = [
                        ("Genre", song.genre.clone().unwrap_or_default()),
                        (
                            "Track",
                            song.track
                                .filter(|&t| t > 0)
                                .map(|t| match song.disc.filter(|&d| d > 1) {
                                    Some(d) => format!("Disc {d} · #{t}"),
                                    None => format!("#{t}"),
                                })
                                .unwrap_or_default(),
                        ),
                        (
                            "Duration",
                            song.duration
                                .filter(|&d| d > 0)
                                .map(|d| format_time(d as f32))
                                .unwrap_or_default(),
                        ),
                        (
                            "Format",
                            song.suffix
                                .as_deref()
                                .map(|s| s.to_ascii_uppercase())
                                .unwrap_or_default(),
                        ),
                        (
                            "Bitrate",
                            song.bit_rate
                                .filter(|&b| b > 0)
                                .map(|b| format!("{b} kbps"))
                                .unwrap_or_default(),
                        ),
                        (
                            "Size",
                            song.size
                                .filter(|&s| s > 0)
                                .map(|s| format!("{:.2} MB", s as f64 / (1024.0 * 1024.0)))
                                .unwrap_or_default(),
                        ),
                        ("Path", song.path.clone().unwrap_or_default()),
                    ]
                    .into_iter()
                    .filter(|(_, v)| !v.trim().is_empty())
                    .collect();

                    ui.column().w_fill().gap(6).children(|ui| {
                        for (label, value) in rows {
                            ui.row().w_fill().gap(12).items_start().children(|ui| {
                                ui.row().w(84).children(|ui| {
                                    ui.text(label)
                                        .text_size(12)
                                        .font_medium()
                                        .text_color(palette.text_muted);
                                });
                                ui.text(value)
                                    .text_size(12)
                                    .text_color(palette.text)
                                    .selectable();
                            });
                        }
                    });

                    ui.row().w_fill().pt(6).justify_end().children(|ui| {
                        if ui.button(t!("Close")).primary().small().clicked() {
                            ui.close_dialog(SONG_INFO_DIALOG_KEY);
                        }
                    });
                });
            });
    }
}

fn render_sort_label(
    ui: &mut Ui<'_>,
    palette: &AppPalette,
    label: &str,
    active_sort: Option<(SongSortColumn, SongSortOrder)>,
    col: SongSortColumn,
) {
    let active = active_sort.filter(|(c, _)| *c == col);
    let color = if active.is_some() {
        palette.brand
    } else {
        palette.text_muted
    };
    ui.text(label).text_size(11).font_medium().text_color(color);
    if let Some((_, order)) = active {
        ui.icon(match order {
            SongSortOrder::Asc => CpuiIcon::ChevronUp,
            SongSortOrder::Desc => CpuiIcon::ChevronDown,
        })
        .size(12)
        .text_color(palette.brand);
    }
}

trait ColorAlphaExt {
    fn opacity_fallback(self, a: f32) -> Color;
}

impl ColorAlphaExt for Color {
    fn opacity_fallback(self, a: f32) -> Color {
        self.alpha(a)
    }
}
