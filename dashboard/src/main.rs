mod config;
mod gaksi;
mod ipc;
mod keyboard;
mod layout;
mod renderer;
mod sysinfo;
mod text;
mod usage;
mod weather;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};
use chrono::{Local, Timelike};
use config::{
    DashboardConfig, GaksiEntry, default_config_path, discover_backgrounds,
    discover_gaksi_characters, load_or_init, parse_hex_rgb, save_atomic,
};
use gaksi::{OffscreenGaksi, composite_premul_bgra_over_bg};
use ipc::{DirtyRect, FramebufferClient, TouchSubscriber, default_socket_path};
use keyboard::{FnMode, KeyAction, KeyboardInjector, TextMode};
use layout::{Layout, Rect};
use renderer::{
    BackgroundCache, bgra_to_rgba_png, copy_rect, draw_antigravity_card, draw_clock_weather_card,
    draw_grokbuild_card, draw_macro_card, draw_system_card, draw_touch_ripple,
};
use sysinfo::{SystemCollector, SystemSnapshot};
use text::FontEngine;
use usage::{AntigravityUsage, GrokUsage, fetch_antigravity, fetch_grokbuild};
use weather::{WeatherSnapshot, fetch_weather};

const BASE_WIDTH: f64 = 3840.0;
const BASE_HEIGHT: f64 = 1100.0;
const DEBOUNCE: Duration = Duration::from_millis(120);
const FLASH_DURATION: Duration = Duration::from_millis(220);
const RIPPLE_DURATION: Duration = Duration::from_millis(420);

static STOP: AtomicBool = AtomicBool::new(false);
static DISPLAY_ACTIVE: AtomicBool = AtomicBool::new(true);

extern "C" fn handle_stop_signal(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

struct CliArgs {
    config_path: PathBuf,
    socket: String,
    scale: f64,
    fps: u32,
    duration_sec: f64,
    dry_run: bool,
    prompt_ax: bool,
    fn_mode: FnMode,
    text_mode: TextMode,
    key_delay_ms: u64,
    render_png: Option<PathBuf>,
    bench_frames: Option<usize>,
    bg_override: Option<String>,
    tab_override: Option<String>,
}

fn parse_scale(raw: &str) -> Result<f64> {
    let s: f64 = raw.parse().context("invalid --scale value")?;
    if !s.is_finite() || !(0.25..=1.0).contains(&s) {
        anyhow::bail!("--scale must be between 0.25 and 1.0 (got {s})");
    }
    Ok(s)
}

fn parse_args() -> Result<CliArgs> {
    let mut cli = CliArgs {
        config_path: default_config_path(),
        socket: default_socket_path().to_string_lossy().into_owned(),
        scale: 1.0,
        fps: 60,
        duration_sec: 0.0,
        dry_run: false,
        prompt_ax: false,
        fn_mode: FnMode::Flags,
        text_mode: TextMode::Unicode,
        key_delay_ms: 12,
        render_png: None,
        bench_frames: None,
        bg_override: None,
        tab_override: None,
    };

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if let Some(v) = arg.strip_prefix("--scale=") {
            cli.scale = parse_scale(v)?;
            continue;
        }
        if let Some(v) = arg.strip_prefix("--fn-mode=") {
            cli.fn_mode = FnMode::parse(v).map_err(|e| anyhow::anyhow!(e))?;
            continue;
        }
        if let Some(v) = arg.strip_prefix("--text-mode=") {
            cli.text_mode = TextMode::parse(v).map_err(|e| anyhow::anyhow!(e))?;
            continue;
        }
        match arg.as_str() {
            "--config" => {
                cli.config_path = PathBuf::from(args.next().context("missing --config value")?);
            }
            "--socket" => cli.socket = args.next().context("missing --socket value")?,
            "--scale" => cli.scale = parse_scale(&args.next().context("missing --scale value")?)?,
            "--fps" => {
                cli.fps = args
                    .next()
                    .context("missing --fps value")?
                    .parse()
                    .context("invalid --fps")?;
            }
            "--duration" => {
                cli.duration_sec = args
                    .next()
                    .context("missing --duration value")?
                    .parse()
                    .context("invalid --duration")?;
            }
            "--fn-mode" => {
                cli.fn_mode = FnMode::parse(&args.next().context("missing --fn-mode value")?)
                    .map_err(|e| anyhow::anyhow!(e))?;
            }
            "--text-mode" => {
                cli.text_mode = TextMode::parse(&args.next().context("missing --text-mode value")?)
                    .map_err(|e| anyhow::anyhow!(e))?;
            }
            "--key-delay-ms" => {
                cli.key_delay_ms = args
                    .next()
                    .context("missing --key-delay-ms value")?
                    .parse()
                    .context("invalid --key-delay-ms")?;
            }
            "--render-png" => {
                cli.render_png = Some(PathBuf::from(
                    args.next().context("missing --render-png value")?,
                ));
            }
            "--bench-frames" => {
                cli.bench_frames = Some(
                    args.next()
                        .context("missing --bench-frames value")?
                        .parse()
                        .context("invalid --bench-frames")?,
                );
            }
            "--bg" => cli.bg_override = Some(args.next().context("missing --bg value")?),
            "--tab" => cli.tab_override = Some(args.next().context("missing --tab value")?),
            "--prompt-ax" => cli.prompt_ax = true,
            "--dry-run" => cli.dry_run = true,
            "-h" | "--help" => {
                println!(
                    "wisecoco-dashboard [options]\n\
                     \n\
                     Options:\n\
                     \x20 --config <path>          YAML config path (default: ~/.config/wisecoco14/dashboard.yaml)\n\
                     \x20 --socket <path>          wisecoco-bard IPC socket path\n\
                     \x20 --scale <0.25..=1.0>     Framebuffer scale relative to 3840x1100 (default: 1.0)\n\
                     \x20 --fps <n>                Target render FPS (default: 60)\n\
                     \x20 --fn-mode <mode>         Fn key mode: flags | key | double\n\
                     \x20 --text-mode <mode>       Text injection: unicode | keycode\n\
                     \x20 --key-delay-ms <ms>      Inter-character delay (default: 12)\n\
                     \x20 --duration <sec>         Exit after N seconds (0 = until Ctrl+C)\n\
                     \x20 --prompt-ax              Prompt for macOS Accessibility trust\n\
                     \x20 --dry-run                Log macro actions without posting CGEvents\n\
                     \x20 --render-png <path>      Render a single offline frame to PNG and exit\n\
                     \x20 --bench-frames <n>       Run headless N-frame FPS benchmark and exit\n\
                     \x20 --bg <filename>          Override background image filename\n\
                     \x20 --tab <id>               Override active macro tab id"
                );
                std::process::exit(0);
            }
            other => anyhow::bail!("unknown argument: {other}"),
        }
    }
    Ok(cli)
}

#[derive(Default)]
struct WakeSignal {
    lock: Mutex<bool>,
    cvar: Condvar,
}

impl WakeSignal {
    fn notify(&self) {
        if let Ok(mut flag) = self.lock.lock() {
            *flag = true;
            self.cvar.notify_all();
        }
    }

    fn wait_timeout(&self, dur: Duration) -> bool {
        let Ok(mut flag) = self.lock.lock() else {
            return false;
        };
        if *flag {
            *flag = false;
            return true;
        }
        let (mut guard, _) = self
            .cvar
            .wait_timeout(flag, dur)
            .unwrap_or_else(|e| e.into_inner());
        let woken = *guard;
        *guard = false;
        woken
    }
}

struct SharedState {
    sys: SystemSnapshot,
    sys_rev: u64,
    weather: WeatherSnapshot,
    weather_rev: u64,
    agy: AntigravityUsage,
    agy_rev: u64,
    grok: GrokUsage,
    grok_rev: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TouchTarget {
    Tab(usize),
    Button(usize),
    GaksiStage,
    WeatherCard,
    UsageCard,
}

fn hit_test(layout: &Layout, px: i32, py: i32) -> Option<TouchTarget> {
    for (i, r) in layout.tabs.iter().enumerate() {
        if r.contains(px, py) {
            return Some(TouchTarget::Tab(i));
        }
    }
    for (i, r) in layout.buttons.iter().enumerate() {
        if r.contains(px, py) {
            return Some(TouchTarget::Button(i));
        }
    }
    if layout.clock_weather.contains(px, py) {
        return Some(TouchTarget::WeatherCard);
    }
    if layout.usage_ag.contains(px, py) || layout.usage_grok.contains(px, py) {
        return Some(TouchTarget::UsageCard);
    }
    if layout.gaksi_stage.contains(px, py) {
        return Some(TouchTarget::GaksiStage);
    }
    None
}

struct Ripple {
    x: i32,
    y: i32,
    born: Instant,
    color: [u8; 3],
}

impl Ripple {
    fn bounds(&self, s: f32, max_w: i32, max_h: i32) -> Rect {
        let r = (72.0 * s).ceil() as i32;
        Rect {
            x: self.x - r,
            y: self.y - r,
            w: r * 2,
            h: r * 2,
        }
        .clamp_to(max_w, max_h)
    }
}

fn load_bg_or_fallback(path: Option<&Path>, w: usize, h: usize) -> BackgroundCache {
    if let Some(p) = path {
        match BackgroundCache::load(p, w, h) {
            Ok(cache) => return cache,
            Err(e) => eprintln!("WARN: background load failed ({}): {e:#}", p.display()),
        }
    }
    BackgroundCache::solid_fallback(w, h)
}

fn find_bg_index(entries: &[config::ArtworkEntry], current: &str) -> usize {
    entries
        .iter()
        .position(|e| e.filename == current)
        .unwrap_or(0)
}

fn find_gaksi_index(entries: &[GaksiEntry], current: &str) -> usize {
    entries
        .iter()
        .position(|e| e.filename == current)
        .unwrap_or(0)
}

fn file_mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok()?.modified().ok()
}

fn spawn_keyboard_worker(
    dry_run: bool,
    fn_mode: FnMode,
    text_mode: TextMode,
    key_delay_ms: u64,
) -> mpsc::Sender<KeyAction> {
    let (tx, rx) = mpsc::channel::<KeyAction>();
    thread::Builder::new()
        .name("wisecoco-kbd".to_string())
        .spawn(move || {
            let injector = match KeyboardInjector::new(dry_run, fn_mode, text_mode, key_delay_ms) {
                Ok(inj) => inj,
                Err(e) => {
                    eprintln!("[macro] failed to init keyboard injector: {e}");
                    return;
                }
            };
            while let Ok(action) = rx.recv() {
                if STOP.load(Ordering::Relaxed) {
                    break;
                }
                match injector.send(&action) {
                    Ok(steps) => println!("[macro] sent {action} ({} steps)", steps.len()),
                    Err(e) => eprintln!("[macro] ERROR sending {action}: {e}"),
                }
            }
        })
        .expect("failed to spawn keyboard worker");
    tx
}

fn spawn_telemetry_thread(shared: Arc<Mutex<SharedState>>) {
    thread::Builder::new()
        .name("wisecoco-sysinfo".to_string())
        .spawn(move || {
            let mut collector = SystemCollector::new();
            // Short pause after priming so first tick reports a real CPU delta.
            thread::sleep(Duration::from_millis(250));
            while !STOP.load(Ordering::Relaxed) {
                if DISPLAY_ACTIVE.load(Ordering::Relaxed) {
                    let snap = collector.sample();
                    if let Ok(mut st) = shared.lock() {
                        st.sys = snap;
                        st.sys_rev = st.sys_rev.wrapping_add(1);
                    }
                }
                thread::sleep(Duration::from_secs(1));
            }
        })
        .expect("failed to spawn telemetry thread");
}

fn spawn_weather_thread(
    shared: Arc<Mutex<SharedState>>,
    cfg_rx: Arc<Mutex<config::WeatherConfig>>,
    wake: Arc<WakeSignal>,
) {
    thread::Builder::new()
        .name("wisecoco-weather".to_string())
        .spawn(move || {
            let mut last_fetched: Option<Instant> = None;
            let mut forced_wake = true;
            while !STOP.load(Ordering::Relaxed) {
                if !DISPLAY_ACTIVE.load(Ordering::Relaxed) {
                    if wake.wait_timeout(Duration::from_secs(5)) {
                        forced_wake = true;
                    }
                    continue;
                }
                let wcfg = match cfg_rx.lock() {
                    Ok(c) => c.clone(),
                    Err(_) => break,
                };
                let interval = Duration::from_secs(wcfg.poll_interval_sec.max(30));
                let due = forced_wake || last_fetched.is_none_or(|t| t.elapsed() >= interval);
                if due {
                    forced_wake = false;
                    match fetch_weather(&wcfg) {
                        Ok(snap) => {
                            if let Ok(mut st) = shared.lock() {
                                st.weather = snap;
                                st.weather_rev = st.weather_rev.wrapping_add(1);
                            }
                        }
                        Err(e) => {
                            eprintln!("[weather] fetch error: {e:#}");
                            if let Ok(mut st) = shared.lock() {
                                st.weather.stale = true;
                                st.weather_rev = st.weather_rev.wrapping_add(1);
                            }
                        }
                    }
                    last_fetched = Some(Instant::now());
                }
                let wait = last_fetched
                    .map(|t| interval.saturating_sub(t.elapsed()))
                    .unwrap_or(interval)
                    .max(Duration::from_secs(1));
                if wake.wait_timeout(wait) {
                    forced_wake = true;
                }
            }
        })
        .expect("failed to spawn weather thread");
}

fn spawn_usage_thread(
    shared: Arc<Mutex<SharedState>>,
    cfg_rx: Arc<Mutex<config::UsageConfig>>,
    wake: Arc<WakeSignal>,
) {
    thread::Builder::new()
        .name("wisecoco-usage".to_string())
        .spawn(move || {
            let mut last_fetched: Option<Instant> = None;
            let mut forced_wake = true;
            while !STOP.load(Ordering::Relaxed) {
                if !DISPLAY_ACTIVE.load(Ordering::Relaxed) {
                    if wake.wait_timeout(Duration::from_secs(5)) {
                        forced_wake = true;
                    }
                    continue;
                }
                let ucfg = match cfg_rx.lock() {
                    Ok(c) => c.clone(),
                    Err(_) => break,
                };
                let interval = Duration::from_secs(ucfg.poll_interval_sec.max(15));
                let due = forced_wake || last_fetched.is_none_or(|t| t.elapsed() >= interval);
                if due {
                    forced_wake = false;
                    let agy_res = fetch_antigravity(&ucfg.antigravity, ucfg.timeout_sec);
                    let grok_res = fetch_grokbuild(&ucfg.grokbuild, ucfg.timeout_sec);
                    if let Ok(mut st) = shared.lock() {
                        match agy_res {
                            Ok(u) => {
                                st.agy = u;
                                st.agy_rev = st.agy_rev.wrapping_add(1);
                            }
                            Err(e) => {
                                eprintln!("[usage] agy error: {e:#}");
                                if st.agy.groups.is_empty() {
                                    st.agy.error = Some("agy 조회 실패".to_string());
                                }
                                st.agy.stale = true;
                                st.agy_rev = st.agy_rev.wrapping_add(1);
                            }
                        }
                        match grok_res {
                            Ok(u) => {
                                st.grok = u;
                                st.grok_rev = st.grok_rev.wrapping_add(1);
                            }
                            Err(e) => {
                                eprintln!("[usage] grok error: {e:#}");
                                if st.grok.resets_at_local == "-" {
                                    st.grok.error = Some("grok 조회 실패".to_string());
                                }
                                st.grok.stale = true;
                                st.grok_rev = st.grok_rev.wrapping_add(1);
                            }
                        }
                    }
                    last_fetched = Some(Instant::now());
                }
                let wait = last_fetched
                    .map(|t| interval.saturating_sub(t.elapsed()))
                    .unwrap_or(interval)
                    .max(Duration::from_secs(1));
                if wake.wait_timeout(wait) {
                    forced_wake = true;
                }
            }
        })
        .expect("failed to spawn usage thread");
}

fn push_dirty(list: &mut Vec<Rect>, rect: Rect, max_w: i32, max_h: i32) {
    let c = rect.clamp_to(max_w, max_h);
    if c.w > 0 && c.h > 0 {
        list.push(c);
    }
}

fn render_offline_png(
    out_path: &Path,
    cfg: &DashboardConfig,
    scale: f64,
) -> Result<()> {
    let w = (BASE_WIDTH * scale).round().max(320.0) as usize;
    let h = (BASE_HEIGHT * scale).round().max(120.0) as usize;
    let layout = Layout::new(
        w,
        h,
        cfg.macros.tabs.len(),
        cfg.macros.grid.columns,
        cfg.macros.grid.rows,
    );
    let mut fonts = FontEngine::load(cfg.display.font_path.as_deref())?;
    println!("Loaded font: {}", fonts.loaded_path.display());

    let bgs = discover_backgrounds(&cfg.background);
    let bg_idx = find_bg_index(&bgs, &cfg.background.current);
    let bg = load_bg_or_fallback(bgs.get(bg_idx).map(|e| e.path.as_path()), w, h);

    let gaksis = discover_gaksi_characters(&cfg.gaksi);
    let g_idx = find_gaksi_index(&gaksis, &cfg.gaksi.current);
    let mut gaksi_renderer = gaksis
        .get(g_idx)
        .and_then(|e| {
            OffscreenGaksi::new(&e.path, layout.gaksi_stage.w as u32, layout.gaksi_stage.h as u32)
                .map_err(|err| eprintln!("WARN: gaksi init failed: {err:#}"))
                .ok()
        });

    let mut collector = SystemCollector::new();
    thread::sleep(Duration::from_millis(300));
    let sys = collector.sample();
    let weather = fetch_weather(&cfg.weather).unwrap_or_else(|e| {
        eprintln!("WARN: weather fetch failed in offline render: {e:#}");
        WeatherSnapshot::placeholder(&cfg.weather.display_name)
    });
    let agy = fetch_antigravity(&cfg.usage.antigravity, cfg.usage.timeout_sec).unwrap_or_else(|e| {
        eprintln!("WARN: agy usage failed in offline render: {e:#}");
        AntigravityUsage {
            error: Some("agy 조회 실패".to_string()),
            ..AntigravityUsage::default()
        }
    });
    let grok = fetch_grokbuild(&cfg.usage.grokbuild, cfg.usage.timeout_sec).unwrap_or_else(|e| {
        eprintln!("WARN: grok usage failed in offline render: {e:#}");
        GrokUsage {
            error: Some("grok 조회 실패".to_string()),
            ..GrokUsage::default()
        }
    });

    let mut frame = bg.clean_bgra.clone();
    let now = Local::now();
    let active_tab_idx = cfg.active_tab_index();
    let theme = cfg.display.glass_theme();
    draw_clock_weather_card(&mut frame, &bg, &layout, &mut fonts, now, &weather, theme);
    draw_system_card(&mut frame, &bg, &layout, &mut fonts, &sys, theme);
    draw_antigravity_card(&mut frame, &bg, &layout, &mut fonts, &agy, theme);
    draw_grokbuild_card(&mut frame, &bg, &layout, &mut fonts, &grok, theme);
    draw_macro_card(
        &mut frame,
        &bg,
        &layout,
        &mut fonts,
        &cfg.macros.tabs,
        active_tab_idx,
        None,
        None,
        theme,
    );

    if let Some(g) = &mut gaksi_renderer {
        let (gw, gh) = (g.width as usize, g.height as usize);
        let pixels = g.render(0.016)?;
        composite_premul_bgra_over_bg(
            &mut frame,
            bg.stride,
            w,
            h,
            &bg.clean_bgra,
            bg.stride,
            layout.gaksi_stage.x,
            layout.gaksi_stage.y,
            pixels,
            gw,
            gh,
        );
    }

    bgra_to_rgba_png(&frame, w, h, out_path)?;
    println!("Saved offline dashboard render to {} ({w}x{h})", out_path.display());
    Ok(())
}

fn run_bench(cfg: &DashboardConfig, scale: f64, frames: usize) -> Result<()> {
    let w = (BASE_WIDTH * scale).round().max(320.0) as usize;
    let h = (BASE_HEIGHT * scale).round().max(120.0) as usize;
    let layout = Layout::new(
        w,
        h,
        cfg.macros.tabs.len(),
        cfg.macros.grid.columns,
        cfg.macros.grid.rows,
    );
    let mut fonts = FontEngine::load(cfg.display.font_path.as_deref())?;
    let bgs = discover_backgrounds(&cfg.background);
    let bg_idx = find_bg_index(&bgs, &cfg.background.current);
    let bg = load_bg_or_fallback(bgs.get(bg_idx).map(|e| e.path.as_path()), w, h);

    let gaksis = discover_gaksi_characters(&cfg.gaksi);
    let g_idx = find_gaksi_index(&gaksis, &cfg.gaksi.current);
    let mut gaksi_renderer = OffscreenGaksi::new(
        &gaksis.get(g_idx).context("no gaksi character found")?.path,
        layout.gaksi_stage.w as u32,
        layout.gaksi_stage.h as u32,
    )?;

    let mut collector = SystemCollector::new();
    let sys = collector.sample();
    let weather = WeatherSnapshot::placeholder(&cfg.weather.display_name);
    let agy = AntigravityUsage::default();
    let grok = GrokUsage::default();

    let mut ui_layer = bg.clean_bgra.clone();
    let mut fb_sim = bg.clean_bgra.clone();
    let now = Local::now();
    let theme = cfg.display.glass_theme();
    draw_clock_weather_card(&mut ui_layer, &bg, &layout, &mut fonts, now, &weather, theme);
    draw_system_card(&mut ui_layer, &bg, &layout, &mut fonts, &sys, theme);
    draw_antigravity_card(&mut ui_layer, &bg, &layout, &mut fonts, &agy, theme);
    draw_grokbuild_card(&mut ui_layer, &bg, &layout, &mut fonts, &grok, theme);
    draw_macro_card(
        &mut ui_layer,
        &bg,
        &layout,
        &mut fonts,
        &cfg.macros.tabs,
        cfg.active_tab_index(),
        None,
        None,
        theme,
    );

    let (gw, gh) = (gaksi_renderer.width as usize, gaksi_renderer.height as usize);
    // Warm up 5 frames
    for _ in 0..5 {
        let pixels = gaksi_renderer.render(1.0 / 60.0)?;
        composite_premul_bgra_over_bg(
            &mut fb_sim,
            bg.stride,
            w,
            h,
            &bg.clean_bgra,
            bg.stride,
            layout.gaksi_stage.x,
            layout.gaksi_stage.y,
            pixels,
            gw,
            gh,
        );
    }

    let mut samples_ms = Vec::with_capacity(frames);
    for i in 0..frames {
        let t0 = Instant::now();
        // Simulate 1 Hz clock+system card redraw on every 60th frame.
        if i % 60 == 0 {
            draw_clock_weather_card(
                &mut ui_layer,
                &bg,
                &layout,
                &mut fonts,
                Local::now(),
                &weather,
                theme,
            );
            draw_system_card(&mut ui_layer, &bg, &layout, &mut fonts, &sys, theme);
            copy_rect(&mut fb_sim, bg.stride, &ui_layer, bg.stride, layout.clock_weather, w, h);
            copy_rect(&mut fb_sim, bg.stride, &ui_layer, bg.stride, layout.system, w, h);
        }
        let pixels = gaksi_renderer.render(1.0 / 60.0)?;
        composite_premul_bgra_over_bg(
            &mut fb_sim,
            bg.stride,
            w,
            h,
            &bg.clean_bgra,
            bg.stride,
            layout.gaksi_stage.x,
            layout.gaksi_stage.y,
            pixels,
            gw,
            gh,
        );
        samples_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }

    samples_ms.sort_by(|a, b| a.total_cmp(b));
    let sum: f64 = samples_ms.iter().sum();
    let avg = sum / samples_ms.len().max(1) as f64;
    let p95 = samples_ms[(samples_ms.len() as f64 * 0.95) as usize % samples_ms.len()];
    let min = samples_ms.first().copied().unwrap_or(0.0);
    let max = samples_ms.last().copied().unwrap_or(0.0);
    let fps = 1000.0 / avg.max(0.001);
    println!(
        "Bench {w}x{h} ({frames} frames): avg={avg:.2}ms ({fps:.1} fps), p95={p95:.2}ms, min={min:.2}ms, max={max:.2}ms"
    );
    Ok(())
}

fn sleep_interruptible(dur: Duration) {
    let deadline = Instant::now() + dur;
    while !STOP.load(Ordering::Relaxed) && Instant::now() < deadline {
        let rem = deadline.saturating_duration_since(Instant::now());
        thread::sleep(rem.min(Duration::from_millis(50)));
    }
}

fn connect_with_retry(
    socket_path: &str,
    req_w: usize,
    req_h: usize,
    start: Instant,
    duration_sec: f64,
) -> Option<(FramebufferClient, TouchSubscriber)> {
    let mut logged_wait = false;
    while !STOP.load(Ordering::Relaxed) {
        if duration_sec > 0.0 && start.elapsed().as_secs_f64() >= duration_sec {
            return None;
        }
        match FramebufferClient::connect_exclusive(socket_path, req_w, req_h) {
            Ok(fb) => match TouchSubscriber::connect(socket_path) {
                Ok(touch) => {
                    if logged_wait {
                        println!("[ipc] connected to wisecoco-bard at {socket_path}");
                    }
                    return Some((fb, touch));
                }
                Err(e) => {
                    if !logged_wait {
                        eprintln!("[ipc] touch subscribe failed ({e}); waiting for wisecoco-bard...");
                        logged_wait = true;
                    }
                }
            },
            Err(e) => {
                if !logged_wait {
                    eprintln!("[ipc] waiting for wisecoco-bard at {socket_path} ({e})...");
                    logged_wait = true;
                }
            }
        }
        sleep_interruptible(Duration::from_millis(500));
    }
    None
}

fn main() -> Result<()> {
    let cli = parse_args()?;
    // SAFETY: Async-signal-safe atomic flag handler for clean SIGINT/SIGTERM exit.
    unsafe {
        libc::signal(libc::SIGINT, handle_stop_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, handle_stop_signal as *const () as libc::sighandler_t);
    }

    let is_offline = cli.render_png.is_some() || cli.bench_frames.is_some();
    let mut cfg = load_or_init(&cli.config_path, !is_offline)?;
    if let Some(bg_ov) = &cli.bg_override {
        cfg.background.current = bg_ov.clone();
    }
    if let Some(tab_ov) = &cli.tab_override {
        cfg.macros.active_tab = tab_ov.clone();
    }

    if let Some(out_path) = &cli.render_png {
        return render_offline_png(out_path, &cfg, cli.scale);
    }
    if let Some(n) = cli.bench_frames {
        return run_bench(&cfg, cli.scale, n.max(10));
    }

    if !cli.dry_run && !KeyboardInjector::is_accessibility_trusted(cli.prompt_ax) {
        eprintln!(
            "WARN: Accessibility permission not granted yet. Macro buttons will fail until allowed (run with --prompt-ax)."
        );
    }

    let req_w = (BASE_WIDTH * cli.scale).round().max(320.0) as usize;
    let req_h = (BASE_HEIGHT * cli.scale).round().max(120.0) as usize;

    let kbd_tx = spawn_keyboard_worker(cli.dry_run, cli.fn_mode, cli.text_mode, cli.key_delay_ms);

    let mut fonts = FontEngine::load(cfg.display.font_path.as_deref())?;
    println!("Loaded font: {}", fonts.loaded_path.display());

    let shared = Arc::new(Mutex::new(SharedState {
        sys: SystemSnapshot::default(),
        sys_rev: 0,
        weather: WeatherSnapshot::placeholder(&cfg.weather.display_name),
        weather_rev: 0,
        agy: AntigravityUsage::default(),
        agy_rev: 0,
        grok: GrokUsage::default(),
        grok_rev: 0,
    }));
    let weather_cfg_shared = Arc::new(Mutex::new(cfg.weather.clone()));
    let usage_cfg_shared = Arc::new(Mutex::new(cfg.usage.clone()));
    let weather_wake = Arc::new(WakeSignal::default());
    let usage_wake = Arc::new(WakeSignal::default());

    spawn_telemetry_thread(Arc::clone(&shared));
    spawn_weather_thread(
        Arc::clone(&shared),
        Arc::clone(&weather_cfg_shared),
        Arc::clone(&weather_wake),
    );
    spawn_usage_thread(
        Arc::clone(&shared),
        Arc::clone(&usage_cfg_shared),
        Arc::clone(&usage_wake),
    );

    let start = Instant::now();
    let frame_interval = Duration::from_secs_f64(1.0 / cli.fps.max(1) as f64);

    let mut bgs = discover_backgrounds(&cfg.background);
    let mut bg_idx = find_bg_index(&bgs, &cfg.background.current);
    let mut bg = load_bg_or_fallback(bgs.get(bg_idx).map(|e| e.path.as_path()), req_w, req_h);
    let mut gaksis = discover_gaksi_characters(&cfg.gaksi);
    let mut g_idx = find_gaksi_index(&gaksis, &cfg.gaksi.current);
    let mut layout = Layout::new(
        req_w,
        req_h,
        cfg.macros.tabs.len(),
        cfg.macros.grid.columns,
        cfg.macros.grid.rows,
    );
    let mut gaksi_renderer = gaksis.get(g_idx).and_then(|e| {
        OffscreenGaksi::new(&e.path, layout.gaksi_stage.w as u32, layout.gaksi_stage.h as u32)
            .map_err(|err| eprintln!("WARN: gaksi init failed: {err:#}"))
            .ok()
    });
    let mut cached_dims = (req_w, req_h);
    let mut last_cfg_mtime = file_mtime(&cli.config_path);
    let mut last_cfg_check = Instant::now();
    let mut last_self_save_at = Instant::now() - Duration::from_secs(10);

    while let Some((mut fb, mut touch)) =
        connect_with_retry(&cli.socket, req_w, req_h, start, cli.duration_sec)
    {
        let w = fb.spec.width;
        let h = fb.spec.height;
        let stride = fb.spec.bytes_per_row;
        layout = Layout::new(
            w,
            h,
            cfg.macros.tabs.len(),
            cfg.macros.grid.columns,
            cfg.macros.grid.rows,
        );

        if cached_dims != (w, h) {
            cached_dims = (w, h);
            bg = load_bg_or_fallback(bgs.get(bg_idx).map(|e| e.path.as_path()), w, h);
            gaksi_renderer = gaksis.get(g_idx).and_then(|e| {
                OffscreenGaksi::new(&e.path, layout.gaksi_stage.w as u32, layout.gaksi_stage.h as u32)
                    .map_err(|err| eprintln!("WARN: gaksi init failed: {err:#}"))
                    .ok()
            });
        }

        let mut ui_layer = bg.clean_bgra.clone();
        let mut active_tab_idx = cfg.active_tab_index();
        let mut last_sys_rev = u64::MAX;
        let mut last_weather_rev = u64::MAX;
        let mut last_agy_rev = u64::MAX;
        let mut last_grok_rev = u64::MAX;
        let mut last_clock_sec = u32::MAX;
        let mut macro_dirty = true;
        // Sync both SHM double-buffers on connect and whenever background/opacity changes.
        let mut full_sync_remaining: u8 = 2;

        let mut active_touches: HashMap<u8, (TouchTarget, Instant)> = HashMap::new();
        let mut pressed_btn: Option<usize> = None;
        let mut flash_btn: Option<(usize, Instant)> = None;
        let mut last_trigger_at = Instant::now() - DEBOUNCE;
        let mut last_touch_at = Instant::now() - Duration::from_secs(10);
        let mut ripples: Vec<Ripple> = Vec::new();
        let mut prev_ripple_rects: Vec<Rect> = Vec::new();
        let mut last_tick = Instant::now();
        let mut standby = match fb.query_status() {
            Ok(st) => !(st.mode == "exclusive_fb" && st.surface_active),
            Err(_) => false,
        };
        DISPLAY_ACTIVE.store(!standby, Ordering::Relaxed);
        if standby {
            println!("[display] Wisecoco display unavailable; waiting in low-power standby");
        }

        println!(
            "Running wisecoco-dashboard on {w}x{h} (target {} fps, config={})",
            cli.fps,
            cli.config_path.display()
        );

    while !STOP.load(Ordering::Relaxed) {
        let now = Instant::now();
        if cli.duration_sec > 0.0 && now.duration_since(start).as_secs_f64() >= cli.duration_sec {
            break;
        }
        if standby {
            if let Err(e) = touch.poll_frames() {
                eprintln!("[ipc] touch read error ({e}); reconnecting...");
                sleep_interruptible(Duration::from_millis(500));
                break;
            }
            sleep_interruptible(Duration::from_millis(500));
            if STOP.load(Ordering::Relaxed)
                || (cli.duration_sec > 0.0 && start.elapsed().as_secs_f64() >= cli.duration_sec)
            {
                break;
            }
            match fb.query_status() {
                Ok(st) if st.mode == "exclusive_fb" && st.surface_active => {
                    println!("[display] Wisecoco display connected; resuming 60fps rendering");
                    standby = false;
                    DISPLAY_ACTIVE.store(true, Ordering::Relaxed);
                    active_touches.clear();
                    pressed_btn = None;
                    flash_btn = None;
                    ripples.clear();
                    prev_ripple_rects.clear();
                    last_tick = Instant::now();
                    last_clock_sec = u32::MAX;
                    full_sync_remaining = 2;
                    weather_wake.notify();
                    usage_wake.notify();
                }
                Ok(_) => {}
                Err(e) => {
                    eprintln!("[ipc] status poll error ({e}); reconnecting...");
                    sleep_interruptible(Duration::from_millis(500));
                    break;
                }
            }
            continue;
        }
        let dt = now.duration_since(last_tick).as_secs_f64().clamp(0.001, 0.1);
        last_tick = now;

        let mut dirty_rects: Vec<Rect> = Vec::new();

        // Hot-reload manual edits to dashboard.yaml at 1 Hz (ignore our own recent saves).
        if now.duration_since(last_cfg_check) >= Duration::from_secs(1) {
            last_cfg_check = now;
            if now.duration_since(last_self_save_at) >= Duration::from_secs(2)
                && let Some(mt) = file_mtime(&cli.config_path)
                && last_cfg_mtime != Some(mt)
            {
                last_cfg_mtime = Some(mt);
                match load_or_init(&cli.config_path, false) {
                    Ok(new_cfg) => {
                        let bg_changed = new_cfg.background.current != cfg.background.current
                            || new_cfg.background.directory != cfg.background.directory;
                        let gaksi_changed = new_cfg.gaksi.current != cfg.gaksi.current
                            || new_cfg.gaksi.directory != cfg.gaksi.directory;
                        let weather_changed = new_cfg.weather != cfg.weather;
                        let usage_changed = new_cfg.usage != cfg.usage;
                        let font_changed = new_cfg.display.font_path != cfg.display.font_path;
                        let opacity_changed =
                            (new_cfg.display.panel_opacity - cfg.display.panel_opacity).abs()
                                > 1e-4
                                || (new_cfg.display.button_opacity - cfg.display.button_opacity)
                                    .abs()
                                    > 1e-4;
                        cfg = new_cfg;
                        layout = Layout::new(
                            w,
                            h,
                            cfg.macros.tabs.len(),
                            cfg.macros.grid.columns,
                            cfg.macros.grid.rows,
                        );
                        active_tab_idx = cfg.active_tab_index();
                        if let Ok(mut wc) = weather_cfg_shared.lock() {
                            *wc = cfg.weather.clone();
                        }
                        if let Ok(mut uc) = usage_cfg_shared.lock() {
                            *uc = cfg.usage.clone();
                        }
                        if weather_changed {
                            weather_wake.notify();
                        }
                        if usage_changed {
                            usage_wake.notify();
                        }
                        if font_changed {
                            match FontEngine::load(cfg.display.font_path.as_deref()) {
                                Ok(new_fonts) => {
                                    println!("[config] loaded font {}", new_fonts.loaded_path.display());
                                    fonts = new_fonts;
                                }
                                Err(e) => eprintln!("[config] font reload failed: {e:#}"),
                            }
                        }
                        if bg_changed {
                            bgs = discover_backgrounds(&cfg.background);
                            bg_idx = find_bg_index(&bgs, &cfg.background.current);
                            bg = load_bg_or_fallback(bgs.get(bg_idx).map(|e| e.path.as_path()), w, h);
                            ui_layer = bg.clean_bgra.clone();
                        }
                        if bg_changed || opacity_changed || font_changed {
                            last_clock_sec = u32::MAX;
                            last_sys_rev = u64::MAX;
                            last_weather_rev = u64::MAX;
                            last_agy_rev = u64::MAX;
                            last_grok_rev = u64::MAX;
                        }
                        full_sync_remaining = 2;
                        if gaksi_changed {
                            gaksis = discover_gaksi_characters(&cfg.gaksi);
                            g_idx = find_gaksi_index(&gaksis, &cfg.gaksi.current);
                            if let (Some(g), Some(entry)) = (&mut gaksi_renderer, gaksis.get(g_idx)) {
                                let _ = g.load_character(&entry.path);
                            }
                        }
                        macro_dirty = true;
                        println!("[config] reloaded {}", cli.config_path.display());
                    }
                    Err(e) => eprintln!("[config] hot-reload failed: {e:#}"),
                }
            }
        }

        // Poll touch events
        let frames = match touch.poll_frames() {
            Ok(f) => f,
            Err(e) => {
                eprintln!("[ipc] touch read error ({e}); reconnecting...");
                sleep_interruptible(Duration::from_millis(500));
                break;
            }
        };
        for frame in frames {
            for c in frame.contacts {
                let px = (c.norm_x * w as f64) as i32;
                let py = (c.norm_y * h as f64) as i32;

                if !c.is_ended() {
                    last_touch_at = now;
                    if let Some(g) = &mut gaksi_renderer {
                        let gx = (px - layout.gaksi_stage.x) as f64 / layout.gaksi_stage.w.max(1) as f64;
                        let gy = (py - layout.gaksi_stage.y) as f64 / layout.gaksi_stage.h.max(1) as f64;
                        g.set_pointer(gx, gy);
                    }
                }

                if c.phase == 0 {
                    if let Some(target) = hit_test(&layout, px, py) {
                        active_touches.insert(c.id, (target, now));
                        if let TouchTarget::Button(bi) = target {
                            pressed_btn = Some(bi);
                            macro_dirty = true;
                            let col = cfg
                                .macros
                                .tabs
                                .get(active_tab_idx)
                                .and_then(|t| t.buttons.get(bi))
                                .map(|b| parse_hex_rgb(&b.accent))
                                .unwrap_or([0x4C, 0xC2, 0xFF]);
                            ripples.push(Ripple {
                                x: px,
                                y: py,
                                born: now,
                                color: col,
                            });
                        } else if matches!(target, TouchTarget::GaksiStage) {
                            if let Some(g) = &mut gaksi_renderer {
                                g.on_tap();
                            }
                            ripples.push(Ripple {
                                x: px,
                                y: py,
                                born: now,
                                color: [0x60, 0xD8, 0xFF],
                            });
                        }
                    }
                } else if c.phase == 1 {
                    // Slide-out cancels button press.
                    if let Some((TouchTarget::Button(bi), _)) = active_touches.get(&c.id).copied()
                        && let Some(brect) = layout.buttons.get(bi)
                        && !brect.contains(px, py)
                    {
                        active_touches.remove(&c.id);
                        if pressed_btn == Some(bi) {
                            pressed_btn = None;
                            macro_dirty = true;
                        }
                    }
                } else if c.is_ended() {
                    let prev = active_touches.remove(&c.id);
                    if let Some((start_target, _)) = prev {
                        if let TouchTarget::Button(bi) = start_target
                            && pressed_btn == Some(bi)
                        {
                            pressed_btn = None;
                            macro_dirty = true;
                        }
                        let end_target = hit_test(&layout, px, py);
                        if end_target == Some(start_target) && c.phase == 3 {
                            match start_target {
                                TouchTarget::Tab(ti) => {
                                    if ti != active_tab_idx && ti < cfg.macros.tabs.len() {
                                        active_tab_idx = ti;
                                        cfg.macros.active_tab = cfg.macros.tabs[ti].id.clone();
                                        macro_dirty = true;
                                        if let Err(e) = save_atomic(&cli.config_path, &cfg) {
                                            eprintln!("[config] save error: {e:#}");
                                        } else {
                                            last_self_save_at = Instant::now();
                                            last_cfg_mtime = file_mtime(&cli.config_path);
                                        }
                                    }
                                }
                                TouchTarget::Button(bi) => {
                                    if now.duration_since(last_trigger_at) >= DEBOUNCE
                                        && let Some(btn) = cfg
                                            .macros
                                            .tabs
                                            .get(active_tab_idx)
                                            .and_then(|t| t.buttons.get(bi))
                                    {
                                        last_trigger_at = now;
                                        flash_btn = Some((bi, now + FLASH_DURATION));
                                        macro_dirty = true;
                                        let _ = kbd_tx.send(btn.action.clone());
                                    }
                                }
                                TouchTarget::WeatherCard => weather_wake.notify(),
                                TouchTarget::UsageCard => usage_wake.notify(),
                                TouchTarget::GaksiStage => {}
                            }
                        }
                    }
                }
            }
        }

        if now.duration_since(last_touch_at) > Duration::from_secs(3)
            && let Some(g) = &mut gaksi_renderer
        {
            g.clear_pointer();
        }

        if let Some((_, until)) = flash_btn
            && now >= until
        {
            flash_btn = None;
            macro_dirty = true;
        }

        // Snapshot latest async data without holding lock during drawing.
        let (sys_snap, weather_snap, agy_snap, grok_snap, s_rev, w_rev, a_rev, g_rev) = {
            let st = shared.lock().unwrap_or_else(|e| e.into_inner());
            (
                (st.sys_rev != last_sys_rev).then(|| st.sys.clone()),
                (st.weather_rev != last_weather_rev).then(|| st.weather.clone()),
                (st.agy_rev != last_agy_rev).then(|| st.agy.clone()),
                (st.grok_rev != last_grok_rev).then(|| st.grok.clone()),
                st.sys_rev,
                st.weather_rev,
                st.agy_rev,
                st.grok_rev,
            )
        };

        let local_now = Local::now();
        let clock_sec = local_now.num_seconds_from_midnight();
        let clock_dirty = clock_sec != last_clock_sec || weather_snap.is_some();
        let theme = cfg.display.glass_theme();

        if clock_dirty {
            let weather_cur = weather_snap.unwrap_or_else(|| {
                shared
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .weather
                    .clone()
            });
            last_clock_sec = clock_sec;
            last_weather_rev = w_rev;
            draw_clock_weather_card(
                &mut ui_layer,
                &bg,
                &layout,
                &mut fonts,
                local_now,
                &weather_cur,
                theme,
            );
            push_dirty(&mut dirty_rects, layout.clock_weather, w as i32, h as i32);
        }

        if let Some(sys) = sys_snap {
            last_sys_rev = s_rev;
            draw_system_card(&mut ui_layer, &bg, &layout, &mut fonts, &sys, theme);
            push_dirty(&mut dirty_rects, layout.system, w as i32, h as i32);
        }

        if let Some(agy) = agy_snap {
            last_agy_rev = a_rev;
            draw_antigravity_card(&mut ui_layer, &bg, &layout, &mut fonts, &agy, theme);
            push_dirty(&mut dirty_rects, layout.usage_ag, w as i32, h as i32);
        }

        if let Some(grok) = grok_snap {
            last_grok_rev = g_rev;
            draw_grokbuild_card(&mut ui_layer, &bg, &layout, &mut fonts, &grok, theme);
            push_dirty(&mut dirty_rects, layout.usage_grok, w as i32, h as i32);
        }

        if macro_dirty {
            macro_dirty = false;
            draw_macro_card(
                &mut ui_layer,
                &bg,
                &layout,
                &mut fonts,
                &cfg.macros.tabs,
                active_tab_idx,
                pressed_btn,
                flash_btn.map(|(idx, _)| idx),
                theme,
            );
            push_dirty(&mut dirty_rects, layout.macro_card, w as i32, h as i32);
        }

        // Write updates into the next SHM back buffer.
        let back = fb.back_buffer();
        let mut commit_rects: Vec<DirtyRect> = Vec::new();

        if full_sync_remaining > 0 {
            full_sync_remaining -= 1;
            back[..stride * h].copy_from_slice(&ui_layer[..stride * h]);
            commit_rects.push(DirtyRect {
                x: 0,
                y: 0,
                width: w as i32,
                height: h as i32,
            });
        } else {
            // Restore previous ripple patches from clean `ui_layer`.
            for r in prev_ripple_rects.drain(..) {
                copy_rect(back, stride, &ui_layer, bg.stride, r, w, h);
                commit_rects.push(r.to_dirty_rect());
            }
            for r in &dirty_rects {
                copy_rect(back, stride, &ui_layer, bg.stride, *r, w, h);
                commit_rects.push(r.to_dirty_rect());
            }
        }

        // Render transparent live Gaksi avatar into Column 3 every frame.
        if let Some(g) = &mut gaksi_renderer {
            let (gw, gh) = (g.width as usize, g.height as usize);
            let pixels = g.render(dt)?;
            composite_premul_bgra_over_bg(
                back,
                stride,
                w,
                h,
                &bg.clean_bgra,
                bg.stride,
                layout.gaksi_stage.x,
                layout.gaksi_stage.y,
                pixels,
                gw,
                gh,
            );
        } else {
            copy_rect(back, stride, &bg.clean_bgra, bg.stride, layout.gaksi_stage, w, h);
        }

        commit_rects.push(layout.gaksi_stage.to_dirty_rect());

        // Active touch ripples drawn on top and tracked for cleanup next frame.
        ripples.retain(|rp| now.duration_since(rp.born) < RIPPLE_DURATION);
        for rp in &ripples {
            let age = now.duration_since(rp.born).as_secs_f64();
            draw_touch_ripple(back, stride, w, h, rp.x, rp.y, age, layout.s, rp.color);
            let r = rp.bounds(layout.s, w as i32, h as i32);
            prev_ripple_rects.push(r);
            commit_rects.push(r.to_dirty_rect());
        }

        match fb.commit(commit_rects) {
            Ok(reply) => {
                if !reply.surface_active {
                    println!("[display] Wisecoco display unavailable; entering low-power standby");
                    standby = true;
                    DISPLAY_ACTIVE.store(false, Ordering::Relaxed);
                    active_touches.clear();
                    pressed_btn = None;
                    flash_btn = None;
                    ripples.clear();
                    prev_ripple_rects.clear();
                    continue;
                }
            }
            Err(e) => {
                DISPLAY_ACTIVE.store(false, Ordering::Relaxed);
                eprintln!("[ipc] fb commit error ({e}); reconnecting...");
                sleep_interruptible(Duration::from_millis(500));
                break;
            }
        }

        let spent = now.elapsed();
        if spent < frame_interval {
            thread::sleep(frame_interval - spent);
        }
    }
    DISPLAY_ACTIVE.store(false, Ordering::Relaxed);
    }

    Ok(())
}
