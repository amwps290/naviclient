//! A slider gesture previews only the progress controls, never the transport
//! timeline used for playback, lyrics, history or session persistence.

use crate::app::prelude::*;
use crate::models::PlaybackId;

#[derive(Default)]
pub(in crate::app) struct SeekPreview {
    drag: Option<(PlaybackId, f32)>,
}

impl SeekPreview {
    /// GPUI emits Change + Release for clicks, keyboard steps and accessibility,
    /// and many Changes followed by one Release for drags.
    fn handle(
        &mut self,
        event: &SliderEvent,
        occurrence: Option<PlaybackId>,
        duration: Duration,
    ) -> Option<Duration> {
        match *event {
            SliderEvent::Change(SliderValue::Single(value))
                if value.is_finite() && !duration.is_zero() =>
            {
                let current = occurrence?;
                // Keep the first occurrence for the entire gesture, including
                // changes received after an automatic or manual track switch.
                let (owner, percent) = self.drag.get_or_insert((current, value));
                if *owner == current {
                    *percent = value;
                }
                None
            }
            SliderEvent::Release(SliderValue::Single(value)) => {
                let (owner, _) = self.drag.take()?;
                if Some(owner) != occurrence || duration.is_zero() || !value.is_finite() {
                    return None;
                }
                Some(target(duration, value))
            }
            _ => {
                self.drag = None;
                None
            }
        }
    }

    pub(super) fn position(
        &self,
        occurrence: Option<PlaybackId>,
        duration: Duration,
    ) -> Option<Duration> {
        let (owner, percent) = self.drag?;
        (Some(owner) == occurrence && !duration.is_zero()).then(|| target(duration, percent))
    }

    fn sync(
        &self,
        slider: &Entity<SliderState>,
        occurrence: Option<PlaybackId>,
        playback: &PlaybackState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let duration = playback.duration.unwrap_or_default();
        if self.position(occurrence, duration).is_some() {
            return;
        }
        slider.update(cx, |slider, cx| {
            let step = step_percent(duration);
            if slider.step_value() != step {
                slider.set_step(step, window, cx);
            }
            if let Some(value) = slider_update(slider.value().end(), playback.position, duration) {
                slider.set_value(value, window, cx);
            }
        });
    }
}

fn target(duration: Duration, percent: f32) -> Duration {
    duration.mul_f64(f64::from(percent.clamp(0.0, 100.0)) / 100.0)
}

// Preserve the existing 0.1% granularity for songs, but never make a step
// longer than one second for podcasts, concerts and other long tracks.
fn step_percent(duration: Duration) -> f32 {
    (100.0 / duration.as_secs_f32().max(1.0)).min(0.1)
}

fn slider_update(current: f32, position: Duration, duration: Duration) -> Option<f32> {
    let percent = if duration.is_zero() {
        0.0
    } else {
        (position.as_secs_f64() / duration.as_secs_f64() * 100.0).clamp(0.0, 100.0) as f32
    };
    let difference = (current - percent).abs();
    let drift_seconds = difference / 100.0 * duration.as_secs_f32();
    // Bound drift by time as well as percentage. A 0.5% threshold alone
    // leaves a two-hour recording's thumb stationary for up to 36 seconds.
    (current != percent
        && (!current.is_finite()
            || percent == 0.0
            || percent == 100.0
            || difference >= 0.1
            || drift_seconds >= 0.25))
        .then_some(percent)
}

impl NavidromeApp {
    pub(in crate::app) fn handle_seek_slider(
        &mut self,
        event: &SliderEvent,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, SliderEvent::Release(_)) {
            self.sync_gapless_transition();
        }
        let duration = self
            .playback_timeline()
            .and_then(|t| t.duration)
            .unwrap_or_default();
        if let Some(position) =
            self.seek_preview
                .handle(event, self.state.occurrence.id(), duration)
        {
            self.seek_playback(position);
        }
        cx.notify();
    }

    pub(in crate::app) fn sync_seek_slider(
        &mut self,
        playback: &PlaybackState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let duration = playback.duration.unwrap_or_default();
        if duration.is_zero() || !window.is_window_active() {
            self.seek_preview.drag = None;
        }
        self.seek_preview.sync(
            &self.playback_slider,
            self.state.occurrence.id(),
            playback,
            window,
            cx,
        );
    }
}

#[cfg(test)]
mod tests;
