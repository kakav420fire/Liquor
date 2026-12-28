//! Theme palette and design tokens for Liquor's in-game overlays.
//!
//! The default **Liquor** palette is the launcher's (`launcher/src/app.css`):
//! flat near-black panels, thin grey lines, white and grey text, with the
//! logo's yellow-green as the only accent. The `LARP_OVERLAY_THEME` presets
//! (`sunset`, `ember`, `obsidian`, `paper`, `zinc`, `chalk`, `ink`) and
//! custom `key=#rrggbb` token overrides recolour the same layout.

use std::sync::OnceLock;

/// Shared geometry tokens (logical px, multiplied by each overlay's scale)
/// used by both the F9 performance panel and the F10 settings menu so the two
/// read as one family. The launcher's controls have a 4px radius.
pub(crate) mod metrics {
    /// The panels themselves.
    pub(crate) const RADIUS_PANEL: f32 = 8.0;
    /// Rows, tabs, value boxes and buttons.
    pub(crate) const RADIUS_CONTROL: f32 = 4.0;
}

/// Base 13-token palette shared by every in-game overlay (F9 performance HUD,
/// F10 Liquor settings menu, pipeline progress bar, and advisor alerts).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OverlayPalette {
    pub(crate) name: &'static str,
    pub(crate) bg: [u8; 3],
    pub(crate) bg_elevated: [u8; 3],
    pub(crate) surface: [u8; 3],
    pub(crate) surface_hover: [u8; 3],
    pub(crate) border: [u8; 3],
    pub(crate) border_strong: [u8; 3],
    pub(crate) fg: [u8; 3],
    pub(crate) fg_muted: [u8; 3],
    pub(crate) fg_subtle: [u8; 3],
    pub(crate) accent: [u8; 3],
    pub(crate) ok: [u8; 3],
    pub(crate) warn: [u8; 3],
    pub(crate) danger: [u8; 3],
}

/// Linear RGB interpolation between `a` and `b` at factor `t` in `[0, 1]`.
pub(crate) fn blend(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| {
        (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    })
}

/// Pairs an RGB colour with an explicit opacity byte (`0..=255`).
#[inline]
pub(crate) const fn rgba([r, g, b]: [u8; 3], a: u8) -> [u8; 4] {
    [r, g, b, a]
}

fn parse_hex_rgb(value: &str) -> Option<[u8; 3]> {
    let hex = value.trim().strip_prefix('#').unwrap_or(value.trim());
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r, g, b])
}

/// Perceived Rec.709 luminance (`0.0..=255.0`).
pub(crate) fn luma([r, g, b]: [u8; 3]) -> f32 {
    0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)
}

impl OverlayPalette {
    /// The Liquor launcher's own colours (`launcher/src/app.css`); the accent
    /// is the middle of the logo's gradient.
    pub(crate) const LIQUOR: Self = Self {
        name: "LIQUOR",
        bg: [0x11, 0x13, 0x18],
        bg_elevated: [0x11, 0x13, 0x18],
        surface: [0x1b, 0x1e, 0x26],
        surface_hover: [0x22, 0x26, 0x30],
        border: [0x26, 0x2a, 0x33],
        border_strong: [0x3a, 0x40, 0x4d],
        fg: [0xe8, 0xe9, 0xed],
        fg_muted: [0x9d, 0xa3, 0xb0],
        fg_subtle: [0x7f, 0x86, 0x94],
        accent: [0xbd, 0xd3, 0x04],
        ok: [0xa5, 0xda, 0x07],
        warn: [0xe8, 0xa8, 0x3c],
        danger: [0xf0, 0x6a, 0x6a],
    };

    /// Tequila's evening palette, kept as a preset.
    pub(crate) const SUNSET: Self = Self {
        name: "SUNSET",
        bg: [0x07, 0x14, 0x2b],
        bg_elevated: [0x0b, 0x1d, 0x3d],
        surface: [0x11, 0x29, 0x54],
        surface_hover: [0x17, 0x37, 0x6e],
        border: [0x1e, 0x3e, 0x78],
        border_strong: [0x39, 0x68, 0xb8],
        fg: [0xf3, 0xf7, 0xff],
        fg_muted: [0xa9, 0xc2, 0xe8],
        fg_subtle: [0x6d, 0x8c, 0xc0],
        accent: [0xff, 0x74, 0xbe],
        ok: [0x5e, 0xea, 0xd4],
        warn: [0xfb, 0xbf, 0x24],
        danger: [0xfb, 0x71, 0x85],
    };

    pub(crate) const EMBER: Self = Self {
        name: "EMBER",
        bg: [0x0c, 0x0b, 0x0a],
        bg_elevated: [0x14, 0x12, 0x10],
        surface: [0x1c, 0x19, 0x17],
        surface_hover: [0x26, 0x22, 0x1f],
        border: [0x2a, 0x25, 0x22],
        border_strong: [0x43, 0x3b, 0x35],
        fg: [0xf5, 0xf2, 0xee],
        fg_muted: [0xa8, 0x9f, 0x96],
        fg_subtle: [0x73, 0x6a, 0x62],
        accent: [0xf9, 0x73, 0x16],
        ok: [0x4a, 0xde, 0x80],
        warn: [0xfb, 0xbf, 0x24],
        danger: [0xf8, 0x71, 0x71],
    };

    pub(crate) const OBSIDIAN: Self = Self {
        name: "OBSIDIAN",
        bg: [0x0c, 0x0c, 0x0c],
        bg_elevated: [0x12, 0x12, 0x12],
        surface: [0x18, 0x18, 0x18],
        surface_hover: [0x22, 0x22, 0x22],
        border: [0x26, 0x26, 0x26],
        border_strong: [0x3e, 0x3e, 0x3e],
        fg: [0xf2, 0xf2, 0xf2],
        fg_muted: [0xa3, 0xa3, 0xa3],
        fg_subtle: [0x6e, 0x6e, 0x6e],
        accent: [0xf5, 0xf5, 0xf5],
        ok: [0x7f, 0xa6, 0x8a],
        warn: [0xbf, 0xa0, 0x6c],
        danger: [0xbf, 0x75, 0x75],
    };

    pub(crate) const PAPER: Self = Self {
        name: "PAPER",
        bg: [0xf7, 0xf6, 0xf3],
        bg_elevated: [0xfd, 0xfd, 0xfc],
        surface: [0xef, 0xed, 0xe8],
        surface_hover: [0xe5, 0xe2, 0xdb],
        border: [0xde, 0xdb, 0xd4],
        border_strong: [0xb5, 0xb0, 0xa6],
        fg: [0x14, 0x14, 0x13],
        fg_muted: [0x52, 0x50, 0x4c],
        fg_subtle: [0x82, 0x7f, 0x78],
        accent: [0x14, 0x14, 0x13],
        ok: [0x3f, 0x6b, 0x4b],
        warn: [0x8f, 0x6c, 0x2e],
        danger: [0x94, 0x3d, 0x3d],
    };

    pub(crate) const ZINC: Self = Self {
        name: "ZINC",
        bg: [0x18, 0x18, 0x1b],
        bg_elevated: [0x1f, 0x1f, 0x23],
        surface: [0x27, 0x27, 0x2c],
        surface_hover: [0x31, 0x31, 0x38],
        border: [0x32, 0x32, 0x3a],
        border_strong: [0x4d, 0x4d, 0x59],
        fg: [0xf4, 0xf4, 0xf6],
        fg_muted: [0xa1, 0xa1, 0xaa],
        fg_subtle: [0x71, 0x71, 0x7a],
        accent: [0xf4, 0xf4, 0xf6],
        ok: [0x7e, 0xa6, 0x8d],
        warn: [0xc2, 0xa4, 0x6e],
        danger: [0xc2, 0x78, 0x7c],
    };

    pub(crate) const CHALK: Self = Self {
        name: "CHALK",
        bg: [0xe6, 0xe6, 0xe4],
        bg_elevated: [0xf0, 0xf0, 0xee],
        surface: [0xdc, 0xdc, 0xd9],
        surface_hover: [0xd0, 0xd0, 0xcc],
        border: [0xc4, 0xc4, 0xc0],
        border_strong: [0x92, 0x92, 0x8d],
        fg: [0x17, 0x17, 0x17],
        fg_muted: [0x4a, 0x4a, 0x48],
        fg_subtle: [0x72, 0x72, 0x6f],
        accent: [0x1a, 0x1a, 0x1a],
        ok: [0x38, 0x61, 0x44],
        warn: [0x87, 0x64, 0x28],
        danger: [0x8c, 0x38, 0x38],
    };

    pub(crate) const INK: Self = Self {
        name: "INK",
        bg: [0x00, 0x00, 0x00],
        bg_elevated: [0x08, 0x08, 0x08],
        surface: [0x11, 0x11, 0x11],
        surface_hover: [0x1d, 0x1d, 0x1d],
        border: [0x2c, 0x2c, 0x2c],
        border_strong: [0x68, 0x68, 0x68],
        fg: [0xff, 0xff, 0xff],
        fg_muted: [0xc2, 0xc2, 0xc2],
        fg_subtle: [0x80, 0x80, 0x80],
        accent: [0xff, 0xff, 0xff],
        ok: [0xff, 0xff, 0xff],
        warn: [0xb8, 0xb8, 0xb8],
        danger: [0xff, 0xff, 0xff],
    };

    pub(crate) fn from_preset(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "liquor" => Some(Self::LIQUOR),
            "sunset" => Some(Self::SUNSET),
            "ember" => Some(Self::EMBER),
            "obsidian" => Some(Self::OBSIDIAN),
            "paper" => Some(Self::PAPER),
            "zinc" => Some(Self::ZINC),
            "chalk" => Some(Self::CHALK),
            "ink" => Some(Self::INK),
            _ => None,
        }
    }

    pub(crate) fn parse(spec: &str) -> Self {
        let mut p = Self::LIQUOR;
        for part in spec.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            if let Some((key, val)) = part.split_once('=') {
                if key.eq_ignore_ascii_case("preset") {
                    if let Some(preset) = Self::from_preset(val) {
                        p = preset;
                    }
                    continue;
                }
                let Some(rgb) = parse_hex_rgb(val) else { continue };
                match key.trim().to_ascii_lowercase().as_str() {
                    "bg" => p.bg = rgb,
                    "bg-elevated" => p.bg_elevated = rgb,
                    "surface" => p.surface = rgb,
                    "surface-hover" => p.surface_hover = rgb,
                    "border" => p.border = rgb,
                    "border-strong" => p.border_strong = rgb,
                    "fg" => p.fg = rgb,
                    "fg-muted" => p.fg_muted = rgb,
                    "fg-subtle" => p.fg_subtle = rgb,
                    "accent" => p.accent = rgb,
                    "ok" => p.ok = rgb,
                    "warn" => p.warn = rgb,
                    "danger" => p.danger = rgb,
                    _ => {}
                }
            } else if let Some(preset) = Self::from_preset(part) {
                p = preset;
            }
        }
        p
    }

    pub(crate) fn selected_band(&self) -> [u8; 3] {
        blend(self.surface, self.accent, 0.20)
    }

    pub(crate) fn text(&self) -> [u8; 3] {
        blend(self.fg, self.fg_muted, 0.12)
    }

    pub(crate) fn is_sunset(&self) -> bool {
        self.name == "SUNSET" && self.bg == Self::SUNSET.bg && self.accent == Self::SUNSET.accent
    }

    pub(crate) fn is_light(&self) -> bool {
        luma(self.bg) > 128.0
    }
}

/// Full UI palette derived from an [`OverlayPalette`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct GlassTheme {
    pub(crate) palette: OverlayPalette,
    pub(crate) is_light: bool,

    // The panel
    pub(crate) shell_top: [u8; 4],
    pub(crate) shell_bottom: [u8; 4],

    // Lines
    pub(crate) border_outer: [u8; 4],
    pub(crate) divider: [u8; 4],

    // Accents, and the gradient of the progress bar
    pub(crate) accent_primary: [u8; 3],
    pub(crate) accent_warm: [u8; 3],
    pub(crate) accent_cool: [u8; 3],
    pub(crate) horizon_stops: [(f32, [u8; 4]); 5],

    // Toggles, sliders, shadow
    pub(crate) toggle_on_start: [u8; 3],
    pub(crate) toggle_thumb: [u8; 3],
    pub(crate) slider_track: [u8; 4],
    pub(crate) slider_fill_start: [u8; 3],
    pub(crate) shadow_rgb: [u8; 3],
    pub(crate) shadow_alpha: f32,

    // The graph and the usage meters: one colour, never changed by value.
    pub(crate) metric: [u8; 3],
    pub(crate) meter_track: [u8; 4],
    /// Optional sky behind the trophy notices (165deg stops).
    pub(crate) shell_vice: Option<[(f32, [u8; 4]); 3]>,
    /// Optional gradient for the edge of the trophy notices.
    pub(crate) graph_stops: Option<[(f32, [u8; 4]); 3]>,
}

impl GlassTheme {
    pub(crate) fn from_palette(p: OverlayPalette) -> Self {
        let is_light = p.is_light();
        let is_sunset = p.is_sunset();

        if is_sunset {
            // Signature Liquor Sunset: deep midnight navy glass, Vice pink/coral,
            // Liquor warm amber, Cobalt-Sky depth, and soft ice-blue glass borders.
            let pink = [0xff, 0x74, 0xbe];
            let amber = [0xff, 0xb3, 0x47];
            let sky = [0x60, 0xa5, 0xfa];
            return Self {
                palette: p,
                is_light: false,
                shell_top: [0x07, 0x12, 0x2b, 214],
                shell_bottom: [0x05, 0x0c, 0x1f, 222],
                border_outer: [0xb4, 0xd6, 0xff, 54],
                divider: [0xa0, 0xc8, 0xff, 34],
                accent_primary: pink,
                accent_warm: amber,
                accent_cool: sky,
                horizon_stops: [
                    (0.00, [0x1d, 0x4e, 0xd8, 220]),
                    (0.24, [0x60, 0xa5, 0xfa, 245]),
                    (0.50, [0xff, 0xff, 0xff, 255]),
                    (0.76, [0xff, 0x74, 0xbe, 255]),
                    (1.00, [0xff, 0xb3, 0x47, 235]),
                ],
                toggle_on_start: pink,
                toggle_thumb: [0xff, 0xff, 0xff],
                slider_track: [0x2a, 0x1e, 0x58, 230],
                slider_fill_start: pink,
                shadow_rgb: [0x02, 0x05, 0x12],
                shadow_alpha: 0.62,
                metric: sky,
                meter_track: [0x2a, 0x1e, 0x58, 200],
                // Vice night: navy into violet into plum, like a Miami sky after dusk.
                shell_vice: Some([
                    (0.00, [0x0b, 0x10, 0x30, 255]),
                    (0.55, [0x1b, 0x0f, 0x34, 255]),
                    (1.00, [0x40, 0x16, 0x38, 255]),
                ]),
                graph_stops: Some([
                    (0.00, [0x3b, 0x82, 0xf6, 255]),
                    (0.55, [0xff, 0x74, 0xbe, 255]),
                    (1.00, [0xff, 0xb3, 0x47, 255]),
                ]),
            };
        }

        if is_light {
            let warm = p.warn;
            let cool = p.ok;
            return Self {
                palette: p,
                is_light: true,
                shell_top: rgba(p.bg_elevated, 232),
                shell_bottom: rgba(p.bg, 238),
                border_outer: rgba(p.border_strong, 145),
                divider: rgba(p.border_strong, 72),
                accent_primary: p.accent,
                accent_warm: warm,
                accent_cool: cool,
                horizon_stops: [
                    (0.00, rgba(p.border_strong, 160)),
                    (0.25, rgba(p.fg_muted, 200)),
                    (0.50, rgba(p.accent, 235)),
                    (0.75, rgba(p.fg_muted, 200)),
                    (1.00, rgba(p.border_strong, 160)),
                ],
                toggle_on_start: p.accent,
                toggle_thumb: [0xff, 0xff, 0xff],
                slider_track: rgba(p.border, 240),
                slider_fill_start: p.accent,
                shadow_rgb: [0x14, 0x14, 0x14],
                shadow_alpha: 0.34,
                metric: [0x25, 0x63, 0xeb],
                meter_track: rgba(p.border, 240),
                shell_vice: None,
                graph_stops: None,
            };
        }

        // Dark presets (Liquor, Ember, Obsidian, Zinc, Ink) and custom overrides.
        let is_liquor = p.name == "LIQUOR";
        Self {
            palette: p,
            is_light: false,
            shell_top: rgba(p.bg_elevated, 250),
            shell_bottom: rgba(p.bg, 250),
            border_outer: rgba(p.border_strong, 125),
            divider: rgba(p.border_strong, 68),
            accent_primary: p.accent,
            accent_warm: p.warn,
            accent_cool: p.ok,
            horizon_stops: if is_liquor {
                // The logo's gradient.
                [
                    (0.00, [0xd7, 0xcb, 0x00, 255]),
                    (0.25, [0xca, 0xcf, 0x02, 255]),
                    (0.50, [0xbd, 0xd3, 0x04, 255]),
                    (0.75, [0xb1, 0xd6, 0x05, 255]),
                    (1.00, [0xa5, 0xda, 0x07, 255]),
                ]
            } else {
                [
                    (0.00, rgba(p.border_strong, 190)),
                    (0.28, rgba(p.accent, 235)),
                    (0.50, rgba(p.fg, 240)),
                    (0.76, rgba(p.accent, 235)),
                    (1.00, rgba(p.warn, 210)),
                ]
            },
            toggle_on_start: p.accent,
            toggle_thumb: if luma(p.accent) > 170.0 { p.bg } else { [0xff, 0xff, 0xff] },
            slider_track: rgba(p.surface_hover, 230),
            slider_fill_start: p.accent,
            shadow_rgb: [0x00, 0x00, 0x00],
            shadow_alpha: 0.60,
            metric: if is_liquor { p.accent } else { [0x60, 0xa5, 0xfa] },
            meter_track: rgba(p.surface_hover, 210),
            shell_vice: None,
            graph_stops: None,
        }
    }
}

pub(crate) fn palette() -> &'static OverlayPalette {
    static PALETTE: OnceLock<OverlayPalette> = OnceLock::new();
    PALETTE.get_or_init(|| {
        std::env::var("LARP_OVERLAY_THEME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(|s| OverlayPalette::parse(&s))
            .unwrap_or(OverlayPalette::LIQUOR)
    })
}

pub(crate) fn glass_theme() -> &'static GlassTheme {
    static GLASS: OnceLock<GlassTheme> = OnceLock::new();
    GLASS.get_or_init(|| GlassTheme::from_palette(*palette()))
}
