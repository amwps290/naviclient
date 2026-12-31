use super::*;
use crate::app::songs::sort::SongSortColumn;
use crate::local_playlists::LocalPlaylist;
use crate::playlist::PlaylistDetails;
use gpui_kit::{Modifiers, ScrollDelta, TestAppContext, VisualTestContext};

fn tracks(len: usize) -> Vec<Song> {
    (0..len)
        .map(|i| Song {
            id: "duplicate".into(),
            title: format!("Track {i}"),
            ..Default::default()
        })
        .collect()
}

#[test]
fn every_insertion_edge_matches_the_result_of_remove_then_insert() {
    for len in 1..=12 {
        for from in 0..len {
            for target in 0..len {
                for edge in [Edge::Before, Edge::After] {
                    let plan = DropPlan::at(SongScope::Queue, from, target, len, edge);
                    let mut expected = Vec::new();
                    for index in 0..len {
                        if index == target && edge == Edge::Before {
                            expected.push(from);
                        }
                        if index != from {
                            expected.push(index);
                        }
                        if index == target && edge == Edge::After {
                            expected.push(from);
                        }
                    }
                    let mut actual = (0..len).collect::<Vec<_>>();
                    assert_eq!(
                        plan.is_none(),
                        actual == expected,
                        "from={from} target={target} {edge:?}"
                    );
                    if let Some(plan) = plan {
                        let moving = actual.remove(from);
                        actual.insert(plan.to, moving);
                    }
                    assert_eq!(actual, expected);
                }
            }
        }
    }
    assert!(DropPlan::at(SongScope::Queue, 0, usize::MAX, 2, Edge::After).is_none());
    assert!(DropPlan::at(SongScope::Queue, 0, 0, 0, Edge::Before).is_none());
}

fn local(state: &mut AppState, id: &str) {
    state.view = View::LocalPlaylistDetail;
    state.set_active_local_playlist(Some(LocalPlaylist {
        id: id.into(),
        songs: tracks(12),
        ..Default::default()
    }));
}

fn server(state: &mut AppState, requests: &mut LibraryRequests) {
    state.view = View::PlaylistDetail;
    let playlist = Playlist {
        id: "server".into(),
        owner: Some("alice".into()),
        ..Default::default()
    };
    state.playlists.select(playlist.clone());
    let request = state.playlists.begin_detail(requests).unwrap();
    state.playlists.complete_detail(
        request,
        Ok(PlaylistDetails {
            playlist,
            songs: tracks(12),
            unavailable_count: 0,
        }),
    );
}

#[test]
fn playlist_permissions_explain_sort_filter_readonly_saving_and_incomplete_data() {
    let mut state = AppState::default();
    let mut requests = LibraryRequests::default();
    let scope = SongScope::PlaylistDetail;
    let access = |state: &AppState| Reorder::for_list(state, scope, false, true, "alice");
    server(&mut state, &mut requests);
    assert_eq!(access(&state), Reorder::Allowed);
    assert_eq!(
        Reorder::for_list(&state, scope, true, true, "alice"),
        Reorder::Offline
    );
    assert_eq!(
        Reorder::for_list(&state, scope, false, false, "alice"),
        Reorder::ReadOnly
    );
    assert_eq!(
        Reorder::for_list(&state, scope, false, true, "someone else"),
        Reorder::ReadOnly
    );
    state.toggle_song_sort(scope, SongSortColumn::Title);
    assert_eq!(access(&state), Reorder::Sorted);
    state.song_sort.clear_scope(scope);
    state.playlists.search.set_query("track".into());
    assert_eq!(access(&state), Reorder::Filtered);
    state.playlists.search.set_query(String::new());
    let request = state.playlists.begin_detail(&mut requests).unwrap();
    assert_eq!(access(&state), Reorder::Incomplete);
    state
        .playlists
        .complete_detail(request, Err("partial".into()));
    assert_eq!(access(&state), Reorder::Incomplete);
    server(&mut state, &mut requests);
    state
        .playlists
        .begin_edit(&mut requests, PlaylistEditOrigin::Menu);
    assert_eq!(access(&state), Reorder::Saving);
    for denied in [
        Reorder::Offline,
        Reorder::ReadOnly,
        Reorder::Sorted,
        Reorder::Filtered,
        Reorder::Saving,
        Reorder::Incomplete,
    ] {
        assert!(denied.reason().is_some_and(|s| !s.is_empty()));
    }
    assert!(Reorder::Allowed.reason().is_none());
    assert!(Reorder::Unsupported.reason().is_none());
}

#[test]
fn local_targets_expire_even_for_a_same_id_snapshot_with_identical_duplicates() {
    let mut state = AppState::default();
    let scope = SongScope::LocalPlaylist;
    local(&mut state, "local");
    let old = SongRowTarget::capture(&state, scope, 1).unwrap();
    local(&mut state, "local");
    assert!(old.resolve(&state).is_none());
    let same = SongRowTarget::capture(&state, scope, 1).unwrap();
    local(&mut state, "different");
    assert!(same.resolve(&state).is_none());
    assert_eq!(
        Reorder::for_list(&state, scope, true, false, ""),
        Reorder::Allowed
    );
    state.toggle_song_sort(scope, SongSortColumn::Title);
    assert_eq!(
        Reorder::for_list(&state, scope, true, false, ""),
        Reorder::Sorted
    );
}

struct Probe {
    state: AppState,
    scroll: UniformListScrollHandle,
    drops: Vec<DropPlan>,
    density: SongListDensity,
    _keys: Subscription,
}

impl Probe {
    fn access(&self, scope: SongScope) -> Reorder {
        Reorder::for_list(&self.state, scope, false, true, "alice")
    }

    fn plan(
        &self,
        drag: &SongDrag,
        target: Option<SongRowTarget>,
        window: &Window,
    ) -> Option<Placement> {
        let access = self.access(self.state.active_song_list_scope()?);
        let base = self.scroll.0.borrow().base_handle.clone();
        DropPlan::resolve(
            &self.state,
            access,
            drag,
            target,
            &base,
            window.mouse_position(),
        )
    }

    fn commit(&mut self, plan: DropPlan, cx: &mut Context<Self>) {
        self.drops.push(plan);
        if plan.scope == SongScope::Queue {
            assert!(self.state.edit_queue().move_entry(plan.from, plan.to));
        }
        cx.notify();
    }
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scope = self
            .state
            .active_song_list_scope()
            .unwrap_or(SongScope::Queue);
        let access = self.access(scope);
        let len = self.state.songs_for_scope(scope).unwrap().len();
        let height = self.density.row_height();
        v_flex()
            .pt(px(31.))
            .pl(px(24.))
            .child(
                div()
                    .h(px(34.))
                    .child(access.artwork_header(self.density, cx)),
            )
            .child(
                uniform_list(
                    self.density.list_id(scope),
                    len,
                    cx.processor(move |this, range: Range<usize>, _, cx| {
                        range
                            .map(|index| {
                                let target =
                                    SongRowTarget::capture(&this.state, scope, index).unwrap();
                                let row = h_flex()
                                    .id(("item", index))
                                    .debug_selector(move || format!("row-{index}"))
                                    .w_full()
                                    .h(px(height))
                                    .rounded(px(tokens::radius::ROW))
                                    .child(format!("Track {index}"));
                                row.when(access == Reorder::Allowed, |row| {
                                    draggable(
                                        row,
                                        SongDrag {
                                            target,
                                            label: "Long track name 歌曲名称 ".repeat(12).into(),
                                        },
                                        Self::plan,
                                        Self::commit,
                                        cx,
                                    )
                                })
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.scroll)
                .w(px(320.))
                .h(px(height * 4.)),
            )
    }
}

fn harness(cx: &mut TestAppContext) -> (Entity<Probe>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let mut probe = None;
    let (_, visual) = cx.add_window_view(|window, cx| {
        let entity = cx.new(|cx: &mut Context<Probe>| Probe {
            state: AppState {
                queue_drawer_open: true,
                queue_drawer_tab: QueueDrawerTab::UpNext,
                queue: PlaybackQueue::from_songs(tracks(12), QueueOrigin::Manual),
                queue_index: Some(0),
                ..Default::default()
            },
            scroll: UniformListScrollHandle::new(),
            drops: Vec::new(),
            density: SongListDensity::Standard,
            _keys: cx.observe_keystrokes(|this, event, _, _| {
                if event.keystroke.key == "escape" {
                    this.state.queue_drawer_open = false;
                }
            }),
        });
        probe = Some(entity.clone());
        gpui_kit::component::Root::new(entity, window, cx)
    });
    draw(visual);
    (probe.unwrap(), visual)
}

fn draw(visual: &mut VisualTestContext) {
    visual.run_until_parked();
    visual.update(|window, cx| window.draw(cx).clear(cx));
}

fn markers(visual: &mut VisualTestContext) -> Vec<(f32, Edge)> {
    visual.update(|window, cx| {
        let scale = window.scale_factor();
        let mut markers = Vec::new();
        for q in window.painted_quads() {
            if q.border_color != palette(cx).brand {
                continue;
            }
            let edge = if q.border_widths.top.0 == 2. * scale {
                Edge::Before
            } else if q.border_widths.bottom.0 == 2. * scale {
                Edge::After
            } else {
                continue;
            };
            let marker = (q.bounds.top().0 / scale, edge);
            if !markers.contains(&marker) {
                markers.push(marker);
            }
        }
        markers
    })
}

fn start(visual: &mut VisualTestContext, row: &'static str) {
    let pos = visual.debug_bounds(row).unwrap().center();
    visual.simulate_mouse_move(pos, None, Modifiers::default());
    visual.simulate_mouse_down(pos, MouseButton::Left, Modifiers::default());
    visual.simulate_mouse_move(
        pos + point(px(12.), px(0.)),
        Some(MouseButton::Left),
        Modifiers::default(),
    );
    draw(visual);
    visual.update(|_, cx| assert!(cx.has_active_drag()));
}

fn hover(visual: &mut VisualTestContext, pos: Point<Pixels>) {
    visual.simulate_mouse_move(pos, Some(MouseButton::Left), Modifiers::default());
    draw(visual);
}

fn release(visual: &mut VisualTestContext, pos: Point<Pixels>) {
    visual.simulate_mouse_up(pos, MouseButton::Left, Modifiers::default());
    draw(visual);
    assert!(markers(visual).is_empty());
    assert!(visual.debug_bounds("song-drag-preview").is_none());
}

#[gpui_kit::test]
fn painted_insert_edge_and_drop_agree_for_all_row_densities(cx: &mut TestAppContext) {
    let (probe, visual) = harness(cx);
    for density in SongListDensity::ALL {
        probe.update(visual, |this, cx| {
            this.density = density;
            cx.notify();
        });
        draw(visual);
        let moving = probe.read_with(visual, |this, _| this.state.queue.entry_id(0));
        let bounds = visual.debug_bounds("row-3").unwrap();
        let mid = bounds.center();
        start(visual, "row-0");
        hover(visual, mid - point(px(0.), px(1.)));
        assert_eq!(markers(visual), [(f32::from(bounds.top()), Edge::Before)]);
        assert_eq!(visual.debug_bounds("row-3").unwrap(), bounds);
        hover(visual, mid);
        assert_eq!(markers(visual), [(f32::from(bounds.top()), Edge::After)]);
        assert!(visual.debug_bounds("song-drag-preview").is_some());
        release(visual, mid);
        probe.read_with(visual, |this, _| {
            assert_eq!(this.state.queue.entry_id(3), moving);
            assert_eq!(this.state.queue_index, Some(3));
        });
        let first = visual.debug_bounds("row-0").unwrap();
        let top = first.center() - point(px(0.), px(2.));
        start(visual, "row-3");
        hover(visual, top);
        assert_eq!(markers(visual), [(f32::from(first.top()), Edge::Before)]);
        release(visual, top);
        assert_eq!(
            probe.read_with(visual, |this, _| this.state.queue.entry_id(0)),
            moving
        );
    }
}

#[gpui_kit::test]
fn no_op_outside_release_and_escape_remove_feedback_without_committing(cx: &mut TestAppContext) {
    let (probe, visual) = harness(cx);
    let before_next = visual.debug_bounds("row-1").unwrap().center() - point(px(0.), px(8.));
    let last = visual.debug_bounds("row-3").unwrap().center();
    start(visual, "row-0");
    hover(visual, before_next);
    assert!(markers(visual).is_empty());
    release(visual, before_next);
    start(visual, "row-0");
    hover(visual, last);
    assert_eq!(markers(visual).len(), 1);
    let outside = point(px(420.), last.y);
    hover(visual, outside);
    assert!(markers(visual).is_empty());
    release(visual, outside);
    start(visual, "row-0");
    hover(visual, last);
    visual.simulate_keystrokes("escape");
    draw(visual);
    visual.update(|_, cx| assert!(!cx.has_active_drag()));
    assert!(markers(visual).is_empty());
    release(visual, last);
    probe.read_with(visual, |this, _| {
        assert!(this.drops.is_empty());
        assert!(this.state.queue_drawer_open);
    });
    visual.simulate_keystrokes("escape");
    probe.read_with(visual, |this, _| assert!(!this.state.queue_drawer_open));
}

#[gpui_kit::test]
fn wheel_scroll_recomputes_target_for_a_stationary_pointer(cx: &mut TestAppContext) {
    let (probe, visual) = harness(cx);
    let moving = probe.read_with(visual, |this, _| this.state.queue.entry_id(0));
    let point_in_row = visual.debug_bounds("row-2").unwrap().center() - point(px(0.), px(8.));
    start(visual, "row-0");
    hover(visual, point_in_row);
    assert_eq!(markers(visual)[0].1, Edge::Before);
    visual.simulate_event(ScrollEvent {
        position: point_in_row,
        delta: ScrollDelta::Pixels(point(px(0.), px(-136.))),
        ..Default::default()
    });
    draw(visual);
    let target = visual.debug_bounds("row-4").unwrap();
    assert_eq!(markers(visual), [(f32::from(target.top()), Edge::After)]);
    release(visual, point_in_row);
    assert_eq!(
        probe.read_with(visual, |this, _| this.state.queue.entry_id(4)),
        moving
    );
}

#[gpui_kit::test]
fn losing_window_activation_cancels_the_drag(cx: &mut TestAppContext) {
    let (probe, visual) = harness(cx);
    visual.update(|window, _| window.activate_window());
    draw(visual);
    let end = visual.debug_bounds("row-3").unwrap().center();
    start(visual, "row-0");
    hover(visual, end);
    assert_eq!(markers(visual).len(), 1);
    visual.deactivate_window();
    draw(visual);
    assert!(markers(visual).is_empty());
    visual.update(|_, cx| assert!(!cx.has_active_drag()));
    release(visual, end);
    probe.read_with(visual, |this, _| assert!(this.drops.is_empty()));
}

#[gpui_kit::test]
fn switching_local_lists_and_sorting_mid_drag_reject_old_rows(cx: &mut TestAppContext) {
    let (probe, visual) = harness(cx);
    probe.update(visual, |this, cx| {
        this.state.queue_drawer_open = false;
        local(&mut this.state, "a");
        cx.notify();
    });
    draw(visual);
    let end = visual.debug_bounds("row-3").unwrap().center();
    for sort in [false, true] {
        start(visual, "row-0");
        hover(visual, end);
        assert_eq!(markers(visual).len(), 1);
        probe.update(visual, |this, cx| {
            if sort {
                this.state
                    .toggle_song_sort(SongScope::LocalPlaylist, SongSortColumn::Title);
            } else {
                local(&mut this.state, "b");
            }
            cx.notify();
        });
        draw(visual);
        assert_eq!(visual.debug_bounds("reorder-reason").is_some(), sort);
        assert!(markers(visual).is_empty());
        release(visual, end);
    }
    // A sorted list shows a reason and does not initiate another drag.
    let pos = visual.debug_bounds("row-0").unwrap().center();
    visual.simulate_mouse_move(pos, None, Modifiers::default());
    visual.simulate_mouse_down(pos, MouseButton::Left, Modifiers::default());
    hover(visual, end);
    visual.update(|_, cx| assert!(!cx.has_active_drag()));
    release(visual, end);
    probe.read_with(visual, |this, _| assert!(this.drops.is_empty()));
}

#[gpui_kit::test]
fn refreshing_or_filtering_a_server_playlist_rejects_a_pending_drop(cx: &mut TestAppContext) {
    let (probe, visual) = harness(cx);
    let mut requests = LibraryRequests::default();
    probe.update(visual, |this, cx| {
        this.state.queue_drawer_open = false;
        server(&mut this.state, &mut requests);
        cx.notify();
    });
    draw(visual);
    let end = visual.debug_bounds("row-3").unwrap().center();
    for filter in [false, true] {
        start(visual, "row-0");
        hover(visual, end);
        assert_eq!(markers(visual).len(), 1);
        probe.update(visual, |this, cx| {
            if filter {
                this.state.playlists.search.set_query("track".into());
            } else {
                server(&mut this.state, &mut requests);
            }
            cx.notify();
        });
        draw(visual);
        assert!(markers(visual).is_empty());
        release(visual, end);
    }
    probe.read_with(visual, |this, _| assert!(this.drops.is_empty()));
}

#[gpui_kit::test]
fn a_moved_drag_source_is_tracked_but_an_identical_replacement_is_not(cx: &mut TestAppContext) {
    let (probe, visual) = harness(cx);
    let moving = probe.read_with(visual, |this, _| this.state.queue.entry_id(1));
    start(visual, "row-1");
    let end = visual.debug_bounds("row-3").unwrap().center();
    hover(visual, end);
    probe.update(visual, |this, cx| {
        this.state.edit_queue().move_entry(1, 0);
        cx.notify();
    });
    draw(visual);
    release(visual, end);
    probe.read_with(visual, |this, _| {
        assert_eq!(this.state.queue.entry_id(3), moving);
        assert_eq!(this.drops.len(), 1);
        assert_eq!(this.drops[0].from, 0);
    });
    start(visual, "row-1");
    hover(visual, end);
    probe.update(visual, |this, cx| {
        let removed = this.state.queue.remove(1).unwrap();
        this.state
            .queue
            .insert(1, vec![removed.song], removed.origin);
        cx.notify();
    });
    draw(visual);
    assert!(markers(visual).is_empty());
    release(visual, end);
    probe.read_with(visual, |this, _| assert_eq!(this.drops.len(), 1));
}

#[gpui_kit::test]
fn local_and_server_lists_resolve_the_same_edge_and_reject_a_cross_scope_drag(
    cx: &mut TestAppContext,
) {
    let (probe, visual) = harness(cx);
    start(visual, "row-0");
    probe.update(visual, |this, cx| {
        this.state.queue_drawer_open = false;
        local(&mut this.state, "local");
        cx.notify();
    });
    draw(visual);
    let end = visual.debug_bounds("row-3").unwrap().center() - point(px(0.), px(10.));
    hover(visual, end);
    assert!(markers(visual).is_empty());
    release(visual, end);
    probe.read_with(visual, |this, _| assert!(this.drops.is_empty()));
    for scope in [SongScope::LocalPlaylist, SongScope::PlaylistDetail] {
        if scope == SongScope::PlaylistDetail {
            probe.update(visual, |this, cx| {
                server(&mut this.state, &mut LibraryRequests::default());
                cx.notify();
            });
            draw(visual);
        }
        start(visual, "row-0");
        hover(visual, end);
        let target = visual.debug_bounds("row-3").unwrap();
        assert_eq!(markers(visual), [(f32::from(target.top()), Edge::Before)]);
        release(visual, end);
        probe.read_with(visual, |this, _| {
            assert_eq!(
                this.drops.last(),
                Some(&DropPlan {
                    scope,
                    from: 0,
                    to: 2,
                    edge: Edge::Before
                })
            )
        });
    }
}
