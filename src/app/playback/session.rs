//! Session persistence and restoration without starting audio playback.

use crate::app::prelude::*;
use crate::playback_timeline::PlaybackTimeline;

impl NavidromeApp {
    pub(in crate::app) fn save_session(&mut self) {
        let Some(snapshot) = self.session.snapshot_for_save(
            &self.state,
            &self.audio.state(),
            std::time::Instant::now(),
        ) else {
            return;
        };
        let submitted = if self.session.mixed() {
            self.server_cache_writer
                .submit(None, config::CacheSnapshot::MixedSession(snapshot))
        } else if let Some(source) = self.session.source() {
            self.server_cache_writer.submit_source(source, snapshot)
        } else {
            self.server_cache_writer
                .submit(self.session.server_id(), snapshot)
        };
        if let Err(error) = submitted {
            log::warn!("could not queue playback session: {error}");
        }
    }

    pub(in crate::app) fn flush_server_cache_writes(&self) {
        if let Err(error) = self.server_cache_writer.flush() {
            log::warn!("pending server cache save failed: {error}");
        }
    }

    pub(in crate::app) fn save_playback_before_exit(&mut self) {
        self.start_resolution.cancel();
        self.cancel_next_preload();
        self.finish_listening_event(false);
        self.save_session();
        self.flush_server_cache_writes();
        if let Err(error) = self.lyrics_cache.flush() {
            log::warn!("pending lyrics cache save failed: {error:#}");
        }
    }

    pub(in crate::app) fn maybe_save_session(&mut self) {
        if self
            .session
            .should_save(std::time::Instant::now(), !self.state.queue.is_empty())
        {
            self.save_session();
        }
    }

    pub(in crate::app) fn finish_session_restore(&mut self) {
        self.state.queue_undo.clear();
        self.config.playback_modes = self.state.playback_modes;
        if let Some(song) = self.state.now_playing.clone() {
            self.ensure_song_cover(&song, true);
            self.load_lyrics(&song);
        }
        log::info!(
            "restored playback session; server={:?} queue={} index={:?} position={:.1}s",
            self.session.server_id(),
            self.state.queue.len(),
            self.state.queue_index,
            self.playback_timeline()
                .map_or(Duration::ZERO, |timeline| timeline.position)
                .as_secs_f64(),
        );
    }

    pub(in crate::app) fn playback_for_display(&self) -> PlaybackState {
        self.session
            .display_playback(self.audio.state(), self.state.now_playing.as_ref())
    }

    pub(in crate::app) fn playback_timeline(&self) -> Option<PlaybackTimeline> {
        self.session
            .timeline(&self.audio.state(), self.state.now_playing.as_ref())
    }
}
