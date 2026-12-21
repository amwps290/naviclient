use std::fs;
use std::path::Path;

use super::*;
use crate::models::{AlbumSort, FavoriteKey, FavoriteKind};
use crate::source::{ProviderKind, SourceId};

/// Write a minimal valid 1-second silent 44.1kHz stereo 16-bit PCM WAV file.
fn write_test_wav(path: &Path) {
    let sample_rate: u32 = 44_100;
    let channels: u16 = 2;
    let bits_per_sample: u16 = 16;
    let num_samples: u32 = sample_rate; // 1 second
    let data_size: u32 = num_samples * u32::from(channels) * u32::from(bits_per_sample / 8);
    let byte_rate: u32 = sample_rate * u32::from(channels) * u32::from(bits_per_sample / 8);
    let block_align: u16 = channels * (bits_per_sample / 8);

    let mut bytes = Vec::with_capacity(44 + data_size as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_size).to_le_bytes());
    bytes.extend_from_slice(b"WAVE");
    bytes.extend_from_slice(b"fmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
    bytes.extend_from_slice(&channels.to_le_bytes());
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&byte_rate.to_le_bytes());
    bytes.extend_from_slice(&block_align.to_le_bytes());
    bytes.extend_from_slice(&bits_per_sample.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_size.to_le_bytes());
    bytes.resize(44 + data_size as usize, 0);
    fs::write(path, bytes).unwrap();
}

#[test]
fn scans_incremental_persists_favorites_lyrics_and_resolves_local_file() {
    let dir = tempfile::tempdir().unwrap();
    let music_root = dir.path().join("music");
    let album_dir = music_root.join("Sunrise Album");
    let data_dir = dir.path().join("data");
    fs::create_dir_all(&album_dir).unwrap();

    let track_a = album_dir.join("01 Morning Light.wav");
    let track_b = album_dir.join("02 Evening Breeze.wav");
    write_test_wav(&track_a);
    write_test_wav(&track_b);
    fs::write(album_dir.join("cover.jpg"), b"fake-jpeg-bytes").unwrap();
    fs::write(
        album_dir.join("01 Morning Light.lrc"),
        "[00:01.00]Hello sunrise\n[00:02.50]Warm light\n",
    )
    .unwrap();

    let source_id = SourceId::new(ProviderKind::LocalFolder, "local-1");
    let provider = LocalFolderProvider::with_data_dir(
        source_id.clone(),
        "My Folder".into(),
        vec![music_root.clone()],
        data_dir.clone(),
    );

    let first = provider.rescan().unwrap();
    assert_eq!(first.total_tracks, 2);
    assert_eq!(first.parsed_tracks, 2);
    assert_eq!(first.reused_tracks, 0);

    // Second scan with unchanged mtime/size should reuse both tracks.
    let second = provider.rescan().unwrap();
    assert_eq!(second.total_tracks, 2);
    assert_eq!(second.parsed_tracks, 0);
    assert_eq!(second.reused_tracks, 2);

    // Reloading from disk restores the persisted index immediately.
    let reloaded = LocalFolderProvider::with_data_dir(
        source_id.clone(),
        "My Folder".into(),
        vec![music_root.clone()],
        data_dir.clone(),
    );
    assert_eq!(reloaded.track_count(), 2);

    let albums = reloaded.albums(20, 0, AlbumSort::Name);
    assert_eq!(albums.len(), 1);
    assert_eq!(albums[0].name, "Sunrise Album");
    assert_eq!(albums[0].song_count, Some(2));
    assert!(albums[0].cover_art.is_some());

    // Cover bytes load from folder cover file.
    let cover_url = reloaded
        .cover_url(albums[0].cover_art.as_deref().unwrap())
        .unwrap();
    assert_eq!(
        reloaded.cover_bytes(&cover_url).unwrap(),
        b"fake-jpeg-bytes"
    );

    let songs = reloaded.album_songs(&albums[0].id);
    assert_eq!(songs.len(), 2);
    let morning = songs
        .iter()
        .find(|s| s.title.contains("Morning Light"))
        .unwrap();
    assert_eq!(morning.duration, Some(1));
    assert_eq!(morning.suffix.as_deref(), Some("wav"));

    // Sibling .lrc lyrics are parsed.
    let lyrics = reloaded.lyrics(morning).unwrap();
    assert!(lyrics.is_synced());
    assert_eq!(lyrics.lines.len(), 2);
    assert_eq!(lyrics.lines[0].text, "Hello sunrise");

    // Local favorites persist across reloads.
    reloaded
        .set_favorite(&FavoriteKey::new(FavoriteKind::Song, &morning.id), true)
        .unwrap();
    let reloaded_again = LocalFolderProvider::with_data_dir(
        source_id,
        "My Folder".into(),
        vec![music_root],
        data_dir,
    );
    let favs = reloaded_again.favorites();
    assert_eq!(favs.songs.len(), 1);
    assert_eq!(favs.songs[0].id, morning.id);

    // Search matches song titles.
    let found = reloaded_again.search("breeze", 10, 10, 10);
    assert_eq!(found.songs.len(), 1);
    assert!(found.songs[0].title.contains("Evening Breeze"));

    // Playback resolution returns a local-file HttpResource.
    let playback = reloaded_again.resolve_playback(morning).unwrap();
    assert_eq!(playback.http.local_path(), Some(track_a.as_path()));
    assert_eq!(playback.http.mime_hint(), Some("audio/wav"));

    // Folder browse lists child directory and tracks inside it.
    let root_listing = reloaded_again.folder_listing("");
    assert_eq!(root_listing.folders.len(), 1);
    assert_eq!(root_listing.folders[0].name, "Sunrise Album");
    assert_eq!(root_listing.folders[0].song_count, Some(2));
    let sub_listing = reloaded_again.folder_listing(&root_listing.folders[0].id);
    assert_eq!(sub_listing.songs.len(), 2);
}

#[test]
fn preserves_cached_tracks_when_an_external_root_is_temporarily_unmounted() {
    let dir = tempfile::tempdir().unwrap();
    let local_root = dir.path().join("internal");
    let usb_root = dir.path().join("usb_drive");
    let data_dir = dir.path().join("data");
    fs::create_dir_all(&local_root).unwrap();
    fs::create_dir_all(&usb_root).unwrap();

    write_test_wav(&local_root.join("01 Local Song.wav"));
    write_test_wav(&usb_root.join("02 External Song.wav"));

    let source_id = SourceId::new(ProviderKind::LocalFolder, "local-multi");
    let provider = LocalFolderProvider::with_data_dir(
        source_id.clone(),
        "Hybrid Local".into(),
        vec![local_root.clone(), usb_root.clone()],
        data_dir.clone(),
    );
    let initial = provider.rescan().unwrap();
    assert_eq!(initial.total_tracks, 2);
    assert!(initial.unavailable_roots.is_empty());

    // Simulate unmounting the external drive by removing its directory.
    fs::remove_dir_all(&usb_root).unwrap();

    let after_unmount = provider.rescan().unwrap();
    assert_eq!(after_unmount.total_tracks, 2);
    assert_eq!(after_unmount.reused_tracks, 2);
    assert_eq!(after_unmount.unavailable_roots, vec![usb_root.clone()]);

    // Reloading from disk still retains the external drive's cached track.
    let reloaded = LocalFolderProvider::with_data_dir(
        source_id,
        "Hybrid Local".into(),
        vec![local_root, usb_root],
        data_dir,
    );
    assert_eq!(reloaded.track_count(), 2);
}

#[test]
fn decodes_gbk_and_utf16_sibling_lrc_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("music");
    let data_dir = dir.path().join("data");
    fs::create_dir_all(&root).unwrap();

    let gbk_wav = root.join("01 - 周杰伦 - 晴天.wav");
    write_test_wav(&gbk_wav);
    let (gbk_bytes, _, _) =
        encoding_rs::GB18030.encode("[00:05.00]故事的小黄花\n[00:10.00]从出生那年就飘着\n");
    fs::write(gbk_wav.with_extension("lrc"), gbk_bytes.as_ref()).unwrap();

    let utf16_wav = root.join("02 - ZARD - 揺れる想い.wav");
    write_test_wav(&utf16_wav);
    let mut utf16_bytes = vec![0xFF_u8, 0xFE];
    for unit in "[00:01.00]揺れる想い体じゅう感じて\n".encode_utf16() {
        utf16_bytes.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write(utf16_wav.with_extension("lrc"), utf16_bytes).unwrap();

    let provider = LocalFolderProvider::with_data_dir(
        SourceId::new(ProviderKind::LocalFolder, "local-lrc"),
        "LRC Test".into(),
        vec![root],
        data_dir,
    );
    let summary = provider.rescan().unwrap();
    assert_eq!(summary.total_tracks, 2);

    let songs = provider.folder_listing("").songs;
    let gbk_song = songs
        .iter()
        .find(|s| s.title == "晴天")
        .expect("filename parsed title");
    assert_eq!(gbk_song.artist, "周杰伦");
    assert_eq!(gbk_song.track, Some(1));

    let gbk_lyrics = provider.lyrics(gbk_song).unwrap();
    assert!(gbk_lyrics.is_synced());
    assert_eq!(gbk_lyrics.lines[0].text, "故事的小黄花");
    assert_eq!(gbk_lyrics.lines[1].text, "从出生那年就飘着");

    let utf16_song = songs
        .iter()
        .find(|s| s.title == "揺れる想い")
        .expect("utf16 song");
    assert_eq!(utf16_song.artist, "ZARD");
    assert_eq!(utf16_song.track, Some(2));
    let utf16_lyrics = provider.lyrics(utf16_song).unwrap();
    assert_eq!(utf16_lyrics.lines[0].text, "揺れる想い体じゅう感じて");
}

#[test]
fn skips_empty_files_and_excludes_unsupported_opus_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("music");
    let data_dir = dir.path().join("data");
    fs::create_dir_all(&root).unwrap();

    write_test_wav(&root.join("Valid Track.wav"));
    fs::write(root.join("Empty.flac"), b"").unwrap();
    fs::write(root.join("Unsupported.opus"), b"fake-opus-data").unwrap();

    let provider = LocalFolderProvider::with_data_dir(
        SourceId::new(ProviderKind::LocalFolder, "local-filter"),
        "Filter Test".into(),
        vec![root],
        data_dir,
    );
    let summary = provider.rescan().unwrap();
    assert_eq!(summary.total_tracks, 1);
    assert_eq!(summary.skipped_files, 1);
}
