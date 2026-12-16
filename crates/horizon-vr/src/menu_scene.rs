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
    /// `main_menu.panorama.*` (`VRMenuPanorama`): front, back, right, left, up, below.
    Panorama(u8),
    /// The end credits' void (`VREndVoid`): `textures/environment/end_sky.png` and
    /// `textures/entity/end_portal.png` through Visor's `vr_end_portal` shader. Its vertices'
    /// `rgba.xyz` is the world direction the shader maps the sky by.
    EndPortal,
    /// `textures/environment/end_sky.png`, for [`Tex::EndPortal`].
    EndSky,
    /// `textures/block/obsidian.png` (`VREndFloor`).
    Obsidian,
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

/// `VRMenuPanorama.render`: a 100 m cube round the room origin, a picture on each face.
pub fn panorama() -> Vec<Batch> {
    const SIZE: f32 = 100.0;
    let down = [0.0, -1.0, 0.0];
    // (texture, origin, across, down), in `FACES`' order.
    let faces: [(u8, [f32; 3], [f32; 3], [f32; 3]); 6] = [
        (0, [0.0, 1.0, 0.0], [1.0, 0.0, 0.0], down),
        (2, [1.0, 1.0, 0.0], [0.0, 0.0, 1.0], down),
        (1, [1.0, 1.0, 1.0], [-1.0, 0.0, 0.0], down),
        (3, [0.0, 1.0, 1.0], [0.0, 0.0, -1.0], down),
        (4, [0.0, 1.0, 1.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
        (5, [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
    ];
    faces
        .into_iter()
        .map(|(tex, o, a, d)| {
            // GL state as `DecoratorMainMenu` leaves it: depth on and written, blend, culling.
            let mut b = Batch::new(Tex::Panorama(tex), Blend::Alpha, true, true);
            b.cull = true;
            let corner = |u: f32, v: f32| Vert {
                pos: [0, 1, 2].map(|i| (o[i] + u * a[i] + v * d[i]) * SIZE - SIZE * 0.5),
                uv: [u, v],
                rgba: [1.0; 4],
            };
            b.quad([corner(0.0, 0.0), corner(0.0, 1.0), corner(1.0, 1.0), corner(1.0, 0.0)]);
            b
        })
        .collect()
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

/// `VREndVoid.render`: a 200 m cube round `center` (room), turned `drift` radians about the
/// world's Y; drawn over everything (`depthFunc(GL_ALWAYS)`, depth written, no blend or culling).
/// `room_yaw` is the room's turn in the world (`Room::rotation`).
pub fn end_void(center: glam::Vec3, drift: f32, room_yaw: f32) -> Batch {
    const BOX: f32 = 100.0;
    const CORNERS: [[f32; 3]; 8] = [
        [-1.0, -1.0, -1.0], [1.0, -1.0, -1.0], [1.0, 1.0, -1.0], [-1.0, 1.0, -1.0],
        [-1.0, -1.0, 1.0], [1.0, -1.0, 1.0], [1.0, 1.0, 1.0], [-1.0, 1.0, 1.0],
    ];
    const FACES: [[usize; 4]; 6] = [[0, 1, 2, 3], [5, 4, 7, 6], [4, 0, 3, 7], [1, 5, 6, 2], [3, 2, 6, 7], [4, 5, 1, 0]];
    let spin = glam::Quat::from_rotation_y(drift);
    let to_room = glam::Quat::from_rotation_y(room_yaw).inverse();
    let mut b = Batch::new(Tex::EndPortal, Blend::Opaque, false, true);
    for face in FACES {
        b.quad(face.map(|c| {
            let world = spin * glam::Vec3::from_array(CORNERS[c]) * BOX;
            Vert { pos: (center + to_room * world).to_array(), uv: [0.0; 2], rgba: [world.x, world.y, world.z, 1.0] }
        }));
    }
    b
}

/// `VREndFloor.render`: an obsidian slab under the play area (`width` x `length` metres) a metre
/// bigger each side and 0.6 m thick, one texture a metre, shaded 255 top, 190 sides, 140 bottom.
pub fn end_floor(width: f32, length: f32) -> Batch {
    const THICKNESS: f32 = 0.6;
    let (x, z, y) = (width * 0.5 + 1.0, length * 0.5 + 1.0, -THICKNESS);
    let mut b = Batch::new(Tex::Obsidian, Blend::Alpha, true, true);
    let mut quad = |shade: f32, c: [([f32; 3], [f32; 2]); 4]| {
        let g = shade / 255.0;
        b.quad(c.map(|(pos, uv)| Vert { pos, uv, rgba: [g, g, g, 1.0] }));
    };
    let (t, w2, l2) = (THICKNESS, 2.0 * x, 2.0 * z);
    quad(255.0, [([-x, 0.0, -z], [0.0, 0.0]), ([-x, 0.0, z], [0.0, l2]), ([x, 0.0, z], [w2, l2]), ([x, 0.0, -z], [w2, 0.0])]);
    quad(140.0, [([-x, y, -z], [0.0, 0.0]), ([x, y, -z], [w2, 0.0]), ([x, y, z], [w2, l2]), ([-x, y, z], [0.0, l2])]);
    quad(190.0, [([-x, 0.0, -z], [0.0, 0.0]), ([x, 0.0, -z], [w2, 0.0]), ([x, y, -z], [w2, t]), ([-x, y, -z], [0.0, t])]);
    quad(190.0, [([x, 0.0, z], [0.0, 0.0]), ([-x, 0.0, z], [w2, 0.0]), ([-x, y, z], [w2, t]), ([x, y, z], [0.0, t])]);
    quad(190.0, [([-x, 0.0, z], [0.0, 0.0]), ([-x, 0.0, -z], [l2, 0.0]), ([-x, y, -z], [l2, t]), ([-x, y, z], [0.0, t])]);
    quad(190.0, [([x, 0.0, -z], [0.0, 0.0]), ([x, 0.0, z], [l2, 0.0]), ([x, y, z], [l2, t]), ([x, y, -z], [0.0, t])]);
    b
}

/// `RenderEffectsHelper.renderInBlockEffect(alpha)`: black over the whole view. A small box round
/// the head (`center`, room) stands in for Visor's screen quad: depth always, not written.
pub fn veil(center: glam::Vec3, alpha: f32) -> Batch {
    let mut b = Batch::new(Tex::White, Blend::Alpha, false, false);
    if alpha <= 0.0 {
        return b;
    }
    const H: f32 = 0.25;
    let rgba = [0.0, 0.0, 0.0, alpha.min(1.0)];
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        for side in [-H, H] {
            b.quad([(-H, -H), (H, -H), (H, H), (-H, H)].map(|(a, c)| {
                let mut d = [0.0; 3];
                (d[axis], d[u], d[v]) = (side, a, c);
                Vert { pos: (center + glam::Vec3::from_array(d)).to_array(), uv: [0.0; 2], rgba }
            }));
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vr_end_void_carries_world_directions() {
        let b = end_void(glam::Vec3::new(1.0, 2.0, 3.0), 0.0, std::f32::consts::FRAC_PI_2);
        assert_eq!(b.verts.len(), 36);
        // The room turned 90 degrees: a world corner lands turned back in the room, round the head.
        let v = b.verts[0];
        let world = glam::Vec3::new(v.rgba[0], v.rgba[1], v.rgba[2]);
        let room = glam::Vec3::from_array(v.pos) - glam::Vec3::new(1.0, 2.0, 3.0);
        assert!((glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) * room - world).length() < 1e-3);
        assert!(!b.depth_test && b.depth_write);
    }

    #[test]
    fn vr_end_floor_is_a_slab() {
        let b = end_floor(2.0, 2.0);
        assert_eq!(b.verts.len(), 36);
        assert_eq!(b.verts[0].pos, [-2.0, 0.0, -2.0]);
        assert_eq!(b.verts[2].uv, [4.0, 4.0]);
        assert!(veil(glam::Vec3::ZERO, 0.0).verts.is_empty());
    }

    #[test]
    fn vr_menu_panorama_faces_inward() {
        for b in panorama() {
            let [p0, p1, p2] = [0, 1, 2].map(|i| glam::Vec3::from_array(b.verts[i].pos));
            let normal = (p1 - p0).cross(p2 - p0);
            // Anticlockwise seen from the centre: the normal points at the origin.
            assert!(normal.dot(-p0) > 0.0, "{:?}", b.tex);
        }
    }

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
struct U { view_proj: mat4x4<f32>, time: vec4<f32> };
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

/// Visor's `vr_end_portal` shader (after Bradley Qu's MIT shader): the end sky and 15 end portal
/// layers mapped by the world direction, `time.x` the shader game time.
const END_WGSL: &str = r#"
struct U { view_proj: mat4x4<f32>, time: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
@group(1) @binding(0) var sky: texture_2d<f32>;
@group(1) @binding(1) var portal: texture_2d<f32>;
@group(1) @binding(2) var samp: sampler;
struct V { @builtin(position) clip: vec4<f32>, @location(0) dir: vec3<f32> };
@vertex fn vs(@location(0) pos: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) rgba: vec4<f32>) -> V {
    return V(u.view_proj * vec4<f32>(pos, 1.0), rgba.xyz);
}
const PI: f32 = 3.14159265359;
const COLORS = array<vec3<f32>, 16>(
    vec3(0.022087, 0.098399, 0.110818), vec3(0.011892, 0.095924, 0.089485),
    vec3(0.027636, 0.101689, 0.100326), vec3(0.046564, 0.109883, 0.114838),
    vec3(0.064901, 0.117696, 0.097189), vec3(0.063761, 0.086895, 0.123646),
    vec3(0.084817, 0.111994, 0.166380), vec3(0.097489, 0.154120, 0.091064),
    vec3(0.106152, 0.131144, 0.195191), vec3(0.097721, 0.110188, 0.187229),
    vec3(0.133516, 0.138278, 0.148582), vec3(0.070006, 0.243332, 0.235792),
    vec3(0.196766, 0.142899, 0.214696), vec3(0.047281, 0.315338, 0.321970),
    vec3(0.204675, 0.390010, 0.302066), vec3(0.080955, 0.314821, 0.661491),
);
const SCALE_TRANSLATE = mat3x3<f32>(0.5, 0.0, 0.25, 0.0, 0.5, 0.25, 0.0, 0.0, 1.0);
fn end_portal_layer(layer: f32) -> mat3x3<f32> {
    let translate = mat3x3<f32>(1.0, 0.0, 17.0 / layer, 0.0, 1.0, (2.0 + layer / 1.5) * (u.time.x * 1.5), 0.0, 0.0, 1.0);
    let s = (4.5 - layer / 4.0) * 2.0;
    return mat3x3<f32>(s, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 1.0) * translate * SCALE_TRANSLATE;
}
fn proj_3d_to_2d(d: vec3<f32>) -> vec3<f32> {
    let xz = normalize(d.xz);
    let x = select(2.0 * PI - acos(xz.x), acos(xz.x), xz.y > 0.0) / PI * 2.0;
    return vec3(x, acos(clamp(d.y, -1.0, 1.0)) / PI * 2.0, 1.0);
}
@fragment fn fs(v: V) -> @location(0) vec4<f32> {
    let n = normalize(v.dir);
    var color = textureSample(sky, samp, proj_3d_to_2d(n).xy).rgb * COLORS[0];
    for (var i = 0; i < 15; i++) {
        let layer = f32(i) + 1.0;
        let a = radians((layer * layer * 4321.0 + layer * 9.0) * 2.0);
        // matrix.glsl's mat2_rotate_z, widened to a mat3.
        let r = mat3x3<f32>(cos(a), -sin(a), 0.0, sin(a), cos(a), 0.0, 0.0, 0.0, 1.0);
        let p = proj_3d_to_2d(r * n);
        color += textureSample(portal, samp, (p * end_portal_layer(layer)).xy).rgb * COLORS[i];
    }
    return vec4(color, 1.0);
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
    views: std::collections::HashMap<Tex, wgpu::TextureView>,
    /// [`Tex::EndPortal`]'s pipeline (opaque, depth always and written, no culling), its
    /// texture layout, and its textures once both are loaded.
    end: (wgpu::RenderPipeline, wgpu::BindGroupLayout, Option<wgpu::BindGroup>),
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
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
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
                size: 80,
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
        let end = end_pipeline(device, &u_layout);
        Self {
            module,
            layout,
            tex_layout,
            sampler,
            pipelines: Default::default(),
            textures: Default::default(),
            views: Default::default(),
            end,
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
        self.views.insert(tex, view);
        if let (Some(sky), Some(portal)) = (self.views.get(&Tex::EndSky), self.views.get(&Tex::EndPortal)) {
            self.end.2 = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.end.1,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(sky) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(portal) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                ],
            }));
        }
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

    /// Draws `batches` into each eye's `targets` (FORMAT, cleared black), seen from `view_proj`;
    /// `time` is the end portal's shader game time.
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        targets: [&wgpu::Texture; 2],
        view_proj: [glam::Mat4; 2],
        time: f32,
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
            let mut u = [0.0f32; 20];
            u[..16].copy_from_slice(&view_proj[k].to_cols_array());
            u[16] = time;
            queue.write_buffer(&self.uniforms[k].0, 0, bytemuck::cast_slice(&u));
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
        for b in batches.iter().filter(|b| b.tex != Tex::EndPortal) {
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
                if b.tex == Tex::EndPortal {
                    if n > 0 && let Some(group) = &self.end.2 {
                        pass.set_pipeline(&self.end.0);
                        pass.set_bind_group(1, group, &[]);
                        pass.draw(at..at + n, 0..1);
                    }
                    at += n;
                    continue;
                }
                let group = match b.tex {
                    Tex::White => Some(&white),
                    _ => self.textures.get(&b.tex),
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

/// [`Tex::EndPortal`]'s pipeline and its texture layout (end sky, end portal, sampler).
fn end_pipeline(device: &wgpu::Device, u_layout: &wgpu::BindGroupLayout) -> (wgpu::RenderPipeline, wgpu::BindGroupLayout, Option<wgpu::BindGroup>) {
    let texture = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    let tex_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[
            texture(0),
            texture(1),
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(u_layout), Some(&tex_layout)],
        immediate_size: 0,
    });
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Horizon VR end portal"),
        source: wgpu::ShaderSource::Wgsl(END_WGSL.into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Horizon VR end portal"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vert>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x4],
            })],
        },
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format: FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    });
    (pipeline, tex_layout, None)
}

/// `RenderSystem.setShaderGameTime(time, partial)` for Visor's end credits' portal clock.
pub fn end_portal_time(portal_ticks: f32) -> f32 {
    (portal_ticks.rem_euclid(24000.0)) / 24000.0
}

#[cfg(test)]
#[test]
fn vr_end_portal_shader_parses() {
    for src in [END_WGSL, WGSL] {
        let module = naga::front::wgsl::parse_str(src).expect("WGSL parses");
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
            .validate(&module)
            .expect("WGSL validates");
    }
}
