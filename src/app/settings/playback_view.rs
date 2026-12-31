//! Streaming, audio output, normalization and lyrics preferences.

use super::components::{
    settings_group, settings_inline_action, settings_inline_picker, settings_row,
    settings_row_with_help,
};
use crate::app::playback::display::format_file_size;
use crate::app::prelude::*;
use crate::app::settings::search::{Searchable, Setting};
use crate::app::widgets::segmented_pill::{
    sliding_segmented_control, SegmentedItem, SegmentedStyle,
};
use gpui_kit::component::menu::PopupMenuItem;

const AUDIO_CACHE_LIMIT_OPTIONS_MB: [u64; 5] = [512, 1024, 2048, 4096, 8192];

fn format_cache_limit_label(mb: u64) -> String {
    if mb >= 1024 && mb.is_multiple_of(1024) {
        format!("{} GB", mb / 1024)
    } else {
        format!("{mb} MB")
    }
}

impl NavidromeApp {
    pub(in crate::app) fn render_playback_settings(
        &self,
        cx: &Context<Self>,
    ) -> Vec<gpui_kit::AnyElement> {
        vec![
            self.render_streaming_settings(cx),
            self.render_output_settings(cx),
            self.render_normalization_settings(cx),
        ]
    }

    fn render_streaming_settings(&self, cx: &Context<Self>) -> gpui_kit::AnyElement {
        let p = palette(cx);
        let dark = cx.theme().is_dark();
        let cache_dir = config::audio_cache_dir(&self.config);

        let cache_row = v_flex()
            .w_full()
            .px_4()
            .py_3p5()
            .gap_2p5()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text)
                    .child(t!("Audio cache folder")),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .w_full()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(180.0))
                            .px_3()
                            .py_1p5()
                            .rounded(px(tokens::radius::CONTROL))
                            .bg(p.sunken)
                            .border_1()
                            .border_color(if dark {
                                hsla(0.0, 0.0, 1.0, 0.06)
                            } else {
                                p.border.opacity(0.75)
                            })
                            .truncate()
                            .text_xs()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(p.text_secondary)
                            .child(cache_dir.display().to_string()),
                    )
                    .child(
                        settings_inline_action("open-cache-directory", t!("Open folder"), cx)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let dir = config::audio_cache_dir(&this.config);
                                if let Err(error) = config::prepare_audio_cache_dir(&this.config) {
                                    this.notify_error(t!(
                                        "Unable to use cache directory %{dir}: %{error}",
                                        dir = dir.display(),
                                        error = error
                                    ));
                                    return;
                                }
                                cx.open_with_system(&dir);
                            })),
                    )
                    .child(
                        settings_inline_action("choose-cache-directory", t!("Choose folder"), cx)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.choose_cache_directory(cx);
                            })),
                    )
                    .child(
                        settings_inline_action("reset-cache-directory", t!("Use default"), cx)
                            .disabled(self.config.cache_dir.is_none())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.apply_cache_directory(None);
                                this.refresh_cache_usage(cx);
                            })),
                    ),
            )
            .child({
                let usage_text = match self.state.settings.cache_usage {
                    Some(usage) => t!(
                        "Audio %{audio} (%{audio_count}) · Covers %{covers} (%{cover_count})",
                        audio = format_file_size(usage.audio_bytes),
                        audio_count = usage.audio_files,
                        covers = format_file_size(usage.cover_bytes),
                        cover_count = usage.cover_files
                    )
                    .to_string(),
                    None => t!("Cache usage not scanned yet").to_string(),
                };
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_secondary)
                            .child(usage_text),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                settings_inline_action("refresh-cache-usage", t!("Scan"), cx)
                                    .disabled(self.state.settings.cache_busy)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_cache_usage(cx);
                                    })),
                            )
                            .child(
                                settings_inline_action(
                                    "clear-audio-cache",
                                    t!("Clear audio cache"),
                                    cx,
                                )
                                .disabled(self.state.settings.cache_busy)
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.clear_audio_cache_action(cx);
                                    },
                                )),
                            )
                            .child(
                                settings_inline_action(
                                    "clear-cover-cache",
                                    t!("Clear cover cache"),
                                    cx,
                                )
                                .disabled(self.state.settings.cache_busy)
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.clear_cover_cache_action(cx);
                                    },
                                )),
                            ),
                    )
            })
            .into_any_element();

        let cache_limit_row = {
            let app = cx.entity().downgrade();
            let current_mb = self.config.audio_cache_limit_mb;
            let picker = settings_inline_picker(
                "audio-cache-limit-select",
                format_cache_limit_label(current_mb),
                cx,
            )
            .dropdown_menu(move |menu, _, cx| {
                app.update(cx, |this, cx| {
                    let mut menu = menu;
                    for mb in AUDIO_CACHE_LIMIT_OPTIONS_MB {
                        menu = menu.item(
                            PopupMenuItem::new(format_cache_limit_label(mb))
                                .checked(this.config.audio_cache_limit_mb == mb)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_audio_cache_limit_mb(mb, cx);
                                })),
                        );
                    }
                    menu
                })
                .expect("app owns cache limit menu")
            })
            .into_any_element();
            settings_row(t!("Audio cache size limit"), None, picker, cx)
        };

        let quality_row = {
            let app = cx.entity().downgrade();
            let picker = settings_inline_picker(
                "streaming-quality-select",
                self.config.transcoding_quality.label(),
                cx,
            )
            .dropdown_menu(move |menu, _, cx| {
                app.update(cx, |this, cx| {
                    let mut menu = menu;
                    for quality in TranscodingQuality::ALL {
                        menu = menu.item(
                            PopupMenuItem::new(quality.label())
                                .checked(this.config.transcoding_quality == quality)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_transcoding_quality(quality, cx);
                                })),
                        );
                    }
                    menu
                })
                .expect("app owns streaming quality menu")
            })
            .into_any_element();
            settings_row(t!("Streaming quality"), None, picker, cx)
        };

        let offline_row = {
            let stats = self.offline_stats();
            let downloading = self.offline_downloading_count();
            let summary = if downloading > 0 {
                t!(
                    "%{count} tracks saved (%{size}) · %{downloading} downloading",
                    count = stats.track_count,
                    size = format_file_size(stats.total_bytes),
                    downloading = downloading
                )
                .to_string()
            } else {
                t!(
                    "%{count} tracks saved (%{size})",
                    count = stats.track_count,
                    size = format_file_size(stats.total_bytes)
                )
                .to_string()
            };
            let offline_mode = self.config.offline_mode;
            let controls = h_flex()
                .items_center()
                .gap_2()
                .child(
                    settings_inline_action(
                        "toggle-offline-mode-setting",
                        if offline_mode {
                            t!("Go online")
                        } else {
                            t!("Offline mode")
                        },
                        cx,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_offline_mode(!offline_mode, cx);
                    })),
                )
                .child(
                    settings_inline_action("clear-offline-library", t!("Clear offline files"), cx)
                        .disabled(stats.track_count == 0)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.clear_all_offline_action(cx);
                        })),
                )
                .into_any_element();
            settings_row(t!("Offline downloads"), Some(summary.into()), controls, cx)
        };

        let mut sync_rows = self.offline_sync_rows(cx).into_iter();
        let first_sync = sync_rows.next();
        let offline_target = if first_sync.is_none()
            && self.state.settings.search.selected == Some(Setting::OfflineSync)
        {
            Setting::OfflineSync
        } else {
            Setting::Downloads
        };
        let mut rows = vec![
            quality_row.searchable(Setting::Quality, self, cx),
            cache_limit_row.searchable(Setting::CacheLimit, self, cx),
            cache_row.searchable(Setting::CacheFolder, self, cx),
            offline_row.searchable(offline_target, self, cx),
        ];
        if let Some(first) = first_sync {
            rows.push(first.searchable(Setting::OfflineSync, self, cx));
        }
        rows.extend(sync_rows);
        settings_group(Some(t!("Streaming & cache").into()), None, rows, cx)
    }

    fn offline_sync_rows(&self, cx: &Context<Self>) -> Vec<gpui_kit::AnyElement> {
        let mut rows = Vec::new();
        if self.offline_outbox.dirty() {
            rows.push(settings_row(
                t!("Unsaved offline changes"),
                Some(t!("Keep the app open until these changes are saved.").into()),
                settings_inline_action("save-offline-queue", t!("Retry"), cx)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Err(error) = this.offline_outbox.save_pending() {
                            this.report_offline_save_error(error);
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
                cx,
            ));
        }
        let Some(api) = self.api.as_ref() else {
            return rows;
        };
        let status = self.offline_outbox.status(api.id());
        let disabled = self.config.offline_mode || status.busy;
        if status.pending > 0 {
            let source = api.id().clone();
            let summary = t!(
                "%{source} · %{pending} pending · %{failed} failed",
                source = self.active_server_label(),
                pending = status.pending,
                failed = status.failed
            );
            rows.push(settings_row(
                t!("Offline sync"),
                Some(summary.into()),
                settings_inline_action(
                    "retry-offline-sync",
                    if status.busy {
                        t!("Syncing…")
                    } else {
                        t!("Retry")
                    },
                    cx,
                )
                .disabled(disabled)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.api.as_ref().is_some_and(|api| api.id() == &source) {
                        this.flush_offline_outbox();
                        cx.notify();
                    }
                }))
                .into_any_element(),
                cx,
            ));
        }
        if status.uncertain > 0 {
            let source = api.id().clone();
            rows.push(settings_row(
                t!("Unconfirmed plays: %{count}", count = status.uncertain),
                Some(t!("%{source} may already have counted these plays. Resending can count a play twice.", source = self.active_server_label()).into()),
                settings_inline_action("resend-offline-play", t!("Resend one"), cx)
                    .disabled(disabled)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.api.as_ref().is_some_and(|api| api.id() == &source) {
                            this.start_offline_sync(true);
                            cx.notify();
                        }
                    })).into_any_element(), cx,
            ));
        }
        rows
    }

    fn render_output_settings(&self, cx: &Context<Self>) -> gpui_kit::AnyElement {
        let p = palette(cx);
        let playback = self.audio.state();
        let active = match playback.output_name.as_deref() {
            Some(name) => name.to_string(),
            None => t!("System default").to_string(),
        };
        let active_summary: SharedString = t!(
            "Active: %{active} · %{rate} Hz · %{channels} ch",
            active = active,
            rate = playback.output_sample_rate,
            channels = playback.output_channels
        )
        .into();

        let app = cx.entity().downgrade();
        let selected_label = self
            .config
            .output_device
            .clone()
            .unwrap_or_else(|| t!("System default").to_string());

        let device_controls = h_flex()
            .gap_1p5()
            .items_center()
            .child(
                settings_inline_picker("output-device-select", selected_label.clone(), cx)
                    .max_w(px(260.0))
                    .tooltip(selected_label)
                    .dropdown_menu(move |menu, _, cx| {
                        app.update(cx, |this, cx| {
                            let mut menu = menu.item(
                                PopupMenuItem::new(t!("System default"))
                                    .checked(this.config.output_device.is_none())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.set_output_device(None, cx);
                                    })),
                            );
                            for device in this.state.output_devices.items() {
                                let name = &device.name;
                                let name_for_click = name.clone();
                                let label = if device.is_default {
                                    t!("%{name} (default)", name = name)
                                } else {
                                    t!("%{name}", name = name)
                                };
                                menu = menu.item(
                                    PopupMenuItem::new(label)
                                        .checked(
                                            this.config.output_device.as_deref()
                                                == Some(name.as_str()),
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.set_output_device(
                                                Some(name_for_click.clone()),
                                                cx,
                                            );
                                        })),
                                );
                            }
                            menu
                        })
                        .expect("app owns output device menu")
                    }),
            )
            .child(
                icon_button(
                    "refresh-output-devices",
                    AppIcon::Refresh,
                    t!("Refresh devices"),
                    tokens::ICON_BUTTON_SM,
                )
                .loading(self.state.output_devices.loading())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh_output_devices(cx);
                })),
            )
            .into_any_element();

        let status_dot = if playback.output_connected {
            p.online
        } else {
            p.text_muted
        };
        let output_row = h_flex()
            .w_full()
            .px_4()
            .py_3p5()
            .justify_between()
            .items_center()
            .gap_4()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text)
                            .child(t!("Audio output")),
                    )
                    .child(
                        h_flex()
                            .gap_1p5()
                            .items_center()
                            .child(
                                div()
                                    .size(px(7.0))
                                    .flex_none()
                                    .rounded_full()
                                    .bg(status_dot),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .text_color(p.text_secondary)
                                    .child(active_summary),
                            ),
                    ),
            )
            .child(device_controls)
            .into_any_element();

        let disconnect_row = settings_row_with_help(
            t!("Pause when output device disconnects"),
            "help-pause-on-output-disconnect",
            t!("Keep playback paused after switching back from a disconnected headset or DAC."),
            Switch::new("pause-on-output-disconnect")
                .checked(self.config.pause_on_output_disconnect)
                .accessibility_label(t!("Pause when output device disconnects"))
                .on_change(cx.listener(|this, checked, _, cx| {
                    this.set_pause_on_output_disconnect(*checked, cx);
                }))
                .into_any_element(),
            cx,
        );

        settings_group(
            Some(t!("Audio output").into()),
            None,
            vec![
                output_row.searchable(Setting::Output, self, cx),
                disconnect_row.searchable(Setting::Disconnect, self, cx),
            ],
            cx,
        )
    }

    fn render_normalization_settings(&self, cx: &Context<Self>) -> gpui_kit::AnyElement {
        let row = normalization_row(
            self.config.volume_normalization,
            Self::set_volume_normalization,
            cx,
        );
        settings_group(
            None,
            None,
            vec![row.searchable(Setting::Normalization, self, cx)],
            cx,
        )
    }
}

pub(super) fn normalization_row<V: 'static>(
    current: VolumeNormalization,
    select: fn(&mut V, VolumeNormalization, &mut Context<V>),
    cx: &Context<V>,
) -> gpui_kit::AnyElement {
    let selected = VolumeNormalization::ALL
        .iter()
        .position(|&m| m == current)
        .unwrap_or(0);
    let items = VolumeNormalization::ALL
        .into_iter()
        .map(|mode| {
            let handler = cx.listener(move |this, _, _, cx| {
                select(this, mode, cx);
            });
            SegmentedItem {
                id: SharedString::from(format!("volume-norm-{mode:?}")).into(),
                label: mode.label().into(),
                tooltip: Some(mode.tooltip().into()),
                on_click: Box::new(handler),
            }
        })
        .collect();
    let picker = sliding_segmented_control(
        "settings-volume-norm-spring",
        items,
        selected,
        SegmentedStyle::subtle(26.0, 68.0, 12.0, cx),
        cx,
    );

    let help = t!("Adjust per-song loudness with ReplayGain so quiet and loud tracks play at a similar level.");
    settings_row_with_help(
        t!("Volume normalization"),
        "help-volume-normalization",
        help,
        div()
            .debug_selector(|| "normalization-picker".into())
            .child(picker)
            .into_any_element(),
        cx,
    )
}
