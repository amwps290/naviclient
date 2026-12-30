//! Player bar layout, current-track information and accessory controls.

use crate::app::library::navigation::{album_for_song, artist_for_song};
use crate::app::prelude::*;
use crate::app::shortcuts::bindings::shortcut_display;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};

mod layout;
#[cfg(test)]
mod tests;

use layout::DockContent;
pub(in crate::app) use layout::PlayerBarLayout;

/// Show the source only for a cross-library track. It shares the metadata
/// line, never the title, status/retry slot or transport controls.
pub(super) fn source_metadata(
    metadata: gpui_kit::AnyElement,
    source: Option<&str>,
    source_only: bool,
    accent: Hsla,
) -> gpui_kit::AnyElement {
    let Some(source) = source else {
        return metadata;
    };
    let hint = t!("Playing from %{source}", source = source).into_owned();
    let badge = h_flex()
        .id("player-track-source")
        .debug_selector(|| "player-track-source".into())
        .aria_label(hint.clone())
        .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
        .min_w_0()
        .max_w_full()
        .when(!source_only, |this| this.max_w(relative(0.55)))
        .h(px(16.0))
        .gap(px(3.0))
        .px(px(4.0))
        .rounded(px(5.0))
        .bg(accent.opacity(0.10))
        .text_color(accent)
        .child(Icon::new(AppIcon::Waveform).with_size(px(11.0)))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(11.0))
                .line_height(px(16.0))
                .font_weight(FontWeight::MEDIUM)
                .child(source.to_owned()),
        );
    h_flex()
        .w_full()
        .min_w_0()
        .gap(px(5.0))
        .child(badge)
        .when(!source_only, |row| {
            row.child(div().flex_1().min_w_0().truncate().child(metadata))
        })
        .into_any_element()
}

/// The title and subtitle share the same shrinking column in all dock sizes.
fn track_content(
    cover: Option<gpui_kit::AnyElement>,
    title: SharedString,
    subtitle: gpui_kit::AnyElement,
    animation_id: Option<SharedString>,
) -> gpui_kit::Div {
    let text = v_flex()
        .relative()
        .flex_1()
        .min_w_0()
        .gap(px(2.0))
        .child(
            div()
                .debug_selector(|| "dock-title".into())
                .text_size(px(tokens::BODY))
                .font_weight(FontWeight::SEMIBOLD)
                .truncate()
                .child(title),
        )
        // The source badge, ordinary metadata and retry control have different
        // intrinsic heights. Keep one baseline when the browsing source changes.
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .h(px(20.0))
                .text_xs()
                .child(div().w_full().min_w_0().child(subtitle)),
        );
    let text = if let Some(id) = animation_id {
        text.with_animation(
            id,
            Animation::new(motion::FAST).with_easing(ease_out_quint()),
            |this, delta| {
                this.top(px(motion::lerp(4.0, 0.0, delta)))
                    .opacity(motion::lerp(0.45, 1.0, delta))
            },
        )
        .into_any_element()
    } else {
        text.into_any_element()
    };
    h_flex()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .gap(px(8.0))
        .p_1()
        .children(cover)
        .child(text)
}

impl NavidromeApp {
    pub(in crate::app) fn render_player(
        &self,
        layout: PlayerBarLayout,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let playback = self.playback_for_display();
        let accent = palette(cx).brand;
        let tint = self.now_playing_cover_palette().map(|(base, _)| base);
        let queue_open = self.state.queue_drawer_open;
        let lyrics = toggle_icon_button(
            "player-overlay-lyrics",
            AppIcon::Translation,
            if self.overlay_lyrics_open() {
                if self.config.lyrics.overlay.locked {
                    t!("Unlock desktop lyrics")
                } else {
                    t!("Close desktop lyrics")
                }
            } else {
                t!("Desktop lyrics")
            },
            self.overlay_lyrics_open(),
            tokens::ICON_BUTTON_MD,
            cx,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            if this.overlay_lyrics_open() && this.config.lyrics.overlay.locked {
                this.set_overlay_lyrics_locked(false, cx);
            } else {
                this.toggle_overlay_lyrics(cx);
            }
        }));
        let queue = toggle_icon_button(
            "player-queue",
            AppIcon::Queue,
            t!(
                "Queue (%{shortcut})",
                shortcut =
                    shortcut_display(self.config.shortcuts.binding(ShortcutAction::ToggleQueue))
            ),
            queue_open,
            tokens::ICON_BUTTON_MD,
            cx,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.state.settings.close();
            this.state.queue_drawer_open = !this.state.queue_drawer_open;
            if !this.state.queue_drawer_open {
                this.clear_song_multi();
            }
            cx.notify();
        }));
        DockContent {
            track: self.render_player_track(layout, &playback, cx),
            transport: self.player_transport_buttons(
                &playback,
                layout != PlayerBarLayout::Wide,
                cx,
            ),
            shuffle: self.shuffle_button(cx),
            repeat: self.repeat_button(cx),
            lyrics,
            equalizer: self.render_eq_popover(cx),
            favorite: self.favoritable_now_playing().map(|song| {
                self.favorite_button_sized(FavoriteKind::Song, &song.id, tokens::ICON_BUTTON_MD, cx)
            }),
            queue,
            volume: self.render_volume_control(accent, cx),
            progress: self.render_player_progress(
                &playback,
                accent,
                cx.theme().muted_foreground,
                None,
                cx,
            ),
        }
        .render(layout, tint, cx)
    }

    fn render_player_track(
        &self,
        layout: PlayerBarLayout,
        playback: &PlaybackState,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let song = self.state.now_playing.as_ref();
        let source = self.other_playback_label();
        let cover = layout.cover_size().map(|size| match song {
            Some(song) => self.render_song_cover_styled(
                song,
                size,
                tokens::radius::CONTROL,
                cover_shadow(false, cx),
            ),
            None => self.render_cover(None, size, cx),
        });
        let title = song
            .map(|song| song.title.clone().into())
            .unwrap_or_else(|| t!("No track playing").into());
        let subtitle = self
            .player_feedback(
                playback,
                palette(cx).brand,
                layout == PlayerBarLayout::Narrow,
                cx,
            )
            .unwrap_or_else(|| {
                let metadata = match song {
                    Some(song) => match song.bilibili_subtitle() {
                        Some(subtitle) => div().truncate().child(subtitle).into_any_element(),
                        None => self.song_artist_link(
                            format!("player-bar-artist-{}", song.id),
                            song,
                            cx,
                        ),
                    },
                    None => div()
                        .truncate()
                        .child(t!("Choose a song from your library."))
                        .into_any_element(),
                };
                source_metadata(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child(metadata)
                        .into_any_element(),
                    source.as_deref(),
                    layout == PlayerBarLayout::Narrow,
                    palette(cx).brand,
                )
            });
        let track = track_content(
            cover,
            title,
            subtitle,
            song.map(|s| format!("player-bar-track-{}", s.id).into()),
        );
        if let Some(song) = song {
            // 悬停提示显示完整标题/艺人（长标题被截断时也能看全文），
            // 并说明点击可打开正在播放页。
            let tooltip_title = song
                .bilibili_subtitle()
                .map(|subtitle| format!("{}\n{subtitle}", song.title))
                .unwrap_or_else(|| song.title.clone());
            let tooltip_artist = song
                .bilibili_part
                .as_ref()
                .map(|part| t!("Uploader: %{name}", name = part.uploader).to_string())
                .unwrap_or_else(|| song.artist.clone());
            let tooltip_text = if tooltip_artist.trim().is_empty() {
                t!("%{title}\nOpen now playing", title = tooltip_title).to_string()
            } else {
                t!(
                    "%{title} — %{artist}\nOpen now playing",
                    title = tooltip_title,
                    artist = tooltip_artist
                )
                .to_string()
            };
            let tooltip_text = if let Some(source) = source {
                let context = t!(
                    "Playing from %{source} · Browsing %{library}",
                    source = source,
                    library = self.active_server_label()
                );
                format!("{context}\n{tooltip_text}")
            } else {
                tooltip_text
            };
            track
                .id("now-playing-info")
                .cursor_pointer()
                .rounded(px(tokens::radius::COVER))
                .hover(|style| style.bg(palette(cx).ghost_hover))
                .aria_label(tooltip_text.clone())
                .tooltip(move |window, cx| Tooltip::new(tooltip_text.clone()).build(window, cx))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_now_playing();
                    cx.notify();
                }))
                .context_menu({
                    let app = cx.entity().downgrade();
                    move |menu, _, cx| {
                        app.update(cx, |this, cx| this.now_playing_context_menu(menu, cx))
                            .expect("app owns now playing menu")
                    }
                })
                .into_any_element()
        } else {
            track.into_any_element()
        }
    }

    pub(in crate::app) fn now_playing_context_menu(
        &self,
        mut menu: PopupMenu,
        cx: &Context<Self>,
    ) -> PopupMenu {
        let Some(song) = self.state.now_playing.clone() else {
            return menu;
        };
        let is_bilibili = song
            .source
            .as_ref()
            .is_some_and(|source| source.provider == crate::source::ProviderKind::Bilibili);
        let browsing_owner = self.browsing_owns_song(&song);
        let capabilities = self
            .api
            .as_ref()
            .map(MusicSource::capabilities)
            .unwrap_or_default();

        if !is_bilibili {
            let radio_seed = song.clone();
            let radio_loading = self.song_radio_loading(&song.id);
            menu = menu.item(
                PopupMenuItem::new(if radio_loading {
                    t!("Building song radio…")
                } else {
                    t!("Start song radio")
                })
                .disabled(
                    self.source_for_song(&song)
                        .is_none_or(|api| !api.capabilities().recommendations)
                        || radio_loading,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.start_song_radio(radio_seed.clone());
                    cx.notify();
                })),
            );
            if let Some(source) = self.other_playback_label() {
                menu = menu.label(t!(
                    "Browse “%{source}” for library actions",
                    source = source
                ));
            }
            let add_song = song.clone();
            menu = menu.item(
                PopupMenuItem::new(t!("Add to playlist…"))
                    .disabled(
                        self.state.playlists.editing()
                            || !browsing_owner
                            || !capabilities.playlist_write,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this.browsing_owns_song(&add_song) {
                            this.choose_playlist(vec![add_song.id.clone()], window, cx);
                        }
                    })),
            );
            if let Some(current) = self.favoritable_now_playing() {
                let key = FavoriteKey::new(FavoriteKind::Song, &current.id);
                menu = menu.item(self.favorite_menu_item(key, cx));
            }
            let song_for_artist = song.clone();
            let artist_available =
                browsing_owner && capabilities.library && artist_for_song(&song).is_some();
            menu = menu.separator().item(
                PopupMenuItem::new(t!("Go to artist"))
                    .disabled(!artist_available)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_song_artist(&song_for_artist);
                        cx.notify();
                    })),
            );
            let song_for_album = song.clone();
            let album_available =
                browsing_owner && capabilities.library && album_for_song(&song).is_some();
            menu = menu.item(
                PopupMenuItem::new(t!("Go to album"))
                    .disabled(!album_available)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_song_album(&song_for_album);
                        cx.notify();
                    })),
            );
        }

        let copy_summary = if song.artist.trim().is_empty() {
            song.title.clone()
        } else {
            format!("{} - {}", song.title, song.artist)
        };
        let song_for_info = song;
        menu.separator()
            .item(
                PopupMenuItem::new(t!("Copy title & artist")).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.copy_text_to_clipboard(copy_summary.clone(), cx);
                    },
                )),
            )
            .item(PopupMenuItem::new(t!("Song info…")).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.open_song_info(song_for_info.clone(), window, cx);
                },
            )))
    }
}
