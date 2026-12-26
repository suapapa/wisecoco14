/// Minimal pixel-buffer drawing helper (`BGRA8888`) with an embedded 5x7 ASCII bitmap font.
/// Shared by `wisecoco-rust-fb-client` and `wisecoco-gaksi-bar`.
pub struct Canvas<'a> {
    pub buf: &'a mut [u8],
    pub stride: usize,
    pub width: usize,
    pub height: usize,
}

impl Canvas<'_> {
    #[inline]
    pub fn fill_rect(&mut self, x0: i32, y0: i32, rw: i32, rh: i32, bgra: [u8; 4]) {
        let xs = x0.max(0) as usize;
        let ys = y0.max(0) as usize;
        let xe = (x0 + rw).clamp(0, self.width as i32) as usize;
        let ye = (y0 + rh).clamp(0, self.height as i32) as usize;
        if xe <= xs || ye <= ys {
            return;
        }
        for y in ys..ye {
            let row = &mut self.buf[y * self.stride + xs * 4..y * self.stride + xe * 4];
            let (pixels, _) = row.as_chunks_mut::<4>();
            for px in pixels {
                *px = bgra;
            }
        }
    }

    #[inline]
    pub fn stroke_rect(&mut self, x0: i32, y0: i32, rw: i32, rh: i32, t: i32, bgra: [u8; 4]) {
        let t = t.max(1);
        self.fill_rect(x0, y0, rw, t, bgra);
        self.fill_rect(x0, y0 + rh - t, rw, t, bgra);
        self.fill_rect(x0, y0, t, rh, bgra);
        self.fill_rect(x0 + rw - t, y0, t, rh, bgra);
    }

    pub fn draw_text(&mut self, text: &str, start_x: i32, start_y: i32, scale: i32, bgra: [u8; 4]) {
        let scale = scale.max(1);
        let step = 6 * scale;
        for (i, ch) in text.chars().enumerate() {
            let rows = glyph_5x7(ch.to_ascii_uppercase());
            let ox = start_x + (i as i32) * step;
            for (r, bits) in rows.into_iter().enumerate() {
                for c in 0..5 {
                    if (bits & (1 << (4 - c))) != 0 {
                        self.fill_rect(
                            ox + c * scale,
                            start_y + (r as i32) * scale,
                            scale,
                            scale,
                            bgra,
                        );
                    }
                }
            }
        }
    }

    #[allow(dead_code)]
    pub fn draw_text_centered(&mut self, text: &str, cx: i32, cy: i32, scale: i32, bgra: [u8; 4]) {
        let len = text.chars().count() as i32;
        if len == 0 {
            return;
        }
        let scale = scale.max(1);
        let step = 6 * scale;
        let total_w = len * step - scale;
        let gh = 7 * scale;
        self.draw_text(text, cx - total_w / 2, cy - gh / 2, scale, bgra);
    }

    #[inline]
    pub fn draw_circle_outline(
        &mut self,
        cx: i32,
        cy: i32,
        radius: i32,
        thickness: i32,
        bgra: [u8; 4],
    ) {
        let ro = radius + thickness;
        let ri = (radius - thickness).max(0);
        let ri2 = ri * ri;
        let ro2 = ro * ro;
        for y in (cy - ro).max(0)..=(cy + ro).min(self.height as i32 - 1) {
            let dy = y - cy;
            let dy2 = dy * dy;
            let row_off = (y as usize) * self.stride;
            for x in (cx - ro).max(0)..=(cx + ro).min(self.width as i32 - 1) {
                let dx = x - cx;
                let d2 = dx * dx + dy2;
                if d2 >= ri2 && d2 <= ro2 {
                    let off = row_off + (x as usize) * 4;
                    self.buf[off..off + 4].copy_from_slice(&bgra);
                }
            }
        }
    }

    #[allow(dead_code)]
    pub fn blit_bgra(&mut self, dst_x: i32, dst_y: i32, src: &[u8], src_w: usize, src_h: usize) {
        let src_stride = src_w * 4;
        for sy in 0..src_h {
            let dy = dst_y + sy as i32;
            if dy < 0 || dy >= self.height as i32 {
                continue;
            }
            let src_x_start = (-dst_x).max(0) as usize;
            let dst_x_start = dst_x.max(0) as usize;
            let copy_w = src_w
                .saturating_sub(src_x_start)
                .min(self.width.saturating_sub(dst_x_start));
            if copy_w == 0 {
                continue;
            }
            let s_off = sy * src_stride + src_x_start * 4;
            let d_off = (dy as usize) * self.stride + dst_x_start * 4;
            self.buf[d_off..d_off + copy_w * 4].copy_from_slice(&src[s_off..s_off + copy_w * 4]);
        }
    }
}

/// Scales a logical value defined in `3840x1100` physical panel units.
#[inline]
pub fn scale_i32(base_px: f64, scale: f64) -> i32 {
    (base_px * scale).round() as i32
}

/// Parses `--scale=0.5` or `--scale 0.5` cleanly.
pub fn parse_scale_value(raw: &str) -> Result<f64, String> {
    let s: f64 = raw.parse().map_err(|_| format!("invalid --scale value: {raw}"))?;
    if !s.is_finite() || !(0.25..=1.0).contains(&s) {
        return Err(format!("--scale must be between 0.25 and 1.0 (got {s})"));
    }
    Ok(s)
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10011, 0b10101, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000],
        ':' => [0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        '_' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
        '=' => [0b00000, 0b00000, 0b11111, 0b00000, 0b11111, 0b00000, 0b00000],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        '<' => [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010],
        '>' => [0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000],
        '*' => [0b00000, 0b10101, 0b01110, 0b11111, 0b01110, 0b10101, 0b00000],
        '#' => [0b01010, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b01010],
        _ => [0; 7],
    }
}
