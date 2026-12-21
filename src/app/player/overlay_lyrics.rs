//! Standalone borderless, transparent, always-on-top Desktop Overlay Lyrics window.

use gpui_kit::{
    div, point, px, size, transparent_black, AnyWindowHandle, Context, FocusHandle,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Render,
    StatefulInteractiveElement, Styled, TitlebarOptions, WeakEntity, Window,
    WindowBackgroundAppearance, WindowBounds, WindowControlArea, WindowDecorations, WindowKind,
    WindowOptions,
};

use super::word_lyrics::WordLyrics;
use crate::app::prelude::*;
use crate::models::{Lyrics, WordTimedLine};

const OVERLAY_DEFAULT_WIDTH: f32 = 760.0;
const OVERLAY_BOTTOM_MARGIN: f32 = 36.0;
const OVERLAY_TOOLBAR_SLOT_HEIGHT: f32 = 36.0;
const OVERLAY_VERTICAL_CHROME: f32 = 44.0;
const OVERLAY_POSITION_SAVE_DELAY: Duration = Duration::from_millis(400);
pub(in crate::app) const OVERLAY_MIN_FONT: u16 = 16;
pub(in crate::app) const OVERLAY_MAX_FONT: u16 = 56;
pub(in crate::app) const OVERLAY_FONT_STEP: i16 = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
struct DisplayRect {
    origin: (f32, f32),
    size: (f32, f32),
}

/// Compute the default bottom-centered origin for the desktop lyrics overlay
/// within a display's visible area (above taskbar/dock).
fn default_overlay_origin(display: DisplayRect, overlay_size: (f32, f32)) -> (f32, f32) {
    let x = display.origin.0 + ((display.size.0 - overlay_size.0) * 0.5).max(0.0);
    let y = display.origin.1 + (display.size.1 - overlay_size.1 - OVERLAY_BOTTOM_MARGIN).max(16.0);
    (x.round(), y.round())
}

/// Resolve the overlay origin: keep a saved position when it intersects any
/// visible display; otherwise place it bottom-centered on the primary display.
fn resolve_overlay_origin(
    saved: Option<(i32, i32)>,
    displays: &[DisplayRect],
    overlay_size: (f32, f32),
) -> (f32, f32) {
    if let Some((sx, sy)) = saved {
        let sx = sx as f32;
        let sy = sy as f32;
        let visible_on_any = displays.is_empty()
            || displays.iter().any(|d| {
                let ((dx, dy), (dw, dh)) = (d.origin, d.size);
                // Require at least 80x40 logical px of the overlay to lie inside a display.
                let overlap_x = (sx + overlay_size.0).min(dx + dw) - sx.max(dx);
                let overlap_y = (sy + overlay_size.1).min(dy + dh) - sy.max(dy);
                overlap_x >= 80.0 && overlap_y >= 40.0
            });
        if visible_on_any {
            return (sx, sy);
        }
    }
    if let Some(&display) = displays.first() {
        default_overlay_origin(display, overlay_size)
    } else {
        default_overlay_origin(
            DisplayRect {
                origin: (0.0, 0.0),
                size: (1920.0, 1040.0),
            },
            overlay_size,
        )
    }
}

/// Compute the overlay window height needed to comfortably hold the fixed
/// toolbar slot plus one or two lines at `font_size` without vertical clipping.
pub(in crate::app) fn overlay_window_height(font_size: u16, two_line: bool) -> f32 {
    let font_px = font_size.clamp(OVERLAY_MIN_FONT, OVERLAY_MAX_FONT) as f32;
    let primary_h = (font_px * 1.38).ceil();
    let secondary_h = if two_line {
        (overlay_secondary_font_px(font_px) * 1.38).ceil() + 6.0
    } else {
        0.0
    };
    (OVERLAY_TOOLBAR_SLOT_HEIGHT + OVERLAY_VERTICAL_CHROME + primary_h + secondary_h).max(112.0)
}

fn overlay_secondary_font_px(primary_px: f32) -> f32 {
    (primary_px * 0.65).clamp(13.0, 32.0)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::app) struct OverlayLyricSnapshot {
    pub(in crate::app) primary_text: String,
    pub(in crate::app) primary_words: Option<WordTimedLine>,
    pub(in crate::app) secondary_text: Option<String>,
    pub(in crate::app) position_ms: u64,
    pub(in crate::app) song_title: String,
    pub(in crate::app) song_artist: String,
    pub(in crate::app) paused: bool,
    pub(in crate::app) active: bool,
    pub(in crate::app) word_timing: bool,
    pub(in crate::app) two_line: bool,
    pub(in crate::app) font_size: u16,
    pub(in crate::app) locked: bool,
}

#[derive(Clone, Copy, Debug)]
pub(in crate::app) struct OverlaySnapshotOptions {
    pub(in crate::app) position: Duration,
    pub(in crate::app) paused: bool,
    pub(in crate::app) active: bool,
    pub(in crate::app) word_timing: bool,
    pub(in crate::app) two_line: bool,
    pub(in crate::app) show_translation: bool,
    pub(in crate::app) font_size: u16,
    pub(in crate::app) locked: bool,
}

/// Pure projection of current lyrics + playback position into 1 or 2 overlay lines.
pub(in crate::app) fn build_overlay_snapshot(
    lyrics: Option<&Lyrics>,
    song: Option<&Song>,
    opts: OverlaySnapshotOptions,
) -> OverlayLyricSnapshot {
    let song_title = song.map(|s| s.title.clone()).unwrap_or_default();
    let song_artist = song.map(|s| s.artist.clone()).unwrap_or_default();
    let position_ms = opts.position.as_millis().min(u64::MAX as u128) as u64;

    let mut snap = OverlayLyricSnapshot {
        primary_text: String::new(),
        primary_words: None,
        secondary_text: None,
        position_ms,
        song_title: song_title.clone(),
        song_artist: song_artist.clone(),
        paused: opts.paused,
        active: opts.active,
        word_timing: opts.word_timing,
        two_line: opts.two_line,
        font_size: opts.font_size.clamp(OVERLAY_MIN_FONT, OVERLAY_MAX_FONT),
        locked: opts.locked,
    };

    if let Some(lyrics) = lyrics.filter(|l| !l.lines.is_empty()) {
        if let Some(idx) = lyrics.display_line_index(opts.position) {
            if let Some(line) = lyrics.lines.get(idx) {
                snap.primary_text = line.text.trim().to_string();
                if opts.word_timing {
                    snap.primary_words = line.word_timing.clone();
                }
                if opts.two_line {
                    let translation = opts
                        .show_translation
                        .then(|| {
                            line.translation
                                .as_deref()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(str::to_string)
                        })
                        .flatten();
                    snap.secondary_text = translation.or_else(|| {
                        lyrics
                            .lines
                            .get(idx + 1)
                            .map(|next| next.text.trim().to_string())
                            .filter(|s| !s.is_empty())
                    });
                }
                return snap;
            }
        }
        // Before the first synced timestamp or plain lyrics: show first non-empty line.
        if let Some(first) = lyrics.lines.iter().find(|l| !l.text.trim().is_empty()) {
            snap.primary_text = first.text.trim().to_string();
            return snap;
        }
    }

    if !song_title.is_empty() {
        snap.primary_text = if song_artist.is_empty() {
            song_title
        } else {
            format!("{song_title} — {song_artist}")
        };
    } else {
        snap.primary_text = t!("No track playing").to_string();
    }
    snap
}

#[derive(Default)]
pub(in crate::app) struct OverlayLyricsState {
    window: Option<AnyWindowHandle>,
    view: Option<WeakEntity<DesktopLyricsView>>,
    open_task: Option<gpui_kit::Task<()>>,
    position_save_generation: u64,
    position_dirty: bool,
}

impl OverlayLyricsState {
    pub(in crate::app) fn is_open(&self) -> bool {
        self.window.is_some()
    }
}

pub(in crate::app) struct DesktopLyricsView {
    app: WeakEntity<NavidromeApp>,
    snapshot: OverlayLyricSnapshot,
    hovered: bool,
    focus: FocusHandle,
    last_saved_origin: Option<(i32, i32)>,
    _subscriptions: Vec<Subscription>,
}

impl DesktopLyricsView {
    fn new(
        app: WeakEntity<NavidromeApp>,
        snapshot: OverlayLyricSnapshot,
        initial_origin: (i32, i32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let bounds_sub = cx.observe_window_bounds(window, |this, window, cx| {
            this.remember_window_position(window, cx, false);
        });
        Self {
            app,
            snapshot,
            hovered: false,
            focus: cx.focus_handle(),
            last_saved_origin: Some(initial_origin),
            _subscriptions: vec![bounds_sub],
        }
    }

    fn remember_window_position(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
        immediate: bool,
    ) {
        let origin = window.bounds().origin;
        let x = f32::from(origin.x).round() as i32;
        let y = f32::from(origin.y).round() as i32;
        if !immediate && self.last_saved_origin == Some((x, y)) {
            return;
        }
        self.last_saved_origin = Some((x, y));
        let _ = self.app.update(cx, |app, cx| {
            if immediate {
                app.save_overlay_lyrics_position(x, y);
            } else {
                app.schedule_overlay_lyrics_position_save(x, y, cx);
            }
        });
    }

    fn update_snapshot(
        &mut self,
        snapshot: OverlayLyricSnapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lock_changed = self.snapshot.locked != snapshot.locked;
        let size_changed = self.snapshot.two_line != snapshot.two_line
            || self.snapshot.font_size != snapshot.font_size;
        if self.snapshot == snapshot {
            return;
        }
        self.snapshot = snapshot;
        if lock_changed {
            set_click_through(window, self.snapshot.locked);
        }
        if size_changed {
            let target_h = overlay_window_height(self.snapshot.font_size, self.snapshot.two_line);
            let current_w = f32::from(window.viewport_size().width).max(460.0);
            window.resize(size(px(current_w), px(target_h)));
        }
        cx.notify();
    }

    /// Run a mutation on `NavidromeApp` and immediately reflect the fresh
    /// snapshot on this view using the active `window`, avoiding re-entrant
    /// `AnyWindowHandle::update` calls while this window is handling events.
    fn run_app_action(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        action: impl FnOnce(&mut NavidromeApp, &mut Context<NavidromeApp>),
    ) {
        let updated = self.app.update(cx, |app, cx| {
            action(app, cx);
            app.current_overlay_snapshot()
        });
        if let Ok(snapshot) = updated {
            self.update_snapshot(snapshot, window, cx);
        }
    }
}

impl Render for DesktopLyricsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snap = &self.snapshot;
        let locked = snap.locked;
        let show_chrome = !locked && (self.hovered || window.is_window_hovered());
        let font_px = snap.font_size as f32;
        let secondary_px = overlay_secondary_font_px(font_px);
        let colors = palette(cx);
        let dark = cx.theme().is_dark();

        // Adapt the floating lyrics chrome and text palette to the app's active
        // theme instead of painting a harsh pure-black box.
        let (
            card_bg,
            card_border,
            toolbar_bg,
            toolbar_border,
            separator_color,
            primary_color,
            secondary_color,
            accent_color,
        ) = if dark {
            (
                colors.raised.opacity(0.68),
                colors.border.opacity(0.65),
                colors.raised.opacity(0.92),
                colors.border.opacity(0.85),
                colors.border.opacity(0.75),
                colors.text,
                colors.text_secondary,
                colors.brand,
            )
        } else {
            (
                colors.raised.opacity(0.82),
                colors.border.opacity(0.85),
                colors.raised.opacity(0.95),
                colors.border.opacity(0.92),
                colors.border.opacity(0.85),
                colors.text,
                colors.text_secondary,
                colors.brand,
            )
        };

        // Render each lyric line strictly once (never stack duplicate shadow
        // layers that can diverge in wrapping or layout during resizing).
        let primary_el: gpui_kit::AnyElement = if let Some(words) = snap.primary_words.clone() {
            div()
                .w_full()
                .flex()
                .justify_center()
                .text_center()
                .text_size(px(font_px))
                .font_weight(FontWeight::BOLD)
                .line_height(px(font_px * 1.32))
                .child(WordLyrics::new(
                    words,
                    snap.position_ms,
                    secondary_color,
                    accent_color,
                ))
                .into_any_element()
        } else {
            div()
                .w_full()
                .text_center()
                .text_size(px(font_px))
                .font_weight(FontWeight::BOLD)
                .line_height(px(font_px * 1.32))
                .text_color(primary_color)
                .truncate()
                .child(snap.primary_text.clone())
                .into_any_element()
        };

        let toolbar_slot = h_flex()
            .h(px(OVERLAY_TOOLBAR_SLOT_HEIGHT))
            .w_full()
            .flex_none()
            .items_center()
            .justify_center()
            .when(show_chrome, |this| {
                this.child(
                    h_flex()
                        .id("overlay-lyrics-toolbar")
                        .relative()
                        .h(px(32.0))
                        .px_2p5()
                        .gap_1()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(toolbar_bg)
                        .border_1()
                        .border_color(toolbar_border)
                        .text_color(colors.text)
                        .shadow(vec![box_shadow(
                            px(0.0),
                            px(3.0),
                            px(12.0),
                            px(0.0),
                            colors.text.opacity(if dark { 0.22 } else { 0.10 }),
                        )])
                        // Stop drag initiation on toolbar controls without using `.occlude()`,
                        // because `.occlude()` blocks ancestor hover hitboxes and causes flicker.
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            icon_button(
                                "overlay-prev",
                                PlayerIcon::Previous,
                                t!("Previous"),
                                tokens::ICON_BUTTON_XS,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.run_app_action(window, cx, |app, cx| {
                                        app.advance_queue(false);
                                        cx.notify();
                                    });
                                },
                            )),
                        )
                        .child(
                            icon_button(
                                "overlay-play-pause",
                                if snap.paused || !snap.active {
                                    PlayerIcon::Play
                                } else {
                                    PlayerIcon::Pause
                                },
                                if snap.paused || !snap.active {
                                    t!("Play")
                                } else {
                                    t!("Pause")
                                },
                                tokens::ICON_BUTTON_XS,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.run_app_action(window, cx, |app, cx| {
                                        app.toggle_playback();
                                        cx.notify();
                                    });
                                },
                            )),
                        )
                        .child(
                            icon_button(
                                "overlay-next",
                                PlayerIcon::Next,
                                t!("Next"),
                                tokens::ICON_BUTTON_XS,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.run_app_action(window, cx, |app, cx| {
                                        app.advance_queue(true);
                                        cx.notify();
                                    });
                                },
                            )),
                        )
                        .child(div().w(px(1.0)).h(px(14.0)).mx_1().bg(separator_color))
                        .child(
                            ghost_button("overlay-font-smaller")
                                .label("A-")
                                .dense_action()
                                .disabled(snap.font_size <= OVERLAY_MIN_FONT)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.run_app_action(window, cx, |app, cx| {
                                        app.adjust_overlay_lyrics_font(-OVERLAY_FONT_STEP, cx);
                                    });
                                })),
                        )
                        .child(
                            div()
                                .px_1()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors.text_secondary)
                                .child(format!("{}px", snap.font_size)),
                        )
                        .child(
                            ghost_button("overlay-font-larger")
                                .label("A+")
                                .dense_action()
                                .disabled(snap.font_size >= OVERLAY_MAX_FONT)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.run_app_action(window, cx, |app, cx| {
                                        app.adjust_overlay_lyrics_font(OVERLAY_FONT_STEP, cx);
                                    });
                                })),
                        )
                        .child(
                            ghost_button("overlay-line-mode")
                                .label(if snap.two_line {
                                    t!("2 lines")
                                } else {
                                    t!("1 line")
                                })
                                .dense_action()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.run_app_action(window, cx, |app, cx| {
                                        app.toggle_overlay_lyrics_two_line(cx);
                                    });
                                })),
                        )
                        .child(
                            ghost_button("overlay-lock")
                                .label(t!("Lock"))
                                .dense_action()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.run_app_action(window, cx, |app, cx| {
                                        app.set_overlay_lyrics_locked(true, cx);
                                    });
                                })),
                        )
                        .child(
                            icon_button(
                                "overlay-close",
                                AppIcon::Close,
                                t!("Close desktop lyrics"),
                                tokens::ICON_BUTTON_XS,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.remember_window_position(window, cx, true);
                                    window.remove_window();
                                    let _ = this.app.update(cx, |app, cx| {
                                        app.clear_overlay_lyrics_handle(cx);
                                    });
                                },
                            )),
                        )
                        .with_animation(
                            "overlay-lyrics-toolbar-enter",
                            Animation::new(motion::FAST).with_easing(ease_out_quint()),
                            |this, delta| {
                                this.top(px(motion::lerp(-4.0, 0.0, delta))).opacity(delta)
                            },
                        ),
                )
            });

        v_flex()
            .id("desktop-lyrics-root")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && !locked {
                    this.remember_window_position(window, cx, true);
                    window.remove_window();
                    let _ = this.app.update(cx, |app, cx| {
                        app.clear_overlay_lyrics_handle(cx);
                    });
                }
            }))
            .size_full()
            .p_1p5()
            .bg(transparent_black())
            .on_hover(cx.listener(|this, hovering, _, cx| {
                if this.hovered != *hovering {
                    this.hovered = *hovering;
                    cx.notify();
                }
            }))
            .child(
                v_flex()
                    .size_full()
                    .px_5()
                    .py_2()
                    .rounded(px(18.0))
                    .justify_start()
                    .items_center()
                    .gap_1p5()
                    .when(show_chrome, |this| {
                        this.bg(card_bg).border_1().border_color(card_border)
                    })
                    .when(!show_chrome, |this| this.bg(transparent_black()))
                    .child(toolbar_slot)
                    .child(
                        v_flex()
                            .id("overlay-lyrics-drag-body")
                            .flex_1()
                            .w_full()
                            .items_center()
                            .justify_center()
                            .gap_1()
                            .when(!locked, |this| this.cursor_grab())
                            .when(cfg!(target_os = "windows") && !locked, |this| {
                                this.window_control_area(WindowControlArea::Drag)
                            })
                            .when(cfg!(not(target_os = "windows")), |this| {
                                this.on_mouse_down(MouseButton::Left, move |_, window, _| {
                                    if !locked {
                                        window.start_window_move();
                                    }
                                })
                            })
                            .child(div().w_full().child(primary_el).with_animation(
                                SharedString::from(format!(
                                    "overlay-primary-line-{}",
                                    snap.primary_text
                                )),
                                Animation::new(motion::FAST).with_easing(motion::ease_out_cubic),
                                |this, delta| this.opacity(motion::lerp(0.55, 1.0, delta)),
                            ))
                            .when_some(
                                snap.two_line
                                    .then_some(snap.secondary_text.as_ref())
                                    .flatten(),
                                |this, secondary| {
                                    this.child(
                                        div()
                                            .w_full()
                                            .text_center()
                                            .text_size(px(secondary_px))
                                            .font_weight(FontWeight::MEDIUM)
                                            .line_height(px(secondary_px * 1.32))
                                            .text_color(secondary_color)
                                            .truncate()
                                            .child(secondary.clone()),
                                    )
                                },
                            ),
                    ),
            )
    }
}

impl NavidromeApp {
    pub(in crate::app) fn overlay_lyrics_open(&self) -> bool {
        self.overlay_lyrics.is_open()
    }

    pub(in crate::app) fn toggle_overlay_lyrics(&mut self, cx: &mut Context<Self>) {
        if self.overlay_lyrics.is_open() {
            self.close_overlay_lyrics(cx);
        } else {
            self.open_overlay_lyrics(cx);
        }
    }

    pub(in crate::app) fn open_overlay_lyrics(&mut self, cx: &mut Context<Self>) {
        if self.overlay_lyrics.is_open() {
            return;
        }
        let snapshot = self.current_overlay_snapshot();
        let height = overlay_window_height(snapshot.font_size, snapshot.two_line);
        let overlay_size = (OVERLAY_DEFAULT_WIDTH, height);

        let mut display_rects = Vec::new();
        if let Some(primary) = cx.primary_display() {
            let b = primary.visible_bounds();
            display_rects.push(DisplayRect {
                origin: (f32::from(b.origin.x), f32::from(b.origin.y)),
                size: (f32::from(b.size.width), f32::from(b.size.height)),
            });
        }
        for display in cx.displays() {
            let b = display.visible_bounds();
            let rect = DisplayRect {
                origin: (f32::from(b.origin.x), f32::from(b.origin.y)),
                size: (f32::from(b.size.width), f32::from(b.size.height)),
            };
            if !display_rects.contains(&rect) {
                display_rects.push(rect);
            }
        }
        let saved_pos = self
            .config
            .lyrics
            .overlay
            .position_x
            .zip(self.config.lyrics.overlay.position_y);
        let (origin_x, origin_y) = resolve_overlay_origin(saved_pos, &display_rects, overlay_size);
        let initial_origin = (origin_x.round() as i32, origin_y.round() as i32);

        let bounds = WindowBounds::Windowed(gpui_kit::Bounds {
            origin: point(px(origin_x), px(origin_y)),
            size: size(px(OVERLAY_DEFAULT_WIDTH), px(height)),
        });
        let options = WindowOptions {
            window_bounds: Some(bounds),
            titlebar: Some(TitlebarOptions {
                appears_transparent: true,
                ..Default::default()
            }),
            focus: false,
            show: true,
            // Use Floating instead of PopUp so X11 doesn't set override_redirect
            // (which disables WM interactive drag/move) and Wayland creates a
            // movable xdg_toplevel. On Windows we strip the non-client frame and
            // promote to topmost tool window right after creation.
            kind: WindowKind::Floating,
            is_movable: true,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            window_decorations: Some(WindowDecorations::Client),
            ..Default::default()
        };
        let app_weak = cx.entity().downgrade();
        let app_for_close = app_weak.clone();
        let locked = snapshot.locked;
        let task = cx.spawn(async move |this, cx| {
            let opened = cx.update(move |cx| {
                cx.open_window(options, move |window, cx| {
                    window.set_window_title("Desktop Lyrics");
                    window.set_background_appearance(WindowBackgroundAppearance::Transparent);
                    strip_overlay_window_frame(window);
                    set_always_on_top(window, true);
                    if locked {
                        set_click_through(window, true);
                    }
                    window.on_window_should_close(cx, move |window, cx| {
                        let origin = window.bounds().origin;
                        let x = f32::from(origin.x).round() as i32;
                        let y = f32::from(origin.y).round() as i32;
                        let _ = app_for_close.update(cx, |this, cx| {
                            this.save_overlay_lyrics_position(x, y);
                            this.clear_overlay_lyrics_handle(cx);
                        });
                        true
                    });
                    cx.new(|cx| {
                        DesktopLyricsView::new(app_weak, snapshot, initial_origin, window, cx)
                    })
                })
            });
            let result = opened.await;
            match result {
                Ok(handle) => {
                    let _ = this.update(cx, |this, cx| {
                        if let Ok(view_entity) = handle.entity(cx) {
                            this.overlay_lyrics.view = Some(view_entity.downgrade());
                        }
                        this.overlay_lyrics.window = Some(handle.into());
                        cx.notify();
                    });
                }
                Err(_) => {
                    let _ = this.update(cx, |this, cx| {
                        this.notify_error(t!("Could not open desktop lyrics window"));
                        cx.notify();
                    });
                }
            }
        });
        self.overlay_lyrics.open_task = Some(task);
    }

    pub(in crate::app) fn schedule_overlay_lyrics_position_save(
        &mut self,
        x: i32,
        y: i32,
        cx: &mut Context<Self>,
    ) {
        if self.config.lyrics.overlay.position_x == Some(x)
            && self.config.lyrics.overlay.position_y == Some(y)
        {
            return;
        }
        self.config.lyrics.overlay.position_x = Some(x);
        self.config.lyrics.overlay.position_y = Some(y);
        self.overlay_lyrics.position_dirty = true;
        self.overlay_lyrics.position_save_generation =
            self.overlay_lyrics.position_save_generation.wrapping_add(1);
        let generation = self.overlay_lyrics.position_save_generation;
        cx.spawn(async move |this, cx| {
            Timer::after(OVERLAY_POSITION_SAVE_DELAY).await;
            let _ = this.update(cx, |this, _cx| {
                if this.overlay_lyrics.position_save_generation != generation
                    || !this.overlay_lyrics.position_dirty
                {
                    return;
                }
                if config::save(&this.config).is_ok() {
                    this.overlay_lyrics.position_dirty = false;
                }
            });
        })
        .detach();
    }

    pub(in crate::app) fn save_overlay_lyrics_position(&mut self, x: i32, y: i32) {
        let unchanged = self.config.lyrics.overlay.position_x == Some(x)
            && self.config.lyrics.overlay.position_y == Some(y);
        if unchanged && !self.overlay_lyrics.position_dirty {
            return;
        }
        self.overlay_lyrics.position_save_generation =
            self.overlay_lyrics.position_save_generation.wrapping_add(1);
        let mut next = self.config.clone();
        next.lyrics.overlay.position_x = Some(x);
        next.lyrics.overlay.position_y = Some(y);
        if config::save(&next).is_ok() {
            self.config = next;
            self.overlay_lyrics.position_dirty = false;
        }
    }

    pub(in crate::app) fn clear_overlay_lyrics_handle(&mut self, cx: &mut Context<Self>) {
        self.overlay_lyrics.window = None;
        self.overlay_lyrics.view = None;
        self.overlay_lyrics.open_task = None;
        cx.notify();
    }

    pub(in crate::app) fn close_overlay_lyrics(&mut self, cx: &mut Context<Self>) {
        self.overlay_lyrics.open_task = None;
        if let Some(handle) = self.overlay_lyrics.window.take() {
            let mut saved_origin = None;
            let _ = handle.update(cx, |_, window, _| {
                let origin = window.bounds().origin;
                saved_origin = Some((
                    f32::from(origin.x).round() as i32,
                    f32::from(origin.y).round() as i32,
                ));
                window.remove_window();
            });
            if let Some((x, y)) = saved_origin {
                self.save_overlay_lyrics_position(x, y);
            }
            // If called while that window itself is currently executing a callback,
            // `handle.update` cannot re-enter synchronously; defer closing to the
            // next tick so the window is always closed reliably.
            let deferred = handle;
            cx.defer(move |cx| {
                let _ = deferred.update(cx, |_, window, _| {
                    window.remove_window();
                });
            });
        }
        self.overlay_lyrics.view = None;
        cx.notify();
    }

    pub(in crate::app) fn sync_overlay_lyrics(&mut self, cx: &mut Context<Self>) {
        let Some(handle) = self.overlay_lyrics.window else {
            return;
        };
        // Check whether the window still exists before attempting `handle.update`.
        // During event dispatch inside the overlay window itself, GPUI temporarily
        // takes the window out of `App.windows`, causing `handle.update` to return
        // `Err` even though the window is still open! Never drop our handle for
        // that transient re-entrancy case.
        let still_exists = cx
            .windows()
            .iter()
            .any(|win| win.window_id() == handle.window_id());
        if !still_exists {
            self.overlay_lyrics.window = None;
            self.overlay_lyrics.view = None;
            return;
        }
        let snapshot = self.current_overlay_snapshot();
        let view = self.overlay_lyrics.view.clone();
        let _ = handle.update(cx, |_, window, cx| {
            if let Some(view) = view.as_ref().and_then(WeakEntity::upgrade) {
                view.update(cx, |view, cx| {
                    view.update_snapshot(snapshot, window, cx);
                });
            }
        });
    }

    pub(in crate::app) fn set_overlay_lyrics_locked(
        &mut self,
        locked: bool,
        cx: &mut Context<Self>,
    ) {
        let mut next = self.config.clone();
        next.lyrics.overlay.locked = locked;
        if let Err(error) = config::save(&next) {
            self.notify_error(t!("Could not save lyrics: %{error}", error = error));
            return;
        }
        self.config = next;
        self.sync_overlay_lyrics(cx);
        cx.notify();
    }

    pub(in crate::app) fn toggle_overlay_lyrics_two_line(&mut self, cx: &mut Context<Self>) {
        let mut next = self.config.clone();
        next.lyrics.overlay.two_line = !next.lyrics.overlay.two_line;
        if let Err(error) = config::save(&next) {
            self.notify_error(t!("Could not save lyrics: %{error}", error = error));
            return;
        }
        self.config = next;
        self.sync_overlay_lyrics(cx);
        cx.notify();
    }

    pub(in crate::app) fn adjust_overlay_lyrics_font(
        &mut self,
        delta: i16,
        cx: &mut Context<Self>,
    ) {
        let mut next = self.config.clone();
        let current = i32::from(next.lyrics.overlay.font_size);
        let updated = (current + i32::from(delta))
            .clamp(i32::from(OVERLAY_MIN_FONT), i32::from(OVERLAY_MAX_FONT))
            as u16;
        if updated == next.lyrics.overlay.font_size {
            return;
        }
        next.lyrics.overlay.font_size = updated;
        if let Err(error) = config::save(&next) {
            self.notify_error(t!("Could not save lyrics: %{error}", error = error));
            return;
        }
        self.config = next;
        self.sync_overlay_lyrics(cx);
        cx.notify();
    }

    pub(in crate::app) fn current_overlay_snapshot(&self) -> OverlayLyricSnapshot {
        let playback = self.playback_for_display();
        let overlay_cfg = &self.config.lyrics.overlay;
        build_overlay_snapshot(
            self.state.lyrics.lyrics(),
            self.state.now_playing.as_ref(),
            OverlaySnapshotOptions {
                position: playback.position,
                paused: playback.paused,
                active: playback.active,
                word_timing: self.config.lyrics.word_timing,
                two_line: overlay_cfg.two_line,
                show_translation: overlay_cfg.show_translation
                    && self.config.show_lyrics_translation,
                font_size: overlay_cfg.font_size,
                locked: overlay_cfg.locked,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{LyricLine, Lyrics};

    #[test]
    fn overlay_snapshot_projects_synced_lines_translation_and_fallback() {
        let lyrics = Lyrics {
            lines: vec![
                LyricLine {
                    start_ms: Some(1_000),
                    text: "First line".into(),
                    translation: Some("第一行".into()),
                    ..Default::default()
                },
                LyricLine {
                    start_ms: Some(5_000),
                    text: "Second line".into(),
                    translation: None,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let song = Song {
            title: "Hello".into(),
            artist: "World".into(),
            ..Default::default()
        };

        let base = OverlaySnapshotOptions {
            position: Duration::from_millis(2_000),
            paused: false,
            active: true,
            word_timing: true,
            two_line: true,
            show_translation: true,
            font_size: 24,
            locked: false,
        };

        // At 2s with two_line + translation -> primary "First line", secondary "第一行"
        let snap = build_overlay_snapshot(Some(&lyrics), Some(&song), base);
        assert_eq!(snap.primary_text, "First line");
        assert_eq!(snap.secondary_text.as_deref(), Some("第一行"));

        // Translation off -> falls back to next line "Second line"
        let snap_next = build_overlay_snapshot(
            Some(&lyrics),
            Some(&song),
            OverlaySnapshotOptions {
                show_translation: false,
                ..base
            },
        );
        assert_eq!(snap_next.secondary_text.as_deref(), Some("Second line"));

        // One-line mode omits secondary line
        let snap_one = build_overlay_snapshot(
            Some(&lyrics),
            Some(&song),
            OverlaySnapshotOptions {
                two_line: false,
                font_size: 99,
                locked: true,
                ..base
            },
        );
        assert_eq!(snap_one.secondary_text, None);
        assert_eq!(snap_one.font_size, OVERLAY_MAX_FONT);
        assert!(snap_one.locked);

        // No lyrics -> falls back to song title & artist
        let snap_empty = build_overlay_snapshot(
            None,
            Some(&song),
            OverlaySnapshotOptions {
                position: Duration::ZERO,
                paused: true,
                active: false,
                word_timing: false,
                font_size: 10,
                ..base
            },
        );
        assert_eq!(snap_empty.primary_text, "Hello — World");
        assert_eq!(snap_empty.font_size, OVERLAY_MIN_FONT);
    }

    #[test]
    fn overlay_window_height_scales_with_font_size_and_line_mode() {
        let small_one = overlay_window_height(OVERLAY_MIN_FONT, false);
        let large_one = overlay_window_height(OVERLAY_MAX_FONT, false);
        let small_two = overlay_window_height(OVERLAY_MIN_FONT, true);
        let large_two = overlay_window_height(OVERLAY_MAX_FONT, true);

        assert!(large_one > small_one);
        assert!(small_two > small_one);
        assert!(large_two > large_one);
        assert!(large_two > small_two);
        // Clamps out-of-range font sizes cleanly.
        assert_eq!(overlay_window_height(4, true), small_two);
        assert_eq!(overlay_window_height(200, true), large_two);
    }

    #[test]
    fn overlay_origin_defaults_to_bottom_center_and_restores_visible_saved_position() {
        let primary = DisplayRect {
            origin: (0.0, 0.0),
            size: (1920.0, 1040.0),
        };
        let overlay = (760.0, 140.0);

        // First open (no saved position): horizontally centered near bottom edge.
        let (dx, dy) = resolve_overlay_origin(None, &[primary], overlay);
        assert_eq!(dx, 580.0);
        assert_eq!(dy, 1040.0 - 140.0 - OVERLAY_BOTTOM_MARGIN);

        // Saved position on screen is restored verbatim.
        let (sx, sy) = resolve_overlay_origin(Some((320, 480)), &[primary], overlay);
        assert_eq!((sx, sy), (320.0, 480.0));

        // Saved position completely off-screen (e.g. disconnected second monitor)
        // falls back safely to bottom-center on primary display.
        let (fx, fy) = resolve_overlay_origin(Some((3800, 200)), &[primary], overlay);
        assert_eq!((fx, fy), (dx, dy));
    }
}
