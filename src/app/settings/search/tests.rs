use super::*;
use crate::app::settings::{
    components::settings_group, navigation_view::search_results, overlay::search_field,
    playback_view::normalization_row,
};
use gpui_kit::{component::Root, Focusable, Modifiers, TestAppContext, VisualTestContext};

#[test]
fn normalization_aliases_outrank_volume_shortcuts_in_all_languages() {
    for query in [
        "ReplayGain",
        "REPLAY GAIN",
        "  Replay-Gain  ",
        "ＲｅｐｌａｙＧａｉｎ",
        "loudness",
        "响度",
        "響度",
        "音量标准化",
        "音量標準化",
        "音量归一化",
        "Volume normalization",
        "volume",
    ] {
        assert_eq!(
            matches(query).first(),
            Some(&Setting::Normalization),
            "{query}"
        );
    }
    assert!(matches("volume").contains(&Setting::Shortcut(ShortcutAction::VolumeUp, false)));
}

#[test]
fn settings_search_matches_localized_titles_and_english_keywords() {
    for (query, expected) in [
        ("equalizer", Setting::Section(SettingsSection::Playback)),
        ("歌词", Setting::Section(SettingsSection::Lyrics)),
        ("reduce motion", Setting::Motion),
        ("離線模式", Setting::Downloads),
        ("音訊輸出", Setting::Output),
        ("桌面歌词", Setting::Overlay),
        ("restore backup", Setting::Backup),
        ("导出备份", Setting::Backup),
        ("清理封面快取", Setting::CacheFolder),
        ("清空离线文件", Setting::Downloads),
        ("WebDAV", Setting::AddSource),
        ("酷狗", Setting::Kugou),
        (
            "全域快捷鍵 下一首",
            Setting::Shortcut(ShortcutAction::Next, true),
        ),
    ] {
        assert_eq!(matches(query).first(), Some(&expected), "{query}");
    }
    for query in [
        "Song list density",
        "Compact",
        "列表密度",
        "清單密度",
        "舒適",
        "紧凑",
    ] {
        assert_eq!(matches(query).first(), Some(&Setting::Density), "{query}");
    }
    assert!(matches("equalizer")
        .iter()
        .all(|target| target.section() != SettingsSection::Logs));
    assert!(matches("?!").is_empty());
}

#[test]
fn every_control_is_reachable_by_its_localized_label() {
    for locale in ["en", "zh-CN", "zh-TW"] {
        for target in Setting::ROWS
            .iter()
            .copied()
            .chain(SettingsSection::ALL.into_iter().map(Setting::Section))
        {
            let name = target.label(locale);
            assert!(!name.is_empty());
            assert_eq!(matches(&name).first(), Some(&target), "{locale}: {name}");
        }
    }
}

#[test]
fn unmatched_and_cancelled_queries_never_leave_a_pending_jump() {
    let mut search = SettingsSearch::default();
    let origin = (SettingsSection::Lyrics, px(-123.));
    assert_eq!(
        search.update("replaygain", origin.0, origin.1),
        Some((SettingsSection::Playback, px(0.)))
    );
    assert!(search
        .update(
            "not an actual control",
            SettingsSection::Playback,
            px(-400.)
        )
        .is_none());
    assert!(search.active());
    assert!(search.pending.get().is_none());
    assert!(!search.select(Setting::Normalization));
    assert_eq!(
        search.update("   ", SettingsSection::Playback, px(0.)),
        Some(origin)
    );
    assert!(!search.active());
    search.update("backup", origin.0, origin.1);
    search.reset();
    assert!(search.pending.get().is_none());
    assert!(!search.select(Setting::Backup));
    assert!(search
        .update("", SettingsSection::Desktop, px(0.))
        .is_none());
}

struct Probe {
    input: Entity<InputState>,
    search: SettingsSearch,
    scroll: ScrollHandle,
    section: SettingsSection,
    mode: VolumeNormalization,
    compact: bool,
    _events: Subscription,
}

impl Probe {
    fn choose(&mut self, target: Setting, cx: &mut Context<Self>) {
        if self.search.select(target) {
            self.section = target.section();
            cx.notify();
        }
    }
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let row = normalization_row(
            self.mode,
            |this, mode, cx| {
                this.mode = mode;
                cx.notify();
            },
            cx,
        );
        let output = div()
            .w_full()
            .h(px(80.))
            .debug_selector(|| "output".into())
            .into_any_element();
        let body = div()
            .id("settings-content")
            .debug_selector(|| "viewport".into())
            .h(px(230.))
            .w(px(if self.compact { 340. } else { 490. }))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .py_4()
            .px_4()
            .child(
                v_flex()
                    .w_full()
                    .gap_5()
                    .when(!self.compact, |this| this.pr_10())
                    .child(div().h(px(170.)).flex_none())
                    .child(self.search.mark(Setting::Output, output, &self.scroll, cx))
                    .child(div().h(px(480.)).flex_none())
                    .when(self.section == SettingsSection::Playback, |column| {
                        column.child(settings_group(
                            None,
                            None,
                            vec![self
                                .search
                                .mark(Setting::Normalization, row, &self.scroll, cx)],
                            cx,
                        ))
                    })
                    .child(div().h(px(80.)).flex_none()),
            );
        let nav = div()
            .w(px(if self.compact { 340. } else { 216. }))
            .h(px(if self.compact { 64. } else { 230. }))
            .when(self.search.active(), |rail| {
                rail.child(search_results(&self.search, self.compact, Self::choose, cx))
            });
        v_flex()
            .w(px(if self.compact { 340. } else { 706. }))
            .child(search_field(&self.input))
            .child(
                div()
                    .flex()
                    .when(self.compact, |el| el.flex_col())
                    .child(nav)
                    .child(body),
            )
    }
}

fn probe(cx: &mut TestAppContext, compact: bool) -> (Entity<Probe>, VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let mut probe = None;
    let window = cx.add_window(|window, cx| {
        let entity = cx.new(|cx: &mut Context<Probe>| {
            let input = cx.new(|cx| InputState::new(window, cx).clean_on_escape());
            let events = cx.subscribe(&input, |this, field, event, cx| {
                if matches!(event, InputEvent::Change) {
                    let query = field.read(cx).value();
                    if let Some((section, offset)) =
                        this.search
                            .update(&query, this.section, this.scroll.offset().y)
                    {
                        if this.section != section || !this.search.active() {
                            this.scroll.set_offset(point(px(0.), offset));
                        }
                        this.section = section;
                    }
                    cx.notify();
                }
            });
            Probe {
                input,
                _events: events,
                search: Default::default(),
                scroll: ScrollHandle::new(),
                section: SettingsSection::Desktop,
                mode: VolumeNormalization::Track,
                compact,
            }
        });
        probe = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    let probe = probe.unwrap();
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    draw(&mut visual);
    visual.update(|window, cx| {
        let model = probe.read(cx);
        model.scroll.set_offset(point(px(0.), px(-94.)));
        model.input.read(cx).focus_handle(cx).focus(window, cx);
    });
    draw(&mut visual);
    (probe, visual)
}

fn draw(visual: &mut VisualTestContext) {
    for _ in 0..2 {
        visual.run_until_parked();
        visual.update(|window, cx| window.draw(cx).clear(cx));
    }
}

#[gpui_kit::test]
fn real_input_reveals_the_normalization_picker_and_escape_restores_the_previous_location(
    cx: &mut TestAppContext,
) {
    let (model, mut visual) = probe(cx, false);
    for query in ["ReplayGain", "响度", "音量標準化"] {
        visual.simulate_input(query);
        draw(&mut visual);
        let viewport = visual.debug_bounds("viewport").unwrap();
        let hit = visual.debug_bounds("settings-match").unwrap();
        let picker = visual.debug_bounds("normalization-picker").unwrap();
        assert!(
            hit.top() >= viewport.top() && hit.bottom() <= viewport.bottom(),
            "{query}: {hit:?} {viewport:?}"
        );
        assert!(picker.left() >= hit.left() && picker.right() <= hit.right());
        visual.update(|window, cx| {
            let model = model.read(cx);
            assert_eq!(model.section, SettingsSection::Playback);
            assert!(model.input.read(cx).focus_handle(cx).is_focused(window));
            assert_eq!(model.mode, VolumeNormalization::Track);
        });
        visual.simulate_keystrokes("escape");
        draw(&mut visual);
        assert!(visual.debug_bounds("settings-match").is_none());
        model.read_with(&visual, |model, _| {
            assert_eq!(model.section, SettingsSection::Desktop);
            assert_eq!(model.scroll.offset().y, px(-94.));
        });
    }
}

#[gpui_kit::test]
fn compact_results_can_reveal_again_without_fighting_manual_scroll_or_eating_clicks(
    cx: &mut TestAppContext,
) {
    let (model, mut visual) = probe(cx, true);
    visual.simulate_input("ReplayGain");
    draw(&mut visual);
    let scroll = model.read_with(&visual, |model, _| model.scroll.clone());
    assert!(scroll.offset().y < px(-400.));
    scroll.set_offset(point(px(0.), px(-22.)));
    draw(&mut visual);
    assert_eq!(scroll.offset().y, px(-22.));
    let result = visual.debug_bounds("settings-hit-Normalization").unwrap();
    visual.simulate_click(result.center(), Modifiers::default());
    draw(&mut visual);
    let hit = visual.debug_bounds("settings-match").unwrap();
    let viewport = visual.debug_bounds("viewport").unwrap();
    assert!(
        hit.top() >= viewport.top() && hit.bottom() <= viewport.bottom(),
        "{hit:?} {viewport:?}"
    );
    let picker = visual.debug_bounds("normalization-picker").unwrap();
    let label = visual.debug_bounds("setting-label").unwrap();
    assert!(label.bottom() <= picker.top(), "{label:?} {picker:?}");
    assert!(picker.right() <= hit.right(), "{hit:?} {picker:?}");
    visual.simulate_click(
        point(picker.left() + px(35.), picker.center().y),
        Modifiers::default(),
    );
    draw(&mut visual);
    assert_eq!(
        model.read_with(&visual, |model, _| model.mode),
        VolumeNormalization::Off
    );
}

#[gpui_kit::test]
fn another_result_in_the_same_section_scrolls_to_the_new_target(cx: &mut TestAppContext) {
    let (model, mut visual) = probe(cx, false);
    visual.simulate_input("audio");
    draw(&mut visual);
    let button = visual.debug_bounds("settings-hit-Output").unwrap();
    visual.simulate_click(button.center(), Modifiers::default());
    draw(&mut visual);
    let viewport = visual.debug_bounds("viewport").unwrap();
    let hit = visual.debug_bounds("settings-match").unwrap();
    let output = visual.debug_bounds("output").unwrap();
    assert_eq!(hit, output);
    assert!(hit.top() >= viewport.top() && hit.bottom() <= viewport.bottom());
    model.read_with(&visual, |model, _| {
        assert_eq!(model.search.selected, Some(Setting::Output));
        assert_eq!(model.section, SettingsSection::Playback);
    });
}

#[gpui_kit::test]
fn typing_an_unmatched_query_hides_the_highlight_and_clearing_removes_the_filter(
    cx: &mut TestAppContext,
) {
    let (model, mut visual) = probe(cx, false);
    visual.simulate_input("响度");
    draw(&mut visual);
    assert!(visual.debug_bounds("settings-match").is_some());
    visual.simulate_input("abcdef");
    draw(&mut visual);
    assert!(visual.debug_bounds("settings-match").is_none());
    assert!(visual.debug_bounds("settings-no-results").is_some());
    visual.simulate_keystrokes("ctrl-a backspace");
    draw(&mut visual);
    assert!(visual.debug_bounds("settings-no-results").is_none());
    model.read_with(&visual, |model, _| {
        assert!(!model.search.active());
        assert_eq!(model.section, SettingsSection::Desktop);
        assert_eq!(model.scroll.offset().y, px(-94.));
    });
}
