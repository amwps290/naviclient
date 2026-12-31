use super::*;
use gpui_kit::{Modifiers, TestAppContext};

struct FeedbackProbe {
    input: Entity<InputState>,
    search: SearchState,
    requests: LibraryRequests,
    retry: Option<LibraryRequest>,
}

impl Render for FeedbackProbe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let draft = self.input.read(cx).value();
        let feedback = search_feedback(
            &self.search,
            &draft,
            |this, failed, cx| {
                let query = this.search.retry_query(failed).unwrap().to_owned();
                this.retry = Some(this.search.begin(&query, &mut this.requests));
                cx.notify();
            },
            cx,
        );
        v_flex()
            .w(px(280.))
            .child(Input::new(&self.input))
            .children(feedback)
    }
}

#[gpui_kit::test]
fn long_error_keeps_retry_visible_and_retry_preserves_the_unsent_draft(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let failed_query = "长搜索词 Concert live ".repeat(10);
    let (probe, cx) = cx.add_window_view(|window, cx| {
        let mut search = SearchState::default();
        let mut requests = LibraryRequests::default();
        let first = search.begin("Artist A", &mut requests);
        search.complete(first, Ok(SearchResults::default()));
        let failed = search.begin(&failed_query, &mut requests);
        search.complete(failed, Err("Network unavailable ".repeat(20)));
        FeedbackProbe {
            input: cx.new(|cx| InputState::new(window, cx).default_value("draft C")),
            search,
            requests,
            retry: None,
        }
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let retry = cx.debug_bounds("retry-library-search").unwrap();
    let error = cx.debug_bounds("search-failed-query").unwrap();
    let detail = cx.debug_bounds("search-failure-reason").unwrap();
    assert!(error.right() <= retry.left() && detail.right() <= retry.left());
    assert!(retry.size.width > px(30.) && retry.right() <= px(280.));
    assert!(cx.debug_bounds("search-result-query").is_some());
    cx.simulate_click(retry.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("retry-library-search").is_none());
    assert!(cx.debug_bounds("search-loading-query").is_some());
    assert!(cx.debug_bounds("search-result-query").is_some());
    probe.update(cx, |probe, cx| {
        assert_eq!(probe.input.read(cx).value().as_ref(), "draft C");
        assert_eq!(probe.search.loading_query(), Some(failed_query.as_str()));
        let retry = probe.retry.unwrap();
        probe.search.complete(retry, Ok(SearchResults::default()));
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("search-loading-query").is_none());
    assert!(cx.debug_bounds("search-result-query").is_some());
}

#[test]
fn recovery_distinguishes_empty_categories_from_empty_results_and_pending_queries() {
    let mut search = SearchState::default();
    let mut requests = LibraryRequests::default();
    assert_eq!(empty_search_action(&search), None);
    let first = search.begin("a", &mut requests);
    search.complete(
        first,
        Ok(SearchResults {
            songs: vec![Song::default()],
            ..Default::default()
        }),
    );
    assert_eq!(empty_search_action(&search), None);
    search.set_filter(SearchFilter::Albums);
    assert_eq!(empty_search_action(&search), Some(EmptySearchAction::All));
    let next = search.begin("b", &mut requests);
    assert_eq!(empty_search_action(&search), None);
    search.complete(next, Err("network".into()));
    assert_eq!(empty_search_action(&search), None);
    let empty = search.begin("c", &mut requests);
    search.complete(empty, Ok(SearchResults::default()));
    for filter in SearchFilter::ALL {
        search.set_filter(filter);
        assert_eq!(empty_search_action(&search), Some(EmptySearchAction::Edit));
    }
}
