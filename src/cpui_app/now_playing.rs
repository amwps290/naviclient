//! 1:1 沉浸式正在播放页：封面氛围染色舞台、真实旋转黑胶唱片 + 动态金属唱臂、
//! 逐字流动卡拉OK歌词、全屏沉浸模式、迷你播放器与桌面悬浮歌词窗口。

use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use cpui::{
    Color, CursorIcon, FillRule, Frame, IconName as CpuiIcon, LineCap, LineJoin, Options, Path,
    Rect, Sizing, Stroke, StrokeStyle, Ui, Window,
};
use rust_i18n::t;

use crate::lyrics::service::LyricsStatus;
use crate::lyrics::LyricsOrigin;
use crate::models::{Album, Artist, FavoriteKind, WordTimedLine};

use super::covers::{
    generate_vinyl_disc_rgba, render_cover_art, rotate_vinyl_label_rgba, DecodedCoverAsset,
};
use super::state::{format_time, WindowMode};
use super::theme::AppPalette;
use super::CpuiNavidromeApp;

pub(super) const OVERLAY_LYRICS_WINDOW_NAME: &str = "overlay-lyrics";
pub(super) const PAINT_VINYL_TURNTABLE: u32 = 1002;
/// 黑胶底盘在自定义区域内的直径占比。
const VINYL_DISC_RATIO: f32 = 0.90;
/// 原版 GPUI 黑胶中心封面直径占比（约 0.52）。
const VINYL_LABEL_RATIO: f32 = 0.52;
/// 33⅓ RPM 对应的优雅慢速旋转（约 18 秒一圈）。
const VINYL_RAD_PER_SEC: f32 = TAU / 18.0;
/// 播放时唱臂向内旋入沟槽的角度（与原版 GPUI 一致）。
const ARM_PLAYING_DEG: f32 = 22.0;
const ARM_RESTING_DEG: f32 = 0.0;

pub(super) fn overlay_lyrics_window() -> Window {
    Window::named(OVERLAY_LYRICS_WINDOW_NAME)
}

pub(super) fn overlay_lyrics_window_options() -> Options {
    Options::new("Desktop Lyrics")
        .size(700, 120)
        .min_size(360, 86)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
}

/// 黑胶唱机动画状态、按精确物理像素分辨率缓存的底盘纹理与旋转贴图。
pub(super) struct TurntableVisual {
    pub(super) disc_angle_rad: f32,
    pub(super) arm_deg: f32,
    last_tick: Option<Instant>,
    pub(super) revision: u64,
    cached_cover_tag: String,
    cached_angle_bucket: i32,
    disc_phys_side: u32,
    vinyl_disc_rgba: Vec<u8>,
    label_phys_side: u32,
    rotated_label_rgba: Vec<u8>,
    pub(super) is_dark: bool,
    pub(super) ambient_accent: Color,
}

impl Default for TurntableVisual {
    fn default() -> Self {
        Self {
            disc_angle_rad: 0.0,
            arm_deg: ARM_RESTING_DEG,
            last_tick: None,
            revision: 1,
            cached_cover_tag: String::new(),
            cached_angle_bucket: -1,
            disc_phys_side: 0,
            vinyl_disc_rgba: Vec::new(),
            label_phys_side: 0,
            rotated_label_rgba: Vec::new(),
            is_dark: false,
            ambient_accent: Color::hex(0xB53660),
        }
    }
}

impl TurntableVisual {
    /// 推进黑胶旋转与金属唱臂阻尼动画，并按当前物理像素分辨率（1:1 零缩放）生成抗锯齿纹理。
    pub(super) fn tick(
        &mut self,
        playing: bool,
        cover_tag: &str,
        asset: Option<&DecodedCoverAsset>,
        is_dark: bool,
        ambient_accent: Color,
        turntable_logical_side: f32,
        scale_factor: f32,
    ) -> bool {
        let now = Instant::now();
        let dt = self
            .last_tick
            .map(|prev| now.saturating_duration_since(prev).as_secs_f32().min(0.1))
            .unwrap_or(0.0);
        self.last_tick = Some(now);

        let mut changed = self.is_dark != is_dark || self.ambient_accent != ambient_accent;
        self.is_dark = is_dark;
        self.ambient_accent = ambient_accent;

        // 按精确物理像素尺寸生成底盘与中心封面，避免 `pixels_scaled` 的最近邻锯齿。
        let scale = scale_factor.clamp(1.0, 4.0);
        let disc_logical = turntable_logical_side * VINYL_DISC_RATIO;
        let target_disc_phys = (disc_logical * scale).round().clamp(120.0, 960.0) as u32;
        let target_label_phys =
            (disc_logical * VINYL_LABEL_RATIO * scale).round().clamp(64.0, 512.0) as u32;

        if self.disc_phys_side != target_disc_phys || self.vinyl_disc_rgba.is_empty() {
            self.disc_phys_side = target_disc_phys;
            self.vinyl_disc_rgba = generate_vinyl_disc_rgba(target_disc_phys);
            changed = true;
        }

        if playing {
            self.disc_angle_rad = (self.disc_angle_rad + VINYL_RAD_PER_SEC * dt).rem_euclid(TAU);
            changed = true;
        }

        let target_arm = if playing {
            ARM_PLAYING_DEG
        } else {
            ARM_RESTING_DEG
        };
        let arm_diff = target_arm - self.arm_deg;
        let arm_moving = arm_diff.abs() > 0.08;
        if arm_moving {
            let weight = 1.0 - (-dt / 0.14).exp();
            self.arm_deg += arm_diff * weight.max(0.05);
            if (target_arm - self.arm_deg).abs() <= 0.08 {
                self.arm_deg = target_arm;
            }
            changed = true;
        }

        let angle_bucket = ((self.disc_angle_rad / TAU) * 720.0).round() as i32;
        if self.cached_cover_tag != cover_tag
            || self.cached_angle_bucket != angle_bucket
            || self.label_phys_side != target_label_phys
            || self.rotated_label_rgba.is_empty()
        {
            self.cached_cover_tag = cover_tag.to_string();
            self.cached_angle_bucket = angle_bucket;
            self.label_phys_side = target_label_phys;
            self.rotated_label_rgba = match asset {
                Some(asset) => rotate_vinyl_label_rgba(
                    &asset.rgba,
                    asset.width,
                    asset.height,
                    target_label_phys,
                    self.disc_angle_rad,
                ),
                None => Vec::new(),
            };
            changed = true;
        }

        if changed {
            self.revision = self.revision.wrapping_add(1);
        }

        playing || arm_moving
    }

    /// 用 `cpui_render::Frame` 1:1 复刻原版 GPUI 黑胶唱机：
    /// 像素级黑胶沟槽与渐变光带 + 旋转中心封面 + 5 层金属轴承底座 + J 型弯管唱臂与配重锤。
    pub(super) fn paint(&self, frame: &mut Frame<'_>, rect: Rect) {
        let clip = rect;
        let side = rect.w.min(rect.h);
        if side < 48.0 {
            return;
        }

        // 预留右侧少量空间给唱臂底座（与原版 GPUI 0.97 支点布局一致）
        let size = side * VINYL_DISC_RATIO;
        let disc_r = size * 0.5;
        let disc_x = rect.x + (rect.w - size) * 0.44;
        let disc_y = rect.y + (rect.h - size) * 0.52;
        let cx = disc_x + disc_r;
        let cy = disc_y + disc_r;
        let disc_rect = Rect::new(disc_x, disc_y, size, size);
        let tonearm_engaged = self.arm_deg > 0.5;

        // 1. 立体多层阴影（落针时沉稳贴地，抬针时柔和浮起）
        if tonearm_engaged {
            frame.shadow(
                disc_rect,
                disc_r,
                size * 0.028,
                size * 0.012,
                Color::hex(0x000000).alpha(if self.is_dark { 0.48 } else { 0.30 }),
                None,
            );
            frame.shadow(
                disc_rect,
                disc_r,
                size * 0.095,
                size * 0.042,
                Color::hex(0x000000).alpha(if self.is_dark { 0.34 } else { 0.18 }),
                None,
            );
        } else {
            frame.shadow(
                disc_rect,
                disc_r,
                size * 0.055,
                size * 0.020,
                Color::hex(0x000000).alpha(if self.is_dark { 0.38 } else { 0.20 }),
                None,
            );
        }

        // 2. 1:1 物理像素直绘黑胶底盘（零最近邻缩放，圆边与沟槽绝对顺滑）
        if self.disc_phys_side > 0 && !self.vinyl_disc_rgba.is_empty() {
            let drawn_logical = self.disc_phys_side as f32 / frame.scale();
            let dx_draw = cx - drawn_logical * 0.5;
            let dy_draw = cy - drawn_logical * 0.5;
            frame.pixels(
                (dx_draw, dy_draw),
                self.disc_phys_side,
                self.disc_phys_side,
                &self.vinyl_disc_rgba,
                clip,
            );
        }

        // 3. 1:1 物理像素直绘中心旋转专辑封面圆标
        let label_size = size * VINYL_LABEL_RATIO;
        let label_r = label_size * 0.5;
        let label_rect = Rect::new(cx - label_r, cy - label_r, label_size, label_size);
        if self.label_phys_side > 0 && !self.rotated_label_rgba.is_empty() {
            let drawn_label = self.label_phys_side as f32 / frame.scale();
            frame.pixels(
                (cx - drawn_label * 0.5, cy - drawn_label * 0.5),
                self.label_phys_side,
                self.label_phys_side,
                &self.rotated_label_rgba,
                clip,
            );
        } else {
            frame.rounded(label_rect, label_r, self.ambient_accent);
        }

        // 封面压边细环
        frame.stroke(
            &[Stroke::Circle(cx, cy, label_r)],
            1.2,
            Color::hex(0x000000).alpha(0.55),
            clip,
        );
        frame.stroke(
            &[Stroke::Circle(cx, cy, label_r - 1.0)],
            0.7,
            Color::hex(0xFFFFFF).alpha(0.18),
            clip,
        );

        // 精致中心主轴孔（原版 0.032 * size）
        let hole_r = (size * 0.017).max(3.5);
        frame.rounded(
            Rect::new(cx - hole_r - 1.5, cy - hole_r - 1.5, (hole_r + 1.5) * 2.0, (hole_r + 1.5) * 2.0),
            hole_r + 1.5,
            Color::hex(0x161518),
        );
        frame.rounded(
            Rect::new(cx - hole_r, cy - hole_r, hole_r * 2.0, hole_r * 2.0),
            hole_r,
            Color::hex(0xE7E5E4),
        );
        frame.stroke(
            &[Stroke::Circle(cx, cy, hole_r + 1.5)],
            0.9,
            Color::hex(0xFFFFFF).alpha(0.28),
            clip,
        );

        // 4. 1:1 复刻 `assets/icons/tonearm.svg` 几何（220×220 viewBox，支点 (110, 110)）
        let tonearm_size = size * 1.38;
        let pivot_x = disc_x + size * 0.96;
        let pivot_y = disc_y + size * 0.08;
        let svg_scale = tonearm_size / 220.0;
        let (sin_a, cos_a) = self.arm_deg.to_radians().sin_cos();

        // 将 tonearm.svg 中的局部坐标绕 (110, 110) 旋转 arm_deg 并映射到屏幕坐标
        let map_pt = |sx: f32, sy: f32, ox: f32, oy: f32| -> (f32, f32) {
            let lx = (sx - 110.0) * svg_scale;
            let ly = (sy - 110.0) * svg_scale;
            (
                pivot_x + (lx * cos_a - ly * sin_a) + ox,
                pivot_y + (lx * sin_a + ly * cos_a) + oy,
            )
        };

        let metal_body = Color::hex(0xCFCBC6).mix(self.ambient_accent, 0.08);
        let metal_hi = Color::hex(0xFFFFFF).alpha(0.72);
        let shadow_ox = size * if tonearm_engaged { 0.009 } else { 0.015 };
        let shadow_oy = size * if tonearm_engaged { 0.015 } else { 0.024 };
        let shadow_col = Color::hex(0x000000).alpha(if tonearm_engaged { 0.26 } else { 0.18 });

        // 辅助函数：构建 J 型唱臂管、配重杆、配重块、唱头壳
        let draw_tonearm_pass = |frame: &mut Frame<'_>, ox: f32, oy: f32, body_col: Color, draw_details: bool| {
            // 4a. 配重支杆: M110 110 L106.0 89.4
            let p0 = map_pt(110.0, 110.0, ox, oy);
            let pc = map_pt(106.0, 89.4, ox, oy);
            frame.stroke(&[Stroke::Line(p0.0, p0.1, pc.0, pc.1)], 2.3 * svg_scale, body_col, clip);

            // 4b. 圆柱配重块（绕 (106.8, 93.4) 旋转 -11° 的矩形）
            let (sr, cr) = (-11.0_f32).to_radians().sin_cos();
            let cw_pt = |rx: f32, ry: f32| {
                let dx = rx - 106.8;
                let dy = ry - 93.4;
                map_pt(106.8 + dx * cr - dy * sr, 93.4 + dx * sr + dy * cr, ox, oy)
            };
            let mut cw_path = Path::new();
            let c0 = cw_pt(102.2, 87.6);
            let c1 = cw_pt(111.4, 87.6);
            let c2 = cw_pt(111.4, 99.2);
            let c3 = cw_pt(102.2, 99.2);
            cw_path
                .move_to(c0.0, c0.1)
                .line_to(c1.0, c1.1)
                .line_to(c2.0, c2.1)
                .line_to(c3.0, c3.1)
                .close();
            frame.fill_path(&cw_path, FillRule::NonZero, body_col, clip);

            // 4c. 纤细 J 型弯曲臂管: M110 110 L120.7 165.0 C122.2 172.8 121.6 177.2 120.0 185.0
            let p1 = map_pt(120.7, 165.0, ox, oy);
            let c1 = map_pt(122.2, 172.8, ox, oy);
            let c2 = map_pt(121.6, 177.2, ox, oy);
            let p2 = map_pt(120.0, 185.0, ox, oy);
            let mut tube = Path::new();
            tube.move_to(p0.0, p0.1)
                .line_to(p1.0, p1.1)
                .cubic_to(c1.0, c1.1, c2.0, c2.1, p2.0, p2.1);
            let tube_style = StrokeStyle::new(2.5 * svg_scale)
                .cap(LineCap::Round)
                .join(LineJoin::Round);
            frame.stroke_path(&tube, tube_style, body_col, clip);
            if draw_details {
                let hi_style = StrokeStyle::new(0.9 * svg_scale)
                    .cap(LineCap::Round)
                    .join(LineJoin::Round);
                frame.stroke_path(&tube, hi_style, metal_hi, clip);
            }

            // 4d. 锥形唱头壳 + 拨杆（绕 (120.0, 185.0) 旋转 +12°）
            let (hs, hc) = (12.0_f32).to_radians().sin_cos();
            let hs_pt = |rx: f32, ry: f32| {
                let dx = rx - 120.0;
                let dy = ry - 185.0;
                map_pt(120.0 + dx * hc - dy * hs, 185.0 + dx * hs + dy * hc, ox, oy)
            };
            let shell_pts = [
                hs_pt(117.0, 186.6),
                hs_pt(123.0, 186.6),
                hs_pt(123.7, 191.2),
                hs_pt(122.9, 201.5),
                hs_pt(121.1, 202.8),
                hs_pt(118.9, 202.8),
                hs_pt(117.1, 201.5),
                hs_pt(116.3, 191.2),
            ];
            let shell_col = if draw_details {
                Color::hex(0x2B2725)
            } else {
                body_col
            };
            let mut shell_path = Path::new();
            shell_path.move_to(shell_pts[0].0, shell_pts[0].1);
            for pt in &shell_pts[1..] {
                shell_path.line_to(pt.0, pt.1);
            }
            shell_path.close();
            frame.fill_path(&shell_path, FillRule::NonZero, shell_col, clip);

            // 唱头拨杆: M123.3 190.8 Q127.6 191.2 128.4 195.4
            let fl0 = hs_pt(123.3, 190.8);
            let flc = hs_pt(127.6, 191.2);
            let fl1 = hs_pt(128.4, 195.4);
            let mut lift = Path::new();
            lift.move_to(fl0.0, fl0.1).quad_to(flc.0, flc.1, fl1.0, fl1.1);
            let lift_style = StrokeStyle::new(1.25 * svg_scale)
                .cap(LineCap::Round)
                .join(LineJoin::Round);
            frame.stroke_path(&lift, lift_style, body_col, clip);

            // 唱头高亮标记点
            if draw_details {
                let st0 = hs_pt(120.0, 193.0);
                let st1 = hs_pt(120.0, 199.5);
                frame.stroke(
                    &[Stroke::Line(st0.0, st0.1, st1.0, st1.1)],
                    1.6 * svg_scale,
                    self.ambient_accent,
                    clip,
                );
            }
        };

        // 先画投影，再画金属本体与高光细节
        draw_tonearm_pass(frame, shadow_ox, shadow_oy, shadow_col, false);
        draw_tonearm_pass(frame, 0.0, 0.0, metal_body, true);

        // 5. 5 层精密金属轴承底座（1:1 复刻原版 tonearm_base）
        let base_r = size * 0.072;
        let base_rect = Rect::new(pivot_x - base_r, pivot_y - base_r, base_r * 2.0, base_r * 2.0);
        frame.shadow(base_rect, base_r, size * 0.024, size * 0.008, Color::hex(0x000000).alpha(0.28), None);
        // Layer 1: 深炭外圈
        frame.rounded(base_rect, base_r, Color::hex(0x282523));
        frame.stroke(&[Stroke::Circle(pivot_x, pivot_y, base_r)], 1.0, Color::hex(0xFFFFFF).alpha(0.16), clip);
        // Layer 2: 拉丝银金属环 (0.80)
        let r2 = base_r * 0.80;
        frame.rounded(Rect::new(pivot_x - r2, pivot_y - r2, r2 * 2.0, r2 * 2.0), r2, Color::hex(0xC2BDB6));
        // Layer 3: 深炭内圈 (0.56)
        let r3 = base_r * 0.56;
        frame.rounded(Rect::new(pivot_x - r3, pivot_y - r3, r3 * 2.0, r3 * 2.0), r3, Color::hex(0x242120));
        frame.stroke(&[Stroke::Circle(pivot_x, pivot_y, r3)], 0.9, Color::hex(0xFFFFFF).alpha(0.22), clip);
        // Layer 4: 银色轴承帽 (0.30)
        let r4 = base_r * 0.30;
        frame.rounded(Rect::new(pivot_x - r4, pivot_y - r4, r4 * 2.0, r4 * 2.0), r4, Color::hex(0xD6D2CC));
        // Layer 5: 中心暗点 (0.10)
        let r5 = (base_r * 0.10).max(1.8);
        frame.rounded(Rect::new(pivot_x - r5, pivot_y - r5, r5 * 2.0, r5 * 2.0), r5, Color::hex(0x242120));
    }
}

/// 根据封面主色与深浅模式调和出柔和可读的正在播放页背景色。
pub(super) fn ambient_page_color(
    base_page: Color,
    cover_palette: Option<(Color, Color)>,
    is_dark: bool,
) -> Color {
    let Some((primary, _)) = cover_palette else {
        return base_page;
    };
    let strength = if is_dark { 0.18 } else { 0.13 };
    base_page.mix(primary, strength)
}

impl CpuiNavidromeApp {
    /// 计算应用了歌词偏移量之后的当前歌词时间戳。
    pub(super) fn adjusted_lyrics_position(&self) -> Duration {
        let pos_ms = self.state.player.playback.position.as_millis() as i64;
        let adjusted = (pos_ms + self.state.lyrics.offset_ms).max(0) as u64;
        Duration::from_millis(adjusted)
    }

    pub(super) fn current_cover_palette(&mut self) -> Option<(Color, Color)> {
        let song = self.state.current_song().cloned()?;
        self.song_cover_asset(&song).map(|a| a.palette)
    }

    /// 推进黑胶转盘动画与 1:1 物理像素旋转贴图缓存；返回是否需要保持高帧率重绘。
    pub(super) fn update_turntable_visual(
        &mut self,
        is_dark: bool,
        fallback_brand: Color,
        turntable_logical_side: f32,
        scale_factor: f32,
    ) -> bool {
        let song = self.state.current_song().cloned();
        let asset = song
            .as_ref()
            .and_then(|s| self.song_cover_asset(s))
            .or_else(|| self.covers.default_asset().cloned());
        let cover_tag = song
            .as_ref()
            .map(|s| format!("{}:{}", s.id, s.cover_art.as_deref().unwrap_or("")))
            .unwrap_or_else(|| "default".to_string());
        let accent = asset.as_ref().map(|a| a.palette.0).unwrap_or(fallback_brand);
        let playing = self.state.is_playing();
        self.turntable.tick(
            playing,
            &cover_tag,
            asset.as_ref(),
            is_dark,
            accent,
            turntable_logical_side,
            scale_factor,
        )
    }

    /// 1:1 沉浸式双栏正在播放舞台：左栏转动黑胶唱机与精致元数据，右栏无框流式逐字歌词。
    pub(super) fn render_now_playing_stage(
        &mut self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        compact: bool,
        fullscreen: bool,
    ) {
        let Some(song) = self.state.current_song().cloned() else {
            ui.column()
                .fill()
                .p(40)
                .gap(12)
                .center()
                .children(|ui| {
                    ui.icon(CpuiIcon::Music)
                        .size(48)
                        .text_color(palette.text_muted.alpha(0.5));
                    ui.text(t!("No track playing"))
                        .text_size(22)
                        .font_semibold()
                        .text_color(palette.text);
                    ui.text(t!("Choose a song from your library."))
                        .text_size(13)
                        .text_color(palette.text_secondary);
                });
            return;
        };

        let turntable_size = if fullscreen {
            390.0
        } else if compact {
            260.0
        } else {
            344.0
        };
        let is_dark = ui.theme().is_dark();
        let scale_factor = ui.scale_factor();
        let needs_anim =
            self.update_turntable_visual(is_dark, palette.brand, turntable_size, scale_factor);
        if needs_anim {
            ui.request_repaint_after(Duration::from_millis(33));
        }
        let is_fav = self.state.is_starred(FavoriteKind::Song, &song.id);
        let tech_detail = self
            .state
            .current_format_chip()
            .map(|(_, detail)| detail)
            .unwrap_or_default();
        let revision = self.turntable.revision;

        let mut toggle_fav = false;
        let mut open_artist = false;
        let mut open_album = false;

        let stage_style = if compact && !fullscreen {
            cpui::Style::column()
        } else {
            cpui::Style::row()
        };

        let pill_bg = if is_dark {
            Color::hex(0xFFFFFF).alpha(0.06)
        } else {
            palette.raised.alpha(0.72)
        };
        let pill_border = if is_dark {
            Color::hex(0xFFFFFF).alpha(0.10)
        } else {
            palette.border.alpha(0.85)
        };

        ui.container(
            stage_style
                .w_fill()
                .h_fill()
                .px(if fullscreen { 56 } else if compact { 20 } else { 44 })
                .py(if fullscreen { 16 } else { 10 })
                .gap(if fullscreen { 56 } else { 40 })
                .items_center(),
        )
        .children(|ui| {
            // ── 左栏：转动黑胶唱机 + 精致歌曲元数据 ────────────────────────────
            ui.column()
                .w(if compact && !fullscreen {
                    Sizing::FILL
                } else {
                    Sizing::Fixed(turntable_size + 48.0)
                })
                .gap(16)
                .items_center()
                .children(|ui| {
                    // 黑胶唱片与动态金属唱臂（通过 App::paint 直接高帧率渲染）
                    ui.custom_area(PAINT_VINYL_TURNTABLE, turntable_size, turntable_size)
                        .revision(revision);

                    // 歌曲信息栈：专辑胶囊 + 醒目歌名 + 艺人 + 技术规格 + 收藏
                    ui.column()
                        .w(turntable_size.max(280.0))
                        .gap(6)
                        .items_center()
                        .children(|ui| {
                            if !song.album.trim().is_empty() {
                                let (_, alb_resp) = ui
                                    .row()
                                    .px(10)
                                    .py(3)
                                    .rounded_full()
                                    .bg(pill_bg)
                                    .border(1, pill_border)
                                    .hover(|s| s.bg(palette.sunken))
                                    .children_with_response(|ui| {
                                        ui.text(&song.album)
                                            .text_size(11)
                                            .font_medium()
                                            .text_color(palette.text_secondary)
                                            .truncate();
                                    });
                                if song.album_id.is_some() {
                                    if alb_resp.hovered() {
                                        ui.set_cursor(CursorIcon::Pointer);
                                    }
                                    if alb_resp.clicked() {
                                        open_album = true;
                                    }
                                }
                            }

                            ui.text(&song.title)
                                .text_size(if fullscreen { 30 } else { 24 })
                                .font_bold()
                                .text_color(palette.text)
                                .self_center()
                                .truncate();

                            let (_, art_resp) = ui
                                .row()
                                .px(8)
                                .py(2)
                                .rounded(6)
                                .hover(|s| s.bg(pill_bg))
                                .children_with_response(|ui| {
                                    ui.text(&song.artist)
                                        .text_size(15)
                                        .font_medium()
                                        .text_color(palette.text_secondary)
                                        .truncate();
                                });
                            if song.artist_id.is_some() {
                                if art_resp.hovered() {
                                    ui.set_cursor(CursorIcon::Pointer);
                                }
                                if art_resp.clicked() {
                                    open_artist = true;
                                }
                            }

                            // 紧凑元数据与收藏行
                            ui.row().pt(4).gap(8).items_center().children(|ui| {
                                if !tech_detail.is_empty() {
                                    ui.row()
                                        .px(8)
                                        .py(3)
                                        .rounded_full()
                                        .bg(pill_bg)
                                        .border(1, pill_border)
                                        .children(|ui| {
                                            ui.text(&tech_detail)
                                                .text_size(11)
                                                .text_color(palette.text_muted);
                                        });
                                }

                                let (_, fav_resp) = ui
                                    .row()
                                    .px(10)
                                    .py(4)
                                    .gap(5)
                                    .items_center()
                                    .rounded_full()
                                    .bg(if is_fav {
                                        palette.brand_soft
                                    } else {
                                        pill_bg
                                    })
                                    .border(
                                        1,
                                        if is_fav {
                                            palette.brand.alpha(0.35)
                                        } else {
                                            pill_border
                                        },
                                    )
                                    .hover(|s| s.bg(palette.brand_soft))
                                    .children_with_response(|ui| {
                                        ui.icon(CpuiIcon::Heart)
                                            .size(13)
                                            .text_color(if is_fav {
                                                palette.brand
                                            } else {
                                                palette.text_secondary
                                            });
                                        ui.text(if is_fav {
                                            t!("Favorited")
                                        } else {
                                            t!("Favorite")
                                        })
                                        .text_size(11)
                                        .font_medium()
                                        .text_color(if is_fav {
                                            palette.brand
                                        } else {
                                            palette.text_secondary
                                        });
                                    });
                                if fav_resp.hovered() {
                                    ui.set_cursor(CursorIcon::Pointer);
                                }
                                if fav_resp.clicked() {
                                    toggle_fav = true;
                                }
                            });
                        });
                });

            // ── 右栏：流式大字逐字同步歌词舞台 ───────────────────────────────
            self.render_lyrics_stage(ui, palette, fullscreen, is_dark, pill_bg, pill_border);
        });

        if toggle_fav {
            self.toggle_current_favorite();
        }
        if open_artist {
            if let Some(artist_id) = song.artist_id.clone() {
                if self.state.window_mode == WindowMode::Fullscreen {
                    self.exit_fullscreen(ui);
                }
                self.open_artist_detail(Artist {
                    id: artist_id,
                    name: song.artist.clone(),
                    album_count: None,
                    cover_art: None,
                });
            }
        }
        if open_album {
            if let Some(album_id) = song.album_id.clone() {
                if self.state.window_mode == WindowMode::Fullscreen {
                    self.exit_fullscreen(ui);
                }
                self.open_album_detail(Album {
                    id: album_id,
                    name: song.album.clone(),
                    artist: song.artist.clone(),
                    artist_id: song.artist_id.clone(),
                    cover_art: song.cover_art.clone(),
                    ..Default::default()
                });
            }
        }
    }

    /// 右栏流式歌词舞台：轻盈顶栏 + 无框景深大字逐字卡拉OK歌词 + 自动滚动 + 点击跳转。
    fn render_lyrics_stage(
        &mut self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        fullscreen: bool,
        is_dark: bool,
        pill_bg: Color,
        pill_border: Color,
    ) {
        let doc = self.state.lyrics.document.clone();
        let status = self.state.lyrics.status.clone();
        let loading = self.state.lyrics.loading;
        let show_translation = self.config.show_lyrics_translation;
        let word_timing_enabled = self.config.lyrics.word_timing;
        let position = self.adjusted_lyrics_position();
        let position_ms = position.as_millis() as u64;
        let offset_ms = self.state.lyrics.offset_ms;

        let mut seek_ms: Option<u64> = None;
        let mut retry_clicked = false;
        let mut enable_online_clicked = false;
        let mut toggle_translation = false;
        let mut toggle_word_timing = false;
        let mut offset_delta_ms: i64 = 0;

        let has_word_timing = doc
            .as_ref()
            .is_some_and(|d| !d.plain && d.lyrics.has_word_timing());
        let has_translation = doc.as_ref().is_some_and(|d| {
            d.lyrics
                .lines
                .iter()
                .any(|l| l.translation.as_deref().is_some_and(|s| !s.trim().is_empty()))
        });
        let synced = doc.as_ref().is_some_and(|d| d.lyrics.is_synced());

        ui.column().fill().gap(8).children(|ui| {
            // ── 轻盈的歌词来源与控制顶栏（复刻原版 render_lyrics_header） ─────
            ui.row()
                .w_fill()
                .max_w(720)
                .px(8)
                .py(4)
                .gap(8)
                .items_center()
                .children(|ui| {
                    // 状态点 + 来源与类型说明
                    let source_label = if let Some(ref d) = doc {
                        let origin = match d.origin {
                            LyricsOrigin::Native => t!("Music source"),
                            LyricsOrigin::Lrclib => t!("LRCLIB"),
                            LyricsOrigin::Kugou => t!("Kugou"),
                            LyricsOrigin::Netease => t!("NetEase Cloud Music"),
                        };
                        let fmt = if d.instrumental {
                            t!("Instrumental")
                        } else if !d.plain && word_timing_enabled && d.lyrics.has_word_timing() {
                            t!("Word-by-word lyrics")
                        } else if synced {
                            t!("Synced lyrics")
                        } else {
                            t!("Plain text lyrics")
                        };
                        format!("{origin} · {fmt}")
                    } else if loading {
                        match status {
                            LyricsStatus::ReadingSource => t!("Reading music source lyrics…").to_string(),
                            LyricsStatus::SearchingOnline => t!("Searching online lyrics…").to_string(),
                            _ => t!("Loading lyrics…").to_string(),
                        }
                    } else {
                        t!("Lyrics").to_string()
                    };

                    ui.row()
                        .px(10)
                        .py(4)
                        .gap(6)
                        .items_center()
                        .rounded_full()
                        .bg(pill_bg)
                        .border(1, pill_border)
                        .children(|ui| {
                            ui.column().size(6, 6).rounded_full().bg(if synced {
                                palette.brand
                            } else {
                                palette.text_muted.alpha(0.6)
                            });
                            ui.text(source_label)
                                .text_size(11)
                                .font_medium()
                                .text_color(palette.text_secondary);
                        });

                    ui.spacer();

                    // 逐字高亮开关（仅在当前歌词支持逐字时间轴时显示）
                    if has_word_timing {
                        let btn = ui.button(t!("Karaoke")).small();
                        if if word_timing_enabled {
                            btn.primary().clicked()
                        } else {
                            btn.ghost().clicked()
                        } {
                            toggle_word_timing = true;
                        }
                    }

                    // 双语翻译开关
                    if has_translation {
                        let btn = ui.button(t!("Translation")).small();
                        if if show_translation {
                            btn.primary().clicked()
                        } else {
                            btn.ghost().clicked()
                        } {
                            toggle_translation = true;
                        }
                    }

                    // 歌词时间轴微调
                    if synced {
                        ui.row()
                            .px(6)
                            .py(2)
                            .gap(2)
                            .items_center()
                            .rounded_full()
                            .bg(pill_bg)
                            .border(1, pill_border)
                            .children(|ui| {
                                if ui.button("-0.5s").ghost().small().clicked() {
                                    offset_delta_ms = -500;
                                }
                                ui.text(format_args!(
                                    "{}{:.1}s",
                                    if offset_ms > 0 { "+" } else { "" },
                                    offset_ms as f32 / 1000.0
                                ))
                                .text_size(11)
                                .mono()
                                .text_color(palette.text_muted);
                                if ui.button("+0.5s").ghost().small().clicked() {
                                    offset_delta_ms = 500;
                                }
                            });
                    }

                    if ui
                        .button(t!("Refresh lyrics"))
                        .icon(CpuiIcon::Refresh)
                        .ghost()
                        .small()
                        .icon_only()
                        .tooltip(t!("Refresh lyrics"))
                        .clicked()
                    {
                        retry_clicked = true;
                    }
                });

            // ── 歌词主体滚动区 ───────────────────────────────────────────────
            let Some(doc) = doc else {
                ui.column().fill().center().gap(12).children(|ui| {
                    if loading {
                        ui.spinner();
                        ui.text(t!("Fetching lyrics…"))
                            .text_size(14)
                            .text_color(palette.text_secondary);
                    } else {
                        ui.icon(CpuiIcon::Quote)
                            .size(36)
                            .text_color(palette.text_muted.alpha(0.45));
                        ui.text(t!("No lyrics available"))
                            .text_size(18)
                            .font_semibold()
                            .text_color(palette.text);
                        if !self.config.lyrics.enabled {
                            ui.text(t!(
                                "Enable online lyrics (LRCLIB / NetEase / Kugou) for synced & word-by-word lyrics."
                            ))
                            .text_size(13)
                            .text_color(palette.text_muted)
                            .self_center();
                            if ui
                                .button(t!("Enable online lyrics"))
                                .icon(CpuiIcon::Sparkle)
                                .primary()
                                .small()
                                .clicked()
                            {
                                enable_online_clicked = true;
                            }
                        } else if ui
                            .button(t!("Retry"))
                            .icon(CpuiIcon::Refresh)
                            .outline()
                            .small()
                            .clicked()
                        {
                            retry_clicked = true;
                        }
                    }
                });
                return;
            };

            if doc.instrumental {
                ui.column().fill().center().gap(8).children(|ui| {
                    ui.icon(CpuiIcon::Music).size(36).text_color(palette.brand);
                    ui.text(t!("Instrumental track"))
                        .text_size(20)
                        .font_semibold()
                        .text_color(palette.text);
                });
                return;
            }

            let lyrics = &doc.lyrics;
            let active_idx = lyrics.display_line_index(position);
            let need_scroll =
                active_idx.is_some() && active_idx != self.state.lyrics.last_scrolled_line;
            if need_scroll {
                self.state.lyrics.last_scrolled_line = active_idx;
            }

            let active_size: f32 = if fullscreen { 30.0 } else { 25.0 };
            let normal_size: f32 = if fullscreen { 21.0 } else { 18.5 };
            let word_active_color = if is_dark {
                Color::hex(0xFFFFFF)
            } else {
                palette.brand
            };
            let word_base_color = if is_dark {
                Color::hex(0xFFFFFF).alpha(0.32)
            } else {
                palette.text.alpha(0.30)
            };

            ui.scroll()
                .fill()
                .max_w(740)
                .py(if fullscreen { 110 } else { 72 })
                .px(8)
                .gap(if fullscreen { 24 } else { 18 })
                .children(|ui| {
                    for (idx, line) in lyrics.lines.iter().enumerate() {
                        let main_text = line
                            .word_timing
                            .as_ref()
                            .filter(|_| !doc.plain && word_timing_enabled)
                            .map(|w| w.text.as_str())
                            .unwrap_or(line.text.as_str());
                        if main_text.trim().is_empty() {
                            continue;
                        }

                        let is_active = active_idx == Some(idx);
                        // 按与当前行的距离柔和衰减透明度，营造 Apple Music 式景深感
                        let dist = active_idx.map(|a| idx.abs_diff(a)).unwrap_or(1);
                        let inactive_alpha = match dist {
                            1 => 0.62,
                            2 => 0.44,
                            3 => 0.30,
                            _ => 0.22,
                        };
                        let inactive_color = palette.text.alpha(inactive_alpha);
                        let hover_bg = if is_dark {
                            Color::hex(0xFFFFFF).alpha(0.05)
                        } else {
                            Color::hex(0x000000).alpha(0.04)
                        };

                        ui.key(idx, |ui| {
                            let (_, resp) = ui
                                .column()
                                .w_fill()
                                .px(14)
                                .py(6)
                                .gap(5)
                                .rounded(12)
                                .hover(|s| s.bg(hover_bg))
                                .children_with_response(|ui| {
                                    if is_active {
                                        if let Some(ref words) = line
                                            .word_timing
                                            .as_ref()
                                            .filter(|_| !doc.plain && word_timing_enabled)
                                        {
                                            // 逐字卡拉OK流动高亮
                                            render_word_timed_rich_text(
                                                ui,
                                                words,
                                                position_ms,
                                                active_size,
                                                word_base_color,
                                                word_active_color,
                                            );
                                        } else {
                                            ui.text(main_text)
                                                .text_size(active_size)
                                                .line_height(active_size * 1.32)
                                                .font_bold()
                                                .text_color(word_active_color);
                                        }
                                    } else {
                                        ui.text(main_text)
                                            .text_size(normal_size)
                                            .line_height(normal_size * 1.35)
                                            .font_semibold()
                                            .text_color(inactive_color);
                                    }

                                    if show_translation {
                                        if let Some(ref trans) = line.translation {
                                            if !trans.trim().is_empty() {
                                                let trans_color = if is_active {
                                                    palette.text_secondary
                                                } else {
                                                    palette.text_muted.alpha(inactive_alpha)
                                                };
                                                ui.text(trans)
                                                    .text_size(if is_active { 15 } else { 13 })
                                                    .text_color(trans_color);
                                            }
                                        }
                                    }
                                });

                            if need_scroll && is_active {
                                ui.scroll_into_view(&resp);
                            }
                            if line.start_ms.is_some() {
                                if resp.hovered() {
                                    ui.set_cursor(CursorIcon::Pointer);
                                }
                                if resp.clicked() {
                                    seek_ms = line.start_ms;
                                }
                            }
                        });
                    }
                });
        });

        if let Some(ms) = seek_ms {
            let target = (ms as i64 - self.state.lyrics.offset_ms).max(0) as f32 / 1000.0;
            self.seek_to(target);
        }
        if toggle_translation {
            self.config.show_lyrics_translation = !self.config.show_lyrics_translation;
            self.persist_config();
        }
        if toggle_word_timing {
            self.config.lyrics.word_timing = !self.config.lyrics.word_timing;
            self.persist_config();
        }
        if offset_delta_ms != 0 {
            self.state.lyrics.offset_ms =
                (self.state.lyrics.offset_ms + offset_delta_ms).clamp(-15_000, 15_000);
        }
        if enable_online_clicked {
            self.config.lyrics.enabled = true;
            // 默认启用网易云 + 酷狗 + LRCLIB，让逐字歌词和双语翻译即刻可用
            use crate::lyrics::provider::ProviderId;
            for p in [ProviderId::Netease, ProviderId::Kugou, ProviderId::Lrclib] {
                if !self.config.lyrics.sources.contains(&p) {
                    self.config.lyrics.sources.push(p);
                }
            }
            self.persist_config();
            self.load_lyrics_for_current_track(true);
        } else if retry_clicked {
            self.load_lyrics_for_current_track(true);
        }
    }

    /// 全屏沉浸播放界面：封面氛围背景 + 隐藏侧边栏与常规标题栏 + 超大双栏舞台 + 底部悬浮控制条。
    pub(super) fn render_fullscreen_window(
        &mut self,
        ui: &mut Ui<'_>,
        palette: &AppPalette,
        window_width: f32,
    ) {
        let mut exit = false;
        let is_dark = ui.theme().is_dark();
        let cover_palette = self.current_cover_palette();
        let bg = ambient_page_color(palette.page, cover_palette, is_dark);
        let layout = super::shell::ShellLayout::compute(window_width, true);

        ui.column().fill().bg(bg).children(|ui| {
            ui.row()
                .w_fill()
                .h(48)
                .px(24)
                .items_center()
                .children(|ui| {
                    ui.text(t!("Now Playing"))
                        .text_size(14)
                        .font_semibold()
                        .text_color(palette.text_secondary);
                    ui.spacer();
                    if ui
                        .button(t!("Exit fullscreen"))
                        .icon(CpuiIcon::Shrink)
                        .ghost()
                        .small()
                        .clicked()
                    {
                        exit = true;
                    }
                });

            ui.stack().fill().children(|ui| {
                ui.column().fill().pb(layout.player_clearance()).children(|ui| {
                    self.render_now_playing_stage(ui, palette, false, true);
                });
                self.render_player_bar(ui, palette, &layout, window_width, cover_palette.map(|(p, _)| p));
            });
        });

        if exit {
            self.exit_fullscreen(ui);
        }
    }

    /// 迷你播放器模式：紧凑置顶小窗（封面 + 歌名/当前句歌词 + 快捷传输控制 + 进度细条）。
    pub(super) fn render_mini_window(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let song = self.state.current_song().cloned();
        let cover_bmp = song
            .as_ref()
            .and_then(|s| self.song_cover_bitmap(s))
            .or_else(|| self.default_cover_bitmap());
        let is_playing = self.state.is_playing();
        let duration = self.state.current_duration_secs();
        let position = self.state.current_position_secs().min(duration.max(0.0));
        let progress = if duration > 0.0 {
            (position / duration).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let current_lyric = self.current_lyric_line_text();

        let mut leave_mini = false;
        let mut prev_clicked = false;
        let mut play_clicked = false;
        let mut next_clicked = false;

        ui.column()
            .fill()
            .bg(palette.player_surface)
            .border(1, palette.border)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .h(28)
                    .px(10)
                    .items_center()
                    .drag_window()
                    .children(|ui| {
                        ui.text(t!("Mini player"))
                            .text_size(11)
                            .font_medium()
                            .text_color(palette.text_muted);
                        ui.spacer();
                        if ui
                            .button(t!("Restore main window"))
                            .icon(CpuiIcon::WindowRestore)
                            .ghost()
                            .small()
                            .icon_only()
                            .tooltip(t!("Restore main window"))
                            .clicked()
                        {
                            leave_mini = true;
                        }
                        if ui
                            .button(t!("Close"))
                            .icon(CpuiIcon::Close)
                            .ghost()
                            .small()
                            .icon_only()
                            .tooltip(t!("Close"))
                            .clicked()
                        {
                            ui.close_window();
                        }
                    });

                ui.row()
                    .fill()
                    .px(12)
                    .pb(8)
                    .gap(12)
                    .items_center()
                    .children(|ui| {
                        let fallback_id = song.as_ref().map(|s| s.id.as_str()).unwrap_or("mini");
                        render_cover_art(
                            ui,
                            cover_bmp.as_ref(),
                            fallback_id,
                            68.0,
                            10.0,
                            24.0,
                            palette,
                        );

                        ui.column().w(Sizing::FILL).gap(4).children(|ui| {
                            if let Some(ref s) = song {
                                ui.text(&s.title)
                                    .text_size(14)
                                    .font_semibold()
                                    .text_color(palette.text)
                                    .truncate();
                                ui.text(current_lyric.as_deref().unwrap_or(&s.artist))
                                    .text_size(12)
                                    .text_color(if current_lyric.is_some() {
                                        palette.brand
                                    } else {
                                        palette.text_muted
                                    })
                                    .truncate();
                            } else {
                                ui.text(t!("No track playing"))
                                    .text_size(14)
                                    .font_semibold()
                                    .text_color(palette.text);
                            }

                            ui.row().pt(4).gap(4).items_center().children(|ui| {
                                if ui
                                    .button(t!("Previous"))
                                    .icon(CpuiIcon::SkipBack)
                                    .ghost()
                                    .small()
                                    .icon_only()
                                    .tooltip(t!("Previous track"))
                                    .clicked()
                                {
                                    prev_clicked = true;
                                }
                                if ui
                                    .button(if is_playing { t!("Pause") } else { t!("Play") })
                                    .icon(if is_playing {
                                        CpuiIcon::Pause
                                    } else {
                                        CpuiIcon::Play
                                    })
                                    .primary()
                                    .small()
                                    .icon_only()
                                    .tooltip(if is_playing { t!("Pause") } else { t!("Play") })
                                    .clicked()
                                {
                                    play_clicked = true;
                                }
                                if ui
                                    .button(t!("Next"))
                                    .icon(CpuiIcon::SkipForward)
                                    .ghost()
                                    .small()
                                    .icon_only()
                                    .tooltip(t!("Next track"))
                                    .clicked()
                                {
                                    next_clicked = true;
                                }
                                ui.spacer();
                                ui.text(format_time(position))
                                    .text_size(11)
                                    .mono()
                                    .text_color(palette.text_muted);
                            });
                        });
                    });

                let accent = palette.brand;
                let track_bg = palette.border;
                ui.canvas(Sizing::FILL, 4).paint(|p| {
                    let (w, h) = p.size();
                    p.rect(Rect::new(0.0, 0.0, w, h), track_bg);
                    if progress > 0.0 {
                        p.rect(Rect::new(0.0, 0.0, w * progress, h), accent);
                    }
                });
            });

        if prev_clicked {
            self.skip_previous();
        }
        if play_clicked {
            self.toggle_playback();
        }
        if next_clicked {
            self.skip_next();
        }
        if leave_mini {
            self.exit_mini_mode(ui);
        }
    }

    /// 独立桌面悬浮歌词窗口：支持逐字流动高亮、双语翻译、字号调节与拖拽定位。
    pub(super) fn render_overlay_lyrics_window(&mut self, ui: &mut Ui<'_>, palette: &AppPalette) {
        let font_size = self.config.lyrics.overlay.font_size.clamp(16, 40) as f32;
        let position = self.adjusted_lyrics_position();
        let position_ms = position.as_millis() as u64;
        let word_timing_enabled = self.config.lyrics.word_timing;
        let active_words = self.active_word_timed_line(position);
        let (main_line, sub_line) = self.overlay_lyrics_lines(position);
        if self.state.is_playing() && active_words.is_some() && word_timing_enabled {
            ui.request_repaint_after(Duration::from_millis(33));
        }

        let mut close_clicked = false;
        let mut shrink_font = false;
        let mut grow_font = false;
        let mut toggle_trans = false;

        ui.column()
            .fill()
            .p(10)
            .gap(4)
            .rounded(14)
            .bg(palette.player_surface.alpha(0.92))
            .border(1, palette.border.alpha(0.8))
            .drag_window()
            .children(|ui| {
                ui.row().w_fill().gap(4).items_center().children(|ui| {
                    ui.text(
                        self.state
                            .current_song()
                            .map(|s| s.title.as_str())
                            .unwrap_or("Desktop Lyrics"),
                    )
                    .text_size(11)
                    .text_color(palette.text_muted)
                    .truncate();
                    ui.spacer();
                    if ui
                        .button("A-")
                        .ghost()
                        .small()
                        .tooltip(t!("Decrease font size"))
                        .clicked()
                    {
                        shrink_font = true;
                    }
                    if ui
                        .button("A+")
                        .ghost()
                        .small()
                        .tooltip(t!("Increase font size"))
                        .clicked()
                    {
                        grow_font = true;
                    }
                    if ui
                        .button(t!("Translation"))
                        .icon(CpuiIcon::Type)
                        .ghost()
                        .small()
                        .icon_only()
                        .tooltip(t!("Toggle translation"))
                        .clicked()
                    {
                        toggle_trans = true;
                    }
                    if ui
                        .button(t!("Close"))
                        .icon(CpuiIcon::Close)
                        .ghost()
                        .small()
                        .icon_only()
                        .tooltip(t!("Close desktop lyrics"))
                        .clicked()
                    {
                        close_clicked = true;
                    }
                });

                ui.column().fill().gap(2).center().children(|ui| {
                    if let Some(ref words) = active_words.filter(|_| word_timing_enabled) {
                        render_word_timed_rich_text(
                            ui,
                            words,
                            position_ms,
                            font_size,
                            palette.text.alpha(0.32),
                            palette.brand,
                        );
                    } else {
                        ui.text(main_line)
                            .text_size(font_size)
                            .font_bold()
                            .text_color(palette.brand)
                            .self_center()
                            .truncate();
                    }
                    if let Some(sub) = sub_line {
                        ui.text(sub)
                            .text_size((font_size * 0.62).max(12.0))
                            .text_color(palette.text_secondary)
                            .self_center()
                            .truncate();
                    }
                });
            });

        if shrink_font {
            self.config.lyrics.overlay.font_size =
                self.config.lyrics.overlay.font_size.saturating_sub(2).max(16);
            self.persist_config();
        }
        if grow_font {
            self.config.lyrics.overlay.font_size =
                (self.config.lyrics.overlay.font_size + 2).min(40);
            self.persist_config();
        }
        if toggle_trans {
            self.config.lyrics.overlay.show_translation =
                !self.config.lyrics.overlay.show_translation;
            self.persist_config();
        }
        if close_clicked {
            self.state.player.desktop_lyrics_open = false;
            ui.close_window();
        }
    }

    fn active_word_timed_line(&self, position: Duration) -> Option<WordTimedLine> {
        let doc = self.state.lyrics.document.as_ref()?;
        if doc.plain {
            return None;
        }
        let idx = doc.lyrics.display_line_index(position)?;
        doc.lyrics.lines.get(idx)?.word_timing.clone()
    }

    fn current_lyric_line_text(&self) -> Option<String> {
        let doc = self.state.lyrics.document.as_ref()?;
        let idx = doc
            .lyrics
            .display_line_index(self.adjusted_lyrics_position())?;
        let line = doc.lyrics.lines.get(idx)?;
        (!line.text.trim().is_empty()).then(|| line.text.clone())
    }

    fn overlay_lyrics_lines(&self, position: Duration) -> (String, Option<String>) {
        if let Some(doc) = self.state.lyrics.document.as_ref() {
            if let Some(idx) = doc.lyrics.display_line_index(position) {
                if let Some(line) = doc.lyrics.lines.get(idx) {
                    let sub = if self.config.lyrics.overlay.show_translation {
                        line.translation
                            .clone()
                            .filter(|s| !s.trim().is_empty())
                            .or_else(|| {
                                doc.lyrics
                                    .lines
                                    .get(idx + 1)
                                    .map(|next| next.text.clone())
                                    .filter(|s| !s.trim().is_empty())
                            })
                    } else if self.config.lyrics.overlay.two_line {
                        doc.lyrics
                            .lines
                            .get(idx + 1)
                            .map(|next| next.text.clone())
                            .filter(|s| !s.trim().is_empty())
                    } else {
                        None
                    };
                    return (line.text.clone(), sub);
                }
            }
        }
        if let Some(song) = self.state.current_song() {
            (
                song.title.clone(),
                (!song.artist.trim().is_empty()).then(|| song.artist.clone()),
            )
        } else {
            (t!("No track playing").to_string(), None)
        }
    }
}

/// 逐字卡拉OK流动高亮渲染：根据每个字/词段的起止毫秒计算颜色过渡，精确点亮当前唱到的字。
fn render_word_timed_rich_text(
    ui: &mut Ui<'_>,
    words: &WordTimedLine,
    position_ms: u64,
    font_size: f32,
    base_color: Color,
    active_color: Color,
) {
    let text = words.text.as_str();
    let len = text.len();
    let segments = &words.segments;
    if segments.is_empty() {
        ui.text(text)
            .text_size(font_size)
            .line_height(font_size * 1.32)
            .font_bold()
            .text_color(active_color);
        return;
    }

    ui.rich_text::<usize>(|rt| {
        let mut cursor = 0_usize;
        for (i, seg) in segments.iter().enumerate() {
            let start = seg.text_range.start.min(len);
            let end = seg.text_range.end.min(len);
            if start > cursor && text.is_char_boundary(cursor) && text.is_char_boundary(start) {
                let gap_color = if position_ms >= seg.start_ms {
                    active_color
                } else {
                    base_color
                };
                rt.bold(&text[cursor..start]).text_color(gap_color);
            }
            if end > start && text.is_char_boundary(start) && text.is_char_boundary(end) {
                let seg_end_ms = seg
                    .end_ms
                    .or_else(|| segments.get(i + 1).map(|next| next.start_ms))
                    .or(words.end_ms)
                    .unwrap_or(seg.start_ms.saturating_add(240));
                let progress = if position_ms <= seg.start_ms {
                    0.0
                } else if position_ms >= seg_end_ms || seg_end_ms <= seg.start_ms {
                    1.0
                } else {
                    (position_ms - seg.start_ms) as f32 / (seg_end_ms - seg.start_ms) as f32
                };
                let color = base_color.mix(active_color, progress);
                rt.bold(&text[start..end]).text_color(color);
            }
            cursor = cursor.max(end);
        }
        if cursor < len && text.is_char_boundary(cursor) {
            let tail_color = if words.end_ms.is_some_and(|end| position_ms >= end) {
                active_color
            } else {
                base_color
            };
            rt.bold(&text[cursor..]).text_color(tail_color);
        }
    })
    .text_size(font_size)
    .line_height(font_size * 1.32)
    .w_fill();
}
