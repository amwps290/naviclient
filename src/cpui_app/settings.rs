//! 1:1 分栏设置覆盖层与 10 段均衡器 Popover：
//! 音乐源 / 播放与音频 / 歌词 / 外观与语言 / 桌面与系统 / 快捷键 / 日志诊断。

use cpui::{Color, CursorIcon, IconName as CpuiIcon, Locale, Sizing, Ui};
use rust_i18n::t;

use crate::config;
use crate::lyrics::provider::ProviderId;
use crate::lyrics::LyricsPolicy;
use crate::models::{
    EqSettings, LanguagePreference, ThemePreference, TranscodingQuality, VolumeNormalization,
};
use crate::source::SourceId;

use super::backend::source_display_info;
use super::shell::ShellLayout;
use super::state::{ConnectionStatus, SettingsSection};
use super::theme::AppPalette;
use super::CpuiNavidromeApp;

impl CpuiNavidromeApp {
    /// 1:1 设置覆盖层：半透明暗色遮罩 + 居中双栏设置大卡片（点击背景遮罩或关闭按钮退出）。
    pub(super) fn render_settings_overlay(
        &mut self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        layout: &ShellLayout,
    ) {
        let is_dark = ui.theme().is_dark();
        let scrim = Color::hex(0x000000).alpha(if is_dark { 0.48 } else { 0.28 });

        let mut close_clicked = false;
        let (_, scrim_resp) = ui
            .column()
            .fill()
            .bg(scrim)
            .pt(20)
            .px(if layout.compact { 12 } else { 32 })
            .pb(layout.player_clearance() + 12.0)
            .center()
            .children_with_response(|ui| {
                // 设置主卡片
                ui.row()
                    .w_fill()
                    .h_fill()
                    .max_w(920)
                    .max_h(680)
                    .rounded(18)
                    .bg(palette.raised)
                    .border(1, palette.border)
                    .overflow_hidden()
                    .shadow_lg()
                    .children(|ui| {
                        // 左侧设置导航栏
                        self.render_settings_nav(ui, palette, layout.compact);
                        ui.column().w(1).h_fill().bg(palette.border.alpha(0.65));

                        // 右侧设置内容区
                        ui.column().fill().children(|ui| {
                            let section = self.state.settings_section;
                            // 顶部标题与关闭按钮
                            ui.row()
                                .w_fill()
                                .px(24)
                                .pt(20)
                                .pb(14)
                                .items_start()
                                .children(|ui| {
                                    ui.column().w(Sizing::FILL).gap(3).children(|ui| {
                                        ui.text(section.title())
                                            .text_size(20)
                                            .font_bold()
                                            .text_color(palette.text);
                                        ui.text(section.description())
                                            .text_size(12)
                                            .text_color(palette.text_secondary);
                                    });
                                    if ui
                                        .button(t!("Close"))
                                        .icon(CpuiIcon::Close)
                                        .ghost()
                                        .small()
                                        .icon_only()
                                        .tooltip(t!("Close (Esc)"))
                                        .clicked()
                                    {
                                        close_clicked = true;
                                    }
                                });
                            ui.column().w_fill().h(1).bg(palette.border.alpha(0.55));

                            // 滚动内容区
                            ui.scroll()
                                .fill()
                                .p(24)
                                .gap(18)
                                .children(|ui| match section {
                                    SettingsSection::Sources => {
                                        self.render_settings_sources(ui, palette);
                                    }
                                    SettingsSection::Playback => {
                                        self.render_settings_playback(ui, palette);
                                    }
                                    SettingsSection::Lyrics => {
                                        self.render_settings_lyrics(ui, palette);
                                    }
                                    SettingsSection::Appearance => {
                                        self.render_settings_appearance(ui, palette);
                                    }
                                    SettingsSection::Desktop => {
                                        self.render_settings_desktop(ui, palette);
                                    }
                                    SettingsSection::Shortcuts => {
                                        self.render_settings_shortcuts(ui, palette);
                                    }
                                    SettingsSection::Logs => {
                                        self.render_settings_logs(ui, palette);
                                    }
                                });
                        });
                    });
            });

        if close_clicked || scrim_resp.clicked() {
            self.state.settings_open = false;
        }
    }

    fn render_settings_nav(&mut self, ui: &mut Ui<'_>, palette: &AppPalette, compact: bool) {
        let nav_w = if compact { 56.0 } else { 196.0 };
        let current = self.state.settings_section;
        let mut next_section = None;

        ui.column()
            .w(nav_w)
            .h_fill()
            .p(if compact { 8 } else { 12 })
            .gap(4)
            .bg(palette.page)
            .children(|ui| {
                if !compact {
                    ui.row().px(10).pt(6).pb(10).children(|ui| {
                        ui.text(t!("Settings"))
                            .text_size(15)
                            .font_bold()
                            .text_color(palette.text);
                    });
                }

                for section in SettingsSection::ALL {
                    let active = section == current;
                    let label = section.title();
                    let icon = section.icon();
                    if compact {
                        let btn = ui
                            .button(&label)
                            .icon(icon)
                            .icon_only()
                            .w_fill()
                            .tooltip(&label);
                        if if active {
                            btn.primary().clicked()
                        } else {
                            btn.ghost().clicked()
                        } {
                            next_section = Some(section);
                        }
                    } else {
                        let color = if active {
                            palette.brand
                        } else {
                            palette.text_secondary
                        };
                        let (_, resp) = ui
                            .row()
                            .w_fill()
                            .h(34)
                            .px(10)
                            .gap(9)
                            .items_center()
                            .rounded(8)
                            .when(active, |c| c.bg(palette.brand_soft))
                            .when(!active, |c| c.hover(|s| s.bg(palette.sunken)))
                            .children_with_response(|ui| {
                                ui.icon(icon).size(15).text_color(color);
                                if active {
                                    ui.text(&label)
                                        .text_size(13)
                                        .font_semibold()
                                        .text_color(color)
                                        .truncate();
                                } else {
                                    ui.text(&label)
                                        .text_size(13)
                                        .text_color(color)
                                        .truncate();
                                }
                            });
                        if resp.hovered() {
                            ui.set_cursor(CursorIcon::Pointer);
                        }
                        if resp.clicked() {
                            next_section = Some(section);
                        }
                    }
                }
            });

        if let Some(sec) = next_section {
            self.state.settings_section = sec;
            if sec == SettingsSection::Playback {
                self.refresh_output_devices_and_cache();
            }
        }
    }

    // ─── 1. 音乐源设置 ──────────────────────────────────────────────────────────

    fn render_settings_sources(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let mut switch_target: Option<SourceId> = None;
        let mut reconnect_clicked = false;
        let mut connect_subsonic_clicked = false;
        let mut add_local_clicked = false;
        let danger = ui.theme().danger;

        let source_rows: Vec<(SourceId, String, &'static str, bool)> = self
            .config
            .sources
            .iter()
            .map(|profile| {
                let id = profile.id();
                let (label, kind) = source_display_info(&self.config, profile);
                let active = self.state.active_source_id.as_ref() == Some(&id);
                (id, label, kind, active)
            })
            .collect();

        // 连接状态条
        settings_card(ui, palette, |ui| {
            ui.row().w_fill().items_center().gap(10).children(|ui| {
                let dot = match &self.state.connection {
                    ConnectionStatus::Connected(_) => palette.online,
                    ConnectionStatus::Connecting => palette.warning,
                    ConnectionStatus::Failed(_) => danger,
                    ConnectionStatus::Disconnected => palette.text_muted,
                };
                ui.column().size(9, 9).rounded_full().bg(dot);
                ui.column().w(Sizing::FILL).gap(2).children(|ui| {
                    ui.text(&self.state.active_source_label)
                        .text_size(14)
                        .font_semibold()
                        .text_color(palette.text);
                    let detail = match &self.state.connection {
                        ConnectionStatus::Connected(info) => format!(
                            "{} {} · {}",
                            info.app_name.as_deref().unwrap_or("Server"),
                            info.display_version(),
                            t!("Connected")
                        ),
                        ConnectionStatus::Connecting => t!("Connecting…").to_string(),
                        ConnectionStatus::Failed(err) => err.clone(),
                        ConnectionStatus::Disconnected => t!("Not connected").to_string(),
                    };
                    ui.text(detail)
                        .text_size(12)
                        .text_color(if matches!(self.state.connection, ConnectionStatus::Failed(_)) {
                            danger
                        } else {
                            palette.text_secondary
                        });
                });
                if ui
                    .button(t!("Reconnect"))
                    .icon(CpuiIcon::Refresh)
                    .outline()
                    .small()
                    .clicked()
                {
                    reconnect_clicked = true;
                }
            });

            if !source_rows.is_empty() {
                ui.separator();
                ui.text(t!("Configured sources"))
                    .text_size(12)
                    .font_medium()
                    .text_color(palette.text_muted);

                ui.flow().w_fill().gap(8).children(|ui| {
                    for (id, label, kind, active) in &source_rows {
                        let (_, resp) = ui
                            .row()
                            .px(12)
                            .py(7)
                            .gap(8)
                            .items_center()
                            .rounded(10)
                            .border(
                                1,
                                if *active {
                                    palette.brand
                                } else {
                                    palette.border
                                },
                            )
                            .bg(if *active {
                                palette.brand_soft
                            } else {
                                palette.raised
                            })
                            .hover(|s| {
                                s.bg(if *active {
                                    palette.brand_soft
                                } else {
                                    palette.sunken
                                })
                            })
                            .children_with_response(|ui| {
                                ui.column().size(7, 7).rounded_full().bg(if *active {
                                    palette.brand
                                } else {
                                    palette.text_muted
                                });
                                ui.text(label)
                                    .text_size(13)
                                    .font_medium()
                                    .text_color(if *active {
                                        palette.brand
                                    } else {
                                        palette.text
                                    });
                                ui.text(*kind)
                                    .text_size(11)
                                    .text_color(palette.text_muted);
                            });
                        if resp.hovered() {
                            ui.set_cursor(CursorIcon::Pointer);
                        }
                        if resp.clicked() {
                            switch_target = Some(id.clone());
                        }
                    }
                });
            }
        });

        // Navidrome / OpenSubsonic 表单
        settings_card(ui, palette, |ui| {
            ui.text(t!("Navidrome / OpenSubsonic server"))
                .text_size(14)
                .font_semibold()
                .text_color(palette.text);
            ui.text(t!("Connect to a Navidrome, Gonic, Airsonic or OpenSubsonic-compatible server."))
                .text_size(12)
                .text_color(palette.text_muted);

            ui.column().w_fill().gap(8).children(|ui| {
                ui.text_input(&mut self.state.server_form.url)
                    .placeholder("http://127.0.0.1:4533")
                    .w_fill();
                ui.row().w_fill().gap(8).children(|ui| {
                    ui.text_input(&mut self.state.server_form.username)
                        .placeholder(t!("Username"))
                        .w(Sizing::FILL);
                    if ui
                        .text_input(&mut self.state.server_form.password)
                        .placeholder(t!("Password"))
                        .password()
                        .revealable()
                        .w(Sizing::FILL)
                        .submitted()
                    {
                        connect_subsonic_clicked = true;
                    }
                });
                ui.row().w_fill().justify_end().children(|ui| {
                    if ui
                        .button(t!("Save & Connect"))
                        .icon(CpuiIcon::Check)
                        .primary()
                        .small()
                        .clicked()
                    {
                        connect_subsonic_clicked = true;
                    }
                });
            });

            if let Some(ref msg) = self.state.server_form.feedback {
                ui.text(msg).text_size(12).text_color(danger);
            }
        });

        // 本地音乐目录表单
        settings_card(ui, palette, |ui| {
            ui.text(t!("Add local music folder"))
                .text_size(14)
                .font_semibold()
                .text_color(palette.text);
            ui.row().w_fill().gap(8).children(|ui| {
                ui.text_input(&mut self.state.local_folder_form.name)
                    .placeholder(t!("Display name (optional)"))
                    .w(170);
                if ui
                    .text_input(&mut self.state.local_folder_form.path)
                    .placeholder("/path/to/music")
                    .w(Sizing::FILL)
                    .submitted()
                {
                    add_local_clicked = true;
                }
                if ui.button(t!("Add folder")).outline().small().clicked() {
                    add_local_clicked = true;
                }
            });
            if let Some(ref msg) = self.state.local_folder_form.feedback {
                ui.text(msg).text_size(12).text_color(danger);
            }
        });

        if let Some(id) = switch_target {
            self.switch_source(id);
        }
        if reconnect_clicked {
            self.reconnect_active_source();
        }
        if connect_subsonic_clicked {
            self.save_and_connect_subsonic();
        }
        if add_local_clicked {
            self.add_local_folder_source();
        }
    }

    // ─── 2. 播放与音频设置（含输出设备、转码、响度、缓存与 10 段均衡器） ───────

    fn render_settings_playback(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let mut config_changed = false;
        let mut selected_device: Option<Option<String>> = None;
        let mut clear_audio_cache = false;
        let mut clear_cover_cache = false;
        let mut refresh_devices = false;

        // 音频输出设备
        settings_card(ui, palette, |ui| {
            ui.row().w_fill().items_center().children(|ui| {
                ui.text(t!("Audio output device"))
                    .text_size(14)
                    .font_semibold()
                    .text_color(palette.text);
                ui.spacer();
                if ui
                    .button(t!("Refresh"))
                    .icon(CpuiIcon::Refresh)
                    .ghost()
                    .small()
                    .clicked()
                {
                    refresh_devices = true;
                }
            });

            let current_device = self.config.output_device.clone();
            let devices = self.state.output_devices.clone();
            ui.flow().w_fill().gap(6).children(|ui| {
                let is_default = current_device.is_none();
                let btn = ui.button(t!("System default")).small();
                if if is_default {
                    btn.primary().clicked()
                } else {
                    btn.outline().clicked()
                } {
                    selected_device = Some(None);
                }
                for dev in &devices {
                    let active = current_device.as_deref() == Some(dev.name.as_str());
                    let btn = ui.button(&dev.name).small();
                    if if active {
                        btn.primary().clicked()
                    } else {
                        btn.outline().clicked()
                    } {
                        selected_device = Some(Some(dev.name.clone()));
                    }
                }
            });

            let mut pause_on_dc = self.config.pause_on_output_disconnect;
            if ui
                .switch(&mut pause_on_dc, t!("Pause when audio output disconnects"))
                .changed()
            {
                self.config.pause_on_output_disconnect = pause_on_dc;
                self.backend.set_pause_on_output_disconnect(pause_on_dc);
                config_changed = true;
            }
        });

        // 音质与响度均衡
        settings_card(ui, palette, |ui| {
            ui.text(t!("Streaming quality"))
                .text_size(14)
                .font_semibold()
                .text_color(palette.text);
            ui.flow().w_fill().gap(6).children(|ui| {
                for quality in TranscodingQuality::ALL {
                    let active = self.config.transcoding_quality == quality;
                    let btn = ui.button(quality.label()).small();
                    if if active {
                        btn.primary().clicked()
                    } else {
                        btn.outline().clicked()
                    } {
                        self.config.transcoding_quality = quality;
                        config_changed = true;
                    }
                }
            });

            ui.separator();

            ui.text(t!("Volume normalization (ReplayGain)"))
                .text_size(14)
                .font_semibold()
                .text_color(palette.text);
            ui.flow().w_fill().gap(6).children(|ui| {
                for mode in VolumeNormalization::ALL {
                    let active = self.config.volume_normalization == mode;
                    let btn = ui.button(mode.label()).small().tooltip(mode.tooltip());
                    if if active {
                        btn.primary().clicked()
                    } else {
                        btn.outline().clicked()
                    } {
                        self.config.volume_normalization = mode;
                        config_changed = true;
                    }
                }
            });
        });

        // 10 段均衡器内联控制
        settings_card(ui, palette, |ui| {
            self.render_equalizer_controls(ui, palette);
        });

        // 磁盘缓存管理
        settings_card(ui, palette, |ui| {
            ui.text(t!("Cache & storage"))
                .text_size(14)
                .font_semibold()
                .text_color(palette.text);
            let usage = self.state.cache_usage;
            ui.row().w_fill().gap(12).items_center().children(|ui| {
                ui.column().w(Sizing::FILL).gap(2).children(|ui| {
                    ui.text(format_args!(
                        "{}: {:.1} MB ({} files) · {}: {:.1} MB ({} files)",
                        t!("Audio cache"),
                        usage.audio_bytes as f64 / (1024.0 * 1024.0),
                        usage.audio_files,
                        t!("Cover cache"),
                        usage.cover_bytes as f64 / (1024.0 * 1024.0),
                        usage.cover_files,
                    ))
                    .text_size(12)
                    .text_color(palette.text_secondary);
                });
                if ui.button(t!("Clear audio")).outline().small().clicked() {
                    clear_audio_cache = true;
                }
                if ui.button(t!("Clear covers")).outline().small().clicked() {
                    clear_cover_cache = true;
                }
            });

            ui.row().w_fill().gap(10).items_center().children(|ui| {
                ui.text(t!("Audio cache limit"))
                    .text_size(12)
                    .text_color(palette.text_secondary);
                let mut limit = self.config.audio_cache_limit_mb as u32;
                if ui
                    .slider(&mut limit, 128..=4096)
                    .step(128)
                    .w(200)
                    .changed()
                {
                    self.config.audio_cache_limit_mb = u64::from(limit);
                    self.backend.set_cache_limit_mb(u64::from(limit));
                    config_changed = true;
                }
                ui.text(format_args!("{} MB", self.config.audio_cache_limit_mb))
                    .text_size(12)
                    .mono()
                    .text_color(palette.text_muted);
            });
        });

        if refresh_devices {
            self.refresh_output_devices_and_cache();
        }
        if let Some(dev) = selected_device {
            self.config.output_device = dev.clone();
            self.backend.set_output_device(dev);
            config_changed = true;
        }
        if clear_audio_cache {
            let _ = config::clear_audio_cache(&self.config);
            self.refresh_output_devices_and_cache();
        }
        if clear_cover_cache {
            let _ = config::clear_cover_cache(&self.config);
            self.covers.clear_failures();
            self.refresh_output_devices_and_cache();
        }
        if config_changed {
            self.persist_config();
        }
    }

    // ─── 3. 歌词设置 ────────────────────────────────────────────────────────────

    fn render_settings_lyrics(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let mut changed = false;

        settings_card(ui, palette, |ui| {
            let mut enabled = self.config.lyrics.enabled;
            if ui
                .switch(&mut enabled, t!("Enable online lyrics lookup"))
                .changed()
            {
                self.config.lyrics.enabled = enabled;
                changed = true;
            }

            ui.text(t!("Lookup priority"))
                .text_size(13)
                .font_medium()
                .text_color(palette.text);
            ui.flow().w_fill().gap(6).children(|ui| {
                for (policy, label) in [
                    (LyricsPolicy::SourceFirst, t!("Music source first")),
                    (LyricsPolicy::OnlineFirst, t!("Online lyrics first")),
                    (LyricsPolicy::Manual, t!("Manual only")),
                ] {
                    let active = self.config.lyrics.policy == policy;
                    let btn = ui.button(label).small();
                    if if active {
                        btn.primary().clicked()
                    } else {
                        btn.outline().clicked()
                    } {
                        self.config.lyrics.policy = policy;
                        changed = true;
                    }
                }
            });

            ui.separator();

            ui.text(t!("Online providers"))
                .text_size(13)
                .font_medium()
                .text_color(palette.text);
            ui.flow().w_fill().gap(10).children(|ui| {
                for (pid, label) in [
                    (ProviderId::Lrclib, "LRCLIB"),
                    (ProviderId::Netease, "NetEase Cloud Music"),
                    (ProviderId::Kugou, "Kugou"),
                ] {
                    let mut checked = self.config.lyrics.sources.contains(&pid);
                    if ui.checkbox(&mut checked, label).changed() {
                        if checked {
                            if !self.config.lyrics.sources.contains(&pid) {
                                self.config.lyrics.sources.push(pid);
                            }
                        } else {
                            self.config.lyrics.sources.retain(|p| *p != pid);
                        }
                        changed = true;
                    }
                }
            });

            ui.separator();

            let mut word_timing = self.config.lyrics.word_timing;
            if ui
                .switch(&mut word_timing, t!("Word-by-word karaoke highlighting"))
                .changed()
            {
                self.config.lyrics.word_timing = word_timing;
                changed = true;
            }

            let mut show_trans = self.config.show_lyrics_translation;
            if ui
                .switch(&mut show_trans, t!("Show lyrics translation"))
                .changed()
            {
                self.config.show_lyrics_translation = show_trans;
                changed = true;
            }
        });

        settings_card(ui, palette, |ui| {
            ui.text(t!("Desktop overlay lyrics"))
                .text_size(14)
                .font_semibold()
                .text_color(palette.text);

            let mut two_line = self.config.lyrics.overlay.two_line;
            if ui.switch(&mut two_line, t!("Show two lines")).changed() {
                self.config.lyrics.overlay.two_line = two_line;
                changed = true;
            }

            let mut overlay_trans = self.config.lyrics.overlay.show_translation;
            if ui
                .switch(&mut overlay_trans, t!("Prefer translation on second line"))
                .changed()
            {
                self.config.lyrics.overlay.show_translation = overlay_trans;
                changed = true;
            }

            ui.row().w_fill().gap(10).items_center().children(|ui| {
                ui.text(t!("Font size"))
                    .text_size(12)
                    .text_color(palette.text_secondary);
                let mut font_sz = self.config.lyrics.overlay.font_size as u32;
                if ui.slider(&mut font_sz, 16..=40).w(180).changed() {
                    self.config.lyrics.overlay.font_size = font_sz as u16;
                    changed = true;
                }
                ui.text(format_args!("{} px", self.config.lyrics.overlay.font_size))
                    .text_size(12)
                    .mono()
                    .text_color(palette.text_muted);
            });
        });

        if changed {
            self.persist_config();
        }
    }

    // ─── 4. 外观与语言设置 ──────────────────────────────────────────────────────

    fn render_settings_appearance(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let mut changed = false;
        let mut new_lang: Option<LanguagePreference> = None;

        settings_card(ui, palette, |ui| {
            ui.text(t!("Theme"))
                .text_size(14)
                .font_semibold()
                .text_color(palette.text);
            ui.flow().w_fill().gap(8).children(|ui| {
                for pref in [
                    ThemePreference::Light,
                    ThemePreference::Dark,
                    ThemePreference::System,
                ] {
                    let active = self.state.theme_preference == pref;
                    let btn = ui.button(pref.label()).small();
                    if if active {
                        btn.primary().clicked()
                    } else {
                        btn.outline().clicked()
                    } {
                        self.state.theme_preference = pref;
                        self.appearance_dirty = true;
                        changed = true;
                    }
                }
            });

            ui.separator();

            ui.text(t!("Language"))
                .text_size(14)
                .font_semibold()
                .text_color(palette.text);
            ui.flow().w_fill().gap(8).children(|ui| {
                for lang in LanguagePreference::ALL {
                    let active = self.config.language == lang;
                    let btn = ui.button(lang.native_label()).small();
                    if if active {
                        btn.primary().clicked()
                    } else {
                        btn.outline().clicked()
                    } {
                        new_lang = Some(lang);
                    }
                }
            });

            ui.separator();

            let mut collapsed = self.state.sidebar_collapsed;
            if ui
                .switch(&mut collapsed, t!("Collapse sidebar by default"))
                .changed()
            {
                self.state.sidebar_collapsed = collapsed;
                changed = true;
            }

            let mut remaining = self.state.player.show_remaining_time;
            if ui
                .switch(&mut remaining, t!("Show remaining time in player bar"))
                .changed()
            {
                self.state.player.show_remaining_time = remaining;
                changed = true;
            }
        });

        if let Some(lang) = new_lang {
            self.config.language = lang;
            let resolved = lang.resolve();
            rust_i18n::set_locale(resolved);
            ui.set_locale(if resolved.starts_with("zh") {
                Locale::zh_cn()
            } else {
                Locale::en()
            });
            changed = true;
        }
        if changed {
            self.persist_config();
        }
    }

    // ─── 5. 桌面与系统设置 ──────────────────────────────────────────────────────

    fn render_settings_desktop(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let mut changed = false;

        settings_card(ui, palette, |ui| {
            let mut notify = self.config.show_track_notifications;
            if ui
                .switch(&mut notify, t!("Show track change notifications"))
                .changed()
            {
                self.config.show_track_notifications = notify;
                changed = true;
            }

            let mut close_min = self.config.close_minimizes;
            if ui
                .switch(&mut close_min, t!("Minimize to tray when closing window"))
                .changed()
            {
                self.config.close_minimizes = close_min;
                changed = true;
            }

            let mut offline = self.state.offline_mode;
            if ui.switch(&mut offline, t!("Offline mode")).changed() {
                self.state.offline_mode = offline;
                changed = true;
            }
        });

        if changed {
            self.persist_config();
        }
    }

    // ─── 6. 快捷键一览 ──────────────────────────────────────────────────────────

    fn render_settings_shortcuts(&self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let rows = [
            (t!("Play / Pause"), "Space"),
            (t!("Back"), "Alt + Left"),
            (t!("Forward"), "Alt + Right"),
            (t!("Search"), "Ctrl / Cmd + F"),
            (t!("Fullscreen player"), "F11"),
            (t!("Close overlay / Exit fullscreen"), "Esc"),
        ];

        settings_card(ui, palette, |ui| {
            for (label, key) in rows {
                ui.row().w_fill().py(4).items_center().children(|ui| {
                    ui.text(label)
                        .text_size(13)
                        .text_color(palette.text);
                    ui.spacer();
                    ui.kbd(key);
                });
            }
        });
    }

    // ─── 7. 日志与诊断 ──────────────────────────────────────────────────────────

    fn render_settings_logs(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let mut changed = false;
        let log_path = config::log_path();
        let tail = crate::logging::snapshot();

        settings_card(ui, palette, |ui| {
            let mut file_log = self.config.log_to_file;
            if ui
                .switch(&mut file_log, t!("Write diagnostic logs to file"))
                .changed()
            {
                self.config.log_to_file = file_log;
                let _ = crate::logging::set_file_enabled(file_log);
                changed = true;
            }
            ui.text(format_args!("{}: {}", t!("Log file"), log_path.display()))
                .text_size(11)
                .mono()
                .text_color(palette.text_muted)
                .selectable();
        });

        let (log_text, log_count) = tail.filtered_text(crate::diagnostics::LogFilter::All, "");
        settings_card(ui, palette, |ui| {
            ui.text(format_args!(
                "{} ({log_count} lines)",
                t!("Recent log entries"),
            ))
            .text_size(13)
            .font_semibold()
            .text_color(palette.text);

            ui.scroll()
                .w_fill()
                .h(220)
                .p(8)
                .rounded(8)
                .bg(palette.page)
                .border(1, palette.border)
                .children(|ui| {
                    for line in log_text.lines().take(80) {
                        ui.text(line)
                            .text_size(11)
                            .mono()
                            .text_color(palette.text_secondary);
                    }
                });
        });

        if changed {
            self.persist_config();
        }
    }

    // ─── 10 段均衡器共享控制面板（设置页 + 底部播放条 Popover 共用） ───────────

    pub(super) fn render_equalizer_controls(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let mut eq_changed = false;

        ui.row().w_fill().items_center().gap(8).children(|ui| {
            let enabled = self.config.equalizer.enabled;
            ui.column()
                .size(8, 8)
                .rounded_full()
                .bg(if enabled {
                    palette.brand
                } else {
                    palette.text_muted.alpha(0.45)
                });
            ui.text(t!("10-Band Equalizer"))
                .text_size(14)
                .font_semibold()
                .text_color(palette.text);
            ui.spacer();
            if ui.button(t!("Flat")).ghost().small().clicked() {
                self.config.equalizer.preamp_db = 0.0;
                self.config.equalizer.gains_db = [0.0; 10];
                eq_changed = true;
            }
            let mut on = enabled;
            if ui.switch(&mut on, "").changed() {
                self.config.equalizer.enabled = on;
                self.state.player.eq_enabled = on;
                eq_changed = true;
            }
        });

        // 8 个内置预设
        ui.flow().w_fill().gap(6).children(|ui| {
            for (name, gains) in EqSettings::PRESETS {
                let active = self
                    .config
                    .equalizer
                    .gains_db
                    .iter()
                    .zip(gains.iter())
                    .all(|(a, b)| (a - b).abs() < 0.05);
                let btn = ui.button(EqSettings::preset_label(name)).small();
                if if active {
                    btn.primary().clicked()
                } else {
                    btn.outline().clicked()
                } {
                    self.config.equalizer.gains_db = gains;
                    if !self.config.equalizer.enabled && name != "Flat" {
                        self.config.equalizer.enabled = true;
                        self.state.player.eq_enabled = true;
                    }
                    eq_changed = true;
                }
            }
        });

        // 前置增益 Preamp
        ui.row().w_fill().gap(10).items_center().children(|ui| {
            ui.row().w(58).children(|ui| {
                ui.text(t!("Preamp"))
                    .text_size(12)
                    .font_medium()
                    .text_color(palette.text_secondary);
            });
            let mut preamp = self.config.equalizer.preamp_db as f64;
            if ui
                .slider(
                    &mut preamp,
                    f64::from(EqSettings::MIN_GAIN_DB)..=f64::from(EqSettings::MAX_GAIN_DB),
                )
                .step(0.5)
                .w_fill()
                .changed()
            {
                self.config.equalizer.preamp_db = preamp as f32;
                eq_changed = true;
            }
            ui.row().w(52).justify_end().children(|ui| {
                ui.text(format_args!("{:+.1} dB", self.config.equalizer.preamp_db))
                    .text_size(11)
                    .mono()
                    .text_color(palette.text_muted);
            });
        });

        // 10 个频段滑杆
        ui.column().w_fill().gap(4).children(|ui| {
            for (idx, freq) in EqSettings::BANDS.iter().enumerate() {
                let label = if *freq >= 1000.0 {
                    format!("{:.0}k", freq / 1000.0)
                } else {
                    format!("{:.0}Hz", freq)
                };
                ui.row().w_fill().gap(10).items_center().children(|ui| {
                    ui.row().w(44).justify_end().children(|ui| {
                        ui.text(&label)
                            .text_size(11)
                            .mono()
                            .text_color(palette.text_muted);
                    });
                    let mut gain = self.config.equalizer.gains_db[idx] as f64;
                    if ui
                        .slider(
                            &mut gain,
                            f64::from(EqSettings::MIN_GAIN_DB)..=f64::from(EqSettings::MAX_GAIN_DB),
                        )
                        .step(0.5)
                        .w_fill()
                        .changed()
                    {
                        self.config.equalizer.gains_db[idx] = gain as f32;
                        eq_changed = true;
                    }
                    ui.row().w(48).justify_end().children(|ui| {
                        ui.text(format_args!("{:+.1}", self.config.equalizer.gains_db[idx]))
                            .text_size(11)
                            .mono()
                            .text_color(palette.text_muted);
                    });
                });
            }
        });

        if eq_changed {
            self.backend.set_equalizer(self.config.equalizer.clone());
            self.persist_config();
        }
    }
}

fn settings_card(ui: &mut Ui<'_>, palette: &AppPalette, f: impl FnOnce(&mut Ui<'_>)) {
    ui.column()
        .w_fill()
        .p(16)
        .gap(12)
        .rounded(12)
        .bg(palette.page)
        .border(1, palette.border)
        .children(f);
}
