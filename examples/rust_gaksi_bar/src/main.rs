#[path = "../../rust_fb_client/src/canvas.rs"]
mod canvas;
#[path = "../../rust_fb_client/src/ipc.rs"]
mod ipc;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use canvas::{Canvas, parse_scale_value, scale_i32};
use gaksi_model::load_package_from_zip_bytes;
use gaksi_render::AvatarRenderer;
use gaksi_rig::{BackgroundMode, ExpressionId, MotionId, PointerInput, RigMode, RigSimulation};
use ipc::{DirtyRect, FramebufferClient, TouchSubscriber, default_socket_path};

const BASE_WIDTH: f64 = 3840.0;
const BASE_HEIGHT: f64 = 1100.0;
const DEFAULT_CHARACTER: &str = "/Users/suapapa/ws_suapapa/gaksi/site/characters/rs-homin.zip";

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_sigint(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

struct Config {
    socket: String,
    character: PathBuf,
    scale: f64,
    fps: u32,
    duration_sec: f64,
}

fn parse_args() -> Result<Config> {
    let mut cfg = Config {
        socket: default_socket_path().to_string_lossy().into_owned(),
        character: PathBuf::from(DEFAULT_CHARACTER),
        scale: 1.0,
        fps: 60,
        duration_sec: 0.0,
    };

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if let Some(val) = arg.strip_prefix("--scale=") {
            cfg.scale = parse_scale_value(val).map_err(|e| anyhow::anyhow!(e))?;
            continue;
        }
        match arg.as_str() {
            "--socket" => cfg.socket = args.next().context("missing --socket value")?,
            "--character" => {
                cfg.character = PathBuf::from(args.next().context("missing --character value")?)
            }
            "--scale" => {
                let raw = args.next().context("missing --scale value")?;
                cfg.scale = parse_scale_value(&raw).map_err(|e| anyhow::anyhow!(e))?;
            }
            "--fps" => {
                cfg.fps = args
                    .next()
                    .context("missing --fps value")?
                    .parse()
                    .context("invalid --fps")?
            }
            "--duration" => {
                cfg.duration_sec = args
                    .next()
                    .context("missing --duration value")?
                    .parse()
                    .context("invalid --duration")?
            }
            "-h" | "--help" => {
                println!(
                    "wisecoco-gaksi-bar [--scale=1.0] [--character <path.zip|.gaksi>] [--socket <path>] [--fps 60] [--duration 0]"
                );
                std::process::exit(0);
            }
            other => anyhow::bail!("unknown argument: {other}"),
        }
    }
    Ok(cfg)
}

#[derive(Copy, Clone)]
enum ButtonAction {
    Expr(ExpressionId),
    Motion(MotionId),
    Wire,
    CycleBg,
}

#[derive(Copy, Clone)]
struct TouchButton {
    label: &'static str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    accent_bgra: [u8; 4],
    action: ButtonAction,
}

impl TouchButton {
    fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

fn build_buttons(canvas_w: usize, canvas_h: usize, scale: f64) -> Vec<TouchButton> {
    let w = canvas_w as i32;
    let h = canvas_h as i32;
    let bw = scale_i32(440.0, scale);
    let bh = scale_i32(172.0, scale);
    let gap = scale_i32(36.0, scale);
    let margin_x = scale_i32(88.0, scale);
    let cols = 2;
    let rows = 3;
    let grid_h = rows * bh + (rows - 1) * gap;
    let top_y = (h - grid_h) / 2;

    let left_x = margin_x;
    let right_x = w - margin_x - (cols * bw + (cols - 1) * gap);

    let mut btns = Vec::with_capacity(13);
    let left_defs: [(&str, [u8; 4], ButtonAction); 6] = [
        ("NORMAL", [0x9c, 0xa3, 0xaf, 0xff], ButtonAction::Expr(ExpressionId::Normal)),
        ("SMILE", [0x58, 0xc8, 0x40, 0xff], ButtonAction::Expr(ExpressionId::Smile)),
        ("WINK", [0xff, 0xb0, 0x40, 0xff], ButtonAction::Expr(ExpressionId::Wink)),
        ("TSUN", [0x50, 0x90, 0xff, 0xff], ButtonAction::Expr(ExpressionId::Tsun)),
        ("SHY", [0xd0, 0x70, 0xff, 0xff], ButtonAction::Expr(ExpressionId::Shy)),
        ("SLEEPY", [0xff, 0x90, 0x70, 0xff], ButtonAction::Expr(ExpressionId::Sleepy)),
    ];
    for (i, (label, accent, action)) in left_defs.into_iter().enumerate() {
        let col = (i % 2) as i32;
        let row = (i / 2) as i32;
        btns.push(TouchButton {
            label,
            x: left_x + col * (bw + gap),
            y: top_y + row * (bh + gap),
            w: bw,
            h: bh,
            accent_bgra: accent,
            action,
        });
    }

    let right_defs: [(&str, [u8; 4], ButtonAction); 6] = [
        ("HOP", [0x60, 0xe8, 0xff, 0xff], ButtonAction::Motion(MotionId::Hop)),
        ("NOD", [0x80, 0xff, 0x60, 0xff], ButtonAction::Motion(MotionId::Nod)),
        ("TILT", [0xff, 0xc0, 0x50, 0xff], ButtonAction::Motion(MotionId::Tilt)),
        ("WIND", [0xf0, 0xd0, 0x40, 0xff], ButtonAction::Motion(MotionId::Breeze)),
        ("TALK", [0x70, 0x80, 0xff, 0xff], ButtonAction::Motion(MotionId::Talk)),
        ("WIRE", [0xc8, 0x88, 0xff, 0xff], ButtonAction::Wire),
    ];
    for (i, (label, accent, action)) in right_defs.into_iter().enumerate() {
        let col = (i % 2) as i32;
        let row = (i / 2) as i32;
        btns.push(TouchButton {
            label,
            x: right_x + col * (bw + gap),
            y: top_y + row * (bh + gap),
            w: bw,
            h: bh,
            accent_bgra: accent,
            action,
        });
    }
    let bg_w = scale_i32(232.0, scale);
    let bg_h = scale_i32(96.0, scale);
    btns.push(TouchButton {
        label: "BG",
        x: w - margin_x - bg_w,
        y: scale_i32(36.0, scale),
        w: bg_w,
        h: bg_h,
        accent_bgra: [0xa0, 0xd8, 0xff, 0xff],
        action: ButtonAction::CycleBg,
    });
    btns
}

struct OffscreenGaksi {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: AvatarRenderer,
    tex: wgpu::Texture,
    view: wgpu::TextureView,
    readback: wgpu::Buffer,
    width: u32,
    height: u32,
    padded_bpr: u32,
    out_bgra: Vec<u8>,
}

impl OffscreenGaksi {
    fn new(
        pkg: &gaksi_model::LoadedPackage,
        sim: &RigSimulation,
        width: u32,
        height: u32,
    ) -> Result<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .context("failed to acquire wgpu adapter")?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .context("failed to acquire wgpu device")?;

        let format = wgpu::TextureFormat::Bgra8Unorm;
        let renderer = AvatarRenderer::new(&device, &queue, &pkg.parts, sim, format);

        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("wisecoco-gaksi-target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());

        let unpadded_bpr = width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bpr = unpadded_bpr.div_ceil(align) * align;
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wisecoco-gaksi-readback"),
            size: u64::from(padded_bpr) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        Ok(Self {
            device,
            queue,
            renderer,
            tex,
            view,
            readback,
            width,
            height,
            padded_bpr,
            out_bgra: vec![0u8; (unpadded_bpr * height) as usize],
        })
    }

    fn render(&mut self, sim: &mut RigSimulation) -> Result<&[u8]> {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("wisecoco-gaksi-encoder"),
            });
        self.renderer.render_to_view(
            &self.queue,
            &mut encoder,
            &self.view,
            [f64::from(self.width), f64::from(self.height)],
            sim,
            [0.0; 3],
        );
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.padded_bpr),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(std::iter::once(encoder.finish()));

        let slice = self.readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .context("wgpu poll failed")?;
        rx.recv()
            .context("readback channel dropped")?
            .context("readback map failed")?;

        let mapped = slice
            .get_mapped_range()
            .context("failed to map readback range")?;
        let unpadded = (self.width * 4) as usize;
        for row in 0..self.height as usize {
            let s = row * self.padded_bpr as usize;
            let d = row * unpadded;
            self.out_bgra[d..d + unpadded].copy_from_slice(&mapped[s..s + unpadded]);
        }
        drop(mapped);
        self.readback.unmap();
        Ok(&self.out_bgra)
    }
}

fn draw_chrome(
    canvas: &mut Canvas<'_>,
    buttons: &[TouchButton],
    sim: &RigSimulation,
    pressed: Option<usize>,
    scale: f64,
    hud_text: &str,
) {
    let w = canvas.width as i32;
    let h = canvas.height as i32;
    let bar_h = scale_i32(8.0, scale).max(2);
    let accent_w = scale_i32(12.0, scale).max(3);
    let border_t = scale_i32(4.0, scale).max(1);
    let text_scale_lg = scale_i32(6.0, scale).max(2);
    let text_scale_sm = scale_i32(4.0, scale).max(2);

    canvas.fill_rect(0, 0, w, h, [0x1a, 0x12, 0x0e, 0xff]);
    canvas.fill_rect(0, 0, w, bar_h, [0xe8, 0x9b, 0x38, 0xff]);
    canvas.fill_rect(0, h - bar_h, w, bar_h, [0x58, 0xb4, 0x28, 0xff]);

    // Top-left header with live resolution & FPS
    canvas.draw_text(
        hud_text,
        scale_i32(88.0, scale),
        scale_i32(48.0, scale),
        text_scale_sm,
        [0xd0, 0xd8, 0xe4, 0xff],
    );

    for (idx, btn) in buttons.iter().enumerate() {
        let is_selected = match btn.action {
            ButtonAction::Expr(e) => sim.expr == e,
            ButtonAction::Motion(MotionId::Talk) => sim.talking,
            ButtonAction::Wire => sim.wire,
            _ => false,
        };
        let is_pressed = pressed == Some(idx);
        let fill = if is_pressed {
            [0x4a, 0x3a, 0x30, 0xff]
        } else if is_selected {
            [0x34, 0x28, 0x20, 0xff]
        } else {
            [0x24, 0x1b, 0x15, 0xff]
        };
        canvas.fill_rect(btn.x, btn.y, btn.w, btn.h, fill);
        canvas.fill_rect(btn.x, btn.y, accent_w, btn.h, btn.accent_bgra);
        let border = if is_selected || is_pressed {
            btn.accent_bgra
        } else {
            [0x3c, 0x30, 0x28, 0xff]
        };
        canvas.stroke_rect(btn.x, btn.y, btn.w, btn.h, border_t, border);
        let ts = if btn.h < scale_i32(120.0, scale) {
            text_scale_sm
        } else {
            text_scale_lg
        };
        canvas.draw_text_centered(
            btn.label,
            btn.x + btn.w / 2 + accent_w / 3,
            btn.y + btn.h / 2,
            ts,
            [0xf2, 0xf4, 0xf8, 0xff],
        );
    }
}

fn cycle_background(bg: BackgroundMode) -> BackgroundMode {
    match bg {
        BackgroundMode::Dark => BackgroundMode::Studio,
        BackgroundMode::Studio => BackgroundMode::Green,
        BackgroundMode::Green => BackgroundMode::Dark,
        BackgroundMode::Transparent => BackgroundMode::Dark,
    }
}

fn main() -> Result<()> {
    let cfg = parse_args()?;
    // SAFETY: Async-signal-safe atomic flag handler for clean SIGINT exit.
    unsafe {
        libc::signal(libc::SIGINT, handle_sigint as *const () as libc::sighandler_t);
    }

    let scale = cfg.scale;
    let req_w = (BASE_WIDTH * scale).round().max(1.0) as usize;
    let req_h = (BASE_HEIGHT * scale).round().max(1.0) as usize;

    println!("Loading character: {}", cfg.character.display());
    let zip_bytes = std::fs::read(&cfg.character)
        .with_context(|| format!("failed to read {}", cfg.character.display()))?;
    let slug = cfg
        .character
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("rs-homin");
    let pkg = load_package_from_zip_bytes(slug, &zip_bytes)
        .with_context(|| format!("failed to load gaksi package {}", cfg.character.display()))?;
    println!("Loaded `{}` ({} parts)", pkg.slug, pkg.parts.len());

    let mut sim = RigSimulation::from_model(&pkg.spec);
    sim.bg = BackgroundMode::Dark;
    sim.set_mode(RigMode::Follow);
    sim.zoom = 1.05;

    let avatar_w = scale_i32(1520.0, scale).max(160) as u32;
    let avatar_h = (req_h as u32)
        .saturating_sub(scale_i32(32.0, scale).max(4) as u32)
        .max(160);
    let mut gaksi = OffscreenGaksi::new(&pkg, &sim, avatar_w, avatar_h)?;
    println!(
        "Initialized offscreen wgpu renderer ({avatar_w}x{avatar_h} Bgra8Unorm, scale={scale:.2})"
    );

    let mut fb = FramebufferClient::connect_exclusive(&cfg.socket, req_w, req_h)
        .context("failed to connect to wisecoco-bard")?;
    let w = fb.spec.width;
    let h = fb.spec.height;
    let stride = fb.spec.bytes_per_row;
    let mut touch = TouchSubscriber::connect(&cfg.socket).context("failed to subscribe touch")?;

    let buttons = build_buttons(w, h, scale);
    let min_drag_x = scale_i32(1040.0, scale);
    let border_t = scale_i32(4.0, scale).max(1);
    let ripple_t = scale_i32(4.0, scale).max(1);

    let mut avatar_x: i32 = (w as i32 - avatar_w as i32) / 2;
    let avatar_y: i32 = (h as i32 - avatar_h as i32) / 2;

    let mut active: HashMap<u8, (f64, f64)> = HashMap::new();
    let mut ripples: Vec<(i32, i32, Instant, [u8; 4])> = Vec::new();
    let mut pressed_btn: Option<usize> = None;
    let mut drag_avatar_offset: Option<i32> = None;
    let mut prev_pinch_span: Option<f64> = None;
    let mut last_touch_at = Instant::now() - Duration::from_secs(10);

    let frame_interval = Duration::from_secs_f64(1.0 / cfg.fps.max(1) as f64);
    let start = Instant::now();
    let mut last_tick = start;
    let mut frames: u64 = 0;
    let mut fps_window_start = start;
    let mut fps_window_frames: u64 = 0;
    let mut display_fps: f64 = 0.0;

    println!(
        "Running rs-homin on Wisecoco {w}x{h} (scale={scale:.2})! Tap character to hop, touch anywhere for gaze, use side pads."
    );

    while !STOP.load(Ordering::Relaxed) {
        let now = Instant::now();
        if cfg.duration_sec > 0.0 && now.duration_since(start).as_secs_f64() >= cfg.duration_sec {
            break;
        }
        let dt = now.duration_since(last_tick).as_secs_f64();
        last_tick = now;

        for frame in touch.poll_frames()? {
            pressed_btn = None;
            for c in frame.contacts {
                let px = (c.norm_x * w as f64) as i32;
                let py = (c.norm_y * h as f64) as i32;
                if c.is_ended() {
                    active.remove(&c.id);
                    if active.is_empty() {
                        drag_avatar_offset = None;
                        prev_pinch_span = None;
                    }
                } else if c.phase == 0 {
                    active.insert(c.id, (c.norm_x, c.norm_y));
                    last_touch_at = now;
                    ripples.push((px, py, now, [0x60, 0xd8, 0xff, 0xff]));

                    if let Some(bi) = buttons.iter().position(|b| b.contains(px, py)) {
                        pressed_btn = Some(bi);
                        match buttons[bi].action {
                            ButtonAction::Expr(expr) => sim.set_expression(expr),
                            ButtonAction::Motion(motion) => sim.play_motion(motion),
                            ButtonAction::Wire => sim.wire = !sim.wire,
                            ButtonAction::CycleBg => sim.bg = cycle_background(sim.bg),
                        }
                    } else if px >= avatar_x
                        && px < avatar_x + avatar_w as i32
                        && py >= avatar_y
                        && py < avatar_y + avatar_h as i32
                    {
                        sim.trigger_click_hop();
                        drag_avatar_offset = Some(px - avatar_x);
                    }
                } else {
                    active.insert(c.id, (c.norm_x, c.norm_y));
                    last_touch_at = now;
                    if let Some(offset) = drag_avatar_offset
                        && active.len() == 1
                    {
                        let max_x = w as i32 - min_drag_x - avatar_w as i32;
                        avatar_x = (px - offset).clamp(min_drag_x, max_x.max(min_drag_x));
                    }
                }
            }

            if active.len() == 2 {
                let pts: Vec<(f64, f64)> = active.values().copied().collect();
                let dx = pts[0].0 - pts[1].0;
                let dy = pts[0].1 - pts[1].1;
                let span = (dx * dx + dy * dy).sqrt();
                if let Some(prev) = prev_pinch_span {
                    let delta = (span - prev) * 2.5;
                    sim.zoom = (sim.zoom + delta).clamp(0.6, 2.2);
                }
                prev_pinch_span = Some(span);
            } else {
                prev_pinch_span = None;
            }
        }

        if let Some(&(nx, ny)) = active.values().next() {
            let lx = nx * w as f64 - f64::from(avatar_x);
            let ly = ny * h as f64 - f64::from(avatar_y);
            sim.pointer = Some(PointerInput::Screen([lx, ly]));
        } else if now.duration_since(last_touch_at) > Duration::from_secs(3) {
            sim.pointer = None;
        }

        sim.update(dt, [f64::from(avatar_w), f64::from(avatar_h)], [0.0; 3]);
        let avatar_pixels = gaksi.render(&mut sim)?;

        let hud = format!("RS-HOMIN  {w}X{h}  FPS:{display_fps:4.1}");
        let buf = fb.back_buffer();
        let mut canvas = Canvas {
            buf,
            stride,
            width: w,
            height: h,
        };
        draw_chrome(&mut canvas, &buttons, &sim, pressed_btn, scale, &hud);
        canvas.blit_bgra(
            avatar_x,
            avatar_y,
            avatar_pixels,
            avatar_w as usize,
            avatar_h as usize,
        );
        canvas.stroke_rect(
            avatar_x,
            avatar_y,
            avatar_w as i32,
            avatar_h as i32,
            border_t,
            [0x3c, 0x30, 0x28, 0xff],
        );

        ripples.retain(|&(rx, ry, born, color)| {
            let age = now.duration_since(born).as_secs_f64();
            if age < 0.45 {
                let r = scale_i32(24.0 + age * 220.0, scale).max(3);
                canvas.draw_circle_outline(rx, ry, r, ripple_t, color);
                true
            } else {
                false
            }
        });

        fb.commit(vec![DirtyRect {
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
