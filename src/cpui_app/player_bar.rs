//! 底部播放控制条：真实曲目信息、传输按钮、可拖拽进度条（含缓冲/卡顿/重试反馈）、技术规格与音量控制。

use cpui::{Color, CursorIcon, IconName as CpuiIcon, Rect, Response, Side, Sizing, Ui, Widget};
use rust_i18n::t;

use crate::models::{FavoriteKind, RepeatMode};

use super::covers::render_cover_art;
use super::shell::ShellLayout;
use super::state::{format_duration_or_remaining, format_time};
use super::theme::{metrics, AppPalette};
use super::CpuiNavidromeApp;

impl CpuiNavidromeApp {
    /// 渲染悬浮在主内容之上的半透明玻璃质感播放控制条（1:1 复刻原版 `translucent_surface`）。
    pub(super) fn render_player_bar(
        &mut self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        layout: &ShellLayout,
        window_width: f32,
        cover_tint: Option<Color>,
    ) {
        let compact = layout.compact;
        let show_technical_chip = window_width >= metrics::WIDE_CHIP_BREAKPOINT;
        let is_dark = ui.theme().is_dark();

        // 半透明基底：叠加轻微封面主色染色，让滚动内容在播放条下方柔和透出
        let tinted_base = match cover_tint {
            Some(accent) => palette
                .player_surface
                .mix(accent, if is_dark { 0.12 } else { 0.08 }),
            None => palette.player_surface,
        };
        let glass_bg = tinted_base.alpha(if is_dark { 0.84 } else { 0.86 });
        let glass_border = if is_dark {
            Color::hex(0xFFFFFF).alpha(0.12)
        } else {
            palette.border.alpha(0.85)
        };

        ui.column()
            .w_fill()
            .self_end()
            .px(layout.player_margin)
            .pb(layout.player_margin)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .h(layout.player_height)
                    .px(if compact { 10 } else { 14 })
                    .gap(if compact { 10 } else { 14 })
                    .items_center()
                    .justify_between()
                    .bg(glass_bg)
                    .border(1, glass_border)
                    .rounded(18)
                    .overflow_hidden()
                    .shadow_lg()
                    .children(|ui| {
                        self.render_player_track(ui, palette, compact, window_width);
                        self.render_player_center(ui, palette, compact);
                        self.render_player_actions(ui, palette, compact, show_technical_chip);
                    });
            });
    }

    /// 左侧：真实封面、歌曲名与艺人；点击进入/退出正在播放页。
    fn render_player_track(
        &mut self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        compact: bool,
        window_width: f32,
    ) {
        let width = if compact {
            184.0
        } else if window_width < metrics::WIDE_CHIP_BREAKPOINT {
            224.0
        } else {
            248.0
        };
        let cover_size = if compact { 40.0 } else { 48.0 };
        let song = self.state.current_song().cloned();
        let cover_bmp = song
            .as_ref()
            .and_then(|s| self.song_cover_bitmap(s))
            .or_else(|| self.default_cover_bitmap());

        let (_, resp) = ui
            .row()
            .w(width)
            .p(4)
            .gap(if compact { 8 } else { 12 })
            .items_center()
            .rounded(10)
            .overflow_hidden()
            .hover(|s| s.bg(palette.sunken))
            .children_with_response(|ui| {
                let fallback_id = song.as_ref().map(|s| s.id.as_str()).unwrap_or("empty");
                render_cover_art(
                    ui,
                    cover_bmp.as_ref(),
                    fallback_id,
                    cover_size,
                    10.0,
                    20.0,
                    palette,
                );

                ui.column().w(Sizing::FILL).gap(2).children(|ui| {
                    if let Some(ref song) = song {
                        ui.text(&song.title)
                            .text_size(14)
                            .font_semibold()
                            .text_color(palette.text)
                            .truncate();
                        ui.text(&song.artist)
                            .text_size(12)
                            .text_color(palette.text_muted)
                            .truncate();
                    } else {
                        ui.text(t!("No track playing"))
                            .text_size(14)
                            .font_semibold()
                            .text_color(palette.text)
                            .truncate();
                        ui.text(t!("Choose a song from your library."))
                            .text_size(12)
                            .text_color(palette.text_muted)
                            .truncate();
                    }
                });
            });

        if song.is_some() {
            if resp.hovered() {
                ui.set_cursor(CursorIcon::Pointer);
            }
            if resp.clicked() {
                self.state.toggle_now_playing();
            }
        }
    }

    /// 中央：传输控制按钮与真实播放进度条。
    fn render_player_center(&mut self, ui: &mut Ui<'_>, palette: &AppPalette, compact: bool) {
        ui.column()
            .w(Sizing::FILL)
            .max_w(620)
            .gap(if compact { 2 } else { 4 })
            .items_center()
            .children(|ui| {
                self.render_transport_controls(ui, palette, compact);
                self.render_progress_bar(ui, palette);
            });
    }

    fn render_transport_controls(
        &mut self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        compact: bool,
    ) {
        let play_size = if compact { 34.0 } else { 38.0 };

        ui.row()
            .gap(if compact { 6 } else { 10 })
            .items_center()
            .children(|ui| {
                let shuffle_active = self.state.player.shuffle;
                if ui
                    .add(AccentIconButton {
                        palette: *palette,
                        icon: CpuiIcon::Shuffle,
                        active: shuffle_active,
                        box_size: 28.0,
                        icon_size: 15.0,
                        badge: None,
                    })
                    .tooltip(if shuffle_active {
                        t!("Shuffle on")
                    } else {
                        t!("Shuffle off")
                    })
                    .clicked()
                {
                    self.state.toggle_shuffle();
                    self.persist_config();
                }

                if ui
                    .button(t!("Previous track"))
                    .icon(CpuiIcon::SkipBack)
                    .ghost()
                    .small()
                    .icon_only()
                    .tooltip(t!("Previous track"))
                    .clicked()
                {
                    self.skip_previous();
                }

                let is_playing = self.state.is_playing();
                if ui
                    .add(RoundPlayButton {
                        palette: *palette,
                        playing: is_playing,
                        size: play_size,
                        icon_size: if compact { 16.0 } else { 18.0 },
                    })
                    .tooltip(if is_playing {
                        t!("Pause (Space)")
                    } else {
                        t!("Play (Space)")
                    })
                    .clicked()
                {
                    self.toggle_playback();
                }

                if ui
                    .button(t!("Next track"))
                    .icon(CpuiIcon::SkipForward)
                    .ghost()
                    .small()
                    .icon_only()
                    .tooltip(t!("Next track"))
                    .clicked()
                {
                    self.skip_next();
                }

                let repeat = self.state.player.repeat;
                if ui
                    .add(AccentIconButton {
                        palette: *palette,
                        icon: CpuiIcon::Repeat,
                        active: repeat != RepeatMode::Off,
                        box_size: 28.0,
                        icon_size: 15.0,
                        badge: (repeat == RepeatMode::One).then_some("1"),
                    })
                    .tooltip(repeat.tooltip())
                    .clicked()
                {
                    self.state.cycle_repeat();
                    self.persist_config();
                }
            });
    }

    fn render_progress_bar(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let duration = self.state.current_duration_secs();
        let position = self.state.current_position_secs().min(duration.max(0.0));
        let buffered = self.state.current_buffered_secs().min(duration.max(0.0));
        let show_remaining = self.state.player.show_remaining_time;
        let stall = self.state.player.playback.stall;
        let resolving = self.state.player.resolving;
        let error = self.state.playback_error().map(str::to_string);

        let play_frac = if duration > 0.0 {
            (position / duration).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let buf_frac = if duration > 0.0 {
            (buffered / duration).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let mut retry_clicked = false;
        let mut seek_target: Option<f32> = None;
        let danger = ui.theme().danger;

        ui.row()
            .w_fill()
            .h(20)
            .gap(8)
            .items_center()
            .children(|ui| {
                if resolving {
                    ui.row()
                        .px(6)
                        .h(18)
                        .gap(4)
                        .items_center()
                        .rounded(6)
                        .bg(palette.brand_soft)
                        .children(|ui| {
                            ui.text(t!("Loading…"))
                                .text_size(11)
                                .text_color(palette.brand);
                        });
                } else if let Some(stall_dur) = stall {
                    let secs = stall_dur.as_secs();
                    let label = if secs >= 2 {
                        format!("{} {secs}s", t!("Buffering"))
                    } else {
                        t!("Buffering").to_string()
                    };
                    ui.row()
                        .px(6)
                        .h(18)
                        .gap(4)
                        .items_center()
                        .rounded(6)
                        .bg(palette.brand_soft)
                        .children(|ui| {
                            ui.text(label).text_size(11).text_color(palette.brand);
                        });
                } else if let Some(ref err_msg) = error {
                    let summary = err_msg
                        .split_once(": ")
                        .map_or(err_msg.as_str(), |(head, _)| head);
                    ui.row().gap(4).items_center().children(|ui| {
                        ui.icon(CpuiIcon::Warning)
                            .size(12)
                            .text_color(danger);
                        ui.text(summary)
                            .text_size(11)
                            .text_color(danger)
                            .truncate();
                        if ui.button(t!("Retry")).ghost().small().clicked() {
                            retry_clicked = true;
                        }
                    });
                }

                ui.row().w(40).justify_end().children(|ui| {
                    ui.text(format_time(position))
                        .text_size(11)
                        .mono()
                        .text_color(palette.text_muted);
                });

                let accent = palette.brand;
                let track_bg = palette.border;
                let thumb_border = palette.player_surface;
                let canvas = ui.canvas(Sizing::FILL, 18).paint(|p| {
                    let (w, h) = p.size();
                    if w <= 0.0 || h <= 0.0 {
                        return;
                    }
                    let state = p.response();
                    let interactive = state.hovered() || state.pressed();
                    let track_h = if interactive { 5.0 } else { 4.0 };
                    let y = (h - track_h) / 2.0;
                    let radius = track_h / 2.0;

                    p.rounded(Rect::new(0.0, y, w, track_h), radius, track_bg);

                    if buf_frac > 0.0 {
                        let buf_w = (w * buf_frac).max(track_h);
                        p.rounded(Rect::new(0.0, y, buf_w, track_h), radius, accent.alpha(0.24));
                    }

                    let knob_x = (w * play_frac).clamp(0.0, w);
                    if play_frac > 0.0 {
                        p.rounded(
                            Rect::new(0.0, y, knob_x.max(track_h), track_h),
                            radius,
                            accent,
                        );
                    }

                    if interactive && duration > 0.0 {
                        let r = if state.pressed() { 6.5 } else { 5.5 };
                        let cx = knob_x.clamp(r, (w - r).max(r));
                        let cy = h / 2.0;
                        p.rounded(
                            Rect::new(cx - r - 1.0, cy - r - 1.0, (r + 1.0) * 2.0, (r + 1.0) * 2.0),
                            r + 1.0,
                            thumb_border,
                        );
                        p.rounded(Rect::new(cx - r, cy - r, r * 2.0, r * 2.0), r, accent);
                    }
                });

                if duration > 0.0 {
                    ui.grab(&canvas);
                    if canvas.hovered() || canvas.pressed() {
                        ui.set_cursor(CursorIcon::Pointer);
                    }
                    if canvas.pressed() {
                        if let Some((px, _)) = ui.pointer() {
                            let rect = canvas.rect();
                            if rect.w > 0.0 {
                                let ratio = ((px - rect.x) / rect.w).clamp(0.0, 1.0);
                                seek_target = Some(ratio * duration);
                            }
                        }
                    }
                }

                let duration_label =
                    format_duration_or_remaining(position, duration, show_remaining);
                let (_, dur_resp) = ui
                    .row()
                    .w(44)
                    .px(4)
                    .py(2)
                    .rounded(6)
                    .hover(|s| s.bg(palette.sunken))
                    .children_with_response(|ui| {
                        ui.text(duration_label)
                            .text_size(11)
                            .mono()
                            .text_color(palette.text_muted);
                    });
                if dur_resp.hovered() {
                    ui.set_cursor(CursorIcon::Pointer);
                }
                if dur_resp.clicked() {
                    self.state.player.show_remaining_time = !self.state.player.show_remaining_time;
                    self.persist_config();
                }
            });

        if let Some(secs) = seek_target {
            self.seek_to(secs);
        }
        if retry_clicked {
            self.start_current_track();
        }
    }

    /// 右侧：音频格式标签、收藏、歌词、均衡器、播放队列与音量控制。
    fn render_player_actions(
        &mut self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        compact: bool,
        show_technical_chip: bool,
    ) {
        let current_song = self.state.current_song().cloned();
        let format_chip = self.state.current_format_chip();

        ui.row()
            .gap(4)
            .items_center()
            .justify_end()
            .children(|ui| {
                if show_technical_chip {
                    if let Some((fmt, _detail)) = format_chip {
                        ui.row()
                            .h(20)
                            .px(8)
                            .items_center()
                            .rounded_full()
                            .bg(palette.brand_soft)
                            .border(1, palette.brand.alpha(0.22))
                            .children(|ui| {
                                ui.text(fmt)
                                    .text_size(11)
                                    .font_medium()
                                    .text_color(palette.brand);
                            });
                    }
                }

                if let Some(ref song) = current_song {
                    let is_fav = self.state.is_starred(FavoriteKind::Song, &song.id);
                    if ui
                        .add(AccentIconButton {
                            palette: *palette,
                            icon: CpuiIcon::Heart,
                            active: is_fav,
                            box_size: 28.0,
                            icon_size: 15.0,
                            badge: None,
                        })
                        .tooltip(if is_fav {
                            t!("Remove from favorites")
                        } else {
                            t!("Add to favorites")
                        })
                        .clicked()
                    {
                        self.toggle_current_favorite();
                    }
                }

                let lyrics_open = self.state.player.desktop_lyrics_open;
                if ui
                    .add(AccentIconButton {
                        palette: *palette,
                        icon: CpuiIcon::Quote,
                        active: lyrics_open,
                        box_size: 28.0,
                        icon_size: 15.0,
                        badge: None,
                    })
                    .tooltip(if lyrics_open {
                        t!("Close desktop lyrics")
                    } else {
                        t!("Desktop lyrics")
                    })
                    .clicked()
                {
                    self.toggle_overlay_lyrics(ui);
                }

                if !compact {
                    let eq_on = self.config.equalizer.enabled;
                    let eq_trigger = ui
                        .add(AccentIconButton {
                            palette: *palette,
                            icon: CpuiIcon::Settings,
                            active: eq_on,
                            box_size: 28.0,
                            icon_size: 15.0,
                            badge: None,
                        })
                        .tooltip(t!("Equalizer"))
                        .response();
                    ui.popover(&eq_trigger)
                        .side(Side::Top)
                        .w(380)
                        .children(|ui| {
                            ui.column().w_fill().gap(10).children(|ui| {
                                self.render_equalizer_controls(ui, palette);
                            });
                        });
                }

                let queue_open = self.state.queue_drawer_open;
                if ui
                    .add(AccentIconButton {
                        palette: *palette,
                        icon: CpuiIcon::List,
                        active: queue_open,
                        box_size: 28.0,
                        icon_size: 15.0,
                        badge: None,
                    })
                    .tooltip(t!("Queue"))
                    .clicked()
                {
                    self.state.queue_drawer_open = !self.state.queue_drawer_open;
                }

                self.render_volume_control(ui, palette, compact);
            });
    }

    fn render_volume_control(&mut self, ui: &mut Ui<'_>, palette: &AppPalette, compact: bool) {
        let vol_pct = (self.state.player.volume * 100.0).round() as u32;
        let vol_icon = if self.state.player.muted || vol_pct == 0 {
            CpuiIcon::VolumeOff
        } else if vol_pct < 50 {
            CpuiIcon::Volume
        } else {
            CpuiIcon::VolumeHigh
        };

        if compact {
            let trigger = ui
                .button(t!("Volume"))
                .icon(vol_icon)
                .ghost()
                .small()
                .icon_only()
                .tooltip(format_args!("{}: {}%", t!("Volume"), vol_pct))
                .response();
            ui.popover(&trigger).side(Side::Top).w(180).children(|ui| {
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    if ui
                        .button(t!("Mute"))
                        .icon(vol_icon)
                        .ghost()
                        .small()
                        .icon_only()
                        .tooltip(t!("Toggle mute"))
                        .clicked()
                    {
                        self.toggle_mute();
                    }
                    let mut slider_val = vol_pct;
                    if ui.slider(&mut slider_val, 0..=100).w_fill().changed() {
                        self.set_volume(slider_val as f32 / 100.0);
                    }
                    ui.text(format_args!("{vol_pct}%"))
                        .text_size(11)
                        .mono()
                        .text_color(palette.text_muted);
                });
            });
            return;
        }

        if ui
            .button(t!("Mute"))
            .icon(vol_icon)
            .ghost()
            .small()
            .icon_only()
            .tooltip(format_args!("{} ({}%)", t!("Volume"), vol_pct))
            .clicked()
        {
            self.toggle_mute();
        }

        let mut slider_val = vol_pct;
        if ui.slider(&mut slider_val, 0..=100).w(76).changed() {
            self.set_volume(slider_val as f32 / 100.0);
        }
    }
}

/// 带有莓红高亮激活态的紧凑图标切换按钮（实现 `Widget` 以支持原生 tooltip）。
struct AccentIconButton {
    palette: AppPalette,
    icon: CpuiIcon,
    active: bool,
    box_size: f32,
    icon_size: f32,
    badge: Option<&'static str>,
}

impl Widget for AccentIconButton {
    fn show(self, ui: &mut Ui<'_>) -> Response {
        let palette = self.palette;
        let active = self.active;
        let (_, resp) = ui
            .row()
            .size(self.box_size, self.box_size)
            .rounded(8)
            .when(active, |c| c.bg(palette.brand_soft))
            .hover(|s| {
                s.bg(if active {
                    palette.brand_soft
                } else {
                    palette.sunken
                })
            })
            .center()
            .children_with_response(|ui| {
                ui.icon(self.icon)
                    .size(self.icon_size)
                    .text_color(if active {
                        palette.brand
                    } else {
                        palette.text_secondary
                    });
                if let Some(badge) = self.badge {
                    ui.text(badge)
                        .text_size(10)
                        .font_bold()
                        .text_color(palette.brand);
                }
            });

        if resp.hovered() {
            ui.set_cursor(CursorIcon::Pointer);
        }
        resp
    }
}

/// 圆形品牌主色播放 / 暂停按钮。
struct RoundPlayButton {
    palette: AppPalette,
    playing: bool,
    size: f32,
    icon_size: f32,
}

impl Widget for RoundPlayButton {
    fn show(self, ui: &mut Ui<'_>) -> Response {
        let palette = self.palette;
        let (_, resp) = ui
            .row()
            .size(self.size, self.size)
            .rounded_full()
            .bg(palette.brand)
            .hover(|s| s.bg(palette.brand_hover))
            .active(|s| s.bg(palette.brand_active))
            .center()
            .children_with_response(|ui| {
                ui.icon(if self.playing {
                    CpuiIcon::Pause
                } else {
                    CpuiIcon::Play
                })
                .size(self.icon_size)
                .text_color(palette.on_brand);
            });

        if resp.hovered() {
            ui.set_cursor(CursorIcon::Pointer);
        }
        resp
    }
}
