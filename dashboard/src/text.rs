use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use fontdue::{Font, FontSettings, Metrics};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontWeight {
    Regular,
    Bold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    weight: FontWeight,
    size_tenths: u16,
    ch: char,
}

pub struct FontEngine {
    regular: Font,
    bold: Font,
    fallback: Option<Font>,
    cache: HashMap<GlyphKey, (Metrics, Vec<u8>)>,
    pub loaded_path: PathBuf,
}

impl FontEngine {
    pub fn load(font_path: Option<&str>) -> Result<Self> {
        let path = resolve_font_path(font_path)
            .context("could not locate D2Coding or fallback system font")?;
        let bytes =
            fs::read(&path).with_context(|| format!("failed to read font {}", path.display()))?;

        let regular = Font::from_bytes(
            bytes.as_slice(),
            FontSettings {
                collection_index: 0,
                scale: 64.0,
                load_substitutions: true,
            },
        )
        .map_err(|e| anyhow::anyhow!("failed to parse regular face of {}: {e}", path.display()))?;

        let bold = Font::from_bytes(
            bytes.as_slice(),
            FontSettings {
                collection_index: 1,
                scale: 64.0,
                load_substitutions: true,
            },
        )
        .unwrap_or_else(|_| regular.clone());

        // Optional AppleSDGothicNeo fallback for rare symbols missing from D2Coding.
        let fallback = ["/System/Library/Fonts/AppleSDGothicNeo.ttc"]
            .into_iter()
            .find_map(|p| {
                let data = fs::read(p).ok()?;
                Font::from_bytes(
                    data.as_slice(),
                    FontSettings {
                        collection_index: 0,
                        scale: 48.0,
                        load_substitutions: true,
                    },
                )
                .ok()
            });

        Ok(Self {
            regular,
            bold,
            fallback,
            cache: HashMap::with_capacity(512),
            loaded_path: path,
        })
    }

    #[inline]
    fn get_glyph(&mut self, weight: FontWeight, size_px: f32, ch: char) -> &(Metrics, Vec<u8>) {
        let size_tenths = (size_px * 10.0).round().clamp(10.0, 4000.0) as u16;
        let key = GlyphKey {
            weight,
            size_tenths,
            ch,
        };
        if !self.cache.contains_key(&key) {
            let px = size_tenths as f32 / 10.0;
            let primary = match weight {
                FontWeight::Regular => &self.regular,
                FontWeight::Bold => &self.bold,
            };
            let font = if primary.lookup_glyph_index(ch) != 0 {
                primary
            } else if let Some(fb) = &self.fallback
                && fb.lookup_glyph_index(ch) != 0
            {
                fb
            } else {
                primary
            };
            let pair = font.rasterize(ch, px);
            self.cache.insert(key, pair);
        }
        self.cache
            .get(&key)
            .unwrap_or_else(|| unreachable!("glyph inserted above"))
    }

    pub fn measure_width(&mut self, text: &str, size_px: f32, weight: FontWeight) -> f32 {
        let mut w = 0.0f32;
        for ch in text.chars() {
            let (m, _) = self.get_glyph(weight, size_px, ch);
            w += m.advance_width;
        }
        w
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        buf: &mut [u8],
        stride: usize,
        canvas_w: usize,
        canvas_h: usize,
        text: &str,
        x: f32,
        baseline_y: f32,
        size_px: f32,
        weight: FontWeight,
        rgba: [u8; 4],
    ) {
        let mut cursor_x = x;
        let src_b = u32::from(rgba[2]);
        let src_g = u32::from(rgba[1]);
        let src_r = u32::from(rgba[0]);
        let src_a = u32::from(rgba[3]);

        for ch in text.chars() {
            let (metrics, bitmap) = self.get_glyph(weight, size_px, ch);
            let gx0 = (cursor_x + metrics.xmin as f32).round() as i32;
            let gy0 = (baseline_y - (metrics.height as i32 + metrics.ymin) as f32).round() as i32;

            for row in 0..metrics.height {
                let dy = gy0 + row as i32;
                if dy < 0 || dy >= canvas_h as i32 {
                    continue;
                }
                let row_off = (dy as usize) * stride;
                let bmp_row = row * metrics.width;
                for col in 0..metrics.width {
                    let dx = gx0 + col as i32;
                    if dx < 0 || dx >= canvas_w as i32 {
                        continue;
                    }
                    let cov = u32::from(bitmap[bmp_row + col]);
                    if cov == 0 {
                        continue;
                    }
                    let a = (cov * src_a + 127) / 255;
                    if a == 0 {
                        continue;
                    }
                    let off = row_off + (dx as usize) * 4;
                    let inv = 255 - a;
                    buf[off] = ((src_b * a + u32::from(buf[off]) * inv + 127) / 255) as u8;
                    buf[off + 1] = ((src_g * a + u32::from(buf[off + 1]) * inv + 127) / 255) as u8;
                    buf[off + 2] = ((src_r * a + u32::from(buf[off + 2]) * inv + 127) / 255) as u8;
                    buf[off + 3] = 255;
                }
            }
            cursor_x += metrics.advance_width;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_right(
        &mut self,
        buf: &mut [u8],
        stride: usize,
        canvas_w: usize,
        canvas_h: usize,
        text: &str,
        right_x: f32,
        baseline_y: f32,
        size_px: f32,
        weight: FontWeight,
        rgba: [u8; 4],
    ) {
        let w = self.measure_width(text, size_px, weight);
        self.draw_text(
            buf,
            stride,
            canvas_w,
            canvas_h,
            text,
            right_x - w,
            baseline_y,
            size_px,
            weight,
            rgba,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_centered(
        &mut self,
        buf: &mut [u8],
        stride: usize,
        canvas_w: usize,
        canvas_h: usize,
        text: &str,
        cx: f32,
        baseline_y: f32,
        size_px: f32,
        weight: FontWeight,
        rgba: [u8; 4],
    ) {
        let w = self.measure_width(text, size_px, weight);
        self.draw_text(
            buf,
            stride,
            canvas_w,
            canvas_h,
            text,
            cx - w * 0.5,
            baseline_y,
            size_px,
            weight,
            rgba,
        );
    }

    /// Shrinks `size_px` down to `min_size_px` if needed so `text` fits inside `max_width`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_clamped(
        &mut self,
        buf: &mut [u8],
        stride: usize,
        canvas_w: usize,
        canvas_h: usize,
        text: &str,
        x: f32,
        baseline_y: f32,
        size_px: f32,
        min_size_px: f32,
        max_width: f32,
        weight: FontWeight,
        rgba: [u8; 4],
    ) {
        let measured = self.measure_width(text, size_px, weight);
        let final_size = if measured > max_width && measured > 0.0 {
            (size_px * (max_width / measured)).max(min_size_px)
        } else {
            size_px
        };
        self.draw_text(
            buf, stride, canvas_w, canvas_h, text, x, baseline_y, final_size, weight, rgba,
        );
    }
}

fn find_d2coding_in_dir(dir: &Path) -> Option<PathBuf> {
    let rd = fs::read_dir(dir).ok()?;
    let mut matches: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
                return false;
            };
            let lower = name.to_ascii_lowercase();
            lower.contains("d2coding") && (lower.ends_with(".ttc") || lower.ends_with(".ttf"))
        })
        .collect();
    // Prefer newest versioned TTC bundle containing both Regular & Bold.
    matches.sort_by(|a, b| b.cmp(a));
    matches.into_iter().next()
}

pub fn resolve_font_path(explicit: Option<&str>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }

    if let Some(home) = std::env::var_os("HOME") {
        let user_fonts = PathBuf::from(home).join("Library/Fonts");
        if let Some(found) = find_d2coding_in_dir(&user_fonts) {
            return Some(found);
        }
    }

    for sys_dir in ["/Library/Fonts", "/usr/share/fonts"] {
        if let Some(found) = find_d2coding_in_dir(Path::new(sys_dir)) {
            return Some(found);
        }
    }

    [
        "/System/Library/Fonts/AppleSDGothicNeo.ttc",
        "/System/Library/Fonts/Menlo.ttc",
    ]
    .into_iter()
    .map(PathBuf::from)
    .find(|p| p.is_file())
}
