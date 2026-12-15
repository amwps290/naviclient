//! Shared motion tokens, spring curves, and interpolation helpers.

use std::time::Duration;

use gpui_kit::SpringConfig;

/// Quick micro-interaction duration (hover reveals, popovers, icon feedback).
pub(in crate::app) const FAST: Duration = Duration::from_millis(150);

/// Standard UI transition duration (drawers, overlays, panels, view fades).
pub(in crate::app) const STANDARD: Duration = Duration::from_millis(220);

/// Slightly emphasized transition (lyric focus, active highlight).
pub(in crate::app) const EMPHASIZED: Duration = Duration::from_millis(260);

/// Slow ambient color crossfade between tracks.
pub(in crate::app) const AMBIENT: Duration = Duration::from_millis(480);

/// Continuous spinner revolution period.
pub(in crate::app) const SPINNER: Duration = Duration::from_millis(900);

/// Snappy, near-critically damped spring for sliding indicators and pills.
pub(in crate::app) const SNAPPY_SPRING: SpringConfig = SpringConfig::new(520.0, 38.0, 1.0);

/// Smooth, critically damped spring for sidebar and panel geometry.
pub(in crate::app) const PANEL_SPRING: SpringConfig = SpringConfig::new(420.0, 40.0, 1.0);

/// Gentle, responsive spring for data bars and chart transitions.
pub(in crate::app) const CHART_SPRING: SpringConfig = SpringConfig::new(300.0, 30.0, 1.0);

/// Linear interpolation between `a` and `b`.
#[inline]
pub(in crate::app) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Smooth cubic ease-out for fades and exits.
#[inline]
pub(in crate::app) fn ease_out_cubic(t: f32) -> f32 {
    let clamped = t.clamp(0.0, 1.0);
    let inv = 1.0 - clamped;
    1.0 - inv * inv * inv
}

/// Soft pulse peaking once around `t = 0.35`, returning cleanly to 0 at `t = 1.0`.
#[inline]
pub(in crate::app) fn pop_curve(t: f32) -> f32 {
    let clamped = t.clamp(0.0, 1.0);
    (clamped * std::f32::consts::PI).sin() * (1.0 - clamped * 0.35)
}
