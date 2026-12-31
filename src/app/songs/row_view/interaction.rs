//! Independent playback, selection and keyboard-cursor presentation for a row.

use crate::app::prelude::*;
use crate::app::shell::view_helpers::{song_row_click_action, SongRowClickAction};
use gpui_kit::{ClickEvent, Div, Role, Stateful};

pub(super) struct RowState {
    pub current: bool,
    playing: bool,
    cursor: bool,
    keyboard: bool,
    // None = ordinary list, Some(false) = unselected row during multi-select.
    checked: Option<bool>,
    ready: bool,
    source_description: Option<SharedString>,
    density: SongListDensity,
}

impl RowState {
    pub(super) fn new(
        state: &AppState,
        scope: SongScope,
        index: usize,
        song: &Song,
        playback: &PlaybackState,
        keyboard: bool,
        density: SongListDensity,
    ) -> Self {
        let current = state
            .now_playing
            .as_ref()
            .is_some_and(|playing| playing.id == song.id && playing.source == song.source)
            && match scope {
                SongScope::Queue => state.queue_index == Some(index),
                SongScope::History => index == 0,
                _ => true,
            };
        let selection = &state.song_selection;
        Self {
            current,
            playing: current && playback.active && !playback.paused,
            cursor: selection.cursor() == Some((scope, index)),
            keyboard,
            checked: selection
                .multi()
                .filter(|m| m.scope == scope)
                .map(|_| selection.contains(scope, index)),
            ready: state.song_scope_ready(scope),
            source_description: None,
            density,
        }
    }

    pub(super) fn with_badge(mut self, badge: Option<&super::SourceBadge>) -> Self {
        if let Some(badge) = badge {
            self.ready &= badge.reason.is_none();
            self.source_description = Some(badge.description.clone());
        }
        self
    }

    fn selected(&self) -> bool {
        // Ctrl-click may leave the cursor on a row that was just unchecked.
        self.checked.unwrap_or(self.cursor)
    }

    pub(super) fn surface<V: 'static>(
        &self,
        key: &str,
        group: SharedString,
        label: SharedString,
        number: String,
        cx: &Context<V>,
        dispatch: impl Fn(&mut V, SongRowClickAction, &mut Context<V>) + Copy + 'static,
    ) -> Stateful<Div> {
        let p = palette(cx);
        let label = match &self.source_description {
            Some(source) => SharedString::from(format!("{label} · {source}")),
            None => label,
        };
        let multi_selected = self.checked == Some(true);
        let single_selected = self.checked.is_none() && self.cursor;
        let show_play = self.ready && self.checked.is_none();
        let marker = if multi_selected {
            h_flex()
                .debug_selector(|| "row-check".into())
                .size(px(22.0))
                .justify_center()
                .rounded(px(tokens::radius::CONTROL))
                .bg(p.brand)
                .child(
                    Icon::new(KitIcon::Check)
                        .with_size(px(13.0))
                        .text_color(p.on_brand),
                )
                .into_any_element()
        } else if self.current {
            playing_indicator(key, self.playing, cx)
        } else {
            div()
                .debug_selector(|| "row-number".into())
                .w_full()
                .whitespace_nowrap()
                .text_size(px(tokens::CAPTION))
                .line_height(px(18.0))
                .font_family(cx.theme().mono_font_family.clone())
                .text_center()
                .when(self.cursor, |this| this.font_weight(FontWeight::SEMIBOLD))
                .text_color(if self.cursor { p.text } else { p.text_muted })
                .child(number)
                .into_any_element()
        };
        let position = h_flex()
            .relative()
            .w(px(32.0))
            .h_full()
            .flex_none()
            .justify_center()
            .child(
                h_flex()
                    .w_full()
                    .justify_center()
                    .when(show_play, |this| {
                        this.group_hover(group.clone(), |style| style.invisible())
                    })
                    .child(marker),
            )
            .when(show_play, |this| {
                this.child(
                    h_flex()
                        .absolute()
                        .inset_0()
                        .justify_center()
                        .invisible()
                        .group_hover(group.clone(), |style| style.visible())
                        .child(
                            icon_button(
                                SharedString::from(format!("play-song-{key}")),
                                PlayerIcon::Play,
                                t!("Play"),
                                tokens::ICON_BUTTON_SM,
                            )
                            .debug_selector(|| "row-play".into())
                            .tab_stop(false)
                            .text_color(p.brand)
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(
                                move |this, event: &ClickEvent, _, cx| {
                                    cx.stop_propagation();
                                    // A double click includes the first click that already played.
                                    if event.click_count() > 1 {
                                        return;
                                    }
                                    let action = if event.modifiers().modified() {
                                        song_row_click_action(event.modifiers(), 1)
                                    } else {
                                        SongRowClickAction::Play
                                    };
                                    dispatch(this, action, cx);
                                },
                            )),
                        ),
                )
            });
        // Borders are overlays, so neither focus nor playback shifts the columns.
        h_flex()
            .id(SharedString::from(key.to_owned()))
            .group(group)
            .role(Role::ListItem)
            .aria_label(label)
            .aria_selected(self.selected())
            .w_full()
            .h(px(self.density.row_height()))
            .px_3()
            .relative()
            .rounded(px(tokens::radius::ROW))
            .cursor_pointer()
            .when(single_selected, |this| this.bg(p.ghost_hover))
            .when(multi_selected, |this| this.bg(p.brand_soft))
            .hover(move |style| {
                style.bg(if multi_selected {
                    p.brand_soft_hover
                } else if single_selected {
                    p.ghost_active
                } else {
                    p.text.opacity(0.05)
                })
            })
            .when(self.cursor && self.keyboard, |this| {
                this.child(
                    div()
                        .debug_selector(|| "row-keyboard-ring".into())
                        .absolute()
                        .inset_0()
                        .rounded(px(tokens::radius::ROW))
                        .border_1()
                        .border_color(p.brand.opacity(0.8)),
                )
            })
            .when(self.current, |this| {
                this.aria_description(if self.playing {
                    t!("Playing")
                } else {
                    t!("Now playing")
                })
                .child(
                    div()
                        .debug_selector(|| "row-current".into())
                        .absolute()
                        .left(px(3.0))
                        .top(px(11.0))
                        .bottom(px(11.0))
                        .w(px(3.0))
                        .rounded_full()
                        .bg(p.brand),
                )
            })
            .child(position)
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                dispatch(
                    this,
                    song_row_click_action(event.modifiers(), event.click_count()),
                    cx,
                );
            }))
    }
}

fn playing_indicator(song_id: &str, animated: bool, cx: &App) -> gpui_kit::AnyElement {
    let bar_heights = [7.0_f32, 13.0_f32, 9.0_f32];
    h_flex()
        .debug_selector(|| "row-waveform".into())
        .w(px(16.0))
        .h(px(16.0))
        .flex_none()
        .items_end()
        .justify_center()
        .gap(px(2.0))
        .children(bar_heights.into_iter().enumerate().map(|(index, height)| {
            let bar = div()
                .w(px(3.0))
                .h(px(height))
                .rounded_full()
                .bg(palette(cx).brand);

            if animated {
                let phase = index as f32 * 0.23;
                bar.with_animation(
                    SharedString::from(format!("playing-{song_id}-{index}")),
                    Animation::new(Duration::from_millis(720))
                        .repeat()
                        .with_easing(move |delta| {
                            let shifted = (delta + phase) % 1.0;
                            1.0 - (shifted * 2.0 - 1.0).abs()
                        }),
                    |bar, delta| bar.h(px(4.0 + delta * 10.0)),
                )
                .into_any_element()
            } else {
                bar.opacity(0.7).into_any_element()
            }
        }))
        .into_any_element()
}
