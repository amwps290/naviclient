//! Search input submission, API requests, and result side effects.

use crate::app::prelude::*;

impl AppState {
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
        self.clear_song_multi();
        let query = self.search_input.read(cx).value().trim().to_string();
        if query.is_empty() {
            self.state.search.clear();
            self.state.clear_song_selection_for_scope(SongScope::Search);
            return;
        }
        let Some(api) = self.api.clone() else { return };
        self.state.search.record_query(&query);
        self.config.recent_searches = self.state.search.recent_queries().to_vec();
        if let Err(error) = config::save(&self.config) {
            log::warn!("failed to persist recent searches: {error:#}");
        }
        let request = self.state.search.begin(&mut self.library_requests);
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

    pub(in crate::app) fn clear_recent_searches(&mut self, cx: &mut Context<Self>) {
        self.state.search.clear_recent_queries();
        self.config.recent_searches.clear();
        if let Err(error) = config::save(&self.config) {
            log::warn!("failed to clear persisted recent searches: {error:#}");
        }
        cx.notify();
    }

    pub(in crate::app) fn finish_search(
        &mut self,
        request: LibraryRequest,
        result: Result<SearchResults, String>,
    ) {
        if let Some(Err(error)) = self.state.complete_search(request, result) {
            self.notify_error(error);
        }
    }
}
