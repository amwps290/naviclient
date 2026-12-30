use super::*;
use crate::app::player::progress::{playback_feedback, ProgressStrip};
use gpui_kit::component::{popover::Popover, Root};
use gpui_kit::{size, Anchor, Modifiers, TestAppContext, VisualTestContext};

// Exercise the real layout, track text, status, slider and overflow popover
// without opening an audio device, a tray or a user library.
struct DockProbe {
    slider: Entity<SliderState>,
    playback: PlaybackState,
    favorite: bool,
    source: Option<String>,
    retries: usize,
    opened: usize,
}

impl Render for DockProbe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = PlayerBarLayout::for_width(window.viewport_size().width.into());
        let accent = palette(cx).brand;
        let subtitle = playback_feedback(
            &self.playback,
            accent,
            layout == PlayerBarLayout::Narrow,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.retries += 1;
            }),
            cx,
        )
        .unwrap_or_else(|| {
            source_metadata(
                div()
                    .truncate()
                    .child("艺术家 · Artist".repeat(12))
                    .into_any_element(),
                self.source.as_deref(),
                layout == PlayerBarLayout::Narrow,
                accent,
            )
        });
        let track = track_content(
            layout
                .cover_size()
                .map(|side| div().size(px(side)).flex_none().into_any_element()),
            "长标题演唱会现场 Live recording 2026 ".repeat(12).into(),
            subtitle,
            None,
        )
        .id("open-track")
        .on_click(cx.listener(|this, _, _, _| this.opened += 1));
        let icon = |id: &'static str, icon: AppIcon| {
            icon_button(id, icon, id, tokens::ICON_BUTTON_MD).debug_selector(move || id.into())
        };
        let play_size = if layout == PlayerBarLayout::Wide {
            tokens::PLAY_BUTTON
        } else {
            tokens::PLAY_BUTTON_COMPACT
        };
        let progress = ProgressStrip {
            slider: Slider::new(&self.slider),
            preview: None,
            remaining: true,
            accent,
            muted: cx.theme().muted_foreground,
        }
        .render(&self.playback, None, |_, _, _| {}, cx);
        let dock = DockContent {
            track: track.into_any_element(),
            transport: [
                icon_button(
                    "prev",
                    PlayerIcon::Previous,
                    "Previous",
                    tokens::ICON_BUTTON_MD,
                )
                .debug_selector(|| "prev".into()),
                round_play_button("play", PlayerIcon::Play, "Play", play_size, cx)
                    .debug_selector(|| "play".into()),
                icon_button("next", PlayerIcon::Next, "Next", tokens::ICON_BUTTON_MD)
                    .debug_selector(|| "next".into()),
            ],
            shuffle: icon("shuffle", AppIcon::Shuffle),
            repeat: icon("repeat", AppIcon::Repeat),
            lyrics: icon("lyrics", AppIcon::Translation),
            equalizer: Popover::new("probe-eq")
                .anchor(Anchor::BottomRight)
                .trigger(icon("eq", AppIcon::Eq))
                .content(|_, window, _| {
                    crate::app::sound::equalizer_view::eq_viewport(
                        window,
                        div().w_full().h(px(550.)),
                    )
                })
                .into_any_element(),
            favorite: self.favorite.then(|| icon("favorite", AppIcon::Heart)),
            volume: div()
                .relative()
                .flex_none()
                .child(icon("volume", AppIcon::VolumeHigh))
                .into_any_element(),
            queue: icon("queue", AppIcon::Queue),
            progress,
        };
        div().relative().size_full().child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .child(dock.render(layout, Some(accent), cx)),
        )
    }
}

fn harness(cx: &mut TestAppContext) -> (Entity<DockProbe>, VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let mut probe = None;
    let window = cx.add_window(|window, cx| {
        let entity = cx.new(|cx| DockProbe {
            slider: cx.new(|_| SliderState::new()),
            playback: PlaybackState {
                duration: Some(Duration::from_secs(48_000)),
                position: Duration::from_secs(5_000),
                ..Default::default()
            },
            favorite: true,
            source: None,
            retries: 0,
            opened: 0,
        });
        probe = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    (
        probe.unwrap(),
        VisualTestContext::from_window(window.into(), cx),
    )
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn resizing_keeps_transport_actions_and_seek_track_separate(cx: &mut TestAppContext) {
    let (probe, mut visual) = harness(cx);
    for width in [
        1440., 1200., 1199., 960., 959., 760., 759., 600., 480., 479., 360., 320., 1200.,
    ] {
        visual.simulate_resize(size(px(width), px(480.)));
        let mut slider_width = None;
        for stage in 0..3 {
            probe.update(&mut visual, |probe, cx| {
                probe.playback.stall = (stage > 0).then_some(Duration::from_secs(1234));
                probe.playback.error =
                    (stage == 2).then(|| "无法播放 Network unavailable ".repeat(16));
                probe.favorite = stage != 1;
                cx.notify();
            });
            draw(&mut visual);
            let dock = visual.debug_bounds("player-dock").unwrap();
            let title = visual.debug_bounds("dock-title").unwrap();
            let transport = visual.debug_bounds("dock-transport").unwrap();
            let actions = visual.debug_bounds("dock-actions").unwrap();
            let progress = visual.debug_bounds("player-progress").unwrap();
            let slider = probe.read_with(&visual, |probe, cx| probe.slider.read(cx).bounds());
            assert!(
                dock.left() >= px(0.) && dock.right() <= px(width),
                "width={width}: {dock:?}"
            );
            assert_eq!(
                dock.size.height,
                px(PlayerBarLayout::for_width(width).height())
            );
            assert!(
                title.size.width > px(20.) && title.size.height <= px(26.),
                "width={width}: {title:?}"
            );
            assert!(
                title.right() <= transport.left() && transport.right() <= actions.left(),
                "width={width}: {title:?} {transport:?} {actions:?}"
            );
            assert!(
                progress.top() >= transport.bottom() && progress.bottom() <= dock.bottom(),
                "width={width}: {progress:?} {transport:?} {dock:?}"
            );
            assert!(slider.size.width >= px(100.), "width={width}: {slider:?}");
            assert_eq!(
                *slider_width.get_or_insert(slider.size.width),
                slider.size.width,
                "status resized seek track at {width}"
            );
            assert_eq!(visual.debug_bounds("dock-more").is_some(), width < 960.);
            assert_eq!(visual.debug_bounds("lyrics").is_some(), width >= 960.);
            assert_eq!(visual.debug_bounds("shuffle").is_some(), width >= 760.);
            assert_eq!(
                visual.debug_bounds("favorite").is_some(),
                width >= 480. && stage != 1
            );
            assert_eq!(visual.debug_bounds("player-stall").is_some(), stage == 1);
            for id in ["prev", "play", "next", "queue", "volume"] {
                let control = visual.debug_bounds(id).unwrap();
                assert!(
                    control.left() >= dock.left()
                        && control.right() <= dock.right()
                        && control.size.width >= px(32.),
                    "{width} {id}: {control:?} in {dock:?}"
                );
            }
            if width >= 480. {
                let play = visual.debug_bounds("play").unwrap();
                assert!(
                    (play.center().x - dock.center().x).abs() <= px(1.),
                    "width={width}: {play:?} {dock:?}"
                );
            }
            if stage == 2 {
                let retry = visual.debug_bounds("player-retry").unwrap();
                assert!(
                    retry.right() <= title.right() + px(1.) && retry.bottom() <= dock.bottom(),
                    "width={width}: {retry:?} {title:?}"
                );
            }
        }
    }
}

#[gpui_kit::test]
fn retry_does_not_open_track_and_overflow_actions_remain_reachable(cx: &mut TestAppContext) {
    let (probe, mut visual) = harness(cx);
    visual.simulate_resize(size(px(440.), px(480.)));
    probe.update(&mut visual, |probe, cx| {
        probe.playback.error = Some("Failed: unavailable".into());
        cx.notify();
    });
    draw(&mut visual);
    let retry = visual.debug_bounds("player-retry").unwrap();
    visual.simulate_click(retry.center(), Modifiers::default());
    assert_eq!(
        probe.read_with(&visual, |probe, _| (probe.retries, probe.opened)),
        (1, 0)
    );
    let more = visual.debug_bounds("dock-more").unwrap();
    visual.simulate_click(more.center(), Modifiers::default());
    draw(&mut visual);
    for id in ["lyrics", "eq", "repeat", "shuffle", "favorite"] {
        let bounds = visual
            .debug_bounds(id)
            .unwrap_or_else(|| panic!("missing {id}"));
        assert!(bounds.bottom() <= more.top() && bounds.right() <= px(440.));
    }
    let eq = visual.debug_bounds("eq").unwrap();
    visual.simulate_click(eq.center(), Modifiers::default());
    draw(&mut visual);
    let panel = visual.debug_bounds("eq-viewport").unwrap();
    assert!(panel.left() >= px(0.) && panel.right() <= px(440.));
    assert!(panel.top() >= px(0.) && panel.bottom() <= eq.top());
}

#[gpui_kit::test]
fn cross_source_badge_never_displaces_the_title_controls_or_status(cx: &mut TestAppContext) {
    let (probe, mut visual) = harness(cx);
    for width in [320., 480., 760., 960., 1200.] {
        visual.simulate_resize(size(px(width), px(480.)));
        probe.update(&mut visual, |probe, cx| {
            probe.source = None;
            probe.playback = PlaybackState::default();
            cx.notify();
        });
        draw(&mut visual);
        assert!(visual.debug_bounds("player-track-source").is_none());
        let title = visual.debug_bounds("dock-title").unwrap();
        let transport = visual.debug_bounds("dock-transport").unwrap();
        probe.update(&mut visual, |probe, cx| {
            probe.source = Some("家庭音乐库 · Long library name ".repeat(10));
            cx.notify();
        });
        draw(&mut visual);
        let badge = visual.debug_bounds("player-track-source").unwrap();
        assert!(
            badge.size.width > px(20.) && badge.right() <= title.right() + px(1.),
            "{width} {badge:?} {title:?}"
        );
        assert!(badge.top() >= title.bottom());
        assert_eq!(visual.debug_bounds("dock-title"), Some(title));
        assert_eq!(visual.debug_bounds("dock-transport"), Some(transport));
        probe.update(&mut visual, |probe, cx| {
            probe.playback.error = Some("Failed".into());
            cx.notify();
        });
        draw(&mut visual);
        assert!(visual.debug_bounds("player-track-source").is_none());
        assert!(visual.debug_bounds("player-retry").is_some());
    }
}
