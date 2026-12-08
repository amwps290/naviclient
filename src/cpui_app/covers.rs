//! 封面图片异步加载、磁盘缓存复用、封面氛围提色、内存 LRU 缓存与黑胶旋转采样。

use std::collections::{HashMap, HashSet, VecDeque};

use cpui::{Bitmap, Color, IconName as CpuiIcon, Ui};
use image::imageops::FilterType;

use crate::source::SourceId;

use super::state::swatch_for_key;
use super::theme::AppPalette;

const MAX_MEMORY_COVERS: usize = 180;
const DECODE_MAX_EDGE: u32 = 320;
const DEFAULT_COVER_PNG: &[u8] = include_bytes!("../../assets/default-cover-256.png");

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct CoverKey {
    pub(super) source: SourceId,
    pub(super) cover_id: String,
}

impl CoverKey {
    pub(super) fn new(source: SourceId, cover_id: impl Into<String>) -> Self {
        Self {
            source,
            cover_id: cover_id.into(),
        }
    }
}

#[derive(Clone)]
pub(super) struct DecodedCoverAsset {
    pub(super) bitmap: Bitmap,
    pub(super) rgba: Vec<u8>,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) palette: (Color, Color),
}

pub(super) struct CoverStore {
    default_cover: Option<DecodedCoverAsset>,
    assets: HashMap<CoverKey, DecodedCoverAsset>,
    lru: VecDeque<CoverKey>,
    pending: HashSet<CoverKey>,
    failed: HashSet<CoverKey>,
}

impl CoverStore {
    pub(super) fn new() -> Self {
        let default_cover = decode_cover_asset(DEFAULT_COVER_PNG, DECODE_MAX_EDGE);
        Self {
            default_cover,
            assets: HashMap::new(),
            lru: VecDeque::new(),
            pending: HashSet::new(),
            failed: HashSet::new(),
        }
    }

    pub(super) fn default_cover(&self) -> Option<&Bitmap> {
        self.default_cover.as_ref().map(|a| &a.bitmap)
    }

    pub(super) fn default_asset(&self) -> Option<&DecodedCoverAsset> {
        self.default_cover.as_ref()
    }

    pub(super) fn get(&self, source: &SourceId, cover_id: &str) -> Option<&Bitmap> {
        let key = CoverKey::new(source.clone(), cover_id);
        self.assets.get(&key).map(|a| &a.bitmap)
    }

    pub(super) fn get_asset(&self, source: &SourceId, cover_id: &str) -> Option<&DecodedCoverAsset> {
        let key = CoverKey::new(source.clone(), cover_id);
        self.assets.get(&key)
    }

    /// 如果封面尚未在内存、请求队列或失败集合中，标记为 pending 并返回需要加载的 key。
    pub(super) fn mark_needed(&mut self, source: &SourceId, cover_id: &str) -> Option<CoverKey> {
        if cover_id.trim().is_empty() {
            return None;
        }
        let key = CoverKey::new(source.clone(), cover_id);
        if self.assets.contains_key(&key)
            || self.pending.contains(&key)
            || self.failed.contains(&key)
        {
            return None;
        }
        self.pending.insert(key.clone());
        Some(key)
    }

    pub(super) fn finish(&mut self, key: CoverKey, asset: Option<DecodedCoverAsset>) {
        self.pending.remove(&key);
        match asset {
            Some(asset) => {
                self.failed.remove(&key);
                if !self.assets.contains_key(&key) {
                    self.lru.push_back(key.clone());
                }
                self.assets.insert(key, asset);
                while self.assets.len() > MAX_MEMORY_COVERS {
                    if let Some(evicted) = self.lru.pop_front() {
                        self.assets.remove(&evicted);
                    } else {
                        break;
                    }
                }
            }
            None => {
                self.failed.insert(key);
            }
        }
    }

    pub(super) fn clear_failures(&mut self) {
        self.failed.clear();
    }
}

/// 将原始 PNG/JPEG/WebP 字节解码并等比降采样为 `DecodedCoverAsset`（含提色与 RGBA 像素）。
pub(super) fn decode_cover_asset(bytes: &[u8], max_edge: u32) -> Option<DecodedCoverAsset> {
    let img = image::load_from_memory(bytes).ok()?;
    let resized = if img.width().max(img.height()) > max_edge {
        img.resize(max_edge, max_edge, FilterType::Triangle)
    } else {
        img
    };
    let rgba_img = resized.to_rgba8();
    let (width, height) = (rgba_img.width(), rgba_img.height());
    let rgba = rgba_img.into_raw();
    let palette = extract_palette(&rgba, width, height);
    let bitmap = Bitmap::from_rgba(width, height, rgba.clone())?;
    Some(DecodedCoverAsset {
        bitmap,
        rgba,
        width,
        height,
        palette,
    })
}

/// 从封面像素中提取柔和的主色与辅色，用于正在播放页氛围背景染色。
fn extract_palette(rgba: &[u8], width: u32, height: u32) -> (Color, Color) {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return (Color::hex(0xB53660), Color::hex(0x52648B));
    }

    let step_x = (w / 16).max(1);
    let step_y = (h / 16).max(1);
    let mut sum_r = 0.0_f32;
    let mut sum_g = 0.0_f32;
    let mut sum_b = 0.0_f32;
    let mut sum_w = 0.0_f32;

    let mut vivid_r = 0.0_f32;
    let mut vivid_g = 0.0_f32;
    let mut vivid_b = 0.0_f32;
    let mut vivid_w = 0.0_f32;

    for y in (0..h).step_by(step_y) {
        for x in (0..w).step_by(step_x) {
            let idx = (y * w + x) * 4;
            let a = rgba[idx + 3] as f32 / 255.0;
            if a < 0.5 {
                continue;
            }
            let r = rgba[idx] as f32 / 255.0;
            let g = rgba[idx + 1] as f32 / 255.0;
            let b = rgba[idx + 2] as f32 / 255.0;
            let max_c = r.max(g).max(b);
            let min_c = r.min(g).min(b);
            let sat = if max_c > 0.001 {
                (max_c - min_c) / max_c
            } else {
                0.0
            };
            let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let weight = 0.2 + sat * 1.4;
            sum_r += r * weight;
            sum_g += g * weight;
            sum_b += b * weight;
            sum_w += weight;

            if sat > 0.22 && lum > 0.14 && lum < 0.88 {
                let vw = sat * sat;
                vivid_r += r * vw;
                vivid_g += g * vw;
                vivid_b += b * vw;
                vivid_w += vw;
            }
        }
    }

    let primary = if vivid_w > 0.01 {
        Color {
            r: vivid_r / vivid_w,
            g: vivid_g / vivid_w,
            b: vivid_b / vivid_w,
            a: 1.0,
        }
    } else if sum_w > 0.01 {
        Color {
            r: sum_r / sum_w,
            g: sum_g / sum_w,
            b: sum_b / sum_w,
            a: 1.0,
        }
    } else {
        Color::hex(0xB53660)
    };

    let secondary = if sum_w > 0.01 {
        Color {
            r: sum_r / sum_w,
            g: sum_g / sum_w,
            b: sum_b / sum_w,
            a: 1.0,
        }
    } else {
        primary
    };

    (primary, secondary)
}

/// 将源封面居中裁切并按 `angle_rad` 旋转采样为 `side × side` 的圆形 RGBA 贴图（带边缘抗锯齿与中心轴孔）。
pub(super) fn rotate_vinyl_label_rgba(
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    side: u32,
    angle_rad: f32,
) -> Vec<u8> {
    let side_usize = side as usize;
    let mut out = vec![0_u8; side_usize * side_usize * 4];
    if src_w == 0 || src_h == 0 || side == 0 || src_rgba.len() < (src_w * src_h * 4) as usize {
        return out;
    }

    let half = side as f32 * 0.5;
    let outer_r = half - 1.0;
    let hole_r = (side as f32 * 0.032).max(2.5);
    let src_min = src_w.min(src_h) as f32;
    let src_cx = src_w as f32 * 0.5;
    let src_cy = src_h as f32 * 0.5;
    let scale = src_min / (outer_r * 2.0);
    let (sin_a, cos_a) = (-angle_rad).sin_cos();
    let sw_max = (src_w - 1) as i32;
    let sh_max = (src_h - 1) as i32;
    let sw = src_w as usize;

    for y in 0..side_usize {
        let dy = (y as f32 + 0.5) - half;
        for x in 0..side_usize {
            let dx = (x as f32 + 0.5) - half;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist > outer_r + 1.0 || dist < hole_r - 1.0 {
                continue;
            }
            // 外圆与中心轴孔的平滑抗锯齿覆盖度（1.25 物理像素过渡）
            let outer_cov = ((outer_r + 0.65 - dist) / 1.25).clamp(0.0, 1.0);
            let inner_cov = ((dist - (hole_r - 0.65)) / 1.25).clamp(0.0, 1.0);
            let cov = outer_cov * inner_cov;
            if cov <= 0.001 {
                continue;
            }

            let sx = (dx * cos_a - dy * sin_a) * scale + src_cx - 0.5;
            let sy = (dx * sin_a + dy * cos_a) * scale + src_cy - 0.5;
            let x0 = (sx.floor() as i32).clamp(0, sw_max);
            let y0 = (sy.floor() as i32).clamp(0, sh_max);
            let x1 = (x0 + 1).min(sw_max);
            let y1 = (y0 + 1).min(sh_max);
            let fx = (sx - x0 as f32).clamp(0.0, 1.0);
            let fy = (sy - y0 as f32).clamp(0.0, 1.0);

            let i00 = (y0 as usize * sw + x0 as usize) * 4;
            let i10 = (y0 as usize * sw + x1 as usize) * 4;
            let i01 = (y1 as usize * sw + x0 as usize) * 4;
            let i11 = (y1 as usize * sw + x1 as usize) * 4;

            let w00 = (1.0 - fx) * (1.0 - fy);
            let w10 = fx * (1.0 - fy);
            let w01 = (1.0 - fx) * fy;
            let w11 = fx * fy;

            let dst = (y * side_usize + x) * 4;
            for c in 0..3 {
                let v = src_rgba[i00 + c] as f32 * w00
                    + src_rgba[i10 + c] as f32 * w10
                    + src_rgba[i01 + c] as f32 * w01
                    + src_rgba[i11 + c] as f32 * w11;
                out[dst + c] = v.round().clamp(0.0, 255.0) as u8;
            }
            let a = src_rgba[i00 + 3] as f32 * w00
                + src_rgba[i10 + 3] as f32 * w10
                + src_rgba[i01 + 3] as f32 * w01
                + src_rgba[i11 + 3] as f32 * w11;
            out[dst + 3] = (a * cov).round().clamp(0.0, 255.0) as u8;
        }
    }

    out
}

/// 1:1 像素级预渲染黑胶唱片底盘（钢琴黑渐变 + `vinyl-grooves.svg` 分段细沟槽 + `vinyl-highlight.svg` 平滑光束带）。
/// 启动时仅生成一次，绘制时零每帧计算开销。
pub(super) fn generate_vinyl_disc_rgba(side: u32) -> Vec<u8> {
    let n = side as usize;
    let mut out = vec![0_u8; n * n * 4];
    if n == 0 {
        return out;
    }

    // 与 `assets/icons/vinyl-grooves.svg` (256x256 viewBox) 一致的沟槽半径与透明度
    const GROOVE_RINGS: &[(f32, f32, f32)] = &[
        (66.5, 0.7, 0.32),
        (68.0, 0.55, 0.55),
        (70.0, 0.55, 0.55),
        (72.0, 0.55, 0.55),
        (74.0, 0.55, 0.55),
        (76.0, 0.55, 0.55),
        (78.0, 0.55, 0.55),
        (80.0, 0.55, 0.55),
        (82.0, 1.0, 0.50),
        (84.0, 0.55, 0.42),
        (86.0, 0.55, 0.42),
        (88.0, 0.55, 0.42),
        (90.0, 0.55, 0.42),
        (92.0, 0.55, 0.42),
        (94.0, 0.55, 0.42),
        (96.0, 1.0, 0.50),
        (98.0, 0.55, 0.55),
        (100.0, 0.55, 0.55),
        (102.0, 0.55, 0.55),
        (104.0, 0.55, 0.55),
        (106.0, 0.55, 0.55),
        (108.0, 0.55, 0.55),
        (110.0, 1.0, 0.45),
        (112.0, 0.55, 0.38),
        (114.0, 0.55, 0.38),
        (116.0, 0.55, 0.30),
        (118.0, 0.55, 0.30),
        (120.0, 0.55, 0.30),
        (122.0, 0.55, 0.22),
    ];

    let half = side as f32 * 0.5;
    let outer_r = half - 1.0;
    let to_svg = 128.0 / outer_r;
    // 主光束 -38°、副光束 142°（对应 vinyl-highlight.svg）
    let (s1, c1) = (-38.0_f32).to_radians().sin_cos();
    let (s2, c2) = (142.0_f32).to_radians().sin_cos();
    // 132° 底盘渐变方向向量
    let (sg, cg) = (132.0_f32).to_radians().sin_cos();

    for y in 0..n {
        let dy = (y as f32 + 0.5) - half;
        for x in 0..n {
            let dx = (x as f32 + 0.5) - half;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist > outer_r + 1.0 {
                continue;
            }
            let edge_cov = ((outer_r + 0.65 - dist) / 1.25).clamp(0.0, 1.0);
            if edge_cov <= 0.001 {
                continue;
            }

            // 1. 132° 钢琴黑底盘渐变（原版 hsla(0, 0, 0.115) -> hsla(0, 0, 0.025)）
            let grad_t = (((dx * cg + dy * sg) / (outer_r * 2.0)) + 0.5).clamp(0.0, 1.0);
            let mut lum = 0.115 + (0.025 - 0.115) * grad_t;

            // 外缘微光倒角（1.5px 内环）
            let rim = (1.0 - ((outer_r - dist) / 1.8).abs()).clamp(0.0, 1.0);
            lum += rim * 0.09;

            // 2. 分段细沟槽（在 66.5..123 svg 半径范围内）
            let r_svg = dist * to_svg;
            if (65.5..=123.5).contains(&r_svg) {
                let mut groove_alpha = 0.0_f32;
                for &(gr, gw, ga) in GROOVE_RINGS {
                    let d = (r_svg - gr).abs();
                    if d < gw + 0.45 {
                        let cov = (1.0 - (d / (gw + 0.45))).clamp(0.0, 1.0);
                        groove_alpha = groove_alpha.max(cov * ga * 0.14);
                    }
                }
                lum += groove_alpha;

                // 3. 平滑对角丝绸高光带（vinyl-highlight.svg）
                let u1 = (dx * c1 + dy * s1) * to_svg; // -128..128
                let sheen1 = (-((u1 - 2.0) / 26.0).powi(2)).exp() * 0.115
                    + (-((u1 - 4.0) / 10.0).powi(2)).exp() * 0.065;
                let u2 = (dx * c2 + dy * s2) * to_svg;
                let sheen2 = (-((u2 - 22.0) / 16.0).powi(2)).exp() * 0.045;
                // 环内外柔和渐隐，避免生硬切边
                let ring_fade = ((r_svg - 66.0) / 3.0).clamp(0.0, 1.0)
                    * ((124.0 - r_svg) / 3.0).clamp(0.0, 1.0);
                lum += (sheen1 + sheen2) * ring_fade;
            }

            let v = (lum.clamp(0.0, 1.0) * 255.0).round() as u8;
            let dst = (y * n + x) * 4;
            // 极轻微的暖黑调，与项目 Stone 色系自然融合
            out[dst] = v;
            out[dst + 1] = v.saturating_sub(1);
            out[dst + 2] = v.saturating_sub(1);
            out[dst + 3] = (edge_cov * 255.0).round() as u8;
        }
    }

    out
}

/// 统一渲染带圆角的封面图或低饱和兜底占位块。
pub(super) fn render_cover_art(
    ui: &mut Ui<'_>,
    bitmap: Option<&Bitmap>,
    fallback_key: &str,
    size: f32,
    radius: f32,
    icon_size: f32,
    palette: &AppPalette,
) {
    if let Some(bmp) = bitmap {
        ui.column()
            .size(size, size)
            .rounded(radius)
            .overflow_hidden()
            .bg(palette.sunken)
            .center()
            .children(|ui| {
                ui.image(bmp).size(size, size);
            });
    } else {
        ui.column()
            .size(size, size)
            .rounded(radius)
            .bg(swatch_for_key(fallback_key))
            .center()
            .children(|ui| {
                ui.icon(CpuiIcon::Music)
                    .size(icon_size)
                    .text_color(palette.on_brand.alpha(0.9));
            });
    }
}
