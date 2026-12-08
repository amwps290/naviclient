//! 暖石色（Stone）与莓红色（Berry）主题定义，与项目既有视觉语言保持一致。

use cpui::{BaseColor, Color, Theme};

/// 应用级扩展色板，补充 `cpui::Theme` 未覆盖的层次与状态色。
#[derive(Clone, Copy, Debug)]
pub(super) struct AppPalette {
    pub(super) page: Color,
    pub(super) raised: Color,
    pub(super) sunken: Color,
    pub(super) text: Color,
    pub(super) text_secondary: Color,
    pub(super) text_muted: Color,
    pub(super) brand: Color,
    pub(super) brand_hover: Color,
    pub(super) brand_active: Color,
    pub(super) brand_soft: Color,
    pub(super) on_brand: Color,
    pub(super) border: Color,
    pub(super) online: Color,
    pub(super) warning: Color,
    pub(super) player_surface: Color,
}

pub(super) const LIGHT_PALETTE: AppPalette = AppPalette {
    page: Color::hex(0xF7F3EE),
    raised: Color::hex(0xFFFFFF),
    sunken: Color::hex(0xEFE9E2),
    text: Color::hex(0x1C1917),
    text_secondary: Color::hex(0x57534E),
    text_muted: Color::hex(0x6F6863),
    brand: Color::hex(0xB53660),
    brand_hover: Color::hex(0x9E2D53),
    brand_active: Color::hex(0x882546),
    brand_soft: Color::hex(0xF2E4E3),
    on_brand: Color::hex(0xFFFFFF),
    border: Color::hex(0xE7E0D8),
    online: Color::hex(0x2F7D4F),
    warning: Color::hex(0xD97706),
    player_surface: Color::hex(0xFFFDFB),
};

pub(super) const DARK_PALETTE: AppPalette = AppPalette {
    page: Color::hex(0x1C1917),
    raised: Color::hex(0x292524),
    sunken: Color::hex(0x24201E),
    text: Color::hex(0xF5F5F4),
    text_secondary: Color::hex(0xD6D3D1),
    text_muted: Color::hex(0xA8A29E),
    brand: Color::hex(0xF28AA8),
    brand_hover: Color::hex(0xF5A0B8),
    brand_active: Color::hex(0xF7B3C6),
    brand_soft: Color::hex(0x3A292B),
    on_brand: Color::hex(0x1C1917),
    border: Color::hex(0x3A3431),
    online: Color::hex(0x6FCF9F),
    warning: Color::hex(0xF59E0B),
    player_surface: Color::hex(0x262220),
};

pub(super) fn palette_for(is_dark: bool) -> AppPalette {
    if is_dark {
        DARK_PALETTE
    } else {
        LIGHT_PALETTE
    }
}

/// 构造 CPUI 浅色与深色主题。
pub(super) fn app_themes() -> (Theme, Theme) {
    let light = Theme {
        background: LIGHT_PALETTE.page,
        foreground: LIGHT_PALETTE.text,
        surface: LIGHT_PALETTE.raised,
        muted: LIGHT_PALETTE.sunken,
        muted_foreground: LIGHT_PALETTE.text_secondary,
        border: LIGHT_PALETTE.border,
        border_strong: Color::hex(0xD6CCC0),
        accent: LIGHT_PALETTE.brand,
        accent_hover: LIGHT_PALETTE.brand_hover,
        accent_active: LIGHT_PALETTE.brand_active,
        accent_foreground: LIGHT_PALETTE.on_brand,
        secondary: Color::hex(0xEAE3DA),
        secondary_foreground: LIGHT_PALETTE.text,
        danger: Color::hex(0xC9353F),
        danger_hover: Color::hex(0xB32C35),
        danger_active: Color::hex(0x9B242C),
        danger_foreground: Color::hex(0xFFFFFF),
        success: LIGHT_PALETTE.online,
        warning: LIGHT_PALETTE.warning,
        ring: LIGHT_PALETTE.brand.alpha(0.28),
        selection: LIGHT_PALETTE.brand.alpha(0.22),
        radius_sm: 6.0,
        radius: 8.0,
        radius_lg: 14.0,
        ..Theme::light()
            .with_base_color(BaseColor::Stone)
            .with_accent(LIGHT_PALETTE.brand)
    };

    let dark = Theme {
        background: DARK_PALETTE.page,
        foreground: DARK_PALETTE.text,
        surface: DARK_PALETTE.raised,
        muted: DARK_PALETTE.sunken,
        muted_foreground: DARK_PALETTE.text_secondary,
        border: DARK_PALETTE.border,
        border_strong: Color::hex(0x4E4642),
        accent: DARK_PALETTE.brand,
        accent_hover: DARK_PALETTE.brand_hover,
        accent_active: DARK_PALETTE.brand_active,
        accent_foreground: DARK_PALETTE.on_brand,
        secondary: Color::hex(0x342F2C),
        secondary_foreground: DARK_PALETTE.text,
        danger: Color::hex(0xF27D83),
        danger_hover: Color::hex(0xF59499),
        danger_active: Color::hex(0xF8AAAC),
        danger_foreground: Color::hex(0x1C1917),
        success: DARK_PALETTE.online,
        warning: DARK_PALETTE.warning,
        ring: DARK_PALETTE.brand.alpha(0.36),
        selection: DARK_PALETTE.brand.alpha(0.32),
        radius_sm: 6.0,
        radius: 8.0,
        radius_lg: 14.0,
        ..Theme::dark()
            .with_base_color(BaseColor::Stone)
            .with_accent(DARK_PALETTE.brand)
    };

    (light, dark)
}

/// 布局尺寸常量，沿用项目设计规范。
pub(super) mod metrics {
    pub(in crate::cpui_app) const TOPBAR_HEIGHT: f32 = 44.0;
    pub(in crate::cpui_app) const SIDEBAR_WIDTH: f32 = 204.0;
    pub(in crate::cpui_app) const SIDEBAR_COLLAPSED_WIDTH: f32 = 56.0;
    pub(in crate::cpui_app) const QUEUE_DRAWER_WIDTH: f32 = 340.0;
    pub(in crate::cpui_app) const QUEUE_DRAWER_COMPACT_WIDTH: f32 = 280.0;
    pub(in crate::cpui_app) const PLAYER_HEIGHT: f32 = 76.0;
    pub(in crate::cpui_app) const PLAYER_COMPACT_HEIGHT: f32 = 66.0;
    pub(in crate::cpui_app) const PLAYER_MARGIN: f32 = 12.0;
    pub(in crate::cpui_app) const PLAYER_COMPACT_MARGIN: f32 = 8.0;
    pub(in crate::cpui_app) const COMPACT_BREAKPOINT: f32 = 880.0;
    pub(in crate::cpui_app) const WIDE_CHIP_BREAKPOINT: f32 = 1120.0;
    pub(in crate::cpui_app) const PAGE_PADDING: f32 = 28.0;
    pub(in crate::cpui_app) const PAGE_PADDING_COMPACT: f32 = 18.0;
}
