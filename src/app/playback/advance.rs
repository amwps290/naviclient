//! 队列播放推进、Scrobble、响度补偿、预加载和无缝切歌控制。

use super::logic::should_scrobble;
use super::occurrence::Selection;
use super::start::{
    select_state, PreparedStart, StartError, StartIntent, StartTarget, UnresolvedStart,
};
use crate::app::prelude::*;
use crate::app::queue::logic::ShuffleHistory;
use crate::app::queue::navigation::QueueStep;
use rand::thread_rng;

impl NavidromeApp {
    pub(in crate::app) fn play_queue_index_with_history(
        &mut self,
        index: usize,
        history: ShuffleHistory,
    ) -> bool {
        let Some(target) = StartTarget::existing(&self.state.queue, index) else {
            return false;
        };
        let Some(start) = self.prepare_playback_start(target, Duration::ZERO, Selection::New)
        else {
            return false;
        };
        // Reject an unavailable row before disturbing pending playback.
        self.prepare_manual_queue_change();
        self.activate_playback_start(start.with_history(history))
    }

    pub(in crate::app) fn play_queue_index_at(
        &mut self,
        index: usize,
        position: Duration,
        intent: StartIntent,
    ) -> bool {
        let Some(target) = StartTarget::existing(&self.state.queue, index) else {
            return false;
        };
        let Some(start) = self.prepare_playback_start(target, position, Selection::Resume) else {
            return false;
        };
        self.activate_playback_start(start.with_intent(intent))
    }

    pub(in crate::app) fn prepare_playback_start(
        &mut self,
        target: StartTarget,
        position: Duration,
        selection: Selection,
    ) -> Option<UnresolvedStart> {
        // Recheck after a delayed row/menu click or queue advance. An old
        // provider handle must not resurrect a removed or signed-out owner.
        let song = target.song();
        if let Some(issue) = self.track_issue(song, self.song_offline_status(song)) {
            self.report_source_issue(song, issue);
            return None;
        }
        let mut source = target
            .source(self.api.as_ref(), self.playback_source.as_ref())
            .cloned();
        if let Some(song_source) = target.song().source.as_ref() {
            if source.as_ref().is_none_or(|api| api.id() != song_source) {
                source = self.available_source(song_source);
            }
        }
        if let Some(api) = source
            .as_ref()
            .filter(|api| api.playback_policy().authorized_session)
        {
            let Some(authorized) = self.available_source(api.id()) else {
                self.notify_error(t!("Bilibili login expired. Sign in again."));
                return None;
            };
            source = Some(authorized);
        }
        match UnresolvedStart::new(
            target,
            source.as_ref(),
            self.config.transcoding_quality,
            position,
            selection,
        ) {
            Ok(start) => Some(start),
            Err(error) => {
                self.report_start_error(error);
                None
            }
        }
    }

    pub(in crate::app) fn activate_playback_start(&mut self, start: UnresolvedStart) -> bool {
        self.start_resolution.cancel();
        if !start.intent().reconnecting() {
            self.reconnect.cancel();
        }
        // Prefer protected offline copy when available (zero network I/O, works offline).
        if let Some(offline_resource) = self.offline_playback_resource(start.song(), &start.source)
        {
            return match start.finish(offline_resource) {
                Ok(start) => self.commit_playback_start(start),
                Err(error) => {
                    self.report_start_error(error);
                    false
                }
            };
        }
        // Standalone local audio files imported via `.m3u8` carry their disk path directly.
        if let Some(direct_local) = direct_local_file_resource(start.song()) {
            return match start.finish(direct_local) {
                Ok(start) => self.commit_playback_start(start),
                Err(error) => {
                    self.report_start_error(error);
                    false
                }
            };
        }
        if self.offline_mode_for_source(start.source.id()) {
            self.notify_warning(t!(
                "Track “%{title}” is not downloaded for offline playback.",
                title = start.song().title
            ));
            return false;
        }
        match start.try_resolve() {
            Some(result) => match result
                .map_err(StartError::Request)
                .and_then(|resource| start.finish(resource))
            {
                Ok(start) => self.commit_playback_start(start),
                Err(error) => {
                    self.report_start_error(error);
                    false
                }
            },
            None => {
                self.resolve_playback_start(start);
                true
            }
        }
    }

    pub(in crate::app) fn commit_playback_start(&mut self, mut start: PreparedStart) -> bool {
        self.freeze_next_preload();
        if start.new_occurrence() {
            self.cache_current_loudness();
        }
        let source = start.source().clone();
        let changing_source = self
            .playback_source
            .as_ref()
            .is_none_or(|old| old.id() != source.id() || old.base_url() != source.base_url());
        // Starting a mixed queue must preserve even a same-source outgoing queue.
        // Within the mixed queue the new snapshot already covers the handoff.
        let old_session = (!self.session.mixed()
            && (changing_source || start.replaces_with_mixed_queue()))
        .then(|| self.session.snapshot(&self.state, &self.audio.state()))
        .flatten();
        let old_source = self.session.source().cloned();
        start.request.gain = self.song_gain(start.song());
        let preload_id = self.preload.reusable_resource_id(
            start.entry(),
            start.request.quality,
            start.request.position,
            &start.request.cache_key,
        );
        let audio = self.audio.clone();
        let new_occurrence = start.new_occurrence();
        let keep_paused = start.preserves_pause() && audio.state().paused;
        let effects = match start.commit(&mut self.state, &mut self.session, |request| {
            request.send(&audio, preload_id, keep_paused)
        }) {
            Ok(effects) => effects,
            Err(error) => {
                self.report_start_error(error);
                return false;
            }
        };
        if new_occurrence {
            self.reconnect.cancel();
        }
        self.preload.clear();
        if effects.finished_listening {
            self.record_finished_listening_event();
            self.persist_listening_history();
        }
        if let (Some(snapshot), Some(owner)) = (old_session, old_source.as_ref()) {
            if let Err(error) = self.server_cache_writer.submit_source(owner, snapshot) {
                log::warn!("could not queue outgoing playback session: {error}");
            }
        }
        if changing_source {
            self.persist_loudness();
        }
        if self.api.as_ref().is_some_and(|api| api.id() == source.id()) {
            self.playback_server = self.state.connection.server().cloned();
        }
        self.playback_source = Some(source);
        let playback_id = self.playback_source.as_ref().map(|api| api.id().clone());
        if self.config.playback_source != playback_id
            || self.config.resume_mixed_queue != self.session.mixed()
        {
            self.config.resume_mixed_queue = self.session.mixed();
            self.config.playback_source = playback_id;
            if let Err(error) = config::save(&self.config) {
                self.notify_error(t!(
                    "Config save failed: %{error}",
                    error = format!("{error:#}")
                ));
            }
        }
        if changing_source {
            self.state.queue_undo.clear();
            self.load_playback_source_cache();
            self.prune_source_covers();
        }
        self.ensure_song_cover(&effects.song, true);
        self.load_lyrics(&effects.song);
        self.report_now_playing(&effects.song, effects.position);
        self.save_session();
        log::info!(
            "queue playback started; song_id={} quality={} position_ms={}",
            effects.song.id,
            self.state.now_playing_quality.unwrap().label(),
            effects.position.as_millis()
        );
        true
    }

    pub(in crate::app) fn report_start_error(&mut self, error: StartError) {
        match error {
            StartError::NoServer => self.notify_error(t!("Configure a server before playing")),
            StartError::Request(error) => self.notify_error(t!(
                "Stream request failed: %{error}",
                error = format!("{error:#}")
            )),
            StartError::OutputUnavailable => self.notify_error(t!(
                "could not start playback: %{error}",
                error = StreamFailure::Preparation.cause()
            )),
            StartError::Stale => {}
        }
    }

    /// Report once per playback occurrence; retries retain the reporting state.
    pub(in crate::app) fn report_now_playing(&mut self, song: &Song, position: Duration) {
        let Some(api) = self
            .playback_source
            .clone()
            .filter(|api| song.belongs_to(api.id()) && api.capabilities().scrobble)
        else {
            return;
        };
        if self.offline_mode_for_source(api.id()) {
            return;
        }
        if !self.state.occurrence.claim_report(&song.id) {
            return;
        }
        let song_id = song.id.clone();
        let time_secs = u32::try_from(position.as_secs()).unwrap_or(u32::MAX);
        self.spawn_future(async move {
            if let Err(error) = api.update_now_playing(&song_id, time_secs).await {
                log::warn!("updateNowPlaying failed (non-fatal): {error:#}");
            }
        });
    }

    /// 当前歌曲播放达到有效阈值后，向 Navidrome 发送一次 Scrobble（每首一次）。
    pub(in crate::app) fn maybe_scrobble_current(&mut self) {
        let Some(song_id) = self.state.now_playing.as_ref().map(|song| song.id.clone()) else {
            return;
        };
        let playback = self.audio.progress();
        if !should_scrobble(&playback) {
            return;
        }
        let Some(api) = self
            .playback_source
            .clone()
            .filter(|api| api.capabilities().scrobble)
        else {
            return;
        };
        if !self.state.occurrence.claim_scrobble(&song_id) {
            return;
        }
        if self.offline_mode_for_source(api.id()) {
            self.queue_offline_scrobble(api.id().clone(), song_id);
            return;
        }
        self.spawn_future(async move {
            if let Err(error) = api.scrobble(&song_id, true).await {
                log::warn!("scrobble failed (non-fatal): {error:#}");
            }
        });
    }

    /// 自然播放结束时，若尚未提交 Scrobble 则提交（完整播放一定有效）。
    pub(in crate::app) fn ensure_scrobble_on_end(&mut self) {
        let Some(song) = self.state.now_playing.clone() else {
            return;
        };
        let Some(api) = self
            .playback_source
            .clone()
            .filter(|api| song.belongs_to(api.id()) && api.capabilities().scrobble)
        else {
            return;
        };
        if !self.state.occurrence.claim_scrobble(&song.id) {
            return;
        }
        let song_id = song.id.clone();
        if self.offline_mode_for_source(api.id()) {
            self.queue_offline_scrobble(api.id().clone(), song_id);
            return;
        }
        self.spawn_future(async move {
            if let Err(error) = api.scrobble(&song_id, true).await {
                log::warn!("scrobble on end failed (non-fatal): {error:#}");
            }
        });
    }

    pub(in crate::app) fn select_playing(
        &mut self,
        index: usize,
        song: &Song,
        quality: TranscodingQuality,
        selection: Selection,
    ) {
        if select_state(&mut self.state, index, song, quality, selection) {
            self.record_finished_listening_event();
            self.persist_listening_history();
        }
        self.session.clear_position();
        self.ensure_song_cover(song, true);
        self.load_lyrics(song);
    }

    pub(in crate::app) fn seek_playback(&mut self, position: Duration) {
        let playback = self.audio.state();
        let Some(timeline) = self
            .session
            .timeline(&playback, self.state.now_playing.as_ref())
        else {
            return;
        };
        let timeline = timeline.with_position(position);
        if self
            .start_resolution
            .value_mut()
            .is_some_and(|start| start.seek_during_refresh(timeline.position))
        {
            self.reconnect.update_position(timeline.position);
            self.session.set_position(timeline);
            self.media_session.restored_position_changed();
            return;
        }
        self.start_resolution.cancel();
        self.reconnect.cancel();
        let occurrence = self.state.occurrence.id();
        self.cancel_next_preload();
        // Cancelling a preload can itself accept a gapless handoff. The seek
        // was calculated for the old track, never apply it to the new one.
        if self.state.occurrence.id() != occurrence {
            return;
        }
        if playback.active {
            self.audio.seek(timeline.position);
        } else {
            self.session.set_position(timeline);
            self.media_session.restored_position_changed();
        }
    }

    pub(in crate::app) fn next_queue_index(&self, natural_end: bool) -> Option<usize> {
        self.state.queue_navigation().next_index(
            natural_end,
            self.preload.reserved_index(&self.state.queue),
            &mut thread_rng(),
        )
    }

    pub(in crate::app) fn play_next(&mut self, natural_end: bool) -> bool {
        self.freeze_next_preload();
        let Some(step) = self.state.queue_navigation().next_playback(
            natural_end,
            self.preload.reserved_index(&self.state.queue),
            &mut thread_rng(),
        ) else {
            return false;
        };
        self.apply_queue_step(
            step,
            if natural_end {
                StartIntent::AutoAdvance
            } else {
                StartIntent::User
            },
        )
    }

    pub(in crate::app) fn advance_queue(&mut self, forward: bool) {
        self.state.cancel_deferred_playback();
        self.freeze_next_preload();
        if forward {
            self.play_next(false);
            return;
        }
        if let Some(step) = self.state.queue_navigation().previous_playback() {
            self.apply_queue_step(step, StartIntent::User);
        }
    }

    fn apply_queue_step(&mut self, step: QueueStep, intent: StartIntent) -> bool {
        let (index, history) = match step {
            QueueStep::KeepHistory(index) => (index, None),
            QueueStep::WithHistory { index, history } => (index, Some(history)),
        };
        let Some(target) = StartTarget::existing(&self.state.queue, index) else {
            return false;
        };
        let Some(start) = self.prepare_playback_start(target, Duration::ZERO, Selection::New)
        else {
            return false;
        };
        let start = start.with_intent(intent);
        self.activate_playback_start(match history {
            Some(history) => start.with_history(history),
            None => start,
        })
    }

    pub fn skip(&mut self, offset: i32) {
        if offset > 0 {
            self.advance_queue(true);
        } else if offset < 0 {
            self.advance_queue(false);
        }
    }

    /// 相对当前进度快进/快退（秒），不越过歌曲起点与终点。
    pub(in crate::app) fn seek_by(&mut self, delta_secs: i64) {
        self.cancel_next_preload();
        let Some(timeline) = self.playback_timeline() else {
            return;
        };
        let target = timeline.seek_seconds(delta_secs);
        if target != timeline.position {
            self.seek_playback(target);
        }
    }
}

fn direct_local_file_resource(song: &Song) -> Option<crate::source::PlaybackResource> {
    let source = song.source.as_ref()?;
    if source.provider != crate::source::ProviderKind::LocalFolder {
        return None;
    }
    let path_str = song.path.as_deref()?;
    let path = std::path::Path::new(path_str);
    if !path.is_file() {
        return None;
    }
    let mime_hint = crate::source::local::mime_for_path(path)
        .map(str::to_string)
        .or_else(|| song.content_type.clone());
    let http = crate::source::HttpResource::local_file(path).with_mime_hint(mime_hint);
    Some(crate::source::PlaybackResource {
        media: crate::source::MediaKey::new(source.clone(), &song.id),
        representation: "local".to_string(),
        http,
        backups: Vec::new(),
        duration: song
            .duration
            .filter(|d| *d > 0)
            .map(|d| Duration::from_secs(d as u64)),
        quality: crate::source::AudioQuality {
            codec: song.suffix.as_deref().map(|s| s.to_ascii_uppercase()),
            bandwidth: song
                .bit_rate
                .and_then(|b| u64::try_from(b).ok())
                .map(|b| b.saturating_mul(1_000)),
            sample_rate: None,
            channels: None,
        },
    })
}
