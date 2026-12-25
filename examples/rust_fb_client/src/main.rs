mod canvas;
mod ipc;

use std::collections::HashMap;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use canvas::{parse_scale_value, scale_i32, Canvas};
use ipc::{default_socket_path, DirtyRect, FramebufferClient, TouchSubscriber};

const BASE_WIDTH: f64 = 3840.0;
const BASE_HEIGHT: f64 = 1100.0;

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_sigint(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

struct Config {
    socket: String,
    scale: f64,
    fps: u32,
    duration_sec: f64,
}

fn parse_args() -> Result<Config, String> {
    let mut cfg = Config {
        socket: default_socket_path().to_string_lossy().into_owned(),
        scale: 1.0,
        fps: 60,
        duration_sec: 0.0,
    };

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if let Some(val) = arg.strip_prefix("--scale=") {
            cfg.scale = parse_scale_value(val)?;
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
                    "wisecoco-rust-fb-client [--scale=1.0] [--socket <path>] [--fps 60] [--duration 0]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(cfg)
}

fn build_background(w: usize, h: usize, stride: usize, scale: f64) -> Vec<u8> {
    let mut base = vec![0u8; stride * h];
    let mut canvas = Canvas {
        buf: &mut base,
        stride,
        width: w,
        height: h,
    };
    let bar_h = scale_i32(12.0, scale).max(2);
    let grid_t = scale_i32(4.0, scale).max(1);
    canvas.fill_rect(0, 0, w as i32, h as i32, [0x1a, 0x12, 0x0e, 0xff]);
    // Top cyan-blue bar & bottom emerald bar (orientation check)
    canvas.fill_rect(0, 0, w as i32, bar_h, [0xe8, 0x9b, 0x38, 0xff]);
    canvas.fill_rect(0, h as i32 - bar_h, w as i32, bar_h, [0x58, 0xb4, 0x28, 0xff]);
    let step_x = (w / 12).max(1);
    for gx in (0..w).step_by(step_x) {
        canvas.fill_rect(
            gx as i32,
            bar_h,
            grid_t,
            h as i32 - bar_h * 2,
            [0x28, 0x1e, 0x19, 0xff],
        );
    }
    let step_y = (h / 4).max(1);
    for gy in (0..h).step_by(step_y) {
        canvas.fill_rect(0, gy as i32, w as i32, grid_t, [0x28, 0x1e, 0x19, 0xff]);
    }
    base
}

fn run(cfg: Config) -> io::Result<()> {
    // SAFETY: Installing a simple async-signal-safe atomic flag handler for SIGINT.
    unsafe {
        libc::signal(libc::SIGINT, handle_sigint as *const () as libc::sighandler_t);
    }

    let req_w = (BASE_WIDTH * cfg.scale).round().max(1.0) as usize;
    let req_h = (BASE_HEIGHT * cfg.scale).round().max(1.0) as usize;
    let mut fb = FramebufferClient::connect_exclusive(&cfg.socket, req_w, req_h)?;
    let w = fb.spec.width;
    let h = fb.spec.height;
    let stride = fb.spec.bytes_per_row;
    let scale = cfg.scale;
    println!(
        "Connected Rust SHM client: {w}x{h} (scale={scale:.2}, {:.1} MiB x {}) {:?}",
        (stride * h) as f64 / (1024.0 * 1024.0),
        fb.spec.shm_names.len(),
        fb.spec.shm_names
    );

    let mut touch = TouchSubscriber::connect(&cfg.socket)?;
    let base = build_background(w, h, stride, scale);
    let mut work = base.clone();

    let palette: [[u8; 4]; 5] = [
        [0xff, 0xb0, 0x40, 0xff], // blue
        [0x80, 0xff, 0x60, 0xff], // green
        [0x50, 0xa0, 0xff, 0xff], // orange
        [0xff, 0x60, 0xd0, 0xff], // pink
        [0x60, 0xf0, 0xff, 0xff], // yellow
    ];

    let bar_h = scale_i32(12.0, scale).max(2);
    let scan_w = scale_i32(36.0, scale).max(4);
    let marker_half = scale_i32(40.0, scale).max(8);
    let ripple_thick = scale_i32(6.0, scale).max(1);
    let text_scale = scale_i32(6.0, scale).max(2);
    let pad = scale_i32(28.0, scale).max(8);

    let mut active_touches: HashMap<u8, (f64, f64)> = HashMap::new();
    let mut ripples: Vec<(f64, f64, Instant, [u8; 4])> = Vec::new();

    let frame_interval = Duration::from_secs_f64(1.0 / cfg.fps.max(1) as f64);
    let start = Instant::now();
    let mut frames: u64 = 0;
    let mut fps_window_start = start;
    let mut fps_window_frames: u64 = 0;
    let mut display_fps: f64 = 0.0;

    println!(
        "Rendering exclusive_fb Rust demo ({w}x{h}, scale={scale:.2}) at {} fps target. Touch Wisecoco!",
        cfg.fps
    );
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
                    ripples.push((
                        c.norm_x,
                        c.norm_y,
                        now,
                        palette[(c.id as usize) % palette.len()],
                    ));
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
        let scan_x = ((elapsed_total * 520.0 * scale) % w as f64) as i32;
        canvas.fill_rect(scan_x, bar_h, scan_w, h as i32 - bar_h * 2, [0x55, 0x3a, 0x22, 0xff]);

        // Expanding touch ripples
        ripples.retain(|&(rx, ry, born, color)| {
            let age = now.duration_since(born).as_secs_f64();
            if age < 0.65 {
                let radius = scale_i32(32.0 + age * 300.0, scale).max(4);
                canvas.draw_circle_outline(
                    (rx * w as f64) as i32,
                    (ry * h as f64) as i32,
                    radius,
                    ripple_thick,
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
                cx - marker_half,
                cy - marker_half,
                marker_half * 2,
                marker_half * 2,
                palette[(cid as usize) % palette.len()],
            );
        }

        // Live FPS & resolution badge
        let hud = format!("{w}X{h}  FPS:{display_fps:4.1}");
        let hud_w = (hud.len() as i32) * 6 * text_scale + pad;
        let hud_h = 7 * text_scale + pad;
        canvas.fill_rect(pad, bar_h + pad, hud_w, hud_h, [0x24, 0x1b, 0x15, 0xff]);
        canvas.stroke_rect(
            pad,
            bar_h + pad,
            hud_w,
            hud_h,
            scale_i32(2.0, scale).max(1),
            [0xe8, 0x9b, 0x38, 0xff],
        );
        canvas.draw_text(
            &hud,
            pad + pad / 2,
            bar_h + pad + pad / 2,
            text_scale,
            [0xf2, 0xf4, 0xf8, 0xff],
        );

        fb.back_buffer().copy_from_slice(&work);
        let _seq = fb.commit(vec![DirtyRect {
            x: 0,
            y: 0,
            width: w as i32,
            height: h as i32,
        }])?;
        frames += 1;
        fps_window_frames += 1;

        let win_dt = now.duration_since(fps_window_start).as_secs_f64();
        if win_dt >= 0.25 {
            display_fps = fps_window_frames as f64 / win_dt;
            fps_window_start = now;
            fps_window_frames = 0;
        }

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
