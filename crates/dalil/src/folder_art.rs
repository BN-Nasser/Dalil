//! Real embedded folder artwork.
//!
//! The folder shape is the genuine full-color folder from the GNOME
//! Adwaita icon theme (`assets/folder/folder.svg`, CC BY-SA 3.0 — see
//! `assets/folder/NOTICE.md`), rasterized with resvg and recolored per
//! folder color / style / theme accent. Because the SVG is embedded in
//! the binary, folders look identical on Linux, Windows and macOS; on
//! Linux the active system icon theme still wins when it provides one
//! (see `views::files::entry_icon`).

use std::collections::HashMap;
use std::sync::LazyLock;

use parking_lot::Mutex;
use rune::{El, Pixels, SurfaceFit, el};

use crate::theme::Color;

/// The Adwaita folder, verbatim. Its palette slots are recolored below:
/// `#438de6` back plate + tab, `#62a0ea` front body, `#afd4ff` /
/// `#c0d5ea` front highlights, `#a4caee` top edge.
const FOLDER_SVG: &str = include_str!("../../../assets/folder/folder.svg");

/// Which layer of the folder to rasterize (the Icons view animates the
/// front flap separately from the back plate).
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum FolderLayer {
    Full,
    Back,
    Front,
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct ArtKey {
    body: [u8; 3],
    tab: Option<[u8; 3]>,
    flat: bool,
    layer: FolderLayer,
    px: u16,
}

static CACHE: LazyLock<Mutex<HashMap<ArtKey, Pixels>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Raster size bucket: render at 2x the logical size (capped) so the
/// artwork stays sharp on HiDPI and while zooming.
fn bucket(size: f32) -> u16 {
    if !size.is_finite() {
        return 64;
    }
    ((size * 2.0).round() as u16).clamp(32, 320)
}

fn hex(c: Color) -> String {
    c.to_hex_rgb().to_lowercase()
}

/// Recolor the Adwaita palette slots for `body` (and an optional
/// contrasting `tab`, e.g. Ubuntu orange over Yaru gray). `flat`
/// collapses the gradient for the Minimal style.
fn recolored_svg(body: Color, tab: Option<Color>, flat: bool, layer: FolderLayer) -> String {
    let white = Color::from_hex("#FFFFFF");
    let black = Color::from_hex("#000000");
    let back = tab.unwrap_or_else(|| body.mix(black, 0.16));
    let (hi1, hi2, edge) = if flat {
        (body, body, body.mix(white, 0.10))
    } else {
        (
            body.mix(white, 0.16),
            body.mix(white, 0.10),
            body.mix(white, 0.20),
        )
    };
    let mut svg = FOLDER_SVG
        .replace("#438de6", &hex(back))
        .replace("#62a0ea", &hex(body))
        .replace("#afd4ff", &hex(hi1))
        .replace("#c0d5ea", &hex(hi2))
        .replace("#a4caee", &hex(edge));
    // Split layers by dropping paths: back plate is the first <path>,
    // the front (gradient body + top edge) is the other two.
    if layer != FolderLayer::Full {
        let mut out = String::with_capacity(svg.len());
        let mut rest = svg.as_str();
        let mut index = 0;
        while let Some(start) = rest.find("<path") {
            out.push_str(&rest[..start]);
            let end = rest[start..].find("/>").map(|e| start + e + 2);
            let Some(end) = end else { break };
            let keep = match layer {
                FolderLayer::Back => index == 0,
                FolderLayer::Front => index > 0,
                FolderLayer::Full => true,
            };
            if keep {
                out.push_str(&rest[start..end]);
            }
            index += 1;
            rest = &rest[end..];
        }
        out.push_str(rest);
        svg = out;
    }
    svg
}

/// Rasterize the recolored folder at `px`, cached per color/layer/size.
pub fn folder_pixels(
    body: Color,
    tab: Option<Color>,
    flat: bool,
    layer: FolderLayer,
    size: f32,
) -> Option<Pixels> {
    let px = bucket(size);
    let key = ArtKey {
        body: [body.r, body.g, body.b],
        tab: tab.map(|t| [t.r, t.g, t.b]),
        flat,
        layer,
        px,
    };
    if let Some(hit) = CACHE.lock().get(&key) {
        return Some(hit.clone());
    }
    let svg = recolored_svg(body, tab, flat, layer);
    let (width, height, rgba) = dalil_core::thumb::rasterize_bundled_svg(&svg, px as u32)?;
    if width != px as u32 || height != px as u32 {
        return None;
    }
    let pixels = Pixels::from_rgba(width, height, rgba);
    let mut cache = CACHE.lock();
    if cache.len() >= 512 {
        cache.clear();
    }
    cache.insert(key, pixels.clone());
    Some(pixels)
}

/// The real folder as an element at logical `size`.
pub fn folder_el(size: f32, body: Color, tab: Option<Color>, flat: bool) -> El {
    folder_layer_el(size, body, tab, flat, FolderLayer::Full)
}

/// One layer (back plate or front flap) of the real folder.
pub fn folder_layer_el(
    size: f32,
    body: Color,
    tab: Option<Color>,
    flat: bool,
    layer: FolderLayer,
) -> El {
    match folder_pixels(body, tab, flat, layer, size) {
        Some(pixels) => el().size(size, size).pixels_fit(&pixels, SurfaceFit::Fit),
        // Rasterization of a bundled asset cannot fail in practice; keep
        // a plain colored plate rather than an empty hole if it ever did.
        None => el()
            .size(size, size * 0.8)
            .radius((size * 0.1).max(2.0))
            .fill(body.to_rune()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_adwaita_folder_rasterizes_with_real_shape() {
        let pixels = folder_pixels(
            Color::from_hex("#969696"),
            Some(Color::from_hex("#E95420")),
            false,
            FolderLayer::Full,
            64.0,
        )
        .expect("bundled folder rasterizes");
        assert_eq!(pixels.size(), (128, 128));
        // The tab area (top-left) is orange, the body (center) is gray,
        // and the corners are transparent: a real folder silhouette,
        // not a rectangle.
        let rgba = pixels.rgba();
        let at = |x: usize, y: usize| {
            let i = (y * 128 + x) * 4;
            [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
        };
        let tab = at(30, 18);
        assert!(tab[0] > 180 && tab[1] < 130 && tab[3] > 200, "tab {tab:?}");
        let body = at(64, 84);
        assert!(
            (body[0] as i32 - body[1] as i32).abs() < 24 && body[3] > 200,
            "body {body:?}"
        );
        assert_eq!(at(2, 2)[3], 0, "corner transparent");
        assert_eq!(at(126, 126)[3], 0, "corner transparent");
    }

    #[test]
    fn layers_split_back_and_front() {
        let back = folder_pixels(
            Color::from_hex("#62A0EA"),
            None,
            false,
            FolderLayer::Back,
            64.0,
        )
        .unwrap();
        let front = folder_pixels(
            Color::from_hex("#62A0EA"),
            None,
            false,
            FolderLayer::Front,
            64.0,
        )
        .unwrap();
        // Back plate covers the tab row; front starts lower.
        let alpha = |p: &Pixels, x: usize, y: usize| p.rgba()[(y * 128 + x) * 4 + 3];
        assert!(alpha(&back, 30, 18) > 200);
        assert_eq!(alpha(&front, 30, 18), 0);
        assert!(alpha(&front, 64, 84) > 200);
    }

    #[test]
    fn recolor_replaces_every_palette_slot() {
        let svg = recolored_svg(
            Color::from_hex("#FF0000"),
            Some(Color::from_hex("#00FF00")),
            false,
            FolderLayer::Full,
        );
        for slot in ["#438de6", "#62a0ea", "#afd4ff", "#c0d5ea", "#a4caee"] {
            assert!(!svg.contains(slot), "slot {slot} left uncolored");
        }
        assert!(svg.contains("#ff0000") && svg.contains("#00ff00"));
    }
}
