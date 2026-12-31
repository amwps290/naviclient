//! Drag feedback and release use the same live row identities and insertion slot.

use super::row_actions::SongRowTarget;
use crate::app::prelude::*;
use gpui_kit::{Bounds, Div, Point, Stateful, WeakEntity};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reorder {
    Unsupported,
    Allowed,
    Sorted,
    Filtered,
    ReadOnly,
    Offline,
    Incomplete,
    Saving,
}

impl Reorder {
    fn for_list(
        state: &AppState,
        scope: SongScope,
        offline: bool,
        writable: bool,
        username: &str,
    ) -> Self {
        match scope {
            SongScope::Queue => return Self::Allowed,
            SongScope::LocalPlaylist if state.active_local_playlist.is_some() => {}
            SongScope::PlaylistDetail => {
                let Some(playlist) = state.playlists.playlist() else {
                    return Self::Unsupported;
                };
                if !writable || !crate::playlist::can_edit(playlist, username) {
                    return Self::ReadOnly;
                }
                if offline {
                    return Self::Offline;
                }
                if state.playlists.editing() {
                    return Self::Saving;
                }
                if !state.playlists.detail_ready() {
                    return Self::Incomplete;
                }
                if state.playlists.search.filtered() || !state.playlists.search.ready() {
                    return Self::Filtered;
                }
            }
            _ => return Self::Unsupported,
        }
        if state.song_sort.is_sorted(scope) {
            Self::Sorted
        } else {
            Self::Allowed
        }
    }

    /// Use the space above the artwork rather than shifting the song columns
    /// or adding another toolbar to a short viewport.
    pub(super) fn artwork_header(self, density: SongListDensity, cx: &App) -> Div {
        let p = palette(cx);
        h_flex()
            .flex_none()
            .w(px(density.cover_column()))
            .justify_center()
            .when_some(self.reason(), |slot, reason| {
                slot.child(
                    div()
                        .id("reorder-reason")
                        .debug_selector(|| "reorder-reason".into())
                        .size(px(24.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .aria_label(reason.clone())
                        .tooltip(move |window, cx| Tooltip::new(reason.clone()).build(window, cx))
                        .child(
                            Icon::new(KitIcon::Info)
                                .with_size(px(15.))
                                .text_color(p.text_secondary),
                        ),
                )
            })
    }

    pub(super) fn reason(self) -> Option<SharedString> {
        Some(
            match self {
                Self::Allowed | Self::Unsupported => return None,
                Self::Sorted => t!("Clear column sorting to reorder tracks."),
                Self::Filtered => t!("Clear playlist search to reorder tracks."),
                Self::ReadOnly => t!("Tracks in this read-only playlist cannot be reordered."),
                Self::Offline => t!("Go online to edit server playlists."),
                Self::Incomplete => t!("Load the full playlist before reordering tracks."),
                Self::Saving => t!("Saving playlist…"),
            }
            .into(),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    Before,
    After,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DropPlan {
    scope: SongScope,
    from: usize,
    to: usize,
    edge: Edge,
}

impl DropPlan {
    fn at(scope: SongScope, from: usize, target: usize, len: usize, edge: Edge) -> Option<Self> {
        if from >= len || target >= len {
            return None;
        }
        // The highlighted slot belongs to the original list. All three move
        // operations insert into the list *after* removing the source row.
        let slot = target + usize::from(edge == Edge::After);
        let to = slot - usize::from(slot > from);
        (to != from).then_some(Self {
            scope,
            from,
            to,
            edge,
        })
    }

    fn resolve(
        state: &AppState,
        access: Reorder,
        drag: &SongDrag,
        target: Option<SongRowTarget>,
        scroll: &ScrollHandle,
        mouse: Point<Pixels>,
    ) -> Option<Placement> {
        let viewport = scroll.bounds();
        if access != Reorder::Allowed || state.settings.open || !viewport.contains(&mouse) {
            return None;
        }
        let (scope, from) = drag.target.resolve(state)?;
        if state.active_song_list_scope() != Some(scope) {
            return None;
        }
        // UniformList exposes logical, unscrolled row bounds. Read the actual
        // measurement each frame, including changes of density or viewport.
        let first = scroll.bounds_for_item(0)?;
        let offset = scroll.offset().y;
        let y = mouse.y - offset - first.top();
        if y < px(0.) || first.size.height <= px(0.) {
            return None;
        }
        let index = (f32::from(y) / f32::from(first.size.height)) as usize;
        // The drop handler belongs to the row GPUI actually hit. Never apply
        // to another occurrence if its identity or position has since changed.
        if let Some(target) = target {
            if target.resolve(state)? != (scope, index) {
                return None;
            }
        }
        let mut row = scroll.bounds_for_item(index)?;
        row.origin.y += offset;
        if row.top() >= viewport.bottom() || row.bottom() <= viewport.top() {
            return None;
        }
        let edge = if mouse.y < row.center().y {
            Edge::Before
        } else {
            Edge::After
        };
        let plan = Self::at(
            scope,
            from,
            index,
            state.songs_for_scope(scope)?.len(),
            edge,
        )?;
        Some(Placement {
            plan,
            bounds: row.intersect(&viewport),
        })
    }
}

struct Placement {
    plan: DropPlan,
    bounds: Bounds<Pixels>,
}

#[derive(Clone)]
struct SongDrag {
    target: SongRowTarget,
    label: SharedString,
}

type Locate<V> = fn(&V, &SongDrag, Option<SongRowTarget>, &Window) -> Option<Placement>;

/// GPUI suspends hover while the wheel scrolls, but a row may still receive a
/// drop. Draw from the live list geometry in the drag layer instead. The
/// marker and label then disappear together when GPUI ends the gesture.
struct Preview<V: 'static> {
    model: WeakEntity<V>,
    drag: SongDrag,
    offset: Point<Pixels>,
    locate: Locate<V>,
    _activation: Subscription,
    _escape: Subscription,
}

impl<V: 'static> Render for Preview<V> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let mouse = window.mouse_position();
        let size = window.viewport_size();
        let width = (size.width - px(16.)).clamp(px(0.), px(240.));
        let x = (size.width - mouse.x - width - px(8.)).min(px(12.));
        let y = if mouse.y + px(80.) > size.height {
            px(-76.)
        } else {
            px(38.)
        };
        let marker = if window.has_active_dialog(cx) {
            None
        } else {
            self.model
                .upgrade()
                .and_then(|model| (self.locate)(model.read(cx), &self.drag, None, window))
        };
        let origin = mouse - self.offset;
        div()
            .relative()
            .when_some(marker, |root, placement| {
                let bounds = placement.bounds;
                root.child(
                    div()
                        .debug_selector(|| "song-drop-marker".into())
                        .absolute()
                        .left(bounds.left() - origin.x)
                        .top(bounds.top() - origin.y)
                        .w(bounds.size.width)
                        .h(bounds.size.height)
                        .rounded(px(tokens::radius::ROW))
                        .bg(p.brand.opacity(0.10))
                        .border_color(p.brand)
                        .when(placement.plan.edge == Edge::Before, |this| {
                            this.border_t_2()
                        })
                        .when(placement.plan.edge == Edge::After, |this| this.border_b_2()),
                )
            })
            .child(
                div()
                    .debug_selector(|| "song-drag-preview".into())
                    .relative()
                    .left(self.offset.x + x)
                    .top(self.offset.y + y)
                    .w(width)
                    .px_3()
                    .py_1p5()
                    .rounded(px(tokens::radius::CONTROL))
                    .bg(p.raised.opacity(0.96))
                    .border_1()
                    .border_color(p.brand.opacity(0.55))
                    .text_size(px(tokens::CAPTION))
                    .text_color(p.text)
                    .truncate()
                    .child(self.drag.label.clone()),
            )
    }
}

fn draggable<V: 'static>(
    row: Stateful<Div>,
    drag: SongDrag,
    locate: Locate<V>,
    commit: fn(&mut V, DropPlan, &mut Context<V>),
    cx: &Context<V>,
) -> Stateful<Div> {
    let target = drag.target;
    let model = cx.weak_entity();
    row.on_drag(drag, move |drag, offset, window, cx| {
        let owner = window.window_handle().window_id();
        cx.new(|cx| Preview {
            model: model.clone(),
            drag: drag.clone(),
            offset,
            locate,
            // The preview owns these subscriptions. Escape must not also close
            // the drawer, clear the selection or intercept unrelated drags.
            _escape: cx.intercept_keystrokes(move |event, window, cx| {
                if event.keystroke.key == "escape"
                    && window.window_handle().window_id() == owner
                    && cx.stop_active_drag(window)
                {
                    cx.stop_propagation();
                }
            }),
            _activation: cx.observe_window_activation(window, |_, window, cx| {
                if !window.is_window_active() {
                    cx.stop_active_drag(window);
                }
            }),
        })
    })
    .on_drop(cx.listener(move |this, drag: &SongDrag, window, cx| {
        if window.has_active_dialog(cx) {
            return;
        }
        if let Some(placement) = locate(this, drag, Some(target), window) {
            commit(this, placement.plan, cx);
        }
    }))
}

impl NavidromeApp {
    pub(super) fn song_reorder(&self, scope: SongScope) -> Reorder {
        Reorder::for_list(
            &self.state,
            scope,
            self.offline_mode_active(),
            self.api
                .as_ref()
                .is_some_and(|api| api.capabilities().playlist_write),
            &self.config.username,
        )
    }

    pub(super) fn draggable_song(
        &self,
        row: Stateful<Div>,
        target: SongRowTarget,
        label: SharedString,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        draggable(
            row,
            SongDrag { target, label },
            Self::song_drop_plan,
            Self::commit_song_drop,
            cx,
        )
    }

    fn song_drop_plan(
        &self,
        drag: &SongDrag,
        target: Option<SongRowTarget>,
        window: &Window,
    ) -> Option<Placement> {
        if self.fullscreen.is_active() || self.mini_window.is_mini() {
            return None;
        }
        let scope = self.state.active_song_list_scope()?;
        let handle = self.song_list_scrolls.borrow().get(&scope)?.clone();
        let scroll = handle.0.borrow().base_handle.clone();
        DropPlan::resolve(
            &self.state,
            self.song_reorder(scope),
            drag,
            target,
            &scroll,
            window.mouse_position(),
        )
    }

    fn commit_song_drop(&mut self, plan: DropPlan, cx: &mut Context<Self>) {
        let DropPlan {
            scope, from, to, ..
        } = plan;
        match scope {
            SongScope::Queue => self.move_queue_item(from, to),
            SongScope::LocalPlaylist => {
                let Some(id) = self
                    .state
                    .reorderable_local_playlist_id()
                    .map(str::to_owned)
                else {
                    return;
                };
                self.move_local_playlist_song(&id, from, to);
            }
            SongScope::PlaylistDetail => {
                let Some(playlist) = self.state.playlists.playlist() else {
                    return;
                };
                self.start_playlist_edit(
                    crate::playlist::PlaylistEdit::Move {
                        id: playlist.id.clone(),
                        expected: crate::playlist::song_ids(self.state.playlists.songs()),
                        from,
                        to,
                    },
                    PlaylistEditOrigin::Menu,
                    cx,
                );
            }
            _ => return,
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
