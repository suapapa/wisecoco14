use std::path::Path;

use anyhow::{Context, Result};
use chrono::{DateTime, Datelike, Local, Weekday};
use image::ImageReader;
use image::imageops::FilterType;

use crate::config::{GlassTheme, MacroTab, parse_hex_rgb};
use crate::layout::{Layout, Rect};
use crate::sysinfo::SystemSnapshot;
use crate::text::{FontEngine, FontWeight};
use crate::usage::{AntigravityUsage, GrokUsage};
use crate::weather::{AirLevel, WeatherIcon, WeatherSnapshot};

// Palette matching docs/dashboard_preview.png & docs/dashboard_preview_tabs.png
const COL_TEXT_PRIMARY: [u8; 4] = [0xF4, 0xF7, 0xFB, 0xFF];
const COL_TEXT_SECONDARY: [u8; 4] = [0xA4, 0xB8, 0xCC, 0xFF];
const COL_TEXT_MUTED: [u8; 4] = [0x78, 0x8E, 0xA6, 0xFF];
const COL_SKY: [u8; 3] = [0x4C, 0xC2, 0xFF];
const COL_JADE: [u8; 3] = [0x3D, 0xD6, 0x8C];
const COL_AMBER: [u8; 3] = [0xF2, 0xB8, 0x4B];
const COL_VIOLET: [u8; 3] = [0xA4, 0x8B, 0xFF];
const COL_CORAL: [u8; 3] = [0xF2, 0x6D, 0x7D];

#[inline]
fn rgba(rgb: [u8; 3], a: u8) -> [u8; 4] {
    [rgb[0], rgb[1], rgb[2], a]
}

pub struct BackgroundCache {
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub clean_bgra: Vec<u8>,
    pub blurred_bgra: Vec<u8>,
}

impl BackgroundCache {
    pub fn solid_fallback(width: usize, height: usize) -> Self {
        let stride = width * 4;
        let mut clean = vec![0u8; stride * height];
        for y in 0..height {
            let t = y as f32 / height.max(1) as f32;
            let r = (24.0 + t * 18.0) as u8;
            let g = (34.0 + t * 22.0) as u8;
            let b = (48.0 + t * 26.0) as u8;
            let row = &mut clean[y * stride..(y + 1) * stride];
            for px in row.as_chunks_mut::<4>().0 {
                *px = [b, g, r, 255];
            }
        }
        let blurred = clean.clone();
        Self {
            width,
            height,
            stride,
            clean_bgra: clean,
            blurred_bgra: blurred,
        }
    }

    pub fn load(path: &Path, width: usize, height: usize) -> Result<Self> {
        let reader = ImageReader::open(path)
            .with_context(|| format!("failed to open background {}", path.display()))?
            .with_guessed_format()
            .with_context(|| format!("failed to guess format of {}", path.display()))?;
        let dyn_img = reader
            .decode()
            .with_context(|| format!("failed to decode background {}", path.display()))?;
        let rgba_src = dyn_img.to_rgba8();
        let (sw, sh) = rgba_src.dimensions();

        // Center cover-crop matching CSS `object-fit: cover`.
        let target_aspect = width as f64 / height as f64;
        let src_aspect = sw as f64 / sh as f64;
        let (crop_x, crop_y, crop_w, crop_h) = if src_aspect > target_aspect {
            let cw = (sh as f64 * target_aspect).round().max(1.0) as u32;
            ((sw.saturating_sub(cw)) / 2, 0, cw.min(sw), sh)
        } else {
            let ch = (sw as f64 / target_aspect).round().max(1.0) as u32;
            (0, (sh.saturating_sub(ch)) / 2, sw, ch.min(sh))
        };

        let cropped = image::imageops::crop_imm(&rgba_src, crop_x, crop_y, crop_w, crop_h).to_image();
        let resized =
            image::imageops::resize(&cropped, width as u32, height as u32, FilterType::Triangle);

        let stride = width * 4;
        let mut clean_bgra = vec![0u8; stride * height];
        for (src_px, dst_px) in resized
            .as_raw()
            .as_chunks::<4>()
            .0
            .iter()
            .zip(clean_bgra.as_chunks_mut::<4>().0.iter_mut())
        {
            *dst_px = [src_px[2], src_px[1], src_px[0], 255];
        }

        // Pre-blur once at 4x downscale for zero per-frame frosted glass overhead.
        let bw = (width / 4).max(1) as u32;
        let bh = (height / 4).max(1) as u32;
        let small = image::imageops::resize(&resized, bw, bh, FilterType::Triangle);
        let mut small_raw = small.into_raw();
        let mut tmp_raw = vec![0u8; small_raw.len()];
        let radius = 4usize;
        for _ in 0..3 {
            box_blur_h(&small_raw, &mut tmp_raw, bw as usize, bh as usize, radius);
            box_blur_v(&tmp_raw, &mut small_raw, bw as usize, bh as usize, radius);
        }
        // Subtle saturation lift (1.2x) to mimic CSS `backdrop-filter: saturate(135%)`.
        for px in small_raw.as_chunks_mut::<4>().0 {
            let lum = 0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32;
            px[0] = (lum + (px[0] as f32 - lum) * 1.22).clamp(0.0, 255.0) as u8;
            px[1] = (lum + (px[1] as f32 - lum) * 1.22).clamp(0.0, 255.0) as u8;
            px[2] = (lum + (px[2] as f32 - lum) * 1.22).clamp(0.0, 255.0) as u8;
        }
        let small_img =
            image::RgbaImage::from_raw(bw, bh, small_raw).context("failed to rebuild blur img")?;
        let upscaled =
            image::imageops::resize(&small_img, width as u32, height as u32, FilterType::Triangle);

        let mut blurred_bgra = vec![0u8; stride * height];
        for (src_px, dst_px) in upscaled
            .as_raw()
            .as_chunks::<4>()
            .0
            .iter()
            .zip(blurred_bgra.as_chunks_mut::<4>().0.iter_mut())
        {
            *dst_px = [src_px[2], src_px[1], src_px[0], 255];
        }

        Ok(Self {
            width,
            height,
            stride,
            clean_bgra,
            blurred_bgra,
        })
    }
}

fn box_blur_h(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let win = (2 * r + 1) as u32;
    for y in 0..h {
        let row_off = y * w * 4;
        let mut sr = 0u32;
        let mut sg = 0u32;
        let mut sb = 0u32;
        for i in -(r as isize)..=(r as isize) {
            let x = i.clamp(0, w as isize - 1) as usize;
            let o = row_off + x * 4;
            sr += u32::from(src[o]);
            sg += u32::from(src[o + 1]);
            sb += u32::from(src[o + 2]);
        }
        for x in 0..w {
            let o = row_off + x * 4;
            dst[o] = (sr / win) as u8;
            dst[o + 1] = (sg / win) as u8;
            dst[o + 2] = (sb / win) as u8;
            dst[o + 3] = 255;

            let x_rem = x.saturating_sub(r);
            let x_add = (x + r + 1).min(w - 1);
            let o_rem = row_off + x_rem * 4;
            let o_add = row_off + x_add * 4;
            sr = sr + u32::from(src[o_add]) - u32::from(src[o_rem]);
            sg = sg + u32::from(src[o_add + 1]) - u32::from(src[o_rem + 1]);
            sb = sb + u32::from(src[o_add + 2]) - u32::from(src[o_rem + 2]);
        }
    }
}

fn box_blur_v(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let win = (2 * r + 1) as u32;
    let stride = w * 4;
    for x in 0..w {
        let col_off = x * 4;
        let mut sr = 0u32;
        let mut sg = 0u32;
        let mut sb = 0u32;
        for i in -(r as isize)..=(r as isize) {
            let y = i.clamp(0, h as isize - 1) as usize;
            let o = y * stride + col_off;
            sr += u32::from(src[o]);
            sg += u32::from(src[o + 1]);
            sb += u32::from(src[o + 2]);
        }
        for y in 0..h {
            let o = y * stride + col_off;
            dst[o] = (sr / win) as u8;
            dst[o + 1] = (sg / win) as u8;
            dst[o + 2] = (sb / win) as u8;
            dst[o + 3] = 255;

            let y_rem = y.saturating_sub(r);
            let y_add = (y + r + 1).min(h - 1);
            let o_rem = y_rem * stride + col_off;
            let o_add = y_add * stride + col_off;
            sr = sr + u32::from(src[o_add]) - u32::from(src[o_rem]);
            sg = sg + u32::from(src[o_add + 1]) - u32::from(src[o_rem + 1]);
            sb = sb + u32::from(src[o_add + 2]) - u32::from(src[o_rem + 2]);
        }
    }
}

/// Copies a rectangle from `src` into `dst` (both `width × height × 4` BGRA with equal stride).
pub fn copy_rect(
    dst: &mut [u8],
    dst_stride: usize,
    src: &[u8],
    src_stride: usize,
    rect: Rect,
    w: usize,
    h: usize,
) {
    let x0 = rect.x.clamp(0, w as i32) as usize;
    let y0 = rect.y.clamp(0, h as i32) as usize;
    let x1 = (rect.x + rect.w).clamp(x0 as i32, w as i32) as usize;
    let y1 = (rect.y + rect.h).clamp(y0 as i32, h as i32) as usize;
    let byte_w = (x1 - x0) * 4;
    if byte_w == 0 || y1 <= y0 {
        return;
    }
    for y in y0..y1 {
        let s = y * src_stride + x0 * 4;
        let d = y * dst_stride + x0 * 4;
        dst[d..d + byte_w].copy_from_slice(&src[s..s + byte_w]);
    }
}

#[inline]
fn round_rect_sdf(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hw - r);
    let qy = (py - cy).abs() - (hh - r);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

#[inline]
fn blend_px(dst: &mut [u8], r: u8, g: u8, b: u8, a: u8) {
    let alpha = u32::from(a);
    let inv = 255 - alpha;
    dst[0] = ((u32::from(b) * alpha + u32::from(dst[0]) * inv + 127) / 255) as u8;
    dst[1] = ((u32::from(g) * alpha + u32::from(dst[1]) * inv + 127) / 255) as u8;
    dst[2] = ((u32::from(r) * alpha + u32::from(dst[2]) * inv + 127) / 255) as u8;
    dst[3] = 255;
}

pub fn draw_glass_card(
    dst: &mut [u8],
    bg: &BackgroundCache,
    rect: Rect,
    radius: f32,
    tint_rgba: [u8; 4],
    border_rgba: [u8; 4],
    border_w: f32,
) {
    let x0 = rect.x.clamp(0, bg.width as i32) as usize;
    let y0 = rect.y.clamp(0, bg.height as i32) as usize;
    let x1 = (rect.x + rect.w).clamp(x0 as i32, bg.width as i32) as usize;
    let y1 = (rect.y + rect.h).clamp(y0 as i32, bg.height as i32) as usize;

    let hw = rect.w as f32 * 0.5;
    let hh = rect.h as f32 * 0.5;
    let cx = rect.x as f32 + hw;
    let cy = rect.y as f32 + hh;
    let rad = radius.min(hw).min(hh);

    let tr = u32::from(tint_rgba[0]);
    let tg = u32::from(tint_rgba[1]);
    let tb = u32::from(tint_rgba[2]);
    let ta = u32::from(tint_rgba[3]);
    let tinv = 255 - ta;

    for y in y0..y1 {
        let row_off = y * bg.stride;
        let py = y as f32 + 0.5;
        let rel_y = py - rect.y as f32;
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            let dist = round_rect_sdf(px, py, cx, cy, hw, hh, rad);
            let off = row_off + x * 4;
            if dist > 0.75 {
                // Outside card: keep clean background.
                dst[off..off + 4].copy_from_slice(&bg.clean_bgra[off..off + 4]);
                continue;
            }
            let cov = (0.5 - dist).clamp(0.0, 1.0);

            // Sample pre-blurred backdrop tinted with dark obsidian glass.
            let bb = u32::from(bg.blurred_bgra[off]);
            let bg_g = u32::from(bg.blurred_bgra[off + 1]);
            let br = u32::from(bg.blurred_bgra[off + 2]);
            let mut ob = ((tb * ta + bb * tinv + 127) / 255) as u8;
            let mut og = ((tg * ta + bg_g * tinv + 127) / 255) as u8;
            let mut or_ = ((tr * ta + br * tinv + 127) / 255) as u8;

            // Subtle inner top bevel sheen.
            if rel_y < border_w + 2.0 && dist < 0.0 {
                let sheen = 26u32;
                let si = 255 - sheen;
                ob = ((255 * sheen + u32::from(ob) * si + 127) / 255) as u8;
                og = ((255 * sheen + u32::from(og) * si + 127) / 255) as u8;
                or_ = ((255 * sheen + u32::from(or_) * si + 127) / 255) as u8;
            }

            // Crisp rounded hairline border.
            if dist >= -border_w {
                let ba = u32::from(border_rgba[3]);
                let bi = 255 - ba;
                ob = ((u32::from(border_rgba[2]) * ba + u32::from(ob) * bi + 127) / 255) as u8;
                og = ((u32::from(border_rgba[1]) * ba + u32::from(og) * bi + 127) / 255) as u8;
                or_ = ((u32::from(border_rgba[0]) * ba + u32::from(or_) * bi + 127) / 255) as u8;
            }

            if cov >= 0.999 {
                dst[off] = ob;
                dst[off + 1] = og;
                dst[off + 2] = or_;
                dst[off + 3] = 255;
            } else {
                let cb = u32::from(bg.clean_bgra[off]);
                let cg = u32::from(bg.clean_bgra[off + 1]);
                let cr = u32::from(bg.clean_bgra[off + 2]);
                let ca = (cov * 255.0).round() as u32;
                let ci = 255 - ca;
                dst[off] = ((u32::from(ob) * ca + cb * ci + 127) / 255) as u8;
                dst[off + 1] = ((u32::from(og) * ca + cg * ci + 127) / 255) as u8;
                dst[off + 2] = ((u32::from(or_) * ca + cr * ci + 127) / 255) as u8;
                dst[off + 3] = 255;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn fill_round_rect(
    dst: &mut [u8],
    stride: usize,
    canvas_w: usize,
    canvas_h: usize,
    rect: Rect,
    radius: f32,
    fill_rgba: [u8; 4],
) {
    let x0 = rect.x.clamp(0, canvas_w as i32) as usize;
    let y0 = rect.y.clamp(0, canvas_h as i32) as usize;
    let x1 = (rect.x + rect.w).clamp(x0 as i32, canvas_w as i32) as usize;
    let y1 = (rect.y + rect.h).clamp(y0 as i32, canvas_h as i32) as usize;
    let hw = rect.w as f32 * 0.5;
    let hh = rect.h as f32 * 0.5;
    let cx = rect.x as f32 + hw;
    let cy = rect.y as f32 + hh;
    let rad = radius.min(hw).min(hh);

    for y in y0..y1 {
        let py = y as f32 + 0.5;
        let row_off = y * stride;
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            let dist = round_rect_sdf(px, py, cx, cy, hw, hh, rad);
            if dist > 0.75 {
                continue;
            }
            let cov = (0.5 - dist).clamp(0.0, 1.0);
            let a = (cov * fill_rgba[3] as f32).round() as u8;
            if a == 0 {
                continue;
            }
            blend_px(
                &mut dst[row_off + x * 4..row_off + x * 4 + 4],
                fill_rgba[0],
                fill_rgba[1],
                fill_rgba[2],
                a,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn fill_round_rect_bordered(
    dst: &mut [u8],
    stride: usize,
    canvas_w: usize,
    canvas_h: usize,
    rect: Rect,
    radius: f32,
    fill_top: [u8; 4],
    fill_bot: [u8; 4],
    border_rgba: [u8; 4],
    border_w: f32,
) {
    let x0 = rect.x.clamp(0, canvas_w as i32) as usize;
    let y0 = rect.y.clamp(0, canvas_h as i32) as usize;
    let x1 = (rect.x + rect.w).clamp(x0 as i32, canvas_w as i32) as usize;
    let y1 = (rect.y + rect.h).clamp(y0 as i32, canvas_h as i32) as usize;
    let hw = rect.w as f32 * 0.5;
    let hh = rect.h as f32 * 0.5;
    let cx = rect.x as f32 + hw;
    let cy = rect.y as f32 + hh;
    let rad = radius.min(hw).min(hh);
    let inv_h = 1.0 / rect.h.max(1) as f32;

    for y in y0..y1 {
        let py = y as f32 + 0.5;
        let t = ((py - rect.y as f32) * inv_h).clamp(0.0, 1.0);
        let fr = (fill_top[0] as f32 * (1.0 - t) + fill_bot[0] as f32 * t).round() as u8;
        let fg = (fill_top[1] as f32 * (1.0 - t) + fill_bot[1] as f32 * t).round() as u8;
        let fb = (fill_top[2] as f32 * (1.0 - t) + fill_bot[2] as f32 * t).round() as u8;
        let fa = (fill_top[3] as f32 * (1.0 - t) + fill_bot[3] as f32 * t).round() as u8;
        let row_off = y * stride;
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            let dist = round_rect_sdf(px, py, cx, cy, hw, hh, rad);
            if dist > 0.75 {
                continue;
            }
            let cov = (0.5 - dist).clamp(0.0, 1.0);
            let off = row_off + x * 4;
            if fa > 0 {
                let a = (cov * fa as f32).round() as u8;
                blend_px(&mut dst[off..off + 4], fr, fg, fb, a);
            }
            if dist >= -border_w && border_rgba[3] > 0 {
                let a = (cov * border_rgba[3] as f32).round() as u8;
                blend_px(
                    &mut dst[off..off + 4],
                    border_rgba[0],
                    border_rgba[1],
                    border_rgba[2],
                    a,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn fill_circle(
    dst: &mut [u8],
    stride: usize,
    canvas_w: usize,
    canvas_h: usize,
    cx: f32,
    cy: f32,
    radius: f32,
    color: [u8; 4],
) {
    let x0 = (cx - radius - 1.5).floor().max(0.0) as usize;
    let y0 = (cy - radius - 1.5).floor().max(0.0) as usize;
    let x1 = ((cx + radius + 1.5).ceil() as usize).min(canvas_w);
    let y1 = ((cy + radius + 1.5).ceil() as usize).min(canvas_h);
    for y in y0..y1 {
        let dy = y as f32 + 0.5 - cy;
        let row_off = y * stride;
        for x in x0..x1 {
            let dx = x as f32 + 0.5 - cx;
            let dist = (dx * dx + dy * dy).sqrt() - radius;
            if dist > 0.75 {
                continue;
            }
            let cov = (0.5 - dist).clamp(0.0, 1.0);
            let a = (cov * color[3] as f32).round() as u8;
            if a > 0 {
                blend_px(
                    &mut dst[row_off + x * 4..row_off + x * 4 + 4],
                    color[0],
                    color[1],
                    color[2],
                    a,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn stroke_circle(
    dst: &mut [u8],
    stride: usize,
    canvas_w: usize,
    canvas_h: usize,
    cx: f32,
    cy: f32,
    radius: f32,
    thickness: f32,
    color: [u8; 4],
) {
    let half_t = thickness * 0.5;
    let outer = radius + half_t + 1.5;
    let x0 = (cx - outer).floor().max(0.0) as usize;
    let y0 = (cy - outer).floor().max(0.0) as usize;
    let x1 = ((cx + outer).ceil() as usize).min(canvas_w);
    let y1 = ((cy + outer).ceil() as usize).min(canvas_h);
    for y in y0..y1 {
        let dy = y as f32 + 0.5 - cy;
        let row_off = y * stride;
        for x in x0..x1 {
            let dx = x as f32 + 0.5 - cx;
            let dist = ((dx * dx + dy * dy).sqrt() - radius).abs() - half_t;
            if dist > 0.75 {
                continue;
            }
            let cov = (0.5 - dist).clamp(0.0, 1.0);
            let a = (cov * color[3] as f32).round() as u8;
            if a > 0 {
                blend_px(
                    &mut dst[row_off + x * 4..row_off + x * 4 + 4],
                    color[0],
                    color[1],
                    color[2],
                    a,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_line(
    dst: &mut [u8],
    stride: usize,
    canvas_w: usize,
    canvas_h: usize,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    thickness: f32,
    color: [u8; 4],
) {
    let half_t = thickness * 0.5;
    let min_x = x0.min(x1).floor() as i32 - (half_t.ceil() as i32) - 2;
    let max_x = x0.max(x1).ceil() as i32 + (half_t.ceil() as i32) + 2;
    let min_y = y0.min(y1).floor() as i32 - (half_t.ceil() as i32) - 2;
    let max_y = y0.max(y1).ceil() as i32 + (half_t.ceil() as i32) + 2;
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len_sq = (dx * dx + dy * dy).max(1e-6);

    for y in min_y.max(0)..=max_y.min(canvas_h as i32 - 1) {
        let py = y as f32 + 0.5;
        let row_off = (y as usize) * stride;
        for x in min_x.max(0)..=max_x.min(canvas_w as i32 - 1) {
            let px = x as f32 + 0.5;
            let t = (((px - x0) * dx + (py - y0) * dy) / len_sq).clamp(0.0, 1.0);
            let proj_x = x0 + t * dx;
            let proj_y = y0 + t * dy;
            let d = ((px - proj_x).powi(2) + (py - proj_y).powi(2)).sqrt() - half_t;
            if d > 0.75 {
                continue;
            }
            let cov = (0.5 - d).clamp(0.0, 1.0);
            let a = (cov * color[3] as f32).round() as u8;
            if a > 0 {
                blend_px(
                    &mut dst[row_off + (x as usize) * 4..row_off + (x as usize) * 4 + 4],
                    color[0],
                    color[1],
                    color[2],
                    a,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_progress_bar(
    dst: &mut [u8],
    stride: usize,
    cw: usize,
    ch: usize,
    rect: Rect,
    pct: f32,
    fill_rgb: [u8; 3],
) {
    let rad = rect.h as f32 * 0.5;
    fill_round_rect(dst, stride, cw, ch, rect, rad, [255, 255, 255, 26]);
    let frac = (pct / 100.0).clamp(0.0, 1.0);
    let fw = (rect.w as f32 * frac).round() as i32;
    if fw > 2 {
        let fill_rect = Rect {
            x: rect.x,
            y: rect.y,
            w: fw.max(rect.h.min(rect.w)),
            h: rect.h,
        };
        fill_round_rect(dst, stride, cw, ch, fill_rect, rad, rgba(fill_rgb, 240));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_weather_icon(
    dst: &mut [u8],
    stride: usize,
    cw: usize,
    ch: usize,
    cx: f32,
    cy: f32,
    s: f32,
    icon: WeatherIcon,
) {
    let sun_col = [0xFF, 0xC9, 0x3D, 0xFF];
    let cloud_col = [0xE6, 0xEE, 0xF7, 0xFF];
    match icon {
        WeatherIcon::Clear => {
            fill_circle(dst, stride, cw, ch, cx, cy, 10.5 * s, sun_col);
            for i in 0..8 {
                let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                let x0 = cx + ang.cos() * 14.5 * s;
                let y0 = cy + ang.sin() * 14.5 * s;
                let x1 = cx + ang.cos() * 19.5 * s;
                let y1 = cy + ang.sin() * 19.5 * s;
                draw_line(dst, stride, cw, ch, x0, y0, x1, y1, 2.5 * s, sun_col);
            }
        }
        WeatherIcon::PartlyCloudy => {
            fill_circle(dst, stride, cw, ch, cx - 5.0 * s, cy - 6.0 * s, 9.0 * s, sun_col);
            fill_circle(dst, stride, cw, ch, cx + 1.0 * s, cy + 5.0 * s, 8.5 * s, cloud_col);
            fill_circle(dst, stride, cw, ch, cx - 9.0 * s, cy + 7.0 * s, 6.8 * s, cloud_col);
            fill_circle(dst, stride, cw, ch, cx + 9.0 * s, cy + 7.0 * s, 6.5 * s, cloud_col);
            fill_round_rect(
                dst,
                stride,
                cw,
                ch,
                Rect {
                    x: (cx - 12.0 * s) as i32,
                    y: (cy + 3.0 * s) as i32,
                    w: (24.0 * s) as i32,
                    h: (11.0 * s) as i32,
                },
                5.0 * s,
                cloud_col,
            );
        }
        WeatherIcon::Cloudy | WeatherIcon::Fog => {
            let c = if icon == WeatherIcon::Fog {
                [0xB8, 0xC6, 0xD6, 0xFF]
            } else {
                cloud_col
            };
            fill_circle(dst, stride, cw, ch, cx - 2.0 * s, cy - 1.0 * s, 9.5 * s, c);
            fill_circle(dst, stride, cw, ch, cx - 10.0 * s, cy + 4.0 * s, 7.0 * s, c);
            fill_circle(dst, stride, cw, ch, cx + 9.0 * s, cy + 4.0 * s, 7.2 * s, c);
            fill_round_rect(
                dst,
                stride,
                cw,
                ch,
                Rect {
                    x: (cx - 13.0 * s) as i32,
                    y: (cy + 1.0 * s) as i32,
                    w: (26.0 * s) as i32,
                    h: (11.0 * s) as i32,
                },
                5.0 * s,
                c,
            );
        }
        WeatherIcon::Rain | WeatherIcon::Storm => {
            draw_weather_icon(dst, stride, cw, ch, cx, cy - 3.0 * s, s, WeatherIcon::Cloudy);
            let drop = if icon == WeatherIcon::Storm {
                rgba(COL_AMBER, 255)
            } else {
                rgba(COL_SKY, 255)
            };
            for dx in [-8.0, 0.0, 8.0] {
                draw_line(
                    dst,
                    stride,
                    cw,
                    ch,
                    cx + dx * s,
                    cy + 11.0 * s,
                    cx + (dx - 2.0) * s,
                    cy + 18.0 * s,
                    2.2 * s,
                    drop,
                );
            }
        }
        WeatherIcon::Snow => {
            draw_weather_icon(dst, stride, cw, ch, cx, cy - 3.0 * s, s, WeatherIcon::Cloudy);
            for dx in [-8.0, 0.0, 8.0] {
                fill_circle(
                    dst,
                    stride,
                    cw,
                    ch,
                    cx + dx * s,
                    cy + 15.0 * s,
                    2.3 * s,
                    [0xDC, 0xF0, 0xFF, 0xFF],
                );
            }
        }
    }
}

fn korean_weekday(wd: Weekday) -> &'static str {
    match wd {
        Weekday::Mon => "월요일 (MON)",
        Weekday::Tue => "화요일 (TUE)",
        Weekday::Wed => "수요일 (WED)",
        Weekday::Thu => "목요일 (THU)",
        Weekday::Fri => "금요일 (FRI)",
        Weekday::Sat => "토요일 (SAT)",
        Weekday::Sun => "일요일 (SUN)",
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_clock_weather_card(
    dst: &mut [u8],
    bg: &BackgroundCache,
    layout: &Layout,
    fonts: &mut FontEngine,
    now: DateTime<Local>,
    weather: &WeatherSnapshot,
    theme: GlassTheme,
) {
    let r = layout.clock_weather;
    let s = layout.s;
    let (cw, ch, stride) = (bg.width, bg.height, bg.stride);
    draw_glass_card(
        dst,
        bg,
        r,
        14.0 * s,
        [10, 14, 21, theme.panel_alpha],
        [255, 255, 255, 56],
        1.0 * s,
    );

    let pad_x = r.x as f32 + 20.0 * s;
    let right_x = (r.x + r.w) as f32 - 20.0 * s;

    // Large clock (HH:MM) + sky-colored :SS
    let hhmm = now.format("%H:%M").to_string();
    let sec = now.format(":%S").to_string();
    let clock_base = r.y as f32 + 78.0 * s;
    fonts.draw_text(
        dst,
        stride,
        cw,
        ch,
        &hhmm,
        pad_x,
        clock_base,
        66.0 * s,
        FontWeight::Bold,
        COL_TEXT_PRIMARY,
    );
    let hhmm_w = fonts.measure_width(&hhmm, 66.0 * s, FontWeight::Bold);
    fonts.draw_text(
        dst,
        stride,
        cw,
        ch,
        &sec,
        pad_x + hhmm_w + 3.0 * s,
        clock_base,
        24.0 * s,
        FontWeight::Bold,
        rgba(COL_SKY, 255),
    );

    // Date & weekday on right
    let date_s = now.format("%Y-%m-%d").to_string();
    let wd_s = format!("{} · KST", korean_weekday(now.weekday()));
    fonts.draw_text_right(
        dst,
        stride,
        cw,
        ch,
        &date_s,
        right_x,
        r.y as f32 + 54.0 * s,
        16.0 * s,
        FontWeight::Bold,
        COL_TEXT_PRIMARY,
    );
    fonts.draw_text_right(
        dst,
        stride,
        cw,
        ch,
        &wd_s,
        right_x,
        r.y as f32 + 76.0 * s,
        12.0 * s,
        FontWeight::Regular,
        COL_TEXT_SECONDARY,
    );

    // Divider line
    let div_y = (r.y as f32 + 102.0 * s) as i32;
    fill_round_rect(
        dst,
        stride,
        cw,
        ch,
        Rect {
            x: pad_x as i32,
            y: div_y,
            w: r.w - (40.0 * s) as i32,
            h: (1.0 * s).max(1.0) as i32,
        },
        0.0,
        [255, 255, 255, 28],
    );

    // Weather row
    draw_weather_icon(
        dst,
        stride,
        cw,
        ch,
        pad_x + 22.0 * s,
        r.y as f32 + 146.0 * s,
        s,
        weather.icon,
    );
    let temp_str = if weather.loaded {
        format!("{:.0}°C", weather.temp_c.round())
    } else {
        "--°C".to_string()
    };
    let temp_x = pad_x + 56.0 * s;
    fonts.draw_text(
        dst,
        stride,
        cw,
        ch,
        &temp_str,
        temp_x,
        r.y as f32 + 157.0 * s,
        34.0 * s,
        FontWeight::Bold,
        COL_TEXT_PRIMARY,
    );
    let temp_w = fonts.measure_width(&temp_str, 34.0 * s, FontWeight::Bold);
    let meta_x = temp_x + temp_w + 14.0 * s;
    fonts.draw_text(
        dst,
        stride,
        cw,
        ch,
        &weather.condition_ko,
        meta_x,
        r.y as f32 + 142.0 * s,
        15.0 * s,
        FontWeight::Bold,
        COL_TEXT_PRIMARY,
    );
    let sub_w = if weather.loaded {
        format!(
            "체감 {:.0}° 습도 {}%",
            weather.apparent_c.round(),
            weather.humidity_pct
        )
    } else {
        "Open-Meteo 대기".to_string()
    };
    fonts.draw_text(
        dst,
        stride,
        cw,
        ch,
        &sub_w,
        meta_x,
        r.y as f32 + 162.0 * s,
        10.5 * s,
        FontWeight::Regular,
        COL_TEXT_SECONDARY,
    );

    // Region + hi/lo + air quality on right
    fonts.draw_text_right(
        dst,
        stride,
        cw,
        ch,
        &weather.display_name,
        right_x,
        r.y as f32 + 142.0 * s,
        13.5 * s,
        FontWeight::Bold,
        rgba(COL_SKY, 255),
    );
    let aqi_col = match weather.air_level {
        AirLevel::Good => COL_JADE,
        AirLevel::Moderate => COL_SKY,
        AirLevel::Bad => COL_AMBER,
        AirLevel::VeryBad => COL_CORAL,
        AirLevel::Unknown => [0x8E, 0xA4, 0xBC],
    };
    let aqi_w = fonts.measure_width(&weather.air_grade_ko, 10.5 * s, FontWeight::Bold);
    fonts.draw_text_right(
        dst,
        stride,
        cw,
        ch,
        &weather.air_grade_ko,
        right_x,
        r.y as f32 + 162.0 * s,
        10.5 * s,
        FontWeight::Bold,
        rgba(aqi_col, 255),
    );
    if weather.loaded {
        let hilo = format!(
            "▲{:.0}°▼{:.0}° ",
            weather.today_max_c.round(),
            weather.today_min_c.round()
        );
        fonts.draw_text_right(
            dst,
            stride,
            cw,
            ch,
            &hilo,
            right_x - aqi_w,
            r.y as f32 + 162.0 * s,
            10.5 * s,
            FontWeight::Regular,
            COL_TEXT_SECONDARY,
        );
    }

    // 3 forecast chips at bottom
    let chip_gap = 8.0 * s;
    let total_w = r.w as f32 - 40.0 * s;
    let chip_w = (total_w - chip_gap * 2.0) / 3.0;
    let chip_h = 34.0 * s;
    let chip_y = (r.y + r.h) as f32 - 18.0 * s - chip_h;
    let chips = [
        (
            weather.upcoming[0].0.as_str(),
            if weather.loaded {
                format!("{:.0}°C", weather.upcoming[0].1.round())
            } else {
                "--°C".to_string()
            },
        ),
        (
            weather.upcoming[1].0.as_str(),
            if weather.loaded {
                format!("{:.0}°C", weather.upcoming[1].1.round())
            } else {
                "--°C".to_string()
            },
        ),
        (
            "내일",
            if weather.loaded {
                format!(
                    "{:.0}°/{:.0}°",
                    weather.tomorrow_max_c.round(),
                    weather.tomorrow_min_c.round()
                )
            } else {
                "--°/--°".to_string()
            },
        ),
    ];
    for (i, (label, val)) in chips.iter().enumerate() {
        let cx = pad_x + i as f32 * (chip_w + chip_gap);
        let crect = Rect {
            x: cx.round() as i32,
            y: chip_y.round() as i32,
            w: chip_w.round() as i32,
            h: chip_h.round() as i32,
        };
        fill_round_rect_bordered(
            dst,
            stride,
            cw,
            ch,
            crect,
            7.0 * s,
            [255, 255, 255, 16],
            [255, 255, 255, 10],
            [255, 255, 255, 28],
            1.0 * s,
        );
        let by = chip_y + 21.5 * s;
        fonts.draw_text(
            dst,
            stride,
            cw,
            ch,
            label,
            cx + 10.0 * s,
            by,
            11.5 * s,
            FontWeight::Regular,
            COL_TEXT_SECONDARY,
        );
        fonts.draw_text_right(
            dst,
            stride,
            cw,
            ch,
            val,
            cx + chip_w - 10.0 * s,
            by,
            12.5 * s,
            FontWeight::Bold,
            COL_TEXT_PRIMARY,
        );
    }
}

pub fn draw_system_card(
    dst: &mut [u8],
    bg: &BackgroundCache,
    layout: &Layout,
    fonts: &mut FontEngine,
    sys: &SystemSnapshot,
    theme: GlassTheme,
) {
    let r = layout.system;
    let s = layout.s;
    let (cw, ch, stride) = (bg.width, bg.height, bg.stride);
    draw_glass_card(
        dst,
        bg,
        r,
        14.0 * s,
        [10, 14, 21, theme.panel_alpha],
        [255, 255, 255, 56],
        1.0 * s,
    );

    let pad_x = r.x as f32 + 20.0 * s;
    let right_x = (r.x + r.w) as f32 - 20.0 * s;

    // Header
    fill_round_rect(
        dst,
        stride,
        cw,
        ch,
        Rect {
            x: pad_x as i32,
            y: (r.y as f32 + 20.0 * s) as i32,
            w: (7.0 * s) as i32,
            h: (7.0 * s) as i32,
        },
        2.0 * s,
        rgba(COL_SKY, 255),
    );
    let hdr = format!("SYSTEM · {}", sys.model_label);
    fonts.draw_text(
        dst,
        stride,
        cw,
        ch,
        &hdr,
        pad_x + 14.0 * s,
        r.y as f32 + 28.0 * s,
        12.0 * s,
        FontWeight::Bold,
        COL_TEXT_SECONDARY,
    );
    let status_text = if sys.cpu_total_pct >= 85.0 || sys.mem_pct >= 90.0 {
        ("HIGH", COL_CORAL)
    } else if sys.cpu_total_pct >= 60.0 || sys.mem_pct >= 80.0 {
        ("BUSY", COL_AMBER)
    } else {
        ("NOMINAL", COL_JADE)
    };
    let badge = Rect {
        x: (right_x - 68.0 * s) as i32,
        y: (r.y as f32 + 13.0 * s) as i32,
        w: (68.0 * s) as i32,
        h: (21.0 * s) as i32,
    };
    fill_round_rect_bordered(
        dst,
        stride,
        cw,
        ch,
        badge,
        5.0 * s,
        rgba(status_text.1, 36),
        rgba(status_text.1, 24),
        rgba(status_text.1, 110),
        1.0 * s,
    );
    fonts.draw_text_centered(
        dst,
        stride,
        cw,
        ch,
        status_text.0,
        badge.x as f32 + badge.w as f32 * 0.5,
        badge.y as f32 + 14.5 * s,
        10.5 * s,
        FontWeight::Bold,
        rgba(status_text.1, 255),
    );

    // CPU row
    let cpu_lbl_y = r.y as f32 + 64.0 * s;
    fonts.draw_text(
        dst,
        stride,
        cw,
        ch,
        "CPU",
        pad_x,
        cpu_lbl_y,
        12.5 * s,
        FontWeight::Bold,
        COL_TEXT_SECONDARY,
    );
    let cpu_val = format!("{:.0}%", sys.cpu_total_pct.round());
    fonts.draw_text(
        dst,
        stride,
        cw,
        ch,
        &cpu_val,
        pad_x + 32.0 * s,
        cpu_lbl_y + 2.0 * s,
        24.0 * s,
        FontWeight::Bold,
        rgba(COL_SKY, 255),
    );
    let total_cores = sys.p_cores + sys.e_cores;
    let load_txt = format!(
        "Load {:.2} · {}C ({}P+{}E)",
        sys.load_1m, total_cores, sys.p_cores, sys.e_cores
    );
    fonts.draw_text_right(
        dst,
        stride,
        cw,
        ch,
        &load_txt,
        right_x,
        cpu_lbl_y,
        11.0 * s,
        FontWeight::Regular,
        COL_TEXT_SECONDARY,
    );

    // Sparkline + per-core bars
    let graph_y = r.y as f32 + 76.0 * s;
    let graph_h = 36.0 * s;
    let spark_w = 278.0 * s;
    let spark_rect = Rect {
        x: pad_x as i32,
        y: graph_y as i32,
        w: spark_w as i32,
        h: graph_h as i32,
    };
    fill_round_rect_bordered(
        dst,
        stride,
        cw,
        ch,
        spark_rect,
        6.0 * s,
        [255, 255, 255, 10],
        [255, 255, 255, 5],
        [255, 255, 255, 20],
        1.0 * s,
    );
    if sys.cpu_history.len() >= 2 {
        let n = sys.cpu_history.len();
        let step_x = (spark_w - 8.0 * s) / (n - 1) as f32;
        let base_y = graph_y + graph_h - 4.0 * s;
        let usable_h = graph_h - 10.0 * s;
        let mut pts = Vec::with_capacity(n);
        for (i, &val) in sys.cpu_history.iter().enumerate() {
            let px = pad_x + 4.0 * s + i as f32 * step_x;
            let py = base_y - (val.clamp(0.0, 100.0) / 100.0) * usable_h;
            pts.push((px, py));
        }
        // Subtle gradient area under sparkline
        for seg in pts.windows(2) {
            let (x0, y0) = seg[0];
            let (x1, y1) = seg[1];
            let ix0 = x0.round() as i32;
            let ix1 = x1.round() as i32;
            for ix in ix0..ix1.min(cw as i32) {
                let frac = (ix - ix0) as f32 / (ix1 - ix0).max(1) as f32;
                let top_y = (y0 + (y1 - y0) * frac).round() as i32;
                let bot_y = (graph_y + graph_h - 2.0 * s).round() as i32;
                for iy in top_y.max(0)..bot_y.min(ch as i32) {
                    let vfrac = (iy - top_y) as f32 / (bot_y - top_y).max(1) as f32;
                    let a = ((1.0 - vfrac) * 68.0) as u8;
                    if a > 0 {
                        blend_px(
                            &mut dst[iy as usize * stride + ix as usize * 4
                                ..iy as usize * stride + ix as usize * 4 + 4],
                            COL_SKY[0],
                            COL_SKY[1],
                            COL_SKY[2],
                            a,
                        );
                    }
                }
            }
        }
        for seg in pts.windows(2) {
            draw_line(
                dst,
                stride,
                cw,
                ch,
                seg[0].0,
                seg[0].1,
                seg[1].0,
                seg[1].1,
                2.0 * s,
                rgba(COL_SKY, 245),
            );
        }
    }

    // Per-core mini bar chart
    let cores_x = pad_x + spark_w + 10.0 * s;
    let cores_w = right_x - cores_x;
    let cores_rect = Rect {
        x: cores_x as i32,
        y: graph_y as i32,
        w: cores_w as i32,
        h: graph_h as i32,
    };
    fill_round_rect_bordered(
        dst,
        stride,
        cw,
        ch,
        cores_rect,
        6.0 * s,
        [255, 255, 255, 10],
        [255, 255, 255, 5],
        [255, 255, 255, 20],
        1.0 * s,
    );
    let core_count = sys.core_pcts.len().max(1);
    let c_pad = 6.0 * s;
    let c_gap = 3.0 * s;
    let bar_w = ((cores_w - c_pad * 2.0 - c_gap * (core_count - 1) as f32) / core_count as f32)
        .max(2.0 * s);
    let max_bh = graph_h - 10.0 * s;
    for (i, &pct) in sys.core_pcts.iter().enumerate() {
        let bh = ((pct.clamp(0.0, 100.0) / 100.0) * max_bh).max(3.0 * s);
        let bx = cores_x + c_pad + i as f32 * (bar_w + c_gap);
        let by = graph_y + graph_h - 5.0 * s - bh;
        let col = if i < sys.p_cores as usize {
            COL_SKY
        } else {
            COL_JADE
        };
        fill_round_rect(
            dst,
            stride,
            cw,
            ch,
            Rect {
                x: bx.round() as i32,
                y: by.round() as i32,
                w: bar_w.round() as i32,
                h: bh.round() as i32,
            },
            2.0 * s,
            rgba(col, 235),
        );
    }

    // Memory section
    let mem_lbl_y = r.y as f32 + 144.0 * s;
    fonts.draw_text(
        dst,
        stride,
        cw,
        ch,
        "MEM",
        pad_x,
        mem_lbl_y,
        12.5 * s,
        FontWeight::Bold,
        COL_TEXT_SECONDARY,
    );
    let mem_pct_s = format!("{:.0}%", sys.mem_pct.round());
    fonts.draw_text(
        dst,
        stride,
        cw,
        ch,
        &mem_pct_s,
        pad_x + 32.0 * s,
        mem_lbl_y + 2.0 * s,
        24.0 * s,
        FontWeight::Bold,
        rgba(COL_AMBER, 255),
    );
    let mem_gb = format!("{:.1} / {:.1} GB", sys.mem_used_gb, sys.mem_total_gb);
    fonts.draw_text_right(
        dst,
        stride,
        cw,
        ch,
        &mem_gb,
        right_x,
        mem_lbl_y,
        11.5 * s,
        FontWeight::Regular,
        COL_TEXT_SECONDARY,
    );

    // Segmented memory bar
    let mbar_y = (r.y as f32 + 154.0 * s) as i32;
    let mbar_h = (9.0 * s) as i32;
    let mbar_w = (right_x - pad_x) as i32;
    let mbar = Rect {
        x: pad_x as i32,
        y: mbar_y,
        w: mbar_w,
        h: mbar_h,
    };
    fill_round_rect(dst, stride, cw, ch, mbar, mbar_h as f32 * 0.5, [255, 255, 255, 24]);
    let tot = sys.mem_total_gb.max(0.1);
    let act_w = ((sys.mem_active_gb / tot) * mbar_w as f64).round() as i32;
    let wir_w = ((sys.mem_wired_gb / tot) * mbar_w as f64).round() as i32;
    let cmp_w = ((sys.mem_compressed_gb / tot) * mbar_w as f64).round() as i32;
    let mut mx = pad_x as i32;
    for (seg_w, col) in [(act_w, COL_SKY), (wir_w, COL_AMBER), (cmp_w, COL_VIOLET)] {
        if seg_w > 1 && mx < pad_x as i32 + mbar_w {
            let w_clamped = seg_w.min(pad_x as i32 + mbar_w - mx);
            fill_round_rect(
                dst,
                stride,
                cw,
                ch,
                Rect {
                    x: mx,
                    y: mbar_y,
                    w: w_clamped,
                    h: mbar_h,
                },
                3.0 * s,
                rgba(col, 240),
            );
            mx += w_clamped + (1.0 * s) as i32;
        }
    }

    // Memory legend row
    let leg_y = r.y as f32 + 181.0 * s;
    let legend = [
        ("Act", sys.mem_active_gb, Some(COL_SKY)),
        ("Wir", sys.mem_wired_gb, Some(COL_AMBER)),
        ("Cmp", sys.mem_compressed_gb, Some(COL_VIOLET)),
        ("Free", sys.mem_free_gb, None),
    ];
    let step_l = (right_x - pad_x) / 4.0;
    for (i, (k, v, dot)) in legend.iter().enumerate() {
        let lx = pad_x + i as f32 * step_l;
        let text_x = if let Some(rgb) = dot {
            fill_round_rect(
                dst,
                stride,
                cw,
                ch,
                Rect {
                    x: lx as i32,
                    y: (leg_y - 7.0 * s) as i32,
                    w: (6.0 * s) as i32,
                    h: (6.0 * s) as i32,
                },
                1.5 * s,
                rgba(*rgb, 255),
            );
            lx + 10.0 * s
        } else {
            lx
        };
        let txt = format!("{k} {v:.1}G");
        fonts.draw_text(
            dst,
            stride,
            cw,
            ch,
            &txt,
            text_x,
            leg_y,
            10.5 * s,
            FontWeight::Regular,
            COL_TEXT_SECONDARY,
        );
    }

    // Bottom 3 mini tiles: GPU / DISK SSD / NET I/O
    let tile_gap = 8.0 * s;
    let tile_w = (right_x - pad_x - tile_gap * 2.0) / 3.0;
    let tile_h = 54.0 * s;
    let tile_y = (r.y + r.h) as f32 - 16.0 * s - tile_h;
    let gpu_label = match sys.gpu_cores {
        Some(c) => format!("GPU ({c}C)"),
        None => "GPU".to_string(),
    };
    let gpu_val = match sys.gpu_pct {
        Some(p) => format!("{p}%"),
        None => "-".to_string(),
    };
    let disk_val = format!("{}% · {:.0}G", sys.disk_used_pct, sys.disk_free_gb);
    let net_val = format!("↓{:.1} ↑{:.1}M/s", sys.net_rx_mbps, sys.net_tx_mbps);
    let tiles = [
        (gpu_label.as_str(), gpu_val.as_str()),
        ("DISK SSD", disk_val.as_str()),
        ("NET I/O", net_val.as_str()),
    ];
    for (i, (k, v)) in tiles.iter().enumerate() {
        let tx = pad_x + i as f32 * (tile_w + tile_gap);
        fill_round_rect_bordered(
            dst,
            stride,
            cw,
            ch,
            Rect {
                x: tx.round() as i32,
                y: tile_y.round() as i32,
                w: tile_w.round() as i32,
                h: tile_h.round() as i32,
            },
            7.0 * s,
            [255, 255, 255, 16],
            [255, 255, 255, 8],
            [255, 255, 255, 26],
            1.0 * s,
        );
        fonts.draw_text(
            dst,
            stride,
            cw,
            ch,
            k,
            tx + 10.0 * s,
            tile_y + 20.0 * s,
            10.5 * s,
            FontWeight::Regular,
            COL_TEXT_MUTED,
        );
        fonts.draw_text_clamped(
            dst,
            stride,
            cw,
            ch,
            v,
            tx + 10.0 * s,
            tile_y + 41.0 * s,
            13.5 * s,
            10.5 * s,
            tile_w - 16.0 * s,
            FontWeight::Bold,
            COL_TEXT_PRIMARY,
        );
    }
}

pub fn draw_antigravity_card(
    dst: &mut [u8],
    bg: &BackgroundCache,
    layout: &Layout,
    fonts: &mut FontEngine,
    usage: &AntigravityUsage,
    theme: GlassTheme,
) {
    let r = layout.usage_ag;
    let s = layout.s;
    let (cw, ch, stride) = (bg.width, bg.height, bg.stride);
    draw_glass_card(
        dst,
        bg,
        r,
        14.0 * s,
        [10, 14, 21, theme.panel_alpha],
        [255, 255, 255, 56],
        1.0 * s,
    );

    let pad_x = r.x as f32 + 16.0 * s;
    let right_x = (r.x + r.w) as f32 - 16.0 * s;
    let bar_w = right_x - pad_x;

    // Header
    fonts.draw_text(
        dst,
        stride,
        cw,
        ch,
        "Δ ANTIGRAVITY",
        pad_x,
        r.y as f32 + 28.0 * s,
        12.5 * s,
        FontWeight::Bold,
        COL_TEXT_PRIMARY,
    );
    let badge = Rect {
        x: (right_x - 74.0 * s) as i32,
        y: (r.y as f32 + 13.0 * s) as i32,
        w: (74.0 * s) as i32,
        h: (21.0 * s) as i32,
    };
    fill_round_rect_bordered(
        dst,
        stride,
        cw,
        ch,
        badge,
        5.0 * s,
        rgba(COL_SKY, 32),
        rgba(COL_SKY, 20),
        rgba(COL_SKY, 110),
        1.0 * s,
    );
    fonts.draw_text_centered(
        dst,
        stride,
        cw,
        ch,
        "REMAINING",
        badge.x as f32 + badge.w as f32 * 0.5,
        badge.y as f32 + 14.5 * s,
        9.8 * s,
        FontWeight::Bold,
        rgba(COL_SKY, 255),
    );

    if usage.groups.is_empty() {
        let msg = usage.error.as_deref().unwrap_or("데이터 없음");
        fonts.draw_text_centered(
            dst,
            stride,
            cw,
            ch,
            msg,
            r.x as f32 + r.w as f32 * 0.5,
            r.y as f32 + r.h as f32 * 0.5,
            12.5 * s,
            FontWeight::Regular,
            COL_TEXT_SECONDARY,
        );
    } else {
        let mut gy = r.y as f32 + 64.0 * s;
        for (gi, grp) in usage.groups.iter().take(2).enumerate() {
            if gi == 1 {
                fill_round_rect(
                    dst,
                    stride,
                    cw,
                    ch,
                    Rect {
                        x: pad_x as i32,
                        y: (gy - 22.0 * s) as i32,
                        w: bar_w as i32,
                        h: (1.0 * s).max(1.0) as i32,
                    },
                    0.0,
                    [255, 255, 255, 24],
                );
            }
            fonts.draw_text(
                dst,
                stride,
                cw,
                ch,
                &grp.name,
                pad_x,
                gy,
                10.5 * s,
                FontWeight::Bold,
                COL_TEXT_MUTED,
            );
            fonts.draw_text_right(
                dst,
                stride,
                cw,
                ch,
                "Remaining",
                right_x,
                gy,
                10.0 * s,
                FontWeight::Regular,
                COL_TEXT_MUTED,
            );

            let (c5, cw_) = if gi == 0 {
                (COL_SKY, COL_JADE)
            } else {
                (COL_VIOLET, COL_VIOLET)
            };

            let rows = [("5h Limit", grp.five_hour.as_ref(), c5), ("Weekly", grp.weekly.as_ref(), cw_)];
            let mut ry = gy + 21.0 * s;
            for (lbl, bucket_opt, col) in rows {
                fonts.draw_text(
                    dst,
                    stride,
                    cw,
                    ch,
                    lbl,
                    pad_x,
                    ry,
                    11.5 * s,
                    FontWeight::Regular,
                    COL_TEXT_PRIMARY,
                );
                let (pct, rst) = match bucket_opt {
                    Some(b) => (b.remaining_pct, b.reset_label.as_str()),
                    None => (0, "-"),
                };
                let rst_w = fonts.measure_width(rst, 10.0 * s, FontWeight::Regular);
                fonts.draw_text_right(
                    dst,
                    stride,
                    cw,
                    ch,
                    rst,
                    right_x,
                    ry,
                    10.0 * s,
                    FontWeight::Regular,
                    COL_TEXT_MUTED,
                );
                let pct_s = format!("{pct}%");
                fonts.draw_text_right(
                    dst,
                    stride,
                    cw,
                    ch,
                    &pct_s,
                    right_x - rst_w - 6.0 * s,
                    ry,
                    13.0 * s,
                    FontWeight::Bold,
                    rgba(col, 255),
                );
                draw_progress_bar(
                    dst,
                    stride,
                    cw,
                    ch,
                    Rect {
                        x: pad_x as i32,
                        y: (ry + 6.0 * s) as i32,
                        w: bar_w as i32,
                        h: (7.5 * s) as i32,
                    },
                    f32::from(pct),
                    col,
                );
                ry += 38.0 * s;
            }
            gy += 116.0 * s;
        }
    }

    // Footer status line
    let foot_y = (r.y + r.h) as f32 - 14.0 * s;
    let dot_col = if usage.stale || usage.error.is_some() {
        COL_AMBER
    } else {
        COL_JADE
    };
    fill_circle(
        dst,
        stride,
        cw,
        ch,
        pad_x + 3.5 * s,
        foot_y - 3.5 * s,
        3.0 * s,
        rgba(dot_col, 255),
    );
    fonts.draw_text(
        dst,
        stride,
        cw,
        ch,
        &usage.source_label,
        pad_x + 11.0 * s,
        foot_y,
        10.0 * s,
        FontWeight::Regular,
        COL_TEXT_MUTED,
    );
    fonts.draw_text_right(
        dst,
        stride,
        cw,
        ch,
        if usage.stale { "stale" } else { "60s" },
        right_x,
        foot_y,
        10.0 * s,
        FontWeight::Regular,
        COL_TEXT_MUTED,
    );
}

pub fn draw_grokbuild_card(
    dst: &mut [u8],
    bg: &BackgroundCache,
    layout: &Layout,
    fonts: &mut FontEngine,
    usage: &GrokUsage,
    theme: GlassTheme,
) {
    let r = layout.usage_grok;
    let s = layout.s;
    let (cw, ch, stride) = (bg.width, bg.height, bg.stride);
    draw_glass_card(
        dst,
        bg,
        r,
        14.0 * s,
        [10, 14, 21, theme.panel_alpha],
        [255, 255, 255, 56],
        1.0 * s,
    );

    let pad_x = r.x as f32 + 16.0 * s;
    let right_x = (r.x + r.w) as f32 - 16.0 * s;
    let bar_w = right_x - pad_x;

    // Header
    fonts.draw_text(
        dst,
        stride,
        cw,
        ch,
        "GROKBUILD",
        pad_x,
        r.y as f32 + 28.0 * s,
        12.5 * s,
        FontWeight::Bold,
        COL_TEXT_PRIMARY,
    );
    let plan_up = usage.plan.to_ascii_uppercase();
    let badge_w = (fonts.measure_width(&plan_up, 9.8 * s, FontWeight::Bold) + 18.0 * s).max(44.0 * s);
    let badge = Rect {
        x: (right_x - badge_w) as i32,
        y: (r.y as f32 + 13.0 * s) as i32,
        w: badge_w as i32,
        h: (21.0 * s) as i32,
    };
    fill_round_rect_bordered(
        dst,
        stride,
        cw,
        ch,
        badge,
        5.0 * s,
        rgba(COL_VIOLET, 38),
        rgba(COL_VIOLET, 24),
        rgba(COL_VIOLET, 120),
        1.0 * s,
    );
    fonts.draw_text_centered(
        dst,
        stride,
        cw,
        ch,
        &plan_up,
        badge.x as f32 + badge.w as f32 * 0.5,
        badge.y as f32 + 14.5 * s,
        9.8 * s,
        FontWeight::Bold,
        rgba(COL_VIOLET, 255),
    );

    if usage.error.is_some() && usage.resets_at_local == "-" {
        let msg = usage.error.as_deref().unwrap_or("데이터 없음");
        fonts.draw_text_centered(
            dst,
            stride,
            cw,
            ch,
            msg,
            r.x as f32 + r.w as f32 * 0.5,
            r.y as f32 + r.h as f32 * 0.5,
            12.5 * s,
            FontWeight::Regular,
            COL_TEXT_SECONDARY,
        );
    } else {
        // Monthly used / left row
        let row_y = r.y as f32 + 66.0 * s;
        fonts.draw_text(
            dst,
            stride,
            cw,
            ch,
            &usage.period,
            pad_x,
            row_y,
            12.0 * s,
            FontWeight::Regular,
            COL_TEXT_PRIMARY,
        );
        let left_s = format!(" used · {:.0}% left", usage.left_percent.round());
        let left_w = fonts.measure_width(&left_s, 10.5 * s, FontWeight::Regular);
        fonts.draw_text_right(
            dst,
            stride,
            cw,
            ch,
            &left_s,
            right_x,
            row_y,
            10.5 * s,
            FontWeight::Regular,
            COL_TEXT_MUTED,
        );
        let used_s = format!("{:.0}%", usage.used_percent.round());
        fonts.draw_text_right(
            dst,
            stride,
            cw,
            ch,
            &used_s,
            right_x - left_w,
            row_y,
            13.5 * s,
            FontWeight::Bold,
            rgba(COL_VIOLET, 255),
        );
        draw_progress_bar(
            dst,
            stride,
            cw,
            ch,
            Rect {
                x: pad_x as i32,
                y: (row_y + 8.0 * s) as i32,
                w: bar_w as i32,
                h: (8.5 * s) as i32,
            },
            usage.used_percent as f32,
            COL_VIOLET,
        );

        // Two info tiles
        let tile_gap = 8.0 * s;
        let tile_w = (bar_w - tile_gap) * 0.5;
        let tile_h = 62.0 * s;
        let tile_y = r.y as f32 + 106.0 * s;
        let payg_val = if usage.pay_as_you_go_on { "ON" } else { "OFF" };
        let tiles = [
            (
                "NEXT RESET",
                usage.resets_at_local.as_str(),
                usage.resets_countdown.as_str(),
                COL_TEXT_PRIMARY,
            ),
            (
                "PAY-AS-YOU-GO",
                payg_val,
                usage.period.as_str(),
                if usage.pay_as_you_go_on {
                    rgba(COL_JADE, 255)
                } else {
                    COL_TEXT_PRIMARY
                },
            ),
        ];
        for (i, (k, v, sub, vcol)) in tiles.iter().enumerate() {
            let tx = pad_x + i as f32 * (tile_w + tile_gap);
            fill_round_rect_bordered(
                dst,
                stride,
                cw,
                ch,
                Rect {
                    x: tx.round() as i32,
                    y: tile_y.round() as i32,
                    w: tile_w.round() as i32,
                    h: tile_h.round() as i32,
                },
                7.0 * s,
                [255, 255, 255, 16],
                [255, 255, 255, 8],
                [255, 255, 255, 26],
                1.0 * s,
            );
            fonts.draw_text(
                dst,
                stride,
                cw,
                ch,
                k,
                tx + 10.0 * s,
                tile_y + 18.0 * s,
                9.5 * s,
                FontWeight::Regular,
                COL_TEXT_MUTED,
            );
            fonts.draw_text_clamped(
                dst,
                stride,
                cw,
                ch,
                v,
                tx + 10.0 * s,
                tile_y + 38.0 * s,
                14.0 * s,
                10.5 * s,
                tile_w - 16.0 * s,
                FontWeight::Bold,
                *vcol,
            );
            if !sub.is_empty() {
                fonts.draw_text(
                    dst,
                    stride,
                    cw,
                    ch,
                    sub,
                    tx + 10.0 * s,
                    tile_y + 53.0 * s,
                    9.8 * s,
                    FontWeight::Regular,
                    COL_TEXT_MUTED,
                );
            }
        }
    }

    // Footer status line
    let foot_y = (r.y + r.h) as f32 - 14.0 * s;
    let dot_col = if usage.stale || usage.error.is_some() {
        COL_AMBER
    } else {
        COL_JADE
    };
    fill_circle(
        dst,
        stride,
        cw,
        ch,
        pad_x + 3.5 * s,
        foot_y - 3.5 * s,
        3.0 * s,
        rgba(dot_col, 255),
    );
    fonts.draw_text(
        dst,
        stride,
        cw,
        ch,
        &usage.source_label,
        pad_x + 11.0 * s,
        foot_y,
        10.0 * s,
        FontWeight::Regular,
        COL_TEXT_MUTED,
    );
    fonts.draw_text_right(
        dst,
        stride,
        cw,
        ch,
        if usage.stale { "stale" } else { "60s" },
        right_x,
        foot_y,
        10.0 * s,
        FontWeight::Regular,
        COL_TEXT_MUTED,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_macro_card(
    dst: &mut [u8],
    bg: &BackgroundCache,
    layout: &Layout,
    fonts: &mut FontEngine,
    tabs: &[MacroTab],
    active_tab_idx: usize,
    pressed_btn: Option<usize>,
    flash_btn: Option<usize>,
    theme: GlassTheme,
) {
    let r = layout.macro_card;
    let s = layout.s;
    let (cw, ch, stride) = (bg.width, bg.height, bg.stride);
    draw_glass_card(
        dst,
        bg,
        r,
        14.0 * s,
        [10, 14, 21, theme.macro_panel_alpha],
        [255, 255, 255, 56],
        1.0 * s,
    );

    // Tabs bar
    for (idx, (tab, trect)) in tabs.iter().zip(layout.tabs.iter()).enumerate() {
        let active = idx == active_tab_idx;
        let accent = parse_hex_rgb(&tab.accent);
        if active {
            fill_round_rect_bordered(
                dst,
                stride,
                cw,
                ch,
                *trect,
                9.0 * s,
                rgba(accent, 64),
                rgba(accent, 30),
                rgba(accent, 195),
                1.3 * s,
            );
            // Glowing bottom underline indicator
            let uw = (trect.w as f32 * 0.64).round() as i32;
            let ux = trect.x + (trect.w - uw) / 2;
            let uh = (3.0 * s).max(2.0) as i32;
            fill_round_rect(
                dst,
                stride,
                cw,
                ch,
                Rect {
                    x: ux,
                    y: trect.y + trect.h - uh,
                    w: uw,
                    h: uh,
                },
                uh as f32 * 0.5,
                rgba(accent, 255),
            );
        } else {
            fill_round_rect_bordered(
                dst,
                stride,
                cw,
                ch,
                *trect,
                9.0 * s,
                [255, 255, 255, 16],
                [255, 255, 255, 10],
                [255, 255, 255, 28],
                1.0 * s,
            );
        }

        let lw = fonts.measure_width(&tab.label, 12.5 * s, FontWeight::Bold);
        let dot_r = 3.2 * s;
        let gap = 7.0 * s;
        let start_x = trect.x as f32 + (trect.w as f32 - (dot_r * 2.0 + gap + lw)) * 0.5;
        let cy = trect.y as f32 + trect.h as f32 * 0.5;
        fill_circle(
            dst,
            stride,
            cw,
            ch,
            start_x + dot_r,
            cy,
            dot_r,
            rgba(accent, 255),
        );
        fonts.draw_text(
            dst,
            stride,
            cw,
            ch,
            &tab.label,
            start_x + dot_r * 2.0 + gap,
            cy + 4.5 * s,
            12.5 * s,
            FontWeight::Bold,
            if active {
                [255, 255, 255, 255]
            } else {
                COL_TEXT_SECONDARY
            },
        );
    }

    // 4×5 badge-free macro button grid
    let Some(active_tab) = tabs.get(active_tab_idx) else {
        return;
    };
    for (idx, brect) in layout.buttons.iter().enumerate() {
        let Some(btn) = active_tab.buttons.get(idx) else {
            break;
        };
        let accent = parse_hex_rgb(&btn.accent);
        let is_pressed = pressed_btn == Some(idx);
        let is_flashing = flash_btn == Some(idx);

        let (top_col, bot_col, border_col) = if is_pressed {
            (rgba(accent, 95), rgba(accent, 55), rgba(accent, 245))
        } else if is_flashing {
            (rgba(accent, 78), rgba(accent, 38), rgba(accent, 230))
        } else if btn.featured {
            (
                [30, 44, 66, theme.featured_top_alpha],
                [16, 26, 40, theme.featured_bot_alpha],
                [255, 255, 255, 76],
            )
        } else {
            (
                [22, 32, 46, theme.btn_top_alpha],
                [12, 18, 28, theme.btn_bot_alpha],
                [255, 255, 255, 52],
            )
        };

        fill_round_rect_bordered(
            dst,
            stride,
            cw,
            ch,
            *brect,
            9.0 * s,
            top_col,
            bot_col,
            border_col,
            1.1 * s,
        );

        // Left vertical accent stripe clipped strictly to the button's rounded-rect SDF.
        let stripe_w = 4.5 * s;
        let b_hw = brect.w as f32 * 0.5;
        let b_hh = brect.h as f32 * 0.5;
        let b_cx = brect.x as f32 + b_hw;
        let b_cy = brect.y as f32 + b_hh;
        let b_rad = 9.0 * s;
        let x0 = brect.x.clamp(0, cw as i32) as usize;
        let x1 = (brect.x as f32 + stripe_w + 1.5).ceil().clamp(x0 as f32, cw as f32) as usize;
        let y0 = brect.y.clamp(0, ch as i32) as usize;
        let y1 = (brect.y + brect.h).clamp(y0 as i32, ch as i32) as usize;
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            let row_off = y * stride;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let dist = round_rect_sdf(px, py, b_cx, b_cy, b_hw, b_hh, b_rad);
                if dist > 0.75 {
                    continue;
                }
                let outer_cov = (0.5 - dist).clamp(0.0, 1.0);
                let inner_cov = (brect.x as f32 + stripe_w - px).clamp(0.0, 1.0);
                let a = (outer_cov * inner_cov * 245.0).round() as u8;
                if a > 0 {
                    blend_px(
                        &mut dst[row_off + x * 4..row_off + x * 4 + 4],
                        accent[0],
                        accent[1],
                        accent[2],
                        a,
                    );
                }
            }
        }

        let tx = brect.x as f32 + 15.0 * s;
        let max_tw = brect.w as f32 - 26.0 * s;
        let cmd_y = brect.y as f32 + brect.h as f32 * 0.48;
        let sub_y = brect.y as f32 + brect.h as f32 * 0.75;

        fonts.draw_text_clamped(
            dst,
            stride,
            cw,
            ch,
            &btn.label,
            tx,
            cmd_y,
            21.0 * s,
            13.5 * s,
            max_tw,
            FontWeight::Bold,
            [248, 250, 253, 255],
        );
        if !btn.subtitle.is_empty() {
            fonts.draw_text_clamped(
                dst,
                stride,
                cw,
                ch,
                &btn.subtitle,
                tx,
                sub_y,
                11.5 * s,
                9.5 * s,
                max_tw,
                FontWeight::Regular,
                COL_TEXT_SECONDARY,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_touch_ripple(
    dst: &mut [u8],
    stride: usize,
    cw: usize,
    ch: usize,
    cx: i32,
    cy: i32,
    age_sec: f64,
    s: f32,
    color_rgb: [u8; 3],
) {
    let frac = (age_sec / 0.42).clamp(0.0, 1.0) as f32;
    let radius = (10.0 + frac * 54.0) * s;
    let alpha = ((1.0 - frac) * 185.0).round() as u8;
    if alpha > 0 {
        stroke_circle(
            dst,
            stride,
            cw,
            ch,
            cx as f32,
            cy as f32,
            radius,
            2.2 * s,
            rgba(color_rgb, alpha),
        );
    }
}

pub fn bgra_to_rgba_png(buf: &[u8], width: usize, height: usize, path: &Path) -> Result<()> {
    let mut rgba_buf = vec![0u8; width * height * 4];
    for (src, dst) in buf
        .as_chunks::<4>()
        .0
        .iter()
        .zip(rgba_buf.as_chunks_mut::<4>().0.iter_mut())
    {
        *dst = [src[2], src[1], src[0], 255];
    }
    let img = image::RgbaImage::from_raw(width as u32, height as u32, rgba_buf)
        .context("failed to build RGBA image for PNG save")?;
    img.save(path)
        .with_context(|| format!("failed to save PNG {}", path.display()))?;
    Ok(())
}
