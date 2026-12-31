//! Confirmed favorite snapshots and optimistic, request-scoped changes.

use super::requests::{LibraryLoad, LibraryRequest, LibraryRequests};
use crate::app::prelude::*;
use crate::offline::{OfflineOutbox, PendingSyncOp};
use crate::source::SourceId;

// Favorite keys and the optimistic index belong to the browsing source only.
// Never infer a playback owner from a bare song id, even for a delayed click.
fn favorite_write_allowed(browsing: Option<&SourceId>, owner: Option<&SourceId>) -> bool {
    browsing.is_some_and(|id| Some(id) == owner && id.provider.capabilities().favorite_write)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FavoriteChange {
    request: LibraryRequest,
    key: FavoriteKey,
    starred: bool,
}

#[derive(Default)]
pub(in crate::app) struct FavoritesState {
    items: Favorites,
    confirmed_ids: HashSet<FavoriteKey>,
    pending: HashMap<FavoriteKey, FavoriteChange>,
    load: LibraryLoad,
}

impl FavoritesState {
    pub(in crate::app) fn items(&self) -> &Favorites {
        &self.items
    }

    pub(in crate::app) fn total(&self) -> usize {
        self.items.artists.len() + self.items.albums.len() + self.items.songs.len()
    }

    pub(in crate::app) fn loading(&self) -> bool {
        self.load.loading()
    }

    pub(in crate::app) fn failed(&self) -> bool {
        self.load.error().is_some()
    }

    pub(in crate::app) fn is_starred(&self, key: &FavoriteKey) -> bool {
        self.pending
            .get(key)
            .map_or_else(|| self.confirmed_ids.contains(key), |change| change.starred)
    }

    pub(in crate::app) fn is_pending(&self, key: &FavoriteKey) -> bool {
        self.pending.contains_key(key)
    }

    // A server snapshot may predate queued writes, even during reconnect.
    fn apply_queued_favorites(&mut self, outbox: &OfflineOutbox, source: &SourceId) {
        for (key, starred) in outbox.favorite_overrides(source) {
            if starred {
                self.confirmed_ids.insert(key);
            } else {
                self.confirmed_ids.remove(&key);
            }
        }
    }

    pub(in crate::app) fn invalidate_load(&mut self) {
        self.load = LibraryLoad::default();
    }

    pub(in crate::app) fn begin_load(&mut self, requests: &mut LibraryRequests) -> LibraryRequest {
        self.load.begin(requests)
    }

    pub(in crate::app) fn complete_load(
        &mut self,
        request: LibraryRequest,
        result: Result<Favorites, String>,
    ) -> Option<Result<&Favorites, &str>> {
        Some(match self.load.complete(request, result)? {
            Ok(items) => {
                let mut ids = HashSet::new();
                ids.extend(
                    items
                        .artists
                        .iter()
                        .map(|artist| FavoriteKey::new(FavoriteKind::Artist, &artist.id)),
                );
                ids.extend(
                    items
                        .albums
                        .iter()
                        .map(|album| FavoriteKey::new(FavoriteKind::Album, &album.id)),
                );
                ids.extend(
                    items
                        .songs
                        .iter()
                        .map(|song| FavoriteKey::new(FavoriteKind::Song, &song.id)),
                );
                self.items = items;
                self.confirmed_ids = ids;
                Ok(&self.items)
            }
            Err(error) => Err(error),
        })
    }

    pub(in crate::app) fn begin_change(
        &mut self,
        key: FavoriteKey,
        requests: &mut LibraryRequests,
    ) -> Option<FavoriteChange> {
        if self.is_pending(&key) {
            return None;
        }
        let change = FavoriteChange {
            request: requests.next(),
            starred: !self.is_starred(&key),
            key,
        };
        self.pending.insert(change.key.clone(), change.clone());
        Some(change)
    }

    fn complete_change(
        &mut self,
        change: &FavoriteChange,
        result: Result<(), String>,
    ) -> Option<Result<(), String>> {
        if self.pending.get(&change.key) != Some(change) {
            return None;
        }
        self.pending.remove(&change.key);
        if result.is_ok() {
            if change.starred {
                self.confirmed_ids.insert(change.key.clone());
            } else {
                self.confirmed_ids.remove(&change.key);
            }
            // Reads started before acknowledgment can contain the old value.
            // The caller starts a fresh read after each successful change.
            self.invalidate_load();
        }
        // Failed changes expose the latest confirmed snapshot; they never
        // blindly invert an optimistic value copied into the server index.
        Some(result)
    }
}

impl AppState {
    fn favoritable_song(&self, browsing: Option<&SourceId>) -> Option<&Song> {
        self.now_playing.as_ref().filter(|song| {
            song.bilibili_part.is_none() && favorite_write_allowed(browsing, song.source.as_ref())
        })
    }
}

impl NavidromeApp {
    pub(in crate::app) fn load_favorites(&mut self) {
        let Some(api) = self
            .api
            .clone()
            .filter(|api| api.capabilities().favorite_read)
        else {
            return;
        };
        let offline = self.offline_mode_for_source(api.id());
        let favorites = &mut self.state.favorites;
        favorites.apply_queued_favorites(&self.offline_outbox, api.id());
        if offline {
            // Invalidate late online snapshots. Only pinned metadata is available offline.
            favorites.invalidate_load();
            if self.state.view == View::Favorites
                || (self.state.view == View::NowPlaying
                    && self.state.view_before_now_playing == View::Favorites)
            {
                favorites.items = Favorites {
                    songs: self
                        .offline_store
                        .songs_for_source(api.id())
                        .into_iter()
                        .filter(|s| {
                            favorites.is_starred(&FavoriteKey::new(FavoriteKind::Song, &s.id))
                        })
                        .collect(),
                    albums: self
                        .offline_store
                        .albums(api.id(), self.state.albums_sort)
                        .into_iter()
                        .filter(|a| {
                            favorites.is_starred(&FavoriteKey::new(FavoriteKind::Album, &a.id))
                        })
                        .collect(),
                    artists: self
                        .offline_store
                        .artists(api.id())
                        .into_iter()
                        .filter(|a| {
                            favorites.is_starred(&FavoriteKey::new(FavoriteKind::Artist, &a.id))
                        })
                        .collect(),
                };
                self.state
                    .clear_song_selection_for_scope(SongScope::Favorites);
            }
            return;
        }
        let request = self.state.favorites.begin_load(&mut self.library_requests);
        let tx = self.tx.clone();
        self.spawn_future(async move {
            let result = api.favorites().await.map_err(error_message);
            let _ = tx.send(Msg::Favorites { request, result });
        });
    }

    pub(in crate::app) fn favoritable_now_playing(&self) -> Option<&Song> {
        self.state
            .favoritable_song(self.api.as_ref().map(MusicSource::id))
    }

    pub(in crate::app) fn toggle_favorite(&mut self, owner: Option<&SourceId>, key: FavoriteKey) {
        let Some(api) = self
            .api
            .as_ref()
            .filter(|api| favorite_write_allowed(Some(api.id()), owner))
            .cloned()
        else {
            return;
        };
        let Some(change) = self
            .state
            .favorites
            .begin_change(key, &mut self.library_requests)
        else {
            return;
        };
        if change.starred {
            self.favorite_pop_revision = self.favorite_pop_revision.wrapping_add(1);
            self.recent_favorite_pop = Some((
                change.key.clone(),
                std::time::Instant::now(),
                self.favorite_pop_revision,
            ));
        }
        let offline = self.offline_mode_for_source(api.id());
        // Don't let a new online click race a replay for the same key.
        if offline
            || self
                .offline_outbox
                .favorite_overrides(api.id())
                .any(|(key, _)| key == change.key)
        {
            let op = PendingSyncOp::favorite(api.id().clone(), &change.key, change.starred);
            let saved = self.offline_outbox.push(op);
            self.state.favorites.complete_change(&change, Ok(()));
            if offline && self.state.view == View::Favorites {
                self.load_favorites();
            }
            match saved {
                Err(error) => self.report_offline_save_error(error),
                Ok(()) if !offline => self.flush_offline_outbox(),
                Ok(()) => {}
            }
            return;
        }
        let tx = self.tx.clone();
        self.spawn_future(async move {
            let result = api
                .set_favorite(&change.key, change.starred)
                .await
                .map_err(error_message);
            let _ = tx.send(Msg::FavoriteChanged { change, result });
        });
    }

    pub(in crate::app) fn finish_favorites(
        &mut self,
        request: LibraryRequest,
        result: Result<Favorites, String>,
    ) {
        let Some(result) = self.state.favorites.complete_load(request, result) else {
            return;
        };
        match result {
            Ok(favorites) => {
                let covers = favorites
                    .albums
                    .iter()
                    .filter_map(|album| album.cover_art.clone())
                    .chain(
                        favorites
                            .artists
                            .iter()
                            .filter_map(|artist| artist.cover_art.clone()),
                    )
                    .chain(
                        favorites
                            .songs
                            .iter()
                            .filter_map(|song| song.cover_art.clone()),
                    )
                    .collect();
                if let Some(api) = &self.api {
                    self.state
                        .favorites
                        .apply_queued_favorites(&self.offline_outbox, api.id());
                }
                self.state
                    .clear_song_selection_for_scope(SongScope::Favorites);
                self.preload_covers(covers);
            }
            Err(error) => {
                let error = error.to_string();
                self.notify_error(error);
            }
        }
    }

    pub(in crate::app) fn finish_favorite_change(
        &mut self,
        change: FavoriteChange,
        result: Result<(), String>,
    ) {
        let Some(result) = self.state.favorites.complete_change(&change, result) else {
            return;
        };
        match result {
            Ok(()) => self.load_favorites(),
            Err(error) => {
                let action = if change.starred {
                    t!("add")
                } else {
                    t!("remove")
                };
                self.notify_error(t!(
                    "Failed to %{action} favorite: %{error}",
                    action = action,
                    error = error
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests;
