use std::path::Path;
use std::sync::Arc;

use gpui_kit::RenderImage;
use image::imageops::FilterType;
use image::{Frame, RgbaImage};
use smallvec::smallvec;

/// Decodes an image and scales it down to fit `max_w x max_h`, converting RGBA to BGRA
/// as required by GPUI's `RenderImage`.
pub fn decode_thumbnail_bgra(path: &Path, max_w: u32, max_h: u32) -> Option<Arc<RenderImage>> {
    let img = image::open(path).ok()?;
    let (src_w, src_h) = (img.width(), img.height());
    if src_w == 0 || src_h == 0 {
        return None;
    }

    // Center-crop to target aspect ratio so panoramic bar wallpapers fill thumbnails cleanly.
    let target_aspect = max_w as f32 / max_h.max(1) as f32;
    let src_aspect = src_w as f32 / src_h as f32;
    let cropped = if (src_aspect - target_aspect).abs() > 0.05 {
        if src_aspect > target_aspect {
            let new_w = ((src_h as f32) * target_aspect).round().clamp(1.0, src_w as f32) as u32;
            let x = (src_w - new_w) / 2;
            img.crop_imm(x, 0, new_w, src_h)
        } else {
            let new_h = ((src_w as f32) / target_aspect).round().clamp(1.0, src_h as f32) as u32;
            let y = (src_h - new_h) / 2;
            img.crop_imm(0, y, src_w, new_h)
        }
    } else {
        img
    };

    let resized = cropped.resize_exact(max_w, max_h, FilterType::Triangle);
    let mut buf: RgbaImage = resized.to_rgba8();
    for pixel in buf.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }

    Some(Arc::new(RenderImage::new(smallvec![Frame::new(buf)])))
}

pub fn decode_grid_thumb(path: &Path) -> Option<Arc<RenderImage>> {
    decode_thumbnail_bgra(path, 280, 80)
}

pub fn decode_preview_banner(path: &Path) -> Option<Arc<RenderImage>> {
    decode_thumbnail_bgra(path, 720, 206)
}
