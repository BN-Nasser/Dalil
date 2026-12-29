//! Built-in premium dark backdrops for the file area.
//!
//! Every backdrop is generated locally at runtime (gradient + soft glows +
//! a quiet pattern), so the library ships with no image files, no network
//! and no licensing burden. They are deliberately dark and low-contrast:
//! folder icons, colors and names stay fully readable on top, and the
//! Darkness slider dims them further.

use std::sync::OnceLock;

use crate::theme::Color;

/// Pattern drawn over the base gradient.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    /// Plain gradient with a soft vignette.
    Plain,
    /// Faint star field with soft nebula glows and distant planets.
    Space,
    /// Quiet dot grid.
    Dots,
    /// Very faint diagonal weave.
    Diagonal,
}

/// One built-in backdrop.
pub struct Backdrop {
    /// Stable config id.
    pub id: &'static str,
    /// Deep base color (also the file-area fill behind the image).
    pub base: &'static str,
    /// Gradient end color.
    pub end: &'static str,
    /// Soft glow color.
    pub glow: &'static str,
    /// Pattern kind.
    pub pattern: Pattern,
    /// Bundled photo bytes for photo backdrops (free-licensed, see
    /// `assets/backdrops/CREDITS.md`); `None` = generated locally.
    pub photo: Option<&'static [u8]>,
}

/// The default backdrop: near-black file area, like Ubuntu Files, with a
/// distinct gray sidebar (the sidebar surface is derived from this base).
pub const DEFAULT_BACKDROP: &str = "ubuntu-black";

/// The whole library, in picker order.
pub const BACKDROPS: &[Backdrop] = &[
    Backdrop {
        id: "ubuntu-black",
        base: "#0B0B0D",
        end: "#17171B",
        glow: "#2A2A33",
        pattern: Pattern::Plain,
        photo: None,
    },
    Backdrop {
        id: "deep-space",
        base: "#05070F",
        end: "#0D1226",
        glow: "#3B4A8A",
        pattern: Pattern::Space,
        photo: None,
    },
    Backdrop {
        id: "nebula-violet",
        base: "#0B0618",
        end: "#1B0F33",
        glow: "#6D3FA0",
        pattern: Pattern::Space,
        photo: None,
    },
    Backdrop {
        id: "galaxy-teal",
        base: "#041014",
        end: "#0A2430",
        glow: "#1F7A8C",
        pattern: Pattern::Space,
        photo: None,
    },
    Backdrop {
        id: "midnight-navy",
        base: "#070D1F",
        end: "#101E3D",
        glow: "#2C4A8A",
        pattern: Pattern::Plain,
        photo: None,
    },
    Backdrop {
        id: "royal-indigo",
        base: "#0D0A24",
        end: "#1E1850",
        glow: "#4B3FA0",
        pattern: Pattern::Dots,
        photo: None,
    },
    Backdrop {
        id: "emerald-night",
        base: "#04120C",
        end: "#0B2A1D",
        glow: "#1E7A52",
        pattern: Pattern::Plain,
        photo: None,
    },
    Backdrop {
        id: "forest-moss",
        base: "#0A1208",
        end: "#1C2E14",
        glow: "#4A7A2E",
        pattern: Pattern::Diagonal,
        photo: None,
    },
    Backdrop {
        id: "burgundy-wine",
        base: "#16060D",
        end: "#33101F",
        glow: "#8A2C4A",
        pattern: Pattern::Plain,
        photo: None,
    },
    Backdrop {
        id: "copper-dusk",
        base: "#140B06",
        end: "#2E1A0E",
        glow: "#A05A2C",
        pattern: Pattern::Diagonal,
        photo: None,
    },
    Backdrop {
        id: "obsidian-gold",
        base: "#0D0B06",
        end: "#211A0C",
        glow: "#B8912F",
        pattern: Pattern::Dots,
        photo: None,
    },
    Backdrop {
        id: "charcoal-graphite",
        base: "#101013",
        end: "#1E1E24",
        glow: "#3D3D4A",
        pattern: Pattern::Diagonal,
        photo: None,
    },
    Backdrop {
        id: "ocean-abyss",
        base: "#03121A",
        end: "#082A3D",
        glow: "#14607A",
        pattern: Pattern::Plain,
        photo: None,
    },
    Backdrop {
        id: "slate-blue",
        base: "#0B1018",
        end: "#1A2536",
        glow: "#3A5A7A",
        pattern: Pattern::Dots,
        photo: None,
    },
    Backdrop {
        id: "plum-velvet",
        base: "#12071A",
        end: "#271036",
        glow: "#7A3FA0",
        pattern: Pattern::Plain,
        photo: None,
    },
    Backdrop {
        id: "crimson-eclipse",
        base: "#120408",
        end: "#2A0A12",
        glow: "#A02C3A",
        pattern: Pattern::Space,
        photo: None,
    },
    Backdrop {
        id: "nasa-cosmic-cliffs",
        base: "#0A0E1A",
        end: "#141C33",
        glow: "#3A5A8A",
        pattern: Pattern::Plain,
        photo: Some(include_bytes!(
            "../../../assets/backdrops/nasa-cosmic-cliffs.jpg"
        )),
    },
    Backdrop {
        id: "nasa-eagle-nebula",
        base: "#0B0812",
        end: "#1A1226",
        glow: "#5A3A7A",
        pattern: Pattern::Plain,
        photo: Some(include_bytes!(
            "../../../assets/backdrops/nasa-eagle-nebula.jpg"
        )),
    },
    Backdrop {
        id: "nasa-orion",
        base: "#0A0A14",
        end: "#181830",
        glow: "#4A4A8A",
        pattern: Pattern::Plain,
        photo: Some(include_bytes!("../../../assets/backdrops/nasa-orion.jpg")),
    },
    Backdrop {
        id: "nasa-milky-way",
        base: "#060812",
        end: "#10142A",
        glow: "#33407A",
        pattern: Pattern::Plain,
        photo: Some(include_bytes!(
            "../../../assets/backdrops/nasa-milky-way.jpg"
        )),
    },
    Backdrop {
        id: "nasa-aurora",
        base: "#04120E",
        end: "#0A2A20",
        glow: "#1E8A66",
        pattern: Pattern::Plain,
        photo: Some(include_bytes!("../../../assets/backdrops/nasa-aurora.jpg")),
    },
    Backdrop {
        id: "nasa-aurora-city",
        base: "#061014",
        end: "#0E2430",
        glow: "#2A7A8A",
        pattern: Pattern::Plain,
        photo: Some(include_bytes!(
            "../../../assets/backdrops/nasa-aurora-city.jpg"
        )),
    },
    Backdrop {
        id: "nasa-earth-night",
        base: "#05070F",
        end: "#0D1426",
        glow: "#2C4A8A",
        pattern: Pattern::Plain,
        photo: Some(include_bytes!(
            "../../../assets/backdrops/nasa-earth-night.jpg"
        )),
    },
    Backdrop {
        id: "eso-milky-way",
        base: "#070A14",
        end: "#121A2E",
        glow: "#3A4A7A",
        pattern: Pattern::Plain,
        photo: Some(include_bytes!(
            "../../../assets/backdrops/eso-milky-way.jpg"
        )),
    },
    Backdrop {
        id: "rubin-milky-way",
        base: "#070912",
        end: "#12162A",
        glow: "#3A447A",
        pattern: Pattern::Plain,
        photo: Some(include_bytes!(
            "../../../assets/backdrops/rubin-milky-way.jpg"
        )),
    },
];

/// Look a backdrop up by config id.
pub fn by_id(id: &str) -> Option<&'static Backdrop> {
    BACKDROPS.iter().find(|b| b.id == id)
}

/// The backdrop after `id` in the library (for auto-rotation).
pub fn next_id(id: &str) -> &'static str {
    let index = BACKDROPS.iter().position(|b| b.id == id).unwrap_or(0);
    BACKDROPS[(index + 1) % BACKDROPS.len()].id
}

fn mix(a: Color, b: Color, t: f32) -> [f32; 3] {
    [
        f32::from(a.r) + (f32::from(b.r) - f32::from(a.r)) * t,
        f32::from(a.g) + (f32::from(b.g) - f32::from(a.g)) * t,
        f32::from(a.b) + (f32::from(b.b) - f32::from(a.b)) * t,
    ]
}

/// Deterministic pseudo-random in 0..1 from integer seeds (star field).
fn hash01(x: u32, y: u32, seed: u32) -> f32 {
    let mut h =
        x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA6B) ^ seed.wrapping_mul(0x27D4_EB2F);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h % 10_000) as f32 / 10_000.0
}

/// Render one backdrop at `w`×`h`. Dark and quiet by construction; the
/// caller adds the user's Darkness dim on top.
pub fn render(backdrop: &Backdrop, w: u32, h: u32) -> rune::Pixels {
    if let Some(bytes) = backdrop.photo
        && let Ok(image) = image::load_from_memory(bytes)
    {
        let cropped = image.resize_to_fill(w, h, image::imageops::FilterType::Triangle);
        let rgba = cropped.to_rgba8();
        return rune::Pixels::from_rgba(w, h, rgba.into_raw());
    }
    let base = Color::from_hex(backdrop.base);
    let end = Color::from_hex(backdrop.end);
    let glow = Color::from_hex(backdrop.glow);
    let seed = backdrop
        .id
        .bytes()
        .fold(7u32, |a, b| a.wrapping_mul(31) + u32::from(b));
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        let v = y as f32 / h.max(1) as f32;
        for x in 0..w {
            let u = x as f32 / w.max(1) as f32;
            // Diagonal gradient.
            let mut c = mix(base, end, (u * 0.55 + v * 0.45).clamp(0.0, 1.0));
            // Two soft radial glows (top-right, bottom-left).
            for (cx, cy, radius, strength) in [
                (0.82f32, 0.12f32, 0.75f32, 0.34f32),
                (0.10, 0.92, 0.65, 0.22),
            ] {
                let d = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt() / radius;
                let fall = (1.0 - d).max(0.0).powi(2) * strength;
                let g = mix(base, glow, 1.0);
                for i in 0..3 {
                    c[i] += (g[i] - c[i]) * fall;
                }
            }
            match backdrop.pattern {
                Pattern::Plain => {}
                Pattern::Dots => {
                    let gx = (x % 26) as i32 - 13;
                    let gy = (y % 26) as i32 - 13;
                    if gx * gx + gy * gy <= 2 {
                        for v in &mut c {
                            *v += 14.0;
                        }
                    }
                }
                Pattern::Diagonal => {
                    if (x + y) % 34 < 2 {
                        for v in &mut c {
                            *v += 7.0;
                        }
                    }
                }
                Pattern::Space => {
                    // Star field: sparse 1px stars, a few brighter.
                    let cell = 7u32;
                    if x % cell == 3 && y % cell == 3 {
                        let r = hash01(x / cell, y / cell, seed);
                        if r > 0.72 {
                            let bright = 60.0 + (r - 0.72) * 420.0;
                            for v in &mut c {
                                *v += bright.min(150.0);
                            }
                        }
                    }
                    // Distant planets: soft dark discs with a lit rim.
                    for (cx, cy, radius) in [(0.78f32, 0.30f32, 0.085f32), (0.16, 0.72, 0.05)] {
                        let d = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt();
                        if d < radius {
                            let shade = 0.55 + 0.45 * ((u - cx) / radius).clamp(-1.0, 1.0);
                            let g = mix(base, glow, 0.85);
                            for i in 0..3 {
                                c[i] = c[i] * 0.35 + g[i] * shade * 0.65;
                            }
                        }
                    }
                }
            }
            // Gentle vignette so edges fall away and content pops.
            let dv = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt();
            let dim = 1.0 - (dv - 0.45).max(0.0) * 0.35;
            let at = ((y * w + x) * 4) as usize;
            for i in 0..3 {
                rgba[at + i] = (c[i] * dim).clamp(0.0, 255.0) as u8;
            }
            rgba[at + 3] = 255;
        }
    }
    rune::Pixels::from_rgba(w, h, rgba)
}

/// Full-size render for the file area, generated lazily per backdrop.
pub fn full(id: &str) -> Option<&'static rune::Pixels> {
    static CACHE: std::sync::Mutex<Vec<(&'static str, &'static rune::Pixels)>> =
        std::sync::Mutex::new(Vec::new());
    let backdrop = by_id(id)?;
    let mut cache = CACHE.lock().ok()?;
    if let Some((_, px)) = cache.iter().find(|(key, _)| *key == backdrop.id) {
        return Some(px);
    }
    let px: &'static rune::Pixels = Box::leak(Box::new(render(backdrop, 960, 600)));
    cache.push((backdrop.id, px));
    Some(px)
}

/// Small preview thumbnail for the Settings picker.
pub fn thumb(id: &str) -> Option<&'static rune::Pixels> {
    static CACHE: OnceLock<Vec<(&'static str, rune::Pixels)>> = OnceLock::new();
    let all = CACHE.get_or_init(|| {
        BACKDROPS
            .iter()
            .map(|b| (b.id, render(b, 192, 120)))
            .collect()
    });
    all.iter().find(|(key, _)| *key == id).map(|(_, px)| px)
}

/// Image files in a user backdrop folder, sorted by name. The user's own
/// pictures stay on their disk; Dalil only reads the folder they chose.
pub fn folder_images(folder: &str) -> Vec<std::path::PathBuf> {
    let mut images: Vec<std::path::PathBuf> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| {
                            matches!(
                                ext.to_ascii_lowercase().as_str(),
                                "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "tiff"
                            )
                        })
                })
                .collect()
        })
        .unwrap_or_default();
    images.sort();
    images
}

/// Download more free backdrops from the NASA Image Library (public
/// domain) into the user's backdrop folder. User-triggered only; returns
/// how many new images landed. Queries rotate by existing file count so
/// repeated presses keep bringing fresh pictures.
pub fn download_more(folder: &std::path::Path) -> Result<usize, String> {
    const QUERIES: &[&str] = &[
        "nebula webb",
        "galaxy hubble",
        "aurora iss",
        "milky way night",
        "earth night iss",
        "star cluster hubble",
        "supernova remnant",
        "planetary nebula",
    ];
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let existing = folder_images(&folder.to_string_lossy()).len();
    let query = QUERIES[existing % QUERIES.len()];
    let url = format!(
        "https://images-api.nasa.gov/search?q={}&media_type=image&page_size=12",
        query.replace(' ', "%20")
    );
    let text = ureq::get(&url)
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    let body: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let mut saved = 0usize;
    if let Some(items) = body["collection"]["items"].as_array() {
        for item in items {
            if saved >= 8 {
                break;
            }
            let Some(id) = item["data"][0]["nasa_id"].as_str() else {
                continue;
            };
            let safe: String = id
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '-'
                    }
                })
                .collect();
            let dest = folder.join(format!("nasa-{safe}.jpg"));
            if dest.exists() {
                continue;
            }
            let href = format!("https://images-assets.nasa.gov/image/{id}/{id}~medium.jpg");
            let Ok(mut response) = ureq::get(&href).call() else {
                continue;
            };
            let Ok(bytes) = response.body_mut().read_to_vec() else {
                continue;
            };
            if bytes.len() < 10_000 || image::load_from_memory(&bytes).is_err() {
                continue;
            }
            if std::fs::write(&dest, &bytes).is_ok() {
                saved += 1;
            }
        }
    }
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_is_dark_and_complete() {
        assert!(BACKDROPS.len() >= 12);
        assert_eq!(by_id(DEFAULT_BACKDROP).unwrap().id, "ubuntu-black");
        for backdrop in BACKDROPS {
            let base = Color::from_hex(backdrop.base);
            let lum = 0.2126 * f32::from(base.r)
                + 0.7152 * f32::from(base.g)
                + 0.0722 * f32::from(base.b);
            assert!(
                lum < 40.0,
                "{} must stay dark for folder clarity",
                backdrop.id
            );
        }
        assert_eq!(next_id(BACKDROPS[BACKDROPS.len() - 1].id), BACKDROPS[0].id);
    }
}
