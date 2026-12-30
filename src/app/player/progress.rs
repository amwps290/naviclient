//! Playback progress, buffered range, stall feedback and retry errors.

use crate::app::prelude::*;

impl NavidromeApp {
    pub(super) fn player_feedback(
        &self,
        playback: &PlaybackState,
        accent: Hsla,
        narrow: bool,
        cx: &Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        playback_feedback(
            playback,
            accent,
            narrow,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.retry_current_track();
                cx.notify();
            }),
            cx,
        )
    }

    pub(super) fn render_player_progress(
        &self,
        playback: &PlaybackState,
        accent: Hsla,
        muted: Hsla,
        inline_status: Option<gpui_kit::AnyElement>,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let duration = playback.duration.unwrap_or_default();
        ProgressStrip {
            slider: Slider::new(&self.playback_slider)
                .disabled(duration.is_zero() || self.state.occurrence.id().is_none()),
            preview: self
                .seek_preview
                .position(self.state.occurrence.id(), duration),
            remaining: self.config.show_remaining_time,
            accent,
            muted,
        }
        .render(
            playback,
            inline_status,
            cx.listener(|this, _, _, cx| {
                this.toggle_remaining_time(cx);
            }),
            cx,
        )
    }
}

pub(super) struct ProgressStrip {
    pub slider: Slider,
    pub preview: Option<Duration>,
    pub remaining: bool,
    pub accent: Hsla,
    pub muted: Hsla,
}

impl ProgressStrip {
    pub(super) fn render(
        self,
        playback: &PlaybackState,
        inline_status: Option<gpui_kit::AnyElement>,
        on_toggle: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
        cx: &App,
    ) -> gpui_kit::AnyElement {
        let Self {
            slider,
            preview,
            remaining,
            accent,
            muted,
        } = self;
        let duration = playback.duration.unwrap_or_default();
        let position = preview.unwrap_or(playback.position);
        let buffered_percent = if duration.is_zero() {
            0.0
        } else {
            (playback.buffered.as_secs_f32() / duration.as_secs_f32() * 100.0).clamp(0.0, 100.0)
        };
        let duration_label = format_duration_or_remaining(position, duration, remaining);
        let duration_tooltip: SharedString = if remaining {
            t!("Show total duration")
        } else {
            t!("Show remaining time")
        }
        .into();
        h_flex()
            .w_full()
            .min_w_0()
            .h(px(24.0))
            .debug_selector(|| "player-progress".into())
            .items_center()
            .gap_2()
            .text_xs()
            .text_color(muted)
            .children(inline_status)
            .child(
                div()
                    .flex_none()
                    .min_w(px(40.0))
                    .text_right()
                    .when(preview.is_some(), |this| this.text_color(accent))
                    .child(format_playback(position)),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .mx_1()
                    .h_6()
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px(9.0))
                            .h_1p5()
                            .w(relative(buffered_percent / 100.0))
                            .rounded_full()
                            .bg(accent.opacity(0.24)),
                    )
                    .child(
                        slider
                            .accessibility_label(t!("Playback position"))
                            .w_full()
                            .bg(accent)
                            .text_color(accent)
                            .rounded_full(),
                    ),
            )
            .child(
                div()
                    .id("player-duration-toggle")
                    .flex_none()
                    .min_w(px(44.0))
                    .cursor_pointer()
                    .rounded(px(tokens::radius::CONTROL))
                    .px_1()
                    .hover(|style| style.bg(palette(cx).ghost_hover))
                    .tooltip(move |window, cx| {
                        Tooltip::new(duration_tooltip.clone()).build(window, cx)
                    })
                    .on_click(on_toggle)
                    .child(duration_label),
            )
            .into_any_element()
    }
}

pub(in crate::app) fn format_duration_or_remaining(
    position: Duration,
    duration: Duration,
    show_remaining: bool,
) -> String {
    if show_remaining && !duration.is_zero() {
        let remaining = duration.saturating_sub(position);
        format!("-{}", format_playback(remaining))
    } else {
        format_playback(duration)
    }
}

/// The dock puts feedback in the track subtitle; fullscreen keeps it inline.
/// An actionable failure takes priority over any residual buffering state.
pub(super) fn playback_feedback(
    playback: &PlaybackState,
    accent: Hsla,
    narrow: bool,
    on_retry: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Option<gpui_kit::AnyElement> {
    if let Some(error) = &playback.error {
        return Some(render_playback_error_chip(error, narrow, on_retry, cx));
    }
    playback.stall.map(|stall| render_stall_chip(stall, accent))
}

/// 播放中数据停止到达时的紧凑提示：转圈图标 + 已等待秒数。
/// 目的不是报错，而是让用户立刻分清「在等网络」与「卡死」。
fn render_stall_chip(stall: Duration, accent: Hsla) -> gpui_kit::AnyElement {
    let seconds = stall.as_secs();
    let label = if seconds >= 2 {
        t!("Buffering %{seconds}s", seconds = seconds).to_string()
    } else {
        t!("Buffering").to_string()
    };
    h_flex()
        .id("player-stall")
        .debug_selector(|| "player-stall".into())
        .min_w_0()
        .max_w_full()
        .h(px(20.0))
        .px_1p5()
        .gap_1()
        .items_center()
        .rounded(px(tokens::radius::CONTROL))
        .bg(accent.opacity(0.10))
        .text_size(px(12.0))
        .text_color(accent)
        .child(
            Icon::new(KitIcon::LoaderCircle)
                .with_size(px(11.0))
                .with_animation(
                    "player-stall-spinner",
                    Animation::new(motion::SPINNER).repeat(),
                    |icon, delta| icon.transform(Transformation::rotate(percentage(delta))),
                ),
        )
        .child(div().min_w_0().truncate().child(label))
        .into_any_element()
}

/// The summary may shrink but the retry target must stay visible. The button
/// stops clicks from also triggering the parent track's Now Playing action.
fn render_playback_error_chip(
    error: &str,
    narrow: bool,
    on_retry: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> gpui_kit::AnyElement {
    let summary = error.split_once(": ").map_or(error, |(summary, _)| summary);
    let tooltip = error.to_owned();
    let retry = ghost_button("player-retry")
        .debug_selector(|| "player-retry".into())
        .xsmall()
        .h(px(20.0))
        .px_1()
        .flex_none()
        .accessibility_label(t!("Retry"))
        .tooltip(format!("{} · {error}", t!("Retry")))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(on_retry);
    let retry = if narrow {
        retry.icon(AppIcon::Refresh)
    } else {
        retry.label(t!("Retry"))
    };
    h_flex()
        .id("player-error")
        .debug_selector(|| "player-error".into())
        .min_w_0()
        .max_w_full()
        .h(px(20.0))
        .gap_1()
        .items_center()
        .text_size(px(12.0))
        .text_color(cx.theme().danger)
        .child(Icon::new(KitIcon::TriangleAlert).with_size(px(11.0)))
        .child(
            div()
                .id("player-error-text")
                .min_w_0()
                .max_w(px(150.0))
                .truncate()
                .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                .child(summary.to_owned()),
        )
        .child(retry)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remaining_time_formats_negative_and_clamps_past_end() {
        assert_eq!(
            format_duration_or_remaining(Duration::from_secs(65), Duration::from_secs(200), false),
            "3:20"
        );
        assert_eq!(
            format_duration_or_remaining(Duration::from_secs(65), Duration::from_secs(200), true),
            "-2:15"
        );
        assert_eq!(
            format_duration_or_remaining(Duration::from_secs(240), Duration::from_secs(200), true),
            "-0:00"
        );
        assert_eq!(
            format_duration_or_remaining(Duration::from_secs(10), Duration::ZERO, true),
            "0:00"
        );
    }
}
