//! Search input submission, API requests, and result side effects.

use crate::app::prelude::*;
use crate::source::SourceId;

impl AppState {
    pub(in crate::app) fn clear_library_search(&mut self) {
        self.search.clear();
        self.clear_song_selection_for_scope(SongScope::Search);
    }

    pub(in crate::app) fn set_search_filter(&mut self, filter: SearchFilter) -> bool {
        if !self.search.set_filter(filter) {
            return false;
        }
        if !filter.shows_songs() {
            self.song_selection.clear_scope(SongScope::Search);
        }
        true
    }

    pub(in crate::app) fn complete_search(
        &mut self,
        request: LibraryRequest,
        result: Result<SearchResults, String>,
    ) -> Option<Result<(), String>> {
        let result = self
            .search
            .complete(request, result)?
            .map_err(str::to_string);
        if result.is_ok() {
            self.clear_song_selection_for_scope(SongScope::Search);
        }
        Some(result)
    }
}

impl NavidromeApp {
    pub(in crate::app) fn set_search_filter(
        &mut self,
        filter: SearchFilter,
        cx: &mut Context<Self>,
    ) {
        if self.state.set_search_filter(filter) {
            cx.notify();
        }
    }

    pub(in crate::app) fn submit_search(&mut self, cx: &Context<Self>) {
        let query = self.search_input.read(cx).value().trim().to_owned();
        if query.is_empty() {
            self.state.clear_library_search();
            return;
        }
        self.run_library_search(query);
    }

    pub(super) fn retry_search(&mut self, failed: LibraryRequest) {
        // Retrying B must neither submit nor replace an edited draft C.
        if let Some(query) = self.state.search.retry_query(failed) {
            self.run_library_search(query.to_owned());
        }
    }

    fn run_library_search(&mut self, query: String) {
        let Some(api) = self.api.clone() else { return };
        if self.reset_search_input
            || self.state.view != View::Search
            || self.browsing_bilibili()
            || self.config.active_source.as_ref() != Some(api.id())
            || self.state.search.loading_query() == Some(query.as_str())
        {
            return;
        }
        // Keep the displayed snapshot and selection intact until a newer success.
        if self.config.remember_search(api.id(), &query) {
            self.save_search_history();
        }
        let request = self.state.search.begin(&query, &mut self.library_requests);
        if self.offline_mode_active() {
            let results = self.offline_store.search(api.id(), &query);
            self.finish_search(request, Ok(results));
            return;
        }
        let tx = self.tx.clone();
        self.spawn_future(async move {
            let result = api.search(&query, 120, 80, 60).await.map_err(error_message);
            let _ = tx.send(Msg::Search { request, result });
        });
    }

    pub(super) fn clear_recent_searches(&mut self, owner: &SourceId, cx: &mut Context<Self>) {
        if self.config.active_source.as_ref() == Some(owner)
            && self.config.clear_searches_for(owner)
        {
            self.save_search_history();
            cx.notify();
        }
    }

    fn save_search_history(&mut self) {
        if let Err(error) = config::save(&self.config) {
            self.notify_error(t!(
                "Config save failed: %{error}",
                error = format!("{error:#}")
            ));
        }
    }

    pub(in crate::app) fn finish_search(
        &mut self,
        request: LibraryRequest,
        result: Result<SearchResults, String>,
    ) {
        if let Some(Err(error)) = self.state.complete_search(request, result) {
            // The search page already has a persistent, actionable error.
            if self.state.view != View::Search {
                self.notify_error(error);
            }
        }
    }
}
