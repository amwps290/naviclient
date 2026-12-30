use super::*;
use crate::app::shell::navigation::BackIntent;
use gpui_kit::component::Root;
use gpui_kit::{Focusable, TestAppContext, VisualTestContext};

#[test]
fn closing_the_drawer_only_clears_drawer_multi_and_retains_the_cursor() {
    for scope in [SongScope::Queue, SongScope::History, SongScope::Search] {
        for close in [AppState::close_queue_drawer, AppState::toggle_queue_drawer] {
            let mut state = AppState::default();
            state.song_selection.toggle(scope, 1, 3);
            state.toggle_queue_drawer();
            assert!(state.queue_drawer_open);
            assert!(state.song_selection.contains(scope, 1));
            close(&mut state);
            assert!(!state.queue_drawer_open);
            assert_eq!(state.song_selection.multi().is_some(), !scope.is_drawer());
            assert_eq!(state.song_selection.cursor(), Some((scope, 1)));
        }
    }
}

#[test]
fn revealing_the_drawer_beneath_settings_preserves_its_tab_and_selection() {
    let mut state = AppState::default();
    state.toggle_queue_drawer();
    state.select_drawer_tab(QueueDrawerTab::History);
    state.song_selection.toggle(SongScope::History, 0, 2);
    state.settings.open = true;
    state.toggle_queue_drawer();
    assert!(!state.settings.open && state.queue_drawer_open);
    assert_eq!(state.queue_drawer_tab, QueueDrawerTab::History);
    state.select_drawer_tab(QueueDrawerTab::History);
    assert!(state.song_selection.contains(SongScope::History, 0));
    state.select_drawer_tab(QueueDrawerTab::UpNext);
    assert!(state.song_selection.multi().is_none());
    state.step_back(BackIntent::Escape, 0.);
    assert!(!state.queue_drawer_open);
}

struct FocusProbe {
    input: Entity<InputState>,
    destination: FocusHandle,
    layer: OverlayFocus,
    open: bool,
    openings: usize,
}

impl Render for FocusProbe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.layer.sync(self.open, window, cx) {
            self.openings += 1;
        }
        v_flex()
            .size_full()
            .child(Input::new(&self.input))
            .child(div().track_focus(&self.destination).h(px(40.)))
            .when(self.open, |view| {
                view.child(div().track_focus(&self.layer.handle).h(px(40.)))
            })
    }
}

fn draw(visual: &mut VisualTestContext) {
    visual.run_until_parked();
    visual.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn opening_an_overlay_releases_input_and_only_restores_focus_when_appropriate(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let mut probe = None;
    let window = cx.add_window(|window, cx| {
        let entity = cx.new(|cx| FocusProbe {
            input: cx.new(|cx| InputState::new(window, cx)),
            destination: cx.focus_handle(),
            layer: OverlayFocus::new(cx),
            open: false,
            openings: 0,
        });
        probe = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    let probe = probe.unwrap();
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    draw(&mut visual);
    for opening in 1..=2 {
        visual.update(|window, cx| {
            let input = probe.read(cx).input.clone();
            input.update(cx, |input, cx| input.focus(window, cx));
        });
        draw(&mut visual);
        visual.update(|window, cx| assert!(window.has_focused_input(cx)));
        probe.update(&mut visual, |probe, cx| {
            probe.open = true;
            cx.notify();
        });
        draw(&mut visual);
        draw(&mut visual);
        visual.update(|window, cx| {
            assert!(!window.has_focused_input(cx));
            assert!(probe.read(cx).layer.handle.is_focused(window));
            assert_eq!(probe.read(cx).openings, opening);
            if opening == 2 {
                probe.read(cx).destination.clone().focus(window, cx);
            }
        });
        probe.update(&mut visual, |probe, cx| {
            probe.open = false;
            cx.notify();
        });
        draw(&mut visual);
        visual.update(|window, cx| {
            let view = probe.read(cx);
            if opening == 1 {
                assert!(view.input.read(cx).focus_handle(cx).is_focused(window));
            } else {
                assert!(view.destination.is_focused(window));
            }
        });
    }
}
