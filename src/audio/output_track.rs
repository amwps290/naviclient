//! Prepared-track diagnostics and per-track output processing before handoff.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rodio::{ChannelCount, Sample, SampleRate, Source};

use super::decoder::PreparedStream;
use super::error::SharedStreamError;
use super::loudness_meter::{Loudness, LoudnessMeter};
use super::output::normalize_for_output;
use super::stream_cache::BufferProgress;
use super::stream_control::StreamControl;

type OutputSource = Box<dyn Source<Item = Sample> + Send>;

/// 切换响度归一模式时的平滑过渡样本数（48 kHz 立体声约 5 ms），避免爆音。
const GAIN_RAMP_SAMPLES: usize = 512;

/// 归一化增益安全夹逼，避免 NaN 或极端值破坏音频输出。
pub(super) fn clamp_gain(gain: f32) -> f32 {
    if gain.is_finite() {
        gain.clamp(0.1, 4.0)
    } else {
        1.0
    }
}

/// 可在播放中途热更新的 ReplayGain 增益句柄，不中断当前输出流。
#[derive(Clone)]
pub(super) struct GainHandle(Arc<AtomicU32>);

impl GainHandle {
    pub(super) fn new(gain: f32) -> Self {
        Self(Arc::new(AtomicU32::new(clamp_gain(gain).to_bits())))
    }

    pub(super) fn set(&self, gain: f32) {
        self.0.store(clamp_gain(gain).to_bits(), Ordering::Relaxed);
    }

    #[cfg(test)]
    pub(super) fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
}

struct LiveGain<S> {
    inner: S,
    handle: GainHandle,
    current: f32,
    target_bits: u32,
    step: f32,
    ramp_remaining: usize,
}

impl<S> LiveGain<S> {
    fn new(inner: S, handle: GainHandle) -> Self {
        let target_bits = handle.0.load(Ordering::Relaxed);
        Self {
            inner,
            handle,
            current: f32::from_bits(target_bits),
            target_bits,
            step: 0.0,
            ramp_remaining: 0,
        }
    }
}

impl<S: Source> Iterator for LiveGain<S> {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        let sample = self.inner.next()?;
        let latest_bits = self.handle.0.load(Ordering::Relaxed);
        if latest_bits != self.target_bits {
            self.target_bits = latest_bits;
            let target = f32::from_bits(latest_bits);
            if self.current.is_finite() && target.is_finite() {
                self.step = (target - self.current) / GAIN_RAMP_SAMPLES as f32;
                self.ramp_remaining = GAIN_RAMP_SAMPLES;
            } else {
                self.current = target;
                self.ramp_remaining = 0;
            }
        }
        if self.ramp_remaining > 0 {
            self.ramp_remaining -= 1;
            if self.ramp_remaining == 0 {
                self.current = f32::from_bits(self.target_bits);
            } else {
                self.current += self.step;
            }
        }
        Some(sample * self.current)
    }
}

impl<S: Source> Source for LiveGain<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }

    fn channels(&self) -> ChannelCount {
        self.inner.channels()
    }

    fn sample_rate(&self) -> SampleRate {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
}

#[derive(Clone)]
pub(super) struct TrackInfo {
    pub(super) duration: Option<Duration>,
    pub(super) error: SharedStreamError,
    pub(super) buffer: Arc<BufferProgress>,
    pub(super) control: Arc<StreamControl>,
    pub(super) loudness: Loudness,
    pub(super) gain: GainHandle,
}

pub(super) struct OutputTrack {
    source: OutputSource,
    pub(super) info: TrackInfo,
}

impl OutputTrack {
    pub(super) fn new(
        stream: PreparedStream,
        gain: f32,
        channels: ChannelCount,
        rate: SampleRate,
        eq: crate::audio::eq::EqHandle,
        // 复用已有累加器：seek 会重建输出源，若换成新的，最终记录的响度
        // 就只覆盖 seek 之后那一段。
        loudness: Loudness,
    ) -> Self {
        let gain_handle = GainHandle::new(gain);
        let info = TrackInfo {
            duration: stream.duration,
            error: stream.error,
            buffer: stream.buffer_progress,
            control: stream.source.control().clone(),
            loudness,
            gain: gain_handle.clone(),
        };
        let metered = LoudnessMeter::new(stream.source, info.loudness.clone());
        // 均衡插在 ReplayGain 增益之后、输出归一化之前：
        // 音轨原生采样率下滤波，且不影响响度测量。
        let equalized = crate::audio::eq::Equalizer::new(LiveGain::new(metered, gain_handle), eq);
        Self {
            source: Box::new(normalize_for_output(equalized, channels, rate)),
            info,
        }
    }

    pub(super) fn next_sample(&mut self) -> Option<Sample> {
        self.source.next()
    }

    #[cfg(test)]
    pub(super) fn into_source(self) -> OutputSource {
        self.source
    }
}

#[cfg(test)]
mod tests;
