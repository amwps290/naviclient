use super::*;
use crate::source::ProviderKind;
use gpui_kit::component::Root;
use gpui_kit::{Modifiers, TestAppContext, VisualTestContext};

fn rows() -> AppState {
    let song = Song {
        id: "duplicate".into(),
        source: Some(SourceId::new(ProviderKind::OpenSubsonic, "a")),
        ..Default::default()
    };
    let mut state = AppState {
        queue_drawer_open: true,
        queue_drawer_tab: QueueDrawerTab::UpNext,
        queue: PlaybackQueue::from_songs(vec![song.clone(), song], QueueOrigin::Playlist),
        ..Default::default()
    };
    state.song_selection.toggle(SongScope::Queue, 0, 2);
    state
}

#[test]
fn open_drawer_menu_tracks_occurrences_but_rejects_new_selections_or_closed_tabs() {
    let mut state = rows();
    let capture = |state: &AppState| DrawerSelection::capture(state, SongScope::Queue);
    let before = capture(&state).unwrap();
    state.edit_queue().move_entry(0, 1);
    assert!(capture(&state).as_ref() == Some(&before));
    state.song_selection.toggle(SongScope::Queue, 1, 2);
    state.song_selection.toggle(SongScope::Queue, 0, 2);
    assert!(capture(&state).as_ref() != Some(&before));
    state.queue_drawer_tab = QueueDrawerTab::History;
    assert!(capture(&state).is_none());
    state.queue_drawer_tab = QueueDrawerTab::UpNext;
    state.queue_drawer_open = false;
    assert!(capture(&state).is_none());
}

#[test]
fn history_menu_rejects_a_same_id_from_a_different_source() {
    let mut state = rows();
    state.queue_drawer_tab = QueueDrawerTab::History;
    let scope = SongScope::History;
    let restore = |state: &mut AppState, profile: &str| {
        let mut history = crate::models::ListeningHistory::default();
        history.record_started(
            Song {
                source: Some(SourceId::new(ProviderKind::OpenSubsonic, profile)),
                id: "song".into(),
                ..Default::default()
            },
            1,
        );
        state.listening.restore(Some(profile), history);
        state.song_selection.select_all(scope, 1);
    };
    restore(&mut state, "a");
    let captured = DrawerSelection::capture(&state, scope).unwrap();
    restore(&mut state, "b");
    assert!(DrawerSelection::capture(&state, scope).as_ref() != Some(&captured));
    state.song_selection.clear_multi();
    assert!(DrawerSelection::capture(&state, scope).is_none());
}

#[test]
fn selection_actions_respect_source_capabilities_and_mixed_playlist_boundaries() {
    let mut state = rows();
    let source = SourceId::new(ProviderKind::OpenSubsonic, "a");
    let other = SourceId::new(ProviderKind::LocalFolder, "a");
    let inspect = |state: &AppState, browsing: &SourceId| {
        available_actions(state, SongScope::Queue, Some(browsing), Some(&source))
    };
    let actions = inspect(&state, &source);
    assert!(actions.contains(&(Action::Playlist, true)));
    assert!(actions.contains(&(Action::Favorite { remove: false }, true)));
    assert!(actions.contains(&(Action::Next, true)));
    let actions = inspect(&state, &other);
    assert!(!actions
        .iter()
        .any(|(action, _)| *action == Action::Playlist));
    assert!(actions.contains(&(Action::Favorite { remove: false }, false)));
    state.edit_queue().append(
        vec![Song {
            source: Some(other),
            ..Default::default()
        }],
        QueueOrigin::Manual,
    );
    state.song_selection.select_all(SongScope::Queue, 3);
    let actions = inspect(&state, &source);
    assert_eq!(
        actions
            .into_iter()
            .filter(|(_, enabled)| *enabled)
            .collect::<Vec<_>>(),
        [(Action::LocalPlaylist, true)]
    );
}

struct Probe {
    width: f32,
    scope: SongScope,
    locale: &'static str,
    clicks: Vec<Action>,
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scope = self.scope;
        let button = |action: Action| {
            action
                .button(scope)
                .on_click(cx.listener(move |this, _, _, _| this.clicks.push(action)))
        };
        let host = cx.entity().downgrade();
        let more =
            more_button(scope).dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                host.update(cx, |_, cx| {
                    add_menu_items(
                        menu,
                        vec![
                            (Action::Next, false),
                            (Action::Append, false),
                            (Action::LocalPlaylist, true),
                        ],
                        cx,
                        |this, action, _, _| this.clicks.push(action),
                    )
                })
                .unwrap()
            });
        let count = t!("%{count} selected", locale = self.locale, count = 50000);
        raised_surface(
            v_flex().w(px(self.width)).h(px(350.)).overflow_hidden(),
            tokens::radius::LARGE,
            cx,
        )
        .child(selection_bar(
            scope,
            count.into(),
            button(Action::Play),
            more.into_any_element(),
            (scope == SongScope::Queue).then(|| button(Action::Remove)),
            button(Action::Clear),
            cx,
        ))
    }
}

fn harness(cx: &mut TestAppContext) -> (Entity<Probe>, VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let mut probe = None;
    let window = cx.add_window(|window, cx| {
        let entity = cx.new(|_| Probe {
            width: 320.,
            scope: SongScope::Queue,
            locale: "en",
            clicks: Vec::new(),
        });
        probe = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    (
        probe.unwrap(),
        VisualTestContext::from_window(window.into(), cx),
    )
}

fn draw(visual: &mut VisualTestContext) {
    visual.run_until_parked();
    visual.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn drawer_selection_stays_on_one_row_for_all_languages_and_large_fonts(cx: &mut TestAppContext) {
    let (probe, mut visual) = harness(cx);
    for width in [320., 380.] {
        for (locale, font) in [
            ("en", 16.),
            ("zh-CN", 16.),
            ("zh-TW", 16.),
            ("en", 24.),
            ("zh-CN", 24.),
            ("zh-TW", 24.),
        ] {
            for scope in [SongScope::Queue, SongScope::History] {
                visual.update(|_, cx| {
                    Theme::global_mut(cx).font_size = px(font);
                    probe.update(cx, |probe, cx| {
                        probe.width = width;
                        probe.locale = locale;
                        probe.scope = scope;
                        cx.notify();
                    });
                });
                draw(&mut visual);
                let bar = visual.debug_bounds("multi-bar").unwrap();
                let count = visual.debug_bounds("multi-count").unwrap();
                assert_eq!(bar.size.height, px(44.));
                assert!(bar.right() <= px(width) && count.size.width >= px(140.));
                assert!(count.size.height <= px(32.));
                assert_eq!(
                    visual.debug_bounds("multi-remove").is_some(),
                    scope == SongScope::Queue
                );
                let mut last = count.right();
                for id in ["multi-play", "multi-remove", "multi-more", "multi-clear"] {
                    if scope == SongScope::History && id == "multi-remove" {
                        continue;
                    }
                    let bounds = visual.debug_bounds(id).unwrap();
                    assert_eq!(bounds.size, gpui_kit::size(px(30.), px(30.)));
                    assert!(
                        bounds.left() >= last && bounds.right() <= bar.right(),
                        "{id}: {bounds:?} at {width}, {font}, {locale}"
                    );
                    assert!(bounds.top() >= bar.top() && bounds.bottom() <= bar.bottom());
                    last = bounds.right();
                }
            }
        }
    }
}

#[gpui_kit::test]
fn drawer_actions_are_clickable_and_more_supports_keyboard_navigation(cx: &mut TestAppContext) {
    let (probe, mut visual) = harness(cx);
    draw(&mut visual);
    for id in ["multi-play", "multi-remove", "multi-clear", "multi-more"] {
        let button = visual.debug_bounds(id).unwrap();
        visual.simulate_click(button.center(), Modifiers::default());
        draw(&mut visual);
    }
    visual.simulate_keystrokes("down enter");
    draw(&mut visual);
    probe.read_with(&visual, |probe, _| {
        assert_eq!(
            probe.clicks,
            [
                Action::Play,
                Action::Remove,
                Action::Clear,
                Action::LocalPlaylist
            ]
        );
    });
}

#[test]
fn local_playlist_selection_never_infers_an_unknown_owner_or_queues_multiple_sources() {
    let a = SourceId::new(ProviderKind::OpenSubsonic, "a");
    let b = SourceId::new(ProviderKind::WebDav, "a");
    let mut state = AppState::default();
    let scope = SongScope::LocalPlaylist;
    for other in [None, Some(b), Some(a.clone())] {
        state.set_active_local_playlist(Some(crate::local_playlists::LocalPlaylist {
            songs: vec![
                Song {
                    source: Some(a.clone()),
                    id: "same".into(),
                    ..Default::default()
                },
                Song {
                    source: other.clone(),
                    id: "same".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }));
        state.song_selection.select_all(scope, 2);
        let actions = available_actions(&state, scope, Some(&a), Some(&a));
        let uniform = other.as_ref() == Some(&a);
        assert!(actions.contains(&(Action::Next, uniform)));
        assert!(actions.contains(&(Action::Append, uniform)));
        assert!(actions.contains(&(Action::LocalPlaylist, other.is_some())));
        assert!(actions.contains(&(Action::Playlist, uniform)));
        assert!(actions.contains(&(Action::Favorite { remove: false }, uniform)));
    }
}
