//! Replay one durable operation at a time for the selected source.

use crate::app::prelude::*;
use crate::offline::{PendingSyncOp, SyncOutcome, SyncRequest};
use crate::source::SourceId;

async fn replay(api: &MusicSource, op: &PendingSyncOp) -> SyncOutcome {
    let result = match op {
        PendingSyncOp::Scrobble { song_id, .. } => api.scrobble(song_id, true).await,
        PendingSyncOp::SetFavorite {
            kind, id, starred, ..
        } => {
            api.set_favorite(&FavoriteKey::new((*kind).into(), id), *starred)
                .await
        }
    };
    let Err(error) = result else {
        return SyncOutcome::Confirmed;
    };
    log::warn!("offline sync failed: {error:#}");
    // Star/unstar set a desired state. A scrobble increments a count: do not
    // guess whether a timeout, broken reply or upstream HTTP error committed it.
    if matches!(op, PendingSyncOp::SetFavorite { .. })
        || error.is::<crate::api::SubsonicRejection>()
        || error
            .downcast_ref::<reqwest::Error>()
            .is_some_and(reqwest::Error::is_connect)
    {
        SyncOutcome::Retryable
    } else {
        SyncOutcome::Uncertain
    }
}

impl NavidromeApp {
    pub(in crate::app) fn report_offline_save_error(&mut self, error: anyhow::Error) {
        self.notify_error(t!(
            "Offline sync changes are only in memory. Could not save: %{error}",
            error = format!("{error:#}")
        ));
    }

    pub(in crate::app) fn queue_offline_scrobble(&mut self, source: SourceId, song_id: String) {
        if let Err(error) = self
            .offline_outbox
            .push(PendingSyncOp::Scrobble { source, song_id })
        {
            self.report_offline_save_error(error);
        }
    }

    pub(in crate::app) fn flush_offline_outbox(&mut self) {
        self.start_offline_sync(false);
    }

    pub(in crate::app) fn start_offline_sync(&mut self, resend_uncertain: bool) {
        if self.config.offline_mode {
            return;
        }
        let Some(api) = self.api.as_ref() else { return };
        let request = match self.offline_outbox.begin(api.id(), resend_uncertain) {
            Ok(Some(request)) => request,
            Ok(None) => return,
            Err(error) => return self.report_offline_save_error(error),
        };
        let api = api.clone();
        let tx = self.tx.clone();
        self.spawn_future(async move {
            let outcome = replay(&api, &request.op).await;
            let _ = tx.send(Msg::OfflineSynced { request, outcome });
        });
    }

    pub(in crate::app) fn finish_offline_sync(
        &mut self,
        request: SyncRequest,
        outcome: SyncOutcome,
    ) {
        let outcome = match self.offline_outbox.finish(&request, outcome) {
            Ok(None) => return,
            Err(error) => return self.report_offline_save_error(error),
            Ok(Some(outcome)) => outcome,
        };
        let source = request.op.source();
        if self.api.as_ref().is_none_or(|api| api.id() != source) {
            return;
        }
        match outcome {
            SyncOutcome::Confirmed => {
                if matches!(request.op, PendingSyncOp::SetFavorite { .. }) {
                    self.state.favorites.invalidate_load();
                    if self
                        .offline_outbox
                        .favorite_overrides(source)
                        .next()
                        .is_none()
                    {
                        self.load_favorites();
                    }
                }
                self.flush_offline_outbox();
            }
            SyncOutcome::Retryable => {
                let status = self.offline_outbox.status(source);
                self.notify_warning(t!(
                    "Offline sync paused. %{count} pending. Retry in Playback settings.",
                    count = status.pending
                ));
            }
            SyncOutcome::Uncertain => self.notify_warning(t!(
                "Play count not confirmed. Check Playback settings before resending."
            )),
        }
    }
}

#[cfg(test)]
mod tests;
