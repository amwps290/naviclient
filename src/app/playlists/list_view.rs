//! 播放列表集合页、空状态及创建和导入入口渲染。

use crate::app::library::playback::LibraryQueueAction;
use crate::app::prelude::*;
use crate::app::widgets::shelf::cover_grid;
use gpui_kit::component::menu::PopupMenuItem;

impl NavidromeApp {
    pub(in crate::app) fn render_playlists(
        &self,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let bilibili = self.browsing_bilibili();
        let supports_server_playlists = self
            .api
            .as_ref()
            .is_some_and(|api| api.capabilities().playlist_read);
        let columns = self.content_columns(window);
        let p = palette(cx);
        if !supports_server_playlists {
            return v_flex()
                .gap_6()
                .child(self.page_header(
                    t!("Playlists"),
                    t!(
                        "%{count} playlists",
                        count = self.local_playlists.list().len()
                    ),
                    cx,
                ))
                .child(self.render_local_playlists_section(window, cx))
                .into_any_element();
        }
        let playlist_list = cover_grid(
            columns,
            self.state
                .playlists
                .visible_items()
                .iter()
                .map(|playlist| {
                    let playlist_for_click = playlist.clone();
                    let playlist_for_play = playlist.clone();
                    let playlist_for_menu = playlist.clone();
                    let menu_app = cx.entity().downgrade();
                    let hover_key = format!("playlist-row-{}", playlist.id);
                    let hovered = self.state.hovered_item.as_deref() == Some(hover_key.as_str());
                    let hover_key_for_cb = hover_key.clone();
                    let shared_owner =
                        (!crate::playlist::can_edit(playlist, &self.config.username))
                            .then_some(playlist.owner.as_deref())
                            .flatten();
                    let details = if bilibili {
                        t!(
                            "%{count} videos",
                            count = playlist.song_count.unwrap_or_default()
                        )
                        .to_string()
                    } else {
                        playlist_card_subtitle(
                            playlist.song_count.unwrap_or_default(),
                            playlist.duration,
                            shared_owner,
                        )
                    };
                    v_flex()
                        .id(SharedString::from(hover_key))
                        .min_w_0()
                        .gap_1()
                        .cursor_pointer()
                        .on_hover(cx.listener(move |this, hovering, _, cx| {
                            this.set_hovered(&hover_key_for_cb, *hovering, cx);
                        }))
                        .child(
                            div()
                                .relative()
                                .w(px(columns.width))
                                .h(px(columns.width))
                                .mb_1()
                                .child(self.render_cover_styled(
                                    playlist.cover_art.as_deref(),
                                    columns.width,
                                    tokens::radius::COVER,
                                    cover_shadow(hovered, cx),
                                ))
                                .when(hovered, |this| {
                                    this.child(
                                        div()
                                            .absolute()
                                            .right_2()
                                            .bottom_2()
                                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                cx.stop_propagation()
                                            })
                                            .child(
                                                round_play_button(
                                                    SharedString::from(format!(
                                                        "playlist-play-{}",
                                                        playlist.id
                                                    )),
                                                    PlayerIcon::Play,
                                                    t!("Play all"),
                                                    tokens::HOVER_PLAY_BUTTON,
                                                    cx,
                                                )
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.queue_playlist(
                                                        playlist_for_play.clone(),
                                                        LibraryQueueAction::ReplaceAndPlay,
                                                    );
                                                    cx.notify();
                                                })),
                                            ),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(tokens::BODY))
                                .font_weight(FontWeight::MEDIUM)
                                .truncate()
                                .child(playlist.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(tokens::META))
                                .text_color(p.text_secondary)
                                .truncate()
                                .child(details),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_playlist(playlist_for_click.clone());
                            cx.notify();
                        }))
                        .context_menu(move |menu, _, cx| {
                            let playlist = playlist_for_menu.clone();
                            menu_app
                                .update(cx, |this, cx| {
                                    let play = playlist.clone();
                                    let append = playlist.clone();
                                    let append_owner =
                                        this.api.as_ref().map(|api| api.id().clone());
                                    let append_label =
                                        this.saved_queue_label(append_owner.as_ref()).map_or_else(
                                            || t!("Append all"),
                                            |source| {
                                                t!(
                                                    "Append all to the “%{source}” queue",
                                                    source = source
                                                )
                                            },
                                        );
                                    let rename = playlist.clone();
                                    let delete = playlist.clone();
                                    let editable = !this.browsing_bilibili()
                                        && crate::playlist::can_edit(
                                            &playlist,
                                            &this.config.username,
                                        )
                                        && !this.state.playlists.editing();
                                    let mut menu = menu
                                        .item(PopupMenuItem::new(t!("Play all")).on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.queue_playlist(
                                                    play.clone(),
                                                    LibraryQueueAction::ReplaceAndPlay,
                                                );
                                                cx.notify();
                                            }),
                                        ))
                                        .item(PopupMenuItem::new(append_label).on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                if this.api.as_ref().map(MusicSource::id)
                                                    != append_owner.as_ref()
                                                {
                                                    return;
                                                }
                                                this.queue_playlist(
                                                    append.clone(),
                                                    LibraryQueueAction::Append,
                                                );
                                                cx.notify();
                                            }),
                                        ));
                                    if !this.browsing_bilibili() {
                                        menu = menu
                                            .separator()
                                            .item(
                                                PopupMenuItem::new(t!("Rename"))
                                                    .disabled(!editable)
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.name_playlist(
                                                                Some(rename.clone()),
                                                                vec![],
                                                                window,
                                                                cx,
                                                            );
                                                        },
                                                    )),
                                            )
                                            .item(
                                                PopupMenuItem::new(t!("Delete"))
                                                    .disabled(!editable)
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.delete_playlist(
                                                                delete.clone(),
                                                                window,
                                                                cx,
                                                            );
                                                        },
                                                    )),
                                            );
                                    }
                                    menu
                                })
                                .expect("app owns playlist card menu")
                        })
                        .into_any_element()
                })
                .collect::<Vec<_>>(),
        );

        v_flex()
            .gap_6()
            .child(
                h_flex()
                    .w_full()
                    .items_end()
                    .gap_3()
                    .flex_wrap()
                    .child(div().flex_1().min_w(px(240.0)).child(self.page_header(
                        if bilibili { t!("My Bilibili favorites") } else { t!("Playlists") },
                        if bilibili {
                            t!("%{count} favorite folders", count = self.state.playlists.items().len())
                        } else {
                            t!("%{count} playlists", count = self.state.playlists.items().len())
                        },
                        cx,
                    )))
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .when(!bilibili, |this| {
                                let app = cx.entity().downgrade();
                                let disabled = self.state.playlists.editing() || self.api.is_none();
                                this.child(
                                    icon_button(
                                        "add-playlist",
                                        KitIcon::Plus,
                                        t!("New playlist"),
                                        tokens::ICON_BUTTON_SM,
                                    )
                                    .disabled(disabled)
                                    .dropdown_menu(move |menu, _, cx| {
                                        app.update(cx, |_, cx| {
                                            menu.item(
                                                PopupMenuItem::new(t!("New playlist"))
                                                    .icon(KitIcon::Plus)
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.name_playlist(
                                                            None,
                                                            vec![],
                                                            window,
                                                            cx,
                                                        );
                                                    })),
                                            )
                                            .item(
                                                PopupMenuItem::new(t!("Import playlist"))
                                                    .icon(AppIcon::Download)
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.open_import_dialog(window, cx);
                                                    })),
                                            )
                                        })
                                        .expect("app owns playlist header menu")
                                    }),
                                )
                            })
                            .child(self.header_refresh_button(
                                "refresh-playlists",
                                if bilibili { t!("Refresh favorites") } else { t!("Refresh playlists") },
                                self.state.playlists.list_loading(),
                                cx,
                                |this, _cx| this.load_playlists(),
                            )),
                    ),
            )
            .when(
                self.state.playlists.items().is_empty() && self.state.playlists.list_loading(),
                |this| this.child(self.render_album_skeleton_grid(window, cx)),
            )
            .when_some(self.state.playlists.list_error(), |this, error| {
                this.child(
                    div().text_sm().text_color(palette(cx).text_secondary).child(error.to_string()),
                )
            })
            .when(
                self.state.playlists.items().is_empty()
                    && !self.state.playlists.list_loading()
                    && self.state.playlists.list_error().is_none(),
                |this| {
                    this.child(
                        v_flex()
                            .w_full()
                            .min_h(px(180.0))
                            .items_center()
                            .justify_center()
                            .gap_2()
                            .px_6()
                            .text_center()
                            .child(
                                Icon::new(AppIcon::Playlists)
                                    .with_size(px(28.0))
                                    .text_color(cx.theme().muted_foreground.opacity(0.72)),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(if bilibili { t!("No Bilibili favorites yet") } else { t!("No playlists are available.") }),
                            )
                            .child(
                                div()
                                    .max_w(px(420.0))
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(if bilibili { t!("Save videos to your favorites in Bilibili, then refresh here.") } else { t!("Create a playlist or import one to organize your music.") }),
                            ),
                    )
                },
            )
            .when(!self.state.playlists.items().is_empty(), |this| {
                this.child(playlist_list)
            })
            .child(self.render_local_playlists_section(window, cx))
            .into_any_element()
    }
}

fn playlist_card_subtitle(
    track_count: i32,
    duration: Option<i32>,
    shared_owner: Option<&str>,
) -> String {
    let mut parts = vec![t!("%{track_count} tracks", track_count = track_count).to_string()];
    if duration.is_some() {
        parts.push(format_duration(duration));
    }
    if let Some(owner) = shared_owner {
        parts.push(t!("Shared").to_string());
        parts.push(owner.to_string());
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests;
