//! Server-scoped measured loudness and selection of playback normalization gain.

use std::collections::HashMap;

use crate::models::{Song, VolumeNormalization};

/// 首次中途缓存所需的最小分析块数（每块 100 ms → 5 秒）。
pub(in crate::app) const MIN_MID_PLAYBACK_BLOCKS: u32 = 50;
/// 覆盖已有完整测量所需的最小分析块数（30 秒，短曲按曲长一半折算）。
pub(in crate::app) const MIN_OVERWRITE_BLOCKS: u32 = 300;
/// 播放过程中定期刷新缓存的最小增量（15 秒）。
pub(in crate::app) const REFINE_BLOCKS_INTERVAL: u32 = 150;
/// 已有缓存中途细化时的最小触发变动，避免无意义写盘。
const MIN_REFINE_DB_DELTA: f32 = 0.3;
const MIN_REFINE_PEAK_DELTA: f32 = 0.02;
/// 与响度计绝对门限对齐：低于此值说明没有任何有效发声块（如长静音前奏），
/// 不应把底噪 `-100 dB` 落盘，否则下次播放会被无削波保护地放大到上限。
pub(in crate::app) const MIN_VALID_RMS_DB: f32 = -70.0;

#[derive(Default)]
pub(in crate::app) struct LoudnessCache {
    server_id: Option<String>,
    measurements: HashMap<String, (f32, f32)>,
    /// 本次会话中途缓存的临时覆盖块数：低于 `min_overwrite` 的条目允许随着
    /// 播放继续推进而覆盖，但不会被更短的试听片段倒退覆盖；磁盘恢复的条目
    /// 不在此表内，一律视为完整测量。
    provisional_blocks: HashMap<String, u32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::app) enum ReplayGainSource {
    Off,
    TrackTag { gain_db: f32, peak: Option<f32> },
    AlbumTag { gain_db: f32, peak: Option<f32> },
    LocalMeasurement { rms_db: f32, peak: f32 },
    Neutral,
}

impl LoudnessCache {
    pub(in crate::app) fn server_id(&self) -> Option<&str> {
        self.server_id.as_deref()
    }

    pub(in crate::app) fn items(&self) -> &HashMap<String, (f32, f32)> {
        &self.measurements
    }

    pub(in crate::app) fn measurement(&self, song_id: &str) -> Option<(f32, f32)> {
        self.measurements.get(song_id).copied()
    }

    pub(in crate::app) fn restore(
        &mut self,
        server_id: Option<&str>,
        mut measurements: HashMap<String, (f32, f32)>,
    ) {
        measurements.retain(|song_id, (rms_db, peak)| valid_measurement(song_id, *rms_db, *peak));
        self.server_id = server_id.map(str::to_string);
        self.measurements = measurements;
        self.provisional_blocks.clear();
    }

    /// Store a measured loudness reading.
    ///
    /// Rows are facts about the audio, not about the current mode: recording
    /// while normalization is off means turning it on later still has the
    /// songs the user already played, instead of normalizing nothing.
    pub(in crate::app) fn record(&mut self, song_id: &str, rms_db: f32, peak: f32) -> bool {
        if !valid_measurement(song_id, rms_db, peak) {
            return false;
        }
        let key = song_id.to_string();
        let previous = self.measurements.insert(key, (rms_db, peak));
        previous != Some((rms_db, peak))
    }

    /// 按测量覆盖度决定是否入库：
    /// - 未测曲目：中途听满 5 秒即可先落库（跳过/切歌不再白听），自然播完无论多短都记；
    /// - 临时测量：播放越久越准，只要覆盖块数超过上次临时值即可更新；
    /// - 已有完整测量：需听满 30 秒（或短曲一半）才覆盖，避免 seek 到安静尾奏污染旧记录。
    pub(in crate::app) fn record_measured(
        &mut self,
        song_id: &str,
        rms_db: f32,
        peak: f32,
        measured_blocks: u32,
        duration_secs: Option<i32>,
        track_ended: bool,
    ) -> bool {
        if !valid_measurement(song_id, rms_db, peak) || measured_blocks == 0 {
            return false;
        }
        let min_overwrite = duration_secs
            .filter(|&secs| secs > 0)
            .map(|secs| ((secs as u32).saturating_mul(10) / 2).clamp(1, MIN_OVERWRITE_BLOCKS))
            .unwrap_or(MIN_OVERWRITE_BLOCKS);

        if let Some((prev_db, prev_peak)) = self.measurements.get(song_id).copied() {
            let required = self
                .provisional_blocks
                .get(song_id)
                .copied()
                .unwrap_or(min_overwrite);
            if measured_blocks < required {
                return false;
            }
            if !track_ended
                && (rms_db - prev_db).abs() < MIN_REFINE_DB_DELTA
                && (peak - prev_peak).abs() < MIN_REFINE_PEAK_DELTA
            {
                if measured_blocks >= min_overwrite {
                    self.provisional_blocks.remove(song_id);
                } else {
                    self.provisional_blocks
                        .insert(song_id.to_string(), measured_blocks);
                }
                return false;
            }
        } else if !track_ended && measured_blocks < MIN_MID_PLAYBACK_BLOCKS {
            return false;
        }

        if measured_blocks >= min_overwrite {
            self.provisional_blocks.remove(song_id);
        } else {
            self.provisional_blocks
                .insert(song_id.to_string(), measured_blocks);
        }
        self.record(song_id, rms_db, peak)
    }

    /// Inspect which ReplayGain source applies to `song` under `mode`,
    /// along with the effective gain factor (1.0 = unity).
    pub(in crate::app) fn describe(
        &self,
        song: &Song,
        mode: VolumeNormalization,
    ) -> (ReplayGainSource, f32) {
        let factor = self.gain(song, mode);
        let source = match mode {
            VolumeNormalization::Off => ReplayGainSource::Off,
            VolumeNormalization::Track => {
                if let Some(gain_db) = song.track_gain_db() {
                    ReplayGainSource::TrackTag {
                        gain_db,
                        peak: song.track_peak(),
                    }
                } else if let Some((rms_db, peak)) = self.measurement(&song.id) {
                    ReplayGainSource::LocalMeasurement { rms_db, peak }
                } else {
                    ReplayGainSource::Neutral
                }
            }
            VolumeNormalization::Album => {
                if let Some(gain_db) = song.album_gain_db() {
                    ReplayGainSource::AlbumTag {
                        gain_db,
                        peak: song.album_peak(),
                    }
                } else if let Some(gain_db) = song.track_gain_db() {
                    // 无专辑标签时退到曲目标签：仍在做响度对齐，只是没有
                    // 保留专辑内相对动态。这比退到单曲测量更可控——测量
                    // 会把 Album 模式悄悄变成 Track 模式。
                    ReplayGainSource::TrackTag {
                        gain_db,
                        peak: song.track_peak(),
                    }
                } else {
                    ReplayGainSource::Neutral
                }
            }
        };
        (source, factor)
    }

    /// Prefer the selected ReplayGain tag, then a local measurement, then unity.
    ///
    /// Album mode deliberately has no measurement fallback. A local measurement
    /// is per-song, so using it here silently flattened the album dynamics the
    /// mode promises to keep; the track tag is the honest second choice.
    pub(in crate::app) fn gain(&self, song: &Song, mode: VolumeNormalization) -> f32 {
        match mode {
            VolumeNormalization::Off => 1.0,
            VolumeNormalization::Track => {
                let Some(gain_db) = song.track_gain_db() else {
                    return self
                        .measurement(&song.id)
                        .map_or(1.0, |(rms_db, peak)| loudness_gain_factor(rms_db, peak));
                };
                gain_db_to_factor(gain_db, song.track_peak())
            }
            VolumeNormalization::Album => match (song.album_gain_db(), song.track_gain_db()) {
                (Some(gain_db), _) => gain_db_to_factor(gain_db, song.album_peak()),
                (None, Some(gain_db)) => gain_db_to_factor(gain_db, song.track_peak()),
                (None, None) => 1.0,
            },
        }
    }
}

fn valid_measurement(song_id: &str, rms_db: f32, peak: f32) -> bool {
    !song_id.trim().is_empty()
        && rms_db != 0.0
        && rms_db.is_finite()
        && rms_db > MIN_VALID_RMS_DB
        && peak.is_finite()
        && peak >= 0.0
}

/// 由 ReplayGain 增益（dB）与峰值元数据计算增益系数（1.0 = 不变）。
/// 正增益表示歌曲偏轻需放大，负增益表示偏响需降低；结合峰值做防削波。
fn gain_db_to_factor(gain_db: f32, peak: Option<f32>) -> f32 {
    if !gain_db.is_finite() {
        return 1.0;
    }
    let mut factor = 10f32.powf(gain_db / 20.0);
    // 防削波：有峰值元数据时，增益不能把输出峰值推过 1.0。
    if let Some(peak) = peak.filter(|peak| peak.is_finite() && *peak > 0.0) {
        factor = factor.min(1.0 / peak);
    }
    factor.clamp(0.1, 4.0)
}

/// 本地响度标准化的目标 RMS（dBFS）。
const LOUDNESS_TARGET_DB: f32 = -16.0;

/// 依据本地测量的响度与峰值计算增益系数（1.0 = 不变）。
fn loudness_gain_factor(measured_rms_db: f32, peak: f32) -> f32 {
    let gain_db = LOUDNESS_TARGET_DB - measured_rms_db;
    let mut factor = 10f32.powf(gain_db / 20.0);
    if peak > 0.0 && peak.is_finite() {
        factor = factor.min(1.0 / peak);
    }
    factor.clamp(0.1, 4.0)
}

#[cfg(test)]
mod tests;
