use super::*;
use crate::app::library::artist_library::ArtistLibrary;
use gpui_kit::{Modifiers, TestAppContext, VisualTestContext};

#[test]
fn empty_success_is_not_loading_or_a_failed_request() {
    let mut library = ArtistLibrary::default();
    let mut requests = LibraryRequests::default();
    let state = |lib: &ArtistLibrary| PageState::new(lib.is_empty(), lib.loading(), lib.failed());
    let req = library.begin(&mut requests);
    assert_eq!(state(&library), PageState::Loading);
    library.complete(req, Err("unavailable".into()));
    assert_eq!(state(&library), PageState::Failed);
    let retry = library.begin(&mut requests);
    assert_eq!(state(&library), PageState::Loading);
    library.complete(retry, Ok(vec![]));
    assert_eq!(state(&library), PageState::Empty);
    let req = library.begin(&mut requests);
    library.complete(
        req,
        Ok(vec![Artist {
            id: "a".into(),
            name: "one".into(),
            cover_art: None,
            album_count: None,
        }]),
    );
    let refresh = library.begin(&mut requests);
    assert_eq!(state(&library), PageState::Content);
    library.complete(refresh, Err("unavailable".into()));
    assert_eq!(state(&library), PageState::RefreshFailed);
    assert_eq!(library.visible_items()[0].id, "a");
}

#[test]
fn refresh_and_append_have_distinct_recovery_states() {
    let mut pages = PagedCollection::default();
    let mut requests = PageRequests::default();
    let first = pages.begin(&mut requests).unwrap();
    pages.complete::<()>(first, Ok(vec![1]));
    let next = pages.begin(&mut requests).unwrap();
    pages.complete(next, Err(()));
    assert_eq!(PageState::paged(&pages), PageState::MoreFailed);
    pages.restart();
    let refresh = pages.begin(&mut requests).unwrap();
    assert_eq!(PageState::paged(&pages), PageState::Content);
    pages.complete(refresh, Err(()));
    assert_eq!(PageState::paged(&pages), PageState::RefreshFailed);
}

struct NoticeProbe {
    state: PageState,
    retries: usize,
}

impl Render for NoticeProbe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let retry = surface_button("retry")
            .debug_selector(|| "retry".into())
            .icon(AppIcon::Refresh)
            .label(t!("Retry"))
            .compact_action()
            .on_click(cx.listener(|this, _, _, cx| {
                this.retries += 1;
                cx.notify();
            }));
        v_flex()
            .w(px(280.))
            .child(failure_panel(self.state, false, retry, cx))
    }
}

#[gpui_kit::test]
fn retry_remains_clickable_in_a_narrow_panel_for_initial_and_refresh_failures(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let (probe, visual) = cx.add_window_view(|_, _| NoticeProbe {
        state: PageState::Failed,
        retries: 0,
    });
    let draw = |visual: &mut VisualTestContext| {
        visual.run_until_parked();
        visual.update(|window, cx| window.draw(cx).clear(cx));
    };
    for state in [
        PageState::Failed,
        PageState::RefreshFailed,
        PageState::MoreFailed,
    ] {
        probe.update(visual, |this, cx| {
            this.state = state;
            cx.notify();
        });
        draw(visual);
        let retry = visual.debug_bounds("retry").unwrap();
        assert!(retry.right() <= px(280.) && retry.size.width > px(30.));
        assert_eq!(
            visual.debug_bounds("empty-title").is_some(),
            state == PageState::Failed
        );
        if state != PageState::Failed {
            let message = visual.debug_bounds("page-notice-text").unwrap();
            assert!(message.right() <= retry.left());
        }
        visual.simulate_click(retry.center(), Modifiers::default());
        draw(visual);
    }
    assert_eq!(probe.read_with(visual, |this, _| this.retries), 3);
}

struct OfflineProbe {
    empty: bool,
    online: bool,
}

impl Render for OfflineProbe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let action = surface_button("online")
            .debug_selector(|| "online".into())
            .label(t!("Go online"))
            .compact_action()
            .on_click(cx.listener(|this, _, _, cx| {
                this.online = true;
                cx.notify();
            }));
        v_flex()
            .w(px(280.))
            .child(offline_feedback(self.empty, self.empty, action, cx))
    }
}

#[gpui_kit::test]
fn offline_music_has_an_inline_notice_and_no_downloads_has_a_recovery_panel(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let (probe, visual) = cx.add_window_view(|_, _| OfflineProbe {
        empty: false,
        online: false,
    });
    for empty in [true, false] {
        probe.update(visual, |this, cx| {
            this.empty = empty;
            this.online = false;
            cx.notify();
        });
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(visual.debug_bounds("page-notice").is_some(), !empty);
        assert_eq!(visual.debug_bounds("empty-title").is_some(), empty);
        let button = visual.debug_bounds("online").unwrap();
        assert!(button.right() <= px(280.));
        visual.simulate_click(button.center(), Modifiers::default());
        visual.run_until_parked();
        assert!(probe.read_with(visual, |this, _| this.online));
    }
}
