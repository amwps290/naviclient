use super::*;
use rodio::buffer::SamplesBuffer;

fn source(samples: Vec<f32>, channels: u16, rate: u32) -> SamplesBuffer {
    SamplesBuffer::new(
        ChannelCount::new(channels).unwrap(),
        SampleRate::new(rate).unwrap(),
        samples,
    )
}

fn blocks(shared: &Loudness) -> usize {
    shared.lock().unwrap().blocks().len()
}

#[test]
fn blocks_are_published_on_exact_analysis_boundaries() {
    let shared = Loudness::default();
    // 44.1 kHz mono, 100 ms block -> 4410 interleaved samples.
    let samples = [vec![0.5; 4410], vec![1.0; 4410]].concat();
    let mut meter = LoudnessMeter::new(source(samples, 1, 44_100), shared.clone());
    for count in 1..=8820 {
        assert!(meter.next().is_some());
        assert_eq!(blocks(&shared), count / 4410);
    }
    let (db, peak) = shared.lock().unwrap().reading();
    // mean power of 0.25 and 1.0 is 0.625
    assert!((db - 10.0 * 0.625f32.log10()).abs() < 0.01, "got {db}");
    assert_eq!(peak, 1.0);
    assert_eq!(meter.next(), None);
}

#[test]
fn a_rebuilt_meter_keeps_appending_to_the_existing_accumulator() {
    let shared = Loudness::default();
    let mut first = LoudnessMeter::new(source(vec![0.5; 4410], 1, 44_100), shared.clone());
    assert_eq!(first.by_ref().count(), 4410);
    // A seek rebuilds the output track and its meter, but the accumulator is
    // shared: the reading must cover the whole song, not just the seek tail.
    let mut second = LoudnessMeter::new(source(vec![1.0; 4410], 1, 44_100), shared.clone());
    assert_eq!(second.by_ref().count(), 4410);
    assert_eq!(blocks(&shared), 2);
}

#[test]
fn silence_stays_at_the_floor_and_contributes_no_gain() {
    let shared = Loudness::default();
    let mut meter = LoudnessMeter::new(source(vec![0.0; 4410], 1, 44_100), shared.clone());
    assert_eq!(meter.by_ref().count(), 4410);
    let (db, peak) = shared.lock().unwrap().reading();
    assert_eq!(db, -100.0);
    assert_eq!(peak, 0.0);
}

#[test]
fn relative_gate_drops_quiet_intro_and_tail_blocks() {
    let mut accumulator = LoudnessAccumulator::default();
    for _ in 0..10 {
        accumulator.push_block(-20.0, 0.9);
    }
    // A quiet intro/outro must not drag the whole-song reading down by 10 dB;
    // without the gate this measures about -23 dBFS and over-amplifies.
    for _ in 0..10 {
        accumulator.push_block(-60.0, 0.9);
    }
    let (db, peak) = accumulator.reading();
    assert!((db - -20.0).abs() < 0.01, "got {db}");
    assert_eq!(peak, 0.9);
}

#[test]
fn absolute_gate_ignores_near_silent_blocks() {
    let mut accumulator = LoudnessAccumulator::default();
    for _ in 0..5 {
        accumulator.push_block(-95.0, 0.001);
    }
    for _ in 0..5 {
        accumulator.push_block(-18.0, 0.7);
    }
    let (db, _) = accumulator.reading();
    assert!((db - -18.0).abs() < 0.01, "got {db}");

    // An untouched accumulator reports "nothing measured"; one that only saw
    // sub-gate blocks reports the floor instead of dividing by zero.
    assert_eq!(LoudnessAccumulator::default().reading(), (0.0, 0.0));
    let mut silent = LoudnessAccumulator::default();
    for _ in 0..3 {
        silent.push_block(-95.0, 0.002);
    }
    assert_eq!(silent.reading(), (-100.0, 0.002));
}

#[test]
fn compaction_keeps_the_block_count_bounded_without_drifting() {
    let mut accumulator = LoudnessAccumulator::default();
    for index in 0..=MAX_BLOCKS {
        accumulator.push_block(-20.0, 0.5 + (index % 2) as f32 * 0.1);
    }
    assert!(accumulator.blocks().len() <= MAX_BLOCKS);
    let total_weight: u32 = accumulator.blocks().iter().map(|&(_, weight)| weight).sum();
    assert_eq!(total_weight, (MAX_BLOCKS + 1) as u32);
    let (db, peak) = accumulator.reading();
    assert!((db - -20.0).abs() < 0.01, "got {db}");
    assert!((peak - 0.6).abs() < 0.001);

    // 压缩后再追加同等时长但更响的后半段，前后两段权重应保持 1:1，不被压缩稀释。
    for _ in 0..(MAX_BLOCKS + 1) {
        accumulator.push_block(-14.0, 0.8);
    }
    let expected = power_db((power(-20.0) + power(-14.0)) * 0.5);
    let (mixed_db, _) = accumulator.reading();
    assert!(
        (mixed_db - expected).abs() < 0.05,
        "expected weighted mean {expected}, got {mixed_db}"
    );
    // 无新块时重复读取直接命中缓存且结果一致。
    assert_eq!(accumulator.reading(), (mixed_db, 0.8));
}

#[test]
fn source_metadata_and_samples_pass_through_unchanged() {
    for channels in [1, 2, 6] {
        for rate in [8_000, 44_100, 96_000] {
            // 最长的一个分析块是 96 kHz × 6 声道 × 100 ms = 57600 样本，
            // 输入必须超过它才会产出至少一个块。
            let input: Vec<_> = [0.0, -0.0, 0.25, -0.5, 1.5, -2.0]
                .into_iter()
                .cycle()
                .take(60_000)
                .collect();
            let shared = Loudness::default();
            let mut reference = source(input.clone(), channels, rate);
            let mut meter = LoudnessMeter::new(source(input, channels, rate), shared.clone());
            loop {
                assert_eq!(meter.current_span_len(), reference.current_span_len());
                assert_eq!(meter.channels(), reference.channels());
                assert_eq!(meter.sample_rate(), reference.sample_rate());
                assert_eq!(meter.total_duration(), reference.total_duration());
                let expected = reference.next();
                assert_eq!(meter.next().map(f32::to_bits), expected.map(f32::to_bits));
                if expected.is_none() {
                    break;
                }
            }
            assert!(blocks(&shared) > 0);
        }
    }
}

#[test]
fn poisoned_shared_slot_does_not_interrupt_samples_or_accumulation() {
    let shared = Loudness::default();
    let poison = shared.clone();
    assert!(std::thread::spawn(move || {
        let _guard = poison.lock().unwrap();
        panic!("injected shared-slot failure");
    })
    .join()
    .is_err());
    let expected: Vec<_> = [0.25, -0.5].into_iter().cycle().take(8820).collect();
    let mut meter = LoudnessMeter::new(source(expected.clone(), 2, 48_000), shared.clone());
    assert_eq!(meter.by_ref().collect::<Vec<_>>(), expected);
    assert!(shared.is_poisoned());
}
