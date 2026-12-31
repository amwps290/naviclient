use super::*;
use crate::app::shell::view_helpers::SongRowClickAction;
use gpui_kit::{Modifiers, MouseDownEvent, MouseUpEvent, Point, TestAppContext, VisualTestContext};

struct TestPreview;
impl Render for TestPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

const INDEX: usize = 1;
struct RowProbe {
    state: AppState,
    scope: SongScope,
    actions: Vec<SongRowClickAction>,
    density: SongListDensity,
    source: Option<SourceBadge>,
    width: f32,
}

impl Render for RowProbe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scope = self.scope;
        let row = RowState::new(
            &self.state,
            scope,
            INDEX,
            self.state.queue.song(INDEX).unwrap(),
            &PlaybackState {
                active: true,
                ..Default::default()
            },
            window.last_input_was_keyboard(),
            self.density,
        )
        .with_badge(self.source.as_ref());
        div().pt(px(40.)).w(px(self.width)).child(
            row.surface(
                "probe",
                "song-row-probe".into(),
                "Track A".into(),
                "2".into(),
                cx,
                move |this, action, cx| {
                    this.actions.push(action);
                    let selection = &mut this.state.song_selection;
                    match action {
                        SongRowClickAction::ToggleMulti => selection.toggle(scope, INDEX, 3),
                        SongRowClickAction::RangeMulti => selection.range(scope, INDEX, 3),
                        _ => selection.select(scope, INDEX, 3),
                    }
                    cx.notify();
                },
            )
            .debug_selector(|| "probe-row".into())
            .on_drag((), |_, _, _, cx| cx.new(|_| TestPreview))
            .gap(px(8.0))
            .child(
                div()
                    .size(px(self.density.cover_column()))
                    .debug_selector(|| "row-cover".into())
                    .flex_none(),
            )
            .child(
                track_text(
                    "一首名字很长的歌曲 · live recording".repeat(4),
                    row.current,
                    true,
                    Some(
                        div()
                            .debug_selector(|| "row-artist".into())
                            .truncate()
                            .child("Artist".repeat(12))
                            .into_any_element(),
                    ),
                    TrackBadges {
                        origin: Some("Artist radio".into()),
                        offline: OfflineTrackStatus::Downloading,
                        source: self.source.clone(),
                    },
                    cx,
                )
                .debug_selector(|| "row-body".into()),
            )
            .child(div().w(px(scope.action_column_width(true))).flex_none()),
        )
    }
}

fn harness(cx: &mut TestAppContext) -> (Entity<RowProbe>, VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let mut probe = None;
    let window = cx.add_window(|window, cx| {
        let song = Song {
            id: "same".into(),
            title: "Track A".into(),
            ..Default::default()
        };
        let entity = cx.new(|_| RowProbe {
            state: AppState {
                queue: PlaybackQueue::from_songs(vec![song; 3], QueueOrigin::Manual),
                ..Default::default()
            },
            scope: SongScope::Queue,
            actions: Vec::new(),
            density: SongListDensity::Standard,
            source: None,
            width: 320.,
        });
        probe = Some(entity.clone());
        gpui_kit::component::Root::new(entity, window, cx)
    });
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    draw(&mut visual);
    (probe.unwrap(), visual)
}

fn draw(visual: &mut VisualTestContext) {
    visual.run_until_parked();
    visual.update(|window, cx| window.draw(cx).clear(cx));
}

fn hover(visual: &mut VisualTestContext) -> Point<Pixels> {
    let body = visual.debug_bounds("row-body").unwrap();
    visual.simulate_mouse_move(body.center(), None, Modifiers::default());
    draw(visual);
    assert_eq!(visual.debug_bounds("row-body"), Some(body));
    assert!(visual.debug_bounds("row-number").is_none());
    let play = visual.debug_bounds("row-play").unwrap().center();
    visual.simulate_mouse_move(play, None, Modifiers::default());
    draw(visual);
    play
}

fn second_click(visual: &mut VisualTestContext, position: Point<Pixels>) {
    let button = MouseButton::Left;
    let modifiers = Modifiers::default();
    visual.simulate_event(MouseDownEvent {
        button,
        position,
        modifiers,
        click_count: 2,
        first_mouse: false,
    });
    visual.simulate_event(MouseUpEvent {
        button,
        position,
        modifiers,
        click_count: 2,
    });
}

#[gpui_kit::test]
fn hovering_swaps_the_number_without_moving_text_or_replaying_on_double_click(
    cx: &mut TestAppContext,
) {
    let (row, mut visual) = harness(cx);
    let number = visual.debug_bounds("row-number").unwrap();
    assert!(visual.debug_bounds("row-play").is_none());
    let play = hover(&mut visual);
    assert_eq!(play, number.center());
    visual.simulate_click(play, Modifiers::default());
    second_click(&mut visual, play);
    visual.simulate_mouse_move(point(px(0.), px(0.)), None, Modifiers::default());
    draw(&mut visual);
    assert_eq!(visual.debug_bounds("row-number"), Some(number));
    assert!(visual.debug_bounds("row-play").is_none());
    row.read_with(&visual, |probe, _| {
        assert_eq!(probe.actions, [SongRowClickAction::Play])
    });
}

#[gpui_kit::test]
fn row_body_selects_then_plays_and_can_still_start_drags(cx: &mut TestAppContext) {
    let (row, mut visual) = harness(cx);
    let play = hover(&mut visual);
    let body = visual.debug_bounds("row-body").unwrap().center();
    visual.simulate_click(body, Modifiers::default());
    second_click(&mut visual, body);
    row.read_with(&visual, |probe, _| {
        assert_eq!(
            probe.actions,
            [SongRowClickAction::Select, SongRowClickAction::Play]
        )
    });
    for (start, dragging) in [(play, false), (body, true)] {
        let end = start + point(px(70.), px(0.));
        visual.simulate_mouse_move(start, None, Modifiers::default());
        visual.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        visual.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
        visual.update(|_, cx| assert_eq!(cx.has_active_drag(), dragging));
        visual.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    }
    row.read_with(&visual, |probe, _| assert_eq!(probe.actions.len(), 2));
}

#[gpui_kit::test]
fn modifiers_on_hover_play_select_instead_and_checks_survive_hover(cx: &mut TestAppContext) {
    let (row, mut visual) = harness(cx);
    for (modifiers, expected) in [
        (
            Modifiers {
                control: true,
                ..Default::default()
            },
            SongRowClickAction::ToggleMulti,
        ),
        (
            Modifiers {
                shift: true,
                ..Default::default()
            },
            SongRowClickAction::RangeMulti,
        ),
    ] {
        let play = hover(&mut visual);
        visual.simulate_click(play, modifiers);
        draw(&mut visual);
        assert!(visual.debug_bounds("row-check").is_some());
        assert!(visual.debug_bounds("row-play").is_none());
        row.update(&mut visual, |probe, cx| {
            assert_eq!(probe.actions, [expected]);
            probe.actions.clear();
            probe.state.song_selection.clear_multi();
            cx.notify();
        });
        draw(&mut visual);
    }
}

#[gpui_kit::test]
fn incomplete_playlist_keeps_the_number_instead_of_an_unusable_button(cx: &mut TestAppContext) {
    let (row, mut visual) = harness(cx);
    row.update(&mut visual, |probe, cx| {
        probe.scope = SongScope::PlaylistDetail;
        cx.notify();
    });
    let body = visual.debug_bounds("row-body").unwrap().center();
    visual.simulate_mouse_move(body, None, Modifiers::default());
    draw(&mut visual);
    assert!(visual.debug_bounds("row-number").is_some());
    assert!(visual.debug_bounds("row-play").is_none());
}

fn aria(visual: &mut VisualTestContext) -> serde_json::Value {
    draw(visual);
    let json = visual.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
    tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .map(|node| &node["aria"])
        .find(|node| {
            node["role"] == "ListItem"
                && node["label"]
                    .as_str()
                    .is_some_and(|text| text.starts_with("Track A"))
        })
        .unwrap()
        .clone()
}

#[gpui_kit::test]
fn playing_and_keyboard_focus_are_not_reported_as_multiselection(cx: &mut TestAppContext) {
    let (row, mut visual) = harness(cx);
    visual.simulate_accessibility_activation();
    row.update(&mut visual, |probe, cx| {
        probe.state.now_playing = probe.state.queue.song(INDEX).cloned();
        probe.state.queue_index = Some(INDEX);
        cx.notify();
    });
    let current = aria(&mut visual);
    assert_eq!(current["selected"], false);
    assert!(current["description"].is_string());
    assert!(visual.debug_bounds("row-current").is_some());
    assert!(visual.debug_bounds("row-waveform").is_some());
    row.update(&mut visual, |probe, cx| {
        probe
            .state
            .song_selection
            .select(SongScope::Queue, INDEX, 3);
        cx.notify();
    });
    assert_eq!(aria(&mut visual)["selected"], true);
    assert!(visual.debug_bounds("row-keyboard-ring").is_none());
    visual.simulate_keystrokes("shift-down");
    row.update(&mut visual, |probe, cx| {
        let selection = &mut probe.state.song_selection;
        selection.select_all(SongScope::Queue, 3);
        selection.toggle(SongScope::Queue, INDEX, 3);
        probe.state.queue_index = Some(0);
        cx.notify();
    });
    assert_eq!(aria(&mut visual)["selected"], false);
    assert!(visual.debug_bounds("row-keyboard-ring").is_some());
    assert!(visual.debug_bounds("row-current").is_none());
}

#[gpui_kit::test]
fn long_titles_keep_their_own_line_in_a_compact_drawer_with_two_badges(cx: &mut TestAppContext) {
    let (_, mut visual) = harness(cx);
    let body = visual.debug_bounds("row-body").unwrap();
    let title = visual.debug_bounds("row-title").unwrap();
    let artist = visual.debug_bounds("row-artist").unwrap();
    let origin = visual.debug_bounds("row-origin").unwrap();
    assert!(title.size.width >= px(100.), "{title:?}");
    assert!(artist.size.width >= px(45.), "{artist:?}");
    assert!(artist.top() >= title.bottom() && origin.top() >= title.bottom());
    assert!(artist.right() <= origin.left() && origin.right() <= body.right());
    assert!(body.size.height <= px(SongListDensity::Standard.row_height()));
}

#[gpui_kit::test]
fn density_keeps_drawer_metadata_and_play_target_inside_each_row(cx: &mut TestAppContext) {
    let (probe, mut visual) = harness(cx);
    for density in SongListDensity::ALL {
        visual.simulate_mouse_move(point(px(0.), px(0.)), None, Modifiers::default());
        probe.update(&mut visual, |this, cx| {
            this.density = density;
            cx.notify();
        });
        draw(&mut visual);
        let row = visual.debug_bounds("probe-row").unwrap();
        let cover = visual.debug_bounds("row-cover").unwrap();
        let body = visual.debug_bounds("row-body").unwrap();
        let title = visual.debug_bounds("row-title").unwrap();
        let artist = visual.debug_bounds("row-artist").unwrap();
        let origin = visual.debug_bounds("row-origin").unwrap();
        assert_eq!(row.size.height, px(density.row_height()));
        assert_eq!(cover.size.width, px(density.cover_column()));
        assert_eq!(cover.center().y, row.center().y);
        assert!(cover.right() <= body.left());
        assert!(title.bottom() <= artist.top() && artist.right() <= origin.left());
        assert!(
            title.top() >= row.top()
                && artist.bottom() <= row.bottom()
                && origin.bottom() <= row.bottom()
        );
        let play = hover(&mut visual);
        assert_eq!(play.y, row.center().y);
        visual.simulate_click(play, Modifiers::default());
        draw(&mut visual);
    }
    visual.update(|_, cx| assert_eq!(probe.read(cx).actions, [SongRowClickAction::Play; 3]));
}

#[gpui_kit::test]
fn mixed_drawer_metadata_fits_with_offline_and_origin_badges_in_all_densities(
    cx: &mut TestAppContext,
) {
    use crate::source::{ProviderKind, SourceId};
    let (row, mut visual) = harness(cx);
    assert!(visual.debug_bounds("row-source").is_none());
    let config = Config {
        servers: vec![ServerProfile {
            id: "srv".into(),
            name: "家庭音乐库 · 長來源名稱 · very long library name".repeat(10),
            ..Default::default()
        }],
        ..Default::default()
    };
    let owner = SourceId::new(ProviderKind::OpenSubsonic, "srv");
    for width in [320., 380.] {
        for density in SongListDensity::ALL {
            row.update(&mut visual, |this, cx| {
                this.source = SourceBadge::for_row(&config, Some(&owner), true, None);
                this.density = density;
                this.width = width;
                cx.notify();
            });
            draw(&mut visual);
            let body = visual.debug_bounds("row-body").unwrap();
            let title = visual.debug_bounds("row-title").unwrap();
            let source = visual.debug_bounds("row-source").unwrap();
            let artist = visual.debug_bounds("row-artist").unwrap();
            let origin = visual.debug_bounds("row-origin").unwrap();
            assert!(
                title.size.width > px(90.) && title.bottom() <= source.top(),
                "{title:?} {source:?}"
            );
            assert!(
                artist.size.width >= px(30.) && artist.right() <= source.left(),
                "{artist:?} {source:?}"
            );
            assert!(
                source.right() <= origin.left() && origin.right() <= body.right(),
                "{source:?} {origin:?} {body:?}"
            );
            assert!(source.size.width >= px(38.) && source.bottom() <= body.bottom());
            assert!(body.size.height <= px(density.row_height()));
        }
    }
    let play = hover(&mut visual);
    visual.simulate_click(play, Modifiers::default());
    draw(&mut visual);
    assert_eq!(
        row.read_with(&visual, |this, _| this.actions.clone()),
        [SongRowClickAction::Play]
    );
}

#[gpui_kit::test]
fn unavailable_row_explains_the_source_and_remains_selectable(cx: &mut TestAppContext) {
    use crate::app::playback::availability::SourceIssue;
    use crate::source::{ProviderKind, SourceId};
    let (row, mut visual) = harness(cx);
    visual.simulate_accessibility_activation();
    let owner = SourceId::new(ProviderKind::WebDav, "removed");
    row.update(&mut visual, |this, cx| {
        this.source = SourceBadge::for_row(
            &Config::default(),
            Some(&owner),
            true,
            Some(SourceIssue::Removed),
        );
        this.density = SongListDensity::Compact;
        cx.notify();
    });
    let accessible = aria(&mut visual);
    let label = accessible["label"].as_str().unwrap();
    assert!(label.contains("WebDAV") && label.contains(SourceIssue::Removed.message().as_ref()));
    let reason = visual.debug_bounds("row-unavailable").unwrap();
    let source = visual.debug_bounds("row-source").unwrap();
    assert!(reason.size.width > px(30.) && reason.right() <= source.left());
    let body = visual.debug_bounds("row-body").unwrap();
    visual.simulate_mouse_move(body.center(), None, Modifiers::default());
    draw(&mut visual);
    assert!(visual.debug_bounds("row-play").is_none());
    visual.simulate_click(body.center(), Modifiers::default());
    assert_eq!(aria(&mut visual)["selected"], true);
    assert_eq!(
        row.read_with(&visual, |this, _| this.actions.clone()),
        [SongRowClickAction::Select]
    );
}
