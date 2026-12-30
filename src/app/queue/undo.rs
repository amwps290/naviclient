//! Short-lived undo state for destructive queue edits and reorders.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use rust_i18n::t;

use super::logic::{history_index_after_insert, ShuffleHistory};
use crate::app::shell::state::AppState;
use crate::models::{PlaybackQueue, QueueEntry, QueueEntryId};
use crate::source::SourceId;

pub(in crate::app) const QUEUE_UNDO_TTL: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum QueueUndoKind {
    Removed(usize),
    ClearedAfter,
    ClearedAll,
    Reordered,
}

impl QueueUndoKind {
    pub(in crate::app) fn label(self) -> String {
        match self {
            Self::Removed(1) => t!("Removed 1 track from queue").to_string(),
            Self::Removed(count) => {
                t!("Removed %{count} tracks from queue", count = count).to_string()
            }
            Self::ClearedAfter => t!("Cleared upcoming tracks").to_string(),
            Self::ClearedAll => t!("Cleared queue").to_string(),
            Self::Reordered => t!("Reordered queue").to_string(),
        }
    }
}

pub(in crate::app) struct QueueUndoEntry {
    pub(in crate::app) source: Option<SourceId>,
    pub(in crate::app) queue: PlaybackQueue,
    pub(in crate::app) queue_index: Option<usize>,
    pub(in crate::app) shuffle_history: ShuffleHistory,
    pub(in crate::app) kind: QueueUndoKind,
    pub(in crate::app) expires_at: Instant,
    follow_live_playback: bool,
    /// True when the edit stopped playback or displaced the currently playing entry.
    pub(in crate::app) displaced_current: bool,
    pub(in crate::app) resume_position: Option<Duration>,
}

pub(in crate::app) struct QueueUndoRecord<'a> {
    pub(in crate::app) source: Option<SourceId>,
    pub(in crate::app) queue: &'a PlaybackQueue,
    pub(in crate::app) queue_index: Option<usize>,
    pub(in crate::app) shuffle_history: &'a ShuffleHistory,
    pub(in crate::app) kind: QueueUndoKind,
    pub(in crate::app) displaced_current: bool,
    pub(in crate::app) resume_position: Option<Duration>,
    pub(in crate::app) now: Instant,
}

#[derive(Default)]
pub(in crate::app) struct QueueUndoState {
    entry: Option<QueueUndoEntry>,
    revision: u64,
}

impl QueueUndoState {
    pub(in crate::app) fn record(&mut self, record: QueueUndoRecord<'_>) {
        self.revision = self.revision.wrapping_add(1);
        self.entry = Some(QueueUndoEntry {
            source: record.source,
            queue: record.queue.clone_with_identities(),
            queue_index: record.queue_index,
            shuffle_history: record.shuffle_history.clone(),
            kind: record.kind,
            expires_at: record.now + QUEUE_UNDO_TTL,
            follow_live_playback: false,
            displaced_current: record.displaced_current,
            resume_position: record.resume_position,
        });
    }

    /// Play-next is relative to an occurrence, not its index after the edit.
    /// Tail appends (including radio/continuation) always stay at the tail.
    pub(super) fn retain_insert(&mut self, after: Option<QueueEntryId>, added: &[QueueEntry]) {
        let Some(entry) = self.entry.as_mut() else {
            return;
        };
        let at = match after {
            Some(id) => {
                let Some(index) = entry.queue.index_of(id) else {
                    self.clear();
                    return;
                };
                index + 1
            }
            None => 0,
        };
        entry.queue.insert_with_identities(at, added);
        let shift = |i| history_index_after_insert(i, at, added.len());
        entry.queue_index = entry.queue_index.map(shift);
        entry.shuffle_history.remap(|i| Some(shift(i)));
    }

    pub(super) fn retain_append(&mut self, added: &[QueueEntry]) {
        if let Some(entry) = self.entry.as_mut() {
            entry.queue.insert_with_identities(entry.queue.len(), added);
        }
    }

    pub(in crate::app) fn follow_live_playback(&mut self) {
        if let Some(entry) = self.entry.as_mut() {
            entry.follow_live_playback = true;
        }
    }

    pub(in crate::app) fn revision(&self) -> u64 {
        self.revision
    }

    pub(in crate::app) fn active(&self, now: Instant) -> Option<&QueueUndoEntry> {
        self.entry.as_ref().filter(|entry| now < entry.expires_at)
    }

    pub(in crate::app) fn take(
        &mut self,
        now: Instant,
        current_source: Option<&SourceId>,
    ) -> Option<QueueUndoEntry> {
        let entry = self.entry.take()?;
        if now >= entry.expires_at || entry.source.as_ref() != current_source {
            return None;
        }
        Some(entry)
    }

    /// Clear expired entries; returns true if a visible banner just expired.
    pub(in crate::app) fn prune(&mut self, now: Instant) -> bool {
        if self
            .entry
            .as_ref()
            .is_some_and(|entry| now >= entry.expires_at)
        {
            self.entry = None;
            return true;
        }
        false
    }

    pub(in crate::app) fn clear(&mut self) {
        self.entry = None;
    }
}

impl AppState {
    pub(super) fn take_queue_undo(
        &mut self,
        now: Instant,
        source: Option<&SourceId>,
    ) -> Option<QueueUndoEntry> {
        let mut entry = self.queue_undo.take(now, source)?;
        if entry.follow_live_playback {
            // A later selection supersedes both the resume point and the old
            // shuffle trail. Map the live trail back into the restored ordering.
            let positions: HashMap<_, _> = entry
                .queue
                .entries()
                .iter()
                .enumerate()
                .map(|(index, item)| (item.id(), index))
                .collect();
            let remap = |index| positions.get(&self.queue.entry_id(index)?).copied();
            entry.queue_index = Some(remap(self.queue_index?)?);
            entry.shuffle_history = self.shuffle_history.clone();
            entry.shuffle_history.remap(remap);
            entry.displaced_current = false;
            entry.resume_position = None;
        }
        Some(entry)
    }
}

/// Target index when moving a queue item directly after the current track.
pub(in crate::app) fn queue_move_to_next_target(
    index: usize,
    current: Option<usize>,
    len: usize,
) -> Option<usize> {
    if index >= len || len <= 1 {
        return None;
    }
    match current {
        Some(current) if current < len => {
            if index == current || index == current + 1 {
                None
            } else if index > current {
                Some(current + 1)
            } else {
                Some(current)
            }
        }
        _ => (index > 0).then_some(0),
    }
}

#[cfg(test)]
mod tests;
