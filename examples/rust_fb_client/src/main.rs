mod ipc;

use std::collections::HashMap;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use ipc::{default_socket_path, DirtyRect, FramebufferClient, TouchSubscriber};

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_sigint(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

struct Config {
    socket: String,
    width: usize,
    height: usize,
    fps: u32,
    duration_sec: f64,
}

fn parse_args() -> Result<Config, String> {
    let mut cfg = Config {
        socket: default_socket_path().to_string_lossy().into_owned(),
        width: 1920,
        height: 550,
        fps: 60,
        duration_sec: 0.0,
    };

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--socket" => cfg.socket = args.next().ok_or("missing value for --socket")?,
            "--width" => {
                cfg.width = args
                    .next()
                    .ok_or("missing value for --width")?
                    .parse()
                    .map_err(|_| "invalid --width")?
            }
            "--height" => {
                cfg.height = args
                    .next()
                    .ok_or("missing value for --height")?
                    .parse()
                    .map_err(|_| "invalid --height")?
            }
            "--fps" => {
                cfg.fps = args
                    .next()
                    .ok_or("missing value for --fps")?
                    .parse()
                    .map_err(|_| "invalid --fps")?
            }
            "--duration" => {
                cfg.duration_sec = args
                    .next()
                    .ok_or("missing value for --duration")?
                    .parse()
                    .map_err(|_| "invalid --duration")?
            }
            "-h" | "--help" => {
                println!(
                    "wisecoco-rust-fb-client [--socket <path>] [--width 1920] [--height 550] [--fps 60] [--duration 0]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(cfg)
}

struct Canvas<'a> {
    buf: &'a mut [u8],
    stride: usize,
    width: usize,
    height: usize,
}

impl Canvas<'_> {
    #[inline]
    fn fill_rect(&mut self, x0: i32, y0: i32, rw: i32, rh: i32, bgra: [u8; 4]) {
        let x_start = x0.max(0) as usize;
        let y_start = y0.max(0) as usize;
        let x_end = (x0 + rw).clamp(0, self.width as i32) as usize;
        let y_end = (y0 + rh).clamp(0, self.height as i32) as usize;
        if x_end <= x_start || y_end <= y_start {
            return;
        }
        for y in y_start..y_end {
            let row = &mut self.buf[y * self.stride + x_start * 4..y * self.stride + x_end * 4];
            let (pixels, _) = row.as_chunks_mut::<4>();
            for px in pixels {
                *px = bgra;
            }
        }
    }

    #[inline]
    fn draw_circle_outline(&mut self, cx: i32, cy: i32, radius: i32, thickness: i32, bgra: [u8; 4]) {
        let r_outer = radius + thickness;
        let r_inner = (radius - thickness).max(0);
        let r_in_sq = r_inner * r_inner;
        let r_out_sq = r_outer * r_outer;

        let y_min = (cy - r_outer).max(0);
        let y_max = (cy + r_outer).min(self.height as i32 - 1);
        let x_min = (cx - r_outer).max(0);
        let x_max = (cx + r_outer).min(self.width as i32 - 1);

        for y in y_min..=y_max {
            let dy = y - cy;
            let dy2 = dy * dy;
            let row_off = (y as usize) * self.stride;
            for x in x_min..=x_max {
                let dx = x - cx;
                let d2 = dx * dx + dy2;
                if d2 >= r_in_sq && d2 <= r_out_sq {
                    let off = row_off + (x as usize) * 4;
                    self.buf[off..off + 4].copy_from_slice(&bgra);
                }
            }
        }
    }
}

fn build_background(w: usize, h: usize, stride: usize) -> Vec<u8> {
    let mut base = vec![0u8; stride * h];
    let mut canvas = Canvas {
        buf: &mut base,
        stride,
        width: w,
        height: h,
    };
    canvas.fill_rect(0, 0, w as i32, h as i32, [0x1a, 0x12, 0x0e, 0xff]);
    // Top cyan-blue bar & bottom emerald bar (matches demo_client.py orientation check)
    canvas.fill_rect(0, 0, w as i32, 6, [0xe8, 0x9b, 0x38, 0xff]);
    canvas.fill_rect(0, h as i32 - 6, w as i32, 6, [0x58, 0xb4, 0x28, 0xff]);
    let step_x = (w / 12).max(1);
    for gx in (0..w).step_by(step_x) {
        canvas.fill_rect(gx as i32, 6, 2, h as i32 - 12, [0x28, 0x1e, 0x19, 0xff]);
    }
    let step_y = (h / 4).max(1);
    for gy in (0..h).step_by(step_y) {
        canvas.fill_rect(0, gy as i32, w as i32, 2, [0x28, 0x1e, 0x19, 0xff]);
    }
    base
}

fn run(cfg: Config) -> io::Result<()> {
    // SAFETY: Installing a simple async-signal-safe atomic flag handler for SIGINT.
    unsafe {
        libc::signal(libc::SIGINT, handle_sigint as *const () as libc::sighandler_t);
    }

    let mut fb = FramebufferClient::connect_exclusive(&cfg.socket, cfg.width, cfg.height)?;
    let w = fb.spec.width;
    let h = fb.spec.height;
    let stride = fb.spec.bytes_per_row;
    println!(
        "Connected Rust SHM client: {w}x{h} ({:.1} MiB x {}) {:?}",
        (stride * h) as f64 / (1024.0 * 1024.0),
        fb.spec.shm_names.len(),
        fb.spec.shm_names
    );

    let mut touch = TouchSubscriber::connect(&cfg.socket)?;
    let base = build_background(w, h, stride);
    let mut work = base.clone();

    let palette: [[u8; 4]; 5] = [
        [0xff, 0xb0, 0x40, 0xff], // blue
        [0x80, 0xff, 0x60, 0xff], // green
        [0x50, 0xa0, 0xff, 0xff], // orange
        [0xff, 0x60, 0xd0, 0xff], // pink
        [0x60, 0xf0, 0xff, 0xff], // yellow
    ];

    let mut active_touches: HashMap<u8, (f64, f64)> = HashMap::new();
    let mut ripples: Vec<(f64, f64, Instant, [u8; 4])> = Vec::new();

    let frame_interval = Duration::from_secs_f64(1.0 / cfg.fps.max(1) as f64);
    let start = Instant::now();
    let mut frames: u64 = 0;

    println!("Rendering exclusive_fb Rust demo at {} fps. Touch Wisecoco! (Ctrl+C to stop)", cfg.fps);
    while !STOP.load(Ordering::Relaxed) {
        let now = Instant::now();
        let elapsed_total = now.duration_since(start).as_secs_f64();
        if cfg.duration_sec > 0.0 && elapsed_total >= cfg.duration_sec {
            break;
        }

        for frame in touch.poll_frames()? {
            for c in frame.contacts {
                if c.is_ended() {
                    active_touches.remove(&c.id);
                } else {
                    active_touches.insert(c.id, (c.norm_x, c.norm_y));
                    ripples.push((c.norm_x, c.norm_y, now, palette[(c.id as usize) % palette.len()]));
                }
            }
        }

        work.copy_from_slice(&base);
        let mut canvas = Canvas {
            buf: &mut work,
            stride,
            width: w,
            height: h,
        };

        // Smooth animated scanner bar
        let scan_x = ((elapsed_total * 260.0) % w as f64) as i32;
        canvas.fill_rect(scan_x, 6, 18, h as i32 - 12, [0x55, 0x3a, 0x22, 0xff]);

        // Expanding touch ripples
        ripples.retain(|&(rx, ry, born, color)| {
            let age = now.duration_since(born).as_secs_f64();
            if age < 0.65 {
                let radius = (16.0 + age * 150.0) as i32;
                canvas.draw_circle_outline(
                    (rx * w as f64) as i32,
                    (ry * h as f64) as i32,
                    radius,
                    3,
                    color,
                );
                true
            } else {
                false
            }
        });
        if ripples.len() > 64 {
            let drop_n = ripples.len() - 64;
            ripples.drain(..drop_n);
        }

        // Solid markers for currently active fingers
        for (&cid, &(nx, ny)) in &active_touches {
            let cx = (nx * w as f64) as i32;
            let cy = (ny * h as f64) as i32;
            canvas.fill_rect(
                cx - 20,
                cy - 20,
                40,
                40,
                palette[(cid as usize) % palette.len()],
            );
        }

        fb.back_buffer().copy_from_slice(&work);
        let _seq = fb.commit(vec![DirtyRect {
            x: 0,
            y: 0,
            width: w as i32,
            height: h as i32,
        }])?;
        frames += 1;

        let spent = now.elapsed();
        if spent < frame_interval {
            std::thread::sleep(frame_interval - spent);
        }
    }

    let dt = start.elapsed().as_secs_f64().max(0.001);
    println!("Stopped after {frames} frames ({:.1} fps).", frames as f64 / dt);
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
