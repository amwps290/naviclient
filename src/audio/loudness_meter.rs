//! Cumulative raw-sample loudness, independent of devices and output effects.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use rodio::{ChannelCount, Sample, SampleRate, Source};

/// 每个分析块的时长。100 ms 与 EBU R128 的短块量级一致：静音、淡入淡出、
/// 长前奏能单独成块被门限剔除，块又不会太短导致读数抖动。
const BLOCK: Duration = Duration::from_millis(100);
/// 绝对门限（dBFS）：低于此值的块按静音处理，不参与平均。
const ABSOLUTE_GATE_DB: f32 = -70.0;
/// 相对门限（dB）：比整体平均低 10 dB 以上的块剔除。
/// 少了这一层，安静前奏/间奏/尾奏会把整首拉低，导致过度放大。
const RELATIVE_GATE_DB: f32 = -10.0;
/// 块数量上限；超出后两两合并，保留整首覆盖同时不无限增长。
const MAX_BLOCKS: usize = 12_000;

fn power(loudness_db: f32) -> f32 {
    10f32.powf(loudness_db / 10.0)
}

fn power_db(power: f32) -> f32 {
    if power > 1e-10 {
        10.0 * power.log10()
    } else {
        -100.0
    }
}

/// 一次播放累计的分块响度。
///
/// 只在块边界追加，因此 seek 后新建的 meter 会继续追加到**同一个**累加器。
/// 之前每次 seek 都替换读取槽，最终记录只覆盖 seek 之后那一段：seek 到安静
/// 尾奏时整首会被算成 -34 dB，下次播放就被放大到上限。
#[derive(Debug, Default)]
pub(super) struct LoudnessAccumulator {
    blocks: Vec<f32>,
    peak: f32,
    /// 实际分析过的原始 100 ms 块总数（压缩时不减半），用于判断测量覆盖度。
    total_blocks: u32,
}

impl LoudnessAccumulator {
    pub(super) fn push_block(&mut self, loudness_db: f32, peak: f32) {
        self.peak = self.peak.max(peak);
        self.total_blocks = self.total_blocks.saturating_add(1);
        self.blocks.push(loudness_db);
        if self.blocks.len() > MAX_BLOCKS {
            self.blocks = self
                .blocks
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&[a, b]| power_db((power(a) + power(b)) * 0.5))
                .collect();
        }
    }

    pub(super) fn measured_blocks(&self) -> u32 {
        self.total_blocks
    }

    /// 门限后的整首响度（dBFS）与峰值；还没有任何块时返回 `(0.0, 0.0)`。
    pub(super) fn reading(&self) -> (f32, f32) {
        if self.blocks.is_empty() {
            return (0.0, 0.0);
        }
        // 第一遍：绝对门限内的平均功率，作为相对门限的基准。
        let (mut sum, mut count) = (0.0f32, 0usize);
        for &block in &self.blocks {
            if block > ABSOLUTE_GATE_DB {
                sum += power(block);
                count += 1;
            }
        }
        if count == 0 {
            return (-100.0, self.peak);
        }
        let mean = sum / count as f32;
        let relative_gate = mean * power(RELATIVE_GATE_DB);
        // 第二遍：剔除远低于平均的块后再求平均。
        let (mut gated_sum, mut gated_count) = (0.0f32, 0usize);
        for &block in &self.blocks {
            if block <= ABSOLUTE_GATE_DB {
                continue;
            }
            let block_power = power(block);
            if block_power < relative_gate {
                continue;
            }
            gated_sum += block_power;
            gated_count += 1;
        }
        let gated = if gated_count == 0 {
            mean
        } else {
            gated_sum / gated_count as f32
        };
        (power_db(gated), self.peak)
    }

    #[cfg(test)]
    pub(super) fn with_reading(loudness_db: f32, peak: f32) -> Loudness {
        let mut accumulator = Self::default();
        accumulator.push_block(loudness_db, peak);
        Arc::new(Mutex::new(accumulator))
    }

    #[cfg(test)]
    pub(super) fn blocks(&self) -> &[f32] {
        &self.blocks
    }
}

pub(super) type Loudness = Arc<Mutex<LoudnessAccumulator>>;

pub(super) struct LoudnessMeter<S> {
    inner: S,
    shared: Loudness,
    block_samples: u64,
    block_target: u64,
    sum_squares: f64,
    peak: f32,
}

impl<S: Source> LoudnessMeter<S> {
    pub(super) fn new(inner: S, shared: Loudness) -> Self {
        let block_target = block_samples(&inner);
        Self {
            inner,
            shared,
            block_samples: 0,
            block_target,
            sum_squares: 0.0,
            peak: 0.0,
        }
    }
}

/// 一个分析块包含多少个交织样本。
fn block_samples<S: Source>(source: &S) -> u64 {
    let rate = u64::from(source.sample_rate().get());
    let channels = u64::from(source.channels().get());
    let samples = rate.saturating_mul(channels) * BLOCK.as_millis() as u64 / 1000;
    samples.max(1)
}

impl<S: Source> Iterator for LoudnessMeter<S> {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        let sample = self.inner.next()?;
        let value = f64::from(sample);
        self.sum_squares += value * value;
        self.block_samples += 1;
        self.peak = self.peak.max(sample.abs());
        if self.block_samples >= self.block_target {
            let rms = (self.sum_squares / self.block_samples as f64).sqrt();
            let db = if rms > 1e-6 {
                (20.0 * rms.log10()) as f32
            } else {
                -100.0
            };
            if let Ok(mut shared) = self.shared.lock() {
                shared.push_block(db, self.peak);
            }
            self.sum_squares = 0.0;
            self.block_samples = 0;
        }
        Some(sample)
    }
}

impl<S: Source> Source for LoudnessMeter<S> {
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

#[cfg(test)]
mod tests;
