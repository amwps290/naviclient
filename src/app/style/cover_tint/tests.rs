use gpui_kit::hsla;

use super::*;
use crate::app::covers::artwork::contrast_ratio;
use crate::app::style::tokens::{DARK, LIGHT};

const SURFACES: [TintSurface; 4] = [
    TintSurface::HomeFeature,
    TintSurface::DetailHeader,
    TintSurface::NowPlaying,
    TintSurface::MiniPlayer,
];

#[test]
fn text_stays_readable_on_every_cover_color() {
    for (palette, dark) in [(LIGHT.resolve(), false), (DARK.resolve(), true)] {
        for surface in SURFACES {
            for hue in (0..36).map(|step| step as f32 / 36.0) {
                for saturation in [0.0, 0.3, 0.6, 1.0] {
                    for lightness in [0.02, 0.5, 0.98] {
                        let color = hsla(hue, saturation, lightness, 1.0);
                        let (start, end) =
                            cover_tint(surface, Some((color, color)), palette.page, dark).unwrap();
                        for background in [start, end] {
                            for text in [palette.text, palette.text_secondary] {
                                let ratio = contrast_ratio(text, background);
                                assert!(
                                    ratio >= 4.5,
                                    "{surface:?} dark={dark} h={hue} s={saturation} l={lightness}: {ratio:.2}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn missing_palette_produces_no_tint() {
    let page = LIGHT.resolve().page;
    assert!(cover_tint(TintSurface::DetailHeader, None, page, false).is_none());
    assert!(cover_tint(TintSurface::NowPlaying, None, page, true).is_none());
}

#[test]
fn hue_survives_normalization() {
    let page = LIGHT.resolve().page;
    let red = hsla(0.0, 1.0, 0.05, 1.0);
    let (start, _) = cover_tint(TintSurface::NowPlaying, Some((red, red)), page, false).unwrap();
    let rgb = start.to_rgb();
    assert!(rgb.r > rgb.g && rgb.r > rgb.b);
}

#[test]
fn grey_covers_stay_neutral() {
    let page = LIGHT.resolve().page;
    let grey = hsla(0.0, 0.0, 0.5, 1.0);
    let (start, _) = cover_tint(TintSurface::NowPlaying, Some((grey, grey)), page, false).unwrap();
    let (tinted, base) = (start.to_rgb(), page.to_rgb());
    assert!(tinted.r < base.r);
}

#[test]
fn ambient_palette_crossfades_across_tracks_and_stops_when_settled() {
    let start = Instant::now();
    let warm = (hsla(0.95, 0.5, 0.5, 1.0), hsla(0.98, 0.6, 0.5, 1.0));
    let cool = (hsla(0.05, 0.4, 0.4, 1.0), hsla(0.02, 0.5, 0.4, 1.0));
    let mut transition = AmbientPaletteTransition::new(Duration::from_millis(400));

    // Initial palette applies immediately without redraw churn.
    transition.set_target(Some(warm), start);
    assert_eq!(transition.current(), Some(warm));
    assert!(!transition.tick(start + Duration::from_millis(50), true));

    // Switching to another track interpolates along the shortest hue arc (0.95 -> 0.05 via 0.0).
    transition.set_target(Some(cool), start);
    assert!(transition.tick(start + Duration::from_millis(120), true));
    let mid = transition.current().unwrap();
    assert!(
        mid.0.h >= 0.95 || mid.0.h <= 0.05,
        "expected shortest-arc hue wrap, got {}",
        mid.0.h
    );

    // Reaching the duration settles exactly on the target and stops redrawing.
    assert!(transition.tick(start + Duration::from_millis(400), true));
    assert_eq!(transition.current(), Some(cool));
    assert!(!transition.tick(start + Duration::from_millis(450), true));
}

#[test]
fn ambient_palette_snaps_when_window_is_hidden() {
    let start = Instant::now();
    let a = (hsla(0.1, 0.5, 0.5, 1.0), hsla(0.2, 0.5, 0.5, 1.0));
    let b = (hsla(0.6, 0.5, 0.5, 1.0), hsla(0.7, 0.5, 0.5, 1.0));
    let mut transition = AmbientPaletteTransition::new(Duration::from_millis(400));
    transition.set_target(Some(a), start);
    transition.set_target(Some(b), start);

    assert!(!transition.tick(start + Duration::from_millis(50), false));
    assert_eq!(transition.current(), Some(b));
}
