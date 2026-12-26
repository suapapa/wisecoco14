use std::path::Path;

use anyhow::{Context, Result};
use gaksi_model::load_package_from_zip_bytes;
use gaksi_render::AvatarRenderer;
use gaksi_rig::{BackgroundMode, ExpressionId, PointerInput, RigMode, RigSimulation};

const GAKSI_ZOOM: f64 = 1.04;
/// Shifts the avatar slightly downward (positive `pan_y`) so upward hop arcs
/// — including rapid consecutive taps — never expose an empty gap along the bottom edge.
const GAKSI_BOTTOM_PAN_Y_RATIO: f64 = 0.04;
/// Prevents simultaneous multi-finger touches or bounce taps from stacking unbounded hop lift.
const HOP_COOLDOWN_SECS: f64 = 0.14;

fn configure_sim(sim: &mut RigSimulation, stage_height: u32, zoom: f64) {
    sim.bg = BackgroundMode::Transparent;
    sim.set_mode(RigMode::Follow);
    sim.zoom = zoom;
    sim.pan_y = f64::from(stage_height) * GAKSI_BOTTOM_PAN_Y_RATIO;
}

fn maybe_trigger_hop(sim: &mut RigSimulation, last_hop_t: &mut f64) -> bool {
    if sim.t - *last_hop_t >= HOP_COOLDOWN_SECS {
        sim.trigger_click_hop();
        *last_hop_t = sim.t;
        true
    } else {
        false
    }
}

pub struct OffscreenGaksi {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: AvatarRenderer,
    tex: wgpu::Texture,
    view: wgpu::TextureView,
    readback: wgpu::Buffer,
    pub width: u32,
    pub height: u32,
    padded_bpr: u32,
    out_bgra: Vec<u8>,
    pub sim: RigSimulation,
    pub slug: String,
    expr_cycle_idx: usize,
    last_hop_t: f64,
}

impl OffscreenGaksi {
    pub fn new(path: &Path, width: u32, height: u32) -> Result<Self> {
        let zip_bytes =
            std::fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
        let slug = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("sull")
            .to_string();
        let pkg = load_package_from_zip_bytes(&slug, &zip_bytes)
            .with_context(|| format!("failed to load gaksi package {}", path.display()))?;

        let mut sim = RigSimulation::from_model(&pkg.spec);
        configure_sim(&mut sim, height, GAKSI_ZOOM);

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
        let renderer = AvatarRenderer::new(&device, &queue, &pkg.parts, &sim, format);

        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("wisecoco-dash-gaksi-target"),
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
            label: Some("wisecoco-dash-gaksi-readback"),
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
            sim,
            slug,
            expr_cycle_idx: 0,
            last_hop_t: f64::NEG_INFINITY,
        })
    }

    /// Hot-swaps the loaded character package while reusing the existing `wgpu::Device` & pipelines.
    pub fn load_character(&mut self, path: &Path) -> Result<()> {
        let zip_bytes =
            std::fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
        let slug = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("sull")
            .to_string();
        let pkg = load_package_from_zip_bytes(&slug, &zip_bytes)
            .with_context(|| format!("failed to load gaksi package {}", path.display()))?;

        let prev_zoom = self.sim.zoom;
        let mut sim = RigSimulation::from_model(&pkg.spec);
        configure_sim(&mut sim, self.height, prev_zoom);
        self.renderer
            .load_parts(&self.device, &self.queue, &pkg.parts, &sim);
        self.sim = sim;
        self.slug = slug;
        self.expr_cycle_idx = 0;
        self.last_hop_t = f64::NEG_INFINITY;
        Ok(())
    }

    pub fn set_pointer(&mut self, nx: f64, ny: f64) {
        let lx = nx.clamp(0.0, 1.0) * f64::from(self.width);
        let ly = ny.clamp(0.0, 1.0) * f64::from(self.height);
        self.sim.pointer = Some(PointerInput::Screen([lx, ly]));
    }

    pub fn clear_pointer(&mut self) {
        self.sim.pointer = None;
    }

    pub fn on_tap(&mut self) {
        const EXPRS: [ExpressionId; 4] = [
            ExpressionId::Normal,
            ExpressionId::Smile,
            ExpressionId::Wink,
            ExpressionId::Shy,
        ];
        maybe_trigger_hop(&mut self.sim, &mut self.last_hop_t);
        self.expr_cycle_idx = (self.expr_cycle_idx + 1) % EXPRS.len();
        self.sim.set_expression(EXPRS[self.expr_cycle_idx]);
    }

    pub fn render(&mut self, dt: f64) -> Result<&[u8]> {
        self.sim
            .update(dt, [f64::from(self.width), f64::from(self.height)], [0.0; 3]);

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("wisecoco-dash-gaksi-encoder"),
            });
        // `sim.pan_y` shifts the avatar slightly downward so hops never reveal a bottom gap.
        self.renderer.render_to_view(
            &self.queue,
            &mut encoder,
            &self.view,
            [f64::from(self.width), f64::from(self.height)],
            &mut self.sim,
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
            .context("failed to map readback buffer")?;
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

/// Premultiplied BGRA8 alpha-over compositing onto an opaque background slice.
/// Fast-paths `a == 0` (pure background copy) and `a == 255` (pure avatar pixel).
#[allow(clippy::too_many_arguments)]
pub fn composite_premul_bgra_over_bg(
    dst: &mut [u8],
    dst_stride: usize,
    dst_w: usize,
    dst_h: usize,
    bg_clean: &[u8],
    bg_stride: usize,
    dst_x: i32,
    dst_y: i32,
    src_premul: &[u8],
    src_w: usize,
    src_h: usize,
) {
    let src_stride = src_w * 4;
    for sy in 0..src_h {
        let dy = dst_y + sy as i32;
        if dy < 0 || dy >= dst_h as i32 {
            continue;
        }
        let sx_start = (-dst_x).max(0) as usize;
        let dx_start = dst_x.max(0) as usize;
        let copy_w = src_w
            .saturating_sub(sx_start)
            .min(dst_w.saturating_sub(dx_start));
        if copy_w == 0 {
            continue;
        }
        let dy_u = dy as usize;
        let s_row = &src_premul[sy * src_stride + sx_start * 4..sy * src_stride + (sx_start + copy_w) * 4];
        let b_row = &bg_clean[dy_u * bg_stride + dx_start * 4..dy_u * bg_stride + (dx_start + copy_w) * 4];
        let d_row = &mut dst[dy_u * dst_stride + dx_start * 4..dy_u * dst_stride + (dx_start + copy_w) * 4];

        let (s_pxs, _) = s_row.as_chunks::<4>();
        let (b_pxs, _) = b_row.as_chunks::<4>();
        let (d_pxs, _) = d_row.as_chunks_mut::<4>();

        for ((s, b), d) in s_pxs.iter().zip(b_pxs.iter()).zip(d_pxs.iter_mut()) {
            let a = s[3];
            if a == 0 {
                *d = *b;
            } else if a == 255 {
                *d = *s;
            } else {
                let inv = u16::from(255 - a);
                d[0] = (u16::from(s[0]) + (u16::from(b[0]) * inv + 127) / 255).min(255) as u8;
                d[1] = (u16::from(s[1]) + (u16::from(b[1]) * inv + 127) / 255).min(255) as u8;
                d[2] = (u16::from(s[2]) + (u16::from(b[2]) * inv + 127) / 255).min(255) as u8;
                d[3] = 255;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_bundled_sim(filename: &str, width: u32, height: u32) -> RigSimulation {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../assets/gaksi")
            .join(filename);
        let bytes = std::fs::read(&path).expect("read bundled gaksi asset");
        let pkg = load_package_from_zip_bytes(filename, &bytes).expect("parse bundled gaksi");
        let mut sim = RigSimulation::from_model(&pkg.spec);
        configure_sim(&mut sim, height, GAKSI_ZOOM);
        let _ = width;
        sim
    }

    fn deformed_bottom_screen_y(sim: &RigSimulation, viewport: [f64; 2]) -> f64 {
        let view = sim.compute_view_for(viewport, [0.0; 3]);
        let mut max_y = f64::NEG_INFINITY;
        for part in &sim.parts {
            if !part.visible {
                continue;
            }
            for vertex in &part.deformed {
                max_y = max_y.max(f64::from(vertex.pos[1]));
            }
        }
        view.oy + max_y * view.base
    }

    #[test]
    fn bundled_characters_keep_bottom_covered_and_headroom_on_hop() {
        for filename in ["sull.gaksi", "ka.gaksi", "jang.gaksi"] {
            for (w, h) in [(684u32, 1100u32), (342u32, 550u32)] {
                let viewport = [f64::from(w), f64::from(h)];
                let mut sim = load_bundled_sim(filename, w, h);
                sim.auto.blink = false;
                sim.settle(0.5, viewport, [0.0; 3]);

                let view = sim.compute_view_for(viewport, [0.0; 3]);
                let bounds = sim.metrics.content_bounds;
                let top_y = view.to_screen(bounds.x, bounds.y)[1];
                assert!(
                    top_y > 0.0,
                    "{filename} at {w}x{h} should keep top headroom, got top_y={top_y}"
                );

                // Single tap hop
                let mut last_hop_t = f64::NEG_INFINITY;
                assert!(maybe_trigger_hop(&mut sim, &mut last_hop_t));
                for _ in 0..90 {
                    sim.update(1.0 / 60.0, viewport, [0.0; 3]);
                    sim.deform_all_visible();
                    let bot = deformed_bottom_screen_y(&sim, viewport);
                    assert!(
                        bot >= viewport[1],
                        "{filename} at {w}x{h} exposed bottom gap on single hop: {bot} < {}",
                        viewport[1]
                    );
                }

                // Rapid sustained tapping gated by HOP_COOLDOWN_SECS
                sim.settle(0.5, viewport, [0.0; 3]);
                let mut last_hop_t = f64::NEG_INFINITY;
                for _ in 0..90 {
                    maybe_trigger_hop(&mut sim, &mut last_hop_t);
                    sim.update(1.0 / 60.0, viewport, [0.0; 3]);
                    sim.deform_all_visible();
                    let bot = deformed_bottom_screen_y(&sim, viewport);
                    assert!(
                        bot >= viewport[1],
                        "{filename} at {w}x{h} exposed bottom gap on rapid hops: {bot} < {}",
                        viewport[1]
                    );
                }
            }
        }
    }

    #[test]
    fn hop_cooldown_blocks_sub_cooldown_retaps() {
        let viewport = [684.0, 1100.0];
        let mut sim = load_bundled_sim("sull.gaksi", 684, 1100);
        sim.settle(0.1, viewport, [0.0; 3]);

        let mut last_hop_t = f64::NEG_INFINITY;
        assert!(maybe_trigger_hop(&mut sim, &mut last_hop_t));
        assert!(!maybe_trigger_hop(&mut sim, &mut last_hop_t));

        sim.update(0.05, viewport, [0.0; 3]);
        assert!(!maybe_trigger_hop(&mut sim, &mut last_hop_t));

        // Advance past HOP_COOLDOWN_SECS (note: RigSimulation::update clamps dt to 0.05s).
        sim.update(0.05, viewport, [0.0; 3]);
        sim.update(0.05, viewport, [0.0; 3]);
        assert!(maybe_trigger_hop(&mut sim, &mut last_hop_t));
    }
}
