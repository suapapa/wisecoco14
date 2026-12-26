#[path = "../../rust_fb_client/src/canvas.rs"]
mod canvas;
#[path = "../../rust_fb_client/src/ipc.rs"]
mod ipc;
mod keyboard;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use canvas::{parse_scale_value, scale_i32, Canvas};
use ipc::{default_socket_path, DirtyRect, FramebufferClient, TouchContact, TouchSubscriber};
use keyboard::{FnMode, KeyAction, KeyboardInjector, Modifier, TextMode};
use serde::{Deserialize, Serialize};

const BASE_WIDTH: f64 = 3840.0;
const BASE_HEIGHT: f64 = 1100.0;
const DEBOUNCE: Duration = Duration::from_millis(120);
const FLASH_DURATION: Duration = Duration::from_millis(220);
const RIPPLE_DURATION: Duration = Duration::from_millis(450);

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_stop_signal(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

struct Config {
    socket: String,
    scale: f64,
    fps: u32,
    duration_sec: f64,
    dry_run: bool,
    prompt_ax: bool,
    fn_mode: FnMode,
    text_mode: TextMode,
    key_delay_ms: u64,
    config_path: Option<PathBuf>,
}

fn parse_args() -> Result<Config, String> {
    let mut cfg = Config {
        socket: default_socket_path().to_string_lossy().into_owned(),
        scale: 1.0,
        fps: 60,
        duration_sec: 0.0,
        dry_run: false,
        prompt_ax: false,
        fn_mode: FnMode::Flags,
        text_mode: TextMode::Unicode,
        key_delay_ms: 12,
        config_path: None,
    };

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if let Some(val) = arg.strip_prefix("--scale=") {
            cfg.scale = parse_scale_value(val)?;
            continue;
        }
        if let Some(val) = arg.strip_prefix("--fn-mode=") {
            cfg.fn_mode = FnMode::parse(val)?;
            continue;
        }
        if let Some(val) = arg.strip_prefix("--text-mode=") {
            cfg.text_mode = TextMode::parse(val)?;
            continue;
        }
        if let Some(val) = arg.strip_prefix("--key-delay-ms=") {
            cfg.key_delay_ms = val
                .parse()
                .map_err(|_| format!("invalid --key-delay-ms value: {val}"))?;
            continue;
        }
        match arg.as_str() {
            "--socket" => cfg.socket = args.next().ok_or("missing value for --socket")?,
            "--scale" => {
                let raw = args.next().ok_or("missing value for --scale")?;
                cfg.scale = parse_scale_value(&raw)?;
            }
            "--fps" => {
                cfg.fps = args
                    .next()
                    .ok_or("missing value for --fps")?
                    .parse()
                    .map_err(|_| "invalid --fps")?;
            }
            "--duration" => {
                cfg.duration_sec = args
                    .next()
                    .ok_or("missing value for --duration")?
                    .parse()
                    .map_err(|_| "invalid --duration")?;
            }
            "--dry-run" => cfg.dry_run = true,
            "--prompt-ax" => cfg.prompt_ax = true,
            "--fn-mode" => {
                let raw = args.next().ok_or("missing value for --fn-mode")?;
                cfg.fn_mode = FnMode::parse(&raw)?;
            }
            "--text-mode" => {
                let raw = args.next().ok_or("missing value for --text-mode")?;
                cfg.text_mode = TextMode::parse(&raw)?;
            }
            "--key-delay-ms" => {
                let raw = args.next().ok_or("missing value for --key-delay-ms")?;
                cfg.key_delay_ms = raw
                    .parse()
                    .map_err(|_| format!("invalid --key-delay-ms value: {raw}"))?;
            }
            "--config" => {
                let raw = args.next().ok_or("missing value for --config")?;
                cfg.config_path = Some(PathBuf::from(raw));
            }
            "-h" | "--help" => {
                println!(
                    "wisecoco-shortcut-pad [options]\n\
                     \n\
                     Options:\n\
                     \x20 --scale <0.25..=1.0>       Framebuffer scale relative to 3840x1100 (default: 1.0)\n\
                     \x20 --socket <path>            wisecoco-bard IPC socket path\n\
                     \x20 --config <buttons.json>    Custom button definitions JSON file\n\
                     \x20 --fn-mode <mode>           Fn key mode: flags (default) | key | double\n\
                     \x20 --text-mode <mode>         Text mode: unicode (default, IME-safe) | keycode\n\
                     \x20 --key-delay-ms <ms>        Delay between typed characters (default: 12)\n\
                     \x20 --fps <n>                  Max animation refresh rate (default: 60)\n\
                     \x20 --duration <sec>           Stop after N seconds (0 = until Ctrl+C)\n\
                     \x20 --prompt-ax                Prompt for macOS Accessibility permission on startup\n\
                     \x20 --dry-run                  Print planned events without posting CGEvents"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(cfg)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ButtonDef {
    label: String,
    #[serde(default)]
    badge: String,
    #[serde(default)]
    subtitle: String,
    #[serde(default = "default_accent_hex")]
    accent: String,
    action: KeyAction,
}

fn default_accent_hex() -> String {
    "#389BE8".to_string()
}

fn default_buttons() -> Vec<ButtonDef> {
    vec![
        ButtonDef {
            label: "FN".to_string(),
            badge: "KEY".to_string(),
            subtitle: "VK 0x3F".to_string(),
            accent: "#389BE8".to_string(),
            action: KeyAction::Key {
                modifiers: vec![],
                key: "fn".to_string(),
            },
        },
        ButtonDef {
            label: "ESC".to_string(),
            badge: "KEY".to_string(),
            subtitle: "VK 0x35".to_string(),
            accent: "#4CC3D9".to_string(),
            action: KeyAction::Key {
                modifiers: vec![],
                key: "esc".to_string(),
            },
        },
        ButtonDef {
            label: "SHIFT+TAB".to_string(),
            badge: "COMBO".to_string(),
            subtitle: "S+0x30".to_string(),
            accent: "#F5A623".to_string(),
            action: KeyAction::Key {
                modifiers: vec![Modifier::Shift],
                key: "tab".to_string(),
            },
        },
        ButtonDef {
            label: "/NEW".to_string(),
            badge: "CMD+ENTER".to_string(),
            subtitle: "TEXT+RET".to_string(),
            accent: "#38B458".to_string(),
            action: KeyAction::Text {
                value: "/new".to_string(),
                enter: true,
            },
        },
        ButtonDef {
            label: "/USAGE".to_string(),
            badge: "CMD+ENTER".to_string(),
            subtitle: "TEXT+RET".to_string(),
            accent: "#8B6CE8".to_string(),
            action: KeyAction::Text {
                value: "/usage".to_string(),
                enter: true,
            },
        },
    ]
}

fn load_buttons(config_path: Option<&PathBuf>) -> Result<Vec<ButtonDef>, String> {
    let defs = match config_path {
        None => default_buttons(),
        Some(path) => {
            let raw = fs::read_to_string(path)
                .map_err(|e| format!("failed to read config '{}': {e}", path.display()))?;
            serde_json::from_str::<Vec<ButtonDef>>(&raw)
                .map_err(|e| format!("failed to parse config '{}': {e}", path.display()))?
        }
    };
    if defs.is_empty() {
        return Err("button list cannot be empty".to_string());
    }
    Ok(defs)
}

fn parse_hex_bgra(hex: &str) -> [u8; 4] {
    let s = hex.trim().trim_start_matches('#');
    if s.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&s[0..2], 16),
            u8::from_str_radix(&s[2..4], 16),
            u8::from_str_radix(&s[4..6], 16),
        ) {
            return [b, g, r, 0xff];
        }
    }
    [0xe8, 0x9b, 0x38, 0xff]
}

fn scale_bgra(c: [u8; 4], factor: f32) -> [u8; 4] {
    [
        ((c[0] as f32 * factor).clamp(0.0, 255.0)) as u8,
        ((c[1] as f32 * factor).clamp(0.0, 255.0)) as u8,
        ((c[2] as f32 * factor).clamp(0.0, 255.0)) as u8,
        0xff,
    ]
}

fn blend_bgra(base: [u8; 4], accent: [u8; 4], alpha: f32) -> [u8; 4] {
    let a = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    [
        (base[0] as f32 * inv + accent[0] as f32 * a) as u8,
        (base[1] as f32 * inv + accent[1] as f32 * a) as u8,
        (base[2] as f32 * inv + accent[2] as f32 * a) as u8,
        0xff,
    ]
}

#[derive(Debug, Clone)]
struct LayoutButton {
    def: ButtonDef,
    accent: [u8; 4],
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl LayoutButton {
    fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

fn layout_buttons(defs: Vec<ButtonDef>, canvas_w: usize, canvas_h: usize, scale: f64) -> Vec<LayoutButton> {
    let w = canvas_w as i32;
    let h = canvas_h as i32;
    let header_h = scale_i32(150.0, scale);
    let footer_h = scale_i32(96.0, scale);
    let pad_x = scale_i32(56.0, scale);
    let pad_y = scale_i32(44.0, scale);
    let gap = scale_i32(36.0, scale);

    let count = defs.len() as i32;
    let avail_w = (w - pad_x * 2 - gap * (count - 1)).max(count);
    let btn_w = avail_w / count;
    let btn_y = header_h + pad_y;
    let btn_h = (h - header_h - footer_h - pad_y * 2).max(40);

    defs.into_iter()
        .enumerate()
        .map(|(i, def)| {
            let accent = parse_hex_bgra(&def.accent);
            let x = pad_x + (i as i32) * (btn_w + gap);
            // Give the final button any integer-division remainder pixels so edges stay symmetric.
            let actual_w = if i as i32 == count - 1 {
                (w - pad_x) - x
            } else {
                btn_w
            };
            LayoutButton {
                def,
                accent,
                x,
                y: btn_y,
                w: actual_w,
                h: btn_h,
            }
        })
        .collect()
}

fn hit_test_button(buttons: &[LayoutButton], px: i32, py: i32) -> Option<usize> {
    buttons.iter().position(|b| b.contains(px, py))
}

struct TapTracker {
    /// Active finger ID -> button index where finger began (if any).
    finger_down: HashMap<u8, Option<usize>>,
    /// Active finger ID -> latest canvas position.
    finger_pos: HashMap<u8, (i32, i32)>,
    last_fired: HashMap<usize, Instant>,
}

impl TapTracker {
    fn new() -> Self {
        Self {
            finger_down: HashMap::new(),
            finger_pos: HashMap::new(),
            last_fired: HashMap::new(),
        }
    }

    /// Processes a single contact and returns `Some(button_idx)` when a tap completes cleanly.
    fn handle_contact(
        &mut self,
        contact: &TouchContact,
        buttons: &[LayoutButton],
        canvas_w: usize,
        canvas_h: usize,
        now: Instant,
    ) -> (Option<usize>, Option<(i32, i32)>) {
        let px = (contact.norm_x * canvas_w as f64).round() as i32;
        let py = (contact.norm_y * canvas_h as f64).round() as i32;
        let hit = hit_test_button(buttons, px, py);

        match contact.phase {
            0 => {
                // Began
                self.finger_down.insert(contact.id, hit);
                self.finger_pos.insert(contact.id, (px, py));
                (None, Some((px, py)))
            }
            1 | 2 => {
                // Moved / Stationary
                self.finger_down.entry(contact.id).or_insert(None);
                self.finger_pos.insert(contact.id, (px, py));
                (None, None)
            }
            3 => {
                // Ended: fire only if finger began and ended on the same button.
                let start_btn = self.finger_down.remove(&contact.id).flatten();
                self.finger_pos.remove(&contact.id);
                if let (Some(sb), Some(eb)) = (start_btn, hit) {
                    if sb == eb {
                        let debounced = self
                            .last_fired
                            .get(&sb)
                            .is_some_and(|prev| now.duration_since(*prev) < DEBOUNCE);
                        if !debounced {
                            self.last_fired.insert(sb, now);
                            return (Some(sb), Some((px, py)));
                        }
                    }
                }
                (None, None)
            }
            _ => {
                // Cancelled or unknown
                self.finger_down.remove(&contact.id);
                self.finger_pos.remove(&contact.id);
                (None, None)
            }
        }
    }

    /// Buttons currently held by at least one finger that started and stayed on them.
    fn pressed_buttons(&self, buttons: &[LayoutButton]) -> HashSet<usize> {
        let mut set = HashSet::new();
        for (fid, start_btn) in &self.finger_down {
            if let (Some(sb), Some(&(px, py))) = (*start_btn, self.finger_pos.get(fid)) {
                if hit_test_button(buttons, px, py) == Some(sb) {
                    set.insert(sb);
                }
            }
        }
        set
    }
}

fn fit_text_scale(text: &str, max_width: i32, preferred_scale: i32, min_scale: i32) -> i32 {
    let chars = text.chars().count() as i32;
    if chars <= 0 {
        return preferred_scale.max(1);
    }
    let unit_w = 6 * chars - 1;
    let max_fit = (max_width / unit_w).max(min_scale);
    preferred_scale.min(max_fit).max(min_scale)
}

fn render_ui(
    buf: &mut [u8],
    stride: usize,
    w: usize,
    h: usize,
    scale: f64,
    buttons: &[LayoutButton],
    pressed: &HashSet<usize>,
    flashes: &HashMap<usize, Instant>,
    ripples: &[(i32, i32, Instant, [u8; 4])],
    ax_trusted: bool,
    dry_run: bool,
    fn_mode: FnMode,
    text_mode: TextMode,
    last_sent: &str,
    now: Instant,
) {
    let mut canvas = Canvas {
        buf,
        stride,
        width: w,
        height: h,
    };

    let wi = w as i32;
    let hi = h as i32;
    let header_h = scale_i32(150.0, scale);
    let footer_h = scale_i32(96.0, scale);
    let top_bar_h = scale_i32(10.0, scale).max(2);
    let pad_x = scale_i32(56.0, scale);
    let border_t = scale_i32(4.0, scale).max(1);
    let thick_border = scale_i32(10.0, scale).max(2);

    // Background & header/footer strips
    canvas.fill_rect(0, 0, wi, hi, [0x17, 0x12, 0x0d, 0xff]);
    canvas.fill_rect(0, 0, wi, header_h, [0x22, 0x1b, 0x14, 0xff]);
    canvas.fill_rect(0, 0, wi, top_bar_h, [0xe8, 0x9b, 0x38, 0xff]);
    canvas.fill_rect(0, header_h - border_t, wi, border_t, [0x3d, 0x31, 0x26, 0xff]);
    canvas.fill_rect(0, hi - footer_h, wi, footer_h, [0x1e, 0x18, 0x11, 0xff]);
    canvas.fill_rect(0, hi - footer_h, wi, border_t, [0x33, 0x29, 0x20, 0xff]);

    // Header title
    let title_scale = scale_i32(6.0, scale).max(2);
    let header_cy = top_bar_h + (header_h - top_bar_h) / 2;
    canvas.draw_text(
        "WISECOCO SHORTCUT PAD",
        pad_x,
        header_cy - (7 * title_scale) / 2,
        title_scale,
        [0xf5, 0xef, 0xe8, 0xff],
    );

    // Header right status badges
    let badge_scale = scale_i32(5.0, scale).max(1);
    let badge_h = scale_i32(76.0, scale).max(24);
    let badge_y = header_cy - badge_h / 2;
    let badge_pad = scale_i32(24.0, scale).max(8);
    let mut rx = wi - pad_x;

    let res_label = format!("{w}X{h}");
    let res_w = (res_label.chars().count() as i32) * 6 * badge_scale + badge_pad * 2;
    rx -= res_w;
    canvas.fill_rect(rx, badge_y, res_w, badge_h, [0x2d, 0x24, 0x1c, 0xff]);
    canvas.stroke_rect(rx, badge_y, res_w, badge_h, border_t, [0x58, 0x48, 0x38, 0xff]);
    canvas.draw_text_centered(
        &res_label,
        rx + res_w / 2,
        badge_y + badge_h / 2,
        badge_scale,
        [0xd6, 0xca, 0xbe, 0xff],
    );

    if dry_run {
        let dry_label = "DRY RUN";
        let dry_w = (dry_label.chars().count() as i32) * 6 * badge_scale + badge_pad * 2;
        rx -= dry_w + scale_i32(18.0, scale);
        canvas.fill_rect(rx, badge_y, dry_w, badge_h, [0x1c, 0x38, 0x48, 0xff]);
        canvas.stroke_rect(rx, badge_y, dry_w, badge_h, border_t, [0x23, 0xa6, 0xf5, 0xff]);
        canvas.draw_text_centered(
            dry_label,
            rx + dry_w / 2,
            badge_y + badge_h / 2,
            badge_scale,
            [0x8c, 0xd9, 0xff, 0xff],
        );
    }

    let (ax_label, ax_bg, ax_border, ax_fg) = if ax_trusted {
        (
            "AX:OK",
            [0x22, 0x38, 0x1c, 0xff],
            [0x58, 0xb4, 0x38, 0xff],
            [0xb8, 0xf5, 0xa8, 0xff],
        )
    } else {
        (
            "AX:DENIED",
            [0x1e, 0x1c, 0x42, 0xff],
            [0x4b, 0x4b, 0xe8, 0xff],
            [0xa8, 0xa8, 0xff, 0xff],
        )
    };
    let ax_w = (ax_label.chars().count() as i32) * 6 * badge_scale + badge_pad * 2;
    rx -= ax_w + scale_i32(18.0, scale);
    canvas.fill_rect(rx, badge_y, ax_w, badge_h, ax_bg);
    canvas.stroke_rect(rx, badge_y, ax_w, badge_h, border_t, ax_border);
    canvas.draw_text_centered(
        ax_label,
        rx + ax_w / 2,
        badge_y + badge_h / 2,
        badge_scale,
        ax_fg,
    );

    let last_text = format!("LAST:{last_sent}");
    let last_max_w = (rx - scale_i32(40.0, scale)) - (pad_x + 22 * 6 * title_scale);
    if last_max_w > scale_i32(120.0, scale) {
        let ls = fit_text_scale(&last_text, last_max_w, badge_scale, 1);
        let lw = (last_text.chars().count() as i32) * 6 * ls + badge_pad * 2;
        let lx = rx - lw - scale_i32(28.0, scale);
        canvas.fill_rect(lx, badge_y, lw, badge_h, [0x29, 0x21, 0x19, 0xff]);
        canvas.stroke_rect(lx, badge_y, lw, badge_h, border_t, [0x4f, 0x42, 0x34, 0xff]);
        canvas.draw_text_centered(
            &last_text,
            lx + lw / 2,
            badge_y + badge_h / 2,
            ls,
            [0xf2, 0xf4, 0xf8, 0xff],
        );
    }

    // Buttons
    for (idx, btn) in buttons.iter().enumerate() {
        let is_pressed = pressed.contains(&idx);
        let flash_alpha = flashes
            .get(&idx)
            .map(|t| {
                let age = now.duration_since(*t).as_secs_f32();
                let dur = FLASH_DURATION.as_secs_f32();
                (1.0 - age / dur).clamp(0.0, 1.0)
            })
            .unwrap_or(0.0);

        let base_fill = [0x26, 0x1f, 0x18, 0xff];
        let fill = if is_pressed {
            blend_bgra(base_fill, btn.accent, 0.36)
        } else if flash_alpha > 0.0 {
            blend_bgra(base_fill, btn.accent, 0.28 * flash_alpha)
        } else {
            base_fill
        };
        let border_color = if is_pressed || flash_alpha > 0.3 {
            scale_bgra(btn.accent, 1.25)
        } else {
            blend_bgra([0x4c, 0x40, 0x34, 0xff], btn.accent, 0.45)
        };
        let b_thick = if is_pressed || flash_alpha > 0.3 {
            thick_border
        } else {
            border_t
        };

        // Button surface
        canvas.fill_rect(btn.x, btn.y, btn.w, btn.h, fill);
        // Top accent stripe inside button
        let stripe_h = scale_i32(20.0, scale).max(5);
        canvas.fill_rect(btn.x, btn.y, btn.w, stripe_h, btn.accent);
        canvas.stroke_rect(btn.x, btn.y, btn.w, btn_h_safe(btn.h), b_thick, border_color);

        let cx = btn.x + btn.w / 2;

        // Top category badge text
        if !btn.def.badge.is_empty() {
            let bs = fit_text_scale(
                &btn.def.badge,
                btn.w - scale_i32(64.0, scale),
                scale_i32(5.0, scale).max(1),
                1,
            );
            let by = btn.y + stripe_h + scale_i32(64.0, scale);
            canvas.draw_text_centered(
                &btn.def.badge,
                cx,
                by,
                bs,
                scale_bgra(btn.accent, 1.15),
            );
        }

        // Main button label
        let main_scale = fit_text_scale(
            &btn.def.label,
            btn.w - scale_i32(72.0, scale),
            scale_i32(16.0, scale).max(3),
            2,
        );
        let main_color = if is_pressed {
            [0xff, 0xff, 0xff, 0xff]
        } else {
            [0xf8, 0xf5, 0xf2, 0xff]
        };
        canvas.draw_text_centered(&btn.def.label, cx, btn.y + btn.h / 2 + scale_i32(10.0, scale), main_scale, main_color);

        // Subtitle at bottom of button
        if !btn.def.subtitle.is_empty() {
            let ss = fit_text_scale(
                &btn.def.subtitle,
                btn.w - scale_i32(64.0, scale),
                scale_i32(5.0, scale).max(1),
                1,
            );
            let sy = btn.y + btn.h - scale_i32(74.0, scale);
            canvas.draw_text_centered(&btn.def.subtitle, cx, sy, ss, [0xa8, 0x9b, 0x8e, 0xff]);
        }
    }

    // Touch ripples
    let ripple_thick = scale_i32(6.0, scale).max(2);
    for &(rx_p, ry_p, born, color) in ripples {
        let age = now.duration_since(born).as_secs_f32();
        let dur = RIPPLE_DURATION.as_secs_f32();
        if age < dur {
            let radius = scale_i32(28.0 + (age / dur) as f64 * 180.0, scale).max(6);
            canvas.draw_circle_outline(rx_p, ry_p, radius, ripple_thick, color);
        }
    }

    // Footer status / legend
    let footer_scale = scale_i32(4.0, scale).max(1);
    let fn_s = match fn_mode {
        FnMode::Flags => "FLAGS",
        FnMode::Key => "KEY",
        FnMode::Double => "DOUBLE",
    };
    let text_s = match text_mode {
        TextMode::Unicode => "UNICODE",
        TextMode::Keycode => "KEYCODE",
    };
    let footer_text = format!("TAP BUTTON -> MAIN MONITOR FOCUS   |   FN:{fn_s}   TEXT:{text_s}");
    canvas.draw_text_centered(
        &footer_text,
        wi / 2,
        hi - footer_h / 2,
        footer_scale,
        [0xa8, 0x9b, 0x8e, 0xff],
    );
}

#[inline]
fn btn_h_safe(h: i32) -> i32 {
    h.max(1)
}

fn run(cfg: Config) -> io::Result<()> {
    // SAFETY: Async-signal-safe atomic flag handler for graceful shutdown.
    unsafe {
        libc::signal(libc::SIGINT, handle_stop_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, handle_stop_signal as *const () as libc::sighandler_t);
    }

    let button_defs = load_buttons(cfg.config_path.as_ref())
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let injector = KeyboardInjector::new(cfg.dry_run, cfg.fn_mode, cfg.text_mode, cfg.key_delay_ms)
        .map_err(io::Error::other)?;

    let mut ax_trusted = KeyboardInjector::is_accessibility_trusted(cfg.prompt_ax && !cfg.dry_run);
    if !cfg.dry_run && !ax_trusted {
        eprintln!(
            "[shortcut-pad] WARNING: Accessibility permission is NOT granted for this process/terminal."
        );
        eprintln!(
            "[shortcut-pad] Enable it in System Settings -> Privacy & Security -> Accessibility (or pass --prompt-ax)."
        );
    }

    let req_w = (BASE_WIDTH * cfg.scale).round().max(1.0) as usize;
    let req_h = (BASE_HEIGHT * cfg.scale).round().max(1.0) as usize;
    let mut fb = FramebufferClient::connect_exclusive(&cfg.socket, req_w, req_h)?;
    let w = fb.spec.width;
    let h = fb.spec.height;
    let stride = fb.spec.bytes_per_row;
    let buttons = layout_buttons(button_defs, w, h, cfg.scale);
    println!(
        "Connected shortcut pad: {w}x{h} (scale={:.2}, buttons={}, dry_run={}, fn_mode={:?}, text_mode={:?}, ax_trusted={})",
        cfg.scale,
        buttons.len(),
        cfg.dry_run,
        cfg.fn_mode,
        cfg.text_mode,
        ax_trusted
    );
    for b in &buttons {
        println!("  - {:<10} -> {}", b.def.label, b.def.action);
    }

    let mut touch = TouchSubscriber::connect(&cfg.socket)?;
    let mut tracker = TapTracker::new();
    let mut flashes: HashMap<usize, Instant> = HashMap::new();
    let mut ripples: Vec<(i32, i32, Instant, [u8; 4])> = Vec::new();
    let mut last_sent = "NONE".to_string();
    let mut work = vec![0u8; stride * h];

    let frame_interval = Duration::from_secs_f64(1.0 / cfg.fps.max(1) as f64);
    let start = Instant::now();
    let mut last_ax_check = start;
    let mut dirty = true;
    let mut frames_committed: u64 = 0;

    println!("Shortcut pad ready on Wisecoco! Focus an app on your main monitor and tap a button.");
    while !STOP.load(Ordering::Relaxed) {
        let now = Instant::now();
        if cfg.duration_sec > 0.0 && now.duration_since(start).as_secs_f64() >= cfg.duration_sec {
            break;
        }

        // Re-check Accessibility status once per second when not granted.
        if !cfg.dry_run && now.duration_since(last_ax_check) >= Duration::from_secs(1) {
            last_ax_check = now;
            let now_trusted = KeyboardInjector::is_accessibility_trusted(false);
            if now_trusted != ax_trusted {
                ax_trusted = now_trusted;
                dirty = true;
                println!("[shortcut-pad] Accessibility trusted changed -> {ax_trusted}");
            }
        }

        let incoming = touch.poll_frames()?;
        if !incoming.is_empty() {
            let prev_pressed = tracker.pressed_buttons(&buttons);
            let mut touch_changed = false;
            for frame in incoming {
                for c in &frame.contacts {
                    let (triggered, ripple_pos) = tracker.handle_contact(c, &buttons, w, h, now);
                    if let Some((rx, ry)) = ripple_pos {
                        let color = hit_test_button(&buttons, rx, ry)
                            .map(|i| buttons[i].accent)
                            .unwrap_or([0xe8, 0x9b, 0x38, 0xff]);
                        ripples.push((rx, ry, now, color));
                        touch_changed = true;
                    }
                    if let Some(btn_idx) = triggered {
                        let btn = &buttons[btn_idx];
                        flashes.insert(btn_idx, now);
                        touch_changed = true;
                        last_sent = btn.def.action.to_string().to_ascii_uppercase();
                        match injector.send(&btn.def.action) {
                            Ok(steps) => {
                                if cfg.dry_run {
                                    println!(
                                        "[dry-run] tap '{}' -> {} ({} steps: {:?})",
                                        btn.def.label,
                                        btn.def.action,
                                        steps.len(),
                                        steps
                                    );
                                } else {
                                    println!(
                                        "[shortcut-pad] tap '{}' -> {} ({} steps)",
                                        btn.def.label,
                                        btn.def.action,
                                        steps.len()
                                    );
                                }
                            }
                            Err(e) => {
                                eprintln!(
                                    "[shortcut-pad] ERROR sending '{}': {e}",
                                    btn.def.label
                                );
                                last_sent = "ERROR".to_string();
                            }
                        }
                    }
                }
            }
            if touch_changed || tracker.pressed_buttons(&buttons) != prev_pressed {
                dirty = true;
            }
        }

        // Expire old flashes and ripples.
        let prev_flashes = flashes.len();
        flashes.retain(|_, t| now.duration_since(*t) < FLASH_DURATION);
        let prev_ripples = ripples.len();
        ripples.retain(|(_, _, born, _)| now.duration_since(*born) < RIPPLE_DURATION);
        let animating = !flashes.is_empty() || !ripples.is_empty();
        if animating || prev_flashes != flashes.len() || prev_ripples != ripples.len() {
            dirty = true;
        }
        if ripples.len() > 32 {
            let drop_n = ripples.len() - 32;
            ripples.drain(..drop_n);
        }

        if dirty {
            let pressed = tracker.pressed_buttons(&buttons);
            render_ui(
                &mut work,
                stride,
                w,
                h,
                cfg.scale,
                &buttons,
                &pressed,
                &flashes,
                &ripples,
                ax_trusted,
                cfg.dry_run,
                cfg.fn_mode,
                cfg.text_mode,
                &last_sent,
                now,
            );
            fb.back_buffer().copy_from_slice(&work);
            let _seq = fb.commit(vec![DirtyRect {
                x: 0,
                y: 0,
                width: w as i32,
                height: h as i32,
            }])?;
            frames_committed += 1;
            dirty = false;
        }

        let spent = now.elapsed();
        if animating {
            if spent < frame_interval {
                std::thread::sleep(frame_interval - spent);
            }
        } else {
            // Sleep slightly longer when idle to keep CPU usage near zero.
            let idle_sleep = frame_interval.max(Duration::from_millis(8));
            if spent < idle_sleep {
                std::thread::sleep(idle_sleep - spent);
            }
        }
    }

    println!("Stopped shortcut pad after {frames_committed} rendered frames.");
    Ok(())
}

fn main() {
    let cfg = match parse_args() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    };
    if let Err(e) = run(cfg) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_contact(id: u8, phase: u8, norm_x: f64, norm_y: f64) -> TouchContact {
        TouchContact {
            id,
            phase,
            norm_x,
            norm_y,
        }
    }

    #[test]
    fn default_buttons_match_requested_shortcuts() {
        let defs = default_buttons();
        let labels: Vec<&str> = defs.iter().map(|b| b.label.as_str()).collect();
        assert_eq!(labels, vec!["FN", "ESC", "SHIFT+TAB", "/NEW", "/USAGE"]);
    }

    #[test]
    fn example_json_config_parses_cleanly() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("buttons.example.json");
        let defs = load_buttons(Some(&path)).unwrap();
        assert_eq!(defs.len(), 5);
        assert_eq!(defs[0].label, "FN");
        assert_eq!(defs[4].action, KeyAction::Text {
            value: "/usage".to_string(),
            enter: true,
        });
    }

    #[test]
    fn layout_buttons_covers_width_without_overlap() {
        let btns = layout_buttons(default_buttons(), 1920, 550, 0.5);
        assert_eq!(btns.len(), 5);
        for pair in btns.windows(2) {
            assert!(pair[0].x + pair[0].w < pair[1].x);
        }
        assert!(btns[0].x > 0);
        assert!(btns[4].x + btns[4].w < 1920);
    }

    #[test]
    fn tap_tracker_fires_on_matching_began_and_ended_only() {
        let btns = layout_buttons(default_buttons(), 1920, 550, 0.5);
        let b0 = &btns[0];
        let b1 = &btns[1];
        let nx0 = (b0.x + b0.w / 2) as f64 / 1920.0;
        let ny0 = (b0.y + b0.h / 2) as f64 / 550.0;
        let nx1 = (b1.x + b1.w / 2) as f64 / 1920.0;
        let ny1 = (b1.y + b1.h / 2) as f64 / 550.0;

        let t0 = Instant::now();
        let mut tracker = TapTracker::new();

        // Normal tap on button 0
        assert_eq!(tracker.handle_contact(&mk_contact(0, 0, nx0, ny0), &btns, 1920, 550, t0).0, None);
        assert_eq!(tracker.pressed_buttons(&btns), HashSet::from([0]));
        assert_eq!(tracker.handle_contact(&mk_contact(0, 3, nx0, ny0), &btns, 1920, 550, t0 + Duration::from_millis(40)).0, Some(0));

        // Immediate bounce within debounce window is suppressed
        tracker.handle_contact(&mk_contact(1, 0, nx0, ny0), &btns, 1920, 550, t0 + Duration::from_millis(50));
        assert_eq!(tracker.handle_contact(&mk_contact(1, 3, nx0, ny0), &btns, 1920, 550, t0 + Duration::from_millis(80)).0, None);

        // Slide from button 0 to button 1 does NOT fire either button
        let t2 = t0 + Duration::from_millis(300);
        tracker.handle_contact(&mk_contact(2, 0, nx0, ny0), &btns, 1920, 550, t2);
        assert_eq!(tracker.handle_contact(&mk_contact(2, 3, nx1, ny1), &btns, 1920, 550, t2 + Duration::from_millis(30)).0, None);

        // Cancel does NOT fire
        let t3 = t2 + Duration::from_millis(300);
        tracker.handle_contact(&mk_contact(3, 0, nx1, ny1), &btns, 1920, 550, t3);
        assert_eq!(tracker.handle_contact(&mk_contact(3, 4, nx1, ny1), &btns, 1920, 550, t3 + Duration::from_millis(30)).0, None);
    }
}
