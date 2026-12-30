use super::*;
use crate::models::{QueueEntry, QueueOrigin, Song};
use crate::source::ProviderKind;

fn sample_queue() -> PlaybackQueue {
    PlaybackQueue::from_snapshot(
        ["a", "b", "c", "d"]
            .into_iter()
            .map(|id| Song {
                id: id.into(),
                ..Default::default()
            })
            .collect(),
        vec![
            QueueOrigin::Manual,
            QueueOrigin::DailyMix,
            QueueOrigin::Playlist,
            QueueOrigin::SongRadio,
        ],
    )
}

#[test]
fn undo_preserves_entry_identities_and_expires_after_ttl() {
    let source = SourceId::new(ProviderKind::OpenSubsonic, "srv-1");
    let queue = sample_queue();
    let expected_ids: Vec<_> = queue.entries().iter().map(QueueEntry::id).collect();
    let history = ShuffleHistory::restore(vec![0, 2], vec![3]);
    let start = Instant::now();

    let mut undo = QueueUndoState::default();
    undo.record(QueueUndoRecord {
        source: Some(source.clone()),
        queue: &queue,
        queue_index: Some(1),
        shuffle_history: &history,
        kind: QueueUndoKind::ClearedAll,
        displaced_current: true,
        resume_position: Some(Duration::from_secs(42)),
        now: start,
    });

    assert!(undo.active(start + Duration::from_secs(7)).is_some());
    assert!(!undo.prune(start + Duration::from_secs(7)));

    let taken = undo
        .take(start + Duration::from_secs(2), Some(&source))
        .expect("undo should be available before expiry");
    let restored_ids: Vec<_> = taken.queue.entries().iter().map(QueueEntry::id).collect();
    assert_eq!(restored_ids, expected_ids);
    assert_eq!(taken.queue_index, Some(1));
    assert_eq!(taken.shuffle_history.snapshot(), (vec![0, 2], vec![3]));
    assert!(taken.displaced_current);
    assert_eq!(taken.resume_position, Some(Duration::from_secs(42)));
    assert!(undo.active(start + Duration::from_secs(2)).is_none());
}

#[test]
fn undo_rejects_expired_or_other_source_snapshots() {
    let source_a = SourceId::new(ProviderKind::OpenSubsonic, "a");
    let source_b = SourceId::new(ProviderKind::OpenSubsonic, "b");
    let queue = sample_queue();
    let history = ShuffleHistory::default();
    let start = Instant::now();

    let mut undo = QueueUndoState::default();
    undo.record(QueueUndoRecord {
        source: Some(source_a.clone()),
        queue: &queue,
        queue_index: Some(0),
        shuffle_history: &history,
        kind: QueueUndoKind::Removed(1),
        displaced_current: false,
        resume_position: None,
        now: start,
    });
    assert!(undo
        .take(start + Duration::from_secs(1), Some(&source_b))
        .is_none());

    undo.record(QueueUndoRecord {
        source: Some(source_a.clone()),
        queue: &queue,
        queue_index: Some(0),
        shuffle_history: &history,
        kind: QueueUndoKind::Removed(1),
        displaced_current: false,
        resume_position: None,
        now: start,
    });
    assert!(undo.prune(start + QUEUE_UNDO_TTL));
    assert!(undo.active(start + QUEUE_UNDO_TTL).is_none());
    assert!(undo.take(start + QUEUE_UNDO_TTL, Some(&source_a)).is_none());
}

#[test]
fn move_to_next_target_handles_before_after_and_no_current() {
    // Queue: [0, 1, 2, 3], current = 1 -> next slot is right after index 1.
    assert_eq!(queue_move_to_next_target(0, Some(1), 4), Some(1));
    assert_eq!(queue_move_to_next_target(1, Some(1), 4), None);
    assert_eq!(queue_move_to_next_target(2, Some(1), 4), None);
    assert_eq!(queue_move_to_next_target(3, Some(1), 4), Some(2));

    // When current is the last track (index 3), moving index 0 puts it after index 3 (now index 2 -> target 3).
    assert_eq!(queue_move_to_next_target(0, Some(3), 4), Some(3));
    assert_eq!(queue_move_to_next_target(2, Some(3), 4), Some(3));
    assert_eq!(queue_move_to_next_target(3, Some(3), 4), None);

    // Without a current track, move to front.
    assert_eq!(queue_move_to_next_target(0, None, 4), None);
    assert_eq!(queue_move_to_next_target(2, None, 4), Some(0));

    // Out of bounds / single item.
    assert_eq!(queue_move_to_next_target(0, Some(0), 1), None);
    assert_eq!(queue_move_to_next_target(4, Some(0), 4), None);
}

fn record(state: &mut AppState, kind: QueueUndoKind, displaced: bool, now: Instant) {
    state.queue_undo.record(QueueUndoRecord {
        source: None,
        queue: &state.queue,
        queue_index: state.queue_index,
        shuffle_history: &state.shuffle_history,
        kind,
        displaced_current: displaced,
        resume_position: displaced.then_some(Duration::from_secs(42)),
        now,
    });
}

fn select(state: &mut AppState, index: usize) {
    use crate::app::playback::{occurrence::Selection, start::select_state};
    use crate::models::TranscodingQuality;
    let song = state.queue.song(index).unwrap().clone();
    select_state(
        state,
        index,
        &song,
        TranscodingQuality::Original,
        Selection::New,
    );
}

#[test]
fn undo_removal_keeps_later_play_next_blocks_and_appends_with_their_identities() {
    let now = Instant::now();
    let mut state = AppState {
        queue: sample_queue(),
        ..Default::default()
    };
    select(&mut state, 0);
    state.shuffle_history = ShuffleHistory::restore(vec![0, 2], vec![3]);
    let removed = state.queue.entry_id(1);
    record(&mut state, QueueUndoKind::Removed(1), false, now);
    state.edit_queue().remove(1);
    let copy = state.queue.song(0).unwrap().clone();
    state
        .edit_queue()
        .append(vec![copy.clone()], QueueOrigin::AutoContinue);
    state.edit_queue().insert_next(vec![copy.clone(), copy]);
    let restored = state.take_queue_undo(now, None).unwrap();
    assert_eq!(
        restored.queue.song_ids(),
        ["a", "a", "a", "b", "c", "d", "a"]
    );
    assert_eq!(restored.queue.entry_id(3), removed);
    for (before, after) in [0, 1, 2, 4, 5, 6].into_iter().enumerate() {
        assert_eq!(state.queue.entry_id(before), restored.queue.entry_id(after));
        assert_eq!(state.queue.origin(before), restored.queue.origin(after));
    }
    assert_eq!(restored.shuffle_history.snapshot(), (vec![0, 4], vec![5]));
}

#[test]
fn undo_after_skipping_tracks_the_exact_duplicate_and_live_shuffle_history() {
    let now = Instant::now();
    let mut state = AppState {
        queue: sample_queue(),
        ..Default::default()
    };
    select(&mut state, 1);
    record(&mut state, QueueUndoKind::Removed(1), true, now);
    state.edit_queue().remove(1);
    select(&mut state, 1); // Automatic replacement for the displaced b.
    let copy = state.queue.song(1).unwrap().clone();
    state.edit_queue().append(vec![copy], QueueOrigin::Manual);
    select(&mut state, 3); // A subsequent skip to a new occurrence of c.
    state.shuffle_history = ShuffleHistory::restore(vec![0, 1, 3], vec![2, 1]);
    let restored = state.take_queue_undo(now, None).unwrap();
    assert_eq!(restored.queue_index, Some(4));
    assert_eq!(restored.queue.entry_id(4), state.queue.entry_id(3));
    assert_eq!(
        restored.shuffle_history.snapshot(),
        (vec![0, 2, 4], vec![3, 2])
    );
    assert!(!restored.displaced_current);
    assert_eq!(restored.resume_position, None);
}

#[test]
fn automatic_replacement_alone_still_restores_removed_song_paused_at_old_position() {
    let now = Instant::now();
    let mut state = AppState {
        queue: sample_queue(),
        ..Default::default()
    };
    select(&mut state, 1);
    record(&mut state, QueueUndoKind::Removed(1), true, now);
    state.edit_queue().remove(1);
    select(&mut state, 1);
    let restored = state.take_queue_undo(now, None).unwrap();
    assert!(restored.displaced_current);
    assert_eq!(restored.resume_position, Some(Duration::from_secs(42)));
    assert_eq!(
        restored
            .queue
            .song(restored.queue_index.unwrap())
            .unwrap()
            .id,
        "b"
    );
}

#[test]
fn undo_clear_after_starting_new_music_does_not_stop_the_new_track() {
    let now = Instant::now();
    let mut state = AppState {
        queue: sample_queue(),
        ..Default::default()
    };
    select(&mut state, 0);
    record(&mut state, QueueUndoKind::ClearedAll, true, now);
    state.edit_queue().clear();
    state.now_playing = None;
    state
        .edit_queue()
        .append(vec![Song::default()], QueueOrigin::Manual);
    select(&mut state, 0);
    let restored = state.take_queue_undo(now, None).unwrap();
    assert!(!restored.displaced_current);
    assert_eq!(restored.queue_index, Some(4));
    assert_eq!(restored.queue.entry_id(4), state.queue.entry_id(0));
}
