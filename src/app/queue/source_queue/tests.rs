use super::*;
use crate::source::ProviderKind;

fn source(profile: &str) -> SourceId {
    SourceId::new(ProviderKind::Bilibili, profile)
}

fn song(id: &str) -> Song {
    Song {
        id: id.into(),
        ..Default::default()
    }
}

#[test]
fn inactive_additions_preserve_order_origins_and_resume_position() {
    let session = PlaybackSession {
        source: Some(source("account")),
        queue: vec![song("old"), song("same"), song("same")],
        queue_origins: vec![QueueOrigin::Playlist; 3],
        queue_index: Some(1),
        position_secs: 42.5,
        shuffle_played: vec![0, 1, 2],
        shuffle_forward: vec![2],
        ..Default::default()
    };
    let result = edit_stored_queue(
        session,
        &source("account"),
        vec![song("new-1"), song("new-2")],
        SourceQueueEdit::InsertNext,
    )
    .unwrap();
    assert_eq!(
        result
            .queue
            .iter()
            .map(|song| song.id.as_str())
            .collect::<Vec<_>>(),
        ["old", "same", "new-1", "new-2", "same"]
    );
    assert_eq!(result.queue_index, Some(1));
    assert_eq!(result.position_secs, 42.5);
    assert_eq!(result.shuffle_played, [0, 1, 4]);
    assert_eq!(result.shuffle_forward, [4]);
    assert_eq!(
        result.queue_origins,
        [
            QueueOrigin::Playlist,
            QueueOrigin::Playlist,
            QueueOrigin::Manual,
            QueueOrigin::Manual,
            QueueOrigin::Playlist
        ]
    );
    assert!(result
        .queue
        .iter()
        .all(|song| song.source == Some(source("account"))));
}

#[test]
fn repeated_edits_append_to_the_inactive_queue_and_select_a_valid_start() {
    let first = edit_stored_queue(
        PlaybackSession::default(),
        &source("account"),
        vec![song("a"), song("a")],
        SourceQueueEdit::Append(QueueOrigin::Playlist),
    )
    .unwrap();
    let result = edit_stored_queue(
        first,
        &source("account"),
        vec![song("b")],
        SourceQueueEdit::Append(QueueOrigin::Manual),
    )
    .unwrap();
    assert_eq!(
        result
            .queue
            .iter()
            .map(|song| song.id.as_str())
            .collect::<Vec<_>>(),
        ["a", "a", "b"]
    );
    assert_eq!(result.queue_index, Some(0));
    assert_eq!(
        result.queue_origins,
        [
            QueueOrigin::Playlist,
            QueueOrigin::Playlist,
            QueueOrigin::Manual
        ]
    );
}

#[test]
fn foreign_items_in_either_stored_or_new_queue_are_rejected() {
    let foreign = Song {
        source: Some(source("other-account")),
        ..song("a")
    };
    assert!(edit_stored_queue(
        PlaybackSession::default(),
        &source("account"),
        vec![song("local"), foreign.clone()],
        SourceQueueEdit::InsertNext
    )
    .is_none());
    assert!(edit_stored_queue(
        PlaybackSession {
            queue: vec![foreign],
            ..Default::default()
        },
        &source("account"),
        vec![song("local")],
        SourceQueueEdit::Append(QueueOrigin::Manual)
    )
    .is_none());
}

#[test]
fn damaged_stored_indices_do_not_overflow_or_resume_a_new_track_at_an_old_position() {
    let result = edit_stored_queue(
        PlaybackSession {
            queue: vec![song("old")],
            queue_index: Some(usize::MAX),
            position_secs: 42.0,
            shuffle_played: vec![usize::MAX, 0],
            shuffle_forward: vec![usize::MAX],
            ..Default::default()
        },
        &source("account"),
        vec![song("new")],
        SourceQueueEdit::InsertNext,
    )
    .unwrap();
    assert_eq!(result.queue_index, Some(0));
    assert_eq!(result.position_secs, 0.0);
    assert_eq!(result.shuffle_played, [1]);
    assert!(result.shuffle_forward.is_empty());
}

fn sources() -> (Config, SourceId, SourceId) {
    let playing = SourceId::new(ProviderKind::OpenSubsonic, "same");
    let target = SourceId::new(ProviderKind::LocalFolder, "same");
    let config = Config {
        playback_source: Some(playing.clone()),
        active_source: Some(target.clone()),
        servers: vec![ServerProfile {
            id: playing.profile_id.clone(),
            name: "Media server".into(),
            ..Default::default()
        }],
        sources: vec![crate::source::SourceProfile::LocalFolder {
            id: target.profile_id.clone(),
            name: "Laptop".into(),
            roots: vec![],
        }],
        ..Default::default()
    };
    (config, playing, target)
}

#[test]
fn only_foreign_additions_use_the_saved_queue() {
    let (_, playing, target) = sources();
    assert!(!targets_saved_queue(None, &target));
    assert!(!targets_saved_queue(Some(&playing), &playing));
    assert!(targets_saved_queue(Some(&playing), &target));
    assert!(targets_saved_queue(
        Some(&source("account-a")),
        &source("account-b")
    ));
}

#[test]
fn saved_receipts_name_the_target_and_count_only_the_new_occurrences() {
    let (config, _, target) = sources();
    for (edit, count) in [
        (SourceQueueEdit::Append(QueueOrigin::Playlist), 3),
        (SourceQueueEdit::InsertNext, 1),
    ] {
        let session = PlaybackSession {
            source: Some(target.clone()),
            queue: vec![song("one"), song("two")],
            queue_index: Some(0),
            position_secs: 17.0,
            ..Default::default()
        };
        let message = submit_saved_queue(
            &config,
            &target,
            session,
            vec![song("copy"); count],
            edit,
            |owner, saved| {
                assert_eq!(owner, &target);
                assert_eq!(saved.position_secs, 17.0);
                assert_eq!(saved.queue_index, Some(0));
                assert_eq!(saved.queue.len(), 2 + count);
                assert_eq!(saved.queue[1].id, if count == 1 { "copy" } else { "two" });
                Ok(())
            },
        )
        .unwrap();
        assert!(
            message.contains("Laptop") && message.contains(&count.to_string()),
            "{message}"
        );
        assert!(!message.contains("Media server") && !message.contains("%{"));
    }
}

#[test]
fn rejected_saved_queue_never_returns_a_success_message() {
    let (config, playing, target) = sources();
    let edit = SourceQueueEdit::Append(QueueOrigin::Manual);
    let wrong = PlaybackSession {
        source: Some(playing),
        ..Default::default()
    };
    assert!(submit_saved_queue(
        &config,
        &target,
        wrong,
        vec![song("a")],
        edit,
        |_, _| panic!("foreign snapshot must not be submitted")
    )
    .is_err());
    let error = submit_saved_queue(
        &config,
        &target,
        PlaybackSession::default(),
        vec![song("a")],
        edit,
        |_, _| Err("writer stopped".into()),
    )
    .unwrap_err();
    assert!(error.contains("writer stopped"));
}

#[test]
fn mixed_queue_label_does_not_relabel_the_playback_sources_history() {
    let (config, playing, target) = sources();
    let label = |id, mixed, tab| queue_owner_label(&config, id, mixed, tab);
    assert_eq!(label(None, false, QueueDrawerTab::UpNext), None);
    assert_eq!(
        label(Some(&target), false, QueueDrawerTab::UpNext).unwrap(),
        "Laptop"
    );
    assert!(label(Some(&playing), false, QueueDrawerTab::UpNext)
        .unwrap()
        .contains("Media server"));
    assert_eq!(
        label(Some(&playing), true, QueueDrawerTab::UpNext).unwrap(),
        t!("Mixed queue")
    );
    assert_eq!(
        label(Some(&playing), true, QueueDrawerTab::History).unwrap(),
        "Media server"
    );
}
