use super::*;

fn song(id: &str) -> Song {
    Song {
        id: id.into(),
        ..Default::default()
    }
}

#[test]
fn gain_db_to_factor_applies_db_and_respects_the_clamp() {
    // -3.5 dB ≈ 0.668；0 dB = 1.0；+6 dB ≈ 1.995
    assert!((gain_db_to_factor(-3.5, None) - 10f32.powf(-3.5 / 20.0)).abs() < 0.001);
    assert_eq!(gain_db_to_factor(0.0, None), 1.0);
    assert!((gain_db_to_factor(6.0, None) - 10f32.powf(6.0 / 20.0)).abs() < 0.001);
    // 峰值防削波：增益被限制在 1/peak。
    assert!((gain_db_to_factor(10.0, Some(0.8)) - 1.25).abs() < 0.001);
    // 结果始终落在安全范围内。
    assert_eq!(gain_db_to_factor(100.0, None), 4.0);
    assert_eq!(gain_db_to_factor(f32::NAN, None), 1.0);
}

#[test]
fn measured_loudness_maps_rms_to_gain() {
    // 目标 -16 dBFS：rms -12 → 增益 -4 dB ≈ 0.631；rms -24 → +8 dB ≈ 2.512
    let loud = loudness_gain_factor(-12.0, 0.0);
    assert!((loud - 10f32.powf(-4.0 / 20.0)).abs() < 0.001);
    let quiet = loudness_gain_factor(-24.0, 0.0);
    assert!((quiet - 10f32.powf(8.0 / 20.0)).abs() < 0.001);
    // 峰值防削波：峰值 0.9 时增益不超过 1/0.9。
    let clamped = loudness_gain_factor(-24.0, 0.9);
    assert!((clamped - (1.0 / 0.9)).abs() < 0.001);
}

#[test]
fn selected_server_tags_take_priority_over_local_measurements() {
    let mut cache = LoudnessCache::default();
    assert!(cache.record("song", -24.0, 0.1));
    let song = Song {
        replay_gain_track_gain: Some(6.0),
        replay_gain_album_gain: Some(-6.0),
        ..song("song")
    };

    assert!((cache.gain(&song, VolumeNormalization::Track) - 10f32.powf(6.0 / 20.0)).abs() < 0.001);
    assert!(
        (cache.gain(&song, VolumeNormalization::Album) - 10f32.powf(-6.0 / 20.0)).abs() < 0.001
    );
}

#[test]
fn selected_peak_limits_the_selected_gain() {
    let cache = LoudnessCache::default();
    let song = Song {
        replay_gain_track_gain: Some(12.0),
        replay_gain_track_peak: Some(0.8),
        replay_gain_album_gain: Some(12.0),
        replay_gain_album_peak: Some(0.4),
        ..song("song")
    };
    assert!((cache.gain(&song, VolumeNormalization::Track) - 1.25).abs() < 0.001);
    assert!((cache.gain(&song, VolumeNormalization::Album) - 2.5).abs() < 0.001);
}

#[test]
fn track_mode_uses_local_measurements_but_album_mode_never_flattens_to_them() {
    let mut cache = LoudnessCache::default();
    cache.record("song", -24.0, 0.9);
    let local_gain = 1.0 / 0.9;
    let only_album_tag = Song {
        replay_gain_album_gain: Some(-6.0),
        ..song("song")
    };
    let only_track_tag = Song {
        replay_gain_track_gain: Some(-6.0),
        ..song("song")
    };

    // Track 模式：缺曲目标签 → 本地测量。
    assert!((cache.gain(&only_album_tag, VolumeNormalization::Track) - local_gain).abs() < 0.001);
    // Album 模式：缺专辑标签 → 退到曲目标签，而不是单曲测量
    // （单曲测量会把 Album 模式悄悄变成 Track 模式，抹平专辑内动态）。
    assert!(
        (cache.gain(&only_track_tag, VolumeNormalization::Album) - 10f32.powf(-6.0 / 20.0)).abs()
            < 0.001
    );
    // 两者都缺 → 不归一（而不是拿单曲测量凑数）。
    assert_eq!(
        cache.gain(&song("missing"), VolumeNormalization::Track),
        1.0
    );
    assert_eq!(
        cache.gain(&song("missing"), VolumeNormalization::Album),
        1.0
    );
    // 只有本地测量、没有任何标签时，Album 模式保持原样。
    assert_eq!(
        cache.gain(&song("song"), VolumeNormalization::Album),
        1.0,
        "album mode must not fall back to a per-song measurement"
    );
}

#[test]
fn zero_server_gain_is_present_and_does_not_fall_back_to_local_gain() {
    let mut cache = LoudnessCache::default();
    cache.record("song", -24.0, 0.1);
    let song = Song {
        replay_gain_track_gain: Some(0.0),
        replay_gain_album_gain: Some(0.0),
        ..song("song")
    };
    assert_eq!(cache.gain(&song, VolumeNormalization::Track), 1.0);
    assert_eq!(cache.gain(&song, VolumeNormalization::Album), 1.0);
}

#[test]
fn measurements_are_collected_even_while_normalization_is_off() {
    let mut cache = LoudnessCache::default();
    cache.record("song", -24.0, 0.1);
    let song = Song {
        replay_gain_track_gain: Some(6.0),
        ..song("song")
    };

    // Off 模式不应用增益，但仍然要记录测量：否则用户关着均衡听过的歌，
    // 打开后依然一个测量都没有。
    assert_eq!(cache.gain(&song, VolumeNormalization::Off), 1.0);
    assert!(cache.record("song", -12.0, 0.8));
    assert_eq!(cache.measurement("song"), Some((-12.0, 0.8)));
}

#[test]
fn invalid_measurements_preserve_existing_entries_and_their_json_roundtrip() {
    let mut cache = LoudnessCache::default();
    cache.record("song", -24.0, 0.9);
    for (rms_db, peak) in [
        (0.0, 0.9),
        (f32::NAN, 0.9),
        (f32::INFINITY, 0.9),
        (-24.0, f32::NAN),
        (-24.0, f32::INFINITY),
        (-24.0, -0.1),
    ] {
        assert!(!cache.record("song", rms_db, peak));
    }
    assert!(!cache.record("  ", -24.0, 0.9));
    let json = serde_json::to_string(cache.items()).unwrap();
    let restored: HashMap<String, (f32, f32)> = serde_json::from_str(&json).unwrap();
    assert_eq!(&restored, cache.items());
    assert_eq!(restored.get("song"), Some(&(-24.0, 0.9)));
    assert_eq!(restored.len(), 1);
}

#[test]
fn restoration_keeps_valid_legacy_measurements_and_discards_bad_entries() {
    let mut cache = LoudnessCache::default();
    cache.restore(
        Some("server"),
        HashMap::from([
            ("valid".into(), (-24.0, 0.9)),
            ("no-peak".into(), (-24.0, 0.0)),
            ("unmeasured".into(), (0.0, 0.9)),
            ("bad-peak".into(), (-24.0, f32::NAN)),
            ("bad-rms".into(), (f32::NAN, 0.9)),
            ("".into(), (-24.0, 0.9)),
        ]),
    );
    assert_eq!(cache.items().len(), 2);
    assert_eq!(cache.measurement("valid"), Some((-24.0, 0.9)));
    assert_eq!(cache.measurement("no-peak"), Some((-24.0, 0.0)));
    assert!(
        (cache.gain(&song("no-peak"), VolumeNormalization::Track) - 10f32.powf(8.0 / 20.0)).abs()
            < 0.001
    );
}

#[test]
fn late_measurements_stay_with_the_original_server_until_restoration() {
    let mut config = crate::models::Config::default();
    let first = config.add_server();
    let second = config.add_server();
    assert!(config.switch_to(&first));
    let mut cache = LoudnessCache::default();
    cache.restore(config.active_server_id(), HashMap::new());
    cache.record("old-only", -24.0, 0.9);
    assert!(config.switch_to(&second));

    assert!(cache.record("shared-id", -24.0, 0.9));
    assert_eq!(cache.server_id(), Some(first.as_str()));
    assert_eq!(config.active_server_id(), Some(second.as_str()));
    cache.restore(
        config.active_server_id(),
        HashMap::from([("shared-id".into(), (-12.0, 0.8))]),
    );
    assert_eq!(cache.server_id(), Some(second.as_str()));
    assert_eq!(cache.measurement("shared-id"), Some((-12.0, 0.8)));
    assert_eq!(cache.measurement("old-only"), None);
    assert!(
        (cache.gain(&song("shared-id"), VolumeNormalization::Track) - 10f32.powf(-4.0 / 20.0))
            .abs()
            < 0.001
    );
}

#[test]
fn cache_snapshots_keep_the_existing_song_id_to_pair_format() {
    let legacy: HashMap<String, (f32, f32)> =
        serde_json::from_str(r#"{"song":[-24.0,0.9]}"#).unwrap();
    let mut cache = LoudnessCache::default();
    cache.restore(Some("server"), legacy.clone());
    let encoded = serde_json::to_string(cache.items()).unwrap();
    let restored: HashMap<String, (f32, f32)> = serde_json::from_str(&encoded).unwrap();
    assert_eq!(restored, legacy);
    assert_eq!(cache.server_id(), Some("server"));
}

#[test]
fn nested_replay_gain_object_drives_track_and_album_gain_and_describe() {
    let cache = LoudnessCache::default();
    let song = Song {
        replay_gain: Some(crate::models::ReplayGainTags {
            track_gain: Some(-8.64),
            track_peak: Some(1.0),
            album_gain: Some(-6.0),
            album_peak: Some(0.98),
        }),
        ..song("nested")
    };
    let (track_src, track_gain) = cache.describe(&song, VolumeNormalization::Track);
    assert_eq!(
        track_src,
        ReplayGainSource::TrackTag {
            gain_db: -8.64,
            peak: Some(1.0)
        }
    );
    assert!((track_gain - 10f32.powf(-8.64 / 20.0)).abs() < 0.001);

    let (album_src, album_gain) = cache.describe(&song, VolumeNormalization::Album);
    assert_eq!(
        album_src,
        ReplayGainSource::AlbumTag {
            gain_db: -6.0,
            peak: Some(0.98)
        }
    );
    assert!((album_gain - 10f32.powf(-6.0 / 20.0)).abs() < 0.001);
}

#[test]
fn mid_playback_coverage_records_new_songs_refines_provisionally_and_protects_existing() {
    let mut cache = LoudnessCache::default();
    // 未测曲目不足 5 秒中途跳过不记，防止极短试听写入噪音。
    assert!(!cache.record_measured(
        "new",
        -18.0,
        0.5,
        MIN_MID_PLAYBACK_BLOCKS - 1,
        Some(180),
        false
    ));
    assert_eq!(cache.measurement("new"), None);

    // 听到 5 秒即可落库（临时测量）。
    assert!(cache.record_measured("new", -20.0, 0.4, MIN_MID_PLAYBACK_BLOCKS, Some(180), false));
    assert_eq!(cache.measurement("new"), Some((-20.0, 0.4)));

    // 同一首继续听到 20 秒副歌，读数显著变化 → 允许覆盖临时测量。
    assert!(cache.record_measured("new", -13.0, 0.9, 200, Some(180), false));
    assert_eq!(cache.measurement("new"), Some((-13.0, 0.9)));

    // 再次从头只听 6 秒 → 覆盖少于上次临时值，不得倒退覆盖。
    assert!(!cache.record_measured("new", -22.0, 0.3, 60, Some(180), false));
    assert_eq!(cache.measurement("new"), Some((-13.0, 0.9)));

    // 模拟从磁盘恢复的完整测量：10 秒安静尾奏即使播完也不得覆盖旧值。
    cache.restore(
        Some("server"),
        HashMap::from([("full".into(), (-12.5, 0.98))]),
    );
    assert!(!cache.record_measured("full", -30.0, 0.15, 100, Some(240), true));
    assert_eq!(cache.measurement("full"), Some((-12.5, 0.98)));

    // 听满 30 秒后，新的门限读数可以更新旧缓存（自然淘汰旧算法异常值）。
    assert!(cache.record_measured("full", -11.5, 0.96, MIN_OVERWRITE_BLOCKS, Some(240), false));
    assert_eq!(cache.measurement("full"), Some((-11.5, 0.96)));

    // 极短曲目（2 秒）自然播完时，即使不足 5 秒也应当记录。
    assert!(cache.record_measured("jingle", -15.0, 0.8, 20, Some(2), true));
    assert_eq!(cache.measurement("jingle"), Some((-15.0, 0.8)));
}

#[test]
fn sub_gate_silence_readings_are_never_cached_or_restored() {
    let mut cache = LoudnessCache::default();
    // 5 秒静音前奏读出的 -100 dB 不应落库，否则下次播放会被无保护放大到上限。
    assert!(!cache.record_measured(
        "silent-intro",
        -100.0,
        0.0,
        MIN_MID_PLAYBACK_BLOCKS,
        Some(180),
        false
    ));
    assert!(!cache.record("silent-intro", MIN_VALID_RMS_DB, 0.001));
    assert_eq!(cache.measurement("silent-intro"), None);

    // 磁盘里若残留历史静音脏条目，恢复时也应剔除。
    cache.restore(
        Some("server"),
        HashMap::from([
            ("silent".into(), (-100.0, 0.0)),
            ("boundary".into(), (MIN_VALID_RMS_DB, 0.001)),
            ("audible".into(), (-69.5, 0.002)),
        ]),
    );
    assert_eq!(cache.measurement("silent"), None);
    assert_eq!(cache.measurement("boundary"), None);
    assert_eq!(cache.measurement("audible"), Some((-69.5, 0.002)));
}
