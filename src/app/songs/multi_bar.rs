//! The drawer has a fixed 320/380 px budget. Keep playback, removal and
//! dismissal visible; use the same secondary actions as the library toolbar.

use crate::app::prelude::*;
use crate::models::QueueEntryId;
use crate::source::SourceId;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::{Anchor, AnyElement, Focusable};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Play,
    Remove,
    Clear,
    Next,
    Append,
    LocalPlaylist,
    Playlist,
    Favorite { remove: bool },
}

impl Action {
    fn label(self) -> SharedString {
        match self {
            Self::Play => t!("Play selected (Enter)"),
            Self::Remove => t!("Remove selected from queue (Delete)"),
            Self::Clear => t!("Clear selection (Esc)"),
            Self::Next => t!("Play selected next"),
            Self::Append => t!("Add selected to queue"),
            Self::LocalPlaylist => t!("Add to local playlist…"),
            Self::Playlist => t!("Add to playlist…"),
            Self::Favorite { remove: true } => t!("Unfavorite selected"),
            Self::Favorite { remove: false } => t!("Favorite selected"),
        }
        .into()
    }

    fn button(self, scope: SongScope) -> Button {
        let id = |action| SharedString::from(format!("multi-{action}-{scope}"));
        let size = tokens::ICON_BUTTON_SM;
        match self {
            Self::Play => icon_button(id("play"), PlayerIcon::Play, self.label(), size)
                .debug_selector(|| "multi-play".into()),
            Self::Remove => icon_button("multi-remove-queue", AppIcon::Trash, self.label(), size)
                .debug_selector(|| "multi-remove".into()),
            Self::Clear => icon_button(id("clear"), AppIcon::Close, self.label(), size)
                .debug_selector(|| "multi-clear".into()),
            Self::Next => icon_button(id("next"), PlayerIcon::Next, self.label(), size),
            Self::Append => icon_button(id("queue"), AppIcon::Queue, self.label(), size),
            Self::LocalPlaylist => ghost_button(id("local-playlist"))
                .label(self.label())
                .compact_action(),
            Self::Playlist => ghost_button(id("playlist"))
                .label(self.label())
                .compact_action(),
            Self::Favorite { remove } => icon_button(
                id("favorite"),
                if remove {
                    AppIcon::HeartFilled
                } else {
                    AppIcon::Heart
                },
                self.label(),
                size,
            ),
        }
    }
}

// Popup menus live past the frame that opened them. Keep only identities, not
// cloned songs. A duplicate queue row is not interchangeable with another copy.
#[derive(PartialEq, Eq)]
enum DrawerSelection {
    Queue(Vec<QueueEntryId>),
    History(Vec<(Option<SourceId>, String)>),
}

impl DrawerSelection {
    fn capture(state: &AppState, scope: SongScope) -> Option<Self> {
        if state.settings.open || state.active_song_list_scope() != Some(scope) {
            return None;
        }
        match scope {
            SongScope::Queue => {
                let ids: Vec<_> = state
                    .song_selection
                    .selected_indices(scope, state.queue.len())
                    .filter_map(|index| state.queue.entry_id(index))
                    .collect();
                (!ids.is_empty()).then_some(Self::Queue(ids))
            }
            SongScope::History => {
                let songs: Vec<_> = state
                    .selected_song_iter(scope)
                    .map(|song| (song.source.clone(), song.id.clone()))
                    .collect();
                (!songs.is_empty()).then_some(Self::History(songs))
            }
            _ => None,
        }
    }
}

fn available_actions(
    state: &AppState,
    scope: SongScope,
    browsing: Option<&SourceId>,
    queue_owner: Option<&SourceId>,
) -> Vec<(Action, bool)> {
    let caps = browsing
        .map(|id| id.provider.capabilities())
        .unwrap_or_default();
    // A local playlist has no default owner. Do not silently attach a
    // legacy unowned row to the current library when copying or editing.
    let qualified = scope != SongScope::LocalPlaylist
        || state
            .selected_song_iter(scope)
            .all(|song| song.source.is_some());
    let owned = qualified
        && browsing.is_some_and(|id| {
            state
                .selected_song_iter(scope)
                .all(|song| song.belongs_to(id))
        });
    // A mixed selection can be saved locally, but cannot be appended to a
    // source-specific queue or sent as bare IDs to the currently browsed server.
    let can_queue = qualified
        && state.song_scope_ready(scope)
        && (!(scope.is_drawer() || scope == SongScope::LocalPlaylist)
            || queue_owner.is_some_and(|id| {
                state
                    .selected_song_iter(scope)
                    .all(|song| song.belongs_to(id))
            }));
    let mut actions = vec![
        (Action::Next, can_queue),
        (Action::Append, can_queue),
        (Action::LocalPlaylist, qualified),
    ];
    if caps.playlist_write {
        actions.push((Action::Playlist, owned && !state.playlists.editing()));
    }
    if caps.favorite_write {
        let remove = owned && state.selection_summary(scope).all_favorited;
        actions.push((Action::Favorite { remove }, owned));
    }
    actions
}

impl NavidromeApp {
    fn secondary_actions(&self, scope: SongScope) -> Vec<(Action, bool)> {
        let queue_owner = self
            .state
            .selected_song_iter(scope)
            .next()
            .filter(|song| {
                self.track_issue(song, self.song_offline_status(song))
                    .is_none()
            })
            .and_then(|song| {
                song.source
                    .as_ref()
                    .or_else(|| self.api.as_ref().map(MusicSource::id))
            });
        let mut actions = available_actions(
            &self.state,
            scope,
            self.api.as_ref().map(MusicSource::id),
            queue_owner,
        );
        if self.offline_mode_active() {
            actions.retain(|(action, _)| *action != Action::Playlist);
        }
        actions
    }

    fn run_selection_action(
        &mut self,
        scope: SongScope,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.first_selected_index(scope).is_none()
            || self.state.active_song_list_scope() != Some(scope)
            || self.state.settings.open
        {
            return;
        }
        if scope == SongScope::LocalPlaylist
            && matches!(
                action,
                Action::Next | Action::Append | Action::LocalPlaylist
            )
            && !self.secondary_actions(scope).contains(&(action, true))
        {
            return;
        }
        match action {
            Action::Play => self.play_selected_songs(scope),
            Action::Remove => {
                self.remove_selected_from_queue();
            }
            Action::Clear => self.clear_song_multi(),
            Action::Next => self.selected_play_next(scope),
            Action::Append => self.selected_to_queue(scope),
            Action::LocalPlaylist => {
                self.choose_local_playlist(self.selected_songs(scope), window, cx)
            }
            Action::Playlist | Action::Favorite { .. } => {
                // Capabilities, ownership or the favorite direction may have changed.
                if !self.secondary_actions(scope).contains(&(action, true)) {
                    return;
                }
                if action == Action::Playlist {
                    self.choose_playlist(self.state.selected_song_ids(scope), window, cx);
                } else {
                    self.favorite_selected(scope);
                }
            }
        }
        cx.notify();
    }

    fn selection_menu(
        &mut self,
        scope: SongScope,
        menu: PopupMenu,
        cx: &Context<Self>,
    ) -> PopupMenu {
        let Some(selection) = DrawerSelection::capture(&self.state, scope) else {
            return menu;
        };
        self.playlist_ui.menu_focus = Some(menu.focus_handle(cx));
        let owner = self.api.as_ref().map(|api| api.id().clone());
        add_menu_items(
            menu,
            self.secondary_actions(scope),
            cx,
            move |this, action, window, cx| {
                if this.api.as_ref().map(MusicSource::id) == owner.as_ref()
                    && DrawerSelection::capture(&this.state, scope).as_ref() == Some(&selection)
                {
                    this.run_selection_action(scope, action, window, cx);
                }
            },
        )
    }

    pub(super) fn render_multi_action_bar(
        &self,
        scope: SongScope,
        count: usize,
        cx: &Context<Self>,
    ) -> AnyElement {
        let button = |action: Action| {
            action
                .button(scope)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.run_selection_action(scope, action, window, cx);
                }))
        };
        let secondary = if scope.is_drawer() {
            let app = cx.entity().downgrade();
            more_button(scope)
                .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                    app.update(cx, |this, cx| this.selection_menu(scope, menu, cx))
                        .expect("app owns selection menu")
                })
                .into_any_element()
        } else {
            h_flex()
                .gap_2()
                .children(
                    self.secondary_actions(scope)
                        .into_iter()
                        .map(|(action, enabled)| button(action).disabled(!enabled)),
                )
                .into_any_element()
        };
        selection_bar(
            scope,
            t!("%{count} selected", count = count).into(),
            button(Action::Play).disabled(!self.state.song_scope_ready(scope)),
            secondary,
            (scope == SongScope::Queue).then(|| button(Action::Remove)),
            button(Action::Clear),
            cx,
        )
    }
}

fn add_menu_items<V: 'static>(
    mut menu: PopupMenu,
    actions: Vec<(Action, bool)>,
    cx: &Context<V>,
    dispatch: impl Fn(&mut V, Action, &mut Window, &mut Context<V>) + 'static,
) -> PopupMenu {
    let dispatch = std::rc::Rc::new(dispatch);
    for (action, enabled) in actions {
        let dispatch = dispatch.clone();
        if action == Action::LocalPlaylist {
            menu = menu.separator();
        }
        menu = menu.item(
            PopupMenuItem::new(action.label())
                .disabled(!enabled)
                .on_click(
                    cx.listener(move |this, _, window, cx| dispatch(this, action, window, cx)),
                ),
        );
    }
    menu
}

fn more_button(scope: SongScope) -> Button {
    icon_button(
        SharedString::from(format!("multi-more-{scope}")),
        AppIcon::More,
        t!("More actions"),
        tokens::ICON_BUTTON_SM,
    )
    .debug_selector(|| "multi-more".into())
}

fn selection_bar(
    scope: SongScope,
    label: SharedString,
    play: Button,
    secondary: AnyElement,
    remove: Option<Button>,
    clear: Button,
    cx: &App,
) -> AnyElement {
    let compact = scope.is_drawer();
    raised_surface(
        h_flex()
            .relative()
            .h(px(44.0))
            .flex_none()
            .min_w_0()
            .debug_selector(|| "multi-bar".into())
            .when(compact, |row| row.m(px(8.0)).px(px(8.0)).gap(px(4.0)))
            .when(!compact, |row| row.m_2().px_3().gap_2()),
        tokens::radius::LARGE,
        cx,
    )
    .child(
        div()
            .id("multi-count")
            .debug_selector(|| "multi-count".into())
            .aria_label(label.clone())
            .flex_1()
            .min_w_0()
            .truncate()
            .text_size(px(tokens::BODY))
            .when(compact, |this| this.text_size(rems(0.8125)))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(palette(cx).brand)
            .tooltip({
                let label = label.clone();
                move |window, cx| Tooltip::new(label.clone()).build(window, cx)
            })
            .child(label),
    )
    .child(play.flex_none())
    .children(remove.map(|button| button.flex_none()))
    .child(secondary)
    .child(clear.flex_none())
    .with_animation(
        SharedString::from(format!("multi-action-bar-{scope}")),
        Animation::new(motion::FAST).with_easing(ease_out_quint()),
        |this, delta| this.top(px(motion::lerp(-8.0, 0.0, delta))).opacity(delta),
    )
    .into_any_element()
}

#[cfg(test)]
mod tests;
