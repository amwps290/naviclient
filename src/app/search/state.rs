//! Search results, request lifetime, and session-only display filtering.

use rust_i18n::t;

use crate::app::library::requests::{LibraryLoad, LibraryRequest, LibraryRequests};
use crate::models::SearchResults;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::app) enum SearchFilter {
    #[default]
    All,
    Artists,
    Albums,
    Songs,
}

impl SearchFilter {
    pub(in crate::app) fn shows_songs(self) -> bool {
        matches!(self, Self::All | Self::Songs)
    }

    pub(in crate::app) fn label(self) -> std::borrow::Cow<'static, str> {
        match self {
            Self::All => t!("All"),
            Self::Artists => t!("Artists"),
            Self::Albums => t!("Albums"),
            Self::Songs => t!("Songs"),
        }
    }

    pub(in crate::app) const ALL: [Self; 4] = [Self::All, Self::Artists, Self::Albums, Self::Songs];
}

#[derive(Default)]
pub(in crate::app) struct SearchState {
    load: LibraryLoad,
    // InputState owns the editable draft. A request keeps its submitted text
    // until completion; only the accepted success can replace the result label.
    submitted: Option<(LibraryRequest, String)>,
    results: Option<(String, SearchResults)>,
    filter: SearchFilter,
}

impl SearchState {
    pub(in crate::app) fn results(&self) -> Option<&SearchResults> {
        self.results.as_ref().map(|(_, results)| results)
    }

    pub(in crate::app) fn result_query(&self) -> Option<&str> {
        self.results.as_ref().map(|(query, _)| query.as_str())
    }

    pub(super) fn loading_query(&self) -> Option<&str> {
        self.submitted
            .as_ref()
            .filter(|_| self.loading())
            .map(|(_, q)| q.as_str())
    }

    pub(super) fn failure(&self) -> Option<(LibraryRequest, &str, &str)> {
        let error = self.load.error()?;
        let (request, query) = self.submitted.as_ref()?;
        Some((*request, query, error))
    }

    pub(super) fn retry_query(&self, request: LibraryRequest) -> Option<&str> {
        let (failed, query, _) = self.failure()?;
        (failed == request).then_some(query)
    }

    /// A failed refresh needs the old label even if both queries were identical.
    pub(super) fn result_label(&self, draft: &str) -> Option<&str> {
        let query = self.result_query()?;
        (self.loading() || self.failure().is_some() || query != draft.trim()).then_some(query)
    }

    pub(in crate::app) fn loading(&self) -> bool {
        self.load.loading()
    }

    pub(in crate::app) fn filter(&self) -> SearchFilter {
        self.filter
    }

    pub(in crate::app) fn set_filter(&mut self, filter: SearchFilter) -> bool {
        if self.filter == filter {
            return false;
        }
        self.filter = filter;
        true
    }

    pub(in crate::app) fn clear(&mut self) {
        // Empty input invalidates queued results as well as the displayed data.
        // The selected category persists for this server session.
        self.load = LibraryLoad::default();
        self.submitted = None;
        self.results = None;
    }

    pub(in crate::app) fn begin(
        &mut self,
        query: &str,
        requests: &mut LibraryRequests,
    ) -> LibraryRequest {
        let request = self.load.begin(requests);
        self.submitted = Some((request, query.to_owned()));
        request
    }

    pub(in crate::app) fn complete(
        &mut self,
        request: LibraryRequest,
        result: Result<SearchResults, String>,
    ) -> Option<Result<(), &str>> {
        Some(match self.load.complete(request, result)? {
            Ok(results) => {
                let (_, query) = self.submitted.take()?;
                self.results = Some((query, results));
                Ok(())
            }
            // A failed refresh leaves the last successful results available.
            Err(error) => Err(error),
        })
    }
}

#[cfg(test)]
mod tests;
