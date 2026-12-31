//! Queues edited from another browsing source remain under that source's owner.

use crate::app::prelude::*;
use crate::source::SourceId;

#[derive(Clone, Copy)]
pub(in crate::app) enum SourceQueueEdit {
    Append(QueueOrigin),
    InsertNext,
}

/// Menu previews and the actual edit use the same rule. No playback owner
/// means that the first addition establishes the live queue, not a saved one.
fn targets_saved_queue(playing: Option<&SourceId>, target: &SourceId) -> bool {
    playing.is_some_and(|owner| owner != target)
}

pub(super) fn queue_owner_label(
    config: &Config,
    owner: Option<&SourceId>,
    mixed: bool,
    tab: QueueDrawerTab,
) -> Option<String> {
    if mixed && tab == QueueDrawerTab::UpNext {
        return Some(t!("Mixed queue").into_owned());
    }
    let owner = owner?;
    let name = config.source_label(owner);
    if tab == QueueDrawerTab::UpNext && config.active_source.as_ref() != Some(owner) {
        Some(t!("Current queue: %{source}", source = name).into_owned())
    } else {
        Some(name)
    }
}

fn saved_queue_message(edit: SourceQueueEdit, source: &str, count: usize) -> String {
    let tracks = if count == 1 {
        t!("1 track")
    } else {
        t!("%{count} tracks", count = count)
    };
    match edit {
        SourceQueueEdit::Append(_) => t!(
            "Added %{tracks} to the “%{source}” queue. Current queue unchanged.",
            tracks = tracks,
            source = source
        ),
        SourceQueueEdit::InsertNext => t!(
            "Queued %{tracks} next in “%{source}”. Current queue unchanged.",
            tracks = tracks,
            source = source
        ),
    }
    .into_owned()
}

pub(in crate::app) fn edit_stored_queue(
    mut session: PlaybackSession,
    source: &SourceId,
    mut songs: Vec<Song>,
    edit: SourceQueueEdit,
) -> Option<PlaybackSession> {
    if session.source.as_ref().is_some_and(|owner| owner != source) {
        return None;
    }
    if songs.iter().any(|song| !song.belongs_to(source)) {
        return None;
    }
    for song in &mut songs {
        song.source = Some(source.clone());
    }
    let mut queue = PlaybackQueue::from_snapshot(session.queue, session.queue_origins);
    if !queue.bind_source(source) {
        return None;
    }
    let index = session.queue_index.filter(|index| *index < queue.len());
    if index.is_none() {
        session.position_secs = 0.0;
    }
    session.shuffle_played.retain(|index| *index < queue.len());
    session.shuffle_forward.retain(|index| *index < queue.len());
    match edit {
        SourceQueueEdit::Append(origin) => {
            queue.insert(queue.len(), songs, origin);
        }
        SourceQueueEdit::InsertNext => {
            let at = index.map_or(0, |index| index + 1);
            let count = songs.len();
            queue.insert(at, songs, QueueOrigin::Manual);
            for index in session
                .shuffle_played
                .iter_mut()
                .chain(session.shuffle_forward.iter_mut())
            {
                if *index >= at {
                    *index += count;
                }
            }
        }
    }
    let (songs, origins) = queue.snapshot();
    session.source = Some(source.clone());
    session.queue = songs;
    session.queue_origins = origins;
    session.queue_index = index.or_else(|| (!session.queue.is_empty()).then_some(0));
    Some(session)
}

// The saved-queue path owns only the inactive snapshot. It cannot cancel a
// preload or change the current transport, and only reports accepted writes.
fn submit_saved_queue(
    config: &Config,
    source: &SourceId,
    session: PlaybackSession,
    songs: Vec<Song>,
    edit: SourceQueueEdit,
    submit: impl FnOnce(&SourceId, PlaybackSession) -> Result<(), String>,
) -> Result<String, String> {
    let count = songs.len();
    let updated = edit_stored_queue(session, source, songs, edit).ok_or_else(|| {
        t!("The saved queue contains tracks from another source. No tracks were added.")
            .into_owned()
    })?;
    submit(source, updated)
        .map_err(|error| t!("Config save failed: %{error}", error = error).into_owned())?;
    Ok(saved_queue_message(
        edit,
        &config.source_label(source),
        count,
    ))
}

impl NavidromeApp {
    /// Unqualified library entries use the browsing source, just as source_for_song does.
    pub(in crate::app) fn saved_queue_label(&self, owner: Option<&SourceId>) -> Option<String> {
        let owner = owner.or_else(|| self.api.as_ref().map(MusicSource::id))?;
        targets_saved_queue(self.playback_source.as_ref().map(MusicSource::id), owner)
            .then(|| self.config.source_label(owner))
    }

    pub(in crate::app) fn queue_action_labels(
        &self,
        owner: Option<&SourceId>,
    ) -> (SharedString, SharedString) {
        match self.saved_queue_label(owner) {
            Some(source) => (
                t!("Play next in “%{source}”", source = source).into(),
                t!("Add to the “%{source}” queue", source = source).into(),
            ),
            None => (t!("Play next").into(), t!("Add to queue").into()),
        }
    }

    /// Return bound songs for the current queue, or persist the edit to the
    /// inactive source's session without touching current audio or preloading.
    pub(in crate::app) fn route_queue_edit(
        &mut self,
        mut songs: Vec<Song>,
        edit: SourceQueueEdit,
    ) -> Option<Vec<Song>> {
        let song = songs.first()?;
        if self
            .track_issue(song, self.song_offline_status(song))
            .is_some()
        {
            self.notify_error(t!(
                "Cannot edit the queue. The track’s source is unavailable."
            ));
            return None;
        }
        // An inactive but configured owner can still receive an edit in its
        // own saved queue. Resolve the client only on the explicit action.
        let Some(api) = self.source_for_song(song).cloned().or_else(|| {
            song.source
                .as_ref()
                .and_then(|id| self.available_source(id))
        }) else {
            self.notify_error(t!(
                "Cannot edit the queue. The track’s source is unavailable."
            ));
            return None;
        };
        let source = api.id().clone();
        if songs.iter().any(|song| !song.belongs_to(&source)) {
            self.notify_error(t!(
                "Select tracks from a single source for this queue action."
            ));
            return None;
        }
        if !targets_saved_queue(self.playback_source.as_ref().map(MusicSource::id), &source) {
            for song in &mut songs {
                song.source = Some(source.clone());
            }
            if self.playback_source.is_none() {
                self.playback_source = Some(api);
                self.load_playback_source_cache();
            }
            return Some(songs);
        }
        let session = self
            .server_cache_writer
            .pending_source_session(&source)
            .filter(|session| session.matches_source(&source, Some(api.base_url())))
            .or_else(|| config::load_source_session(&source, Some(api.base_url())))
            .unwrap_or_else(|| PlaybackSession {
                source: Some(source.clone()),
                server_url: api.base_url().to_string(),
                playback_modes: self.config.playback_modes,
                ..Default::default()
            });
        match submit_saved_queue(
            &self.config,
            &source,
            session,
            songs,
            edit,
            |owner, snapshot| self.server_cache_writer.submit_source(owner, snapshot),
        ) {
            Ok(message) => self.notify_success(message),
            Err(error) => self.notify_error(error),
        }
        None
    }
}

#[cfg(test)]
mod tests;
