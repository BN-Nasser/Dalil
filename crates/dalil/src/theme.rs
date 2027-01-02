//! Dalil design tokens and their mapping to Rune's theming API.
//!
//! Source of truth: `docs/design.md` §4 (tokens) and §8 (app icon colors). Every
//! value here is copied from that document; views must consume these constants and
//! never hardcode a color, size or duration.
//!
//! Only the tokens the views actually consume are kept, so a token that stops
//! being used is a compile warning instead of silent dead weight.

use dalil_core::config::OPACITY_MIN;

// ---------------------------------------------------------------------------
// Color
// ---------------------------------------------------------------------------

/// An sRGB color with straight alpha, exactly as written in `docs/design.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Color {
    /// Red channel (sRGB, 0-255).
    pub r: u8,
    /// Green channel (sRGB, 0-255).
    pub g: u8,
    /// Blue channel (sRGB, 0-255).
    pub b: u8,
    /// Alpha channel (0 = transparent, 255 = opaque).
    pub a: u8,
}

impl Color {
    /// Build a color from a `#rrggbb` or `#rrggbbaa` literal (const-evaluated).
    pub const fn from_hex(hex: &str) -> Self {
        let bytes = hex.as_bytes();
        assert!(
            bytes.len() == 7 || bytes.len() == 9,
            "color hex must be #rrggbb or #rrggbbaa"
        );
        assert!(bytes[0] == b'#', "color hex must start with #");
        let r = hex_pair(bytes, 1);
        let g = hex_pair(bytes, 3);
        let b = hex_pair(bytes, 5);
        let a = if bytes.len() == 9 {
            hex_pair(bytes, 7)
        } else {
            255
        };
        Self { r, g, b, a }
    }

    /// Parse a user-entered `#RGB`, `RGB`, `#RRGGBB`, or `RRGGBB` hex color.
    pub fn parse_hex(raw: &str) -> Option<Self> {
        let s = raw.trim().trim_start_matches('#');
        match s.len() {
            3 => {
                let b = s.as_bytes();
                let r = parse_hex_digit(b[0])?;
                let g = parse_hex_digit(b[1])?;
                let bl = parse_hex_digit(b[2])?;
                Some(Self {
                    r: r * 17,
                    g: g * 17,
                    b: bl * 17,
                    a: 255,
                })
            }
            6 => {
                let b = s.as_bytes();
                let r = parse_hex_digit(b[0])? * 16 + parse_hex_digit(b[1])?;
                let g = parse_hex_digit(b[2])? * 16 + parse_hex_digit(b[3])?;
                let bl = parse_hex_digit(b[4])? * 16 + parse_hex_digit(b[5])?;
                Some(Self {
                    r,
                    g,
                    b: bl,
                    a: 255,
                })
            }
            _ => None,
        }
    }

    /// Format as `#RRGGBB` (ignoring alpha).
    pub fn to_hex_rgb(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Return this color with a new alpha byte.
    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// Linearly blend `self` toward `other` by `t` in `0.0..=1.0`, preserving `self.a`.
    pub fn mix(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let blend = |a: u8, b: u8| -> u8 {
            (a as f32 * (1.0 - t) + b as f32 * t)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        Self {
            r: blend(self.r, other.r),
            g: blend(self.g, other.g),
            b: blend(self.b, other.b),
            a: self.a,
        }
    }

    /// Convert to Rune's linear-sRGB `Color` for painting.
    pub fn to_rune(self) -> rune::Color {
        rune::Color {
            r: srgb_to_linear(self.r),
            g: srgb_to_linear(self.g),
            b: srgb_to_linear(self.b),
            a: self.a as f32 / 255.0,
        }
    }

    /// WCAG relative luminance in linear light (alpha is ignored).
    pub fn relative_luminance(self) -> f32 {
        0.2126 * srgb_to_linear(self.r)
            + 0.7152 * srgb_to_linear(self.g)
            + 0.0722 * srgb_to_linear(self.b)
    }

    /// WCAG contrast ratio against `other`, from 1.0 (identical) to 21.0 (black on white).
    ///
    /// Used to keep both palettes legible: body text needs at least 4.5, large or
    /// non-text UI at least 3.0.
    pub fn contrast_ratio(self, other: Self) -> f32 {
        let (a, b) = (self.relative_luminance(), other.relative_luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

fn parse_hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Convert sRGB to HSL (`h` in 0..360, `s` and `l` in 0..1).
pub(crate) fn rgb_to_hsl(c: Color) -> (f32, f32, f32) {
    let r = c.r as f32 / 255.0;
    let g = c.g as f32 / 255.0;
    let b = c.b as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d < 1e-5 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let mut h = if (max - r).abs() < 1e-5 {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max - g).abs() < 1e-5 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h *= 60.0;
    (h, s, l)
}

/// Convert HSL (`h` in 0..360, `s` and `l` in 0..1) to opaque sRGB [`Color`].
pub(crate) fn hsl_to_rgb(h: f32, s: f32, l: f32) -> Color {
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r1, g1, b1) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c * 0.5;
    let to_u8 = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color {
        r: to_u8(r1),
        g: to_u8(g1),
        b: to_u8(b1),
        a: 255,
    }
}

const fn hex_pair(bytes: &[u8], start: usize) -> u8 {
    hex_digit(bytes[start]) * 16 + hex_digit(bytes[start + 1])
}

const fn hex_digit(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        b'A'..=b'F' => byte - b'A' + 10,
        _ => panic!("invalid hex digit in color literal"),
    }
}

/// sRGB transfer function: encoded channel (0-1) to linear light.
fn srgb_to_linear(channel: u8) -> f32 {
    let c = channel as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

impl std::fmt::Display for Color {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.r, self.g, self.b)?;
        if self.a != 255 {
            write!(f, "{:02X}", self.a)?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Semantic colors
// ---------------------------------------------------------------------------

macro_rules! palette {
    ($( $field:ident : $token:literal = $dark:literal / $dark_gray:literal / $light:literal ),+ $(,)?) => {
        /// One semantic color set for an appearance. Views reference fields by name.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct Palette {
            $( pub $field: Color, )+
        }

        /// "Dalil Dark" - the base dark palette.
        pub const DARK: Palette = Palette { $( $field: Color::from_hex($dark), )+ };

        /// "Dalil Dark Gray" - neutral charcoal gray dark palette.
        pub const DARK_GRAY: Palette = Palette { $( $field: Color::from_hex($dark_gray), )+ };

        /// "Dalil Light".
        pub const LIGHT: Palette = Palette { $( $field: Color::from_hex($light), )+ };

        impl Palette {
            /// Number of semantic color tokens; all themes define the same set.
            #[cfg(test)]
            pub const TOKEN_COUNT: usize = [$( stringify!($field) ),+].len();

            /// Every token as `(design name, value)`; used by the palette tests.
            #[cfg(test)]
            pub fn tokens(self) -> Vec<(&'static str, Color)> {
                vec![ $( ($token, self.$field), )+ ]
            }
        }
    };
}

palette! {
    bg: "color.bg" = "#141724" / "#1B1C1E" / "#FFFDF9",
    surface: "color.surface" = "#1B1F30" / "#242528" / "#F5F2ED",
    surface_hover: "color.surface.hover" = "#2B314C" / "#323438" / "#EDEAF2",
    surface_active: "color.surface.active" = "#353D5A" / "#3E4046" / "#E5E1EE",
    surface_overlay: "color.surface.overlay" = "#2A3049" / "#303236" / "#FFFFFF",
    surface_inset: "color.surface.inset" = "#111420" / "#151618" / "#FCFBF8",
    border_subtle: "color.border.subtle" = "#333A56" / "#3A3D43" / "#E9E5DF",
    border: "color.border" = "#454E6E" / "#4D5158" / "#DBD6D0",
    border_strong: "color.border.strong" = "#606B8F" / "#696E78" / "#BCB6C1",
    text_primary: "color.text.primary" = "#F0F1FB" / "#F3F4F6" / "#272538",
    text_secondary: "color.text.secondary" = "#C4C8DF" / "#C9CCD3" / "#555369",
    text_muted: "color.text.muted" = "#AAB0CB" / "#ADB1BA" / "#686477",
    text_disabled: "color.text.disabled" = "#8D93AB" / "#9397A1" / "#A39EAA",
    text_on_accent: "color.text.on-accent" = "#211740" / "#1F183B" / "#FFFFFF",
    accent: "color.accent" = "#B9A5FF" / "#B9A5FF" / "#5542BA",
    accent_hover: "color.accent.hover" = "#CBB9FF" / "#CBB9FF" / "#46339F",
    accent_active: "color.accent.active" = "#A590F2" / "#A590F2" / "#3C2A8D",
    accent_muted: "color.accent.muted" = "#352D55" / "#38324D" / "#E9E4FF",
    selection: "color.selection" = "#38315F" / "#3D3759" / "#E5DFFF",
    selection_inactive: "color.selection.inactive" = "#353A4E" / "#3A3C42" / "#EBE8E5",
    focus_ring: "color.focus-ring" = "#CCB9FF" / "#CCB9FF" / "#5E48C8",
    danger: "color.danger" = "#FF878F" / "#FF878F" / "#B53249",
    danger_muted: "color.danger.muted" = "#482632" / "#4A2A30" / "#FBE3E6",
    warning: "color.warning" = "#F1BE74" / "#F1BE74" / "#885414",
    warning_muted: "color.warning.muted" = "#423221" / "#453624" / "#F9EDD8",
    success: "color.success" = "#76D5AB" / "#76D5AB" / "#216C50",
    success_muted: "color.success.muted" = "#203C38" / "#233E37" / "#DCF2E8",
    info: "color.info" = "#83B8FF" / "#83B8FF" / "#265DA5",
    info_muted: "color.info.muted" = "#213453" / "#24364E" / "#DFEDFF",
    shadow: "color.shadow" = "#060814" / "#09090B" / "#211D36",
    scrim: "color.scrim" = "#090B16" / "#0C0C0E" / "#242134",
    tooltip_bg: "color.tooltip.bg" = "#363B56" / "#3A3C42" / "#302B46",
    tooltip_text: "color.tooltip.text" = "#F5F4FF" / "#F5F6F8" / "#FFFDF9",
    scrollbar_thumb: "color.scrollbar.thumb" = "#FFFFFF66" / "#FFFFFF66" / "#2921478C",
    scrollbar_thumb_hover: "color.scrollbar.thumb.hover" = "#FFFFFF80" / "#FFFFFF80" / "#292147A6",
    skeleton_base: "color.skeleton.base" = "#222739" / "#2B2D31" / "#EBE8E3",
    skeleton_shine: "color.skeleton.shine" = "#30354F" / "#383B40" / "#F7F4EF",
    sidebar: "color.sidebar" = "#191919" / "#191919" / "#F0F0F0",
    sidebar_hover: "color.sidebar.hover" = "#262626" / "#262626" / "#E6E6E6",
    sidebar_active: "color.sidebar.active" = "#303030" / "#303030" / "#DCDCDC",
    sidebar_text: "color.sidebar.text" = "#F3F4F6" / "#F3F4F6" / "#272538",
    sidebar_muted: "color.sidebar.muted" = "#ADB1BA" / "#ADB1BA" / "#686477",
}

/// User color customizations applied on top of the base theme palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ThemeCustom {
    /// Optional user-selected accent color.
    pub accent: Option<Color>,
    /// Optional subtle background tint mixed into surfaces.
    pub background_tint: Option<Color>,
    /// Whether a background image is active behind the window shell.
    pub has_background_image: bool,
    /// Window background opacity in percent; 100 is opaque.
    pub opacity: u8,
    /// Glass translucency in percent; 100 is solid. Semantically separate
    /// from `opacity`: glass fades raised surfaces/menus and washes the
    /// backdrop with the accent, opacity fades the whole window backdrop.
    /// Real backdrop blur is a compositor decision, not the app's.
    pub glass: u8,
    /// Base color of the built-in dark backdrop: the file area goes
    /// near-black and the sidebar a distinct gray, in every theme.
    pub file_area: Option<Color>,
    /// User-selected sidebar color; `None` keeps the mode default.
    pub sidebar: Option<Color>,
}

impl Default for ThemeCustom {
    fn default() -> Self {
        Self {
            accent: None,
            background_tint: None,
            has_background_image: false,
            opacity: 100,
            glass: 100,
            file_area: None,
            sidebar: None,
        }
    }
}

impl ThemeCustom {
    /// Whether the window backgrounds let what is behind the window show through.
    pub const fn translucent(self) -> bool {
        self.opacity < 100 || self.glass < 100
    }

    /// Alpha (0..=1) of raised glass surfaces for the glass setting.
    pub fn glass_alpha(self) -> f32 {
        0.55 + 0.45 * f32::from(self.glass.min(100)) / 100.0
    }

    /// Alpha (0..=1) of the window backgrounds for the chosen setting.
    ///
    /// Anything bright behind a window stands out strongly, so the setting is eased:
    /// the first steps below 100 barely show and the minimum lets half through.
    pub fn background_alpha(self) -> f32 {
        let span = f32::from(100 - OPACITY_MIN);
        let step = f32::from(100 - self.opacity.clamp(OPACITY_MIN, 100)) / span;
        1.0 - 0.5 * step * step.sqrt()
    }

    /// Fill for a window region (tab strip, sidebar, toolbar, pane, status bar).
    ///
    /// Each pixel of the window gets exactly one such fill. Menus, dialogs, popovers and
    /// controls use the palette tokens directly and stay solid.
    pub fn window_fill(self, color: Color) -> Color {
        let alpha = (f32::from(color.a) * self.background_alpha()).round();
        color.with_alpha(alpha as u8)
    }

    /// Opacity of the background image, so that image plus region fill add up to
    /// [`Self::background_alpha`] and keep the mix they have in an opaque window. `fill` is the
    /// alpha (0..=1) of the region fill drawn over the image at 100%.
    pub fn image_opacity(self, fill: f32) -> f32 {
        let opacity = self.background_alpha();
        if opacity >= 1.0 {
            return 1.0;
        }
        (1.0 - fill) * opacity / (1.0 - fill * opacity)
    }
}

static ACTIVE_CUSTOM: std::sync::RwLock<ThemeCustom> = std::sync::RwLock::new(ThemeCustom {
    accent: None,
    background_tint: None,
    has_background_image: false,
    opacity: 100,
    glass: 100,
    file_area: None,
    sidebar: None,
});

/// Updates the active color customization read by [`Appearance::palette`].
pub fn set_custom(custom: ThemeCustom) {
    if let Ok(mut guard) = ACTIVE_CUSTOM.write() {
        *guard = custom;
    }
}

/// Current color customization.
pub fn custom() -> ThemeCustom {
    ACTIVE_CUSTOM.read().map(|guard| *guard).unwrap_or_default()
}

/// [`ThemeCustom::window_fill`] with the active customization.
pub fn window_fill(color: Color) -> Color {
    custom().window_fill(color)
}

impl Palette {
    /// Apply optional accent color, background tint, and backdrop translucency while
    /// preserving WCAG contrast on every derived token.
    pub fn with_custom(mut self, custom: ThemeCustom, is_dark: bool) -> Self {
        if let Some(tint) = custom.background_tint {
            let (bg_t, surf_t, hov_t, ov_t) = if is_dark {
                (0.18, 0.14, 0.12, 0.12)
            } else {
                (0.10, 0.08, 0.07, 0.06)
            };
            self.bg = self.bg.mix(tint, bg_t);
            self.surface = self.surface.mix(tint, surf_t);
            self.surface_hover = self.surface_hover.mix(tint, hov_t);
            self.surface_active = self.surface_active.mix(tint, hov_t);
            self.surface_overlay = self.surface_overlay.mix(tint, ov_t);
            self.surface_inset = self.surface_inset.mix(tint, bg_t);
        }

        if let Some(raw_accent) = custom.accent {
            let (h, s, l) = rgb_to_hsl(raw_accent);
            let mut target_l = if is_dark {
                l.clamp(0.66, 0.80)
            } else {
                l.clamp(0.32, 0.48)
            };
            let mut accent = hsl_to_rgb(h, s, target_l);
            // Nudge lightness if needed so the accent clears 4.5:1 on surface.
            for _ in 0..8 {
                if accent.contrast_ratio(self.surface) >= 4.5 {
                    break;
                }
                target_l = if is_dark {
                    (target_l + 0.03).min(0.92)
                } else {
                    (target_l - 0.03).max(0.18)
                };
                accent = hsl_to_rgb(h, s, target_l);
            }
            let hover_l = if is_dark {
                (target_l + 0.06).min(0.94)
            } else {
                (target_l - 0.05).max(0.16)
            };
            let active_l = if is_dark {
                (target_l - 0.06).max(0.50)
            } else {
                (target_l - 0.09).max(0.14)
            };
            let accent_hover = hsl_to_rgb(h, s, hover_l);
            let accent_active = hsl_to_rgb(h, s, active_l);
            let dark_ink = Color::from_hex("#181624");
            let light_ink = Color::from_hex("#FFFFFF");
            let text_on_accent =
                if dark_ink.contrast_ratio(accent) >= light_ink.contrast_ratio(accent) {
                    dark_ink
                } else {
                    light_ink
                };
            self.accent = accent;
            self.accent_hover = accent_hover;
            self.accent_active = accent_active;
            self.text_on_accent = text_on_accent;
            // The base hover and pressed fills carry the default lavender. Rebuild them from
            // the chosen accent, below `accent_muted` so drop targets still stand out.
            let (hover_t, active_t) = if is_dark { (0.12, 0.18) } else { (0.05, 0.10) };
            self.surface_hover = self.surface.mix(accent, hover_t);
            self.surface_active = self.surface.mix(accent, active_t);
            self.accent_muted = self.surface.mix(accent, if is_dark { 0.22 } else { 0.14 });
            self.selection = self.bg.mix(accent, if is_dark { 0.28 } else { 0.18 });
            self.focus_ring = accent_hover;
        }

        if custom.glass < 100 {
            // Glass: raised surfaces/menus go translucent and the backdrop
            // picks up an accent wash. Text tokens stay solid.
            let wash = f32::from(100 - custom.glass) / 100.0 * 0.12;
            self.bg = self.bg.mix(self.accent, wash);
            self.surface = self.surface.mix(self.accent, wash * 0.7);
            let alpha = (custom.glass_alpha() * 255.0).round() as u8;
            self.surface_overlay = self.surface_overlay.with_alpha(alpha);
            self.tooltip_bg = self.tooltip_bg.with_alpha(alpha);
        }

        if let Some(base) = custom.file_area {
            let white = Color::from_hex("#FFFFFF");
            let black = Color::from_hex("#000000");
            if is_dark {
                // Ubuntu Files (Yaru dark), sampled from Nautilus:
                // file area #1D1D20, header/path surface #333335,
                // sidebar #393939, sidebar hover #444444, active
                // #4D4D4D. Other backdrops keep the same proportions.
                self.bg = base;
                self.surface = base.mix(white, 0.097);
                self.surface_hover = base.mix(white, 0.13);
                self.surface_active = base.mix(white, 0.18);
                self.surface_overlay = base.mix(white, 0.097);
                self.surface_inset = base.mix(black, 0.35);
                self.border_subtle = base.mix(white, 0.16);
                self.border = base.mix(white, 0.24);
                self.border_strong = base.mix(white, 0.36);
                self.selection = base.mix(self.accent, 0.34);
                self.selection_inactive = base.mix(white, 0.18);
                self.accent_muted = base.mix(self.accent, 0.30);
                self.tooltip_bg = base.mix(white, 0.20);
                self.tooltip_text = Color::from_hex("#F5F6F8");
                self.skeleton_base = base.mix(white, 0.13);
                self.skeleton_shine = base.mix(white, 0.20);
                if base == Color::from_hex("#1D1D20") {
                    self.surface = Color::from_hex("#333335");
                    self.sidebar = Color::from_hex("#393939");
                    self.sidebar_hover = Color::from_hex("#444444");
                    self.sidebar_active = Color::from_hex("#4D4D4D");
                } else {
                    self.sidebar = base.mix(white, 0.124);
                    self.sidebar_hover = base.mix(white, 0.173);
                    self.sidebar_active = base.mix(white, 0.212);
                }
                self.sidebar_text = Color::from_hex("#F3F4F6");
                self.sidebar_muted = Color::from_hex("#ADB1BA");
            } else {
                // Light mode: the dark backdrop becomes a faint tint on a
                // light file area (washed out further when drawn), dark
                // text, and a light sidebar — never dark surfaces.
                self.bg = base.mix(white, 0.94);
                self.surface = base.mix(white, 0.90);
                self.surface_hover = base.mix(white, 0.84);
                self.surface_active = base.mix(white, 0.78);
                self.surface_overlay = white;
                self.surface_inset = base.mix(white, 0.96);
                self.border_subtle = base.mix(white, 0.82);
                self.border = base.mix(white, 0.72);
                self.border_strong = base.mix(white, 0.55);
                self.text_primary = Color::from_hex("#1F1F1F");
                self.text_secondary = Color::from_hex("#3D3D3D");
                self.text_muted = Color::from_hex("#5A5A5A");
                self.text_disabled = Color::from_hex("#8A8A8A");
                self.selection = white.mix(self.accent, 0.22);
                self.selection_inactive = base.mix(white, 0.84);
                self.accent_muted = white.mix(self.accent, 0.16);
                self.tooltip_bg = Color::from_hex("#2B2B2B");
                self.tooltip_text = Color::from_hex("#FFFFFF");
                self.skeleton_base = base.mix(white, 0.88);
                self.skeleton_shine = base.mix(white, 0.94);
                self.scrollbar_thumb = Color::from_hex("#2921478C");
                self.scrollbar_thumb_hover = Color::from_hex("#292147A6");
                self.sidebar = Color::from_hex("#F0F0F0");
                self.sidebar_hover = Color::from_hex("#E6E6E6");
                self.sidebar_active = Color::from_hex("#DCDCDC");
                self.sidebar_text = Color::from_hex("#1F1F1F");
                self.sidebar_muted = Color::from_hex("#5A5A5A");
            }
        }

        if let Some(sidebar) = custom.sidebar {
            // Exact user color; hover/active step toward the readable
            // ink and the sidebar text flips black/white by contrast,
            // so light sidebars work in dark mode and vice versa.
            let black = Color::from_hex("#111111");
            let white = Color::from_hex("#FFFFFF");
            let ink = if black.contrast_ratio(sidebar) >= white.contrast_ratio(sidebar) {
                black
            } else {
                white
            };
            self.sidebar = sidebar;
            self.sidebar_hover = sidebar.mix(ink, 0.08);
            self.sidebar_active = sidebar.mix(ink, 0.16);
            self.sidebar_text = ink;
            self.sidebar_muted = ink.mix(sidebar, 0.38);
        }

        if custom.has_background_image {
            self.bg = self.bg.with_alpha(if is_dark { 214 } else { 222 });
            self.surface = self.surface.with_alpha(if is_dark { 228 } else { 234 });
        }

        self
    }
    /// Scroll bar for a `.scroll(...)` viewport (design §5.11): the certified native
    /// rune-kit bar over the viewport's end edge — 10pt strip, 6pt thumb inset 2,
    /// radius 3, drawn minimum length 24, no arrows or track fill. It stays hidden
    /// at rest, fades in while scrolling (or while the pointer holds the thumb),
    /// and never shows when the content fits. Mount it with
    /// `viewport.scroll_bar_styled(palette.scroll_bar_style())`.
    pub fn scroll_bar_style(&self) -> rune_kit::ScrollBarStyle {
        rune_kit::ScrollBarStyle::native(
            self.scrollbar_thumb.to_rune(),
            self.scrollbar_thumb_hover.to_rune(),
        )
        .inside()
        .scroll_only()
        .hold(std::time::Duration::from_millis(800))
        .fade(
            rune::Curve::tween(0.15, rune::Easing::EASE_OUT),
            rune::Curve::tween(0.25, rune::Easing::EASE_IN),
        )
        .webkit_parts(10.0, 2.0, 2.0)
        .min_thumb(28.0)
    }
}

// ---------------------------------------------------------------------------
// Typography
// ---------------------------------------------------------------------------

/// One entry of the type scale: size, line height (logical px) and weight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeToken {
    /// Font size in logical pixels.
    pub size: f32,
    /// Line height in logical pixels.
    pub line_height: f32,
    /// Weight: 400, 500 or 600 (the only weights allowed by the design).
    pub weight: u16,
}

impl TypeToken {
    const fn new(size: f32, line_height: f32, weight: u16) -> Self {
        Self {
            size,
            line_height,
            weight,
        }
    }

    /// Map to Rune's text style (`rune::tok::TextStyle`).
    pub const fn rune(self) -> rune::tok::TextStyle {
        rune::tok::TextStyle::new(self.size, self.weight as f32).lh(self.line_height)
    }
}

/// Badges, counts, kbd hints.
pub const TYPE_MICRO: TypeToken = TypeToken::new(11.0, 14.0, 500);
/// Thumbnail meta, fine print.
pub const TYPE_CAPTION: TypeToken = TypeToken::new(11.0, 14.0, 400);
/// Status bar, secondary metadata, tab subtitle.
pub const TYPE_SMALL: TypeToken = TypeToken::new(12.0, 16.0, 400);
/// Table headers, active tab title.
pub const TYPE_SMALL_MEDIUM: TypeToken = TypeToken::new(12.0, 16.0, 500);
/// Rows, labels, menus.
pub const TYPE_BODY: TypeToken = TypeToken::new(13.0, 18.0, 400);
/// Buttons, breadcrumb current, selected labels.
pub const TYPE_BODY_MEDIUM: TypeToken = TypeToken::new(13.0, 18.0, 500);
/// Dialog titles, empty-state headline.
pub const TYPE_HEADING: TypeToken = TypeToken::new(16.0, 22.0, 600);
/// Sizes, path field, permissions, dates in tables.
pub const TYPE_MONO: TypeToken = TypeToken::new(12.0, 16.0, 400);
/// Dense metadata, status details.
pub const TYPE_MONO_SMALL: TypeToken = TypeToken::new(11.0, 14.0, 400);

// ---------------------------------------------------------------------------
// Radii
// ---------------------------------------------------------------------------

/// `radius.xs` - badges, checkbox, thumbnail corners.
pub const RADIUS_XS: f32 = 3.0;
/// `radius.sm` - buttons, menu items, inputs, list row hover.
pub const RADIUS_SM: f32 = 4.0;
/// `radius.md` - tabs, sidebar rows, chips, grid cells.
pub const RADIUS_MD: f32 = 6.0;
/// `radius.lg` - menus, popovers, toasts, tooltips.
pub const RADIUS_LG: f32 = 8.0;
/// `radius.xl` - dialogs, settings, command surfaces.
pub const RADIUS_XL: f32 = 10.0;
/// `radius.pill` - chips, switches, badges.
pub const RADIUS_PILL: f32 = 999.0;

// ---------------------------------------------------------------------------
// Opacity
// ---------------------------------------------------------------------------

/// Dimmed rows and controls that are present but not actionable (a cut entry, an
/// unmounted device): readable but clearly secondary.
pub const OPACITY_MUTED: f32 = 0.55;
/// The pane that does not own the keyboard in a split view.
pub const OPACITY_INACTIVE: f32 = 0.8;
/// Scrim behind a peeking sidebar or a sheet.
pub const SCRIM_SOFT: f32 = 0.4;
/// Scrim behind a modal dialog or a context menu.
pub const SCRIM_STRONG: f32 = 0.55;

// ---------------------------------------------------------------------------
// Theme selection
// ---------------------------------------------------------------------------

/// The user's theme setting. The eight named Dalil themes (from Lunar)
/// recolor every surface; Dark/DarkGray/Light are kept for config compat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeMode {
    Mocha,
    DalilGold,
    Latte,
    Dracula,
    Nord,
    TokyoNight,
    RosePine,
    Gruvbox,
    Dark,
    DarkGray,
    Light,
    #[default]
    YaruDark,
    YaruLight,
    Frappe,
    Macchiato,
    RosePineMoon,
    RosePineDawn,
    SolarizedDark,
    SolarizedLight,
    OneDark,
    AyuMirage,
    AyuLight,
    MaterialOcean,
    Everforest,
    Kanagawa,
    Nightfox,
    Monokai,
    NightOwl,
    GitHubDark,
    GitHubLight,
    Synthwave,
    Cobalt,
    /// Follow the OS appearance (dark -> Mocha, light -> Latte).
    System,
}

/// The resolved appearance after applying the system preference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Appearance {
    Mocha,
    DalilGold,
    Latte,
    Dracula,
    Nord,
    TokyoNight,
    RosePine,
    Gruvbox,
    Dark,
    DarkGray,
    Light,
    YaruDark,
    YaruLight,
    Frappe,
    Macchiato,
    RosePineMoon,
    RosePineDawn,
    SolarizedDark,
    SolarizedLight,
    OneDark,
    AyuMirage,
    AyuLight,
    MaterialOcean,
    Everforest,
    Kanagawa,
    Nightfox,
    Monokai,
    NightOwl,
    GitHubDark,
    GitHubLight,
    Synthwave,
    Cobalt,
}

/// Derive a full semantic palette from a named theme's core colors (Lunar
/// values), so choosing a theme recolors every surface while artwork
/// (thumbnails, folder art, throw game) keeps its own colors.
fn named_palette(
    bg: &str,
    surface: &str,
    accent: &str,
    text: &str,
    danger: &str,
    warning: &str,
    success: &str,
    info: &str,
    is_dark: bool,
) -> Palette {
    let (bg, surface, accent, text) = (
        Color::from_hex(bg),
        Color::from_hex(surface),
        Color::from_hex(accent),
        Color::from_hex(text),
    );
    let (danger, warning, success, info) = (
        Color::from_hex(danger),
        Color::from_hex(warning),
        Color::from_hex(success),
        Color::from_hex(info),
    );
    let toward_text = |c: Color, t: f32| c.mix(text, t);
    let secondary = text.mix(surface, 0.22);
    let muted = text.mix(surface, 0.38);
    let on_accent = {
        let dark = Color::from_hex("#181624");
        let light = Color::from_hex("#FFFFFF");
        if dark.contrast_ratio(accent) >= light.contrast_ratio(accent) {
            dark
        } else {
            light
        }
    };
    Palette {
        bg,
        surface,
        surface_hover: toward_text(surface, 0.10),
        surface_active: toward_text(surface, 0.16),
        surface_overlay: toward_text(surface, 0.08),
        surface_inset: bg.mix(surface, 0.35),
        border_subtle: toward_text(surface, 0.16),
        border: toward_text(surface, 0.26),
        border_strong: toward_text(surface, 0.42),
        text_primary: text,
        text_secondary: secondary,
        text_muted: muted,
        text_disabled: text.mix(surface, 0.48),
        text_on_accent: on_accent,
        accent,
        accent_hover: accent.mix(text, 0.14),
        accent_active: accent.mix(bg, 0.14),
        accent_muted: surface.mix(accent, if is_dark { 0.24 } else { 0.16 }),
        selection: bg.mix(accent, if is_dark { 0.30 } else { 0.20 }),
        selection_inactive: toward_text(surface, 0.14),
        focus_ring: accent.mix(text, 0.18),
        danger,
        danger_muted: surface.mix(danger, 0.22),
        warning,
        warning_muted: surface.mix(warning, 0.22),
        success,
        success_muted: surface.mix(success, 0.22),
        info,
        info_muted: surface.mix(info, 0.22),
        shadow: bg.mix(Color::from_hex("#000000"), 0.55),
        scrim: bg.mix(Color::from_hex("#000000"), 0.35),
        tooltip_bg: toward_text(surface, 0.20),
        tooltip_text: text,
        scrollbar_thumb: if is_dark {
            Color::from_hex("#FFFFFF66")
        } else {
            Color::from_hex("#2921478C")
        },
        scrollbar_thumb_hover: if is_dark {
            Color::from_hex("#FFFFFF80")
        } else {
            Color::from_hex("#292147A6")
        },
        skeleton_base: toward_text(surface, 0.06),
        skeleton_shine: toward_text(surface, 0.14),
        sidebar: surface,
        sidebar_hover: toward_text(surface, 0.10),
        sidebar_active: toward_text(surface, 0.16),
        sidebar_text: text,
        sidebar_muted: muted,
    }
}

impl Appearance {
    pub const fn is_dark(self) -> bool {
        !matches!(
            self,
            Self::Latte
                | Self::Light
                | Self::YaruLight
                | Self::RosePineDawn
                | Self::SolarizedLight
                | Self::AyuLight
                | Self::GitHubLight
        )
    }

    /// The unmodified base palette for this appearance.
    pub fn base_palette(self) -> Palette {
        match self {
            Self::Dark => DARK,
            Self::DarkGray => DARK_GRAY,
            Self::Light => LIGHT,
            // Lunar theme values: base / surface0 / accent / text / red /
            // yellow / green / blue.
            Self::Mocha => named_palette(
                "#1E1E2E", "#313244", "#CBA6F7", "#EFF1F5", "#F38BA8", "#F9E2AF", "#A6E3A1",
                "#89B4FA", true,
            ),
            Self::DalilGold => named_palette(
                "#241D14", "#3A2F21", "#F3B953", "#F5ECD7", "#F38BA8", "#F9E2AF", "#A6E3A1",
                "#89B4FA", true,
            ),
            Self::Latte => named_palette(
                "#EFF1F5", "#E6E9EF", "#8839EF", "#4C4F69", "#D20F39", "#DF8E1D", "#40A02B",
                "#1E66F5", false,
            ),
            Self::Dracula => named_palette(
                "#282A36", "#44475A", "#BD93F9", "#F8F8F2", "#FF5555", "#F1FA8C", "#50FA7B",
                "#8BE9FD", true,
            ),
            Self::Nord => named_palette(
                "#3B4252", "#434C5E", "#88C0D0", "#ECEFF4", "#BF616A", "#EBCB8B", "#A3BE8C",
                "#81A1C1", true,
            ),
            Self::TokyoNight => named_palette(
                "#24283B", "#292E42", "#BB9AF7", "#C0CAF5", "#F7768E", "#E0AF68", "#9ECE6A",
                "#7AA2F7", true,
            ),
            Self::RosePine => named_palette(
                "#26233A", "#403D52", "#C4A7E7", "#E0DEF4", "#EB6F92", "#F6C177", "#9CCFD8",
                "#31748F", true,
            ),
            Self::Gruvbox => named_palette(
                "#32302F", "#3C3836", "#D3869B", "#EBDBB2", "#FB4934", "#FABD2F", "#B8BB26",
                "#83A598", true,
            ),
            Self::YaruDark => named_palette(
                "#1D1D20", "#393939", "#E95420", "#F7F7F7", "#FF6B6B", "#F5C211", "#2EC27E",
                "#62A0EA", true,
            ),
            Self::YaruLight => named_palette(
                "#F7F7F7", "#FFFFFF", "#D94F04", "#3D3D3D", "#C01C28", "#9C5700", "#1B7A43",
                "#1C71D8", false,
            ),
            Self::Frappe => named_palette(
                "#303446", "#414559", "#CA9EE6", "#C6D0F5", "#E78284", "#E5C890", "#A6D189",
                "#8CAAEE", true,
            ),
            Self::Macchiato => named_palette(
                "#24273A", "#363A4F", "#C6A0F6", "#CAD3F5", "#ED8796", "#EED49F", "#A6DA95",
                "#8AADF4", true,
            ),
            Self::RosePineMoon => named_palette(
                "#232136", "#393552", "#C4A7E7", "#E0DEF4", "#EB6F92", "#F6C177", "#9CCFD8",
                "#3E8FB0", true,
            ),
            Self::RosePineDawn => named_palette(
                "#FAF4ED", "#FFFAF3", "#907AA9", "#575279", "#B4637A", "#EA9D34", "#286983",
                "#56949F", false,
            ),
            Self::SolarizedDark => named_palette(
                "#002B36", "#073642", "#268BD2", "#EEE8D5", "#DC322F", "#B58900", "#859900",
                "#2AA198", true,
            ),
            Self::SolarizedLight => named_palette(
                "#FDF6E3", "#EEE8D5", "#1A6FA8", "#073642", "#C62F2E", "#8A6D00", "#5F7A00",
                "#147D74", false,
            ),
            Self::OneDark => named_palette(
                "#282C34", "#3E4451", "#C678DD", "#E6E6E6", "#E06C75", "#E5C07B", "#98C379",
                "#61AFEF", true,
            ),
            Self::AyuMirage => named_palette(
                "#1F2430", "#2A3040", "#FFCC66", "#CBCCC6", "#F28779", "#FFCC66", "#BAE67E",
                "#73D0FF", true,
            ),
            Self::AyuLight => named_palette(
                "#FAFAFA", "#F0F0F0", "#B25F00", "#5C6166", "#E65050", "#9C6B00", "#4C8C1C",
                "#1E7FB8", false,
            ),
            Self::MaterialOcean => named_palette(
                "#0F111A", "#1A1C25", "#84FFFF", "#C3CEE3", "#FF5370", "#FFCB6B", "#C3E88D",
                "#82AAFF", true,
            ),
            Self::Everforest => named_palette(
                "#2D353B", "#343F44", "#A7C080", "#D3C6AA", "#E67E80", "#DBBC7F", "#A7C080",
                "#7FBBB3", true,
            ),
            Self::Kanagawa => named_palette(
                "#1F1F28", "#2A2A37", "#7E9CD8", "#DCD7BA", "#E46876", "#E6C384", "#98BB6C",
                "#7FB4CA", true,
            ),
            Self::Nightfox => named_palette(
                "#192330", "#212E3F", "#719CD6", "#CDCECF", "#C94F6D", "#DBC074", "#81B29A",
                "#63CDCF", true,
            ),
            Self::Monokai => named_palette(
                "#272822", "#3E3D32", "#FF5C8A", "#F8F8F2", "#F92672", "#E6DB74", "#A6E22E",
                "#66D9EF", true,
            ),
            Self::NightOwl => named_palette(
                "#011627", "#0B2942", "#82AAFF", "#D6DEEB", "#EF5350", "#ECC48D", "#ADDB67",
                "#7FDBCA", true,
            ),
            Self::GitHubDark => named_palette(
                "#0D1117", "#161B22", "#2F81F7", "#E6EDF3", "#F85149", "#D29922", "#3FB950",
                "#58A6FF", true,
            ),
            Self::GitHubLight => named_palette(
                "#FFFFFF", "#F6F8FA", "#0969DA", "#1F2328", "#CF222E", "#9A6700", "#1A7F37",
                "#0969DA", false,
            ),
            Self::Synthwave => named_palette(
                "#262335", "#34294F", "#FF7EDB", "#F8F8F2", "#FE4450", "#F97E72", "#72F1B8",
                "#36F9F6", true,
            ),
            Self::Cobalt => named_palette(
                "#193549", "#1F4662", "#FFC600", "#FFFFFF", "#FF628C", "#FFC600", "#3AD900",
                "#80FCFF", true,
            ),
        }
    }

    /// The active palette, including user accent/tint/glass/backdrop settings.
    pub fn palette(self) -> Palette {
        self.base_palette().with_custom(custom(), self.is_dark())
    }
}

impl From<dalil_core::config::Theme> for ThemeMode {
    fn from(value: dalil_core::config::Theme) -> Self {
        use dalil_core::config::Theme;
        match value {
            Theme::Mocha => Self::Mocha,
            Theme::DalilGold => Self::DalilGold,
            Theme::Latte => Self::Latte,
            Theme::Dracula => Self::Dracula,
            Theme::Nord => Self::Nord,
            Theme::TokyoNight => Self::TokyoNight,
            Theme::RosePine => Self::RosePine,
            Theme::Gruvbox => Self::Gruvbox,
            Theme::Dark => Self::Dark,
            Theme::DarkGray => Self::DarkGray,
            Theme::Light => Self::Light,
            Theme::YaruDark => Self::YaruDark,
            Theme::YaruLight => Self::YaruLight,
            Theme::Frappe => Self::Frappe,
            Theme::Macchiato => Self::Macchiato,
            Theme::RosePineMoon => Self::RosePineMoon,
            Theme::RosePineDawn => Self::RosePineDawn,
            Theme::SolarizedDark => Self::SolarizedDark,
            Theme::SolarizedLight => Self::SolarizedLight,
            Theme::OneDark => Self::OneDark,
            Theme::AyuMirage => Self::AyuMirage,
            Theme::AyuLight => Self::AyuLight,
            Theme::MaterialOcean => Self::MaterialOcean,
            Theme::Everforest => Self::Everforest,
            Theme::Kanagawa => Self::Kanagawa,
            Theme::Nightfox => Self::Nightfox,
            Theme::Monokai => Self::Monokai,
            Theme::NightOwl => Self::NightOwl,
            Theme::GitHubDark => Self::GitHubDark,
            Theme::GitHubLight => Self::GitHubLight,
            Theme::Synthwave => Self::Synthwave,
            Theme::Cobalt => Self::Cobalt,
            Theme::System => Self::System,
        }
    }
}

impl ThemeMode {
    /// Resolve to an appearance; System follows the OS (Mocha/Latte).
    pub const fn resolve(self, system_dark: bool) -> Appearance {
        match self {
            Self::Mocha => Appearance::Mocha,
            Self::DalilGold => Appearance::DalilGold,
            Self::Latte => Appearance::Latte,
            Self::Dracula => Appearance::Dracula,
            Self::Nord => Appearance::Nord,
            Self::TokyoNight => Appearance::TokyoNight,
            Self::RosePine => Appearance::RosePine,
            Self::Gruvbox => Appearance::Gruvbox,
            Self::Dark => Appearance::Dark,
            Self::DarkGray => Appearance::DarkGray,
            Self::Light => Appearance::Light,
            Self::YaruDark => Appearance::YaruDark,
            Self::YaruLight => Appearance::YaruLight,
            Self::Frappe => Appearance::Frappe,
            Self::Macchiato => Appearance::Macchiato,
            Self::RosePineMoon => Appearance::RosePineMoon,
            Self::RosePineDawn => Appearance::RosePineDawn,
            Self::SolarizedDark => Appearance::SolarizedDark,
            Self::SolarizedLight => Appearance::SolarizedLight,
            Self::OneDark => Appearance::OneDark,
            Self::AyuMirage => Appearance::AyuMirage,
            Self::AyuLight => Appearance::AyuLight,
            Self::MaterialOcean => Appearance::MaterialOcean,
            Self::Everforest => Appearance::Everforest,
            Self::Kanagawa => Appearance::Kanagawa,
            Self::Nightfox => Appearance::Nightfox,
            Self::Monokai => Appearance::Monokai,
            Self::NightOwl => Appearance::NightOwl,
            Self::GitHubDark => Appearance::GitHubDark,
            Self::GitHubLight => Appearance::GitHubLight,
            Self::Synthwave => Appearance::Synthwave,
            Self::Cobalt => Appearance::Cobalt,
            Self::System if system_dark => Appearance::YaruDark,
            Self::System => Appearance::YaruLight,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn palettes_define_the_same_tokens() {
        assert_eq!(Palette::TOKEN_COUNT, 42);
        let dark = DARK.tokens();
        let light = LIGHT.tokens();
        assert_eq!(dark.len(), Palette::TOKEN_COUNT);
        assert_eq!(light.len(), Palette::TOKEN_COUNT);
        let dark_names: Vec<_> = dark.iter().map(|(name, _)| *name).collect();
        let light_names: Vec<_> = light.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            dark_names, light_names,
            "dark and light must expose the same token names"
        );
        let unique: BTreeSet<_> = dark_names.iter().collect();
        assert_eq!(unique.len(), dark_names.len(), "token names must be unique");
    }

    #[test]
    fn full_opacity_leaves_window_fills_untouched() {
        let custom = ThemeCustom::default();
        assert!(!custom.translucent());
        for palette in [DARK, DARK_GRAY, LIGHT] {
            assert_eq!(custom.window_fill(palette.bg), palette.bg);
            assert_eq!(custom.window_fill(palette.surface), palette.surface);
        }
        assert_eq!(custom.image_opacity(0.84), 1.0);
    }

    #[test]
    fn opacity_is_eased_near_the_top_and_keeps_half_at_the_minimum() {
        let alpha = |opacity| {
            ThemeCustom {
                opacity,
                ..ThemeCustom::default()
            }
            .background_alpha()
        };
        assert_eq!(alpha(100), 1.0);
        assert!(alpha(95) > 0.98);
        assert!((alpha(OPACITY_MIN) - 0.5).abs() < 0.001);
        assert!((OPACITY_MIN..100).all(|o| alpha(o) < alpha(o + 1)));
    }

    #[test]
    fn opacity_only_fades_window_fills() {
        let custom = ThemeCustom {
            opacity: 60,
            background_tint: Some(Color::from_hex("#1E3A8A")),
            accent: Some(Color::from_hex("#FF8800")),
            ..ThemeCustom::default()
        };
        assert!(custom.translucent());
        for (palette, is_dark) in [(DARK, true), (DARK_GRAY, true), (LIGHT, false)] {
            let solid = palette.with_custom(
                ThemeCustom {
                    opacity: 100,
                    ..custom
                },
                is_dark,
            );
            // Tokens (text, menus, dialogs, controls) are the same as when opaque.
            assert_eq!(palette.with_custom(custom, is_dark), solid);
            assert_eq!(custom.window_fill(solid.bg).a, 186);
            assert_eq!(custom.window_fill(solid.surface).a, 186);
        }
    }

    #[test]
    fn opacity_with_background_image_keeps_the_total_and_the_mix() {
        let custom = ThemeCustom {
            opacity: 60,
            has_background_image: true,
            ..ThemeCustom::default()
        };
        let palette = DARK.with_custom(custom, true);
        let base = f32::from(palette.bg.a) / 255.0;
        let fill = f32::from(custom.window_fill(palette.bg).a) / 255.0;
        let image = custom.image_opacity(base);
        let total = fill + image * (1.0 - fill);
        assert!(
            (total - custom.background_alpha()).abs() < 0.01,
            "total {total}"
        );
        assert!((fill / total - base).abs() < 0.01);
    }

    #[test]
    fn design_values_are_exact() {
        assert_eq!(DARK.bg, Color::from_hex("#141724"));
        assert_eq!(DARK.surface, Color::from_hex("#1B1F30"));
        assert_eq!(DARK.accent, Color::from_hex("#B9A5FF"));
        assert_eq!(DARK.scrollbar_thumb, Color::from_hex("#FFFFFF66"));
        assert_eq!(LIGHT.bg, Color::from_hex("#FFFDF9"));
        assert_eq!(LIGHT.surface, Color::from_hex("#F5F2ED"));
        assert_eq!(LIGHT.accent, Color::from_hex("#5542BA"));
        assert_eq!(format!("{}", DARK.bg), "#141724");
        assert_eq!(format!("{}", DARK.scrollbar_thumb), "#FFFFFF66");
        assert_eq!(TYPE_BODY.rune().line_px(), TYPE_BODY.line_height);
    }

    #[test]
    fn theme_mode_defaults_to_yaru_dark() {
        assert_eq!(ThemeMode::default(), ThemeMode::YaruDark);
        assert_eq!(ThemeMode::Dark.resolve(false), Appearance::Dark);
        assert_eq!(ThemeMode::Light.resolve(true), Appearance::Light);
        assert_eq!(ThemeMode::System.resolve(true), Appearance::YaruDark);
        assert_eq!(ThemeMode::System.resolve(false), Appearance::YaruLight);
        assert_eq!(ThemeMode::System.resolve(false), Appearance::YaruLight);
    }

    #[test]
    fn default_dark_sidebar_is_ubuntu_gray_and_light_mode_is_light() {
        let custom = ThemeCustom {
            file_area: Some(Color::from_hex("#1D1D20")),
            ..ThemeCustom::default()
        };
        let dark = Appearance::YaruDark
            .base_palette()
            .with_custom(custom, true);
        assert_eq!(dark.bg, Color::from_hex("#1D1D20"));
        assert_eq!(dark.sidebar, Color::from_hex("#393939"));
        assert_eq!(dark.sidebar_active, Color::from_hex("#4D4D4D"));
        assert!(dark.sidebar_text.contrast_ratio(dark.sidebar) >= 4.5);
        let light = Appearance::YaruLight
            .base_palette()
            .with_custom(custom, false);
        assert_eq!(light.sidebar, Color::from_hex("#F0F0F0"));
        assert!(light.bg.relative_luminance() > 0.7, "light bg {}", light.bg);
        assert!(light.text_primary.contrast_ratio(light.bg) >= 4.5);
        assert!(light.sidebar_text.contrast_ratio(light.sidebar) >= 4.5);
    }

    #[test]
    fn sidebar_color_presets_keep_sidebar_text_legible() {
        for hex in [
            "#191919", "#16233F", "#17352A", "#3D1E28", "#F0F0F0", "#DCEEFF", "#FBE3EC",
        ] {
            let custom = ThemeCustom {
                file_area: Some(Color::from_hex("#0A0A0A")),
                sidebar: Some(Color::from_hex(hex)),
                ..ThemeCustom::default()
            };
            for is_dark in [true, false] {
                let p = Appearance::YaruDark
                    .base_palette()
                    .with_custom(custom, is_dark);
                assert_eq!(p.sidebar, Color::from_hex(hex));
                assert!(
                    p.sidebar_text.contrast_ratio(p.sidebar) >= 4.5,
                    "{hex} dark={is_dark}"
                );
            }
        }
    }

    #[test]
    fn all_named_themes_recolor_every_surface_legibly() {
        let named = [
            Appearance::Mocha,
            Appearance::DalilGold,
            Appearance::Latte,
            Appearance::Dracula,
            Appearance::Nord,
            Appearance::TokyoNight,
            Appearance::RosePine,
            Appearance::Gruvbox,
            Appearance::YaruDark,
            Appearance::YaruLight,
            Appearance::Frappe,
            Appearance::Macchiato,
            Appearance::RosePineMoon,
            Appearance::RosePineDawn,
            Appearance::SolarizedDark,
            Appearance::SolarizedLight,
            Appearance::OneDark,
            Appearance::AyuMirage,
            Appearance::AyuLight,
            Appearance::MaterialOcean,
            Appearance::Everforest,
            Appearance::Kanagawa,
            Appearance::Nightfox,
            Appearance::Monokai,
            Appearance::NightOwl,
            Appearance::GitHubDark,
            Appearance::GitHubLight,
            Appearance::Synthwave,
            Appearance::Cobalt,
            Appearance::Dark,
            Appearance::DarkGray,
            Appearance::Light,
        ];
        let mut bgs = std::collections::BTreeSet::new();
        for appearance in named {
            let p = appearance.base_palette();
            bgs.insert((p.bg.r, p.bg.g, p.bg.b));
            assert!(
                p.text_primary.contrast_ratio(p.bg) >= 4.5,
                "{appearance:?} text on bg"
            );
            assert!(
                p.text_primary.contrast_ratio(p.surface) >= 4.5,
                "{appearance:?} text on surface"
            );
            assert!(
                p.accent.contrast_ratio(p.surface) >= 3.0,
                "{appearance:?} accent on surface"
            );
            assert_ne!(p.surface, p.bg, "{appearance:?} surfaces differ");
            assert_ne!(
                p.surface_overlay, p.surface,
                "{appearance:?} overlay differs"
            );
        }
        assert_eq!(
            bgs.len(),
            named.len(),
            "each named theme has its own background"
        );
    }

    #[test]
    fn glass_is_separate_from_opacity() {
        let glassy = ThemeCustom {
            glass: 40,
            ..ThemeCustom::default()
        };
        assert!(glassy.translucent());
        assert_eq!(
            glassy.background_alpha(),
            1.0,
            "glass does not fade backdrop"
        );
        let p = DARK.with_custom(glassy, true);
        assert!(p.surface_overlay.a < 255, "glass fades raised surfaces");
        assert_eq!(p.text_primary, DARK.text_primary, "text stays solid");
        let opaque = ThemeCustom {
            opacity: 40,
            ..ThemeCustom::default()
        };
        assert_eq!(DARK.with_custom(opaque, true).surface_overlay.a, 255);
    }

    #[test]
    fn contrast_ratio_matches_wcag_reference_points() {
        let black = Color::from_hex("#000000");
        let white = Color::from_hex("#FFFFFF");
        assert!((black.contrast_ratio(white) - 21.0).abs() < 0.01);
        assert!((black.contrast_ratio(black) - 1.0).abs() < f32::EPSILON);
        // Symmetric.
        assert_eq!(black.contrast_ratio(white), white.contrast_ratio(black));
    }

    #[test]
    fn both_palettes_keep_text_legible() {
        for (name, palette) in [("dark", DARK), ("dark_gray", DARK_GRAY), ("light", LIGHT)] {
            for (token, color) in [
                ("text.primary", palette.text_primary),
                ("text.secondary", palette.text_secondary),
            ] {
                for (surface, bg) in [
                    ("surface", palette.surface),
                    ("bg", palette.bg),
                    ("surface.hover", palette.surface_hover),
                    ("surface.active", palette.surface_active),
                ] {
                    let ratio = color.contrast_ratio(bg);
                    assert!(
                        ratio >= 4.5,
                        "{name}: {token} on {surface} is {ratio:.2}, needs 4.5"
                    );
                }
            }
            // Muted is the smallest metadata text: 4.5 on the raised surface,
            // and the 3.0 WCAG floor is still cleared on the window bg and the
            // transient hover/press fills.
            for (surface, bg, floor) in [
                ("surface", palette.surface, 4.5),
                ("bg", palette.bg, 4.0),
                ("surface.hover", palette.surface_hover, 4.0),
                ("surface.active", palette.surface_active, 3.5),
            ] {
                let ratio = palette.text_muted.contrast_ratio(bg);
                assert!(
                    ratio >= floor,
                    "{name}: text.muted on {surface} is {ratio:.2}, needs {floor}"
                );
            }
            // Accent and semantic colours are UI text/icons: 3.0 is the WCAG floor,
            // and on the selected fill they must stay readable too.
            for (token, color) in [
                ("accent", palette.accent),
                ("danger", palette.danger),
                ("warning", palette.warning),
                ("success", palette.success),
            ] {
                let on_surface = color.contrast_ratio(palette.surface);
                assert!(
                    on_surface >= 3.0,
                    "{name}: {token} on surface is {on_surface:.2}, needs 3.0"
                );
            }
            for fill in [palette.accent_hover, palette.accent_active] {
                assert!(
                    palette.text_on_accent.contrast_ratio(fill) >= 4.5,
                    "{name}: pressed/hovered accent contrast"
                );
            }
            let on_accent = palette.text_on_accent.contrast_ratio(palette.accent);
            assert!(
                on_accent >= 4.5,
                "{name}: text.on-accent on accent is {on_accent:.2}, needs 4.5"
            );
            let on_selection = palette.text_primary.contrast_ratio(palette.selection);
            assert!(
                on_selection >= 4.5,
                "{name}: text.primary on selection is {on_selection:.2}, needs 4.5"
            );
        }
    }

    #[test]
    fn hover_and_pressed_fills_follow_the_custom_accent() {
        let blue = ThemeCustom {
            accent: Some(Color::from_hex("#1489FF")),
            ..ThemeCustom::default()
        };
        let light = LIGHT.with_custom(blue, false);
        for fill in [light.surface_hover, light.surface_active] {
            // The default lavender has less green than red; a blue accent has more.
            assert!(fill.g > fill.r, "{fill} is not blue");
        }
        // Without an accent the design values stay.
        let plain = LIGHT.with_custom(ThemeCustom::default(), false);
        assert_eq!(plain.surface_hover, LIGHT.surface_hover);
        assert_eq!(plain.surface_active, LIGHT.surface_active);
    }

    #[test]
    fn custom_accents_keep_text_legible_on_hover_and_pressed_fills() {
        for (name, base, is_dark) in [
            ("dark", DARK, true),
            ("dark_gray", DARK_GRAY, true),
            ("light", LIGHT, false),
        ] {
            for hue in (0..360).step_by(15) {
                for (s, l) in [(1.0, 0.5), (1.0, 0.1), (1.0, 0.9), (0.4, 0.5), (0.0, 0.5)] {
                    let accent = hsl_to_rgb(hue as f32, s, l);
                    let custom = ThemeCustom {
                        accent: Some(accent),
                        ..ThemeCustom::default()
                    };
                    let p = base.with_custom(custom, is_dark);
                    for (what, a, b, floor) in [
                        ("secondary on hover", p.text_secondary, p.surface_hover, 4.5),
                        (
                            "secondary on active",
                            p.text_secondary,
                            p.surface_active,
                            4.5,
                        ),
                        ("muted on hover", p.text_muted, p.surface_hover, 4.0),
                        ("muted on active", p.text_muted, p.surface_active, 3.5),
                        ("hover vs surface", p.surface_hover, p.surface, 1.05),
                        ("active vs hover", p.surface_active, p.surface_hover, 1.05),
                    ] {
                        let ratio = a.contrast_ratio(b);
                        assert!(
                            ratio >= floor,
                            "{name}, accent {accent}: {what} is {ratio:.2}, needs {floor}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn dark_chrome_layers_and_disabled_text_stay_visible() {
        // Disabled text is WCAG-exempt, but in dark it was the one text tier
        // below 4.5 on the chrome surface (3.24); keep it legible on the
        // surfaces disabled controls actually sit on.
        for (surface, bg) in [("surface", DARK.surface), ("bg", DARK.bg)] {
            let ratio = DARK.text_disabled.contrast_ratio(bg);
            assert!(
                ratio >= 4.5,
                "dark: text.disabled on {surface} is {ratio:.2}, needs 4.5"
            );
        }
        // Layer steps: hover/active/overlay must stay separable from the
        // surface they sit on, inactive selection from the content bg, and
        // the border tiers must define their regions (design §4.1).
        for (name, a, b, floor) in [
            (
                "surface.hover vs surface",
                DARK.surface_hover,
                DARK.surface,
                1.25,
            ),
            (
                "surface.active vs surface.hover",
                DARK.surface_active,
                DARK.surface_hover,
                1.15,
            ),
            (
                "surface.overlay vs surface",
                DARK.surface_overlay,
                DARK.surface,
                1.2,
            ),
            (
                "selection.inactive vs bg",
                DARK.selection_inactive,
                DARK.bg,
                1.5,
            ),
            (
                "border.subtle vs surface",
                DARK.border_subtle,
                DARK.surface,
                1.4,
            ),
            ("border vs surface", DARK.border, DARK.surface, 1.9),
            (
                "border.strong vs surface",
                DARK.border_strong,
                DARK.surface,
                3.0,
            ),
        ] {
            let ratio = a.contrast_ratio(b);
            assert!(ratio >= floor, "dark: {name} is {ratio:.2}, needs {floor}");
        }
        // Scrollbar thumbs carry alpha: composite over the bg before measuring.
        fn composite(over: Color, under: Color) -> Color {
            let a = over.a as f32 / 255.0;
            let blend = |fg: u8, bg: u8| (fg as f32 * a + bg as f32 * (1.0 - a)).round() as u8;
            Color {
                r: blend(over.r, under.r),
                g: blend(over.g, under.g),
                b: blend(over.b, under.b),
                a: 255,
            }
        }
        for (name, palette) in [("dark", &DARK), ("light", &LIGHT)] {
            for (token, thumb, floor) in [
                ("scrollbar.thumb", palette.scrollbar_thumb, 3.0),
                ("scrollbar.thumb.hover", palette.scrollbar_thumb_hover, 3.4),
            ] {
                let ratio = composite(thumb, palette.bg).contrast_ratio(palette.bg);
                assert!(
                    ratio >= floor,
                    "{name}: {token} composited on bg is {ratio:.2}, needs {floor}"
                );
            }
        }
    }

    fn scroll_bar_viewport(state: &bool, _cx: &mut rune::Cx<bool>) -> rune::El {
        use rune::{ScrollSpec, col, el};
        use rune_kit::ScrollBar as _;

        let viewport = col()
            .key("scroll")
            .w_full()
            .h(100.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(col().children((0..40).map(|i| el().key(format!("row{i}")).w(100.0).h(20.0))));
        let viewport = if *state {
            viewport.scroll_bar_styled(DARK.scroll_bar_style())
        } else {
            viewport
        };
        col().size(200.0, 100.0).child(viewport)
    }

    #[test]
    fn scroll_bar_thumb_hides_at_rest_and_shows_while_scrolling() {
        use rune::{Env, Runtime, ScrollBars};

        let thumb_opacity = |rt: &Runtime<bool>| {
            rt.elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some("thumb"))
                .map(|e| e.opacity)
        };

        // Unmounted: no thumb at all.
        let mut rt = Runtime::new(
            false,
            scroll_bar_viewport,
            (200.0, 100.0),
            Env::new(true, 1.0),
        );
        rt.set_system_scroll_bars(ScrollBars::WhenScrolling);
        let _ = rt.frame(0.0);
        assert_eq!(thumb_opacity(&rt), None, "plain viewport draws no thumb");

        // Mounted: hidden at rest, visible while scrolling, fades back out.
        let mut rt = Runtime::new(
            true,
            scroll_bar_viewport,
            (200.0, 100.0),
            Env::new(true, 1.0),
        );
        rt.set_system_scroll_bars(ScrollBars::WhenScrolling);
        for _ in 0..30 {
            let _ = rt.frame(1.0 / 60.0);
        }
        assert_eq!(
            thumb_opacity(&rt),
            Some(0.0),
            "thumb hidden at rest even though content overflows"
        );
        rt.wheel(100.0, 50.0, -60.0);
        for _ in 0..20 {
            let _ = rt.frame(1.0 / 60.0);
        }
        let shown = thumb_opacity(&rt).expect("mounted scroll bar draws a thumb");
        assert!(
            shown > 0.95,
            "thumb visible while scrolling, opacity {shown}"
        );
        for _ in 0..180 {
            let _ = rt.frame(1.0 / 60.0);
        }
        assert_eq!(thumb_opacity(&rt), Some(0.0), "thumb fades out after rest");
    }

    #[test]
    fn opacity_tokens_stay_in_range() {
        for value in [OPACITY_MUTED, OPACITY_INACTIVE, SCRIM_SOFT, SCRIM_STRONG] {
            assert!((0.0..=1.0).contains(&value), "{value} is not an opacity");
        }
        const { assert!(OPACITY_MUTED < OPACITY_INACTIVE, "muted is the dimmer one") };
        const { assert!(SCRIM_SOFT < SCRIM_STRONG, "dialogs scrim harder than peeks") };
    }
}
