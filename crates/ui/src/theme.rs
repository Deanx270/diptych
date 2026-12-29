//! Design tokens derived from `DESIGN.md` (60-30-10 icon-derived Dark & Light palettes).

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorRgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl ColorRgba {
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    #[must_use]
    pub const fn from_hex(hex: u32) -> Self {
        Self {
            r: ((hex >> 16) & 0xff) as u8,
            g: ((hex >> 8) & 0xff) as u8,
            b: (hex & 0xff) as u8,
            a: 255,
        }
    }

    #[must_use]
    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    #[must_use]
    pub fn as_f32_rgba(self) -> (f32, f32, f32, f32) {
        (
            f32::from(self.r) / 255.0,
            f32::from(self.g) / 255.0,
            f32::from(self.b) / 255.0,
            f32::from(self.a) / 255.0,
        )
    }

    /// Win32 `COLORREF` (`0x00BBGGRR`).
    #[must_use]
    pub const fn to_colorref(self) -> u32 {
        (self.b as u32) << 16 | (self.g as u32) << 8 | self.r as u32
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub bg_canvas: ColorRgba,
    pub bg_surface: ColorRgba,
    pub text_primary: ColorRgba,
    pub text_secondary: ColorRgba,
    pub text_muted: ColorRgba,
    pub bg_elevated: ColorRgba,
    pub bg_sunken: ColorRgba,
    pub bg_hover: ColorRgba,
    pub border_subtle: ColorRgba,
    pub border_strong: ColorRgba,
    pub accent_solid: ColorRgba,
    pub accent_hover: ColorRgba,
    pub accent_text: ColorRgba,
    pub accent_tint: ColorRgba,
    pub accent_tint_text: ColorRgba,
    pub accent_ring: ColorRgba,
    pub on_accent: ColorRgba,
    pub success: ColorRgba,
    pub success_tint: ColorRgba,
    pub warning: ColorRgba,
    pub warning_tint: ColorRgba,
    pub danger: ColorRgba,
    pub danger_tint: ColorRgba,
    pub brand_bright: ColorRgba,
    pub brand_deep: ColorRgba,
}

impl ThemePalette {
    pub const DARK: Self = Self {
        is_dark: true,
        bg_canvas: ColorRgba::from_hex(0x16181B),
        bg_surface: ColorRgba::from_hex(0x1C1E21),
        text_primary: ColorRgba::from_hex(0xF5EFE8),
        text_secondary: ColorRgba::from_hex(0xA6A29C),
        text_muted: ColorRgba::from_hex(0x96928C),
        bg_elevated: ColorRgba::from_hex(0x24272B),
        bg_sunken: ColorRgba::from_hex(0x131518),
        bg_hover: ColorRgba::from_hex(0x2B2F35),
        border_subtle: ColorRgba::from_hex(0x2E3238),
        border_strong: ColorRgba::from_hex(0x6B717A),
        accent_solid: ColorRgba::from_hex(0xC43B10),
        accent_hover: ColorRgba::from_hex(0xB23412),
        accent_text: ColorRgba::from_hex(0xFF7A3D),
        accent_tint: ColorRgba::from_hex(0x34211A),
        accent_tint_text: ColorRgba::from_hex(0xFF8B57),
        accent_ring: ColorRgba::from_hex(0xFF6B2B),
        on_accent: ColorRgba::from_hex(0xFFF7ED),
        success: ColorRgba::from_hex(0x4FBE82),
        success_tint: ColorRgba::from_hex(0x1C2F26),
        warning: ColorRgba::from_hex(0xE5A93C),
        warning_tint: ColorRgba::from_hex(0x312818),
        danger: ColorRgba::from_hex(0xF0645B),
        danger_tint: ColorRgba::from_hex(0x351F1E),
        brand_bright: ColorRgba::from_hex(0xF74C00),
        brand_deep: ColorRgba::from_hex(0xB23412),
    };

    pub const LIGHT: Self = Self {
        is_dark: false,
        bg_canvas: ColorRgba::from_hex(0xF6F1EA),
        bg_surface: ColorRgba::from_hex(0xFFFBF6),
        text_primary: ColorRgba::from_hex(0x1C1E21),
        text_secondary: ColorRgba::from_hex(0x54514C),
        text_muted: ColorRgba::from_hex(0x645F57),
        bg_elevated: ColorRgba::from_hex(0xEDE6DC),
        bg_sunken: ColorRgba::from_hex(0xE7DFD3),
        bg_hover: ColorRgba::from_hex(0xE5DDD1),
        border_subtle: ColorRgba::from_hex(0xD8CFC3),
        border_strong: ColorRgba::from_hex(0x8A8073),
        accent_solid: ColorRgba::from_hex(0xB23412),
        accent_hover: ColorRgba::from_hex(0x992B0E),
        accent_text: ColorRgba::from_hex(0xB23412),
        accent_tint: ColorRgba::from_hex(0xF3E0D7),
        accent_tint_text: ColorRgba::from_hex(0xA32D0D),
        accent_ring: ColorRgba::from_hex(0xC83E14),
        on_accent: ColorRgba::from_hex(0xFFF7ED),
        success: ColorRgba::from_hex(0x1B7A4A),
        success_tint: ColorRgba::from_hex(0xE1F1E7),
        warning: ColorRgba::from_hex(0x8F5B00),
        warning_tint: ColorRgba::from_hex(0xF7EBCE),
        danger: ColorRgba::from_hex(0xB4232C),
        danger_tint: ColorRgba::from_hex(0xF7E1E3),
        brand_bright: ColorRgba::from_hex(0xF74C00),
        brand_deep: ColorRgba::from_hex(0xB23412),
    };

    #[must_use]
    pub const fn resolve(mode: ThemeMode, system_dark: bool) -> &'static Self {
        match mode {
            ThemeMode::Dark => &Self::DARK,
            ThemeMode::Light => &Self::LIGHT,
            ThemeMode::System => {
                if system_dark {
                    &Self::DARK
                } else {
                    &Self::LIGHT
                }
            }
        }
    }
}

pub mod spacing {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 20.0;
}

pub mod radii {
    pub const THUMB: f32 = 6.0;
    pub const ROW: f32 = 6.0;
    pub const BUTTON: f32 = 6.0;
    pub const WELL: f32 = 8.0;
    pub const WINDOW: f32 = 10.0;
}

pub mod font_sizes {
    pub const META: f32 = 12.0;
    pub const BODY: f32 = 13.0;
    pub const INPUT: f32 = 14.0;
    pub const TITLE: f32 = 15.0;
}

/// Computes the WCAG 2.2 relative luminance contrast ratio between two opaque colors.
#[must_use]
pub fn contrast_ratio(fg: ColorRgba, bg: ColorRgba) -> f64 {
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

fn relative_luminance(c: ColorRgba) -> f64 {
    let lin = |ch: u8| -> f64 {
        let s = f64::from(ch) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_palette_passes_wcag_aa() {
        let p = ThemePalette::DARK;
        assert!(contrast_ratio(p.text_primary, p.bg_canvas) >= 4.5);
        assert!(contrast_ratio(p.text_primary, p.bg_surface) >= 4.5);
        assert!(contrast_ratio(p.text_secondary, p.bg_surface) >= 4.5);
        assert!(contrast_ratio(p.text_secondary, p.bg_elevated) >= 4.5);
        assert!(contrast_ratio(p.text_muted, p.bg_surface) >= 4.5);
        assert!(contrast_ratio(p.text_muted, p.bg_elevated) >= 4.5);
        assert!(contrast_ratio(p.accent_text, p.bg_surface) >= 4.5);
        assert!(contrast_ratio(p.accent_text, p.bg_elevated) >= 4.5);
        assert!(contrast_ratio(p.accent_tint_text, p.accent_tint) >= 4.5);
        assert!(contrast_ratio(p.on_accent, p.accent_solid) >= 4.5);
        assert!(contrast_ratio(p.on_accent, p.accent_hover) >= 4.5);
        assert!(contrast_ratio(p.border_strong, p.bg_surface) >= 3.0);
        assert!(contrast_ratio(p.border_strong, p.bg_elevated) >= 3.0);
        assert!(contrast_ratio(p.accent_ring, p.bg_surface) >= 3.0);
        assert!(contrast_ratio(p.success, p.bg_surface) >= 4.5);
        assert!(contrast_ratio(p.warning, p.bg_surface) >= 4.5);
        assert!(contrast_ratio(p.danger, p.bg_surface) >= 4.5);
    }

    #[test]
    fn light_palette_passes_wcag_aa() {
        let p = ThemePalette::LIGHT;
        assert!(contrast_ratio(p.text_primary, p.bg_canvas) >= 4.5);
        assert!(contrast_ratio(p.text_primary, p.bg_surface) >= 4.5);
        assert!(contrast_ratio(p.text_secondary, p.bg_surface) >= 4.5);
        assert!(contrast_ratio(p.text_secondary, p.bg_elevated) >= 4.5);
        assert!(contrast_ratio(p.text_muted, p.bg_elevated) >= 4.5);
        assert!(contrast_ratio(p.text_muted, p.bg_sunken) >= 4.5);
        assert!(contrast_ratio(p.accent_text, p.bg_surface) >= 4.5);
        assert!(contrast_ratio(p.accent_text, p.bg_elevated) >= 4.5);
        assert!(contrast_ratio(p.accent_tint_text, p.accent_tint) >= 4.5);
        assert!(contrast_ratio(p.on_accent, p.accent_solid) >= 4.5);
        assert!(contrast_ratio(p.on_accent, p.accent_hover) >= 4.5);
        assert!(contrast_ratio(p.border_strong, p.bg_surface) >= 3.0);
        assert!(contrast_ratio(p.border_strong, p.bg_elevated) >= 3.0);
        assert!(contrast_ratio(p.accent_ring, p.bg_surface) >= 3.0);
        assert!(contrast_ratio(p.success, p.bg_surface) >= 4.5);
        assert!(contrast_ratio(p.warning, p.bg_surface) >= 4.5);
        assert!(contrast_ratio(p.danger, p.bg_surface) >= 4.5);
        // Raw icon bright orange must stay reserved for graphics, not normal text on cream.
        assert!(contrast_ratio(p.brand_bright, p.bg_surface) < 4.5);
    }

    #[test]
    fn resolve_follows_system_mode() {
        assert!(ThemePalette::resolve(ThemeMode::System, true).is_dark);
        assert!(!ThemePalette::resolve(ThemeMode::System, false).is_dark);
        assert!(ThemePalette::resolve(ThemeMode::Dark, false).is_dark);
        assert!(!ThemePalette::resolve(ThemeMode::Light, true).is_dark);
    }
}
