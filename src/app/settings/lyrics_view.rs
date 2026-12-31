//! Lyrics preferences are persisted before changing live request behavior.

use super::components::{
    settings_group, settings_help_tip, settings_inline_action, settings_inline_picker,
    settings_row, settings_row_with_help,
};
use crate::app::prelude::*;
use crate::app::settings::search::{Searchable, Setting};
use crate::lyrics::provider::ProviderId;
use crate::lyrics::{LyricsPolicy, LyricsSettings};
use gpui_kit::component::menu::PopupMenuItem;

impl LyricsPolicy {
    fn label(self) -> SharedString {
        match self {
            Self::SourceFirst => t!("Music source first"),
            Self::OnlineFirst => t!("Online lyrics first"),
            Self::Manual => t!("Manual search only"),
        }
        .into()
    }
}

impl NavidromeApp {
    pub(in crate::app) fn set_word_lyrics(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let mut next = self.config.clone();
        next.lyrics.word_timing = enabled;
        match config::save(&next) {
            Ok(()) => {
                self.config = next;
            }
            Err(error) => self.notify_error(t!("Could not save lyrics: %{error}", error = error)),
        }
        cx.notify();
    }

    pub(in crate::app) fn change_lyrics_settings(
        &mut self,
        change: impl FnOnce(&mut LyricsSettings),
        cx: &mut Context<Self>,
    ) {
        if self.save_lyrics_settings(change, cx) {
            self.lyrics_ui.cancel();
        }
    }

    /// The search dialog can enable the service without losing its search fields.
    pub(in crate::app) fn save_lyrics_settings(
        &mut self,
        change: impl FnOnce(&mut LyricsSettings),
        cx: &mut Context<Self>,
    ) -> bool {
        let mut next = self.config.clone();
        change(&mut next.lyrics);
        if next.resolve_connection(&next.lyrics.connection).is_err() {
            self.notify_error(t!("Proxy unavailable"));
            return false;
        }
        if let Err(error) = config::save(&next) {
            self.notify_error(t!("Could not save lyrics: %{error}", error = error));
            return false;
        }
        self.config = next;
        self.lyrics_client = None;
        self.refresh_lyrics();
        self.notify_success(t!("Lyrics settings saved."));
        cx.notify();
        true
    }

    pub(in crate::app) fn render_lyrics_settings(
        &self,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let app = cx.entity().downgrade();
        let policy = self.config.lyrics.policy;
        let (count, bytes) = self.lyrics_cache.stats();

        let display_group = settings_group(
            None,
            None,
            vec![
                settings_row_with_help(
                    t!("Word-by-word lyrics"),
                    "help-word-lyrics",
                    t!("Highlight words when timing is available; otherwise follow whole lines."),
                    Switch::new("word-lyrics-enabled")
                        .checked(self.config.lyrics.word_timing)
                        .accessibility_label(t!("Word-by-word lyrics"))
                        .on_change(
                            cx.listener(|this, checked, _, cx| this.set_word_lyrics(*checked, cx)),
                        )
                        .into_any_element(),
                    cx,
                )
                .searchable(Setting::WordTiming, self, cx),
                settings_row_with_help(
                    t!("Show translation"),
                    "help-lyrics-translation",
                    t!("Only translations provided by the lyrics source are displayed."),
                    Switch::new("lyrics-translation-switch")
                        .checked(self.config.show_lyrics_translation)
                        .accessibility_label(t!("Show translation"))
                        .on_change(cx.listener(|this, checked, _, cx| {
                            this.set_show_lyrics_translation(*checked, cx)
                        }))
                        .into_any_element(),
                    cx,
                )
                .searchable(Setting::Translation, self, cx),
            ],
            cx,
        );

        let overlay_open = self.overlay_lyrics_open();
        let overlay = &self.config.lyrics.overlay;
        let overlay_group = settings_group(
            Some(t!("Desktop overlay lyrics").into()),
            None,
            vec![
                settings_row_with_help(
                    t!("Desktop lyrics window"),
                    "help-overlay-lyrics-open",
                    t!("Show a floating, always-on-top lyrics bar over other windows. Hover to reveal playback controls."),
                    Switch::new("overlay-lyrics-open-switch")
                        .checked(overlay_open)
                        .accessibility_label(t!("Desktop lyrics window"))
                        .on_change(cx.listener(|this, checked, _, cx| {
                            if *checked {
                                this.open_overlay_lyrics(cx);
                            } else {
                                this.close_overlay_lyrics(cx);
                            }
                        }))
                        .into_any_element(),
                    cx,
                )
                .searchable(Setting::Overlay, self, cx),
                settings_row_with_help(
                    t!("Two-line display"),
                    "help-overlay-lyrics-two-line",
                    t!("Show translation or the next lyric line below the active line."),
                    Switch::new("overlay-lyrics-two-line-switch")
                        .checked(overlay.two_line)
                        .accessibility_label(t!("Two-line display"))
                        .on_change(cx.listener(|this, _, _, cx| {
                            this.toggle_overlay_lyrics_two_line(cx);
                        }))
                        .into_any_element(),
                    cx,
                )
                .searchable(Setting::TwoLines, self, cx),
                settings_row_with_help(
                    t!("Lock click-through"),
                    "help-overlay-lyrics-lock",
                    t!("Hide the hover toolbar and let clicks pass through. Click the lyrics button on the player bar or toggle here to unlock."),
                    Switch::new("overlay-lyrics-lock-switch")
                        .checked(overlay.locked)
                        .accessibility_label(t!("Lock click-through"))
                        .on_change(cx.listener(|this, checked, _, cx| {
                            this.set_overlay_lyrics_locked(*checked, cx);
                        }))
                        .into_any_element(),
                    cx,
                )
                .searchable(Setting::ClickThrough, self, cx),
                settings_row(
                    t!("Overlay font size"),
                    None,
                    {
                        let p = palette(cx);
                        let dark = cx.theme().is_dark();
                        let pill_bg = if dark {
                            hsla(0.0, 0.0, 1.0, 0.04)
                        } else {
                            p.raised.opacity(0.9)
                        };
                        let pill_border = if dark {
                            hsla(0.0, 0.0, 1.0, 0.09)
                        } else {
                            p.border.opacity(0.85)
                        };
                        h_flex()
                            .items_center()
                            .p_0p5()
                            .gap_0p5()
                            .rounded_full()
                            .bg(pill_bg)
                            .border_1()
                            .border_color(pill_border)
                            .child(
                                ghost_button("settings-overlay-font-smaller")
                                    .label("A-")
                                    .dense_action()
                                    .rounded_full()
                                    .disabled(
                                        overlay.font_size
                                            <= crate::app::player::overlay_lyrics::OVERLAY_MIN_FONT,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.adjust_overlay_lyrics_font(
                                            -crate::app::player::overlay_lyrics::OVERLAY_FONT_STEP,
                                            cx,
                                        );
                                    })),
                            )
                            .child(
                                div()
                                    .min_w(px(52.0))
                                    .text_center()
                                    .text_xs()
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text)
                                    .child(t!("%{size} px", size = overlay.font_size)),
                            )
                            .child(
                                ghost_button("settings-overlay-font-larger")
                                    .label("A+")
                                    .dense_action()
                                    .rounded_full()
                                    .disabled(
                                        overlay.font_size
                                            >= crate::app::player::overlay_lyrics::OVERLAY_MAX_FONT,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.adjust_overlay_lyrics_font(
                                            crate::app::player::overlay_lyrics::OVERLAY_FONT_STEP,
                                            cx,
                                        );
                                    })),
                            )
                            .into_any_element()
                    },
                    cx,
                )
                .searchable(Setting::FontSize, self, cx),
            ],
            cx,
        );

        let online_group = settings_group(
            Some(t!("Online lyrics").into()),
            None,
            vec![
                settings_row_with_help(
                    t!("Online lyrics"),
                    "help-online-lyrics",
                    t!("When enabled, song metadata is sent to the selected lyrics services."),
                    Switch::new("online-lyrics-enabled")
                        .checked(self.config.lyrics.enabled)
                        .accessibility_label(t!("Online lyrics"))
                        .on_change(cx.listener(|this, checked, _, cx| {
                            this.change_lyrics_settings(|s| s.enabled = *checked, cx)
                        }))
                        .into_any_element(),
                    cx,
                )
                .searchable(Setting::OnlineLyrics, self, cx),
                settings_row(
                    t!("Loading policy"),
                    None,
                    settings_inline_picker("lyrics-policy", policy.label(), cx)
                        .dropdown_menu(move |menu, _, cx| {
                            app.update(cx, |_, cx| {
                                [
                                    LyricsPolicy::SourceFirst,
                                    LyricsPolicy::OnlineFirst,
                                    LyricsPolicy::Manual,
                                ]
                                .into_iter()
                                .fold(menu, |menu, choice| {
                                    menu.item(
                                        PopupMenuItem::new(choice.label())
                                            .checked(choice == policy)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.change_lyrics_settings(
                                                    |s| s.policy = choice,
                                                    cx,
                                                )
                                            })),
                                    )
                                })
                            })
                            .expect("app owns lyrics policy menu")
                        })
                        .into_any_element(),
                    cx,
                )
                .searchable(Setting::Policy, self, cx),
                settings_row(
                    t!("Connection"),
                    None,
                    self.connection_picker(
                        "lyrics-connection",
                        &self.config.lyrics.connection,
                        false,
                        |this, connection, cx| {
                            this.change_lyrics_settings(|s| s.connection = connection, cx)
                        },
                        cx,
                    ),
                    cx,
                )
                .searchable(Setting::LyricsConnection, self, cx),
            ],
            cx,
        );

        let source_rows: Vec<_> = ProviderId::ALL
            .into_iter()
            .map(|id| {
                settings_row(
                    id.label(),
                    None,
                    Switch::new(SharedString::from(format!("lyrics-source-{}", id.key())))
                        .checked(self.config.lyrics.sources.contains(&id))
                        .accessibility_label(id.label())
                        .on_change(cx.listener(move |this, checked, _, cx| {
                            this.change_lyrics_settings(
                                |settings| {
                                    settings.sources.retain(|source| *source != id);
                                    if *checked {
                                        settings.sources.push(id);
                                    }
                                },
                                cx,
                            );
                        }))
                        .into_any_element(),
                    cx,
                )
                .searchable(
                    match id {
                        ProviderId::Lrclib => Setting::Lrclib,
                        ProviderId::Kugou => Setting::Kugou,
                        ProviderId::Netease => Setting::Netease,
                    },
                    self,
                    cx,
                )
            })
            .collect();
        let sources_group = settings_group(
            Some(t!("Lyrics sources").into()),
            Some(settings_help_tip(
                "help-lyrics-sources",
                t!(
                    "Automatic lookup tries enabled sources from top to bottom. No account is required."
                ),
                cx,
            )),
            source_rows,
            cx,
        );

        let cache_group = settings_group(
            None,
            None,
            vec![settings_row_with_help(
                t!(
                    "Saved lyrics: %{count} · %{size} MB",
                    count = count,
                    size = format!("{:.2}", bytes as f64 / 1048576.0)
                ),
                "help-lyrics-cache",
                t!("Clearing online cache keeps remembered choices and timing adjustments."),
                settings_inline_action("clear-online-lyrics-cache", t!("Clear online cache"), cx)
                    .on_click(cx.listener(|this, _, _, cx| {
                        match this.lyrics_cache.clear_automatic() {
                            Ok(()) => this.notify_success(t!("Online lyrics cache cleared.")),
                            Err(error) => this
                                .notify_error(t!("Could not save lyrics: %{error}", error = error)),
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
                cx,
            )
            .searchable(Setting::LyricsCache, self, cx)],
            cx,
        );

        v_flex()
            .w_full()
            .gap_5()
            .child(display_group)
            .child(overlay_group)
            .child(online_group)
            .child(sources_group)
            .child(cache_group)
            .into_any_element()
    }
}
