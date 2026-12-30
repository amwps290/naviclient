//! Applying playback loudness preferences and persisting local measurements.

use super::loudness_state::{MIN_MID_PLAYBACK_BLOCKS, MIN_VALID_RMS_DB, REFINE_BLOCKS_INTERVAL};
use crate::app::prelude::*;

impl NavidromeApp {
    pub(in crate::app) fn song_gain(&self, song: &Song) -> f32 {
        if let Some(source) = song
            .source
            .as_ref()
            .filter(|source| Some(*source) != self.session.source())
        {
            let mut cache = crate::app::sound::loudness_state::LoudnessCache::default();
            cache.restore(
                Some(&source.profile_id),
                self.server_cache_writer
                    .pending_source_loudness(source)
                    .unwrap_or_else(|| config::load_source_loudness(source)),
            );
            return cache.gain(song, self.config.volume_normalization);
        }
        self.state
            .loudness
            .gain(song, self.config.volume_normalization)
    }

    pub(in crate::app) fn cache_measured_loudness(
        &mut self,
        rms_db: f32,
        peak: f32,
        measured_blocks: u32,
        track_ended: bool,
    ) {
        let Some((song_id, duration)) = self
            .state
            .now_playing
            .as_ref()
            .map(|song| (song.id.clone(), song.duration))
        else {
            return;
        };
        if !self.state.loudness.record_measured(
            &song_id,
            rms_db,
            peak,
            measured_blocks,
            duration,
            track_ended,
        ) {
            return;
        }
        self.persist_loudness();
        log::debug!(
            "measured loudness cached song={} rms_db={:.1} peak={:.3} blocks={} ended={}",
            song_id,
            rms_db,
            peak,
            measured_blocks,
            track_ended,
        );
    }

    /// 切歌或停止播放前抢救当前曲目已经分析出的响度，不再因未播完而丢弃。
    pub(in crate::app) fn cache_current_loudness(&mut self) {
        if self.state.now_playing.is_none() {
            return;
        }
        let playback = self.audio.state();
        if !playback.active
            || playback.loudness_blocks < MIN_MID_PLAYBACK_BLOCKS
            || playback.loudness_db <= MIN_VALID_RMS_DB
        {
            return;
        }
        self.cache_measured_loudness(
            playback.loudness_db,
            playback.loudness_peak,
            playback.loudness_blocks,
            false,
        );
    }

    /// 播放过程中按覆盖度增量周期性落库，避免长曲或异常退出丢失测量。
    pub(in crate::app) fn poll_loudness(&mut self) {
        if self.start_resolution.pending() || self.state.now_playing.is_none() {
            return;
        }
        let playback = self.audio.state();
        if !playback.output_connected
            || playback.loudness_blocks < MIN_MID_PLAYBACK_BLOCKS
            || playback.loudness_db <= MIN_VALID_RMS_DB
        {
            return;
        }
        let Some(occurrence) = self.state.occurrence.id() else {
            return;
        };
        if let Some((last_occurrence, last_blocks)) = self.loudness_checkpoint {
            if last_occurrence == occurrence
                && playback.loudness_blocks.saturating_sub(last_blocks) < REFINE_BLOCKS_INTERVAL
            {
                return;
            }
        }
        self.loudness_checkpoint = Some((occurrence, playback.loudness_blocks));
        self.cache_measured_loudness(
            playback.loudness_db,
            playback.loudness_peak,
            playback.loudness_blocks,
            false,
        );
    }

    pub(in crate::app) fn persist_loudness(&self) {
        let snapshot = config::CacheSnapshot::Loudness(self.state.loudness.items().clone());
        let submitted = match self.session.source() {
            Some(source) => self.server_cache_writer.submit_source(source, snapshot),
            None => self
                .server_cache_writer
                .submit(self.state.loudness.server_id(), snapshot),
        };
        if let Err(error) = submitted {
            log::warn!("could not queue loudness cache: {error}");
        }
    }
}
