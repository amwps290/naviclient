//! Soft cover-colored backgrounds for content surfaces. Cover colors are
//! normalized first, so any artwork keeps the text above it readable.

use std::time::{Duration, Instant};

use gpui_kit::{hsla, linear_color_stop, linear_gradient, Background, Hsla};

use super::motion;

const MAX_SATURATION: f32 = 0.6;
const LIGHT_LIGHTNESS: f32 = 0.62;
const DARK_LIGHTNESS: f32 = 0.42;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum TintSurface {
    HomeFeature,
    DetailHeader,
    NowPlaying,
    MiniPlayer,
}

impl TintSurface {
    fn strengths(self, dark: bool) -> (f32, f32) {
        match (self, dark) {
            (Self::HomeFeature, false) => (0.24, 0.18),
            (Self::HomeFeature, true) => (0.18, 0.14),
            (Self::DetailHeader, false) => (0.22, 0.22),
            (Self::DetailHeader, true) => (0.18, 0.18),
            (Self::NowPlaying, false) => (0.26, 0.20),
            (Self::NowPlaying, true) => (0.20, 0.16),
            (Self::MiniPlayer, false) => (0.30, 0.24),
            (Self::MiniPlayer, true) => (0.24, 0.20),
        }
    }
}

fn normalize(color: Hsla, dark: bool) -> Hsla {
    hsla(
        color.h,
        color.s.min(MAX_SATURATION),
        if dark {
            DARK_LIGHTNESS
        } else {
            LIGHT_LIGHTNESS
        },
        1.0,
    )
}

pub(in crate::app) fn cover_tint(
    surface: TintSurface,
    palette: Option<(Hsla, Hsla)>,
    page: Hsla,
    dark: bool,
) -> Option<(Hsla, Hsla)> {
    let (base, accent) = palette?;
    let (base_strength, accent_strength) = surface.strengths(dark);
    Some((
        page.blend(normalize(base, dark).opacity(base_strength)),
        page.blend(normalize(accent, dark).opacity(accent_strength)),
    ))
}

pub(in crate::app) fn tint_background(
    tint: Option<(Hsla, Hsla)>,
    fallback: Hsla,
    angle: f32,
) -> Background {
    match tint {
        Some((start, end)) => linear_gradient(
            angle,
            linear_color_stop(start, 0.0),
            linear_color_stop(end, 1.0),
        ),
        None => fallback.into(),
    }
}

/// Shortest-arc HSLA interpolation so hue transitions across 0/1 wrap smoothly.
fn lerp_hsla(from: Hsla, to: Hsla, t: f32) -> Hsla {
    let mut dh = to.h - from.h;
    if dh > 0.5 {
        dh -= 1.0;
    } else if dh < -0.5 {
        dh += 1.0;
    }
    let h = (from.h + dh * t).rem_euclid(1.0);
    hsla(
        h,
        motion::lerp(from.s, to.s, t),
        motion::lerp(from.l, to.l, t),
        motion::lerp(from.a, to.a, t),
    )
}

fn lerp_palette(from: (Hsla, Hsla), to: (Hsla, Hsla), t: f32) -> (Hsla, Hsla) {
    (lerp_hsla(from.0, to.0, t), lerp_hsla(from.1, to.1, t))
}

/// Smoothly crossfades the active cover palette between tracks while staying
/// completely idle (zero redraws) once settled or when the window is hidden.
#[derive(Clone, Debug)]
pub(in crate::app) struct AmbientPaletteTransition {
    from: Option<(Hsla, Hsla)>,
    to: Option<(Hsla, Hsla)>,
    current: Option<(Hsla, Hsla)>,
    started_at: Option<Instant>,
    duration: Duration,
}

impl Default for AmbientPaletteTransition {
    fn default() -> Self {
        Self::new(motion::AMBIENT)
    }
}

impl AmbientPaletteTransition {
    pub(in crate::app) fn new(duration: Duration) -> Self {
        Self {
            from: None,
            to: None,
            current: None,
            started_at: None,
            duration,
        }
    }

    pub(in crate::app) fn set_target(&mut self, target: Option<(Hsla, Hsla)>, now: Instant) {
        if self.to == target {
            return;
        }
        match (self.current, target) {
            (Some(current), Some(next)) => {
                self.from = Some(current);
                self.to = Some(next);
                self.started_at = Some(now);
            }
            (None, Some(next)) => {
                self.from = Some(next);
                self.to = Some(next);
                self.current = Some(next);
                self.started_at = None;
            }
            (_, None) => {
                self.from = None;
                self.to = None;
                self.current = None;
                self.started_at = None;
            }
        }
    }

    /// Advances the palette interpolation. Returns `true` only when a frame
    /// actually changed, keeping idle/hidden redraws at zero.
    pub(in crate::app) fn tick(&mut self, now: Instant, visible: bool) -> bool {
        let (Some(started_at), Some(from), Some(to)) = (self.started_at, self.from, self.to) else {
            return false;
        };
        if !visible || self.duration.is_zero() {
            self.current = Some(to);
            self.from = Some(to);
            self.started_at = None;
            return false;
        }
        let elapsed = now.saturating_duration_since(started_at);
        let raw = (elapsed.as_secs_f32() / self.duration.as_secs_f32()).clamp(0.0, 1.0);
        let eased = motion::ease_out_cubic(raw);
        let next = if raw >= 1.0 {
            self.started_at = None;
            self.from = Some(to);
            to
        } else {
            lerp_palette(from, to, eased)
        };
        let changed = self.current != Some(next);
        self.current = Some(next);
        changed
    }

    pub(in crate::app) fn current(&self) -> Option<(Hsla, Hsla)> {
        self.current
    }
}

#[cfg(test)]
mod tests;
