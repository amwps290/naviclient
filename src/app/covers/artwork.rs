//! Cover decoding and palette/color helpers.

use std::io::Cursor;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{hsla, Hsla, Image as GpuiImage, ImageFormat as GpuiImageFormat};
use image::{imageops::FilterType, ImageDecoder, ImageReader};

use crate::msg::DecodedCover;

/// 封面缓存允许保留的最大长边像素数。
/// 界面中最大封面位（详情页 264pt 宽视频封面 / 220pt 专辑封面，2x DPI）均在 512px 内；
/// 对 Bilibili 等直接返回 1920x1080/4K 原图的音源在后台统一降采样，可将单张解码内存降低 85%+。
pub(in crate::app) const MAX_COVER_EDGE: u32 = 512;
const REENCODED_JPEG_QUALITY: u8 = 86;

/// 若原图任意一边超过 `MAX_COVER_EDGE`（非动图），在后台按比例降采样并重新编码为轻量字节。
/// 既减小内存中的原图体积，也让磁盘缓存不再保存动辄 600KB–2MB 的高清大图。
pub(crate) fn normalize_cover_bytes(bytes: Vec<u8>) -> Vec<u8> {
    let Ok(format) = image::guess_format(&bytes) else {
        return bytes;
    };
    if format == image::ImageFormat::Gif {
        return bytes;
    }
    let Ok((width, height)) =
        ImageReader::with_format(Cursor::new(&bytes), format).into_dimensions()
    else {
        return bytes;
    };
    if width == 0 || height == 0 || width.max(height) <= MAX_COVER_EDGE {
        return bytes;
    }
    let Ok(mut decoder) = ImageReader::with_format(Cursor::new(&bytes), format).into_decoder()
    else {
        return bytes;
    };
    let orientation = decoder.orientation().ok();
    let Ok(mut decoded) = image::DynamicImage::from_decoder(decoder) else {
        return bytes;
    };
    if let Some(orientation) = orientation {
        decoded.apply_orientation(orientation);
    }
    let resized = decoded.resize(MAX_COVER_EDGE, MAX_COVER_EDGE, FilterType::Triangle);
    let mut encoded = Vec::new();
    let ok = if resized.color().has_alpha() {
        resized
            .write_to(&mut Cursor::new(&mut encoded), image::ImageFormat::Png)
            .is_ok()
    } else {
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut encoded,
            REENCODED_JPEG_QUALITY,
        );
        encoder.encode_image(&resized.to_rgb8()).is_ok()
    };
    if ok && !encoded.is_empty() && encoded.len() < bytes.len() {
        encoded
    } else {
        bytes
    }
}

/// 封面是否需要发起请求：
/// - 已有图像且这次不需要调色板 → 不需要（网格/队列预取的常规情形）；
/// - 已有图像但调色板还没提取、这次又需要（播放该专辑）→ 需要（补提，
///   走封面磁盘缓存，不重新走网络）；
/// - 图像还没有 → 需要。
///
/// 调色板提取耗时明显，只有播放页/侧边栏配色等少数场景需要它；
/// 网格与队列预取始终用 `want_palette = false`。关键约束：一次
/// 无调色板的预取绝不能永久“烧掉”这个封面 id，否则该专辑永远
/// 拿不到动态配色（历史上正是这只 bug：`requested_covers` 只增不减）。
pub(in crate::app) fn cover_request_needed(
    have_image: bool,
    have_palette: bool,
    want_palette: bool,
) -> bool {
    !(have_image && (!want_palette || have_palette))
}

/// 在后台线程解码封面：按需提取调色板、对超大原图降采样并构造 GPUI 图片对象，避免阻塞 UI 线程。
pub(in crate::app) fn decode_cover(bytes: Vec<u8>, want_palette: bool) -> DecodedCover {
    let decode_start = std::time::Instant::now();
    let mut bytes = normalize_cover_bytes(bytes);
    // HTTP and encoder buffers can have substantially more capacity than
    // their payload. Compact them on the loader, before caching the handle.
    bytes.shrink_to_fit();
    let palette = if want_palette {
        extract_cover_palette(&bytes)
    } else {
        None
    };
    let image = image::guess_format(&bytes)
        .ok()
        .and_then(gpui_image_format)
        .map(|format| Arc::new(GpuiImage::from_bytes(format, bytes)));
    let decode_elapsed = decode_start.elapsed();
    if decode_elapsed > Duration::from_millis(20) {
        log::debug!(
            "cover decoded on background thread in {decode_elapsed:?} palette={want_palette}"
        );
    }
    DecodedCover { palette, image }
}

#[cfg(test)]
pub(in crate::app) fn relative_luminance(color: Hsla) -> f32 {
    fn linearize(channel: f32) -> f32 {
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    }

    let rgb = color.to_rgb();
    0.2126 * linearize(rgb.r) + 0.7152 * linearize(rgb.g) + 0.0722 * linearize(rgb.b)
}

#[cfg(test)]
pub(in crate::app) fn contrast_ratio(a: Hsla, b: Hsla) -> f32 {
    let brighter = relative_luminance(a).max(relative_luminance(b));
    let darker = relative_luminance(a).min(relative_luminance(b));
    (brighter + 0.05) / (darker + 0.05)
}

pub(in crate::app) fn rgb_to_hsla(red: f32, green: f32, blue: f32) -> Hsla {
    let max = red.max(green).max(blue);
    let min = red.min(green).min(blue);
    let lightness = (max + min) * 0.5;
    let delta = max - min;

    if delta <= f32::EPSILON {
        return hsla(0.0, 0.0, lightness, 1.0);
    }

    let saturation = delta / (1.0 - (2.0 * lightness - 1.0).abs()).max(f32::EPSILON);
    let hue = if max == red {
        ((green - blue) / delta).rem_euclid(6.0)
    } else if max == green {
        (blue - red) / delta + 2.0
    } else {
        (red - green) / delta + 4.0
    } / 6.0;

    hsla(hue, saturation, lightness, 1.0)
}

pub(in crate::app) fn extract_cover_palette(bytes: &[u8]) -> Option<(Hsla, Hsla)> {
    let image = image::load_from_memory(bytes)
        .ok()?
        .thumbnail(32, 32)
        .to_rgb8();
    let mut average = [0.0_f32; 3];
    let mut vivid = [0.0_f32; 3];
    let mut count = 0.0_f32;
    let mut vivid_weight = 0.0_f32;

    for pixel in image.pixels() {
        let red = f32::from(pixel[0]) / 255.0;
        let green = f32::from(pixel[1]) / 255.0;
        let blue = f32::from(pixel[2]) / 255.0;
        average[0] += red;
        average[1] += green;
        average[2] += blue;
        count += 1.0;

        let color = rgb_to_hsla(red, green, blue);
        if color.s > 0.25 && color.l > 0.12 && color.l < 0.88 {
            let weight = color.s * (1.0 - (color.l - 0.5).abs());
            vivid[0] += red * weight;
            vivid[1] += green * weight;
            vivid[2] += blue * weight;
            vivid_weight += weight;
        }
    }

    if count == 0.0 {
        return None;
    }

    let mut base = rgb_to_hsla(average[0] / count, average[1] / count, average[2] / count);
    let mut accent = if vivid_weight > 0.0 {
        rgb_to_hsla(
            vivid[0] / vivid_weight,
            vivid[1] / vivid_weight,
            vivid[2] / vivid_weight,
        )
    } else {
        base
    };

    base.s = base.s.clamp(0.2, 0.72);
    base.l = base.l.clamp(0.35, 0.62);
    accent.s = (accent.s * 1.12).clamp(0.32, 0.86);
    accent.l = accent.l.clamp(0.38, 0.6);
    if (base.h - accent.h).abs() < 0.035 {
        accent.h = (accent.h + 0.08) % 1.0;
    }

    Some((base, accent))
}

pub(in crate::app) fn gpui_image_format(format: image::ImageFormat) -> Option<GpuiImageFormat> {
    match format {
        image::ImageFormat::Png => Some(GpuiImageFormat::Png),
        image::ImageFormat::Jpeg => Some(GpuiImageFormat::Jpeg),
        image::ImageFormat::WebP => Some(GpuiImageFormat::Webp),
        image::ImageFormat::Gif => Some(GpuiImageFormat::Gif),
        image::ImageFormat::Bmp => Some(GpuiImageFormat::Bmp),
        image::ImageFormat::Tiff => Some(GpuiImageFormat::Tiff),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
