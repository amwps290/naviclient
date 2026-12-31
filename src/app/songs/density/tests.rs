use super::*;
use crate::app::songs::selection::SongSelection;
use gpui_kit::{ScrollStrategy, TestAppContext, VisualTestContext};

#[test]
fn density_drives_cover_columns_and_capped_list_heights() {
    assert_eq!(SongListDensity::default(), SongListDensity::Standard);
    for (density, height, art) in [
        (SongListDensity::Comfortable, 64., 48.),
        (SongListDensity::Standard, 56., 40.),
        (SongListDensity::Compact, 48., 32.),
    ] {
        assert_eq!(density.row_height(), height);
        assert_eq!(density.cover_size(), art);
        assert_eq!(density.cover_column(), art + 2.);
        assert_eq!(density.capped_height(3, px(640.)), px(3. * height));
        assert_eq!(density.capped_height(100, px(640.)), px(608.));
        assert_eq!(density.capped_height(100, px(0.)), px(600.));
        assert_eq!(density.capped_height(0, px(640.)), px(0.));
    }
}

#[test]
fn density_prefetch_follows_visible_rows_including_partial_edges() {
    for density in SongListDensity::ALL {
        let h = density.row_height();
        assert_eq!(density.cover_range(10_000, 13. * h, 24. * h), 13..61);
        assert_eq!(density.cover_range(10_000, 13. * h + 1., 24. * h), 13..63);
        assert_eq!(density.cover_range(10_000, 13. * h - 1., 180.), 12..52);
        assert_eq!(density.cover_range(20, 19. * h, 480.), 19..20);
        assert_eq!(density.cover_range(5, 19. * h, 480.), 5..5);
        assert_eq!(density.cover_range(0, 0., 0.), 0..0);
    }
}

const LEN: usize = 10_000;
const SCOPE: SongScope = SongScope::LocalPlaylist;

#[derive(Default)]
struct ListProbe {
    density: SongListDensity,
    handle: UniformListScrollHandle,
    selection: SongSelection,
}

impl ListProbe {
    fn switch(&mut self, density: SongListDensity) {
        density.rescale_scroll(
            self.density,
            &self.handle,
            self.selection.cursor().map(|(_, index)| index),
        );
        self.density = density;
    }
}

impl Render for ListProbe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        uniform_list(
            self.density.list_id(SCOPE),
            LEN,
            cx.processor(|this, range: Range<usize>, _, _| {
                assert!(range.len() < 20, "expected virtualization");
                range
                    .map(|index| {
                        div()
                            .h(px(this.density.row_height()))
                            .debug_selector(move || format!("track-{index}"))
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.handle)
        .h(px(336.))
        .w(px(640.))
    }
}

fn harness(cx: &mut TestAppContext) -> (Entity<ListProbe>, &mut VisualTestContext, ScrollHandle) {
    cx.update(gpui_kit::init);
    let (probe, visual) = cx.add_window_view(|_, _| ListProbe::default());
    draw(visual);
    let base = visual.update(|_, cx| probe.read(cx).handle.0.borrow().base_handle.clone());
    (probe, visual, base)
}

fn draw(visual: &mut VisualTestContext) {
    visual.run_until_parked();
    visual.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn density_change_preserves_the_top_track_fraction_and_clamps_the_bottom(cx: &mut TestAppContext) {
    let (probe, visual, base) = harness(cx);
    base.set_offset(point(
        px(0.),
        -px(1234.5 * SongListDensity::Standard.row_height()),
    ));
    draw(visual);
    for density in [
        SongListDensity::Compact,
        SongListDensity::Comfortable,
        SongListDensity::Standard,
    ] {
        probe.update(visual, |this, cx| {
            this.switch(density);
            cx.notify();
        });
        draw(visual);
        assert_eq!(base.top_item(), 1234);
        let top = visual.debug_bounds("track-1234").unwrap();
        assert_eq!(top.size.height, px(density.row_height()));
        assert_eq!(top.center().y, base.bounds().top());
        assert_eq!(
            base.max_offset().y,
            px(LEN as f32 * density.row_height() - 336.)
        );
    }
    base.set_offset(point(px(0.), -base.max_offset().y));
    draw(visual);
    probe.update(visual, |this, cx| {
        this.switch(SongListDensity::Compact);
        cx.notify();
    });
    draw(visual);
    assert_eq!(base.offset().y, -base.max_offset().y);
    assert_eq!(
        visual.debug_bounds("track-9999").unwrap().bottom(),
        base.bounds().bottom()
    );
}

#[gpui_kit::test]
fn density_changes_keep_keyboard_targets_and_multi_selection_by_index(cx: &mut TestAppContext) {
    let (probe, visual, base) = harness(cx);
    for density in SongListDensity::ALL {
        probe.update(visual, |this, cx| {
            this.selection.clear_scope(SCOPE);
            this.selection.toggle(SCOPE, 8122, LEN);
            let target = this.selection.move_cursor(SCOPE, 1, LEN).unwrap();
            this.handle.scroll_to_item(target, ScrollStrategy::Nearest);
            this.switch(density);
            cx.notify();
        });
        draw(visual);
        let target = visual.debug_bounds("track-8123").unwrap();
        assert!(target.top() >= base.bounds().top() && target.bottom() <= base.bounds().bottom());
        let covers = density.cover_range(
            LEN,
            f32::from(-base.offset().y),
            f32::from(base.bounds().size.height),
        );
        assert!(covers.contains(&8123));
        visual.update(|_, cx| {
            let selection = &probe.read(cx).selection;
            assert_eq!(selection.cursor(), Some((SCOPE, 8123)));
            assert_eq!(
                selection.selected_indices(SCOPE, LEN).collect::<Vec<_>>(),
                [8122, 8123]
            );
        });
        base.set_offset(point(px(0.), px(0.)));
        draw(visual);
    }
}

#[gpui_kit::test]
fn density_preserves_a_visible_cursor_without_seeking_to_an_offscreen_selection(
    cx: &mut TestAppContext,
) {
    let (probe, visual, base) = harness(cx);
    probe.update(visual, |this, cx| {
        // Six standard rows fit exactly. Increasing spacing would hide row 6.
        this.selection.select(SCOPE, 5, LEN);
        this.switch(SongListDensity::Comfortable);
        cx.notify();
    });
    draw(visual);
    assert_eq!(
        visual.debug_bounds("track-5").unwrap().bottom(),
        base.bounds().bottom()
    );
    base.set_offset(point(
        px(0.),
        px(-60. * SongListDensity::Comfortable.row_height()),
    ));
    draw(visual);
    probe.update(visual, |this, cx| {
        this.switch(SongListDensity::Compact);
        cx.notify();
    });
    draw(visual);
    assert_eq!(base.top_item(), 60);
    assert!(visual.debug_bounds("track-5").is_none());
}
