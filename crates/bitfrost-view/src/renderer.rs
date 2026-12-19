//! GPU resources and passes.
//!
//! - [`GpuShared`]: everything that exists once per window – shaders,
//!   pipelines, the glyph atlas texture, the shape meshes.
//! - [`Renderer`]: one per panel – particles, the panel camera (globals),
//!   panel text, HDR targets and post: compute (particles) -> scene (HDR
//!   rgba16f: rain, shapes, sparks, waves or a 3D scene) -> trails ->
//!   bloom -> composite into the panel's viewport of the window.
//! - [`Overlay`]: the window HUD, help, legend and info card on top of all
//!   panels.
//! - Picking (info card, SCENES 7.3): a pick pass draws the panel's objects
//!   into an R32Uint ID buffer with the flow's pick id; works for instanced
//!   particles as well.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use bitfrost_core::{Palette, VisualClass};

use crate::font::{ATLAS_SIZE, Atlas, CELL};
use crate::gpu::{self, GpuCtx, PipeDesc};
use crate::meshes::Meshes;
use crate::particles::ParticleSystem;
use crate::types::*;

const COMMON: &str = include_str!("../../../assets/shaders/common.wgsl");
const RAIN: &str = include_str!("../../../assets/shaders/rain.wgsl");
const SHAPES: &str = include_str!("../../../assets/shaders/shapes.wgsl");
const SPARKS: &str = include_str!("../../../assets/shaders/sparks.wgsl");
const WAVES: &str = include_str!("../../../assets/shaders/waves.wgsl");
const TEXT: &str = include_str!("../../../assets/shaders/text.wgsl");
const POST: &str = include_str!("../../../assets/shaders/post.wgsl");
const SCENE3D: &str = include_str!("../../../assets/shaders/scene3d.wgsl");

pub const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
pub const PICK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Uint;
pub const DROP_CAP: u32 = 24_576;
pub const SHAPE_CAP: u32 = 2048;
/// Legend icons per shape kind.
pub const ICON_CAP: usize = 8;
pub const SPARK_CAP: u32 = 16_384;
/// Glyph ring: 2^20 glyphs (u16 atlas indices).
pub const GLYPH_RING: u32 = 1 << 20;
/// Window overlay text items (HUD, help, legend, info card).
pub const TEXT_CAP: usize = 24_000;
/// Panel text items (labels, panel title, axis labels).
pub const PANEL_TEXT_CAP: usize = 6_000;
const BLOOM_LEVELS: usize = 5;
/// Half size of the pick search window (px): the nearest object wins.
pub const PICK_RADIUS: u32 = 7;

#[derive(Clone, Copy, Debug)]
pub struct PostSettings {
    pub bloom: bool,
    pub trails: bool,
    pub scanlines: bool,
    pub crt: bool,
    pub chroma: bool,
}

impl Default for PostSettings {
    fn default() -> Self {
        PostSettings {
            bloom: true,
            trails: true,
            scanlines: true,
            crt: false,
            chroma: false,
        }
    }
}

/// The panel camera as the shaders see it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraGpu {
    pub view_proj: glam::Mat4,
    /// A 2D scene seen through the camera (bullet time).
    pub through_2d: bool,
    /// Depth spread of 2D flows in px (by identity).
    pub depth_spread: f32,
}

impl Default for CameraGpu {
    fn default() -> Self {
        CameraGpu {
            view_proj: glam::Mat4::IDENTITY,
            through_2d: false,
            depth_spread: 0.0,
        }
    }
}

pub struct FrameParams<'a> {
    pub time: f32,
    pub dt: f32,
    /// Frame interval for the trail decay (wall clock while the camera
    /// moves around a frozen moment, else `dt`).
    pub post_dt: f32,
    pub post: PostSettings,
    pub glitch: f32,
    /// Identity of the anomaly behind the glitch.
    pub glitch_seed: u32,
    pub waves: &'a WavesGpu,
    pub text: &'a [TextItem],
    pub camera: CameraGpu,
    /// Output brightness (kiosk quiet hours; 1 = normal).
    pub brightness: f32,
}

/// What a panel's scene adds to the scene and pick passes.
pub trait Draw3d {
    fn draw(&self, rp: &mut wgpu::RenderPass<'_>, shared: &GpuShared);
    fn draw_pick(&self, rp: &mut wgpu::RenderPass<'_>, shared: &GpuShared);
}

/// No 3D scene (rain).
pub struct NoDraw;

impl Draw3d for NoDraw {
    fn draw(&self, _: &mut wgpu::RenderPass<'_>, _: &GpuShared) {}
    fn draw_pick(&self, _: &mut wgpu::RenderPass<'_>, _: &GpuShared) {}
}

/// Pipelines and layouts that exist once per window.
pub struct GpuShared {
    pub output_format: wgpu::TextureFormat,
    /// Current [`Quality`] level for new panels (0 = full; out-of-memory
    /// steps).
    quality_level: std::sync::atomic::AtomicU8,
    /// Quality preset (`quality::Preset` as u8).
    preset: std::sync::atomic::AtomicU8,
    /// The launcher menu is open: the panels render at a fraction of their
    /// size and are scaled up (the blurred background).
    blur: std::sync::atomic::AtomicBool,
    /// Reduced mode (see [`GpuCtx::reduced`]): panels start at the lowest
    /// quality and keep every second particle.
    pub reduced: bool,
    pub palette: Palette,
    atlas_tex: crate::gpu::TrackedTexture,
    atlas_view: wgpu::TextureView,
    linear: wgpu::Sampler,
    g0_layout: wgpu::BindGroupLayout,
    sim_layout: wgpu::BindGroupLayout,
    rain_ro: wgpu::BindGroupLayout,
    shape_ro: wgpu::BindGroupLayout,
    spark_ro: wgpu::BindGroupLayout,
    waves_layout: wgpu::BindGroupLayout,
    text_layout: wgpu::BindGroupLayout,
    post_g0_layout: wgpu::BindGroupLayout,
    tex_layout: wgpu::BindGroupLayout,
    /// Layout of the 3D scenes' data (storage + params).
    pub s3_layout: wgpu::BindGroupLayout,
    mesh_buf: crate::gpu::TrackedBuffer,
    meshes: Meshes,

    rain_draw: wgpu::RenderPipeline,
    rain_pick: wgpu::RenderPipeline,
    rain_scatter: wgpu::ComputePipeline,
    rain_update: wgpu::ComputePipeline,
    shape_solid: wgpu::RenderPipeline,
    shape_line: wgpu::RenderPipeline,
    shape_pick_solid: wgpu::RenderPipeline,
    shape_pick_line: wgpu::RenderPipeline,
    shape_scatter: wgpu::ComputePipeline,
    shape_update: wgpu::ComputePipeline,
    icon_solid: wgpu::RenderPipeline,
    icon_line: wgpu::RenderPipeline,
    spark_draw: wgpu::RenderPipeline,
    spark_pick: wgpu::RenderPipeline,
    spark_scatter: wgpu::ComputePipeline,
    spark_update: wgpu::ComputePipeline,
    icon_spark: wgpu::RenderPipeline,
    waves_draw: wgpu::RenderPipeline,
    text_draw: wgpu::RenderPipeline,
    p_trail: wgpu::RenderPipeline,
    p_down_first: wgpu::RenderPipeline,
    p_down: wgpu::RenderPipeline,
    p_up: wgpu::RenderPipeline,
    p_composite: wgpu::RenderPipeline,
    /// The composite mixed over what is there (kiosk crossfade).
    p_composite_mix: wgpu::RenderPipeline,
    pub axes_draw: wgpu::RenderPipeline,
    pub waterfall_draw: wgpu::RenderPipeline,
    pub waterfall_pick: wgpu::RenderPipeline,
    pub trigram_draw: wgpu::RenderPipeline,
    pub trigram_pick: wgpu::RenderPipeline,
    /// Primitives of the Planetarium and the Collision detector (M3b).
    pub prim_line: wgpu::RenderPipeline,
    pub prim_tri: wgpu::RenderPipeline,
    pub prim_disc: wgpu::RenderPipeline,
    pub prim_line_pick: wgpu::RenderPipeline,
    pub prim_tri_pick: wgpu::RenderPipeline,
    pub prim_disc_pick: wgpu::RenderPipeline,
}

/// The WGSL modules as they are compiled (common prelude + scene file),
/// for `bitfrost diag`.
pub fn shader_sources() -> Vec<(&'static str, String)> {
    vec![
        ("rain", src(&[COMMON, RAIN])),
        ("shapes", src(&[COMMON, SHAPES])),
        ("sparks", src(&[COMMON, SPARKS])),
        ("waves", src(&[COMMON, WAVES])),
        ("text", src(&[COMMON, TEXT])),
        ("post", POST.to_string()),
        ("scene3d", src(&[COMMON, SCENE3D])),
    ]
}

fn src(parts: &[&str]) -> String {
    parts.concat()
}

impl GpuShared {
    /// Quality new and rebuilt panels use.
    pub fn quality(&self) -> Quality {
        let q = Quality::level(self.quality_level()).within(self.preset().render());
        if self.blur.load(std::sync::atomic::Ordering::Relaxed) {
            Quality {
                scale: q.scale.min(1.0) * MENU_BLUR_SCALE,
                bloom: false,
                trails: q.trails,
            }
        } else {
            q
        }
    }

    pub fn blurred(&self) -> bool {
        self.blur.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn set_blur(&self, on: bool) {
        self.blur.store(on, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn preset(&self) -> crate::quality::Preset {
        crate::quality::Preset::from_index(self.preset.load(std::sync::atomic::Ordering::Relaxed))
    }

    pub fn set_preset(&self, p: crate::quality::Preset) {
        self.preset
            .store(p as u8, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn quality_level(&self) -> u8 {
        self.quality_level
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn set_quality_level(&self, n: u8) {
        self.quality_level.store(
            n.min(Quality::MIN_LEVEL),
            std::sync::atomic::Ordering::Relaxed,
        );
    }

    pub fn new(ctx: &GpuCtx, atlas: &Atlas, output_format: wgpu::TextureFormat) -> Arc<GpuShared> {
        let d = &ctx.device;
        let all =
            wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE;
        let vf = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let cs = wgpu::ShaderStages::COMPUTE;
        let vs = wgpu::ShaderStages::VERTEX;

        let atlas_tex = gpu::create_texture(
            d,
            &wgpu::TextureDescriptor {
                label: Some("atlas"),
                size: wgpu::Extent3d {
                    width: ATLAS_SIZE,
                    height: ATLAS_SIZE,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
        );
        ctx.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &atlas_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &atlas.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(ATLAS_SIZE),
                rows_per_image: Some(ATLAS_SIZE),
            },
            wgpu::Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
        );
        let atlas_view = atlas_tex.create_view(&wgpu::TextureViewDescriptor {
            label: Some("glyph atlas view"),
            ..Default::default()
        });
        let linear = d.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let g0_layout = gpu::layout(
            d,
            "g0",
            &[
                gpu::uniform_entry(0, all),
                gpu::texture_entry(1, vf),
                gpu::sampler_entry(2, vf),
            ],
        );
        let sim_layout = gpu::layout(
            d,
            "sim",
            &[
                gpu::storage_entry(0, cs, false),
                gpu::storage_entry(1, cs, true),
                gpu::storage_entry(2, cs, true),
                gpu::uniform_entry(3, cs),
            ],
        );
        let empty = gpu::layout(d, "empty", &[]);
        let cs_layout = gpu::pipeline_layout(
            d,
            "cs",
            &[Some(&g0_layout), Some(&empty), Some(&sim_layout)],
        );
        let pipe = |label: &'static str,
                    layout: &wgpu::PipelineLayout,
                    module: &wgpu::ShaderModule,
                    vs: &'static str,
                    fs: &'static str,
                    format: wgpu::TextureFormat,
                    blend: Option<wgpu::BlendState>,
                    topology: wgpu::PrimitiveTopology| {
            gpu::render_pipeline(
                d,
                PipeDesc {
                    label,
                    layout,
                    module,
                    vs,
                    fs,
                    format,
                    blend,
                    topology,
                },
            )
        };
        let tri = wgpu::PrimitiveTopology::TriangleList;
        let lines = wgpu::PrimitiveTopology::LineList;
        let add = Some(gpu::ADDITIVE);

        // --- rain ---
        let rain_mod = gpu::shader(d, "rain", &src(&[COMMON, RAIN]));
        let rain_ro = gpu::layout(
            d,
            "rain ro",
            &[
                gpu::storage_entry(0, vs, true),
                gpu::storage_entry(1, vs, true),
            ],
        );
        let rain_pl = gpu::pipeline_layout(d, "rain", &[Some(&g0_layout), Some(&rain_ro)]);
        let rain_draw = pipe(
            "rain", &rain_pl, &rain_mod, "vs_rain", "fs_rain", HDR, add, tri,
        );
        let rain_pick = pipe(
            "rain pick",
            &rain_pl,
            &rain_mod,
            "vs_rain",
            "fs_pick",
            PICK_FORMAT,
            None,
            tri,
        );
        let rain_scatter =
            gpu::compute_pipeline(d, "rain scatter", &cs_layout, &rain_mod, "cs_scatter");
        let rain_update =
            gpu::compute_pipeline(d, "rain update", &cs_layout, &rain_mod, "cs_update");

        // --- shapes ---
        let shape_mod = gpu::shader(d, "shapes", &src(&[COMMON, SHAPES]));
        let meshes = Meshes::build();
        let mesh_buf = gpu::storage_buffer(d, "mesh", (meshes.vertices.len() * 16) as u64);
        ctx.queue
            .write_buffer(&mesh_buf, 0, bytemuck::cast_slice(&meshes.vertices));
        let shape_ro = gpu::layout(
            d,
            "shape ro",
            &[
                gpu::storage_entry(0, vs, true),
                gpu::storage_entry(1, vs, true),
            ],
        );
        let shape_pl = gpu::pipeline_layout(d, "shapes", &[Some(&g0_layout), Some(&shape_ro)]);
        let shape_solid = pipe(
            "shape solid",
            &shape_pl,
            &shape_mod,
            "vs_solid",
            "fs_shape",
            HDR,
            add,
            tri,
        );
        let shape_line = pipe(
            "shape line",
            &shape_pl,
            &shape_mod,
            "vs_line",
            "fs_shape",
            HDR,
            add,
            lines,
        );
        let shape_pick_solid = pipe(
            "shape pick solid",
            &shape_pl,
            &shape_mod,
            "vs_solid",
            "fs_pick",
            PICK_FORMAT,
            None,
            tri,
        );
        let shape_pick_line = pipe(
            "shape pick line",
            &shape_pl,
            &shape_mod,
            "vs_line",
            "fs_pick",
            PICK_FORMAT,
            None,
            lines,
        );
        let icon_solid = pipe(
            "icon solid",
            &shape_pl,
            &shape_mod,
            "vs_solid",
            "fs_shape",
            output_format,
            add,
            tri,
        );
        let icon_line = pipe(
            "icon line",
            &shape_pl,
            &shape_mod,
            "vs_line",
            "fs_shape",
            output_format,
            add,
            lines,
        );
        let shape_scatter =
            gpu::compute_pipeline(d, "shape scatter", &cs_layout, &shape_mod, "cs_scatter");
        let shape_update =
            gpu::compute_pipeline(d, "shape update", &cs_layout, &shape_mod, "cs_update");

        // --- sparks ---
        let spark_mod = gpu::shader(d, "sparks", &src(&[COMMON, SPARKS]));
        let spark_ro = gpu::layout(d, "spark ro", &[gpu::storage_entry(0, vs, true)]);
        let spark_pl = gpu::pipeline_layout(d, "sparks", &[Some(&g0_layout), Some(&spark_ro)]);
        let spark_draw = pipe(
            "sparks", &spark_pl, &spark_mod, "vs_spark", "fs_spark", HDR, add, tri,
        );
        let spark_pick = pipe(
            "spark pick",
            &spark_pl,
            &spark_mod,
            "vs_spark",
            "fs_pick",
            PICK_FORMAT,
            None,
            tri,
        );
        let icon_spark = pipe(
            "icon sparks",
            &spark_pl,
            &spark_mod,
            "vs_spark",
            "fs_spark",
            output_format,
            add,
            tri,
        );
        let spark_scatter =
            gpu::compute_pipeline(d, "spark scatter", &cs_layout, &spark_mod, "cs_scatter");
        let spark_update =
            gpu::compute_pipeline(d, "spark update", &cs_layout, &spark_mod, "cs_update");

        // --- waves ---
        let waves_mod = gpu::shader(d, "waves", &src(&[COMMON, WAVES]));
        let waves_layout = gpu::layout(
            d,
            "waves",
            &[gpu::uniform_entry(0, wgpu::ShaderStages::FRAGMENT)],
        );
        let waves_pl = gpu::pipeline_layout(d, "waves", &[Some(&g0_layout), Some(&waves_layout)]);
        let waves_draw = pipe(
            "waves", &waves_pl, &waves_mod, "vs_wave", "fs_wave", HDR, add, tri,
        );

        // --- text ---
        let text_mod = gpu::shader(d, "text", &src(&[COMMON, TEXT]));
        let text_layout = gpu::layout(d, "text", &[gpu::storage_entry(0, vs, true)]);
        let text_pl = gpu::pipeline_layout(d, "text", &[Some(&g0_layout), Some(&text_layout)]);
        let text_draw = pipe(
            "text",
            &text_pl,
            &text_mod,
            "vs_text",
            "fs_text",
            output_format,
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            tri,
        );

        // --- 3D scenes ---
        let s3_mod = gpu::shader(d, "scene3d", &src(&[COMMON, SCENE3D]));
        let s3_layout = gpu::layout(
            d,
            "scene3d",
            &[gpu::storage_entry(0, vs, true), gpu::uniform_entry(1, vf)],
        );
        let s3_pl = gpu::pipeline_layout(d, "scene3d", &[Some(&g0_layout), Some(&s3_layout)]);
        let axes_draw = pipe(
            "axes", &s3_pl, &s3_mod, "vs_axes", "fs_color", HDR, add, lines,
        );
        // Max, not add: the rows overlap on screen; a lone packet stays as
        // bright as its height says and a busy lane does not burn to white.
        let max_c = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        };
        let waterfall_draw = pipe(
            "waterfall",
            &s3_pl,
            &s3_mod,
            "vs_waterfall",
            "fs_color",
            HDR,
            Some(wgpu::BlendState {
                color: max_c,
                alpha: max_c,
            }),
            lines,
        );
        let waterfall_pick = pipe(
            "waterfall pick",
            &s3_pl,
            &s3_mod,
            "vs_waterfall",
            "fs_pick",
            PICK_FORMAT,
            None,
            lines,
        );
        let trigram_draw = pipe(
            "trigram",
            &s3_pl,
            &s3_mod,
            "vs_trigram",
            "fs_point",
            HDR,
            add,
            tri,
        );
        let trigram_pick = pipe(
            "trigram pick",
            &s3_pl,
            &s3_mod,
            "vs_trigram",
            "fs_pick",
            PICK_FORMAT,
            None,
            tri,
        );

        let prim = |label, vs, fs, format, blend, topology| {
            pipe(label, &s3_pl, &s3_mod, vs, fs, format, blend, topology)
        };
        let prim_line = prim("prim lines", "vs_prim_line", "fs_color", HDR, add, lines);
        let prim_tri = prim("prim tris", "vs_prim_tri", "fs_color", HDR, add, tri);
        let prim_disc = prim("prim discs", "vs_prim_disc", "fs_disc", HDR, add, tri);
        let prim_line_pick = prim(
            "prim lines pick",
            "vs_prim_line",
            "fs_pick",
            PICK_FORMAT,
            None,
            lines,
        );
        let prim_tri_pick = prim(
            "prim tris pick",
            "vs_prim_tri",
            "fs_pick",
            PICK_FORMAT,
            None,
            tri,
        );
        let prim_disc_pick = prim(
            "prim discs pick",
            "vs_prim_disc",
            "fs_disc_pick",
            PICK_FORMAT,
            None,
            tri,
        );

        // --- post ---
        let post_mod = gpu::shader(d, "post", POST);
        let frag = wgpu::ShaderStages::FRAGMENT;
        let post_g0_layout = gpu::layout(
            d,
            "post g0",
            &[gpu::uniform_entry(0, frag), gpu::sampler_entry(1, frag)],
        );
        let tex_layout = gpu::layout(
            d,
            "post tex",
            &[gpu::texture_entry(0, frag), gpu::texture_entry(1, frag)],
        );
        let post_pl = gpu::pipeline_layout(d, "post", &[Some(&post_g0_layout), Some(&tex_layout)]);
        let mk = |label: &'static str, fs: &'static str, format, blend| {
            pipe(
                label, &post_pl, &post_mod, "vs_full", fs, format, blend, tri,
            )
        };
        let p_trail = mk("trail", "fs_trail", HDR, None);
        let p_down_first = mk("down first", "fs_down_first", HDR, None);
        let p_down = mk("down", "fs_down", HDR, None);
        let p_up = mk("up", "fs_up", HDR, add);
        let p_composite = mk("composite", "fs_composite", output_format, None);
        let p_composite_mix = mk(
            "composite mix",
            "fs_composite",
            output_format,
            Some(gpu::CONSTANT_MIX),
        );

        let reduced = ctx.reduced.is_some();
        Arc::new(GpuShared {
            quality_level: std::sync::atomic::AtomicU8::new(if reduced {
                Quality::MIN_LEVEL
            } else {
                0
            }),
            preset: std::sync::atomic::AtomicU8::new(crate::quality::Preset::High as u8),
            blur: std::sync::atomic::AtomicBool::new(false),
            reduced,
            output_format,
            palette: Palette::default(),
            atlas_tex,
            atlas_view,
            linear,
            g0_layout,
            sim_layout,
            rain_ro,
            shape_ro,
            spark_ro,
            waves_layout,
            text_layout,
            post_g0_layout,
            tex_layout,
            s3_layout,
            mesh_buf,
            meshes,
            rain_draw,
            rain_pick,
            rain_scatter,
            rain_update,
            shape_solid,
            shape_line,
            shape_pick_solid,
            shape_pick_line,
            shape_scatter,
            shape_update,
            icon_solid,
            icon_line,
            spark_draw,
            spark_pick,
            spark_scatter,
            spark_update,
            icon_spark,
            waves_draw,
            text_draw,
            p_trail,
            p_down_first,
            p_down,
            p_up,
            p_composite,
            p_composite_mix,
            axes_draw,
            waterfall_draw,
            waterfall_pick,
            trigram_draw,
            trigram_pick,
            prim_line,
            prim_tri,
            prim_disc,
            prim_line_pick,
            prim_tri_pick,
            prim_disc_pick,
        })
    }

    /// Upload glyph cells rasterised since the last frame (dynamic atlas).
    pub fn upload_atlas_cells(&self, queue: &wgpu::Queue, atlas: &Atlas) {
        for (g, px) in atlas.take_dirty() {
            let (x, y) = Atlas::cell_origin(g);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.atlas_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x, y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &px,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(CELL),
                    rows_per_image: Some(CELL),
                },
                wgpu::Extent3d {
                    width: CELL,
                    height: CELL,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    fn palette_gpu(&self) -> [[f32; 4]; 16] {
        let mut palette = [[0.0f32; 4]; 16];
        for vc in VisualClass::ALL {
            let l = self.palette.color(vc).linear();
            palette[vc.index()] = [l[0], l[1], l[2], 1.0];
        }
        palette
    }

    /// Globals buffer + group 0 (per panel / overlay: resolution and camera
    /// differ).
    fn globals(&self, d: &wgpu::Device) -> (crate::gpu::TrackedBuffer, wgpu::BindGroup) {
        let buf = gpu::uniform_buffer(d, "globals", std::mem::size_of::<GlobalsGpu>() as u64);
        let bg = gpu::bind_group(
            d,
            "g0",
            &self.g0_layout,
            &[
                buf.as_entire_binding(),
                wgpu::BindingResource::TextureView(&self.atlas_view),
                wgpu::BindingResource::Sampler(&self.linear),
            ],
        );
        (buf, bg)
    }

    /// Bind group for a 3D scene's data.
    pub fn s3_bind_group(
        &self,
        d: &wgpu::Device,
        data: &wgpu::Buffer,
        params: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        gpu::bind_group(
            d,
            "scene3d",
            &self.s3_layout,
            &[data.as_entire_binding(), params.as_entire_binding()],
        )
    }
}

/// Render quality of the panels; lowered one step per out-of-memory error
/// (half resolution, then no bloom, then no trails).
/// Render scale of the panels behind the launcher menu: scaled up with
/// linear filtering they are a soft blur of the running scene (and cheap on
/// a software renderer).
pub const MENU_BLUR_SCALE: f32 = 0.22;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    /// Render targets are this share of the panel size (upscaled when
    /// composited).
    pub scale: f32,
    pub bloom: bool,
    pub trails: bool,
}

impl Quality {
    pub const FULL: Quality = Quality {
        scale: 1.0,
        bloom: true,
        trails: true,
    };
    /// Lowest step.
    pub const MIN_LEVEL: u8 = 3;

    pub fn level(n: u8) -> Quality {
        match n {
            0 => Quality::FULL,
            1 => Quality {
                scale: 0.5,
                ..Quality::FULL
            },
            2 => Quality {
                scale: 0.5,
                bloom: false,
                trails: true,
            },
            _ => Quality {
                scale: 0.5,
                bloom: false,
                trails: false,
            },
        }
    }

    /// This (out-of-memory) step applied to a preset's targets: the scales
    /// multiply, bloom and trails need both.
    pub fn within(self, preset: Quality) -> Quality {
        Quality {
            scale: self.scale * preset.scale,
            bloom: self.bloom && preset.bloom,
            trails: self.trails && preset.trails,
        }
    }

    /// Target size for a panel of `w`×`h` px.
    pub fn target_size(&self, w: u32, h: u32) -> (u32, u32) {
        let f = |v: u32| ((v as f32 * self.scale).round() as u32).clamp(1, 8192);
        (f(w), f(h))
    }
}

/// Every size-dependent GPU resource of one panel: HDR scene, trails
/// ping-pong, bloom chain, the bind groups that sample them and the pick
/// (ID) buffer. Rebuilt only as a whole (`PanelTargets::new`), so no view or
/// bind group can outlive the textures it points to; nothing outside this
/// struct keeps a view of them. Dropping it hands the textures to the
/// graveyard (`gpu::GpuMem`), which `destroy()`s them as soon as the GPU
/// has finished the last frame that used them.
///
/// Memory at w×h (Rgba16Float, 8 B/px): scene + 2 trails = 24·w·h B, bloom
/// chain (1/4 + 1/16 + … of w·h) ≈ 2.7·w·h B, so ≈ 26.7·w·h B per panel;
/// without bloom 24·w·h, without trails one texture, 8·w·h.
struct PanelTargets {
    width: u32,
    height: u32,
    /// Trails on: scene and two trail textures; off: the scene is drawn
    /// straight into `trail[0]`.
    trails: bool,
    _scene_tex: Option<crate::gpu::TrackedTexture>,
    scene: wgpu::TextureView,
    _trail_tex: [crate::gpu::TrackedTexture; 2],
    trail: [wgpu::TextureView; 2],
    _mip_tex: Vec<crate::gpu::TrackedTexture>,
    mips: Vec<wgpu::TextureView>,
    /// trail pass: [parity] -> (scene, trail[1-parity])
    bg_trail: [wgpu::BindGroup; 2],
    /// first down pass: [parity] -> trail[parity]
    bg_down_first: [wgpu::BindGroup; 2],
    /// down k (k>=1): mips[k-1]
    bg_down: Vec<wgpu::BindGroup>,
    /// up into mip k from mips[k+1]
    bg_up: Vec<wgpu::BindGroup>,
    /// composite: [parity] -> (trail[parity], mips[0])
    bg_composite: [wgpu::BindGroup; 2],
    /// ID buffer for picking, created on the first click at this size.
    pick: Option<PickTarget>,
}

struct PickTarget {
    tex: crate::gpu::TrackedTexture,
    view: wgpu::TextureView,
    staging: crate::gpu::TrackedBuffer,
}

impl PanelTargets {
    fn bytes(&self) -> u64 {
        self._scene_tex.as_ref().map_or(0, |t| t.bytes())
            + self._trail_tex.iter().map(|t| t.bytes()).sum::<u64>()
            + self._mip_tex.iter().map(|t| t.bytes()).sum::<u64>()
            + self.pick.as_ref().map_or(0, |p| p.tex.bytes())
    }

    fn new(
        d: &wgpu::Device,
        tex_layout: &wgpu::BindGroupLayout,
        name: &str,
        w: u32,
        h: u32,
        q: Quality,
    ) -> PanelTargets {
        let (w, h) = (w.max(1), h.max(1));
        let (t0, v0) = gpu::hdr_texture(d, &format!("{name} trail0 {w}x{h}"), w, h);
        let (scene_tex, scene, t1, v1) = if q.trails {
            let (st, sv) = gpu::hdr_texture(d, &format!("{name} scene {w}x{h}"), w, h);
            let (t1, v1) = gpu::hdr_texture(d, &format!("{name} trail1 {w}x{h}"), w, h);
            (Some(st), sv, t1, v1)
        } else {
            let (t1, v1) = gpu::hdr_texture(d, &format!("{name} trail1 unused"), 1, 1);
            (None, v0.clone(), t1, v1)
        };
        let mut mip_tex = Vec::new();
        let mut mips = Vec::new();
        for k in 0..BLOOM_LEVELS {
            let s = 2u32 << k;
            let (bw, bh) = if q.bloom {
                ((w / s).max(1), (h / s).max(1))
            } else {
                (1, 1)
            };
            let (t, v) = gpu::hdr_texture(d, &format!("{name} bloom{k} {bw}x{bh}"), bw, bh);
            mip_tex.push(t);
            mips.push(v);
        }
        let pair = |what: String, a: &wgpu::TextureView, b: &wgpu::TextureView| {
            gpu::bind_group(
                d,
                &format!("{name} {what}"),
                tex_layout,
                &[
                    wgpu::BindingResource::TextureView(a),
                    wgpu::BindingResource::TextureView(b),
                ],
            )
        };
        let bg_trail = [
            pair("trail p0".into(), &scene, &v1),
            pair("trail p1".into(), &scene, &v0),
        ];
        let bg_down_first = [
            pair("bloom down p0".into(), &v0, &v0),
            pair("bloom down p1".into(), &v1, &v1),
        ];
        let bg_down = (1..BLOOM_LEVELS)
            .map(|k| pair(format!("bloom down{k}"), &mips[k - 1], &mips[k - 1]))
            .collect();
        let bg_up = (0..BLOOM_LEVELS - 1)
            .map(|k| pair(format!("bloom up{k}"), &mips[k + 1], &mips[k + 1]))
            .collect();
        let bg_composite = [
            pair("composite p0".into(), &v0, &mips[0]),
            pair("composite p1".into(), &v1, &mips[0]),
        ];
        PanelTargets {
            width: w,
            height: h,
            trails: q.trails,
            _scene_tex: scene_tex,
            scene,
            _trail_tex: [t0, t1],
            trail: [v0, v1],
            _mip_tex: mip_tex,
            mips,
            bg_trail,
            bg_down_first,
            bg_down,
            bg_up,
            bg_composite,
            pick: None,
        }
    }
}

/// Viewport of a panel inside the window (px).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Viewport {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Viewport {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }

    fn apply(&self, rp: &mut wgpu::RenderPass<'_>) {
        rp.set_viewport(self.x, self.y, self.w, self.h, 0.0, 1.0);
        rp.set_scissor_rect(
            self.x.max(0.0) as u32,
            self.y.max(0.0) as u32,
            self.w.max(1.0) as u32,
            self.h.max(1.0) as u32,
        );
    }
}

/// One panel's GPU state.
pub struct Renderer {
    pub shared: Arc<GpuShared>,
    globals: crate::gpu::TrackedBuffer,
    pub g0: wgpu::BindGroup,

    pub drops: ParticleSystem<DropGpu>,
    glyphs: crate::gpu::TrackedBuffer,
    rain_bg: wgpu::BindGroup,
    pub shapes: Vec<ParticleSystem<ShapeGpu>>,
    shape_bgs: Vec<wgpu::BindGroup>,
    pub sparks: ParticleSystem<SparkGpu>,
    spark_bg: wgpu::BindGroup,
    waves_buf: crate::gpu::TrackedBuffer,
    waves_bg: wgpu::BindGroup,
    waves_active: bool,

    text_buf: crate::gpu::TrackedBuffer,
    text_bg: wgpu::BindGroup,
    text_count: u32,

    post_buf: crate::gpu::TrackedBuffer,
    post_g0: wgpu::BindGroup,
    /// Name in GPU labels ("panel 2"), so validation errors say which panel.
    name: String,
    targets: PanelTargets,
    /// Panel size the targets serve (px); the targets are `quality.scale`
    /// of it.
    logical: (u32, u32),
    quality: Quality,
    parity: usize,
    bloom_on: bool,
    /// Below 1 the output is mixed over the previous scene's last frame
    /// (kiosk crossfade); panel text is drawn only at 1.
    pub opacity: f32,

    pub cell: [f32; 2],
    pub rows: u32,
    pub glyph_scale: f32,
}

/// A panel text item from panel px into target px (`kx`, `ky` = target /
/// panel size).
pub fn scale_text_item(t: &TextItem, kx: f32, ky: f32) -> TextItem {
    let mut o = *t;
    o.rect = [
        t.rect[0] * kx,
        t.rect[1] * ky,
        t.rect[2] * kx,
        t.rect[3] * ky,
    ];
    // Rounded rectangles carry their corner radius in px.
    if o.info[1] > 1.5 {
        o.info[2] *= kx.min(ky);
    }
    o
}

impl Renderer {
    pub fn new(
        ctx: &GpuCtx,
        shared: Arc<GpuShared>,
        name: &str,
        width: u32,
        height: u32,
    ) -> Renderer {
        let d = &ctx.device;
        let sh = &shared;
        let (globals, g0) = sh.globals(d);
        let drops = ParticleSystem::<DropGpu>::new(d, "drops", DROP_CAP, 4096, &sh.sim_layout);
        let glyphs = gpu::storage_buffer(d, "glyphs", GLYPH_RING as u64 * 2);
        let rain_bg = gpu::bind_group(
            d,
            "rain",
            &sh.rain_ro,
            &[drops.buffer.as_entire_binding(), glyphs.as_entire_binding()],
        );
        let shapes: Vec<ParticleSystem<ShapeGpu>> = ShapeKind::ALL
            .iter()
            .map(|k| {
                ParticleSystem::new(d, &format!("shapes {k:?}"), SHAPE_CAP, 512, &sh.sim_layout)
            })
            .collect();
        let shape_bgs = shapes
            .iter()
            .map(|s| {
                gpu::bind_group(
                    d,
                    "shape",
                    &sh.shape_ro,
                    &[
                        s.buffer.as_entire_binding(),
                        sh.mesh_buf.as_entire_binding(),
                    ],
                )
            })
            .collect();
        let sparks = ParticleSystem::<SparkGpu>::new(d, "sparks", SPARK_CAP, 4096, &sh.sim_layout);
        let spark_bg = gpu::bind_group(
            d,
            "sparks",
            &sh.spark_ro,
            &[sparks.buffer.as_entire_binding()],
        );
        let waves_buf = gpu::uniform_buffer(d, "waves", std::mem::size_of::<WavesGpu>() as u64);
        let waves_bg = gpu::bind_group(
            d,
            "waves",
            &sh.waves_layout,
            &[waves_buf.as_entire_binding()],
        );
        let text_buf = gpu::storage_buffer(
            d,
            "panel text",
            (PANEL_TEXT_CAP * std::mem::size_of::<TextItem>()) as u64,
        );
        let text_bg = gpu::bind_group(d, "text", &sh.text_layout, &[text_buf.as_entire_binding()]);
        let post_buf = gpu::uniform_buffer(d, "post", std::mem::size_of::<PostGpu>() as u64);
        let post_g0 = gpu::bind_group(
            d,
            "post g0",
            &sh.post_g0_layout,
            &[
                post_buf.as_entire_binding(),
                wgpu::BindingResource::Sampler(&sh.linear),
            ],
        );
        let quality = shared.quality();
        let logical = (width.max(1), height.max(1));
        let (tw, th) = quality.target_size(logical.0, logical.1);
        let targets = PanelTargets::new(d, &sh.tex_layout, name, tw, th, quality);
        let mut r = Renderer {
            shared: shared.clone(),
            globals,
            g0,
            drops,
            glyphs,
            rain_bg,
            shapes,
            shape_bgs,
            sparks,
            spark_bg,
            waves_buf,
            waves_bg,
            waves_active: false,
            text_buf,
            text_bg,
            text_count: 0,
            post_buf,
            post_g0,
            name: name.to_string(),
            targets,
            logical,
            quality,
            parity: 0,
            bloom_on: true,
            opacity: 1.0,
            cell: [0.0; 2],
            rows: 0,
            glyph_scale: 1.12,
        };
        r.update_layout();
        if r.shared.reduced {
            r.drops.thin(2);
            r.sparks.thin(2);
            for s in &mut r.shapes {
                s.thin(2);
            }
        }
        r
    }

    pub fn size(&self) -> (u32, u32) {
        (self.targets.width, self.targets.height)
    }

    /// Panel size in px (the targets may be smaller, see [`Quality`]).
    pub fn logical_size(&self) -> (u32, u32) {
        self.logical
    }

    pub fn quality(&self) -> Quality {
        self.quality
    }

    /// Bytes of the current target set (as counted in `gpu::MEM`).
    pub fn target_bytes(&self) -> u64 {
        self.targets.bytes()
    }

    /// The panel is now `w`×`h` px: rebuild the targets if their size
    /// changes.
    pub fn resize(&mut self, ctx: &GpuCtx, w: u32, h: u32) {
        let logical = (w.max(1), h.max(1));
        let target = self.quality.target_size(logical.0, logical.1);
        if logical == self.logical && target == self.size() {
            return;
        }
        self.logical = logical;
        self.rebuild_targets(ctx);
    }

    /// New quality (out-of-memory degradation): rebuild at the panel size.
    pub fn set_quality(&mut self, ctx: &GpuCtx, q: Quality) {
        if q != self.quality {
            self.quality = q;
            self.rebuild_targets(ctx);
        }
    }

    /// Replace all size-dependent resources at once (resize, quality,
    /// recovery after a GPU error). The old set goes to the graveyard
    /// first, so its memory is freed before (`gpu::collect`) or soon after
    /// the new one is allocated. The trails start dark again.
    fn rebuild_targets(&mut self, ctx: &GpuCtx) {
        let (w, h) = self.quality.target_size(self.logical.0, self.logical.1);
        self.release_targets(ctx);
        self.targets = PanelTargets::new(
            &ctx.device,
            &self.shared.tex_layout,
            &self.name,
            w,
            h,
            self.quality,
        );
        self.parity = 0;
        self.update_layout();
    }

    /// Hidden panel or out-of-memory: keep only a 1×1 placeholder set. The
    /// next [`resize`](Self::resize) to a real size builds it again.
    pub fn release_targets(&mut self, ctx: &GpuCtx) {
        let tiny = Quality {
            scale: 1.0,
            bloom: false,
            trails: false,
        };
        self.targets =
            PanelTargets::new(&ctx.device, &self.shared.tex_layout, &self.name, 1, 1, tiny);
        self.parity = 0;
    }

    /// The targets are the 1×1 placeholder.
    pub fn released(&self) -> bool {
        self.size() == (1, 1) && self.logical != (1, 1)
    }

    /// Rebuild at the current size (after an uncaptured GPU error).
    pub fn recover(&mut self, ctx: &GpuCtx) {
        self.rebuild_targets(ctx);
    }

    fn update_layout(&mut self) {
        let h = self.targets.height as f32;
        let cell_h = (h / 50.0).max(12.0);
        let cell_w = (cell_h * 0.8).round().max(9.0);
        self.cell = [cell_w, cell_h];
        self.rows = (h / cell_h).ceil() as u32;
    }

    pub fn cols(&self) -> u32 {
        (self.targets.width as f32 / self.cell[0]).floor().max(1.0) as u32
    }

    /// Upload glyphs at ring slot `start` (even; len padded by caller).
    pub fn upload_glyphs(&self, queue: &wgpu::Queue, start: u32, glyphs: &[u16]) {
        if glyphs.is_empty() {
            return;
        }
        let start = start & (GLYPH_RING - 1);
        let first = ((GLYPH_RING - start) as usize).min(glyphs.len());
        queue.write_buffer(
            &self.glyphs,
            start as u64 * 2,
            bytemuck::cast_slice(&glyphs[..first]),
        );
        if first < glyphs.len() {
            queue.write_buffer(&self.glyphs, 0, bytemuck::cast_slice(&glyphs[first..]));
        }
    }

    pub fn reclaim(&mut self, now: f64) {
        self.drops.reclaim(now);
        for s in &mut self.shapes {
            s.reclaim(now);
        }
        self.sparks.reclaim(now);
    }

    pub fn live_particles(&self) -> (u32, u32, u32) {
        (
            self.drops.alloc.live(),
            self.shapes.iter().map(|s| s.alloc.live()).sum(),
            self.sparks.alloc.live(),
        )
    }

    pub fn dropped_spawns(&self) -> u64 {
        self.drops.dropped_spawns
            + self.sparks.dropped_spawns
            + self.shapes.iter().map(|s| s.dropped_spawns).sum::<u64>()
    }

    /// Write uniforms and spawns for this frame.
    pub fn prepare(&mut self, ctx: &GpuCtx, atlas: &Atlas, p: &FrameParams<'_>) {
        let q = &ctx.queue;
        let g = GlobalsGpu {
            resolution: [self.targets.width as f32, self.targets.height as f32],
            time: p.time,
            dt: p.dt,
            cell: self.cell,
            rows: self.rows as f32,
            glyph_scale: self.glyph_scale,
            info: [
                atlas.kana_start,
                atlas.kana_count,
                atlas.digit_start,
                GLYPH_RING - 1,
            ],
            palette: self.shared.palette_gpu(),
            view_proj: p.camera.view_proj.to_cols_array_2d(),
            cam: [
                p.camera.through_2d as u32 as f32,
                p.camera.depth_spread,
                0.0,
                0.0,
            ],
        };
        q.write_buffer(&self.globals, 0, bytemuck::bytes_of(&g));

        self.drops.upload(q);
        for s in &mut self.shapes {
            s.upload(q);
        }
        self.sparks.upload(q);

        // The waves are a screen-space effect: not drawn while the camera
        // looks at the panel from the side.
        self.waves_active = p.waves.count > 0 && !p.camera.through_2d;
        if self.waves_active {
            q.write_buffer(&self.waves_buf, 0, bytemuck::bytes_of(p.waves));
        }

        let n = p.text.len().min(PANEL_TEXT_CAP);
        if n > 0 {
            // Panel text is laid out in panel px, but the shader maps px
            // with the target size: at a reduced render scale it is scaled
            // into target px, else labels came out twice as large (rc3 on
            // a GPU-less VM).
            let kx = self.targets.width as f32 / self.logical.0.max(1) as f32;
            let ky = self.targets.height as f32 / self.logical.1.max(1) as f32;
            if (kx - 1.0).abs() > 1e-4 || (ky - 1.0).abs() > 1e-4 {
                let scaled: Vec<TextItem> = p.text[..n]
                    .iter()
                    .map(|t| scale_text_item(t, kx, ky))
                    .collect();
                q.write_buffer(&self.text_buf, 0, bytemuck::cast_slice(&scaled));
            } else {
                q.write_buffer(&self.text_buf, 0, bytemuck::cast_slice(&p.text[..n]));
            }
        }
        self.text_count = n as u32;

        self.bloom_on = p.post.bloom && self.quality.bloom;
        let post = PostGpu {
            decay: if p.post_dt > 0.0 {
                (-p.post_dt / 0.06).exp()
            } else {
                1.0
            },
            threshold: 0.5,
            knee: 0.35,
            bloom: if self.bloom_on { 0.8 } else { 0.0 },
            exposure: 1.05,
            scanlines: if p.post.scanlines { 0.10 } else { 0.0 },
            vignette: 0.32,
            glitch: p.glitch,
            glitch_seed: (p.glitch_seed % 65_521) as f32,
            crt: p.post.crt as u32 as f32,
            chroma: p.post.chroma as u32 as f32,
            trails_on: p.post.trails as u32 as f32,
            brightness: p.brightness.clamp(0.0, 1.0),
            _pad: [0.0; 3],
            bg: [0.0015, 0.0045, 0.0025, 0.0],
        };
        q.write_buffer(&self.post_buf, 0, bytemuck::bytes_of(&post));
    }

    fn draw_particles(&self, rp: &mut wgpu::RenderPass<'_>, pick: bool) {
        let sh = &self.shared;
        rp.set_bind_group(0, &self.g0, &[]);
        if self.waves_active && !pick {
            rp.set_pipeline(&sh.waves_draw);
            rp.set_bind_group(1, &self.waves_bg, &[]);
            rp.draw(0..3, 0..1);
        }
        let n = self.drops.draw_count();
        if n > 0 {
            rp.set_pipeline(if pick { &sh.rain_pick } else { &sh.rain_draw });
            rp.set_bind_group(1, &self.rain_bg, &[]);
            rp.draw(0..MAX_TRAIL * 6, 0..n);
        }
        for (i, kind) in ShapeKind::ALL.iter().enumerate() {
            let n = self.shapes[i].draw_count();
            if n == 0 {
                continue;
            }
            rp.set_pipeline(match (kind.is_line(), pick) {
                (true, false) => &sh.shape_line,
                (false, false) => &sh.shape_solid,
                (true, true) => &sh.shape_pick_line,
                (false, true) => &sh.shape_pick_solid,
            });
            rp.set_bind_group(1, &self.shape_bgs[i], &[]);
            let r = sh.meshes.ranges[i];
            rp.draw(r.first..r.first + r.count, 0..n);
        }
        let n = self.sparks.draw_count();
        if n > 0 {
            rp.set_pipeline(if pick { &sh.spark_pick } else { &sh.spark_draw });
            rp.set_bind_group(1, &self.spark_bg, &[]);
            rp.draw(0..6, 0..n);
        }
    }

    /// Encode simulation, scene and post passes, then composite the panel
    /// (and its text) into `vp` of `output` (which the caller has cleared).
    pub fn encode(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        output: &wgpu::TextureView,
        vp: Viewport,
        scene3d: &dyn Draw3d,
    ) {
        let sh = self.shared.clone();
        // 1. particles
        {
            let mut cp = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("particles"),
                timestamp_writes: None,
            });
            cp.set_bind_group(0, &self.g0, &[]);
            self.drops
                .dispatch(&mut cp, &sh.rain_scatter, &sh.rain_update);
            for s in &self.shapes {
                s.dispatch(&mut cp, &sh.shape_scatter, &sh.shape_update);
            }
            self.sparks
                .dispatch(&mut cp, &sh.spark_scatter, &sh.spark_update);
        }

        // Without trails (lowest quality) the scene goes straight into
        // trail[0] and parity stays 0.
        let trails = self.targets.trails;
        if !trails {
            self.parity = 0;
        }
        // 2. scene (HDR)
        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.scene,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.draw_particles(&mut rp, false);
            rp.set_bind_group(0, &self.g0, &[]);
            scene3d.draw(&mut rp, &sh);
        }

        // 3. trails: trail[p] = max(scene, trail[1-p] * decay)
        let p = self.parity;
        if trails {
            self.fullscreen(
                encoder,
                "trail",
                &self.targets.trail[p],
                &sh.p_trail,
                &self.targets.bg_trail[p],
                true,
            );
        }

        // 4. bloom
        if self.bloom_on {
            self.fullscreen(
                encoder,
                "bloom down",
                &self.targets.mips[0],
                &sh.p_down_first,
                &self.targets.bg_down_first[p],
                true,
            );
            for k in 1..BLOOM_LEVELS {
                self.fullscreen(
                    encoder,
                    "bloom down",
                    &self.targets.mips[k],
                    &sh.p_down,
                    &self.targets.bg_down[k - 1],
                    true,
                );
            }
            for k in (0..BLOOM_LEVELS - 1).rev() {
                self.fullscreen(
                    encoder,
                    "bloom up",
                    &self.targets.mips[k],
                    &sh.p_up,
                    &self.targets.bg_up[k],
                    false,
                );
            }
        }

        // 5. composite + panel text
        self.encode_output_with(encoder, output, vp, p, true);
        self.parity = 1 - p;
    }

    /// Composite the most recent frame again (F12 screenshots, snapshots).
    pub fn encode_output_again(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        output: &wgpu::TextureView,
        vp: Viewport,
    ) {
        // parity was flipped after the last encode; the latest trail is 1-parity.
        self.encode_output_with(encoder, output, vp, 1 - self.parity, true);
    }

    /// The most recent frame without the panel text, under a crossfade.
    pub fn encode_last_frame(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        output: &wgpu::TextureView,
        vp: Viewport,
    ) {
        self.encode_output_with(encoder, output, vp, 1 - self.parity, false);
    }

    fn encode_output_with(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        output: &wgpu::TextureView,
        vp: Viewport,
        p: usize,
        text: bool,
    ) {
        let sh = &self.shared;
        let mut rp = load_pass(encoder, output, "composite");
        vp.apply(&mut rp);
        let o = self.opacity.clamp(0.0, 1.0) as f64;
        if o < 1.0 {
            rp.set_pipeline(&sh.p_composite_mix);
            rp.set_blend_constant(wgpu::Color {
                r: o,
                g: o,
                b: o,
                a: o,
            });
        } else {
            rp.set_pipeline(&sh.p_composite);
        }
        rp.set_bind_group(0, &self.post_g0, &[]);
        rp.set_bind_group(1, &self.targets.bg_composite[p], &[]);
        rp.draw(0..3, 0..1);
        if text && o >= 1.0 && self.text_count > 0 {
            rp.set_pipeline(&sh.text_draw);
            rp.set_bind_group(0, &self.g0, &[]);
            rp.set_bind_group(1, &self.text_bg, &[]);
            rp.draw(0..6, 0..self.text_count);
        }
    }

    fn fullscreen(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        label: &str,
        target: &wgpu::TextureView,
        pipe: &wgpu::RenderPipeline,
        bg: &wgpu::BindGroup,
        clear: bool,
    ) {
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: if clear {
                        wgpu::LoadOp::Clear(wgpu::Color::BLACK)
                    } else {
                        wgpu::LoadOp::Load
                    },
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_pipeline(pipe);
        rp.set_bind_group(0, &self.post_g0, &[]);
        rp.set_bind_group(1, bg, &[]);
        rp.draw(0..3, 0..1);
    }

    /// Pick id under panel pixel (x, y): draws the panel's objects into the
    /// ID buffer (with the globals of the last frame, i.e. what is on
    /// screen) and returns the nearest non-zero id within [`PICK_RADIUS`].
    pub fn pick(&mut self, ctx: &GpuCtx, x: u32, y: u32, scene3d: &dyn Draw3d) -> Option<u32> {
        let (w, h) = self.size();
        // Panel px -> target px (reduced quality, or a pending resize).
        let x = (x as u64 * w as u64 / self.logical.0.max(1) as u64) as u32;
        let y = (y as u64 * h as u64 / self.logical.1.max(1) as u64) as u32;
        if x >= w || y >= h {
            return None;
        }
        let side = PICK_RADIUS * 2 + 1;
        if self.targets.pick.is_none() {
            let tex = gpu::create_texture(
                &ctx.device,
                &wgpu::TextureDescriptor {
                    label: Some(&format!("{} pick ids", self.name)),
                    size: wgpu::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: PICK_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                },
            );
            let view = tex.create_view(&wgpu::TextureViewDescriptor {
                label: Some(&format!("{} pick ids view", self.name)),
                ..Default::default()
            });
            let staging = gpu::create_buffer(
                &ctx.device,
                &wgpu::BufferDescriptor {
                    label: Some(&format!("{} pick staging", self.name)),
                    size: 256 * side as u64,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                },
            );
            self.targets.pick = Some(PickTarget { tex, view, staging });
        }
        let pt = self.targets.pick.as_ref()?;
        let mut encoder = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pick"),
            });
        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pick"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &pt.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.draw_particles(&mut rp, true);
            rp.set_bind_group(0, &self.g0, &[]);
            scene3d.draw_pick(&mut rp, &self.shared);
        }
        let x0 = x
            .saturating_sub(PICK_RADIUS)
            .min(w.saturating_sub(side.min(w)));
        let y0 = y
            .saturating_sub(PICK_RADIUS)
            .min(h.saturating_sub(side.min(h)));
        let cw = side.min(w);
        let ch = side.min(h);
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &pt.tex,
                mip_level: 0,
                origin: wgpu::Origin3d { x: x0, y: y0, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &pt.staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(256),
                    rows_per_image: Some(ch),
                },
            },
            wgpu::Extent3d {
                width: cw,
                height: ch,
                depth_or_array_layers: 1,
            },
        );
        ctx.queue.submit([encoder.finish()]);
        let slice = pt.staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r.is_ok());
        });
        let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
        if !rx.recv().unwrap_or(false) {
            return None;
        }
        let mut best: Option<(u32, u32)> = None;
        if let Ok(data) = slice.get_mapped_range() {
            for row in 0..ch {
                let line: &[u32] = bytemuck::cast_slice(
                    &data[(row * 256) as usize..(row * 256 + cw * 4) as usize],
                );
                for (col, &id) in line.iter().enumerate() {
                    if id == 0 {
                        continue;
                    }
                    let dx = (x0 + col as u32).abs_diff(x);
                    let dy = (y0 + row).abs_diff(y);
                    let d2 = dx * dx + dy * dy;
                    if best.is_none_or(|(bd, _)| d2 < bd) {
                        best = Some((d2, id));
                    }
                }
            }
        }
        pt.staging.unmap();
        best.map(|(_, id)| id)
    }
}

fn load_pass<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    output: &wgpu::TextureView,
    label: &str,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: output,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

/// GPU timing via timestamp queries (when supported), one readback in
/// flight at a time.
struct GpuTimer {
    set: wgpu::QuerySet,
    resolve: crate::gpu::TrackedBuffer,
    staging: crate::gpu::TrackedBuffer,
    state: Arc<AtomicU8>, // 0 idle, 1 recording, 2 mapping, 3 ready
    period_ns: f32,
    last_ms: Option<f32>,
}

impl GpuTimer {
    fn new(ctx: &GpuCtx) -> Option<GpuTimer> {
        if !ctx.timestamps {
            return None;
        }
        let set = ctx.device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("timer"),
            ty: wgpu::QueryType::Timestamp,
            count: 2,
        });
        let resolve = gpu::create_buffer(
            &ctx.device,
            &wgpu::BufferDescriptor {
                label: Some("timer resolve"),
                size: 16,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            },
        );
        let staging = gpu::create_buffer(
            &ctx.device,
            &wgpu::BufferDescriptor {
                label: Some("timer staging"),
                size: 16,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            },
        );
        Some(GpuTimer {
            set,
            resolve,
            staging,
            state: Arc::new(AtomicU8::new(0)),
            period_ns: ctx.queue.get_timestamp_period(),
            last_ms: None,
        })
    }
}

/// Window overlay: HUD text, help, legend, info card, legend icons; also
/// clears the window and times the frame.
pub struct Overlay {
    shared: Arc<GpuShared>,
    globals: crate::gpu::TrackedBuffer,
    g0: wgpu::BindGroup,
    text_buf: crate::gpu::TrackedBuffer,
    text_bg: wgpu::BindGroup,
    text_count: u32,
    icon_shapes: Vec<crate::gpu::TrackedBuffer>,
    icon_shape_bgs: Vec<wgpu::BindGroup>,
    icon_shape_counts: [u32; ShapeKind::COUNT],
    icon_sparks: crate::gpu::TrackedBuffer,
    icon_spark_bg: wgpu::BindGroup,
    icon_spark_count: u32,
    timer: Option<GpuTimer>,
    timing: bool,
    pub width: u32,
    pub height: u32,
}

impl Overlay {
    pub fn new(ctx: &GpuCtx, shared: Arc<GpuShared>, width: u32, height: u32) -> Overlay {
        let d = &ctx.device;
        let sh = &shared;
        let (globals, g0) = sh.globals(d);
        let text_buf = gpu::storage_buffer(
            d,
            "text",
            (TEXT_CAP * std::mem::size_of::<TextItem>()) as u64,
        );
        let text_bg = gpu::bind_group(d, "text", &sh.text_layout, &[text_buf.as_entire_binding()]);
        let icon_shapes: Vec<crate::gpu::TrackedBuffer> = ShapeKind::ALL
            .iter()
            .map(|_| {
                gpu::storage_buffer(
                    d,
                    "icon shapes",
                    (ICON_CAP * std::mem::size_of::<ShapeGpu>()) as u64,
                )
            })
            .collect();
        let icon_shape_bgs = icon_shapes
            .iter()
            .map(|b| {
                gpu::bind_group(
                    d,
                    "icon shape",
                    &sh.shape_ro,
                    &[b.as_entire_binding(), sh.mesh_buf.as_entire_binding()],
                )
            })
            .collect();
        let icon_sparks = gpu::storage_buffer(
            d,
            "icon sparks",
            (ICON_CAP * 4 * std::mem::size_of::<SparkGpu>()) as u64,
        );
        let icon_spark_bg = gpu::bind_group(
            d,
            "icon sparks",
            &sh.spark_ro,
            &[icon_sparks.as_entire_binding()],
        );
        Overlay {
            shared: shared.clone(),
            globals,
            g0,
            text_buf,
            text_bg,
            text_count: 0,
            icon_shapes,
            icon_shape_bgs,
            icon_shape_counts: [0; ShapeKind::COUNT],
            icon_sparks,
            icon_spark_bg,
            icon_spark_count: 0,
            timer: GpuTimer::new(ctx),
            timing: false,
            width,
            height,
        }
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        self.width = w.max(1);
        self.height = h.max(1);
    }

    pub fn gpu_ms(&self) -> Option<f32> {
        self.timer.as_ref().and_then(|t| t.last_ms)
    }

    pub fn prepare(
        &mut self,
        ctx: &GpuCtx,
        atlas: &Atlas,
        time: f32,
        text: &[TextItem],
        icon_shapes: &[ShapeGpu],
        icon_sparks: &[SparkGpu],
    ) {
        let q = &ctx.queue;
        let g = GlobalsGpu {
            resolution: [self.width as f32, self.height as f32],
            time,
            dt: 0.0,
            cell: [10.0, 16.0],
            rows: 1.0,
            glyph_scale: 1.0,
            info: [
                atlas.kana_start,
                atlas.kana_count,
                atlas.digit_start,
                GLYPH_RING - 1,
            ],
            palette: self.shared.palette_gpu(),
            view_proj: glam::Mat4::IDENTITY.to_cols_array_2d(),
            cam: [0.0; 4],
        };
        q.write_buffer(&self.globals, 0, bytemuck::bytes_of(&g));
        let mut by_kind: [Vec<ShapeGpu>; ShapeKind::COUNT] = Default::default();
        for s in icon_shapes {
            let k = (s.c[1] as usize).min(ShapeKind::COUNT - 1);
            if by_kind[k].len() < ICON_CAP {
                by_kind[k].push(*s);
            }
        }
        for (k, v) in by_kind.iter().enumerate() {
            if !v.is_empty() {
                q.write_buffer(&self.icon_shapes[k], 0, bytemuck::cast_slice(v));
            }
            self.icon_shape_counts[k] = v.len() as u32;
        }
        let ns = icon_sparks.len().min(ICON_CAP * 4);
        if ns > 0 {
            q.write_buffer(
                &self.icon_sparks,
                0,
                bytemuck::cast_slice(&icon_sparks[..ns]),
            );
        }
        self.icon_spark_count = ns as u32;
        let n = text.len().min(TEXT_CAP);
        if n > 0 {
            q.write_buffer(&self.text_buf, 0, bytemuck::cast_slice(&text[..n]));
        }
        self.text_count = n as u32;
    }

    /// First pass of the frame: clear the window (panels composite with
    /// Load into their viewports); starts the GPU timer.
    pub fn begin(&mut self, encoder: &mut wgpu::CommandEncoder, output: &wgpu::TextureView) {
        self.timing = self
            .timer
            .as_ref()
            .is_some_and(|t| t.state.load(Ordering::Acquire) == 0);
        let ts = if self.timing {
            self.timer
                .as_ref()
                .map(|t| wgpu::RenderPassTimestampWrites {
                    query_set: &t.set,
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: None,
                })
        } else {
            None
        };
        let _ = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: output,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: ts,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    }

    /// Clear without timing (screenshots).
    pub fn clear(&self, encoder: &mut wgpu::CommandEncoder, output: &wgpu::TextureView) {
        let _ = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: output,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    }

    /// Last pass of the frame: HUD text and legend icons over all panels.
    pub fn encode(&mut self, encoder: &mut wgpu::CommandEncoder, output: &wgpu::TextureView) {
        self.encode_with(encoder, output, self.timing);
        if self.timing
            && let Some(t) = &self.timer
        {
            encoder.resolve_query_set(&t.set, 0..2, &t.resolve, 0);
            encoder.copy_buffer_to_buffer(&t.resolve, 0, &t.staging, 0, 16);
            t.state.store(1, Ordering::Release);
        }
        self.timing = false;
    }

    pub fn encode_again(&self, encoder: &mut wgpu::CommandEncoder, output: &wgpu::TextureView) {
        self.encode_with(encoder, output, false);
    }

    fn encode_with(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        output: &wgpu::TextureView,
        timing: bool,
    ) {
        let sh = &self.shared;
        let ts = if timing {
            self.timer
                .as_ref()
                .map(|t| wgpu::RenderPassTimestampWrites {
                    query_set: &t.set,
                    beginning_of_pass_write_index: None,
                    end_of_pass_write_index: Some(1),
                })
        } else {
            None
        };
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("overlay"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: output,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: ts,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_bind_group(0, &self.g0, &[]);
        if self.text_count > 0 {
            rp.set_pipeline(&sh.text_draw);
            rp.set_bind_group(1, &self.text_bg, &[]);
            rp.draw(0..6, 0..self.text_count);
        }
        for (i, kind) in ShapeKind::ALL.iter().enumerate() {
            let n = self.icon_shape_counts[i];
            if n == 0 {
                continue;
            }
            rp.set_pipeline(if kind.is_line() {
                &sh.icon_line
            } else {
                &sh.icon_solid
            });
            rp.set_bind_group(1, &self.icon_shape_bgs[i], &[]);
            let r = sh.meshes.ranges[i];
            rp.draw(r.first..r.first + r.count, 0..n);
        }
        if self.icon_spark_count > 0 {
            rp.set_pipeline(&sh.icon_spark);
            rp.set_bind_group(1, &self.icon_spark_bg, &[]);
            rp.draw(0..6, 0..self.icon_spark_count);
        }
    }

    /// Call after `queue.submit`: starts / completes the async timestamp
    /// readback without blocking.
    pub fn after_submit(&mut self, ctx: &GpuCtx) {
        let Some(t) = &mut self.timer else {
            let _ = ctx.device.poll(wgpu::PollType::Poll);
            return;
        };
        match t.state.load(Ordering::Acquire) {
            1 => {
                t.state.store(2, Ordering::Release);
                let st = t.state.clone();
                t.staging
                    .slice(..)
                    .map_async(wgpu::MapMode::Read, move |r| {
                        st.store(if r.is_ok() { 3 } else { 0 }, Ordering::Release);
                    });
            }
            3 => {
                if let Ok(data) = t.staging.slice(..).get_mapped_range() {
                    let v: &[u64] = bytemuck::cast_slice(&data);
                    if v[1] > v[0] {
                        t.last_ms = Some((v[1] - v[0]) as f32 * t.period_ns / 1e6);
                    }
                }
                t.staging.unmap();
                t.state.store(0, Ordering::Release);
            }
            _ => {}
        }
        let _ = ctx.device.poll(wgpu::PollType::Poll);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At half render scale panel text goes into target px: same place and
    /// size on screen (the shader maps px with the target size).
    #[test]
    fn panel_text_follows_the_render_scale() {
        let glyph = TextItem {
            rect: [100.0, 40.0, 12.0, 20.0],
            color: [1.0; 4],
            info: [5.0, 0.0, 1.0, 0.0],
        };
        let g = scale_text_item(&glyph, 0.5, 0.5);
        assert_eq!(g.rect, [50.0, 20.0, 6.0, 10.0]);
        assert_eq!(g.info[2], 1.0, "a glyph's mirror flag stays");
        let back = TextItem {
            info: [0.0, 2.0, 8.0, 0.0],
            ..glyph
        };
        assert_eq!(
            scale_text_item(&back, 0.5, 0.5).info[2],
            4.0,
            "radius in px"
        );
    }
}
