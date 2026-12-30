//! Delayed sync outbox for actions performed while offline (scrobbles & favorites).

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::models::{FavoriteKey, FavoriteKind};
use crate::source::SourceId;

const OUTBOX_FILE: &str = "pending-sync.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub(crate) enum PendingSyncOp {
    Scrobble {
        source: SourceId,
        song_id: String,
    },
    SetFavorite {
        source: SourceId,
        kind: SerializableFavoriteKind,
        id: String,
        starred: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SerializableFavoriteKind {
    Artist,
    Album,
    Song,
}

impl From<FavoriteKind> for SerializableFavoriteKind {
    fn from(kind: FavoriteKind) -> Self {
        match kind {
            FavoriteKind::Artist => Self::Artist,
            FavoriteKind::Album => Self::Album,
            FavoriteKind::Song => Self::Song,
        }
    }
}

impl From<SerializableFavoriteKind> for FavoriteKind {
    fn from(kind: SerializableFavoriteKind) -> Self {
        match kind {
            SerializableFavoriteKind::Artist => Self::Artist,
            SerializableFavoriteKind::Album => Self::Album,
            SerializableFavoriteKind::Song => Self::Song,
        }
    }
}

impl PendingSyncOp {
    pub(crate) fn favorite(source: SourceId, key: &FavoriteKey, starred: bool) -> Self {
        Self::SetFavorite {
            source,
            kind: key.kind.into(),
            id: key.id.clone(),
            starred,
        }
    }

    pub(crate) fn favorite_value(&self) -> Option<(FavoriteKey, bool)> {
        match self {
            Self::SetFavorite {
                kind, id, starred, ..
            } => Some((FavoriteKey::new((*kind).into(), id), *starred)),
            Self::Scrobble { .. } => None,
        }
    }

    pub(crate) fn source(&self) -> &SourceId {
        match self {
            Self::Scrobble { source, .. } | Self::SetFavorite { source, .. } => source,
        }
    }
}

// Old files are arrays of bare, internally tagged operations. Keep that layout:
// missing state means a queued operation, and attempts never survive a restart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Delivery {
    #[default]
    Queued,
    Failed,
    Uncertain,
}

#[derive(Debug, Serialize, Deserialize)]
struct Entry {
    #[serde(flatten)]
    op: PendingSyncOp,
    #[serde(default)]
    delivery: Delivery,
    #[serde(skip)]
    flight: Option<Flight>,
}

#[derive(Debug)]
struct Flight {
    token: u64,
    superseded: bool,
}

#[derive(Debug)]
pub(crate) struct SyncRequest {
    token: u64,
    resend_uncertain: bool,
    pub(crate) op: PendingSyncOp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SyncOutcome {
    Confirmed,
    Retryable,
    Uncertain,
}

#[derive(Debug, Default)]
pub(crate) struct SyncStatus {
    pub(crate) pending: usize,
    pub(crate) failed: usize,
    pub(crate) uncertain: usize,
    pub(crate) busy: bool,
}

#[derive(Debug)]
pub(crate) struct OfflineOutbox {
    path: PathBuf,
    entries: Vec<Entry>,
    read_error: Option<String>,
    dirty: bool,
}

impl OfflineOutbox {
    pub(crate) fn open(dir: &Path) -> Self {
        let path = dir.join(OUTBOX_FILE);
        let loaded = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(anyhow::Error::from),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e.into()),
        };
        let (entries, read_error) = match loaded {
            Ok(entries) => (entries, None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        };
        Self {
            path,
            entries,
            read_error,
            dirty: false,
        }
    }

    pub(crate) fn set_dir(&mut self, dir: &Path) {
        if self.path != dir.join(OUTBOX_FILE) {
            *self = Self::open(dir);
        }
    }

    pub(crate) fn read_error(&self) -> Option<&str> {
        self.read_error.as_deref()
    }

    pub(crate) fn dirty(&self) -> bool {
        self.dirty
    }

    pub(crate) fn save_pending(&mut self) -> Result<()> {
        if !self.dirty {
            return Ok(());
        }
        if self.read_error.is_some() {
            // A retry after a read failure must merge the old journal, never
            // overwrite it with just the operations accumulated in memory.
            let mut recovered = Self::open(self.path.parent().expect("outbox directory"));
            if let Some(error) = &recovered.read_error {
                anyhow::bail!("{error}");
            }
            for entry in self.entries.drain(..) {
                recovered.enqueue(entry.op);
            }
            *self = recovered;
        }
        crate::config::write_json_atomic(&self.path, &self.entries, "offline sync outbox")?;
        self.dirty = false;
        Ok(())
    }

    /// A failed write leaves the new intent in memory, marked dirty. Do not send
    /// anything until we can persist it. Retrying or exiting tries to save again.
    pub(crate) fn push(&mut self, op: PendingSyncOp) -> Result<()> {
        self.enqueue(op);
        self.save_pending()
    }

    fn enqueue(&mut self, op: PendingSyncOp) {
        self.dirty = true;
        if let PendingSyncOp::SetFavorite {
            source, kind, id, ..
        } = &op
        {
            if let Some(entry) = self.entries.iter_mut().find(|entry| {
                matches!(
                    &entry.op, PendingSyncOp::SetFavorite { source: s, kind: k, id: i, .. }
                        if s == source && k == kind && i == id
                )
            }) {
                // Keep the old flight as a barrier, even if the user toggles back
                // to the same value. Only its own acknowledgment can release it.
                if let Some(flight) = &mut entry.flight {
                    flight.superseded = true;
                }
                entry.op = op;
                entry.delivery = Delivery::Queued;
                return;
            }
        }
        self.entries.push(Entry {
            op,
            delivery: Delivery::Queued,
            flight: None,
        });
    }

    pub(crate) fn favorite_overrides<'a>(
        &'a self,
        source: &'a SourceId,
    ) -> impl Iterator<Item = (FavoriteKey, bool)> + 'a {
        self.entries
            .iter()
            .filter(move |e| e.op.source() == source)
            .filter_map(|e| e.op.favorite_value())
    }

    pub(crate) fn status(&self, source: &SourceId) -> SyncStatus {
        let mut status = SyncStatus::default();
        for entry in self.entries.iter().filter(|e| e.op.source() == source) {
            if entry.flight.is_some() {
                status.busy = true;
            } else if entry.delivery == Delivery::Uncertain {
                status.uncertain += 1;
                continue;
            } else if entry.delivery == Delivery::Failed {
                status.failed += 1;
            }
            status.pending += 1;
        }
        status
    }

    /// One request per source. Explicit resend only claims one uncertain play,
    /// never silently replays the rest. Persist the uncertainty BEFORE sending:
    /// the server may commit a play even if the client dies before its reply.
    pub(crate) fn begin(
        &mut self,
        source: &SourceId,
        resend_uncertain: bool,
    ) -> Result<Option<SyncRequest>> {
        static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);
        self.save_pending()?;
        if self
            .entries
            .iter()
            .any(|e| e.op.source() == source && e.flight.is_some())
        {
            return Ok(None);
        }
        let Some(index) = self.entries.iter().position(|e| {
            e.op.source() == source && (e.delivery == Delivery::Uncertain) == resend_uncertain
        }) else {
            return Ok(None);
        };
        if matches!(self.entries[index].op, PendingSyncOp::Scrobble { .. }) && !resend_uncertain {
            let previous = self.entries[index].delivery;
            self.entries[index].delivery = Delivery::Uncertain;
            self.dirty = true;
            if let Err(error) = self.save_pending() {
                self.entries[index].delivery = previous;
                return Err(error);
            }
        }
        let token = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
        let entry = &mut self.entries[index];
        entry.flight = Some(Flight {
            token,
            superseded: false,
        });
        Ok(Some(SyncRequest {
            token,
            resend_uncertain,
            op: entry.op.clone(),
        }))
    }

    /// Ignore stale replies (including replies for another cache directory).
    /// Superseded writes release their barrier without consuming the newer intent.
    pub(crate) fn finish(
        &mut self,
        request: &SyncRequest,
        outcome: SyncOutcome,
    ) -> Result<Option<SyncOutcome>> {
        let Some(index) = self.entries.iter().position(|e| {
            e.flight
                .as_ref()
                .is_some_and(|flight| flight.token == request.token)
        }) else {
            return Ok(None);
        };
        let entry = &mut self.entries[index];
        if entry.flight.take().is_some_and(|flight| flight.superseded) {
            return Ok(Some(outcome));
        }
        // Rejection of an explicit resend tells us nothing about the first attempt.
        if request.resend_uncertain && outcome != SyncOutcome::Confirmed {
            return Ok(Some(SyncOutcome::Uncertain));
        }
        match outcome {
            SyncOutcome::Confirmed => {
                self.entries.remove(index);
            }
            SyncOutcome::Retryable => entry.delivery = Delivery::Failed,
            SyncOutcome::Uncertain => return Ok(Some(outcome)), // already durable
        }
        self.dirty = true;
        self.save_pending()?;
        Ok(Some(outcome))
    }
}
