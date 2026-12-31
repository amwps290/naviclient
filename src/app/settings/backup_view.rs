//! Settings UI and actions for one-click personal data backup & migration,
//! including a pre-restore preview & selective restore dialog.

use std::path::PathBuf;

use chrono::{DateTime, Local};
use gpui_kit::component::dialog::Dialog;

use super::components::{
    settings_card, settings_divider, settings_group, settings_help_tip, settings_inline_action,
    settings_inline_brand_action, settings_row, settings_row_with_help,
};
use super::state::{RestoreBackupDialog, SettingsDialog};
use crate::app::prelude::*;
use crate::app::settings::search::{Searchable, Setting};
use crate::app::widgets::segmented_pill::{
    sliding_segmented_control, SegmentedItem, SegmentedStyle,
};
use crate::backup::{
    apply_equalizer_backup, apply_preferences_backup, apply_sources_backup, build_bundle,
    count_local_favorites, count_playback_sessions, default_backups_dir, import_local_favorites,
    import_playback_sessions, read_bundle, write_bundle, write_safety_snapshot, BackupBundle,
    BackupSelection, RestoreMode, RestoreSummary,
};

impl NavidromeApp {
    pub(in crate::app) fn render_backup_settings_group(
        &self,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let sel = self.state.settings.backup_selection;
        let sources_count = self.config.sources.len();
        let proxies_count = self.config.network.proxies.len();
        let local_playlists_count = self.local_playlists.list().len();
        let listening_count = self.listening_log.export_all().len();
        let lyrics_count = self.lyrics_cache.export_preferences().songs.len();
        let (cached_lyrics_count, _) = self.lyrics_cache.stats();
        let local_favs_count = count_local_favorites(&self.config);
        let sessions_count = count_playback_sessions(&self.config);

        // When the dependent switch is hidden, point to its prerequisite.
        let lyrics_target = if !sel.lyrics_preferences
            && self.state.settings.search.selected == Some(Setting::BackupCached)
        {
            Setting::BackupCached
        } else {
            Setting::BackupLyrics
        };
        let mut rows = vec![
            settings_row_with_help(
                t!("App settings & shortcuts"),
                "help-backup-config",
                t!("Includes theme, language, playback preferences, lyrics policy, and shortcuts."),
                Switch::new("backup-include-config")
                    .checked(sel.config)
                    .accessibility_label(t!("App settings & shortcuts"))
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.state.settings.backup_selection.config = *checked;
                        cx.notify();
                    }))
                    .into_any_element(),
                cx,
            )
            .searchable(Setting::BackupSettings, self, cx),
            settings_row_with_help(
                t!("Music sources & proxies"),
                "help-backup-sources",
                t!("Includes Navidrome servers, WebDAV storage, local folders, and proxy routes (passwords are never exported)."),
                h_flex()
                    .items_center()
                    .gap_2p5()
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette(cx).text_muted)
                            .child(t!(
                                "%{sources} sources · %{proxies} proxies",
                                sources = sources_count,
                                proxies = proxies_count
                            )),
                    )
                    .child(
                        Switch::new("backup-include-sources")
                            .checked(sel.sources)
                            .accessibility_label(t!("Music sources & proxies"))
                            .on_change(cx.listener(|this, checked, _, cx| {
                                this.state.settings.backup_selection.sources = *checked;
                                cx.notify();
                            })),
                    )
                    .into_any_element(),
                cx,
            )
            .searchable(Setting::BackupSources, self, cx),
            settings_row(
                t!("Equalizer presets"),
                Some(
                    t!(
                        "%{count} custom presets",
                        count = self.config.equalizer.custom_presets.len()
                    )
                    .into(),
                ),
                Switch::new("backup-include-eq")
                    .checked(sel.equalizer)
                    .accessibility_label(t!("Equalizer presets"))
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.state.settings.backup_selection.equalizer = *checked;
                        cx.notify();
                    }))
                    .into_any_element(),
                cx,
            )
            .searchable(Setting::BackupEq, self, cx),
            settings_row(
                t!("Lyrics selections & timing offsets"),
                Some(t!("%{count} saved track preferences", count = lyrics_count).into()),
                Switch::new("backup-include-lyrics")
                    .checked(sel.lyrics_preferences)
                    .accessibility_label(t!("Lyrics selections & timing offsets"))
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.state.settings.backup_selection.lyrics_preferences = *checked;
                        cx.notify();
                    }))
                    .into_any_element(),
                cx,
            )
            .searchable(lyrics_target, self, cx),
        ];

        if sel.lyrics_preferences {
            rows.push(settings_row_with_help(
                t!("Include cached lyrics text"),
                "help-backup-lyrics-bodies",
                t!("Also include automatically fetched online lyrics text for offline migration (increases backup size)."),
                h_flex()
                    .items_center()
                    .gap_2p5()
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette(cx).text_muted)
                            .child(t!("%{count} cached lyrics", count = cached_lyrics_count)),
                    )
                    .child(
                        Switch::new("backup-include-lyrics-bodies")
                            .checked(sel.lyrics_cached_bodies)
                            .accessibility_label(t!("Include cached lyrics text"))
                            .on_change(cx.listener(|this, checked, _, cx| {
                                this.state.settings.backup_selection.lyrics_cached_bodies =
                                    *checked;
                                cx.notify();
                            })),
                    )
                    .into_any_element(),
                cx,
            )
            .searchable(Setting::BackupCached, self, cx));
        }

        rows.extend([
            settings_row(
                t!("Local & WebDAV favorites"),
                Some(t!("%{count} starred items", count = local_favs_count).into()),
                Switch::new("backup-include-local-favorites")
                    .checked(sel.local_favorites)
                    .accessibility_label(t!("Local & WebDAV favorites"))
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.state.settings.backup_selection.local_favorites = *checked;
                        cx.notify();
                    }))
                    .into_any_element(),
                cx,
            )
            .searchable(Setting::BackupFavorites, self, cx),
            settings_row(
                t!("Cross-source local playlists"),
                Some(t!("%{count} local playlists", count = local_playlists_count).into()),
                Switch::new("backup-include-playlists")
                    .checked(sel.local_playlists)
                    .accessibility_label(t!("Cross-source local playlists"))
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.state.settings.backup_selection.local_playlists = *checked;
                        cx.notify();
                    }))
                    .into_any_element(),
                cx,
            )
            .searchable(Setting::BackupPlaylists, self, cx),
            settings_row(
                t!("Playback queues & sessions"),
                Some(t!("%{count} saved sessions", count = sessions_count).into()),
                Switch::new("backup-include-sessions")
                    .checked(sel.playback_sessions)
                    .accessibility_label(t!("Playback queues & sessions"))
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.state.settings.backup_selection.playback_sessions = *checked;
                        cx.notify();
                    }))
                    .into_any_element(),
                cx,
            )
            .searchable(Setting::BackupSessions, self, cx),
            settings_row(
                t!("Local listening log"),
                Some(t!("%{count} logged plays", count = listening_count).into()),
                Switch::new("backup-include-listening")
                    .checked(sel.listening_log)
                    .accessibility_label(t!("Local listening log"))
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.state.settings.backup_selection.listening_log = *checked;
                        cx.notify();
                    }))
                    .into_any_element(),
                cx,
            )
            .searchable(Setting::BackupHistory, self, cx),
            settings_row_with_help(
                t!("Backup archive"),
                "help-backup-archive",
                t!("Before restoring, an automatic safety snapshot is saved to your local backups folder."),
                h_flex()
                    .items_center()
                    .gap_1p5()
                    .flex_wrap()
                    .child(
                        settings_inline_brand_action("export-backup-btn", t!("Export backup…"), cx)
                            .icon(AppIcon::Download)
                            .disabled(!sel.any())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.prompt_export_backup(cx);
                            })),
                    )
                    .child(
                        settings_inline_action("restore-backup-btn", t!("Restore backup…"), cx)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.prompt_restore_backup_preview(window, cx);
                            })),
                    )
                    .child(
                        settings_inline_action("open-backups-dir-btn", t!("Open folder"), cx)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let dir = default_backups_dir();
                                if let Err(error) = std::fs::create_dir_all(&dir) {
                                    this.notify_error(t!(
                                        "Could not open backups directory: %{error}",
                                        error = error
                                    ));
                                    return;
                                }
                                cx.open_with_system(&dir);
                            })),
                    )
                    .into_any_element(),
                cx,
            )
            .searchable(Setting::Backup, self, cx),
        ]);

        settings_group(
            Some(t!("Backup & migration").into()),
            Some(settings_help_tip(
                "help-backup-overview",
                t!("Export or restore your settings, servers, shortcuts, EQ presets, lyrics offsets, local favorites, local playlists, queues, and listening history. Passwords and login sessions are never exported."),
                cx,
            )),
            rows,
            cx,
        )
    }

    pub(in crate::app) fn prompt_export_backup(&mut self, cx: &mut Context<Self>) {
        let selection: BackupSelection = self.state.settings.backup_selection;
        if !selection.any() {
            return;
        }
        let bundle = build_bundle(
            selection,
            &self.config,
            &self.lyrics_cache,
            &self.local_playlists,
            &self.listening_log,
        );
        let date = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let suggested = format!("naviclient-backup-{date}.navibackup.json");
        let default_dir = directories::UserDirs::new()
            .map(|dirs| {
                dirs.document_dir()
                    .unwrap_or_else(|| dirs.home_dir())
                    .to_path_buf()
            })
            .unwrap_or_else(|| PathBuf::from("."));
        let receiver = cx.prompt_for_new_path(&default_dir, Some(&suggested));
        cx.spawn(async move |this, cx| {
            let selected = receiver.await.ok().and_then(Result::ok).flatten();
            if let Some(mut path) = selected {
                if path.extension().is_none() {
                    path.set_extension("json");
                }
                let result = write_bundle(&path, &bundle);
                let _ = this.update(cx, |this, cx| {
                    match result {
                        Ok(()) => {
                            this.notify_success(t!(
                                "Backup exported to %{path}",
                                path = path.display()
                            ));
                        }
                        Err(error) => {
                            this.notify_error(t!(
                                "Backup export failed: %{error}",
                                error = format!("{error:#}")
                            ));
                        }
                    }
                    cx.notify();
                });
            }
            Ok::<_, anyhow::Error>(())
        })
        .detach();
    }

    /// Pick a `.navibackup.json` archive and open the pre-restore preview & selective restore dialog.
    pub(in crate::app) fn prompt_restore_backup_preview(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t!("Select backup file to restore").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let selected = receiver
                .await
                .ok()
                .and_then(Result::ok)
                .flatten()
                .and_then(|mut paths| paths.drain(..).next());
            if let Some(path) = selected {
                let file_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("backup.json")
                    .to_string();
                let parsed = read_bundle(&path);
                let _ = this.update_in(cx, |this, window, cx| {
                    match parsed {
                        Ok(bundle) => {
                            let selection = bundle.selection_from_contents();
                            this.state
                                .settings
                                .open_dialog(SettingsDialog::RestoreBackup(Box::new(
                                    RestoreBackupDialog {
                                        file_name,
                                        bundle,
                                        selection,
                                        mode: RestoreMode::Merge,
                                    },
                                )));
                            this.show_settings_dialog(window, cx);
                        }
                        Err(error) => {
                            this.notify_error(t!(
                                "Invalid backup file: %{error}",
                                error = format!("{error:#}")
                            ));
                        }
                    }
                    cx.notify();
                });
            }
            Ok::<_, anyhow::Error>(())
        })
        .detach();
    }

    pub(in crate::app) fn render_restore_backup_dialog(
        &self,
        dialog: Dialog,
        state: &RestoreBackupDialog,
        cx: &Context<Self>,
    ) -> Dialog {
        let p = palette(cx);
        let bundle = &state.bundle;
        let sel = state.selection;
        let mode = state.mode;

        let exported_time = DateTime::from_timestamp(bundle.exported_at as i64, 0)
            .map(|dt| {
                dt.with_timezone(&Local)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_else(|| "—".to_string());
        let app_ver = if bundle.app_version.trim().is_empty() {
            format!("v{}", bundle.schema_version)
        } else {
            format!("v{}", bundle.app_version)
        };

        let mut rows: Vec<gpui_kit::AnyElement> = Vec::new();
        if bundle.config.is_some() {
            rows.push(settings_row(
                t!("App settings & shortcuts"),
                None,
                Switch::new("restore-pick-config")
                    .checked(sel.config)
                    .accessibility_label(t!("App settings & shortcuts"))
                    .on_change(cx.listener(|this, checked, _, cx| {
                        if let Some(SettingsDialog::RestoreBackup(dlg)) =
                            this.state.settings.dialog.as_mut()
                        {
                            dlg.selection.config = *checked;
                            cx.notify();
                        }
                    }))
                    .into_any_element(),
                cx,
            ));
        }
        if let Some(sources) = bundle.effective_sources() {
            rows.push(settings_row(
                t!("Music sources & proxies"),
                Some(
                    t!(
                        "%{sources} sources · %{proxies} proxies",
                        sources = sources.sources.len().max(sources.servers.len()),
                        proxies = sources.network.proxies.len()
                    )
                    .into(),
                ),
                Switch::new("restore-pick-sources")
                    .checked(sel.sources)
                    .accessibility_label(t!("Music sources & proxies"))
                    .on_change(cx.listener(|this, checked, _, cx| {
                        if let Some(SettingsDialog::RestoreBackup(dlg)) =
                            this.state.settings.dialog.as_mut()
                        {
                            dlg.selection.sources = *checked;
                            cx.notify();
                        }
                    }))
                    .into_any_element(),
                cx,
            ));
        }
        if let Some(eq) = bundle.equalizer.as_ref() {
            rows.push(settings_row(
                t!("Equalizer presets"),
                Some(t!("%{count} custom presets", count = eq.custom_presets.len()).into()),
                Switch::new("restore-pick-eq")
                    .checked(sel.equalizer)
                    .accessibility_label(t!("Equalizer presets"))
                    .on_change(cx.listener(|this, checked, _, cx| {
                        if let Some(SettingsDialog::RestoreBackup(dlg)) =
                            this.state.settings.dialog.as_mut()
                        {
                            dlg.selection.equalizer = *checked;
                            cx.notify();
                        }
                    }))
                    .into_any_element(),
                cx,
            ));
        }
        if let Some(lyrics) = bundle.lyrics_preferences.as_ref() {
            rows.push(settings_row(
                t!("Lyrics selections & timing offsets"),
                Some(
                    format!(
                        "{} · {}",
                        t!(
                            "%{count} saved track preferences",
                            count = lyrics.songs.len()
                        ),
                        t!("%{count} cached lyrics", count = lyrics.bodies.len())
                    )
                    .into(),
                ),
                Switch::new("restore-pick-lyrics")
                    .checked(sel.lyrics_preferences)
                    .accessibility_label(t!("Lyrics selections & timing offsets"))
                    .on_change(cx.listener(|this, checked, _, cx| {
                        if let Some(SettingsDialog::RestoreBackup(dlg)) =
                            this.state.settings.dialog.as_mut()
                        {
                            dlg.selection.lyrics_preferences = *checked;
                            cx.notify();
                        }
                    }))
                    .into_any_element(),
                cx,
            ));
        }
        if let Some(favs) = bundle.local_favorites.as_ref().filter(|f| !f.is_empty()) {
            let total: usize = favs.iter().map(|f| f.total()).sum();
            rows.push(settings_row(
                t!("Local & WebDAV favorites"),
                Some(t!("%{count} starred items", count = total).into()),
                Switch::new("restore-pick-local-favorites")
                    .checked(sel.local_favorites)
                    .accessibility_label(t!("Local & WebDAV favorites"))
                    .on_change(cx.listener(|this, checked, _, cx| {
                        if let Some(SettingsDialog::RestoreBackup(dlg)) =
                            this.state.settings.dialog.as_mut()
                        {
                            dlg.selection.local_favorites = *checked;
                            cx.notify();
                        }
                    }))
                    .into_any_element(),
                cx,
            ));
        }
        if let Some(playlists) = bundle.local_playlists.as_ref().filter(|p| !p.is_empty()) {
            rows.push(settings_row(
                t!("Cross-source local playlists"),
                Some(t!("%{count} local playlists", count = playlists.len()).into()),
                Switch::new("restore-pick-playlists")
                    .checked(sel.local_playlists)
                    .accessibility_label(t!("Cross-source local playlists"))
                    .on_change(cx.listener(|this, checked, _, cx| {
                        if let Some(SettingsDialog::RestoreBackup(dlg)) =
                            this.state.settings.dialog.as_mut()
                        {
                            dlg.selection.local_playlists = *checked;
                            cx.notify();
                        }
                    }))
                    .into_any_element(),
                cx,
            ));
        }
        if let Some(sessions) = bundle.playback_sessions.as_ref().filter(|s| !s.is_empty()) {
            rows.push(settings_row(
                t!("Playback queues & sessions"),
                Some(t!("%{count} saved sessions", count = sessions.len()).into()),
                Switch::new("restore-pick-sessions")
                    .checked(sel.playback_sessions)
                    .accessibility_label(t!("Playback queues & sessions"))
                    .on_change(cx.listener(|this, checked, _, cx| {
                        if let Some(SettingsDialog::RestoreBackup(dlg)) =
                            this.state.settings.dialog.as_mut()
                        {
                            dlg.selection.playback_sessions = *checked;
                            cx.notify();
                        }
                    }))
                    .into_any_element(),
                cx,
            ));
        }
        if let Some(log) = bundle.listening_log.as_ref().filter(|l| !l.is_empty()) {
            rows.push(settings_row(
                t!("Local listening log"),
                Some(t!("%{count} logged plays", count = log.len()).into()),
                Switch::new("restore-pick-listening")
                    .checked(sel.listening_log)
                    .accessibility_label(t!("Local listening log"))
                    .on_change(cx.listener(|this, checked, _, cx| {
                        if let Some(SettingsDialog::RestoreBackup(dlg)) =
                            this.state.settings.dialog.as_mut()
                        {
                            dlg.selection.listening_log = *checked;
                            cx.notify();
                        }
                    }))
                    .into_any_element(),
                cx,
            ));
        }

        let mut list_card = settings_card(cx);
        for (idx, row) in rows.into_iter().enumerate() {
            if idx > 0 {
                list_card = list_card.child(settings_divider(cx));
            }
            list_card = list_card.child(row);
        }

        let mode_picker = {
            let items = [
                (RestoreMode::Merge, t!("Merge")),
                (RestoreMode::Overwrite, t!("Overwrite")),
            ]
            .into_iter()
            .map(|(choice, label)| {
                let handler = cx.listener(move |this, _, _, cx| {
                    if let Some(SettingsDialog::RestoreBackup(dlg)) =
                        this.state.settings.dialog.as_mut()
                    {
                        dlg.mode = choice;
                        cx.notify();
                    }
                });
                SegmentedItem {
                    id: SharedString::from(format!("restore-mode-{choice:?}")).into(),
                    label: label.into(),
                    tooltip: None,
                    on_click: Box::new(handler),
                }
            })
            .collect();
            sliding_segmented_control(
                "restore-backup-mode-spring",
                items,
                usize::from(mode == RestoreMode::Overwrite),
                SegmentedStyle::subtle(26.0, 82.0, 12.0, cx),
                cx,
            )
        };

        let confirm_btn = if mode == RestoreMode::Overwrite {
            danger_button("confirm-restore-backup")
        } else {
            primary_button("confirm-restore-backup")
        }
        .label(t!("Restore selected"))
        .dialog_action()
        .disabled(!sel.any())
        .on_click(cx.listener(|this, _, window, cx| {
            this.confirm_restore_backup(window, cx);
        }));

        dialog
            .w(px(520.0))
            .title(t!("Restore backup"))
            .child(
                v_flex()
                    .w_full()
                    .gap_3()
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_secondary)
                            .child(format!("{} · {} · {}", state.file_name, exported_time, app_ver)),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text)
                                    .child(t!("Restore mode")),
                            )
                            .child(mode_picker),
                    )
                    .child(list_card)
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_muted)
                            .child(t!(
                                "Before restoring, an automatic safety snapshot is saved to your local backups folder."
                            )),
                    ),
            )
            .footer(
                h_flex()
                    .w_full()
                    .justify_end()
                    .gap_2()
                    .child(
                        ghost_button("cancel-restore-backup")
                            .label(t!("Cancel"))
                            .dialog_action()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.cancel_settings_dialog(window, cx);
                            })),
                    )
                    .child(confirm_btn),
            )
    }

    fn confirm_restore_backup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(SettingsDialog::RestoreBackup(dlg)) = self.state.settings.dialog.clone() else {
            return;
        };
        match self.apply_backup_bundle(dlg.bundle, dlg.selection, dlg.mode) {
            Ok(summary) => {
                self.state.settings.dismiss_dialog();
                window.close_dialog(cx);
                let mut parts = Vec::new();
                if summary.sources_restored > 0 {
                    parts
                        .push(t!("%{count} sources", count = summary.sources_restored).to_string());
                }
                if summary.lyrics_restored > 0 {
                    parts.push(t!("%{count} lyrics", count = summary.lyrics_restored).to_string());
                }
                if summary.local_favorites_restored > 0 {
                    parts.push(
                        t!(
                            "%{count} starred items",
                            count = summary.local_favorites_restored
                        )
                        .to_string(),
                    );
                }
                if summary.playlists_restored > 0 {
                    parts.push(
                        t!(
                            "%{count} local playlists",
                            count = summary.playlists_restored
                        )
                        .to_string(),
                    );
                }
                if summary.sessions_restored > 0 {
                    parts.push(
                        t!("%{count} saved sessions", count = summary.sessions_restored)
                            .to_string(),
                    );
                }
                if summary.listening_entries_restored > 0 {
                    parts.push(
                        t!(
                            "%{count} logged plays",
                            count = summary.listening_entries_restored
                        )
                        .to_string(),
                    );
                }
                if parts.is_empty() {
                    self.notify_success(t!("Backup restored."));
                } else {
                    self.notify_success(t!(
                        "Backup restored: %{details}",
                        details = parts.join(" · ")
                    ));
                }
                if summary.sources_restored > 0 {
                    self.reconnect_active_server();
                }
            }
            Err(error) => {
                self.notify_error(t!(
                    "Backup restore failed: %{error}",
                    error = format!("{error:#}")
                ));
            }
        }
        cx.notify();
    }

    fn apply_backup_bundle(
        &mut self,
        bundle: BackupBundle,
        selection: BackupSelection,
        mode: RestoreMode,
    ) -> anyhow::Result<RestoreSummary> {
        let snapshot_path = write_safety_snapshot(
            &default_backups_dir(),
            &self.config,
            &self.lyrics_cache,
            &self.local_playlists,
            &self.listening_log,
        )?;
        let overwrite = mode == RestoreMode::Overwrite;
        let mut summary = RestoreSummary {
            safety_snapshot: Some(snapshot_path),
            ..Default::default()
        };

        let mut config_changed = false;
        let mut next_config = self.config.clone();
        if selection.config {
            if let Some(incoming_cfg) = bundle.config.as_ref() {
                next_config = apply_preferences_backup(&next_config, incoming_cfg);
                summary.config_restored = true;
                config_changed = true;
            }
        }
        if selection.sources {
            if let Some(incoming_sources) = bundle.effective_sources() {
                let (updated, count) = apply_sources_backup(&next_config, &incoming_sources, mode);
                next_config = updated;
                summary.sources_restored = count;
                config_changed = true;
            }
        }
        if selection.equalizer {
            if let Some(incoming_eq) = bundle.equalizer.as_ref() {
                next_config.equalizer =
                    apply_equalizer_backup(&next_config.equalizer, incoming_eq, mode);
                summary.equalizer_restored = true;
                config_changed = true;
            }
        }
        if config_changed {
            config::save(&next_config)?;
            let previous_density = self.config.song_list_density;
            self.config = next_config;
            self.sync_song_list_density(previous_density);
            self.audio.set_equalizer(self.config.equalizer.clone());
        }

        if selection.lyrics_preferences {
            if let Some(lyrics_backup) = bundle.lyrics_preferences {
                summary.lyrics_restored = self
                    .lyrics_cache
                    .import_preferences(lyrics_backup, overwrite)?;
            }
        }
        if selection.local_favorites {
            if let Some(favs) = bundle.local_favorites.as_ref() {
                summary.local_favorites_restored = import_local_favorites(favs, mode)?;
            }
        }
        if selection.local_playlists {
            if let Some(playlists) = bundle.local_playlists {
                summary.playlists_restored = self
                    .local_playlists
                    .import_playlists(playlists, overwrite)?;
                if let Some(active_id) = self
                    .state
                    .active_local_playlist
                    .as_ref()
                    .map(|p| p.id.clone())
                {
                    self.state
                        .set_active_local_playlist(self.local_playlists.get(&active_id).cloned());
                }
            }
        }
        if selection.playback_sessions {
            if let Some(sessions) = bundle.playback_sessions.as_ref() {
                summary.sessions_restored = import_playback_sessions(sessions, mode)?;
            }
        }
        if selection.listening_log {
            if let Some(entries) = bundle.listening_log {
                summary.listening_entries_restored =
                    self.listening_log.import_entries(entries, overwrite)?;
                self.state.insights.mark_dirty();
            }
        }
        Ok(summary)
    }
}
