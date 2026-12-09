use super::*;

#[test]
fn large_window_uses_full_size_hero() {
    let sizes = hero_sizes(1280.0, 820.0, false, false);
    assert_eq!(sizes.cover, 220.0);
    assert_eq!(sizes.title, 40.0);
    assert_eq!(hero_sizes(1280.0, 820.0, true, false).cover, 150.0);
    assert_eq!(hero_sizes(1280.0, 820.0, false, true).cover, 264.0);
}

#[test]
fn narrow_or_short_window_shrinks_the_hero() {
    for (width, height) in [(1039.0, 820.0), (1280.0, 759.0), (900.0, 600.0)] {
        let sizes = hero_sizes(width, height, false, false);
        assert_eq!(sizes.cover, 140.0, "{width}x{height}");
        assert_eq!(sizes.title, 28.0, "{width}x{height}");
        assert_eq!(hero_sizes(width, height, true, false).cover, 110.0);
        assert_eq!(hero_sizes(width, height, false, true).cover, 192.0);
    }
}

#[test]
fn exact_thresholds_stay_full_size() {
    assert_eq!(hero_sizes(1040.0, 760.0, false, false).cover, 220.0);
    assert_eq!(hero_sizes(1040.0, 760.0, false, true).cover, 264.0);
}

#[test]
fn hero_collapse_uses_hysteresis_and_requires_scroll_overflow() {
    // Short lists never collapse, avoiding viewport-resize oscillation.
    assert!(!next_hero_collapsed(false, 80.0, 120.0));
    // Long lists collapse past the threshold and stay collapsed above the expand threshold.
    assert!(!next_hero_collapsed(false, 47.0, 400.0));
    assert!(next_hero_collapsed(false, 48.0, 400.0));
    assert!(next_hero_collapsed(true, 30.0, 400.0));
    assert!(next_hero_collapsed(true, 13.0, 400.0));
    // Scrolling back near the top expands again.
    assert!(!next_hero_collapsed(true, 12.0, 400.0));
    assert!(!next_hero_collapsed(true, 0.0, 400.0));
}
