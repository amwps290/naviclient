use super::*;
use gpui_kit::{Modifiers, TestAppContext};

fn change(percent: f32) -> SliderEvent {
    SliderEvent::Change(SliderValue::Single(percent))
}

fn release(percent: f32) -> SliderEvent {
    SliderEvent::Release(SliderValue::Single(percent))
}

#[test]
fn dragging_changes_only_the_preview_until_one_release() {
    let id = Some(PlaybackId::new());
    let duration = Duration::from_secs(100);
    let mut preview = SeekPreview::default();
    for percent in [12, 98, 77, 10, 25] {
        assert!(preview
            .handle(&change(percent as f32), id, duration)
            .is_none());
        assert_eq!(
            preview.position(id, duration),
            Some(Duration::from_secs(percent))
        );
    }
    assert_eq!(
        preview.handle(&release(25.), id, duration),
        Some(Duration::from_secs(25))
    );
    assert!(preview.position(id, duration).is_none());
    assert!(preview.handle(&release(25.), id, duration).is_none());
}

#[test]
fn a_switch_mid_drag_rejects_late_moves_and_release_even_for_a_repeat_of_the_same_song() {
    let mut preview = SeekPreview::default();
    let first = Some(PlaybackId::new());
    let next = Some(PlaybackId::new());
    let duration = Duration::from_secs(90);
    preview.handle(&change(80.), first, duration);
    assert!(preview.position(next, duration).is_none());
    preview.handle(&change(70.), next, duration);
    assert!(preview.handle(&release(70.), next, duration).is_none());
    preview.handle(&change(50.), next, duration);
    assert_eq!(
        preview.handle(&release(50.), next, duration),
        Some(Duration::from_secs(45))
    );
}

#[test]
fn no_seek_without_a_finite_value_and_a_known_current_duration() {
    let mut preview = SeekPreview::default();
    let id = Some(PlaybackId::new());
    let duration = Duration::from_secs(60);
    for (owner, length, value) in [
        (None, duration, 20.),
        (id, Duration::ZERO, 30.),
        (id, duration, f32::NAN),
    ] {
        preview.handle(&change(value), owner, length);
        assert!(preview.handle(&release(20.), id, duration).is_none());
    }
    preview.handle(&change(100.), id, duration);
    assert_eq!(
        preview.handle(&release(101.), id, Duration::from_secs(40)),
        Some(Duration::from_secs(40))
    );
    preview.handle(&change(25.), id, duration);
    assert!(preview.handle(&release(25.), id, Duration::ZERO).is_none());
}

#[test]
fn long_tracks_update_by_elapsed_time_and_never_skip_the_endpoints() {
    let duration = Duration::from_secs(7200);
    assert!(slider_update(0., Duration::from_millis(100), duration).is_none());
    let next = slider_update(0., Duration::from_millis(300), duration).unwrap();
    assert!(next > 0. && next < 0.01);
    assert!((target(duration, step_percent(duration)).as_secs_f64() - 1.0).abs() < 0.001);
    assert_eq!(step_percent(Duration::from_secs(210)), 0.1);
    assert_eq!(slider_update(99.999, duration, duration), Some(100.));
    assert_eq!(slider_update(0.001, Duration::ZERO, duration), Some(0.));
    assert_eq!(slider_update(43., Duration::ZERO, Duration::ZERO), Some(0.));
    assert_eq!(slider_update(0., Duration::ZERO, Duration::ZERO), None);
}

struct Probe {
    slider: Entity<SliderState>,
    preview: SeekPreview,
    commits: Vec<Duration>,
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(200.))
            .h(px(24.))
            .child(Slider::new(&self.slider))
    }
}

#[gpui_kit::test]
fn gpui_slider_click_drag_outside_and_keyboard_step_each_commit_once(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let id = Some(PlaybackId::new());
    let duration = Duration::from_secs(100);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let slider = cx.new(|_| SliderState::new().step(0.1));
        cx.subscribe(
            &slider,
            move |this: &mut Probe, _, event: &SliderEvent, cx| {
                if let Some(position) = this.preview.handle(event, id, duration) {
                    this.commits.push(position);
                }
                cx.notify();
            },
        )
        .detach();
        Probe {
            slider,
            preview: SeekPreview::default(),
            commits: Vec::new(),
        }
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let at = |x| point(px(x), px(12.));
    cx.simulate_click(at(50.), Modifiers::default());
    cx.simulate_mouse_down(at(80.), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at(110.), Some(MouseButton::Left), Modifiers::default());
    cx.simulate_mouse_move(at(160.), Some(MouseButton::Left), Modifiers::default());
    view.read_with(cx, |view, _| {
        assert_eq!(view.commits, [Duration::from_secs(25)]);
        assert_eq!(
            view.preview.position(id, duration),
            Some(Duration::from_secs(80))
        );
    });
    // Simulate a stale playback tick in the middle of the drag. The old
    // playback clock must not pull the thumb back before Release reads it.
    cx.update(|window, cx| {
        let view = view.read(cx);
        let slider = view.slider.clone();
        let preview = SeekPreview {
            drag: view.preview.drag,
        };
        let tick = PlaybackState {
            position: Duration::from_secs(2),
            duration: Some(duration),
            ..Default::default()
        };
        preview.sync(&slider, id, &tick, window, cx);
        assert_eq!(slider.read(cx).value(), SliderValue::Single(80.));
    });
    cx.simulate_mouse_up(
        point(px(160.), px(100.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.update(|window, cx| {
        window.focus_next(cx);
        window.draw(cx).clear(cx);
    });
    cx.simulate_keystrokes("home");
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.commits,
            [
                Duration::from_secs(25),
                Duration::from_secs(80),
                Duration::ZERO
            ]
        );
        assert!(view.preview.position(id, duration).is_none());
    });
}
