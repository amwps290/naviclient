use super::*;
use crate::app::playlists::{
    library::PlaylistLibrary,
    search_view::{render_playlist_search_controls, render_playlist_search_feedback},
};
use crate::app::shell::layout::ShellLayout;
use gpui_kit::component::{Root, TITLE_BAR_HEIGHT};
use gpui_kit::{size, TestAppContext, VisualTestContext};

#[test]
fn large_window_uses_full_size_hero() {
    let sizes = hero_sizes(1280.0, 1080.0, false, false);
    assert_eq!(sizes.cover, 220.0);
    assert_eq!(sizes.title, 40.0);
    assert_eq!(hero_sizes(1280.0, 1080.0, true, false).cover, 150.0);
    assert_eq!(hero_sizes(1280.0, 1080.0, false, true).cover, 264.0);
}

#[test]
fn narrow_or_short_window_shrinks_the_hero() {
    for (width, height) in [(759.0, 820.0), (1280.0, 759.0), (900.0, 600.0)] {
        let sizes = hero_sizes(width, height, false, false);
        assert_eq!(sizes.cover, 140.0, "{width}x{height}");
        assert_eq!(sizes.title, 28.0, "{width}x{height}");
        assert_eq!(hero_sizes(width, height, true, false).cover, 110.0);
        assert_eq!(hero_sizes(width, height, false, true).cover, 192.0);
    }
}

#[test]
fn growing_the_window_scales_the_header_gradually() {
    let mut previous = hero_sizes(1100., 759., false, false);
    for height in 760..=1001 {
        let sizes = hero_sizes(1100., height as f32, false, false);
        assert!((0.0..=1.0).contains(&(sizes.cover - previous.cover)));
        previous = sizes;
    }
    assert_eq!(previous.cover, tokens::DETAIL_COVER);
}

#[test]
fn hero_collapse_uses_hysteresis_and_requires_scroll_overflow() {
    let next = |collapsed, offset, max| next_hero_collapsed(collapsed, offset, max, 310., false);
    // The old fixed 180px guard wasn't enough for a 272px header.
    assert!(!next(false, 80., 200.));
    assert!(!next(false, 47., 400.));
    assert!(next(false, 48., 400.));
    assert!(next(true, 13., 100.));
    assert!(!next(true, 12., 100.));
    assert!(!next(true, 0., 100.));
}

struct HeaderProbe {
    input: Entity<InputState>,
    playlists: PlaylistLibrary,
    scroll: UniformListScrollHandle,
    rows: usize,
    progress: f32,
    artist: bool,
    video: bool,
}

impl Render for HeaderProbe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = ShellLayout::for_window(window, false);
        let viewport = window.viewport_size();
        let sizes = hero_sizes(
            shell.content_width,
            f32::from(viewport.height),
            self.artist,
            self.video,
        );
        let play = |size| {
            round_play_button("play", PlayerIcon::Play, "Play all", size, cx)
                .debug_selector(|| "hero-play".into())
        };
        let search = self.playlists.search.expanded;
        let actions = h_flex()
            .gap_2()
            .flex_wrap()
            .items_center()
            .child(play(tokens::DETAIL_PLAY_BUTTON))
            .child(icon_button(
                "more",
                AppIcon::More,
                "More actions",
                tokens::ICON_BUTTON_LG,
            ))
            .when(search, |row| {
                row.child(render_playlist_search_controls(
                    &self.playlists,
                    &self.input,
                    false,
                    |_, _, _| {},
                    |_, _, _| {},
                    |_, _, _| {},
                    cx,
                ))
                .child(render_playlist_search_feedback(
                    &self.playlists,
                    |_, _, _| {},
                    cx,
                ))
            })
            .when(!search, |row| {
                row.child(capsule_button("append").label("Append all"))
                    .child(icon_button(
                        "fav",
                        AppIcon::Queue,
                        "Queue",
                        tokens::ICON_BUTTON_LG,
                    ))
            });
        let hero = DetailHero {
            kind: "Album".into(),
            title: "Very long title 专辑名 音乐 ".repeat(30).into(),
            cover_id: None,
            round_cover: self.artist,
            wide_cover: self.video,
            meta: div()
                .child("Artist · 2025 · 17 tracks · 48:35")
                .into_any_element(),
            actions: actions.into_any_element(),
            collapsed_meta: None,
            collapsed_actions: Some(
                h_flex()
                    .gap_1p5()
                    .items_center()
                    .child(play(tokens::PLAY_BUTTON_COMPACT))
                    .child(
                        icon_button(
                            "append-sticky",
                            AppIcon::Queue,
                            "Append all",
                            tokens::ICON_BUTTON_MD,
                        )
                        .debug_selector(|| "hero-append".into()),
                    )
                    .into_any_element(),
            ),
        };
        let collapsed = self.progress > 0.;
        let artwork = sizes.size_artwork(
            div().debug_selector(|| "hero-cover".into()).flex_none(),
            self.video,
            self.progress,
        );
        let header = hero.header(sizes, shell.page_padding, artwork, collapsed, cx);
        v_flex()
            .size_full()
            .pt(TITLE_BAR_HEIGHT)
            .pl(px(shell.sidebar_width))
            .pb(px(shell.player_clearance()))
            .child(sizes.space_header(header, self.progress).border_b_1())
            .child(div().flex_none().h(px(SONG_HEADER_HEIGHT)).mb_1())
            .child(
                uniform_list(
                    "hero-list",
                    self.rows,
                    cx.processor(|_, range: Range<usize>, _, _| {
                        range
                            .map(|_| div().h(px(SongListDensity::Standard.row_height())))
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.scroll)
                .debug_selector(|| "hero-rows".into())
                .flex_1()
                .min_h_0(),
            )
    }
}

fn harness(cx: &mut TestAppContext) -> (Entity<HeaderProbe>, VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let mut probe = None;
    let window = cx.add_window(|window, cx| {
        let entity = cx.new(|cx| HeaderProbe {
            input: cx.new(|cx| InputState::new(window, cx)),
            playlists: PlaylistLibrary::default(),
            scroll: UniformListScrollHandle::new(),
            rows: 15,
            progress: 0.,
            artist: false,
            video: false,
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
fn laptop_headers_show_more_full_rows_and_keep_large_artwork_on_desktop(cx: &mut TestAppContext) {
    let (_probe, mut visual) = harness(cx);
    for (width, height, expected) in [(1280., 800., 8), (1366., 768., 7), (1920., 1080., 11)] {
        visual.simulate_resize(size(px(width), px(height)));
        draw(&mut visual);
        let header = visual.debug_bounds("detail-header").unwrap();
        let rows = visual.debug_bounds("hero-rows").unwrap();
        assert_eq!(
            (f32::from(rows.size.height) / SongListDensity::Standard.row_height()) as usize,
            expected,
            "{width}×{height} {header:?} {rows:?}"
        );
        assert!(header.bottom() <= rows.top());
        check_header(&mut visual, false);
    }
}

fn check_header(visual: &mut VisualTestContext, collapsed: bool) {
    let title = visual.debug_bounds("detail-title").unwrap();
    let cover = visual.debug_bounds("hero-cover").unwrap();
    let play = visual.debug_bounds("hero-play").unwrap();
    let header = visual.debug_bounds("detail-header").unwrap();
    assert!(
        title.size.width > px(0.) && title.left() >= cover.right(),
        "{header:?} {title:?} {cover:?}"
    );
    if collapsed {
        assert!(title.right() <= play.left(), "{title:?} {play:?}");
        assert!(visual.debug_bounds("hero-append").unwrap().right() <= header.right());
    } else {
        assert!(title.bottom() <= play.top(), "{title:?} {play:?}");
    }
    assert!(play.bottom() <= header.bottom() && play.right() <= header.right());
}

#[gpui_kit::test]
fn narrow_windows_wrap_actions_without_hiding_search_or_title(cx: &mut TestAppContext) {
    let (probe, mut visual) = harness(cx);
    for width in [280., 320., 480., 695., 696., 760., 960., 1280.] {
        visual.simulate_resize(size(px(width), px(800.)));
        for (artist, video, search) in [
            (true, false, false),
            (false, false, true),
            (false, true, true),
        ] {
            probe.update(&mut visual, |this, cx| {
                this.artist = artist;
                this.video = video;
                this.playlists.search.expanded = search;
                cx.notify();
            });
            draw(&mut visual);
            check_header(&mut visual, false);
            if search {
                let header = visual.debug_bounds("detail-header").unwrap();
                let input = visual.debug_bounds("playlist-search-bar").unwrap();
                let count = visual.debug_bounds("playlist-search-count").unwrap();
                let play = visual.debug_bounds("hero-play").unwrap();
                let right = header.right()
                    - px(if width < 1040. {
                        tokens::PAGE_PADDING_COMPACT
                    } else {
                        tokens::PAGE_PADDING
                    });
                assert!(
                    input.size.width > px(80.)
                        && input.right() <= right
                        && input.bottom() <= header.bottom(),
                    "{header:?} {input:?}"
                );
                assert!(
                    count.right() <= right && count.bottom() <= header.bottom(),
                    "{header:?} {count:?}"
                );
                assert!(input.top() >= play.bottom() || input.left() >= play.right());
                assert!(count.top() >= input.bottom() || count.left() >= input.right());
            }
        }
    }
}

#[gpui_kit::test]
fn sticky_header_frees_space_monotonically_and_keeps_actions_visible(cx: &mut TestAppContext) {
    let (probe, mut visual) = harness(cx);
    for width in [320., 760., 1280., 1920.] {
        visual.simulate_resize(size(px(width), px(1080.)));
        for video in [true, false] {
            let mut previous = px(0.);
            for progress in [0., 0.01, 0.25, 0.5, 0.75, 1.] {
                probe.update(&mut visual, |this, cx| {
                    this.video = video;
                    this.progress = progress;
                    cx.notify();
                });
                draw(&mut visual);
                check_header(&mut visual, progress > 0.);
                let height = visual.debug_bounds("hero-rows").unwrap().size.height;
                assert!(height >= previous, "{width} {progress} {height} {previous}");
                previous = height;
            }
        }
    }
}

#[test]
fn playlist_search_reopens_the_sticky_header_until_closed() {
    for was_collapsed in [true, false] {
        assert!(!next_hero_collapsed(was_collapsed, 400., 1600., 210., true));
    }
    assert!(next_hero_collapsed(false, 400., 1600., 210., false));
}

#[gpui_kit::test]
fn a_real_list_keeps_its_scroll_offset_after_a_safe_collapse(cx: &mut TestAppContext) {
    let (probe, mut visual) = harness(cx);
    visual.simulate_resize(size(px(1920.), px(1080.)));
    draw(&mut visual);
    let base = visual.update(|_, cx| probe.read(cx).scroll.0.borrow().base_handle.clone());
    let should_collapse = |previous| {
        next_hero_collapsed(
            previous,
            f32::from(-base.offset().y),
            f32::from(base.max_offset().y),
            f32::from(base.bounds().top() - TITLE_BAR_HEIGHT),
            false,
        )
    };
    base.set_offset(point(px(0.), px(-HERO_COLLAPSE_OFFSET)));
    draw(&mut visual);
    // Fifteen rows do overflow, but would fit after collapsing the large cover.
    assert!(base.max_offset().y >= px(180.));
    assert!(!should_collapse(false));
    probe.update(&mut visual, |this, cx| {
        this.rows = 17;
        cx.notify();
    });
    draw(&mut visual);
    assert!(should_collapse(false));
    for progress in [0.25, 0.5, 0.75, 1.] {
        probe.update(&mut visual, |this, cx| {
            this.progress = progress;
            cx.notify();
        });
        draw(&mut visual);
        assert_eq!(base.offset().y, px(-HERO_COLLAPSE_OFFSET));
        assert!(should_collapse(true));
    }
    base.set_offset(point(px(0.), px(-HERO_EXPAND_OFFSET)));
    draw(&mut visual);
    assert!(!should_collapse(true));
}
