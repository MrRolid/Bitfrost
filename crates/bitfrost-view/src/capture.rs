//! Offscreen targets, GPU -> CPU readback and PNG output (snapshot, F12).

use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};

use crate::gpu::GpuCtx;

/// sRGB format used for offscreen rendering.
pub const OFFSCREEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

pub fn offscreen_target(
    ctx: &GpuCtx,
    w: u32,
    h: u32,
    format: wgpu::TextureFormat,
) -> crate::gpu::TrackedTexture {
    crate::gpu::create_texture(
        &ctx.device,
        &wgpu::TextureDescriptor {
            label: Some("offscreen"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        },
    )
}

/// Copy a 4-byte-per-pixel texture to the CPU as tightly packed RGBA8.
pub fn read_rgba(
    ctx: &GpuCtx,
    tex: &wgpu::Texture,
    w: u32,
    h: u32,
    format: wgpu::TextureFormat,
) -> Result<Vec<u8>> {
    let bgra = match format {
        wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb => false,
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => true,
        f => bail!("unsupported capture format {f:?}"),
    };
    let unpadded = w * 4;
    let padded =
        unpadded.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buf = crate::gpu::create_buffer(
        &ctx.device,
        &wgpu::BufferDescriptor {
            label: Some("readback"),
            size: padded as u64 * h as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        },
    );
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("readback"),
        });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    ctx.queue.submit([enc.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    ctx.device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| anyhow!("poll: {e}"))?;
    rx.recv()
        .context("map callback dropped")?
        .map_err(|e| anyhow!("map failed: {e}"))?;
    let mut out = Vec::with_capacity((unpadded * h) as usize);
    {
        let data = buf
            .slice(..)
            .get_mapped_range()
            .map_err(|e| anyhow!("mapped range: {e:?}"))?;
        for row in 0..h as usize {
            let start = row * padded as usize;
            out.extend_from_slice(&data[start..start + unpadded as usize]);
        }
    }
    buf.unmap();
    if bgra {
        for px in out.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
        }
    }
    Ok(out)
}

pub fn write_png(path: &Path, w: u32, h: u32, rgba: &[u8]) -> Result<()> {
    let file = std::fs::File::create(path).with_context(|| format!("create {}", path.display()))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header()?;
    writer.write_image_data(rgba)?;
    writer.finish()?;
    Ok(())
}

/// Simple image statistics used by `snapshot` to report that something
/// was actually drawn.
#[derive(Debug, Clone, Copy)]
pub struct ImageStats {
    pub mean_luma: f32,
    /// Fraction of pixels brighter than a dark threshold.
    pub lit_fraction: f32,
    /// Mean of the green channel minus mean of the others (matrix tint).
    pub green_bias: f32,
}

pub fn image_stats(rgba: &[u8]) -> ImageStats {
    let n = (rgba.len() / 4).max(1) as f64;
    let (mut luma, mut lit, mut gb) = (0f64, 0u64, 0f64);
    for px in rgba.as_chunks::<4>().0 {
        let (r, g, b) = (px[0] as f64, px[1] as f64, px[2] as f64);
        let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        luma += l;
        if l > 40.0 {
            lit += 1;
        }
        gb += g - (r + b) * 0.5;
    }
    ImageStats {
        mean_luma: (luma / n) as f32,
        lit_fraction: (lit as f64 / n) as f32,
        green_bias: (gb / n) as f32,
    }
}
