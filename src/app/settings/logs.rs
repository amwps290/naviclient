//! Diagnostics and log file controls. Logs are opened directly in the system
//! file viewer instead of being streamed into an inline editor.

use std::time::Instant;

use chrono::{DateTime, Local};
use gpui_kit::ClipboardItem;

use super::components::{settings_group, settings_help_tip, settings_inline_action, settings_row};
use crate::app::playback::display::format_file_size;
use crate::app::prelude::*;
use crate::app::settings::search::{Searchable, Setting};
use crate::diagnostics::{sanitize_urls, LogFilter};
use crate::memory_stats::{AppMemoryBreakdown, MemorySnapshot};

const REFRESH_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(in crate::app) struct LogViewer {
    last_read: Option<Instant>,
    updated_at: Option<DateTime<Local>>,
    file_error: Option<String>,
    playback: PlaybackState,
    memory: MemorySnapshot,
}

impl LogViewer {
    pub(in crate::app) fn new() -> Self {
        Self::default()
    }

    pub(in crate::app) fn refresh(&mut self) {
        self.last_read = None;
    }
}

impl NavidromeApp {
    fn set_file_logging(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let previous = self.config.log_to_file;
        if let Err(error) = crate::logging::set_file_enabled(enabled) {
            self.notify_error(t!("Could not change file logging: %{error}", error = error));
            self.logs.refresh();
            cx.notify();
            return;
        }
        let mut next = self.config.clone();
        next.log_to_file = enabled;
        match config::save(&next) {
            Ok(()) => {
                self.config = next;
                log::info!("file logging changed; enabled={enabled}");
            }
            Err(error) => {
                let _ = crate::logging::set_file_enabled(previous);
                self.notify_error(t!("Settings save failed: %{error}", error = error));
            }
        }
        self.logs.refresh();
        cx.notify();
    }

    pub(in crate::app) fn poll_logs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !window.is_visible()
            || !self.state.settings.open
            || self.state.settings.section != SettingsSection::Logs
        {
            return false;
        }
        let now = Instant::now();
        let due = self
            .logs
            .last_read
            .is_none_or(|last| now.duration_since(last) >= REFRESH_INTERVAL);
        if !due {
            return false;
        }
        self.logs.last_read = Some(now);
        self.logs.updated_at = Some(Local::now());
        self.logs.playback = self.audio.state();
        self.logs.memory = self.sample_memory_snapshot(window, cx);
        self.logs.file_error = crate::logging::file_error();
        true
    }

    fn sample_memory_snapshot(&self, window: &mut Window, cx: &mut App) -> MemorySnapshot {
        let (cover_source_count, cover_source_bytes) = self.state.covers.stats();
        let (cover_texture_count, cover_texture_capacity, cover_decoded_bytes) = {
            let textures = self.cover_textures.borrow();
            let (count, cap) = textures.stats();
            let decoded_bytes: u64 = textures
                .used_images()
                .filter_map(|image| image.clone().get_render_image(window, cx))
                .map(|render_image| {
                    (0..render_image.frame_count())
                        .filter_map(|frame| render_image.as_bytes(frame).map(<[u8]>::len))
                        .sum::<usize>() as u64
                })
                .sum();
            (count, cap, decoded_bytes)
        };
        let (cover_thumbnail_count, cover_thumbnail_bytes) = self.cover_thumbnails.borrow().stats();
        let default_cover_bytes = self.default_cover_thumbnails.borrow().memory_bytes();
        let vinyl_bytes = self.vinyl_cover.memory_bytes();
        let (lyrics_bodies, lyrics_bytes) = self.lyrics_cache.stats();
        let playlist_songs = self.state.playlists.songs().len();
        let playlist_search_bytes = self.state.playlists.search.index_bytes();
        let queue_entries = self.state.queue.len();
        let library_items =
            self.state.artists.len() + self.state.albums.len() + self.state.playlists.items().len();
        let log_buffer_bytes = crate::logging::memory_bytes();

        MemorySnapshot {
            process: crate::memory_stats::sample_process_memory(),
            app: AppMemoryBreakdown {
                cover_source_count,
                cover_source_bytes: cover_source_bytes as u64,
                cover_texture_count,
                cover_texture_capacity,
                cover_decoded_bytes,
                cover_thumbnail_count,
                cover_thumbnail_bytes: cover_thumbnail_bytes as u64,
                default_cover_bytes: default_cover_bytes as u64,
                vinyl_bytes: vinyl_bytes as u64,
                lyrics_bodies,
                lyrics_bytes: lyrics_bytes as u64,
                playlist_songs,
                playlist_search_bytes: playlist_search_bytes as u64,
                queue_entries,
                library_items,
                log_buffer_bytes: log_buffer_bytes as u64,
            },
        }
    }

    fn log_memory_details(&self) -> Vec<String> {
        let snap = &self.logs.memory;
        let app = &snap.app;
        let mut lines = Vec::new();
        if let Some(proc_mem) = snap.process {
            let mut summary = t!(
                "Process memory (RSS): %{rss}",
                rss = format_file_size(proc_mem.rss_bytes)
            )
            .to_string();
            if let Some(peak) = proc_mem.peak_rss_bytes {
                summary.push_str(&format!(
                    " · {}",
                    t!("Peak: %{size}", size = format_file_size(peak))
                ));
            }
            if let Some(private) = proc_mem.private_bytes {
                summary.push_str(&format!(
                    " · {}",
                    t!("Private: %{size}", size = format_file_size(private))
                ));
            }
            lines.push(summary);
        }
        lines.push(
            t!(
                "Cover cache: %{count} images (%{size}) · Decoded textures: %{tex}/%{tex_cap} (%{decoded})",
                count = app.cover_source_count,
                size = format_file_size(app.cover_source_bytes),
                tex = app.cover_texture_count,
                tex_cap = app.cover_texture_capacity,
                decoded = format_file_size(app.cover_decoded_bytes)
            )
            .to_string(),
        );
        lines.push(
            t!(
                "Cover thumbnails: %{count} (%{size}) · Default & vinyl: %{extra}",
                count = app.cover_thumbnail_count,
                size = format_file_size(app.cover_thumbnail_bytes),
                extra = format_file_size(app.default_cover_bytes.saturating_add(app.vinyl_bytes))
            )
            .to_string(),
        );
        lines.push(
            t!(
                "Lyrics cache: %{count} entries (%{size}) · Log buffer: %{logs}",
                count = app.lyrics_bodies,
                size = format_file_size(app.lyrics_bytes),
                logs = format_file_size(app.log_buffer_bytes)
            )
            .to_string(),
        );
        lines.push(
            t!(
                "Library & lists: %{library} items · Queue: %{queue} · Playlist: %{playlist} (index %{index})",
                library = app.library_items,
                queue = app.queue_entries,
                playlist = app.playlist_songs,
                index = format_file_size(app.playlist_search_bytes)
            )
            .to_string(),
        );
        if let Some(other) = snap.untracked_rss_bytes() {
            lines.push(
                t!(
                    "Tracked caches: %{tracked} · GPU/UI & runtime overhead: %{other}",
                    tracked = format_file_size(app.tracked_bytes()),
                    other = format_file_size(other)
                )
                .to_string(),
            );
        }
        lines
    }

    fn log_playback_details(&self) -> Vec<String> {
        let state = &self.logs.playback;
        let status = if state.worker_closed {
            t!("Audio worker stopped")
        } else if let Some(stall) = state.stall {
            t!("Buffering %{seconds}s", seconds = stall.as_secs())
        } else if state.paused {
            t!("Paused")
        } else if state.active {
            t!("Playing")
        } else {
            t!("Stopped")
        };
        let mut details = vec![
            t!("Playback status: %{status}", status = status).to_string(),
            t!(
                "Position: %{position} · Buffered: %{buffered}",
                position = format_playback(state.position),
                buffered = format_playback(state.buffered)
            )
            .to_string(),
            t!(
                "Output: %{device} · %{rate} Hz · %{channels} channels",
                device = state
                    .output_name
                    .clone()
                    .unwrap_or_else(|| t!("System default").to_string()),
                rate = state.output_sample_rate,
                channels = state.output_channels
            )
            .to_string(),
        ];
        if let Some(error) = &state.error {
            details.push(t!("Playback error: %{error}", error = sanitize_urls(error)).to_string());
        }
        details
    }

    fn copy_log_report(&mut self, cx: &mut Context<Self>) {
        let time = self
            .logs
            .updated_at
            .map(|time| time.to_rfc3339())
            .unwrap_or_default();
        let playback = &self.logs.playback;
        let (recent_logs, _) = crate::logging::snapshot().filtered_text(LogFilter::All, "");
        let report = format!(
            "Navidrome Client {} ({}/{})\nSnapshot: {time}\n{}\nactive={} paused={} ended={} worker_closed={} track_attached={} fully_buffered={} stall_ms={:?} failure={:?}\n\nMemory:\n{}\n\n{}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            self.log_playback_details().join("\n"),
            playback.active,
            playback.paused,
            playback.ended,
            playback.worker_closed,
            playback.output_connected,
            playback.fully_buffered,
            playback.stall.map(|stall| stall.as_millis()),
            playback.failure,
            self.log_memory_details().join("\n"),
            recent_logs
        );
        cx.write_to_clipboard(ClipboardItem::new_string(report));
        self.notify_success(t!("Log report copied."));
        cx.notify();
    }

    pub(in crate::app) fn render_log_settings(&self, cx: &Context<Self>) -> gpui_kit::AnyElement {
        let p = palette(cx);
        let log_path = config::log_path();
        let log_file_exists = log_path.is_file();

        let mut file_rows = vec![
            settings_row(
                t!("Write logs to file"),
                None,
                Switch::new("file-logging-enabled")
                    .checked(self.config.log_to_file)
                    .accessibility_label(t!("Write logs to file"))
                    .on_change(
                        cx.listener(|this, checked, _, cx| this.set_file_logging(*checked, cx)),
                    )
                    .into_any_element(),
                cx,
            )
            .searchable(Setting::FileLogging, self, cx),
            v_flex()
                .w_full()
                .px_4()
                .py_3()
                .gap_2p5()
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .text_xs()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_color(p.text_muted)
                        .child(log_path.display().to_string()),
                )
                .child(
                    h_flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            settings_inline_action("open-log-file", t!("Open log file"), cx)
                                .disabled(!log_file_exists)
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.open_with_system(&config::log_path());
                                })),
                        )
                        .child(
                            settings_inline_action(
                                "open-log-directory",
                                t!("Open log directory"),
                                cx,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                match crate::logging::open_directory() {
                                    Ok(directory) => cx.open_with_system(&directory),
                                    Err(error) => this.notify_error(t!(
                                        "Could not open log directory: %{error}",
                                        error = error
                                    )),
                                }
                            })),
                        )
                        .child(
                            settings_inline_action("copy-logs", t!("Copy log report"), cx)
                                .on_click(cx.listener(|this, _, _, cx| this.copy_log_report(cx))),
                        ),
                )
                .into_any_element()
                .searchable(Setting::LogPath, self, cx),
        ];

        if let Some(error) = self.logs.file_error.as_ref() {
            file_rows.push(
                div()
                    .px_4()
                    .py_2p5()
                    .text_xs()
                    .text_color(cx.theme().danger)
                    .child(t!("Could not write log file: %{error}", error = error))
                    .into_any_element(),
            );
        }

        let file_logging_card = settings_group(None, None, file_rows, cx);

        let snapshot_card = self.logs.updated_at.is_some().then(|| {
            settings_group(
                Some(t!("Playback snapshot").into()),
                None,
                vec![v_flex()
                    .w_full()
                    .px_4()
                    .py_3()
                    .gap_1()
                    .children(self.log_playback_details().into_iter().map(|detail| {
                        div()
                            .text_xs()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(p.text_secondary)
                            .child(detail)
                    }))
                    .into_any_element()],
                cx,
            )
        });

        let memory_card = self.logs.updated_at.is_some().then(|| {
            settings_group(
                Some(t!("Memory usage").into()),
                Some(
                    h_flex()
                        .items_center()
                        .gap_1p5()
                        .child(settings_help_tip(
                            "help-release-image-memory",
                            t!(
                                "Release cached cover images and decoded textures from memory. Covers reload from disk when scrolled back into view."
                            ),
                            cx,
                        ))
                        .child(
                            settings_inline_action(
                                "purge-cover-memory-cache",
                                t!("Release image memory"),
                                cx,
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                    let (count, freed) = this.purge_cover_memory_cache(window, cx);
                                    this.logs.memory = this.sample_memory_snapshot(window, cx);
                                    this.notify_success(t!(
                                        "Released %{count} cached covers (%{size})",
                                        count = count,
                                        size = format_file_size(freed)
                                    ));
                                    cx.notify();
                                })),
                        )
                        .into_any_element(),
                ),
                vec![v_flex()
                    .w_full()
                    .px_4()
                    .py_3()
                    .gap_1()
                    .children(self.log_memory_details().into_iter().map(|detail| {
                        div()
                            .text_xs()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(p.text_secondary)
                            .child(detail)
                    }))
                    .into_any_element()],
                cx,
            )
        });

        v_flex()
            .w_full()
            .gap_4()
            .child(file_logging_card)
            .children(
                snapshot_card.map(|card| card.searchable(Setting::PlaybackSnapshot, self, cx)),
            )
            .children(memory_card.map(|card| card.searchable(Setting::Memory, self, cx)))
            .into_any_element()
    }
}
