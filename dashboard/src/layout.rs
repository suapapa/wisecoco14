use crate::ipc::DirtyRect;

/// Logical design canvas size (1× DPR). Native `3840×1100` uses `scale = 2.0`.
pub const LOGICAL_W: f64 = 1920.0;
pub const LOGICAL_H: f64 = 550.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    #[inline]
    pub fn contains(self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }

    #[inline]
    pub fn to_dirty_rect(self) -> DirtyRect {
        DirtyRect {
            x: self.x,
            y: self.y,
            width: self.w,
            height: self.h,
        }
    }

    #[cfg(test)]
    #[inline]
    pub fn intersects(self, other: Self) -> bool {
        self.x < other.x + other.w
            && self.x + self.w > other.x
            && self.y < other.y + other.h
            && self.y + self.h > other.y
    }

    #[inline]
    pub fn clamp_to(self, max_w: i32, max_h: i32) -> Self {
        let x0 = self.x.clamp(0, max_w);
        let y0 = self.y.clamp(0, max_h);
        let x1 = (self.x + self.w).clamp(x0, max_w);
        let y1 = (self.y + self.h).clamp(y0, max_h);
        Self {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Layout {
    /// Scale factor relative to the `1920×550` logical design grid (`2.0` at `3840×1100`).
    pub s: f32,
    pub clock_weather: Rect,
    pub system: Rect,
    pub usage_ag: Rect,
    pub usage_grok: Rect,
    pub gaksi_stage: Rect,
    pub macro_card: Rect,
    pub tabs: Vec<Rect>,
    pub buttons: Vec<Rect>,
}

impl Layout {
    pub fn new(
        width: usize,
        height: usize,
        tab_count: usize,
        grid_cols: usize,
        grid_rows: usize,
    ) -> Self {
        let sx = width as f64 / LOGICAL_W;
        let sy = height as f64 / LOGICAL_H;
        let r = |x: f64, y: f64, w: f64, h: f64| -> Rect {
            let x0 = (x * sx).round() as i32;
            let y0 = (y * sy).round() as i32;
            let x1 = ((x + w) * sx).round() as i32;
            let y1 = ((y + h) * sy).round() as i32;
            Rect {
                x: x0,
                y: y0,
                w: (x1 - x0).max(1),
                h: (y1 - y0).max(1),
            }
        };

        let clock_weather = r(14.0, 14.0, 430.0, 242.0);
        let system = r(14.0, 268.0, 430.0, 268.0);
        let usage_ag = r(458.0, 14.0, 308.0, 300.0);
        let usage_grok = r(458.0, 326.0, 308.0, 210.0);
        let gaksi_stage = r(780.0, 0.0, 342.0, 550.0);

        let macro_card = r(1136.0, 14.0, 770.0, 522.0);

        let inner_pad = 12.0;
        let tab_h = 38.0;
        let tab_gap = 8.0;
        let inner_w = 770.0 - inner_pad * 2.0;
        let inner_x = 1136.0 + inner_pad;
        let inner_y = 14.0 + inner_pad;

        let n_tabs = tab_count.max(1);
        let tab_w = (inner_w - tab_gap * (n_tabs - 1) as f64) / n_tabs as f64;
        let tabs = (0..tab_count)
            .map(|i| {
                let tx = inner_x + i as f64 * (tab_w + tab_gap);
                r(tx, inner_y, tab_w, tab_h)
            })
            .collect();

        let cols = grid_cols.max(1);
        let rows = grid_rows.max(1);
        let grid_y = inner_y + tab_h + 10.0;
        let grid_h = 522.0 - inner_pad * 2.0 - tab_h - 10.0;
        let btn_gap = 8.0;
        let btn_w = (inner_w - btn_gap * (cols - 1) as f64) / cols as f64;
        let btn_h = (grid_h - btn_gap * (rows - 1) as f64) / rows as f64;

        let mut buttons = Vec::with_capacity(cols * rows);
        for row in 0..rows {
            for col in 0..cols {
                let bx = inner_x + col as f64 * (btn_w + btn_gap);
                let by = grid_y + row as f64 * (btn_h + btn_gap);
                buttons.push(r(bx, by, btn_w, btn_h));
            }
        }

        Self {
            s: ((sx + sy) * 0.5) as f32,
            clock_weather,
            system,
            usage_ag,
            usage_grok,
            gaksi_stage,
            macro_card,
            tabs,
            buttons,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_3840x1100_layout_has_no_overlapping_cards_or_buttons() {
        let l = Layout::new(3840, 1100, 4, 4, 5);
        let cards = [
            l.clock_weather,
            l.system,
            l.usage_ag,
            l.usage_grok,
            l.gaksi_stage,
            l.macro_card,
        ];
        for (i, a) in cards.iter().enumerate() {
            assert!(a.x >= 0 && a.y >= 0);
            assert!(a.x + a.w <= 3840 && a.y + a.h <= 1100);
            for b in &cards[i + 1..] {
                assert!(!a.intersects(*b), "cards overlap: {a:?} vs {b:?}");
            }
        }
        assert_eq!(l.tabs.len(), 4);
        for (i, a) in l.tabs.iter().enumerate() {
            for b in &l.tabs[i + 1..] {
                assert!(!a.intersects(*b), "tabs overlap: {a:?} vs {b:?}");
            }
        }
        assert_eq!(l.buttons.len(), 20);
        for (i, a) in l.buttons.iter().enumerate() {
            assert!(
                a.x >= l.macro_card.x && a.x + a.w <= l.macro_card.x + l.macro_card.w,
                "button out of card X: {a:?}"
            );
            assert!(
                a.y >= l.macro_card.y && a.y + a.h <= l.macro_card.y + l.macro_card.h,
                "button out of card Y: {a:?}"
            );
            for b in &l.buttons[i + 1..] {
                assert!(!a.intersects(*b), "buttons overlap: {a:?} vs {b:?}");
            }
        }
    }

    #[test]
    fn half_scale_layout_fits_1920x550() {
        let l = Layout::new(1920, 550, 4, 4, 5);
        assert!((l.s - 1.0).abs() < 1e-4);
        assert_eq!(l.macro_card.x + l.macro_card.w, 1906);
        assert_eq!(l.macro_card.y + l.macro_card.h, 536);
    }
}
