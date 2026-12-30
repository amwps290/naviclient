use std::fs;

use super::store::OfflineEntry;
use super::*;
use crate::models::{AlbumSort, FavoriteKey, FavoriteKind, Playlist, Song, TranscodingQuality};
use crate::source::{MediaKey, ProviderKind, SourceId};

fn sample_song(source: &SourceId, id: &str, title: &str, album: &str, artist: &str) -> Song {
    Song {
        source: Some(source.clone()),
        id: id.into(),
        title: title.into(),
        album: album.into(),
        album_id: Some(format!("alb-{album}")),
        artist: artist.into(),
        artist_id: Some(format!("art-{artist}")),
        genre: Some("Ambient".into()),
        track: Some(1),
        duration: Some(180),
        suffix: Some("flac".into()),
        ..Default::default()
    }
}

#[test]
fn offline_store_persists_queries_and_removes_protected_tracks() {
    let dir = tempfile::tempdir().unwrap();
    let offline_dir = dir.path().join("offline");
    fs::create_dir_all(&offline_dir).unwrap();

    let source = SourceId::new(ProviderKind::OpenSubsonic, "srv-1");
    let song_a = sample_song(&source, "s1", "Dawn", "Horizons", "Aether");
    let song_b = sample_song(&source, "s2", "Dusk", "Horizons", "Aether");
    let media_a = MediaKey::new(source.clone(), "s1");
    let media_b = MediaKey::new(source.clone(), "s2");

    let file_a = format!("{}.flac", media_a.cache_key());
    let file_b = format!("{}.flac", media_b.cache_key());
    fs::write(offline_dir.join(&file_a), vec![1u8; 2048]).unwrap();
    fs::write(offline_dir.join(&file_b), vec![2u8; 4096]).unwrap();

    let mut store = OfflineStore::open(offline_dir.clone());
    assert!(store.mark_downloading(media_a.clone()));
    assert_eq!(store.status(&media_a), OfflineTrackStatus::Downloading);
    store
        .finish_download(
            &media_a,
            Some(OfflineEntry {
                media: media_a.clone(),
                song: song_a.clone(),
                file_name: file_a.clone(),
                quality: TranscodingQuality::Original,
                bytes: 2048,
                pinned_at: 100,
            }),
        )
        .unwrap();
    store
        .finish_download(
            &media_b,
            Some(OfflineEntry {
                media: media_b.clone(),
                song: song_b.clone(),
                file_name: file_b.clone(),
                quality: TranscodingQuality::Original,
                bytes: 4096,
                pinned_at: 200,
            }),
        )
        .unwrap();
    store
        .record_playlist_snapshot(
            source.clone(),
            Playlist {
                id: "pl-1".into(),
                name: "Evening Mix".into(),
                ..Default::default()
            },
            &[song_a.clone(), song_b.clone()],
        )
        .unwrap();

    // Reload from disk and verify offline browse/search/playlist queries.
    let mut reloaded = OfflineStore::open(offline_dir.clone());
    assert_eq!(reloaded.status(&media_a), OfflineTrackStatus::Ready);
    assert!(reloaded.audio_path(&media_a).is_some());
    let stats = reloaded.stats(Some(&source));
    assert_eq!(stats.track_count, 2);
    assert_eq!(stats.total_bytes, 6144);
    assert_eq!(reloaded.artists(&source).len(), 1);
    assert_eq!(reloaded.albums(&source, AlbumSort::NewestAdded).len(), 1);
    assert_eq!(reloaded.album_songs(&source, "alb-Horizons").len(), 2);
    assert_eq!(reloaded.genres(&source).len(), 1);
    assert_eq!(reloaded.playlists(&source).len(), 1);
    assert_eq!(reloaded.playlist_songs(&source, "pl-1").len(), 2);

    let search = reloaded.search(&source, "dusk");
    assert_eq!(search.songs.len(), 1);
    assert_eq!(search.songs[0].id, "s2");

    // Removing a track deletes its file on disk.
    assert!(reloaded.remove_track(&media_a).unwrap());
    assert!(!offline_dir.join(&file_a).exists());
    assert_eq!(reloaded.stats(None).track_count, 1);

    // Clear all removes everything.
    let (removed_count, removed_bytes) = reloaded.clear_all().unwrap();
    assert_eq!(removed_count, 1);
    assert_eq!(removed_bytes, 4096);
    assert!(!offline_dir.join(&file_b).exists());
}

#[test]
fn offline_outbox_coalesces_favorite_toggles_and_acknowledges_per_source() {
    let dir = tempfile::tempdir().unwrap();
    let src_a = SourceId::new(ProviderKind::OpenSubsonic, "a");
    let src_b = SourceId::new(ProviderKind::OpenSubsonic, "b");
    let key = FavoriteKey::new(FavoriteKind::Song, "song-1");

    let mut outbox = OfflineOutbox::open(dir.path());
    outbox
        .push(PendingSyncOp::favorite(src_a.clone(), &key, true))
        .unwrap();
    outbox
        .push(PendingSyncOp::favorite(src_a.clone(), &key, false))
        .unwrap();
    outbox
        .push(PendingSyncOp::Scrobble {
            source: src_b.clone(),
            song_id: "song-2".into(),
        })
        .unwrap();

    let mut reloaded = OfflineOutbox::open(dir.path());
    assert_eq!(reloaded.status(&src_a).pending, 1);
    assert_eq!(reloaded.status(&src_b).pending, 1);
    let a = reloaded.begin(&src_a, false).unwrap().unwrap();
    assert!(matches!(
        a.op,
        PendingSyncOp::SetFavorite { starred: false, .. }
    ));
    assert!(reloaded.begin(&src_a, false).unwrap().is_none());
    assert_eq!(OfflineOutbox::open(dir.path()).status(&src_a).pending, 1);
    assert!(reloaded
        .finish(&a, SyncOutcome::Confirmed)
        .unwrap()
        .is_some());
    let after = OfflineOutbox::open(dir.path());
    assert_eq!(after.status(&src_a).pending, 0);
    assert_eq!(after.status(&src_b).pending, 1);
}

fn play(source: &SourceId) -> PendingSyncOp {
    PendingSyncOp::Scrobble {
        source: source.clone(),
        song_id: "same-song".into(),
    }
}

#[test]
fn interrupted_legacy_play_stays_uncertain_while_the_next_occurrence_can_sync() {
    let dir = tempfile::tempdir().unwrap();
    let source = SourceId::new(ProviderKind::OpenSubsonic, "a");
    let legacy = vec![play(&source), play(&source)];
    fs::write(
        dir.path().join("pending-sync.json"),
        serde_json::to_vec(&legacy).unwrap(),
    )
    .unwrap();
    let mut outbox = OfflineOutbox::open(dir.path());
    let first = outbox.begin(&source, false).unwrap().unwrap();
    assert!(outbox.status(&source).busy);
    assert!(outbox.begin(&source, true).unwrap().is_none());
    // Simulate exiting after the server accepted a submission but before receiving its reply.
    let mut restored = OfflineOutbox::open(dir.path());
    assert_eq!(restored.status(&source).uncertain, 1);
    assert_eq!(restored.status(&source).pending, 1);
    let second = restored.begin(&source, false).unwrap().unwrap();
    assert!(restored
        .finish(&first, SyncOutcome::Confirmed)
        .unwrap()
        .is_none());
    assert!(restored
        .finish(&second, SyncOutcome::Confirmed)
        .unwrap()
        .is_some());
    assert!(restored.begin(&source, false).unwrap().is_none());
    let explicit = restored.begin(&source, true).unwrap().unwrap();
    assert!(restored
        .finish(&explicit, SyncOutcome::Uncertain)
        .unwrap()
        .is_some());
    assert!(restored.begin(&source, false).unwrap().is_none());
    assert_eq!(restored.status(&source).uncertain, 1);
    let rejected = restored.begin(&source, true).unwrap().unwrap();
    assert_eq!(
        restored.finish(&rejected, SyncOutcome::Retryable).unwrap(),
        Some(SyncOutcome::Uncertain)
    );
    assert!(restored.begin(&source, false).unwrap().is_none());
    let explicit = restored.begin(&source, true).unwrap().unwrap();
    assert!(restored
        .finish(&explicit, SyncOutcome::Confirmed)
        .unwrap()
        .is_some());
    assert_eq!(OfflineOutbox::open(dir.path()).status(&source).uncertain, 0);
}

#[test]
fn replacing_an_inflight_favorite_never_confirms_a_newer_intent() {
    let dir = tempfile::tempdir().unwrap();
    let source = SourceId::new(ProviderKind::OpenSubsonic, "a");
    let key = FavoriteKey::new(FavoriteKind::Song, "song");
    let favorite = |value| PendingSyncOp::favorite(source.clone(), &key, value);
    for replace in [vec![false], vec![false, true]] {
        let mut outbox = OfflineOutbox::open(dir.path());
        outbox.push(favorite(true)).unwrap();
        let old = outbox.begin(&source, false).unwrap().unwrap();
        for &value in &replace {
            outbox.push(favorite(value)).unwrap();
        }
        assert!(outbox.begin(&source, false).unwrap().is_none());
        assert!(outbox
            .finish(&old, SyncOutcome::Confirmed)
            .unwrap()
            .is_some());
        let mut restored = OfflineOutbox::open(dir.path());
        let latest = restored.begin(&source, false).unwrap().unwrap();
        assert_eq!(latest.op, favorite(*replace.last().unwrap()));
        assert!(restored
            .finish(&old, SyncOutcome::Confirmed)
            .unwrap()
            .is_none());
        assert!(restored.status(&source).busy);
        assert!(restored
            .finish(&latest, SyncOutcome::Confirmed)
            .unwrap()
            .is_some());
        assert!(restored.begin(&source, false).unwrap().is_none());
    }
}

#[test]
fn retry_after_rejection_keeps_other_sources_and_stale_attempts_separate() {
    let dir = tempfile::tempdir().unwrap();
    let a = SourceId::new(ProviderKind::OpenSubsonic, "a");
    let b = SourceId::new(ProviderKind::OpenSubsonic, "b");
    let mut outbox = OfflineOutbox::open(dir.path());
    outbox.push(play(&a)).unwrap();
    outbox.push(play(&b)).unwrap();
    let first = outbox.begin(&a, false).unwrap().unwrap();
    let other = outbox.begin(&b, false).unwrap().unwrap();
    outbox.finish(&other, SyncOutcome::Confirmed).unwrap();
    outbox.finish(&first, SyncOutcome::Retryable).unwrap();
    let mut outbox = OfflineOutbox::open(dir.path());
    assert_eq!(outbox.status(&a).failed, 1);
    assert_eq!(outbox.status(&b).pending, 0);
    let retry = outbox.begin(&a, false).unwrap().unwrap();
    assert!(outbox
        .finish(&first, SyncOutcome::Confirmed)
        .unwrap()
        .is_none());
    assert!(outbox
        .finish(&retry, SyncOutcome::Confirmed)
        .unwrap()
        .is_some());
    assert!(outbox.begin(&a, false).unwrap().is_none());
}

#[test]
fn save_failure_keeps_pending_changes_and_prevents_unjournaled_sends() {
    let dir = tempfile::tempdir().unwrap();
    let source = SourceId::new(ProviderKind::OpenSubsonic, "a");
    let mut outbox = OfflineOutbox::open(dir.path());
    let file = dir.path().join("pending-sync.json");
    fs::create_dir(&file).unwrap();
    assert!(outbox.push(play(&source)).is_err());
    assert!(outbox.dirty());
    assert!(outbox.begin(&source, false).is_err());
    assert_eq!(outbox.status(&source).pending, 1);
    fs::remove_dir(&file).unwrap();
    outbox.save_pending().unwrap();
    assert_eq!(OfflineOutbox::open(dir.path()).status(&source).pending, 1);
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    assert!(outbox.begin(&source, false).is_err());
    assert_eq!(outbox.status(&source).uncertain, 0);
    assert!(!outbox.status(&source).busy);
    fs::remove_dir(&file).unwrap();
    let request = outbox.begin(&source, false).unwrap().unwrap();
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    assert!(outbox.finish(&request, SyncOutcome::Retryable).is_err());
    fs::remove_dir(&file).unwrap();
    outbox.save_pending().unwrap();
    assert_eq!(OfflineOutbox::open(dir.path()).status(&source).failed, 1);
}

#[test]
fn unreadable_journal_is_not_silently_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pending-sync.json");
    fs::write(&file, b"incomplete").unwrap();
    let mut outbox = OfflineOutbox::open(dir.path());
    assert!(outbox.read_error().is_some());
    let source = SourceId::new(ProviderKind::OpenSubsonic, "a");
    assert!(outbox.push(play(&source)).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"incomplete");
    fs::write(&file, serde_json::to_vec(&vec![play(&source)]).unwrap()).unwrap();
    outbox.save_pending().unwrap();
    assert_eq!(OfflineOutbox::open(dir.path()).status(&source).pending, 2);
}
