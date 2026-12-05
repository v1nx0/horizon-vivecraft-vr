//! Visor's main menu scene (`DecoratorMainMenu`): the sky (`menu_sky`) and the play-area floor
//! (`VRMenuFloor`), drawn into the eyes while no world is loaded.

/// A texture the scene draws with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tex {
    /// Untextured (`POSITION_COLOR`).
    White,
    /// `textures/environment/sun.png`.
    Sun,
    /// `textures/environment/moon_phases.png` (4x2 atlas).
    Moon,
    /// Visor's procedural glow sprite (`menu_sky::glow_sprite`).
    Glow,
    /// `visor:icon_headset.png`.
    VisorIcon,
    /// `main_menu.floor`, default `minecraft:textures/block/moss_block.png`, repeated.
    Floor,
}

/// How a batch blends over what is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Blend {
    Opaque,
    /// `defaultBlendFunc`: src alpha, one minus src alpha.
    Alpha,
    /// src alpha, one.
    Additive,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vert {
    /// In the room (Visor's pose stack after `DecoratorMainMenu.renderScene`'s translate to the
    /// room origin and turn by the room's yaw): metres, y up.
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    /// Straight (not premultiplied) RGBA 0..1, multiplied with the texture.
    pub rgba: [f32; 4],
}

/// One draw: triangles (three vertices each), in draw order.
#[derive(Clone, Debug, PartialEq)]
pub struct Batch {
    pub tex: Tex,
    pub blend: Blend,
    pub depth_test: bool,
    pub depth_write: bool,
    /// Back faces culled (GL's `enableCull`; front faces wind anticlockwise).
    pub cull: bool,
    pub verts: Vec<Vert>,
}

impl Batch {
    pub fn new(tex: Tex, blend: Blend, depth_test: bool, depth_write: bool) -> Self {
        Self { tex, blend, depth_test, depth_write, cull: false, verts: Vec::new() }
    }

    /// A quad, corners in order round it, as two triangles.
    pub fn quad(&mut self, c: [Vert; 4]) {
        self.verts.extend([c[0], c[1], c[2], c[0], c[2], c[3]]);
    }
}

/// `VRMenuFloor.render`: the play area (`width` x `length` metres, centred on the room origin)
/// and a second one a metre bigger each side 5 mm below, moss repeated 4 times a metre, grey 128.
pub fn floor(width: f32, length: f32) -> Batch {
    let mut b = Batch::new(Tex::Floor, Blend::Alpha, true, true);
    b.cull = true;
    let grey = 128.0 / 255.0;
    for i in 0..2 {
        let (w, l) = (width + i as f32 * 2.0, length + i as f32 * 2.0);
        let (x0, z0, y) = (-w / 2.0, -l / 2.0, 0.005 * -(i as f32));
        let repeat = 4.0;
        let v = |x: f32, z: f32, u: f32, t: f32| Vert { pos: [x0 + x, y, z0 + z], uv: [u, t], rgba: [grey, grey, grey, 1.0] };
        b.quad([v(0.0, 0.0, 0.0, 0.0), v(0.0, l, 0.0, repeat * l), v(w, l, repeat * w, repeat * l), v(w, 0.0, repeat * w, 0.0)]);
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vr_menu_floor() {
        let b = floor(2.0, 3.0);
        assert_eq!(b.verts.len(), 12);
        assert_eq!(b.verts[0].pos, [-1.0, 0.0, -1.5]);
        assert_eq!(b.verts[2].uv, [8.0, 12.0]);
        assert_eq!(b.verts[6].pos, [-2.0, -0.005, -2.5]);
    }
}

/// Textures the game gives the scene from its resource packs ([`set_texture`]): straight RGBA8.
static TEXTURES: std::sync::Mutex<Vec<(Tex, Vec<u8>, [u32; 2])>> = std::sync::Mutex::new(Vec::new());

/// The game's pack picture for `tex` (sun, moon atlas, floor), replacing the last one.
pub fn set_texture(tex: Tex, rgba: Vec<u8>, size: [u32; 2]) {
    if size.contains(&0) || rgba.len() != (size[0] * size[1] * 4) as usize {
        return;
    }
    let mut all = TEXTURES.lock().unwrap_or_else(|e| e.into_inner());
    all.retain(|t| t.0 != tex);
    all.push((tex, rgba, size));
    GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// Bumped by each [`set_texture`], so the renderer uploads them again.
static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

const WGSL: &str = r#"
struct U { view_proj: mat4x4<f32> };
@group(0) @binding(0) var<uniform> u: U;
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var samp: sampler;
struct V { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) rgba: vec4<f32> };
@vertex fn vs(@location(0) pos: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) rgba: vec4<f32>) -> V {
    return V(u.view_proj * vec4<f32>(pos, 1.0), uv, rgba);
}
@fragment fn fs(v: V) -> @location(0) vec4<f32> {
    let c = textureSample(tex, samp, v.uv) * v.rgba;
    if (c.a < 0.004) { discard; }
    return c;
}
"#;

/// The eyes' target format: Minecraft's GL framebuffer is not sRGB, so textures, vertex colours
/// and blending stay gamma-encoded as Visor draws them; the runtime's sRGB swapchain decodes it.
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Draws [`Batch`]es into an eye's picture.
pub struct Renderer {
    module: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    tex_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    pipelines: std::collections::HashMap<(Blend, bool, bool, bool), wgpu::RenderPipeline>,
    textures: std::collections::HashMap<Tex, wgpu::BindGroup>,
    /// The [`GENERATION`] of the pack textures uploaded.
    uploaded: u64,
    uniforms: [(wgpu::Buffer, wgpu::BindGroup); 2],
    vertices: Option<wgpu::Buffer>,
    depth: Option<wgpu::Texture>,
}

impl Renderer {
    pub fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Horizon VR menu scene"),
            source: wgpu::ShaderSource::Wgsl(WGSL.into()),
        });
        let u_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let tex_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&u_layout), Some(&tex_layout)],
            immediate_size: 0,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            ..Default::default()
        });
        let uniforms = [0, 1].map(|_| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &u_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
            });
            (buffer, group)
        });
        Self {
            module,
            layout,
            tex_layout,
            sampler,
            pipelines: Default::default(),
            textures: Default::default(),
            uploaded: 0,
            uniforms,
            vertices: None,
            depth: None,
        }
    }

    fn texture(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, tex: Tex, rgba: &[u8], size: [u32; 2]) {
        if size.iter().any(|&v| v > device.limits().max_texture_dimension_2d) {
            log::warn!("Horizon VR: the menu scene's {tex:?} texture is too big ({size:?})");
            return;
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Horizon VR menu texture"),
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            texture.as_image_copy(),
            rgba,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size[0] * 4), rows_per_image: None },
            texture.size(),
        );
        let view = texture.create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.tex_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        self.textures.insert(tex, group);
    }

    /// The built-in textures once, and the game's pack ones as they change.
    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if !self.textures.contains_key(&Tex::White) {
            self.texture(device, queue, Tex::White, &[255; 4], [1, 1]);
            let (glow, size) = crate::menu_sky::glow_sprite();
            self.texture(device, queue, Tex::Glow, &glow, size);
            if let Some((icon, size)) = crate::decode_png(include_bytes!("visor_icon_headset.png")) {
                self.texture(device, queue, Tex::VisorIcon, &icon, size);
            }
        }
        let generation = GENERATION.load(std::sync::atomic::Ordering::Relaxed);
        if self.uploaded != generation {
            self.uploaded = generation;
            let pack = TEXTURES.lock().unwrap_or_else(|e| e.into_inner()).clone();
            for (tex, rgba, size) in pack {
                self.texture(device, queue, tex, &rgba, size);
            }
        }
    }

    fn pipeline(&mut self, device: &wgpu::Device, key: (Blend, bool, bool, bool)) -> &wgpu::RenderPipeline {
        let (module, layout) = (&self.module, &self.layout);
        self.pipelines.entry(key).or_insert_with(|| {
            let (blend, test, write, cull) = key;
            let color = |dst| wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: dst,
                operation: wgpu::BlendOperation::Add,
            };
            let blend = match blend {
                Blend::Opaque => None,
                Blend::Alpha => Some(wgpu::BlendState {
                    color: color(wgpu::BlendFactor::OneMinusSrcAlpha),
                    alpha: wgpu::BlendComponent::OVER,
                }),
                Blend::Additive => Some(wgpu::BlendState { color: color(wgpu::BlendFactor::One), alpha: wgpu::BlendComponent::OVER }),
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Horizon VR menu scene"),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<Vert>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x4],
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode: cull.then_some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(write),
                    depth_compare: Some(if test { wgpu::CompareFunction::LessEqual } else { wgpu::CompareFunction::Always }),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        })
    }

    /// Draws `batches` into each eye's `targets` (FORMAT, cleared black), seen from `view_proj`.
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        targets: [&wgpu::Texture; 2],
        view_proj: [glam::Mat4; 2],
        batches: &[Batch],
    ) {
        self.upload(device, queue);
        let verts: Vec<Vert> = batches.iter().flat_map(|b| b.verts.iter().copied()).collect();
        let bytes = bytemuck::cast_slice::<Vert, u8>(&verts);
        if self.vertices.as_ref().is_none_or(|b| b.size() < bytes.len() as u64) {
            self.vertices = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Horizon VR menu scene"),
                size: (bytes.len() as u64).next_power_of_two().max(1024),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        let vertex_buffer = self.vertices.clone().expect("made above");
        queue.write_buffer(&vertex_buffer, 0, bytes);
        for k in 0..2 {
            queue.write_buffer(&self.uniforms[k].0, 0, bytemuck::cast_slice(&view_proj[k].to_cols_array()));
        }
        let size = targets[0].size();
        if self.depth.as_ref().is_none_or(|d| d.size() != size) {
            self.depth = Some(device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Horizon VR menu depth"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            }));
        }
        for b in batches {
            self.pipeline(device, (b.blend, b.depth_test, b.depth_write, b.cull));
        }
        let depth = self.depth.as_ref().expect("made above").create_view(&Default::default());
        let white = self.textures.get(&Tex::White).expect("uploaded").clone();
        let mut encoder = device.create_command_encoder(&Default::default());
        for (k, target) in targets.into_iter().enumerate() {
            let view = target.create_view(&Default::default());
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Horizon VR menu scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.uniforms[k].1, &[]);
            pass.set_vertex_buffer(0, vertex_buffer.slice(..));
            let mut at = 0u32;
            for b in batches {
                let n = b.verts.len() as u32;
                // A pack texture not loaded: Visor skips the sprite (`sunSprite() == null`).
                let group = match b.tex {
                    Tex::Sun | Tex::Moon | Tex::Floor | Tex::Glow | Tex::VisorIcon => self.textures.get(&b.tex),
                    Tex::White => Some(&white),
                };
                if n > 0 && let Some(group) = group {
                    pass.set_pipeline(&self.pipelines[&(b.blend, b.depth_test, b.depth_write, b.cull)]);
                    pass.set_bind_group(1, group, &[]);
                    pass.draw(at..at + n, 0..1);
                }
                at += n;
            }
        }
        queue.submit([encoder.finish()]);
    }
}

/// An eye's projection for a symmetric field of view (`tan` of its half-angles), depth 0..1.
pub fn projection(tan_x: f32, tan_y: f32) -> glam::Mat4 {
    glam::Mat4::perspective_rh(2.0 * tan_y.atan(), tan_x / tan_y, 0.05, 2000.0)
}
