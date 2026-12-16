//! VR through OpenXR (SteamVR, Meta Link), turned on with `HORIZON_VR=1`.
//!
//! Stage 1, a screen in VR: the game's picture on a floating screen 2 m ahead. The renderer opens
//! its Vulkan device here ([`open_device`]) with the extensions the runtime asks for, on the GPU it
//! drives the headset with ([`pick_adapter`]); [`mirror`] then hands each frame to the headset.
//! Anything that fails turns VR off with one line in the log, and the game runs as usual.
use ash::vk::{self, Handle};
use openxr as xr;
use std::ffi::{CStr, CString};
use std::sync::Mutex;
use wgpu::hal::api::Vulkan;

pub mod body_tracking;
pub use body_tracking::{
    body_trackers, hand_joints, set_body_tracking_enabled, set_hand_tracking_enabled,
};
pub mod menu_scene;
pub mod menu_sky;
pub mod overlay_drag;
pub mod overlay_options;
pub mod treadmill;
pub mod visor_input;

/// Whether the player asked for VR (`HORIZON_VR=1`).
pub fn requested() -> bool {
    std::env::var_os("HORIZON_VR").is_some_and(|v| v != "0" && v != "sim")
}

/// `HORIZON_VR=sim`: no headset; [`simulate`] makes a standing player whose head and hands
/// follow the desktop look, so the game's Vivecraft port runs on the normal window for testing.
pub fn sim_mode() -> bool {
    std::env::var_os("HORIZON_VR").is_some_and(|v| v == "sim")
}

/// The simulated head and hands from the desktop look (`yaw`, `pitch` in Minecraft degrees) and
/// the room's rotation (radians): both controllers point where the player looks.
pub fn simulate(yaw: f32, pitch: f32, room_rotation: f32) {
    let (y, p) = (yaw.to_radians(), pitch.to_radians());
    let world = glam::Vec3::new(-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos());
    let d = glam::Quat::from_rotation_y(-room_rotation) * world;
    let turn = glam::Quat::from_rotation_y((-d.x).atan2(-d.z));
    let look = turn * glam::Quat::from_rotation_x(d.y.clamp(-1.0, 1.0).asin());
    let pose = |at: glam::Vec3, r: glam::Quat| Pose {
        position: at.to_array(),
        orientation: r.to_array(),
    };
    let head = glam::Vec3::new(0.0, 1.62, 0.0);
    // Each hand held ahead, aiming at the point 3 m along the look (so Vivecraft's look
    // override, which aims the player at the hand's target, keeps the desktop look still).
    let target = head + glam::Vec3::new(d.x, d.y, d.z) * 3.0;
    let facing = |dir: glam::Vec3| {
        let dir = dir.normalize_or_zero();
        glam::Quat::from_rotation_y((-dir.x).atan2(-dir.z))
            * glam::Quat::from_rotation_x(dir.y.clamp(-1.0, 1.0).asin())
    };
    let hand = |side: f32| {
        let at = head + turn * glam::Vec3::new(0.2 * side, -0.3, -0.5);
        Some(pose(at, facing(target - at)))
    };
    let hmd = pose(head, look);
    let eye = |side: f32| pose(head + turn * glam::Vec3::new(0.032 * side, 0.0, 0.0), look);
    *POSES.lock().unwrap_or_else(|e| e.into_inner()) = Some(Poses {
        hmd,
        eyes: [eye(-1.0), eye(1.0)],
        aim: [hand(1.0), hand(-1.0)],
        grip: [hand(1.0), hand(-1.0)],
        turn: 0.0,
    });
}

/// The OpenXR instance and headset, from before the device opens to the session.
struct Start {
    instance: xr::Instance,
    system: xr::SystemId,
    device_extensions: Vec<&'static CStr>,
}

/// The running session and the screen's swapchain.
struct Running {
    session: xr::Session<xr::Vulkan>,
    waiter: xr::FrameWaiter,
    stream: xr::FrameStream<xr::Vulkan>,
    space: xr::Space,
    /// The headset itself (`VIEW`), located in `space` for [`Poses::hmd`].
    view_space: xr::Space,
    instance: xr::Instance,
    active: bool,
    screen: Option<Screen>,
    /// Each HUD piece on the HUD layer, in its own light, in `panel_specs` order.
    piece_chains: Vec<Screen>,
    /// Visor's hotbar wheels' swapchains (main, offhand).
    wheel_chains: [Option<Screen>; CANVASES],
    /// The menu panel's drag bar and resize handle colour (`RenderGuiHelper.drawHandles`).
    handle_chain: Option<Screen>,
    /// Visor's button overlays' swapchains: the overlay id, its 200x200 picture's swapchain, and
    /// which picture it holds (generation, hovered).
    /// Each button overlay's picture as drawn into the eyes: id, (generation, hovered), texture.
    button_textures: Vec<ButtonTexture>,
    /// The depth-tested overlays' quads in the eyes (`renderDepthOverlays`).
    depth_blit: Option<PanelBlit>,
    /// The last frame's picture, copied in the renderer's encoder; handed to the headset at the
    /// next frame, once that encoder is surely submitted.
    held: Option<wgpu::Texture>,
    /// The desktop mirror's HUD/menu overlay (`mirror_hud`): flat over the third-person camera,
    /// at the panels' places in a mirrored eye.
    mirror_hud: Option<Mixed>,
    mirror_panels: Option<PanelBlit>,
    /// The last frame's eye poses and half-angle tangents, and the first-person mirror's crop.
    mirror_views: Option<([xr::Posef; 2], [[f32; 2]; 2])>,
    mirror_crop: [f32; 2],
    /// 3D: each eye's swapchain, its copy of the last frame's view, and the frame begun for it.
    eye_chains: [Option<Screen>; 2],
    eye_held: [Option<wgpu::Texture>; 2],
    /// The face effects' pass (`set_eye_tint`).
    tint: Option<Tint>,
    /// Visor's drained colours (`set_desaturation`).
    drain: Option<Drain>,
    /// [`WALLS`]' vignettes: one uniform each, as they differ within a frame.
    wall_tints: [Option<Tint>; 3],
    /// The overlays' light: the menu panel and HUD, the keyboard, the chat ([`Lit`]).
    lights: [Option<Tint>; 3],
    /// The demo overlay's swapchain, and what draws its outline ([`Running::demo_frame`]).
    demo_chain: Option<Screen>,
    demo_draw: Option<(PanelBlit, wgpu::Texture)>,
    eye_ready: [bool; 2],
    open: Option<Open>,
    /// The runtime's recommended pixels per eye.
    recommended: [u32; 2],
    /// The controllers' actions; `None` when the runtime refused them (the game still shows).
    input: Option<Input>,
    tracking: body_tracking::Tracking,
    focused: bool,
    /// This frame's headset and hands (main, offhand) in the room.
    hmd: Pose,
    hands: [Option<Pose>; 2],
    /// This frame's room and eye cameras in the world, for drawing the hands in them.
    room: Room,
    eye_cameras: [[f64; 3]; 2],
    /// `TelescopeTracker`: this frame's lens view, the eye looking through it, and the world
    /// point the spyglass points at (where the lens shows in that eye); its last picture.
    lens: Option<(Eye, usize, [f64; 3])>,
    lens_held: Option<wgpu::Texture>,
    /// The desktop window's size, for the third-person mirror's camera picture.
    mirror_size: [u32; 2],
    mixed: Option<Mixed>,
    /// Visor's mixed reality mirror (`VRShaderMixedReality`), in Visor Mode.
    visor_mix: Option<VisorMix>,
    /// The first-person mirror's picture, drawn in the window's format (`mirror_format`).
    eye_mirror: Option<Mixed>,
    /// `MirrorMode.DUAL`'s right half: the right eye's picture.
    eye_mirror_right: Option<Mixed>,
    /// Lays [`overlay_eyes`]'s pictures over each eye (premultiplied, multiply).
    eye_overlay: Option<(Mixed, Mixed)>,
    overlay_depth: Option<wgpu::Texture>,
    mirror_format: Option<wgpu::TextureFormat>,
    /// `CameraTracker`: this frame's handheld camera view and its pose in the room, its last
    /// picture, the swapchain of its screen, and a photo being read back.
    camera: Option<(Eye, Pose)>,
    camera_held: Option<wgpu::Texture>,
    /// Visor's `VRRenderPass.CENTER`: the head's own view at the window's shape, while a mirror shows it.
    center: Option<(Eye, xr::Posef)>,
    center_held: Option<wgpu::Texture>,
    camera_chain: Option<Screen>,
    /// Visor's third-person camera overlay's swapchain ([`set_camera_icon`]).
    icon_chain: Option<Screen>,
    /// Visor's keyboard overlay's swapchain ([`keyboard_canvas`]).
    keyboard_chain: Option<Screen>,
    /// Visor's chat overlays' swapchains ([`chat_canvas`]), each in the light where it is.
    chat_chains: Vec<Screen>,
    /// Visor's main menu scene's renderer and sky, while it shows ([`set_menu_scene`]).
    menu: Option<(menu_scene::Renderer, menu_sky::MenuSky)>,
    photo: Option<Photo>,
    hand_draw: Option<HandDraw>,
}

/// An OpenXR frame begun for the eyes, ended at the next frame with the views drawn for it.
struct Open {
    time: xr::Time,
    poses: [xr::Posef; 2],
    fovs: [xr::Fovf; 2],
    sizes: [[u32; 2]; 2],
}

struct Screen {
    swapchain: xr::Swapchain<xr::Vulkan>,
    images: Vec<wgpu::Texture>,
    size: [u32; 2],
    /// The source texture format this swapchain was made for.
    format: wgpu::TextureFormat,
    /// To wait for the GPU before the swapchain's images go.
    device: wgpu::Device,
}

/// A see-through overlay's quad in the room: its pose, size (meters) and picture.
fn overlay_quad<'a>(
    space: &'a xr::Space,
    (pos, rot, [width, height]): (glam::Vec3, glam::Quat, [f32; 2]),
    chain: &'a Screen,
) -> xr::CompositionLayerQuad<'a, xr::Vulkan> {
    xr::CompositionLayerQuad::new()
        .space(space)
        .layer_flags(xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA)
        .eye_visibility(xr::EyeVisibility::BOTH)
        .sub_image(xr::SwapchainSubImage::new().swapchain(&chain.swapchain).image_rect(xr::Rect2Di {
            offset: xr::Offset2Di { x: 0, y: 0 },
            extent: xr::Extent2Di { width: chain.size[0] as i32, height: chain.size[1] as i32 },
        }))
        .pose(xr::Posef {
            orientation: xr::Quaternionf { x: rot.x, y: rot.y, z: rot.z, w: rot.w },
            position: xr::Vector3f { x: pos.x, y: pos.y, z: pos.z },
        })
        .size(xr::Extent2Df { width, height })
}

impl Drop for Screen {
    // Destroying the swapchain frees its images at once, though the GPU may still be drawing into
    // them from the last frame (a resized window remakes the panel's): the driver then writes
    // freed memory and crashes. So the textures go first, then the GPU finishes, then the
    // swapchain (a field, dropped after this).
    fn drop(&mut self) {
        self.images.clear();
        if let Err(e) = self.device.poll(wgpu::PollType::wait_indefinitely()) {
            log::warn!("Horizon VR: waiting for the GPU before a swapchain goes: {e}");
        }
    }
}

static START: Mutex<Option<Start>> = Mutex::new(None);
/// Set once the connection was tried, so a failure is logged and paid for once.
static TRIED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

/// Visor's `VRPlayMode`: 0 disabled, 1 enabled, 2 world only.
static PLAY_MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(1);
/// What a session started again in this run needs ([`set_play_mode`]).
static SPARE: Mutex<Option<(xr::Instance, xr::SystemId)>> = Mutex::new(None);
/// A session is wanted again: [`mirror`] begins it.
static REVIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// `VisorState.vrInitFailed`.
static INIT_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// VR broke while it ran (`destroyVRWithErrorScreen`), until the game takes it.
static BROKE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `VisorState.setVrPlayMode`: disabling ends the session, enabling begins one again. A game
/// launched with VR disabled has a GPU device the runtime can't use: VR starts next launch.
pub fn set_play_mode(mode: u8) {
    let was = PLAY_MODE.swap(mode, std::sync::atomic::Ordering::Relaxed);
    if mode == was {
        return;
    }
    INIT_FAILED.store(false, std::sync::atomic::Ordering::Relaxed);
    REVIVE.store(mode != 0 && requested(), std::sync::atomic::Ordering::Relaxed);
    if mode == 0 {
        stop();
    }
}

/// The play mode, which a failed start sets to disabled.
pub fn play_mode() -> u8 {
    PLAY_MODE.load(std::sync::atomic::Ordering::Relaxed)
}

/// `VRPlayMode.WORLD_ONLY` outside a world: the session idles, the game is on the window only.
fn idle() -> bool {
    visor_hud() && play_mode() == 2 && !IN_WORLD.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn init_failed() -> bool {
    INIT_FAILED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether VR broke while running since the last ask.
pub fn take_broke() -> bool {
    BROKE.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// `VisorState.initFailed`.
fn start_failed(why: impl std::fmt::Display) {
    off(why);
    if visor_hud() {
        PLAY_MODE.store(0, std::sync::atomic::Ordering::Relaxed);
        INIT_FAILED.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// `VisorState.destroyVRWithErrorScreen`.
fn broke(why: impl std::fmt::Display) {
    off(why);
    if visor_hud() {
        PLAY_MODE.store(0, std::sync::atomic::Ordering::Relaxed);
        BROKE.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    *POSES.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *PAD.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// `VisorState.initVR` again, after the player turned VR back on.
fn revive(device: &wgpu::Device) {
    if !REVIVE.swap(false, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let mut lock = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    if lock.is_some() {
        return;
    }
    let spare = SPARE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let session = spare
        .ok_or_else(|| "VR was off when the game started: restart it".to_owned())
        .and_then(|(instance, system)| begin_session(Start { instance, system, device_extensions: Vec::new() }, device));
    match session {
        Ok(run) => *lock = Some(run),
        Err(e) => start_failed(e),
    }
}

/// The session shows its frames in the headset (`VISIBLE` or `FOCUSED`).
static SESSION_VISIBLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// VR runs but the headset shows nothing of ours (taken off, or the runtime's own screen):
/// Visor's `isSessionVisible` false.
pub fn session_hidden() -> bool {
    !idle()
        && RUNNING.lock().unwrap_or_else(|e| e.into_inner()).is_some()
        && !SESSION_VISIBLE.load(std::sync::atomic::Ordering::Relaxed)
}

static GUI_CANVAS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `VRGuiManagerImpl.guiWidth`/`guiHeight`: the size of everything Visor draws of the game's GUI
/// while VR runs, whatever the window's; asked once a frame.
pub fn update_gui_canvas() -> Option<[u32; 2]> {
    let on = visor_hud()
        && !screen_mode()
        && !idle()
        && (sim_mode() || RUNNING.lock().unwrap_or_else(|e| e.into_inner()).is_some());
    GUI_CANVAS.store(on, std::sync::atomic::Ordering::Relaxed);
    on.then_some([1920, 1080])
}

/// The GUI is on Visor's canvas this frame ([`update_gui_canvas`]).
pub fn gui_canvas() -> bool {
    GUI_CANVAS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Visor's "Exit VR mode": ends the session for the rest of this run, as a lost runtime does
/// (the game carries on on the desktop; `HORIZON_VR` starts it again next launch).
pub fn stop() {
    let mut lock = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(run) = lock.as_mut()
        && let Some(open) = run.open.take()
    {
        let _ = run.stream.end(open.time, xr::EnvironmentBlendMode::OPAQUE, &[]);
    }
    if lock.take().is_some() {
        off("the player left VR");
    }
    *POSES.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *PAD.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn off(why: impl std::fmt::Display) {
    log::warn!("Horizon VR: off, {why}");
}

/// Connects to the runtime, once: false, logged, when VR isn't asked for or there is none.
fn start() -> bool {
    let mut start = START.lock().unwrap_or_else(|e| e.into_inner());
    if start.is_some() {
        return true;
    }
    if !requested() || (visor_hud() && play_mode() == 0) || TRIED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return false;
    }
    match connect().or_else(connect_steamvr) {
        Ok(s) => {
            *start = Some(s);
            true
        }
        Err(e) => {
            start_failed(e);
            false
        }
    }
}

/// SteamVR's OpenXR runtime file, from its own list of where it is installed.
#[cfg(windows)]
fn steamvr_runtime(paths: &str) -> Option<std::path::PathBuf> {
    let paths: serde_json::Value = serde_json::from_str(paths.trim_start_matches('\u{feff}')).ok()?;
    let dirs = paths["runtime"].as_array()?.iter().filter_map(|d| d.as_str());
    dirs.map(|d| std::path::Path::new(d).join("steamxr_win64.json")).find(|p| p.is_file())
}

/// Windows' OpenXR runtime can be another one (Meta's app sets its own) with the headset on
/// SteamVR: when that one fails (`why`), SteamVR is asked, for this game only.
fn connect_steamvr(why: String) -> Result<Start, String> {
    #[cfg(windows)]
    if std::env::var_os("XR_RUNTIME_JSON").is_none()
        && let Some(data) = std::env::var_os("LOCALAPPDATA")
        && let Ok(paths) = std::fs::read_to_string(std::path::Path::new(&data).join(r"openvr\openvrpaths.vrpath"))
        && let Some(json) = steamvr_runtime(&paths)
    {
        log::info!("Horizon VR: {why}; trying SteamVR itself");
        // Safety: on Windows the environment may be changed with other threads running. The
        // loader reads it anew: the failed instance, dropped, unloaded its runtime.
        unsafe { std::env::set_var("XR_RUNTIME_JSON", &json) };
        let steam = connect();
        if steam.is_err() {
            // Safety: as above.
            unsafe { std::env::remove_var("XR_RUNTIME_JSON") };
        }
        return steam.map_err(|e| format!("{why}; with SteamVR: {e}"));
    }
    Err(why)
}

#[cfg(windows)]
#[test]
fn steamvr_is_found_from_its_own_list() {
    let dir = std::env::temp_dir().join(format!("horizon-steamvr-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let list = serde_json::json!({ "runtime": [r"Z:\gone", dir.to_str().unwrap()] }).to_string();
    assert_eq!(steamvr_runtime(&list), None);
    std::fs::write(dir.join("steamxr_win64.json"), "{}").unwrap();
    assert_eq!(steamvr_runtime(&list), Some(dir.join("steamxr_win64.json")));
    assert_eq!(steamvr_runtime("{}"), None);
    let _ = std::fs::remove_dir_all(dir);
}

fn connect() -> Result<Start, String> {
    // Safety: the Khronos loader, beside the game or the system's.
    let entry = unsafe { xr::Entry::load(&()) }
        .map_err(|e| format!("no OpenXR loader (put openxr_loader.dll beside the game): {e}"))?;
    let available = entry
        .enumerate_extensions()
        .map_err(|e| format!("OpenXR runtime (is SteamVR running?): {e}"))?;
    if !available.khr_vulkan_enable {
        return Err("the OpenXR runtime has no Vulkan support (XR_KHR_vulkan_enable)".into());
    }
    let mut enabled = xr::ExtensionSet::default();
    enabled.khr_vulkan_enable = true;
    body_tracking::enable_extensions(&mut enabled, &available);
    // AtumVR's controller profiles that need an extension. `openxr` 0.22 has no field for Steam
    // Frame's, so it goes by name (NUL-terminated: the crate hands the bytes over as they are).
    const STEAM_FRAME: &[u8] = b"XR_VALVE_frame_controller_interaction\0";
    if available.other.iter().any(|e| e.split(|b| *b == 0).next() == STEAM_FRAME.split_last().map(|(_, n)| n)) {
        enabled.other.push(STEAM_FRAME.to_vec());
    }
    enabled.htc_vive_cosmos_controller_interaction = available.htc_vive_cosmos_controller_interaction;
    enabled.ext_hp_mixed_reality_controller = available.ext_hp_mixed_reality_controller;
    visor_input::set_supported(
        enabled.ext_hp_mixed_reality_controller,
        enabled.htc_vive_cosmos_controller_interaction,
        !enabled.other.is_empty(),
    );
    let instance = entry
        .create_instance(
            &xr::ApplicationInfo {
                application_name: "Horizon VR",
                application_version: 1,
                engine_name: "Horizon",
                engine_version: 1,
                api_version: xr::Version::new(1, 0, 0),
            },
            &enabled,
            &[],
            &(),
        )
        .map_err(|e| format!("OpenXR instance (is SteamVR running?): {e}"))?;
    let props = instance.properties().map_err(|e| e.to_string())?;
    let system = instance
        .system(xr::FormFactor::HEAD_MOUNTED_DISPLAY)
        .map_err(|e| format!("no headset (is it connected to SteamVR?): {e}"))?;
    let name = instance
        .system_properties(system)
        .map(|p| p.system_name)
        .unwrap_or_default();
    // The runtime insists on being asked before a session.
    let needs = instance
        .graphics_requirements::<xr::Vulkan>(system)
        .map_err(|e| format!("Vulkan requirements: {e}"))?;
    let instance_extensions = instance
        .vulkan_legacy_instance_extensions(system)
        .unwrap_or_default();
    let device_extensions = instance
        .vulkan_legacy_device_extensions(system)
        .map_err(|e| format!("Vulkan device extensions: {e}"))?;
    log::info!(
        "Horizon VR: {} {} with {name}; Vulkan {}.{} to {}.{}; instance extensions [{instance_extensions}], \
         device extensions [{device_extensions}]",
        props.runtime_name,
        props.runtime_version,
        needs.min_api_version_supported.major(),
        needs.min_api_version_supported.minor(),
        needs.max_api_version_supported.major(),
        needs.max_api_version_supported.minor(),
    );
    Ok(Start {
        instance,
        system,
        device_extensions: device_extensions
            .split_ascii_whitespace()
            .filter_map(|e| CString::new(e).ok())
            .map(|e| &*Box::leak(e.into_boxed_c_str()))
            .collect(),
    })
}

/// The adapter of the GPU the runtime drives the headset with, on `instance` (Vulkan), when it
/// isn't `chosen`; `None` keeps `chosen`.
pub fn pick_adapter(instance: &wgpu::Instance, chosen: &wgpu::Adapter) -> Option<wgpu::Adapter> {
    if !start() {
        return None;
    }
    let start = START.lock().unwrap_or_else(|e| e.into_inner());
    let start = start.as_ref()?;
    // Safety: read-only use of the instance's handles, which outlive this call.
    let hal_instance = unsafe { instance.as_hal::<Vulkan>() }?;
    let raw = hal_instance
        .shared_instance()
        .raw_instance()
        .handle()
        .as_raw();
    let wanted = match unsafe {
        start
            .instance
            .vulkan_graphics_device(start.system, raw as usize as _)
    } {
        Ok(device) => vk::PhysicalDevice::from_raw(device as usize as u64),
        Err(e) => {
            start_failed(format!("no headset GPU: {e}"));
            return None;
        }
    };
    let same =
        unsafe { chosen.as_hal::<Vulkan>() }.is_some_and(|hal| hal.raw_physical_device() == wanted);
    if same {
        return None;
    }
    let exposed = hal_instance.expose_adapter(wanted)?;
    log::info!("Horizon VR: using the headset's GPU, {}", exposed.info.name);
    // Safety: exposed from this instance.
    Some(unsafe { instance.create_adapter_from_hal(exposed) })
}

/// Opens the Vulkan device with the extensions the runtime asks for, and starts the session on
/// it. `None` when VR is off (the renderer opens its device as usual).
pub fn open_device(
    adapter: &wgpu::Adapter,
    desc: &wgpu::DeviceDescriptor<'_>,
) -> Option<Result<(wgpu::Device, wgpu::Queue), wgpu::RequestDeviceError>> {
    if !start() {
        return None;
    }
    let start = START.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    let open = {
        // Safety: only read and opened from here; dropped before wgpu takes it back.
        let hal = unsafe { adapter.as_hal::<Vulkan>() }?;
        let offered: Vec<CString> = unsafe {
            hal.shared_instance()
                .raw_instance()
                .enumerate_device_extension_properties(hal.raw_physical_device())
        }
        .ok()?
        .iter()
        .filter_map(|e| e.extension_name_as_c_str().ok().map(CStr::to_owned))
        .collect();
        let mut extra = Vec::new();
        for e in &start.device_extensions {
            if offered.iter().any(|o| o.as_c_str() == *e) {
                extra.push(*e);
            } else {
                log::warn!("Horizon VR: the GPU lacks {e:?}, which the runtime asked for");
            }
        }
        // Safety: wgpu's own request_device, with the runtime's extensions added.
        match unsafe {
            hal.open_with_callback(
                desc.required_features,
                &desc.required_limits,
                &desc.memory_hints,
                Some(Box::new(
                    move |args: wgpu::hal::vulkan::CreateDeviceCallbackArgs| {
                        for e in extra {
                            if !args.extensions.contains(&e) {
                                args.extensions.push(e);
                            }
                        }
                    },
                )),
            )
        } {
            Ok(open) => open,
            Err(e) => {
                start_failed(format!("the device with the runtime's extensions: {e}"));
                return None;
            }
        }
    };
    // Safety: opened from this adapter with exactly `desc`'s features.
    let opened = unsafe { adapter.create_device_from_hal(open, desc) };
    if let Ok((device, _)) = &opened {
        *SPARE.lock().unwrap_or_else(|e| e.into_inner()) = Some((start.instance.clone(), start.system));
        match begin_session(start, device) {
            Ok(running) => {
                *RUNNING.lock().unwrap_or_else(|e| e.into_inner()) = Some(running);
                log::info!("Horizon VR: session created, put the headset on");
            }
            Err(e) => start_failed(e),
        }
    }
    Some(opened)
}

fn begin_session(start: Start, device: &wgpu::Device) -> Result<Running, String> {
    let hal = unsafe { device.as_hal::<Vulkan>() }.ok_or("not a Vulkan device")?;
    let info = xr::vulkan::SessionCreateInfo {
        instance: hal.shared_instance().raw_instance().handle().as_raw() as usize as _,
        physical_device: hal.raw_physical_device().as_raw() as usize as _,
        device: hal.raw_device().handle().as_raw() as usize as _,
        queue_family_index: hal.queue_family_index(),
        queue_index: hal.queue_index(),
    };
    // Safety: the live device, its instance and queue, which wgpu keeps for the game's lifetime.
    let (session, waiter, stream) = unsafe {
        start
            .instance
            .create_session::<xr::Vulkan>(start.system, &info)
    }
    .map_err(|e| format!("OpenXR session: {e}"))?;
    // Vivecraft's room: the play area with its floor at y = 0 (STAGE), else the seated space
    // lifted to a standing eye height.
    let space =
        match session.create_reference_space(xr::ReferenceSpaceType::STAGE, xr::Posef::IDENTITY) {
            Ok(space) => space,
            Err(_) => session
                .create_reference_space(
                    xr::ReferenceSpaceType::LOCAL,
                    xr::Posef {
                        orientation: xr::Quaternionf::IDENTITY,
                        position: xr::Vector3f {
                            x: 0.0,
                            y: -1.62,
                            z: 0.0,
                        },
                    },
                )
                .map_err(|e| format!("OpenXR space: {e}"))?,
        };
    let view_space = session
        .create_reference_space(xr::ReferenceSpaceType::VIEW, xr::Posef::IDENTITY)
        .map_err(|e| format!("OpenXR view space: {e}"))?;
    let views = start
        .instance
        .enumerate_view_configuration_views(start.system, xr::ViewConfigurationType::PRIMARY_STEREO)
        .map_err(|e| format!("OpenXR stereo views: {e}"))?;
    let eye = views.first().ok_or("the headset has no stereo view")?;
    let recommended = [
        eye.recommended_image_rect_width,
        eye.recommended_image_rect_height,
    ];
    let input = match Input::new(&start.instance, &session) {
        Ok(input) => Some(input),
        Err(e) => {
            log::warn!("Horizon VR: controllers off, {e}");
            None
        }
    };
    let tracking =
        body_tracking::Tracking::new(&session, start.system, input.as_ref().map(|i| &i.set));
    Ok(Running {
        session,
        waiter,
        stream,
        space,
        view_space,
        instance: start.instance.clone(),
        active: false,
        screen: None,
        piece_chains: Vec::new(),
        held: None,
        mirror_hud: None,
        mirror_panels: None,
        mirror_views: None,
        mirror_crop: [1.0, 1.0],
        eye_chains: [None, None],
        wheel_chains: [const { None }; CANVASES],
        handle_chain: None,
        button_textures: Vec::new(),
        depth_blit: None,
        eye_held: [None, None],
        tint: None,
        drain: None,
        wall_tints: [None, None, None],
        lights: [const { None }; 3],
        demo_chain: None,
        demo_draw: None,
        eye_ready: [false, false],
        open: None,
        recommended,
        input,
        tracking,
        focused: false,
        hmd: Pose::default(),
        hands: [None, None],
        room: Room {
            origin: [0.0; 3],
            rotation: 0.0,
            scale: 1.0,
        },
        eye_cameras: [[0.0; 3]; 2],
        lens: None,
        lens_held: None,
        mirror_size: [0, 0],
        mixed: None,
        visor_mix: None,
        eye_mirror: None,
        eye_mirror_right: None,
        eye_overlay: None,
        overlay_depth: None,
        mirror_format: None,
        camera: None,
        camera_held: None,
        center: None,
        center_held: None,
        camera_chain: None,
        icon_chain: None,
        keyboard_chain: None,
        chat_chains: Vec::new(),
        menu: None,
        photo: None,
        hand_draw: None,
    })
}

/// Hands the game's finished picture (`gui`, drawn by `encoder`, not yet submitted) to the
/// headset, one frame late, and draws the mirror on the window's image (`frame`, already showing
/// `gui`, or the same texture). Does nothing while VR is off.
pub fn mirror(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    encoder: &mut wgpu::CommandEncoder,
    gui: &wgpu::Texture,
    frame: &wgpu::Texture,
) {
    revive(device);
    let mut lock = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    let Some(run) = lock.as_mut() else {
        return;
    };
    if idle() && !screen_mode() {
        return;
    }
    if !screen_mode() {
        // 3D: the game's picture is the menu panel's, while a menu is open.
        if (gui_open() || hud_shown()) && run.active {
            run.keep_frame(device, encoder, gui);
        }
        run.mirror_size = [frame.width(), frame.height()];
        run.mirror_format = Some(frame.format());
        if mirror_mixed() {
            let visor = visor_mixed();
            let out = if visor.is_some() {
                run.visor_mix.as_ref().and_then(|m| m.out.as_ref())
            } else {
                run.mixed.as_ref().and_then(|m| m.out.as_ref())
            };
            if run.camera.is_some()
                && let Some(out) = out
                && out.size() == frame.size()
                && out.format() == frame.format()
                && frame.usage().contains(wgpu::TextureUsages::COPY_DST)
            {
                encoder.copy_texture_to_texture(out.as_image_copy(), frame.as_image_copy(), frame.size());
                // `MirrorHelper.blit` of the first person (or the mirror eye) into the grid's
                // bottom right quarter.
                if visor.is_some_and(|v| v.grid)
                    && let Some(eye) = run.eye_mirror.as_ref().and_then(|m| m.out.as_ref())
                    && eye.format() == frame.format()
                {
                    let (w, h) = (frame.width(), frame.height());
                    let (x, y) = (w / 2, h / 2);
                    let extent = wgpu::Extent3d {
                        width: eye.width().min(w - x),
                        height: eye.height().min(h - y),
                        depth_or_array_layers: 1,
                    };
                    encoder.copy_texture_to_texture(
                        eye.as_image_copy(),
                        wgpu::TexelCopyTextureInfo { origin: wgpu::Origin3d { x, y, z: 0 }, ..frame.as_image_copy() },
                        extent,
                    );
                }
            }
            return;
        }
        let mode = MIRROR_MODE.load(std::sync::atomic::Ordering::Relaxed);
        // `MirrorMode.OFF`: a black window. Visor's "Mirror is OFF" text has alpha 0, which 26.x skips.
        if mode == 3 && frame.usage().contains(wgpu::TextureUsages::RENDER_ATTACHMENT) {
            let view = frame.create_view(&Default::default());
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Horizon VR mirror off"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            return;
        }
        // `MirrorMode.DUAL`: the left eye in the left half, the right eye in the right half.
        if mode == 7 {
            if frame.usage().contains(wgpu::TextureUsages::COPY_DST) {
                let half = frame.width() / 2;
                for (x, m) in [(0, &run.eye_mirror), (half, &run.eye_mirror_right)] {
                    if let Some(out) = m.as_ref().and_then(|m| m.out.as_ref())
                        && out.format() == frame.format()
                        && out.height() == frame.height()
                        && x + out.width() <= frame.width()
                    {
                        encoder.copy_texture_to_texture(
                            out.as_image_copy(),
                            wgpu::TexelCopyTextureInfo { origin: wgpu::Origin3d { x, y: 0, z: 0 }, ..frame.as_image_copy() },
                            out.size(),
                        );
                    }
                }
            }
            run.mirror_hud(device, encoder, frame);
            return;
        }
        // First person, `CROPPED`, `SINGLE`: the window shows the mirror eye, in the window's
        // format only. `GUI` (4) leaves the game's own picture.
        if matches!(mode, 0 | 5 | 6)
            && let Some(out) = run.eye_mirror.as_ref().and_then(|m| m.out.as_ref())
            && out.size() == frame.size()
            && out.format() == frame.format()
            && frame.usage().contains(wgpu::TextureUsages::COPY_DST)
        {
            encoder.copy_texture_to_texture(out.as_image_copy(), frame.as_image_copy(), frame.size());
        }
        // `MirrorMode.THIRD_PERSON`: the window shows the handheld camera's picture (sized to it).
        if mirror_camera()
            && run.camera.is_some()
            && let Some(cam) = run.camera_held.as_ref()
            && cam.size() == frame.size()
            && cam.format() == frame.format()
            && frame.usage().contains(wgpu::TextureUsages::COPY_DST)
        {
            encoder.copy_texture_to_texture(cam.as_image_copy(), frame.as_image_copy(), frame.size());
        }
        if mode != 4 {
            run.mirror_hud(device, encoder, frame);
        }
        return;
    }
    if let Err(e) = run.tick(device, queue, encoder, gui) {
        broke(e);
        *lock = None;
    }
}

impl Running {
    fn tick(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        frame: &wgpu::Texture,
    ) -> Result<(), String> {
        self.poll()?;
        if !self.active {
            return Ok(());
        }
        if let Some(held) = self.held.take() {
            self.present(device, queue, &held)?;
        }
        // This frame's picture, for the next one.
        let size = frame.size();
        let held = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Horizon VR held frame"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: frame.format(),
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        encoder.copy_texture_to_texture(frame.as_image_copy(), held.as_image_copy(), size);
        self.held = Some(held);
        Ok(())
    }

    /// The runtime's events: begins and ends the session as it asks.
    fn poll(&mut self) -> Result<(), String> {
        let mut events = xr::EventDataBuffer::new();
        while let Some(event) = self
            .instance
            .poll_event(&mut events)
            .map_err(|e| e.to_string())?
        {
            use xr::Event::*;
            match event {
                SessionStateChanged(e) => {
                    log::info!("Horizon VR: session {:?}", e.state());
                    self.focused = e.state() == xr::SessionState::FOCUSED;
                    let visible = matches!(e.state(), xr::SessionState::VISIBLE | xr::SessionState::FOCUSED);
                    SESSION_VISIBLE.store(visible, std::sync::atomic::Ordering::Relaxed);
                    match e.state() {
                        xr::SessionState::READY => {
                            self.session
                                .begin(xr::ViewConfigurationType::PRIMARY_STEREO)
                                .map_err(|e| e.to_string())?;
                            self.active = true;
                        }
                        xr::SessionState::STOPPING => {
                            // A frame can still be open when the runtime asks us to stop.  It
                            // must be ended before `xrEndSession`; otherwise runtimes reject the
                            // next session (and some keep its swapchains acquired).
                            if let Some(open) = self.open.take() {
                                self.stream
                                    .end(open.time, xr::EnvironmentBlendMode::OPAQUE, &[])
                                    .map_err(|e| e.to_string())?;
                            }
                            self.session.end().map_err(|e| e.to_string())?;
                            self.active = false;
                            // No frames run until the next session: don't leave the last poses and buttons up.
                            *POSES.lock().unwrap_or_else(|e| e.into_inner()) = None;
                            *PAD.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        }
                        xr::SessionState::EXITING | xr::SessionState::LOSS_PENDING => {
                            return Err("the runtime ended the session".into());
                        }
                        _ => {}
                    }
                }
                InteractionProfileChanged(_) => {
                    if let Some(input) = self.input.as_mut() {
                        input.profile_dirty = true;
                    }
                }
                InstanceLossPending(_) => return Err("the runtime is shutting down".into()),
                _ => {}
            }
        }
        Ok(())
    }

    /// One OpenXR frame: the held picture onto the screen's swapchain, the screen as a quad.
    fn present(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        held: &wgpu::Texture,
    ) -> Result<(), String> {
        let state = self.waiter.wait().map_err(|e| e.to_string())?;
        self.stream.begin().map_err(|e| e.to_string())?;
        if !state.should_render {
            return self
                .stream
                .end(
                    state.predicted_display_time,
                    xr::EnvironmentBlendMode::OPAQUE,
                    &[],
                )
                .map_err(|e| e.to_string());
        }
        let size = [held.width(), held.height()];
        if self
            .screen
            .as_ref()
            .is_none_or(|s| s.size != size || s.format != held.format())
        {
            self.screen = Some(self.make_screen(device, size, held.format())?);
        }
        let screen = self.screen.as_mut().expect("made above");
        let index = screen
            .swapchain
            .acquire_image()
            .map_err(|e| e.to_string())?;
        screen
            .swapchain
            .wait_image(xr::Duration::INFINITE)
            .map_err(|e| e.to_string())?;
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_texture(
            held.as_image_copy(),
            screen.images[index as usize].as_image_copy(),
            held.size(),
        );
        queue.submit([encoder.finish()]);
        screen
            .swapchain
            .release_image()
            .map_err(|e| e.to_string())?;
        let width = 2.4;
        let quad = xr::CompositionLayerQuad::new()
            .space(&self.space)
            .eye_visibility(xr::EyeVisibility::BOTH)
            .sub_image(
                xr::SwapchainSubImage::new()
                    .swapchain(&screen.swapchain)
                    .image_rect(xr::Rect2Di {
                        offset: xr::Offset2Di { x: 0, y: 0 },
                        extent: xr::Extent2Di {
                            width: size[0] as i32,
                            height: size[1] as i32,
                        },
                    }),
            )
            .pose(xr::Posef {
                orientation: xr::Quaternionf::IDENTITY,
                position: xr::Vector3f {
                    x: 0.0,
                    y: 0.0,
                    z: -2.0,
                },
            })
            .size(xr::Extent2Df {
                width,
                height: width * size[1] as f32 / size[0] as f32,
            });
        self.stream
            .end(
                state.predicted_display_time,
                xr::EnvironmentBlendMode::OPAQUE,
                &[&quad],
            )
            .map_err(|e| e.to_string())
    }

    fn make_screen(
        &self,
        device: &wgpu::Device,
        size: [u32; 2],
        source: wgpu::TextureFormat,
    ) -> Result<Screen, String> {
        // sRGB, so the runtime decodes the game's gamma-encoded picture.
        let (vk_format, format) = match source {
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => (
                vk::Format::B8G8R8A8_SRGB,
                wgpu::TextureFormat::Bgra8UnormSrgb,
            ),
            wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb => (
                vk::Format::R8G8B8A8_SRGB,
                wgpu::TextureFormat::Rgba8UnormSrgb,
            ),
            wgpu::TextureFormat::Rgba16Float => (
                vk::Format::R16G16B16A16_SFLOAT,
                wgpu::TextureFormat::Rgba16Float,
            ),
            other => return Err(format!("a {other:?} frame (turn HDR off for VR)")),
        };
        let formats = self
            .session
            .enumerate_swapchain_formats()
            .map_err(|e| e.to_string())?;
        if !formats.contains(&(vk_format.as_raw() as u32)) {
            return Err(format!("the runtime offers no {vk_format:?} swapchain"));
        }
        let swapchain = self
            .session
            .create_swapchain(&xr::SwapchainCreateInfo {
                create_flags: xr::SwapchainCreateFlags::EMPTY,
                usage_flags: xr::SwapchainUsageFlags::COLOR_ATTACHMENT
                    | xr::SwapchainUsageFlags::TRANSFER_DST,
                format: vk_format.as_raw() as u32,
                sample_count: 1,
                width: size[0],
                height: size[1],
                face_count: 1,
                array_size: 1,
                mip_count: 1,
            })
            .map_err(|e| format!("OpenXR swapchain: {e}"))?;
        let extent = wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        };
        let hal = unsafe { device.as_hal::<Vulkan>() }.ok_or("not a Vulkan device")?;
        let images = swapchain
            .enumerate_images()
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|image| {
                // Safety: the runtime's image, alive as long as the swapchain, which outlives
                // these textures (dropped together with the screen).
                let raw = unsafe {
                    hal.texture_from_raw(
                        vk::Image::from_raw(image),
                        &wgpu::hal::TextureDescriptor {
                            label: Some("Horizon VR screen"),
                            size: extent,
                            mip_level_count: 1,
                            sample_count: 1,
                            dimension: wgpu::TextureDimension::D2,
                            format,
                            usage: wgpu::TextureUses::COPY_DST | wgpu::TextureUses::COLOR_TARGET,
                            memory_flags: wgpu::hal::MemoryFlags::empty(),
                            view_formats: vec![],
                        },
                        // With no callback wgpu would destroy the runtime's image, which the
                        // runtime destroys too, and the driver crashes.
                        Some(Box::new(|| {})),
                        wgpu::hal::vulkan::TextureMemory::External,
                    )
                };
                unsafe {
                    device.create_texture_from_hal::<Vulkan>(
                        raw,
                        &wgpu::TextureDescriptor {
                            label: Some("Horizon VR screen"),
                            size: extent,
                            mip_level_count: 1,
                            sample_count: 1,
                            dimension: wgpu::TextureDimension::D2,
                            format,
                            usage: wgpu::TextureUsages::COPY_DST
                                | wgpu::TextureUsages::RENDER_ATTACHMENT,
                            view_formats: &[],
                        },
                        wgpu::TextureUses::UNINITIALIZED,
                    )
                }
            })
            .collect();
        log::info!("Horizon VR: screen {}x{} ({format:?})", size[0], size[1]);
        Ok(Screen {
            swapchain,
            images,
            size,
            format: source,
            device: device.clone(),
        })
    }
}

/// Stage 1's floating screen instead of 3D: `HORIZON_VR=screen`.
pub fn screen_mode() -> bool {
    std::env::var("HORIZON_VR").is_ok_and(|v| v.eq_ignore_ascii_case("screen"))
}

/// The world views the renderer draws for the eyes, left then right.
pub const EYE_IDS: [u64; 2] = [u64::MAX - 1, u64::MAX];

/// One eye's camera, in Horizon's world-view terms: degrees as the player's camera takes them
/// (yaw 0 looks south, pitch up is negative), `fov_degrees` vertical.
#[derive(Clone, Copy, Debug)]
pub struct Eye {
    pub camera: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    pub fov_degrees: f32,
    pub size: [u32; 2],
}

/// Called once as a frame is built, from the player's eye position `player` and body `yaw`
/// (degrees): hands the last frame's eyes to the headset, begins this one and gives the eyes to
/// draw. `None` while VR is off, in screen mode, or the headset shows nothing this frame.
pub fn eyes(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    player: [f64; 3],
    yaw: f32,
) -> Option<[Eye; 2]> {
    if screen_mode() {
        return None;
    }
    let mut lock = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    let run = lock.as_mut()?;
    match run.frame_eyes(device, queue, player, yaw) {
        Ok(eyes) => eyes,
        Err(e) => {
            broke(e);
            *lock = None;
            None
        }
    }
}

/// The world view of Visor's `VRRenderPass.CENTER`.
pub const CENTER_ID: u64 = u64::MAX - 4;
static CENTER_FOV_BITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(70.0f32.to_bits());

/// The game's FOV option (degrees, up and down), which the centre view draws at.
pub fn set_center_fov(fov: f32) {
    CENTER_FOV_BITS.store(fov.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// This frame's centre view, while a Visor mirror shows it.
pub fn center() -> Option<Eye> {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.center.map(|c| c.0)
}

/// The world view of the handheld camera (`CameraTracker`).
pub const CAMERA_ID: u64 = u64::MAX - 3;
/// The camera picture's size (`handCameraResScale` 1 of 1280x720, three quarters).
const CAMERA_SIZE: [u32; 2] = [960, 540];
/// The camera's screen on its back, meters across.
const CAMERA_SCREEN: f32 = 0.2;

/// The handheld camera in the world (position, rotation; its -Z looks), the game tells.
static CAMERA_POSE: Mutex<Option<([f64; 3], glam::Quat)>> = Mutex::new(None);
static PHOTO_PATH: Mutex<Option<std::path::PathBuf>> = Mutex::new(None);

/// Visor's third-person camera (`LocalPlayerPose.thirdPersonCamera`): fixed in the room, used
/// when no handheld camera is out.
static ROOM_CAMERA: Mutex<Option<(glam::Vec3, glam::Quat)>> = Mutex::new(None);

pub fn set_room_camera(pose: Option<(glam::Vec3, glam::Quat)>) {
    *ROOM_CAMERA.lock().unwrap_or_else(|e| e.into_inner()) = pose;
}

/// Visor's `VROverlayThirdPersonCamera`: its `camera.png` at a pose in the room (its +Z faces
/// the viewer), `size` meters square, while the third-person camera draws.
static CAMERA_ICON: Mutex<Option<(glam::Vec3, glam::Quat, f32)>> = Mutex::new(None);

pub fn set_camera_icon(icon: Option<(glam::Vec3, glam::Quat, f32)>) {
    *CAMERA_ICON.lock().unwrap_or_else(|e| e.into_inner()) = icon;
}

/// Visor's `VROverlayKeyboard`: its picture (a window-sized canvas the game draws the
/// keyboard into, and the keyboard's pixel rect in it), its pose in the room, and a drag or
/// resize in progress.
struct Keyboard {
    canvas: Option<(wgpu::Texture, [u32; 4])>,
    pose: Option<overlay_drag::OverlayPose>,
    drag: Option<(usize, overlay_drag::Drag)>,
    resize: Option<(usize, overlay_drag::Resize)>,
    triggers: [bool; 2],
    /// The overlay's scale, kept while hidden (Visor re-aims it at its resized scale).
    scale: f32,
}

static KEYBOARD: Mutex<Keyboard> = Mutex::new(Keyboard {
    canvas: None,
    pose: None,
    drag: None,
    resize: None,
    triggers: [false; 2],
    scale: KEYBOARD_SCALE,
});

/// `VROverlayKeyboard`'s scale and `posOffset` from the head.
const KEYBOARD_SCALE: f32 = 0.5;
const KEYBOARD_OFFSET: glam::Vec3 = glam::Vec3::new(0.0, -0.5, -0.6);

/// The overlay files' folder (`overlay_options::set_dir`), and the keyboard's saved resize
/// scale from it (`VROverlayScreen`: `resizingScale` replaces the pose's scale).
pub fn set_overlay_dir(dir: std::path::PathBuf) {
    overlay_options::set_dir(dir);
    if let Some(scale) = overlay_options::resizing_scale("keyboard") {
        KEYBOARD.lock().unwrap_or_else(|e| e.into_inner()).scale = scale;
    }
}

/// A built-in preset's overlays (`VRSettingsPresetDefaults` / `VRSettingsPresetHandHud`). The
/// defaults also drop the keyboard's and menu panel's saved resize scales.
pub fn apply_overlay_preset(hand_hud: bool) {
    end_carry();
    if hand_hud {
        overlay_options::apply_hand_hud();
    } else {
        overlay_options::apply_defaults();
        KEYBOARD.lock().unwrap_or_else(|e| e.into_inner()).scale = KEYBOARD_SCALE;
        GUI.lock().unwrap_or_else(|e| e.into_inner()).scale = 1.0;
    }
}

/// A custom preset's `overlays` section (`VRPresetSettingsType.OVERLAYS` loader), the
/// keyboard's saved resize scale taking effect now.
pub fn apply_preset_overlays(text: &str) {
    end_carry();
    let [keyboard, _] = overlay_options::apply_preset_section(text);
    if let Some(scale) = keyboard {
        KEYBOARD.lock().unwrap_or_else(|e| e.into_inner()).scale = scale;
    }
}

/// `VROverlayKeyboard.orient`/`resetPose`: `KEYBOARD_OFFSET` from the head, turned to face it
/// (`PoseAnchor.anchorRotationAim`).
fn keyboard_pose(hmd: Pose, scale: f32) -> overlay_drag::OverlayPose {
    let pos = hmd.translation() + hmd.rotation() * KEYBOARD_OFFSET;
    let to = pos - hmd.translation();
    let pitch = (to.y / to.length()).clamp(-1.0, 1.0).asin();
    let yaw = std::f32::consts::PI + to.x.atan2(to.z);
    let rot = glam::Quat::from_rotation_y(yaw) * glam::Quat::from_rotation_x(pitch);
    overlay_drag::OverlayPose { pos, rot, scale }
}

/// The keyboard is drawn this frame: the canvas (window-sized, `format`) to draw it into, its
/// pixel rect there. Placed in front of the head as it shows. None while VR is not in 3D.
pub fn keyboard_canvas(
    device: &wgpu::Device,
    size: [u32; 2],
    format: wgpu::TextureFormat,
    rect: [u32; 4],
) -> Option<wgpu::Texture> {
    let hmd = poses()?.hmd;
    if screen_mode() || rect[2] == 0 || rect[3] == 0 {
        return None;
    }
    let mut kb = KEYBOARD.lock().unwrap_or_else(|e| e.into_inner());
    if kb.pose.is_none() {
        kb.pose = Some(keyboard_pose(hmd, kb.scale));
    }
    let reuse = kb.canvas.as_ref().is_some_and(|(t, _)| [t.width(), t.height()] == size && t.format() == format);
    if !reuse {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Horizon VR keyboard"),
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        kb.canvas = Some((texture, rect));
    }
    let (texture, at) = kb.canvas.as_mut().expect("made above");
    *at = [rect[0], rect[1], rect[2].min(size[0] - rect[0].min(size[0])), rect[3].min(size[1] - rect[1].min(size[1]))];
    Some(texture.clone())
}

/// Visor's chat overlay's canvas (`VROverlayChat`), while the chat shows on the HUD.
static CHAT: Mutex<Option<wgpu::Texture>> = Mutex::new(None);


/// The chat is drawn this frame: the canvas (window-sized, `format`) to draw it into. None
/// while VR is not in 3D.
pub fn chat_canvas(device: &wgpu::Device, size: [u32; 2], format: wgpu::TextureFormat) -> Option<wgpu::Texture> {
    poses()?;
    if screen_mode() || size[0] == 0 || size[1] == 0 {
        return None;
    }
    let mut chat = CHAT.lock().unwrap_or_else(|e| e.into_inner());
    if chat.as_ref().is_none_or(|t| [t.width(), t.height()] != size || t.format() != format) {
        *chat = Some(device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Horizon VR chat"),
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        }));
    }
    chat.clone()
}

/// The chat is not drawn this frame.
pub fn set_chat_canvas(none: Option<std::convert::Infallible>) {
    let _ = none;
    *CHAT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}


/// Each hand's pose for `PoseAnchor` (`getMainHand`/`getOffhand`): the aim.
fn anchor_hands(poses: Option<&Poses>) -> [Option<(glam::Vec3, glam::Quat)>; 2] {
    std::array::from_fn(|c| {
        poses
            .and_then(|p| p.aim[c])
            .map(|p| (p.translation(), p.rotation()))
    })
}

/// A Visor overlay's pose this frame from its options (`VROverlayHelper.applyPose`), and its
/// width (`QUAD_SCALE` x scale); None while hidden or its anchor hand is not tracked.
pub fn overlay_pose(o: overlay_options::Overlay) -> Option<(glam::Vec3, glam::Quat, f32)> {
    let opts = overlay_options::get(o);
    let carried = carrying().filter(|c| c.0 == o);
    // `isTickPose` off: the pose taken as the overlay is enabled (or edited) stays in the world.
    let mut fixed = FIXED_POSES.lock().unwrap_or_else(|e| e.into_inner());
    fixed.retain(|f| f.0 != o || (opts.visible && !opts.pose.tick && carried.is_none() && f.1 == opts.pose));
    // A hidden one shows while it is carried, unless Visor's demo shows it.
    if !opts.visible && (carried.is_none() || demo_target() == Some(o)) {
        return None;
    }
    let width = overlay_drag::QUAD_SCALE * opts.pose.scale;
    let room = render_room();
    if let (Some(room), Some(f)) = (room, fixed.iter().find(|f| f.0 == o)) {
        let at = room.from_world(f.2);
        return in_view_distance(at).then(|| (at, room.turn().inverse() * f.3, width));
    }
    let pose = match carried {
        Some((_, hand)) => overlay_options::carried(&opts.pose, hand),
        None => opts.pose,
    };
    let poses = poses()?;
    let hmd = (poses.hmd.translation(), poses.hmd.rotation());
    let (pos, rot) = overlay_options::place(&pose, hmd, anchor_hands(Some(&poses)))?;
    if let Some(room) = room
        && !opts.pose.tick
        && carried.is_none()
    {
        fixed.push((o, opts.pose, room.to_world(pos), room.turn() * rot));
    }
    Some((pos, rot, width))
}

/// The overlays whose pose does not follow: their options then, and where they stand in the world.
static FIXED_POSES: Mutex<Vec<(overlay_options::Overlay, overlay_options::PoseOptions, [f64; 3], glam::Quat)>> =
    Mutex::new(Vec::new());

/// `VROverlay.isInViewDistance`: within 5 blocks of the head.
fn in_view_distance(at: glam::Vec3) -> bool {
    let scale = render_room().map_or(1.0, |r| r.scale);
    poses().is_some_and(|p| p.hmd.translation().distance(at) * scale < 5.0)
}

/// `VROverlayDemo`: the outline of the overlay whose pose is edited, with a pose of its own: that
/// overlay's options while `emulating`, else where it was left in the world.
struct Demo {
    target: Option<overlay_options::Overlay>,
    emulating: bool,
    /// `appliedPose`: an overlay that does not tick took its pose once.
    applied: bool,
    at: Option<([f64; 3], glam::Quat)>,
}

static DEMO: Mutex<Demo> = Mutex::new(Demo { target: None, emulating: true, applied: false, at: None });

fn demo() -> std::sync::MutexGuard<'static, Demo> {
    DEMO.lock().unwrap_or_else(|e| e.into_inner())
}

fn demo_target() -> Option<overlay_options::Overlay> {
    demo().target
}

/// `showDemo`, or `setEnabled(false)`: drops an unsaved move by hand.
pub fn show_demo(target: Option<overlay_options::Overlay>) {
    let was = {
        let mut d = demo();
        if d.target == target {
            return;
        }
        d.applied = false;
        std::mem::replace(&mut d.target, target)
    };
    if was.is_some() {
        end_carry();
    }
}

/// `isEmulatingPose`.
pub fn demo_emulating() -> bool {
    demo().emulating
}

/// `setEmulatingPose`.
pub fn set_demo_emulating(on: bool) {
    demo().emulating = on;
}

impl Demo {
    /// `onUpdatePose`'s choice: the options it takes its pose from this frame, None to stay.
    fn follows(&self, opts: &overlay_options::PoseOptions, hand: Option<overlay_options::PoseAnchor>) -> Option<overlay_options::PoseOptions> {
        match hand {
            Some(hand) => Some(overlay_options::carried(opts, hand)),
            None if opts.tick => self.emulating.then_some(*opts),
            None => (!self.applied).then_some(*opts),
        }
    }
}

/// `VROverlayDemo.onUpdatePose`: where the demo is this frame, and its width.
fn demo_pose() -> Option<(overlay_options::Overlay, glam::Vec3, glam::Quat, f32)> {
    let mut d = demo();
    let o = d.target?;
    let opts = overlay_options::get(o).pose;
    let hand = carrying().filter(|c| c.0 == o).map(|c| c.1);
    let room = render_room().unwrap_or(Room { origin: [0.0; 3], rotation: 0.0, scale: 1.0 });
    let poses = poses()?;
    let hmd = (poses.hmd.translation(), poses.hmd.rotation());
    if let Some(pose) = d.follows(&opts, hand)
        && let Some((pos, rot)) = overlay_options::place(&pose, hmd, anchor_hands(Some(&poses)))
    {
        d.applied |= hand.is_none() && !opts.tick;
        d.at = Some((room.to_world(pos), room.turn() * rot));
    }
    let (pos, rot) = d.at?;
    Some((o, room.from_world(pos), room.turn().inverse() * rot, overlay_drag::QUAD_SCALE * opts.scale))
}

/// `teleportToHMD`: the demo in front of the head; nothing is saved.
pub fn demo_to_view() {
    let (Some(o), Some(poses)) = (demo_target(), poses()) else {
        return;
    };
    let hmd = (poses.hmd.translation(), poses.hmd.rotation());
    let view = overlay_options::in_view(&overlay_options::get(o).pose);
    let room = render_room().unwrap_or(Room { origin: [0.0; 3], rotation: 0.0, scale: 1.0 });
    if let Some((pos, rot)) = overlay_options::place(&view, hmd, anchor_hands(Some(&poses))) {
        let mut d = demo();
        (d.at, d.applied) = (Some((room.to_world(pos), room.turn() * rot)), true);
    }
}

/// `applyNewOffset`: the overlay takes the demo's place, and the demo follows it again.
pub fn demo_apply() {
    let Some((o, pos, rot, _)) = demo_pose() else {
        return;
    };
    apply_overlay_at(o, (pos, rot));
    set_demo_emulating(true);
}

/// `VRGuiManagerImpl.calculateScale(0, w, h)`.
fn gui_scale_for([w, h]: [i32; 2]) -> i32 {
    let mut scale = 1;
    while w / (scale + 1) >= 320 && h / (scale + 1) >= 240 {
        scale += 1;
    }
    scale
}

/// The demo's screen: the target's size in pixels, and the rectangles of its outlines
/// (`renderOutline`, 2 GUI pixels): red (0) round the screen, green (1) round the cursor's part
/// where that is smaller.
fn demo_screen(o: overlay_options::Overlay) -> ([i32; 2], Vec<([i32; 4], i32)>) {
    let button = overlay_options::button(o);
    let region = overlay_options::get(o).region;
    let size = match o {
        _ if button.is_some() => [overlay_options::BUTTON_PX; 2],
        overlay_options::Overlay::MovementState => [400; 2],
        _ => {
            let px = overlay_options::GUI_PX;
            let [_, _, w, h] = overlay_options::crop(region, px.map(|v| v as u32));
            [w, h]
        }
    };
    let line = 2 * gui_scale_for(size);
    let outline = |[x, y, w, h]: [i32; 4], color: i32| {
        [
            [x, y, w, line],
            [x, y + h - line, w, line],
            [x, y + line, line, h - 2 * line],
            [x + w - line, y + line, line, h - 2 * line],
        ]
        .map(|r| (r, color))
    };
    let full = [0, 0, size[0], size[1]];
    let mut out = outline(full, 0).to_vec();
    if let Some(bounds) = button.map(|b| b.bounds()).filter(|b| *b != full) {
        out.extend(outline(bounds, 1));
    }
    out.retain(|(r, _)| r[2] > 0 && r[3] > 0);
    (size, out)
}

/// `VROverlayDemo.movingByAnchor`: the overlay carried by hand, the hand, and last frame's triggers.
static CARRY: Mutex<Option<(overlay_options::Overlay, overlay_options::PoseAnchor, [bool; 2])>> = Mutex::new(None);

fn carrying() -> Option<(overlay_options::Overlay, overlay_options::PoseAnchor)> {
    CARRY.lock().unwrap_or_else(|e| e.into_inner()).map(|(o, a, _)| (o, a))
}

/// The overlay being moved by hand, if any.
pub fn overlay_carried() -> Option<overlay_options::Overlay> {
    carrying().map(|c| c.0)
}

/// `startMovingByAnchor`: the overlay follows the hand its position is not anchored to until
/// that hand's trigger clicks. The click that started it does not count.
pub fn start_carry(o: overlay_options::Overlay) {
    let hand = overlay_options::move_anchor(&overlay_options::get(o).pose);
    set_demo_emulating(false);
    *CARRY.lock().unwrap_or_else(|e| e.into_inner()) = Some((o, hand, [true; 2]));
    CURSOR_HAND.store(usize::from(hand == overlay_options::PoseAnchor::Offhand), std::sync::atomic::Ordering::Relaxed);
}

/// Saves `at` as the overlay's offsets from its anchors (`applyNewOffset`); false while an
/// anchor is untracked.
fn apply_overlay_at(o: overlay_options::Overlay, at: (glam::Vec3, glam::Quat)) -> bool {
    let Some(poses) = poses() else {
        return false;
    };
    let hmd = (poses.hmd.translation(), poses.hmd.rotation());
    let Some(new) = overlay_options::apply_at(&overlay_options::get(o).pose, at, hmd, anchor_hands(Some(&poses))) else {
        return false;
    };
    overlay_options::change(o, |x| x.pose = new);
    true
}

/// `stopMovingByAnchor`: keeps the overlay where the hand left it.
pub fn stop_carry() {
    let Some((o, _)) = carrying() else {
        return;
    };
    if demo_target() == Some(o) {
        demo_apply();
    } else if let Some((pos, rot, _)) = overlay_pose(o) {
        apply_overlay_at(o, (pos, rot));
    }
    end_carry();
}

/// `endMovingByAnchor`: drops the carry without saving.
pub fn end_carry() {
    *CARRY.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// `teleportToHMD` then `applyNewOffset`: the overlay in front of the head, kept on its anchors.
pub fn overlay_to_view(o: overlay_options::Overlay) {
    let Some(poses) = poses() else {
        return;
    };
    let hmd = (poses.hmd.translation(), poses.hmd.rotation());
    let view = overlay_options::in_view(&overlay_options::get(o).pose);
    if let Some(at) = overlay_options::place(&view, hmd, anchor_hands(Some(&poses))) {
        apply_overlay_at(o, at);
    }
}

/// A button overlay's swapchain: its id, the swapchain, and the picture in it (generation, hovered).
type ButtonTexture = (String, (u64, bool), wgpu::Texture);

/// Visor's button overlays at run time: each one's pictures from the game (id, generation,
/// [normal, hovered] 200x200 RGBA), the one the main cursor is on, the one held down, and last
/// frame's trigger.
struct Buttons {
    pictures: Vec<(String, u64, [Vec<u8>; 2])>,
    generation: u64,
    hover: Option<String>,
    held: Option<(String, Option<String>)>,
    trigger: bool,
}

/// The `VR_ACTION` a button overlay holds down (`heldVrAction`): set, action, and whether it is
/// let go but not pressed yet (`vrActionReleasePending`).
static HELD_VR_ACTION: Mutex<Option<(String, String, bool)>> = Mutex::new(None);
static BUTTONS: Mutex<Buttons> =
    Mutex::new(Buttons { pictures: Vec::new(), generation: 0, hover: None, held: None, trigger: false });

/// A button overlay's pictures, drawn by the game (`ButtonImaged`): normal and hovered, each
/// `BUTTON_PX` square RGBA.
pub fn set_button_picture(id: &str, normal: Vec<u8>, hovered: Vec<u8>) {
    let mut st = BUTTONS.lock().unwrap_or_else(|e| e.into_inner());
    st.generation += 1;
    let generation = st.generation;
    st.pictures.retain(|p| p.0 != id);
    st.pictures.push((id.to_string(), generation, [normal, hovered]));
}

/// A button overlay shown this frame.
struct ShownButton {
    piece: u8,
    id: String,
    button: overlay_options::Button,
    pos: glam::Vec3,
    rot: glam::Quat,
    width: f32,
}

/// The button overlays shown (`updateVisibility`: no menu up, or not `world_only`; an action's
/// button only while its set is active).
fn shown_buttons() -> Vec<ShownButton> {
    let open = gui_open();
    overlay_options::all()
        .into_iter()
        .filter_map(|o| {
            let button = overlay_options::button(o)?;
            let overlay_options::Overlay::Piece(piece) = o else { return None };
            if open && button.world_only {
                return None;
            }
            if button.action == overlay_options::ButtonAction::VrAction
                && !button.vr_action_set.is_empty()
                && !visor_input::set_active(&button.vr_action_set)
            {
                return None;
            }
            let (pos, rot, width) = overlay_pose(o)?;
            Some(ShownButton { piece, id: overlay_options::piece_id(o)?, button, pos, rot, width })
        })
        .collect()
}

/// An overlay drawn with the world's light (`supportsLight`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lit {
    /// The menu panel, or Visor's HUD.
    Panel,
    Keyboard,
    Chat,
    /// A depth overlay (not a HUD layer): a button or a piece of the HUD.
    Depth(overlay_options::Overlay),
    /// A piece of the HUD on the HUD layer, or a custom chat.
    Piece(overlay_options::Overlay),
    /// Visor's demo ([`show_demo`]).
    Demo,
}

static LIGHTS: Mutex<Vec<(Lit, [f32; 3])>> = Mutex::new(Vec::new());

/// The lit overlays shown in a world and where each is in the room.
pub fn lit_overlays() -> Vec<(Lit, glam::Vec3)> {
    if !visor_hud() || screen_mode() || !IN_WORLD.load(std::sync::atomic::Ordering::Relaxed) {
        return Vec::new();
    }
    let mut lit = Vec::new();
    {
        let g = GUI.lock().unwrap_or_else(|e| e.into_inner());
        lit.extend(g.panel.filter(|_| g.movable() || (g.hud && !g.open)).map(|p| (Lit::Panel, p.0)));
    }
    let keyboard = KEYBOARD.lock().unwrap_or_else(|e| e.into_inner()).pose;
    lit.extend(keyboard.map(|p| (Lit::Keyboard, p.pos)));
    if CHAT.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        lit.extend(overlay_pose(overlay_options::Overlay::Chat).map(|p| (Lit::Chat, p.0)));
    }
    for o in overlay_options::all() {
        let below = overlay_options::button(o).is_some() || !overlay_options::get(o).hud_layer.unwrap_or(true);
        if below && o != overlay_options::Overlay::Chat {
            lit.extend(overlay_pose(o).map(|p| (Lit::Depth(o), p.0)));
        } else if matches!(o, overlay_options::Overlay::Piece(_)) {
            lit.extend(overlay_pose(o).map(|p| (Lit::Piece(o), p.0)));
        }
    }
    lit.extend(demo_pose().map(|p| (Lit::Demo, p.1)));
    lit
}

/// The light each of [`lit_overlays`] is drawn with this frame; the rest are full bright.
pub fn set_overlay_lights(lights: Vec<(Lit, [f32; 3])>) {
    *LIGHTS.lock().unwrap_or_else(|e| e.into_inner()) = lights;
}

fn overlay_light(of: Lit) -> Option<[f32; 3]> {
    LIGHTS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|l| l.0 == of).map(|l| l.1)
}

/// `light` times a picture in `format`: Visor multiplies the stored colours, an sRGB target
/// blends the light they stand for.
fn light_factor(light: [f32; 3], format: wgpu::TextureFormat) -> [f32; 3] {
    if format.is_srgb() { light.map(|c| c.powf(2.2)) } else { light }
}

/// What a button press asks of the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ButtonEvent {
    /// `KEY`: the key (a character, or a key's name) down or up.
    Key { key: String, down: bool },
    /// `COMMAND`: the command, without its `/`.
    Command(String),
}

/// The nearest button a hand's cursor meets within its cursor bounds (its place in `shown`), and
/// how far.
fn button_hit(shown: &[ShownButton], hand: usize) -> Option<(usize, f32)> {
    let aim = poses()?.aim[hand]?;
    let px = overlay_options::BUTTON_PX as f32;
    shown
        .iter()
        .enumerate()
        .filter_map(|(k, b)| {
            let pose = overlay_drag::OverlayPose { pos: b.pos, rot: b.rot, scale: b.width / overlay_drag::QUAD_SCALE };
            if !overlay_drag::is_facing_overlay(pose, 1.0, aim.translation(), aim.direction()) {
                return None;
            }
            let (x, y, t) = overlay_drag::cursor_hit(pose, 1.0, [px, px], aim.translation(), aim.direction())?;
            let [bx, by, bw, bh] = b.button.bounds().map(|v| v as f32);
            (x >= bx && x <= bx + bw && y >= by && y <= by + bh).then_some((k, t))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// The button the cursor hand's cursor is on, unless the menu or keyboard is nearer.
fn hovered_button(shown: &[ShownButton]) -> Option<String> {
    let (k, near) = button_hit(shown, cursor_hand())?;
    match cursor_focus(cursor_hand()) {
        Some((Focus::Panel | Focus::Keyboard | Focus::Settings(_), d)) if d < near => None,
        _ => Some(shown[k].id.clone()),
    }
}

/// The hand whose cursor clicks (`VRCursorHandlerImpl.cursorHand`): 0 main, 1 offhand. In Visor
/// Mode a click of the other hand on an overlay moves it there; else always the main hand.
static CURSOR_HAND: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn cursor_hand() -> usize {
    CURSOR_HAND.load(std::sync::atomic::Ordering::Relaxed)
}

/// `MouseClickHandler` for the left and right buttons: each hand's button as it was, the hand
/// holding a click and what it clicked, a click that only moved the cursor hand, and which
/// buttons the game must not see until they are let go.
#[derive(Default)]
struct Clicks {
    was: [[bool; 2]; 2],
    held: [Option<(usize, Option<Focus>)>; 2],
    ignore: bool,
    taken: [bool; 2],
}

static CLICKS: Mutex<Clicks> =
    Mutex::new(Clicks { was: [[false; 2]; 2], held: [None; 2], ignore: false, taken: [false; 2] });

impl Clicks {
    /// One frame of `[left, right]` per hand. `focus` is what each hand's cursor is on, `two` a
    /// two-handed overlay, `carried` an overlay dragged or resized. Returns the hands that pressed.
    fn step(&mut self, now: [[bool; 2]; 2], focus: [Option<Focus>; 2], two: bool, screen: bool, carried: bool, hand: &mut usize) -> Vec<usize> {
        let was = std::mem::replace(&mut self.was, now);
        // The click ends as its cursor leaves the overlay it began on.
        for held in &mut self.held {
            if let Some((_, Some(on))) = held && !carried && focus[*hand] != Some(*on) {
                *held = None;
            }
        }
        let other = 1 - *hand;
        if now[0][other] && !was[0][other] && !now[0][*hand] && !was[0][*hand] && focus[other].is_some() {
            self.ignore |= !two;
            *hand = other;
        }
        let on = focus[*hand];
        let mut pressed = Vec::new();
        for button in 0..2 {
            for h in 0..2 {
                if !now[button][h] && was[button][h] {
                    self.ignore &= button != 0;
                    self.held[button] = None;
                }
            }
            for h in 0..2 {
                if !now[button][h] || was[button][h] || (h != *hand && (on.is_some() || screen)) {
                    continue;
                }
                pressed.push(h);
                if button != 0 || !self.ignore {
                    self.held[button] = Some((h, on));
                }
            }
            let held = now[button][0] || now[button][1];
            self.taken[button] = held && (self.taken[button] || on.is_some() || (button == 0 && self.ignore));
        }
        pressed
    }
}

/// Visor's clicks this frame, from each hand's left and right button (`[main, offhand]`):
/// the hand holding the left click, and whether a right click is held.
pub fn cursor_clicks(left: [bool; 2], right: [bool; 2]) -> (Option<usize>, bool) {
    let focus = [0, 1].map(|h| cursor_focus(h).map(|f| f.0));
    let (two, screen) = (two_handed_cursor(), gui_open());
    let carried = {
        let g = GUI.lock().unwrap_or_else(|e| e.into_inner());
        g.drag.is_some() || g.resize.is_some() || settings_carried().is_some()
    };
    let mut hand = cursor_hand();
    let mut clicks = CLICKS.lock().unwrap_or_else(|e| e.into_inner());
    for h in clicks.step([left, right], focus, two, screen, carried, &mut hand) {
        // `triggerHapticPulseClick`: 0.1 ms at a tenth of the strength.
        HAPTICS.lock().unwrap_or_else(|e| e.into_inner()).push((h, 100, 0.1));
    }
    CURSOR_HAND.store(hand, std::sync::atomic::Ordering::Relaxed);
    (clicks.held[0].map(|h| h.0), clicks.held[1].is_some())
}

/// Whether an overlay has the left and the right click: the game sees neither.
pub fn cursor_taken() -> [bool; 2] {
    CLICKS.lock().unwrap_or_else(|e| e.into_inner()).taken
}

#[cfg(test)]
#[test]
fn vr_visor_clicks_follow_the_cursor_hand() {
    let (mut c, mut hand) = (Clicks::default(), 0);
    let on = [Some(Focus::Panel); 2];
    let none = [false; 2];
    // The offhand's first click only moves the cursor to it; the next one clicks.
    c.step([[false, true], none], on, false, true, false, &mut hand);
    assert_eq!((hand, c.held[0], c.taken[0]), (1, None, true));
    c.step([none, none], on, false, true, false, &mut hand);
    c.step([[false, true], none], on, false, true, false, &mut hand);
    assert_eq!(c.held[0], Some((1, Some(Focus::Panel))));
    // Off the panel the click ends, and the game does not get what is left of it.
    c.step([[false, true], none], [None; 2], false, false, false, &mut hand);
    assert_eq!((c.held[0], c.taken[0]), (None, true));
    c.step([none, none], [None; 2], false, false, false, &mut hand);
    // Nothing under the cursor: either hand clicks in the game.
    c.step([[true, false], none], [None; 2], false, false, false, &mut hand);
    assert_eq!((hand, c.held[0], c.taken[0]), (1, Some((0, None)), false));
    c.step([none, none], [None; 2], false, false, false, &mut hand);
    // A two-handed overlay (the keyboard) takes the other hand's click at once.
    c.step([[true, false], none], [Some(Focus::Keyboard); 2], true, true, false, &mut hand);
    assert_eq!((hand, c.held[0].map(|h| h.0)), (0, Some(0)));
}

/// Visor's button overlays from the main trigger this frame (`ButtonImaged` press and release,
/// `VROverlayButton.onTick`'s release when the cursor leaves). Returns whether the buttons take
/// the trigger, and what the game should do.
pub fn button_input(trigger: bool) -> (bool, Vec<ButtonEvent>) {
    let shown = shown_buttons();
    let hover = hovered_button(&shown);
    let mut events = Vec::new();
    let mut st = BUTTONS.lock().unwrap_or_else(|e| e.into_inner());
    let was = std::mem::replace(&mut st.trigger, trigger);
    st.hover = hover.clone();
    // Released: the trigger let go, or the cursor off the button (`forceRelease`).
    let releasing = st.held.as_ref().is_some_and(|(id, _)| !trigger || hover.as_deref() != Some(id.as_str()));
    {
        // `vrActionReleased`: let go now, or once the press has happened.
        let mut held = HELD_VR_ACTION.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((set, action, pending)) = held.as_mut() {
            *pending |= releasing;
            if *pending && visor_input::force_release(set, action) {
                *held = None;
            }
        }
    }
    if releasing
        && let Some((_, Some(key))) = st.held.take()
    {
        events.push(ButtonEvent::Key { key, down: false });
    }
    if trigger && !was && st.held.is_none()
        && let Some(b) = hover.as_ref().and_then(|id| shown.iter().find(|b| &b.id == id))
    {
        let b = &b.button;
        let mut key = None;
        match b.action {
            overlay_options::ButtonAction::Key if !b.key.is_empty() => {
                events.push(ButtonEvent::Key { key: b.key.clone(), down: true });
                key = Some(b.key.clone());
            }
            overlay_options::ButtonAction::Command => {
                let command = b.command.trim();
                let command = command.strip_prefix('/').unwrap_or(command).trim();
                if !command.is_empty() {
                    events.push(ButtonEvent::Command(command.to_string()));
                }
            }
            overlay_options::ButtonAction::OverlayVisibility => {
                for (id, action) in &b.overlay_actions {
                    overlay_options::set_visible_runtime(id, *action);
                }
            }
            // `vrActionPressed`: the set's button action held down until the button lets go.
            overlay_options::ButtonAction::VrAction => {
                if visor_input::force_press(&b.vr_action_set, &b.vr_action) {
                    *HELD_VR_ACTION.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some((b.vr_action_set.clone(), b.vr_action.clone(), false));
                }
            }
            _ => {}
        }
        st.held = hover.clone().map(|id| (id, key));
    }
    (st.hover.is_some() || st.held.is_some(), events)
}

/// Whether a button overlay has the main cursor or is held: the trigger then neither attacks
/// nor uses.
pub fn button_takes_trigger() -> bool {
    let st = BUTTONS.lock().unwrap_or_else(|e| e.into_inner());
    st.hover.is_some() || st.held.is_some() || cursor_taken()[0]
}

/// The carrying hand's trigger while an overlay is carried: a click drops it there
/// (`onMouseClicked`). Returns which hands' triggers it took (index 0 main, 1 offhand).
pub fn carry_triggers(triggers: [bool; 2]) -> [bool; 2] {
    let click = {
        let mut carry = CARRY.lock().unwrap_or_else(|e| e.into_inner());
        let Some((_, hand, was)) = carry.as_mut() else {
            return [false; 2];
        };
        let h = usize::from(*hand == overlay_options::PoseAnchor::Offhand);
        let click = triggers[h] && !was[h];
        *was = triggers;
        click
    };
    if click {
        stop_carry();
    }
    // The cursor stays on the carried overlay (`setForceFocused`): no menu sees either trigger.
    triggers
}

/// The keyboard is not drawn this frame: it is hidden, and shows afresh in front of the head.
pub fn set_keyboard_canvas(none: Option<std::convert::Infallible>) {
    let _ = none;
    let mut kb = KEYBOARD.lock().unwrap_or_else(|e| e.into_inner());
    let scale = kb.scale;
    *kb = Keyboard { canvas: None, pose: None, drag: None, resize: None, triggers: [false; 2], scale };
}

/// The keyboard's quad as `VRCursorHandlerImpl` finds a hand's cursor on it: raw 480x270
/// screen pixels, if the hand faces it within 5 m.
fn keyboard_hit(kb: &Keyboard, hand: usize) -> Option<glam::Vec2> {
    keyboard_hit_at(kb, hand).map(|(raw, _)| raw)
}

/// [`keyboard_hit`] and how far along the ray.
fn keyboard_hit_at(kb: &Keyboard, hand: usize) -> Option<(glam::Vec2, f32)> {
    let (pose, (_, rect)) = (kb.pose?, kb.canvas.as_ref()?);
    let aim = poses()?.aim[hand]?;
    let aspect = rect[3] as f32 / rect[2].max(1) as f32;
    if !overlay_drag::is_facing_overlay(pose, aspect, aim.translation(), aim.direction()) {
        return None;
    }
    let (x, y, t) = overlay_drag::cursor_hit(pose, aspect, overlay_drag::KEYBOARD_SIZE, aim.translation(), aim.direction())?;
    Some((glam::Vec2::new(x, y), t))
}

/// What a hand's cursor focuses (`VRCursorHandlerImpl.getCursorResult`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// The menu panel (`VROverlayGameScreen`).
    Panel,
    /// Visor's keyboard (`VROverlayKeyboard`).
    Keyboard,
    /// A button overlay (`VROverlayButton`), its piece index.
    Button(u8),
    /// The overlay settings (`VROverlaySettings`, 0) or their options menu (`VROverlayOptionsMenu`, 1).
    Settings(usize),
}

/// The nearest overlay a hand's ray meets within its cursor bounds or on a handle, and the
/// distance (the cursor line's length); the keyboard while that hand drags or resizes it.
/// Locks `GUI` inside `KEYBOARD` (never the other way round).
fn focus_with(kb: &Keyboard, hand: usize) -> Option<(Focus, f32)> {
    let keyboard = keyboard_hit_at(kb, hand).filter(|(raw, _)| {
        let [x, y, w, h] = overlay_drag::KEYBOARD_BOUNDS;
        (raw.x >= x && raw.x <= x + w && raw.y >= y && raw.y <= y + h)
            || overlay_drag::pressed_handle(*raw, overlay_drag::KEYBOARD_SIZE, overlay_drag::KEYBOARD_BOUNDS).is_some()
    });
    let forced = kb.drag.as_ref().is_some_and(|d| d.0 == hand) || kb.resize.as_ref().is_some_and(|r| r.0 == hand);
    let panel = panel_hit(hand).map(|(_, t)| t);
    let near = match (keyboard, panel) {
        (Some((_, k)), Some(p)) if forced || k <= p => Some((Focus::Keyboard, k)),
        (_, Some(p)) if !forced => Some((Focus::Panel, p)),
        (Some((_, k)), _) => Some((Focus::Keyboard, k)),
        _ => None,
    };
    if forced || !visor_hud() {
        return near;
    }
    // `setForceFocused`: the carrying hand's cursor stays on the overlay settings.
    if settings_carried() == Some(hand) {
        return Some((Focus::Settings(0), settings_hit(hand).map_or(0.0, |h| h.2)));
    }
    let near = match settings_hit(hand) {
        Some((k, _, d)) if near.is_none_or(|n| d <= n.1) => Some((Focus::Settings(k), d)),
        _ => near,
    };
    let shown = shown_buttons();
    match button_hit(&shown, hand) {
        Some((k, d)) if near.is_none_or(|n| d <= n.1) => Some((Focus::Button(shown[k].piece), d)),
        _ => near,
    }
}

/// What each hand's cursor focuses and how far, for the cursor lines.
pub fn cursor_focus(hand: usize) -> Option<(Focus, f32)> {
    focus_with(&KEYBOARD.lock().unwrap_or_else(|e| e.into_inner()), hand)
}

/// `VROverlaySettings` (and `VROverlayOptionsMenu`, hung under it) floating in the room: where, the
/// cursor bounds of each (none: the options menu is shut), the bounds the options menu hangs from,
/// and the hand carrying it.
struct Settings {
    at: overlay_drag::OverlayPose,
    bounds: [Option<[f32; 4]>; 2],
    anchor: [f32; 4],
    carried: Option<usize>,
}

static SETTINGS: Mutex<Option<Settings>> = Mutex::new(None);

fn settings() -> std::sync::MutexGuard<'static, Option<Settings>> {
    SETTINGS.lock().unwrap_or_else(|e| e.into_inner())
}

/// `VROverlaySettings.onEnable`: 0.75 m along the look, facing the head. Not without a headset.
pub fn open_settings() -> bool {
    let Some(p) = poses().filter(|_| visor_hud() && !sim_mode() && !screen_mode()) else {
        return false;
    };
    use overlay_options::{PoseAnchor, PoseOptions};
    let scale = 0.6;
    let pose = PoseOptions {
        tick: true,
        aimed: true,
        position_anchor: PoseAnchor::Hmd,
        rotation_anchor: PoseAnchor::Hmd,
        offset: glam::Vec3::new(0.0, 0.0, -0.75),
        rotation: glam::Quat::IDENTITY,
        scale,
    };
    let Some((pos, rot)) = overlay_options::place(&pose, (p.hmd.translation(), p.hmd.rotation()), [None; 2]) else {
        return false;
    };
    let at = overlay_drag::OverlayPose { pos, rot, scale };
    *settings() = Some(Settings { at, bounds: [None; 2], anchor: [0.0; 4], carried: None });
    true
}

pub fn close_settings() {
    *settings() = None;
}

/// Whether the overlay settings float in the room.
pub fn settings_float() -> bool {
    settings().is_some()
}

/// `setDragged`: hand `hand` carries the overlay settings, or they stay where they are.
pub fn carry_settings(hand: Option<usize>) {
    if let Some(s) = settings().as_mut() {
        s.carried = hand;
    }
}

pub fn settings_carried() -> Option<usize> {
    settings().as_ref().and_then(|s| s.carried)
}

/// This frame's cursor bounds. Whether they stay open; they close with no headset, or out of view distance (`onPreTick`).
pub fn settings_frame(bounds: [Option<[f32; 4]>; 2], anchor: [f32; 4]) -> bool {
    let Some(aim) = poses().map(|p| p.aim) else {
        return false;
    };
    let mut g = settings();
    let Some(s) = g.as_mut() else {
        return false;
    };
    (s.bounds, s.anchor) = (bounds, anchor);
    if let Some(aim) = s.carried.and_then(|h| aim[h]) {
        // `setForcedAnchor`'s default offset.
        s.at.pos = aim.translation() + aim.rotation() * glam::Vec3::new(0.0, 0.0, -0.3);
        s.at.rot = aim.rotation();
    }
    let at = s.at.pos;
    drop(g);
    in_view_distance(at)
}

/// Where the settings' and the options menu's 480x270 screens are.
pub fn settings_places() -> [Option<Wheel>; 2] {
    let g = settings();
    let Some(s) = g.as_ref() else {
        return [None; 2];
    };
    let width = overlay_drag::QUAD_SCALE * s.at.scale;
    let wheel = |p: overlay_drag::OverlayPose| Wheel { centre: p.pos, turn: p.rot, size: [width, width * 9.0 / 16.0] };
    [Some(wheel(s.at)), options_pose(s).map(wheel)]
}

/// `VROverlayOptionsMenu.onUpdatePose`: its bounds' top centre at the settings' bottom centre,
/// tilted back 30 degrees.
fn options_pose(s: &Settings) -> Option<overlay_drag::OverlayPose> {
    let b = s.bounds[1]?;
    let width = overlay_drag::QUAD_SCALE * s.at.scale;
    // From the middle of the 480x270 screen, metres.
    let local = |x: f32, y: f32| glam::Vec3::new((x - 240.0) / 480.0, (135.0 - y) / 480.0, 0.0) * width;
    let from = s.at.pos + s.at.rot * local(s.anchor[0] + s.anchor[2] / 2.0, s.anchor[1] + s.anchor[3]);
    let rot = s.at.rot * glam::Quat::from_rotation_x(-30f32.to_radians());
    // Visor multiplies by the world scale twice.
    let scale = render_room().map_or(1.0, |r| r.scale);
    Some(overlay_drag::OverlayPose { pos: from - rot * local(b[0] + b[2] / 2.0, b[1]) * scale, rot, scale: s.at.scale })
}

/// The nearer overlay settings panel a hand's cursor is on: which, where on its 480x270 screen,
/// and how far.
pub fn settings_hit(hand: usize) -> Option<(usize, [f32; 2], f32)> {
    let aim = poses()?.aim[hand]?;
    let g = settings();
    let s = g.as_ref()?;
    let (px, aspect) = (overlay_drag::KEYBOARD_SIZE, 9.0 / 16.0);
    [Some(s.at), options_pose(s)]
        .into_iter()
        .enumerate()
        .filter_map(|(k, pose)| {
            let (pose, [bx, by, bw, bh]) = (pose?, s.bounds[k]?);
            if !overlay_drag::is_facing_overlay(pose, aspect, aim.translation(), aim.direction()) {
                return None;
            }
            let (x, y, d) = overlay_drag::cursor_hit(pose, aspect, px, aim.translation(), aim.direction())?;
            let on = x >= bx && x <= bx + bw && y >= by && y <= by + bh;
            (on || s.carried == Some(hand)).then_some((k, [x, y], d))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
}

#[cfg(test)]
#[test]
fn vr_visor_options_menu_hangs_under_the_settings() {
    let at = overlay_drag::OverlayPose { pos: glam::Vec3::ZERO, rot: glam::Quat::IDENTITY, scale: 0.6 };
    let s = Settings { at, bounds: [None, Some([140.0, 35.0, 200.0, 200.0])], anchor: [117.0, 7.0, 246.0, 256.0], carried: None };
    let p = options_pose(&s).unwrap();
    // 0.9 m across 480 px: its top middle (100 px up its own tilted screen) meets the settings'
    // bottom middle, 128 px down.
    let top = p.pos + p.rot * glam::Vec3::new(0.0, 100.0 / 480.0 * 0.9, 0.0);
    assert!((top - glam::Vec3::new(0.0, -128.0 / 480.0 * 0.9, 0.0)).length() < 1e-5, "{top}");
    assert!((p.rot * glam::Vec3::Z).y > 0.49);
}

/// `isTwoHandedCursor`: a hand focuses an overlay that takes both cursors (the keyboard).
pub fn two_handed_cursor() -> bool {
    let kb = KEYBOARD.lock().unwrap_or_else(|e| e.into_inner());
    (0..2).any(|h| focus_with(&kb, h).is_some_and(|f| f.0 == Focus::Keyboard))
}

/// Where each hand (main, offhand) points on the keyboard's quad, 0..1 across and down.
pub fn keyboard_pointers() -> [Option<[f32; 2]>; 2] {
    let kb = KEYBOARD.lock().unwrap_or_else(|e| e.into_inner());
    [0, 1].map(|hand| {
        focus_with(&kb, hand).filter(|f| f.0 == Focus::Keyboard)?;
        let at = keyboard_hit(&kb, hand)? / glam::Vec2::from_array(overlay_drag::KEYBOARD_SIZE);
        ((0.0..=1.0).contains(&at.x) && (0.0..=1.0).contains(&at.y)).then_some(at.to_array())
    })
}

/// `VROverlayScreen`'s drag and resize handles, from each hand's trigger this frame: a press on
/// the drag handle carries the keyboard with that hand, on the resize handle scales it by the
/// hands' spread, until let go (`onStoppedDragging` keeps it there in the room). Returns which
/// hands' triggers the handles took.
pub fn keyboard_handles(triggers: [bool; 2]) -> [bool; 2] {
    let Some(poses) = poses() else {
        return [false; 2];
    };
    let mut kb = KEYBOARD.lock().unwrap_or_else(|e| e.into_inner());
    let was = std::mem::replace(&mut kb.triggers, triggers);
    let Some(pose) = kb.pose else {
        return [false; 2];
    };
    // `getGripHand`: the grip's turn at the aim's position.
    let grips = poses.aim.map(|g| g.map(|g| g.translation()));
    let mut taken = [false; 2];
    for hand in 0..2 {
        if !triggers[hand] || was[hand] || kb.drag.is_some() || kb.resize.is_some() {
            continue;
        }
        if focus_with(&kb, hand).is_none_or(|f| f.0 != Focus::Keyboard) {
            continue;
        }
        let Some(raw) = keyboard_hit(&kb, hand) else {
            continue;
        };
        let px = overlay_drag::KEYBOARD_SIZE;
        match overlay_drag::pressed_handle(raw, px, overlay_drag::KEYBOARD_BOUNDS) {
            Some(overlay_drag::Handle::Resize) => {
                if let [Some(a), Some(b)] = grips {
                    kb.resize = Some((hand, overlay_drag::Resize::new(pose, a, b)));
                    taken[hand] = true;
                }
            }
            Some(overlay_drag::Handle::Drag) => {
                if let Some(aim) = poses.aim[hand] {
                    kb.drag = Some((hand, overlay_drag::Drag::new(pose, aim.translation(), aim.rotation())));
                    taken[hand] = true;
                }
            }
            None => {}
        }
    }
    if let Some((hand, drag)) = &kb.drag {
        let hand = *hand;
        taken[hand] = true;
        match poses.aim[hand].filter(|_| triggers[hand]) {
            Some(aim) => kb.pose = Some(drag.update(aim.translation(), aim.rotation())),
            None => kb.drag = None,
        }
    }
    // The click that began it ends it (`stopResizing` on its release).
    if let Some((hand, resize)) = &kb.resize {
        let hand = *hand;
        taken[hand] = true;
        match grips {
            [Some(a), Some(b)] if triggers[hand] => {
                let pose = resize.update(a, b);
                kb.scale = pose.scale;
                kb.pose = Some(pose);
            }
            _ => {
                // `stopResizing` keeps the scale in `keyboard.yml`.
                kb.resize = None;
                overlay_options::save_resizing_scale("keyboard", kb.scale);
            }
        }
    }
    taken
}

/// Whether the keyboard's handles show (`drawDragHandle`: being dragged or resized, or a hand
/// pointing at it), and which is in use.
pub fn keyboard_handles_shown() -> Option<Option<overlay_drag::Handle>> {
    let kb = KEYBOARD.lock().unwrap_or_else(|e| e.into_inner());
    if kb.resize.is_some() {
        return Some(Some(overlay_drag::Handle::Resize));
    }
    if kb.drag.is_some() {
        return Some(Some(overlay_drag::Handle::Drag));
    }
    (0..2).any(|hand| focus_with(&kb, hand).is_some_and(|f| f.0 == Focus::Keyboard)).then_some(None)
}

/// Visor's main menu scene shows in the eyes (Visor Mode, no world loaded).
static MENU_SCENE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `main_menu.scene`: PANORAMA (`VRMenuPanorama`) instead of SKY.
static MENU_PANORAMA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The player's local time's offset from UTC (seconds), for the sky's time of day.
static LOCAL_OFFSET: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

/// Visor's end credits scene (`GameEffectEndCredits` past its fade's half): the void's drift
/// (radians), the portal clock (ticks) and the veil's alpha.
static CREDITS_SCENE: Mutex<Option<(f32, f32, f32)>> = Mutex::new(None);

/// Shows the end credits' void and obsidian floor over the world's picture, or stops.
pub fn set_credits_scene(scene: Option<(f32, f32, f32)>) {
    *CREDITS_SCENE.lock().unwrap_or_else(|e| e.into_inner()) = scene;
}

pub fn set_menu_scene(on: bool, panorama: bool, local_offset_seconds: i32) {
    MENU_SCENE.store(on, std::sync::atomic::Ordering::Relaxed);
    MENU_PANORAMA.store(panorama, std::sync::atomic::Ordering::Relaxed);
    LOCAL_OFFSET.store(local_offset_seconds, std::sync::atomic::Ordering::Relaxed);
}

/// `VRMenuSky`'s inputs this frame: each hand's ray unless it points at the menu panel (Visor
/// hands focused on a GUI do not paint), its trigger (`ActionLeftMouse`), the clocks.
fn menu_sky_input(now: u64) -> menu_sky::SkyInput {
    let poses = poses();
    let pad = pad();
    let on_gui = [0, 1].map(|h| cursor_focus(h).is_some());
    let aim = |hand: usize| poses.and_then(|p| p.aim[hand]).filter(|_| !on_gui[hand]);
    let unix_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    menu_sky::SkyInput {
        now_ms: now,
        // `LocalTime.now()`.
        local_seconds: ((unix_ms / 1000 + i64::from(LOCAL_OFFSET.load(std::sync::atomic::Ordering::Relaxed)))
            .rem_euclid(86_400)) as u32,
        unix_ms,
        hands: [0, 1].map(|h| aim(h).map(|a| (a.translation(), a.direction()))),
        triggers: [pad.is_some_and(|p| p.triggers[1] > 0.5), pad.is_some_and(|p| p.triggers[0] > 0.5)],
        hand_up: [0, 1].map(|h| aim(h).map_or(glam::Vec3::Y, |a| a.rotation() * glam::Vec3::Y)),
        hand_scale: 1.0,
        canvas_active: true,
    }
}

/// `Util.getMillis`: a steady clock.
fn now_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

/// A PNG as straight RGBA8, and its size.
fn decode_png(bytes: &[u8]) -> Option<(Vec<u8>, [u32; 2])> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut out = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut out).ok()?;
    out.truncate(info.buffer_size());
    match info.color_type {
        png::ColorType::Rgba => Some((out, [info.width, info.height])),
        png::ColorType::Rgb => Some((out.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(), [info.width, info.height])),
        _ => None,
    }
}

/// `camera.png` (VisorModStudio/Visor, MPL-2.0) as premultiplied RGBA, and its size.
fn camera_icon_rgba() -> Option<&'static (Vec<u8>, [u32; 2])> {
    static ICON: std::sync::OnceLock<Option<(Vec<u8>, [u32; 2])>> = std::sync::OnceLock::new();
    ICON.get_or_init(|| {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(&include_bytes!("visor_camera.png")[..]));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().ok()?;
        let mut bytes = vec![0; reader.output_buffer_size()?];
        let info = reader.next_frame(&mut bytes).ok()?;
        if info.color_type != png::ColorType::Rgba {
            return None;
        }
        bytes.truncate(info.buffer_size());
        for px in bytes.chunks_exact_mut(4) {
            let a = u16::from(px[3]);
            for c in &mut px[..3] {
                *c = ((u16::from(*c) * a + 127) / 255) as u8;
            }
        }
        Some((bytes, [info.width, info.height]))
    })
    .as_ref()
}

pub fn set_camera(pose: Option<([f64; 3], glam::Quat)>) {
    *CAMERA_POSE.lock().unwrap_or_else(|e| e.into_inner()) = pose;
}

/// Takes a photo from the handheld camera at the next frame, saved as a PNG at `path`.
pub fn take_photo(path: std::path::PathBuf) {
    *PHOTO_PATH.lock().unwrap_or_else(|e| e.into_inner()) = Some(path);
}

/// This frame's camera view while the handheld camera is out.
pub fn camera() -> Option<Eye> {
    RUNNING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()?
        .camera
        .map(|c| c.0)
}

/// The camera's world pose in `room` (`Room::to_world`'s inverse) and its view.
fn camera_view(room: Room, size: [u32; 2]) -> Option<(Eye, Pose)> {
    let world = *CAMERA_POSE.lock().unwrap_or_else(|e| e.into_inner());
    let (p, q) = if let Some((pos, rot)) = world {
        (room.from_world(pos), (room.turn().inverse() * rot).normalize())
    } else {
        (*ROOM_CAMERA.lock().unwrap_or_else(|e| e.into_inner()))?
    };
    let pose = Pose {
        position: p.to_array(),
        orientation: q.to_array(),
    };
    let xr_pose = xr::Posef {
        orientation: xr::Quaternionf {
            x: q.x,
            y: q.y,
            z: q.z,
            w: q.w,
        },
        position: xr::Vector3f {
            x: p.x,
            y: p.y,
            z: p.z,
        },
    };
    let (camera, yaw, pitch, roll) = eye_camera(room, xr_pose);
    Some((
        Eye {
            camera,
            yaw,
            pitch,
            roll,
            fov_degrees: f32::from_bits(CAMERA_FOV_BITS.load(std::sync::atomic::Ordering::Relaxed)),
            size,
        },
        pose,
    ))
}

/// A camera picture copied to a buffer, saved once the copy's commands ran.
struct Photo {
    buffer: wgpu::Buffer,
    size: [u32; 2],
    row: u32,
    format: wgpu::TextureFormat,
    path: std::path::PathBuf,
}

impl Photo {
    fn save(self, device: &wgpu::Device) {
        let slice = self.buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        if let Err(e) = device.poll(wgpu::PollType::wait_indefinitely()) {
            log::warn!("Horizon VR: photo not read back: {e}");
            return;
        }
        let data = match slice.get_mapped_range() {
            Ok(d) => d,
            Err(e) => {
                log::warn!("Horizon VR: photo not mapped: {e:?}");
                return;
            }
        };
        let bgra = matches!(
            self.format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        );
        let mut rgba = Vec::with_capacity((self.size[0] * self.size[1] * 4) as usize);
        for y in 0..self.size[1] {
            let line = &data[(y * self.row) as usize..][..(self.size[0] * 4) as usize];
            for px in line.chunks_exact(4) {
                if bgra {
                    rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
                } else {
                    rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
            }
        }
        drop(data);
        let result = (|| -> Result<(), String> {
            if let Some(dir) = self.path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            let file = std::fs::File::create(&self.path).map_err(|e| e.to_string())?;
            let mut encoder =
                png::Encoder::new(std::io::BufWriter::new(file), self.size[0], self.size[1]);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
            writer.write_image_data(&rgba).map_err(|e| e.to_string())
        })();
        match result {
            Ok(()) => log::info!("Horizon VR: photo saved to {}", self.path.display()),
            Err(e) => log::warn!("Horizon VR: photo not saved: {e}"),
        }
    }
}

/// The world view of the spyglass's zoom (`TelescopeTracker`), drawn before the eyes.
pub const LENS_ID: u64 = u64::MAX - 2;

static TELESCOPE: Mutex<Option<usize>> = Mutex::new(None);

/// The hand (0 main, 1 offhand) holding a spyglass, the game tells each tick.
pub fn set_telescope(hand: Option<usize>) {
    *TELESCOPE.lock().unwrap_or_else(|e| e.into_inner()) = hand;
}

/// This frame's lens view while a spyglass is held up to an eye (`isViewing`).
pub fn lens() -> Option<Eye> {
    RUNNING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()?
        .lens
        .map(|l| l.0)
}

/// The spyglass's zoom: vanilla's spyglass FOV (`0.1` of 70°).
const LENS_FOV: f32 = 7.0;
/// The lens's share of the eye's picture height while looking through it.
const LENS_SHARE: f32 = 0.35;

impl Running {
    /// `RenderEffectsHelper.renderInBlockVignette` on one first-person picture.
    fn wall_vignette(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        of: usize,
        picture: &wgpu::Texture,
    ) {
        let near = walls().0[of];
        if near <= 0.0 {
            return;
        }
        let slot = &mut self.wall_tints[of];
        if slot.as_ref().is_none_or(|t| t.format != picture.format()) {
            *slot = Some(Tint::new(device, picture.format()));
        }
        slot.as_ref().expect("made above").draw(queue, encoder, picture, ([0.0, 0.0, 0.0, near], 2.0));
    }

    /// The camera's picture onto its screen's swapchain; the screen's pose (on the camera's back,
    /// facing behind it) and size in the room.
    fn camera_screen(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Option<(Pose, [f32; 2])>, String> {
        let (Some((_, pose)), Some(held)) = (self.camera, self.camera_held.as_ref()) else {
            return Ok(None);
        };
        let size = [held.width(), held.height()];
        if self
            .camera_chain
            .as_ref()
            .is_none_or(|c| c.size != size || c.format != held.format())
        {
            self.camera_chain = Some(self.make_screen(device, size, held.format())?);
        }
        let held = self.camera_held.as_ref().expect("checked");
        let chain = self.camera_chain.as_mut().expect("made above");
        let index = chain.swapchain.acquire_image().map_err(|e| e.to_string())?;
        chain
            .swapchain
            .wait_image(xr::Duration::INFINITE)
            .map_err(|e| e.to_string())?;
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_texture(
            held.as_image_copy(),
            chain.images[index as usize].as_image_copy(),
            held.size(),
        );
        queue.submit([encoder.finish()]);
        chain.swapchain.release_image().map_err(|e| e.to_string())?;
        let rot = pose.rotation();
        let back = pose.translation() + rot * glam::Vec3::new(0.0, 0.0, 0.02);
        let screen = Pose {
            position: back.to_array(),
            orientation: pose.orientation,
        };
        let w = CAMERA_SCREEN;
        Ok(Some((
            screen,
            [w, w * size[1] as f32 / size[0].max(1) as f32],
        )))
    }

    /// The third-person camera overlay onto its swapchain: its pose and size this frame.
    fn icon_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Option<(glam::Vec3, glam::Quat, f32)>, String> {
        let Some(icon) = *CAMERA_ICON.lock().unwrap_or_else(|e| e.into_inner()) else {
            return Ok(None);
        };
        let Some((rgba, size)) = camera_icon_rgba() else {
            return Ok(None);
        };
        if self.icon_chain.as_ref().is_none_or(|c| c.size != *size) {
            self.icon_chain = Some(self.make_screen(device, *size, wgpu::TextureFormat::Rgba8Unorm)?);
        }
        let chain = self.icon_chain.as_mut().expect("made above");
        let index = chain.swapchain.acquire_image().map_err(|e| e.to_string())?;
        chain.swapchain.wait_image(xr::Duration::INFINITE).map_err(|e| e.to_string())?;
        queue.write_texture(
            chain.images[index as usize].as_image_copy(),
            rgba,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size[0] * 4), rows_per_image: None },
            wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
        );
        chain.swapchain.release_image().map_err(|e| e.to_string())?;
        Ok(Some(icon))
    }

    /// `DecoratorMainMenu.renderScene`: the sky, the play-area floor (Visor's 2 x 2 m
    /// `getPlayAreaSize`) and the sky's last layer, into both eyes, when no world drew them.
    fn draw_menu_scene(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, open: &Open) {
        // The end credits draw over the world's picture (`depthFunc(GL_ALWAYS)`).
        let credits = *CREDITS_SCENE.lock().unwrap_or_else(|e| e.into_inner());
        if screen_mode() {
            return;
        }
        // The sky (its painted dots) lives on with the session, as Visor's statics do.
        if credits.is_none()
            && (!MENU_SCENE.load(std::sync::atomic::Ordering::Relaxed) || self.eye_ready.contains(&true))
        {
            return;
        }
        let now = now_ms();
        let (renderer, sky) = self
            .menu
            .get_or_insert_with(|| (menu_scene::Renderer::new(device), menu_sky::MenuSky::new(now)));
        for k in 0..2 {
            let size = wgpu::Extent3d { width: open.sizes[k][0], height: open.sizes[k][1], depth_or_array_layers: 1 };
            if self.eye_held[k].as_ref().is_none_or(|h| h.size() != size || h.format() != menu_scene::FORMAT) {
                self.eye_held[k] = Some(device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("Horizon VR menu eye"),
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: menu_scene::FORMAT,
                    // As the game's eyes, which may reuse it.
                    usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC
                        | wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                }));
            }
        }
        let view_proj = [0, 1].map(|k| {
            let (pose, fov) = (Pose::from_xr(open.poses[k]), open.fovs[k]);
            let view = glam::Mat4::from_rotation_translation(pose.rotation(), pose.translation()).inverse();
            menu_scene::projection(fov.angle_right.tan(), fov.angle_up.tan()) * view
        });
        if let Some((drift, ticks, veil)) = credits {
            // `GameEffectEndCredits.render`: void, floor (Visor's 2 x 2 m play area), veil.
            // shortcut: the scene draws into FORMAT textures; if the world's eyes use another format,
            // both remake their eye textures each frame while the credits show. Share one if that costs.
            let head = (Pose::from_xr(open.poses[0]).translation() + Pose::from_xr(open.poses[1]).translation()) * 0.5;
            let yaw = render_room().map_or(0.0, |r| r.rotation);
            let batches =
                [menu_scene::end_void(head, drift, yaw), menu_scene::end_floor(2.0, 2.0), menu_scene::veil(head, veil)];
            let targets = [0, 1].map(|k| self.eye_held[k].as_ref().expect("made above"));
            renderer.draw(device, queue, targets, view_proj, menu_scene::end_portal_time(ticks), &batches);
            self.eye_ready = [true, true];
            return;
        }
        let input = menu_sky_input(now);
        let mut batches;
        if MENU_PANORAMA.load(std::sync::atomic::Ordering::Relaxed) {
            batches = menu_scene::panorama();
            batches.push(menu_scene::floor(2.0, 2.0));
        } else {
            batches = sky.first(&input);
            batches.push(menu_scene::floor(2.0, 2.0));
            batches.extend(sky.last(&input));
            batches.extend(sky.aim_previews(&input));
        }
        // `triggerHapticPulseClick` (`HapticFeedback.UI_CLICK`).
        for (hand, click) in sky.take_haptic_clicks().into_iter().enumerate() {
            if click {
                haptic(hand, 2000);
            }
        }
        let targets = [0, 1].map(|k| self.eye_held[k].as_ref().expect("made above"));
        renderer.draw(device, queue, targets, view_proj, 0.0, &batches);
        self.eye_ready = [true, true];
    }

    /// `rect` of a canvas onto the keyboard's swapchain, or a chat overlay's (its number and light).
    fn canvas_to_chain(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        chat: Option<(usize, Lit)>,
        texture: &wgpu::Texture,
        rect: [u32; 4],
    ) -> Result<(), String> {
        let size = [rect[2], rect[3]];
        let chain = chat.map_or(self.keyboard_chain.as_ref(), |(k, _)| self.chat_chains.get(k));
        if chain.is_none_or(|c| c.size != size || c.format != texture.format()) {
            let made = self.make_screen(device, size, texture.format())?;
            match chat {
                None => self.keyboard_chain = Some(made),
                Some((k, _)) if k < self.chat_chains.len() => self.chat_chains[k] = made,
                Some(_) => self.chat_chains.push(made),
            }
        }
        let chain = match chat {
            None => self.keyboard_chain.as_mut().expect("made above"),
            Some((k, _)) => &mut self.chat_chains[k],
        };
        let index = chain.swapchain.acquire_image().map_err(|e| e.to_string())?;
        chain.swapchain.wait_image(xr::Duration::INFINITE).map_err(|e| e.to_string())?;
        let mut encoder = device.create_command_encoder(&Default::default());
        let image = &chain.images[index as usize];
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x: rect[0], y: rect[1], z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            image.as_image_copy(),
            wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
        );
        let (pass, of) = chat.map_or((1, Lit::Keyboard), |(_, of)| (2, of));
        light_picture(&mut self.lights[pass], of, device, queue, &mut encoder, image);
        queue.submit([encoder.finish()]);
        chain.swapchain.release_image().map_err(|e| e.to_string())
    }

    /// The chat's picture onto each shown chat overlay's swapchain: their poses and sizes (meters)
    /// this frame (`VROverlayChat`, the built-in one and those made from its template).
    fn chat_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Vec<(glam::Vec3, glam::Quat, [f32; 2])>, String> {
        let mut quads = Vec::new();
        let Some(texture) = CHAT.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
            return Ok(quads);
        };
        let (w, h) = (texture.width(), texture.height());
        for o in overlay_options::all() {
            let of = match o {
                overlay_options::Overlay::Chat => Lit::Chat,
                _ if overlay_options::piece(o).is_some_and(|p| p.template() == "chat") => Lit::Piece(o),
                _ => continue,
            };
            if let Some((pos, rot, width)) = overlay_pose(o) {
                self.canvas_to_chain(device, queue, Some((quads.len(), of)), &texture, [0, 0, w, h])?;
                quads.push((pos, rot, [width, width * h as f32 / w.max(1) as f32]));
            }
        }
        Ok(quads)
    }

    /// `VROverlayDemo.onRender` onto the demo's swapchain: its pose and size (meters) this frame.
    fn demo_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Option<(glam::Vec3, glam::Quat, [f32; 2])>, String> {
        let Some((o, pos, rot, width)) = demo_pose().filter(|d| in_view_distance(d.1)) else {
            return Ok(None);
        };
        let (px, edges) = demo_screen(o);
        let size = px.map(|v| v as u32);
        if self.demo_chain.as_ref().is_none_or(|c| c.size != size) {
            self.demo_chain = Some(self.make_screen(device, size, wgpu::TextureFormat::Rgba8Unorm)?);
        }
        let chain = self.demo_chain.as_mut().expect("made above");
        let (blit, colors) = self.demo_draw.get_or_insert_with(|| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Horizon VR demo colours"),
                size: wgpu::Extent3d { width: 2, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            queue.write_texture(
                texture.as_image_copy(),
                &[255, 0, 0, 255, 0, 255, 0, 255],
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(8), rows_per_image: Some(1) },
                texture.size(),
            );
            (PanelBlit::new(device, chain.images[0].format(), false), texture)
        });
        let index = chain.swapchain.acquire_image().map_err(|e| e.to_string())?;
        chain.swapchain.wait_image(xr::Duration::INFINITE).map_err(|e| e.to_string())?;
        let image = &chain.images[index as usize];
        let mut encoder = device.create_command_encoder(&Default::default());
        let view = image.create_view(&Default::default());
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Horizon VR demo clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        let [w, h] = px.map(|v| v as f32);
        let light = overlay_light(Lit::Demo).map_or([1.0; 3], |l| light_factor(l, image.format()));
        for ([x, y, ew, eh], color) in edges {
            let corners = [(x, y), (x + ew, y), (x, y + eh), (x + ew, y + eh)]
                .map(|(x, y)| glam::Vec4::new(x as f32 / w * 2.0 - 1.0, 1.0 - y as f32 / h * 2.0, 0.0, 1.0));
            blit.draw(device, &mut encoder, colors, image, [0.0, 0.0, w, h], corners, [color, 0, 1, 1], None, light);
        }
        queue.submit([encoder.finish()]);
        chain.swapchain.release_image().map_err(|e| e.to_string())?;
        Ok(Some((pos, rot, [width, width * h / w])))
    }

    /// The keyboard's picture onto its swapchain: its pose and size (meters) this frame.
    fn keyboard_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Option<(glam::Vec3, glam::Quat, [f32; 2])>, String> {
        let (texture, rect, pose) = {
            let kb = KEYBOARD.lock().unwrap_or_else(|e| e.into_inner());
            match (&kb.canvas, kb.pose) {
                (Some((t, r)), Some(p)) => (t.clone(), *r, p),
                _ => return Ok(None),
            }
        };
        let size = [rect[2], rect[3]];
        self.canvas_to_chain(device, queue, None, &texture, rect)?;
        // `RenderHelper.renderDisplayQuad`: `QUAD_SCALE` x scale wide.
        let width = overlay_drag::QUAD_SCALE * pose.scale;
        Ok(Some((pose.pos, pose.rot, [width, width * size[1] as f32 / size[0] as f32])))
    }

    /// `TelescopeTracker.isViewing`: the spyglass's eyepiece (the controller's aim origin)
    /// within 12 cm of an eye, pointing the way that eye looks.
    fn lens_view(
        &self,
        room: Room,
        views: &[xr::View],
        eye_height: u32,
    ) -> Option<(Eye, usize, [f64; 3])> {
        let hand = (*TELESCOPE.lock().unwrap_or_else(|e| e.into_inner()))?;
        let aim = POSES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .and_then(|p| p.aim[hand])?;
        let eye = views.iter().take(2).position(|v| {
            let look = quat(v.pose.orientation) * glam::Vec3::NEG_Z;
            vec3(v.pose.position).distance(aim.translation()) < 0.12
                && look.dot(aim.direction()) > 0.8
        })?;
        let pose = xr::Posef {
            orientation: xr::Quaternionf {
                x: aim.orientation[0],
                y: aim.orientation[1],
                z: aim.orientation[2],
                w: aim.orientation[3],
            },
            position: xr::Vector3f {
                x: aim.position[0],
                y: aim.position[1],
                z: aim.position[2],
            },
        };
        let (camera, yaw, pitch, roll) = eye_camera(room, pose);
        let side = ((eye_height as f32 * LENS_SHARE) as u32).clamp(16, 2048);
        let target = room.to_world(aim.translation() + aim.direction() * 10.0);
        Some((
            Eye {
                camera,
                yaw,
                pitch,
                roll,
                fov_degrees: LENS_FOV,
                size: [side, side],
            },
            eye,
            target,
        ))
    }
}

/// A world view was drawn into `color` (its reversed depth in `depth`, `view_proj` the world
/// relative to `camera` to its clip space) by `encoder`: draws the hands into an eye's picture
/// and keeps it for the headset.
#[allow(clippy::too_many_arguments)]
static HEAD_IN_BLOCK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Visor's `VRCameraOverlaps`: how close (0 to 1) each eye and the head are to a solid block,
/// and whether the third-person camera is in one.
static WALLS: Mutex<([f32; 3], bool)> = Mutex::new(([0.0; 3], false));

pub fn set_walls(near: [f32; 3], camera: bool) {
    *WALLS.lock().unwrap_or_else(|e| e.into_inner()) = (near, camera);
}

fn walls() -> ([f32; 3], bool) {
    *WALLS.lock().unwrap_or_else(|e| e.into_inner())
}

fn clear_black(encoder: &mut wgpu::CommandEncoder, target: &wgpu::Texture) {
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("Horizon VR head in block"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
}

/// The headset is inside an opaque block: the eyes show black (`isInsideOpaqueBlock`).
pub fn set_head_in_block(inside: bool) {
    HEAD_IN_BLOCK.store(inside, std::sync::atomic::Ordering::Relaxed);
}

pub fn eye_drawn(
    id: u64,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    encoder: &mut wgpu::CommandEncoder,
    color: &wgpu::Texture,
    depth: &wgpu::TextureView,
    view_proj: glam::Mat4,
) {
    let mut lock = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    let Some(run) = lock.as_mut() else {
        return;
    };
    if id == CAMERA_ID {
        // `renderInBlockEffect`: the third-person passes go black in a block.
        if walls().1 {
            clear_black(encoder, color);
        }
        if run
            .camera_held
            .as_ref()
            .is_none_or(|h| h.size() != color.size() || h.format() != color.format())
        {
            run.camera_held = Some(device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Horizon VR camera"),
                size: color.size(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: color.format(),
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            }));
        }
        let held = run.camera_held.as_ref().expect("made above");
        encoder.copy_texture_to_texture(color.as_image_copy(), held.as_image_copy(), color.size());
        let path = PHOTO_PATH.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(path) = path {
            // shortcut: 8-bit colour frames only (HDR's float frame isn't saved), as VR wants HDR off.
            if color.format().block_copy_size(None) == Some(4) {
                let size = [color.width(), color.height()];
                let row = (size[0] * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
                    * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
                let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Horizon VR photo"),
                    size: u64::from(row * size[1]),
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                });
                encoder.copy_texture_to_buffer(
                    color.as_image_copy(),
                    wgpu::TexelCopyBufferInfo {
                        buffer: &buffer,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(row),
                            rows_per_image: Some(size[1]),
                        },
                    },
                    color.size(),
                );
                run.photo = Some(Photo {
                    buffer,
                    size,
                    row,
                    format: color.format(),
                    path,
                });
            } else {
                log::warn!(
                    "Horizon VR: photo needs HDR off (frame {:?})",
                    color.format()
                );
            }
        }
        // Visor's `MIXED_REALITY`: `VRShaderMixedReality.drawMirror` into the window's picture.
        if mirror_mixed()
            && let Some(settings) = visor_mixed()
            && let Some((eye, _)) = run.camera
            && run.mirror_size[0] >= 32
            && run.mirror_size[1] >= 16
        {
            let head = run.room.to_world(run.hmd.translation());
            let rel = |p: [f64; 3]| {
                glam::Vec3::new((p[0] - eye.camera[0]) as f32, (p[1] - eye.camera[1]) as f32, (p[2] - eye.camera[2]) as f32)
            };
            let inv = view_proj.inverse();
            // The camera's direction: the middle of its near plane (reversed depth 1).
            let near = inv * glam::Vec4::new(0.0, 0.0, 1.0, 1.0);
            let dir = (near.truncate() / near.w).normalize_or_zero();
            let format = color.format();
            if run.visor_mix.as_ref().is_none_or(|m| m.format != format) {
                run.visor_mix = Some(VisorMix::new(device, format));
            }
            let size = run.mirror_size;
            run.visor_mix.as_mut().expect("made above").draw(
                device,
                queue,
                encoder,
                color,
                depth,
                size,
                VisorMixUniforms { inverse_view_proj: inv, head: rel(head), normal: glam::Vec3::new(-dir.x, 0.0, -dir.z), settings },
            );
            return;
        }
        // `MIXED_REALITY`: the window's split picture, keyed at the player's depth.
        if mirror_mixed()
            && let Some((eye, _)) = run.camera
            && run.mirror_size[0] >= 32
            && run.mirror_size[1] >= 16
        {
            let head = run.room.to_world(run.hmd.translation());
            let p = glam::Vec3::new(
                (head[0] - eye.camera[0]) as f32,
                (head[1] - eye.camera[1]) as f32,
                (head[2] - eye.camera[2]) as f32,
            );
            let clip = view_proj * p.extend(1.0);
            // Behind the camera: everything is foreground-free (threshold past the near plane).
            let threshold = if clip.w > 0.0 { clip.z / clip.w } else { 2.0 };
            let format = color.format();
            if run.mixed.as_ref().is_none_or(|m| m.format != format) {
                run.mixed = Some(Mixed::new(device, format, None));
            }
            let size = run.mirror_size;
            run.mixed
                .as_mut()
                .expect("made above")
                .draw(device, queue, encoder, color, depth, threshold, size, None);
        }
        return;
    }
    if id == CENTER_ID {
        run.wall_vignette(device, queue, encoder, 2, color);
        if run.center_held.as_ref().is_none_or(|h| h.size() != color.size() || h.format() != color.format()) {
            run.center_held = Some(device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Horizon VR centre"),
                size: color.size(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: color.format(),
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            }));
        }
        let held = run.center_held.as_ref().expect("made above");
        encoder.copy_texture_to_texture(color.as_image_copy(), held.as_image_copy(), color.size());
        return;
    }
    if id == LENS_ID {
        if run
            .lens_held
            .as_ref()
            .is_none_or(|h| h.size() != color.size() || h.format() != color.format())
        {
            run.lens_held = Some(device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Horizon VR lens"),
                size: color.size(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: color.format(),
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            }));
        }
        let held = run.lens_held.as_ref().expect("made above");
        encoder.copy_texture_to_texture(color.as_image_copy(), held.as_image_copy(), color.size());
        return;
    }
    let Some(eye) = EYE_IDS.iter().position(|&e| e == id) else {
        return;
    };
    // The hands are the game's own arms and items now (drawn with the world's entities).
    let _ = (queue, depth, view_proj);
    let held = &mut run.eye_held[eye];
    if held
        .as_ref()
        .is_none_or(|h| h.size() != color.size() || h.format() != color.format())
    {
        *held = Some(device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Horizon VR eye"),
            size: color.size(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: color.format(),
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        }));
    }
    let held = held.as_ref().expect("made above");
    encoder.copy_texture_to_texture(color.as_image_copy(), held.as_image_copy(), color.size());
    // `VREffectsHelper`'s head in a block: the eyes see black, not the caves through the walls.
    if HEAD_IN_BLOCK.load(std::sync::atomic::Ordering::Relaxed) {
        clear_black(encoder, held);
        // DUAL waits for the right eye, the others take the left as soon as it is done.
        if eye == usize::from(MIRROR_MODE.load(std::sync::atomic::Ordering::Relaxed) == 7) {
            run.mirror_eye(device, queue, encoder, depth);
        }
        return;
    }
    run.depth_overlays(device, queue, encoder, eye, depth, view_proj);
    let held = run.eye_held[eye].as_ref().expect("made above").clone();
    run.wall_vignette(device, queue, encoder, eye, &held);
    if let Some(t) = *EYE_TINT.lock().unwrap_or_else(|e| e.into_inner()) {
        if run.tint.as_ref().is_none_or(|x| x.format != held.format()) {
            run.tint = Some(Tint::new(device, held.format()));
        }
        let held = run.eye_held[eye].as_ref().expect("made above");
        run.tint.as_ref().expect("made above").draw(queue, encoder, held, t);
    }
    let drained = desaturation(std::time::Instant::now());
    if drained > 0.0 {
        let held = run.eye_held[eye].as_ref().expect("made above");
        if run.drain.as_ref().is_none_or(|d| d.copy.size() != held.size() || d.copy.format() != held.format()) {
            run.drain = Some(Drain::new(device, held));
        }
        run.drain.as_ref().expect("made above").draw(queue, encoder, held, drained);
    }
    let held = run.eye_held[eye].as_ref().expect("made above");
    // The lens's zoom over where the spyglass points in the eye looking through it.
    if let (Some((_, k, target)), Some(lens)) = (run.lens, run.lens_held.as_ref())
        && k == eye
        && lens.format() == held.format()
    {
        let cam = run.eye_cameras[eye];
        let p = glam::Vec3::new(
            (target[0] - cam[0]) as f32,
            (target[1] - cam[1]) as f32,
            (target[2] - cam[2]) as f32,
        );
        let clip = view_proj * p.extend(1.0);
        let [w, h, side] = [held.width(), held.height(), lens.width().min(lens.height())];
        if clip.w > 0.0 && side <= w && side <= h {
            let x = ((clip.x / clip.w + 1.0) / 2.0 * w as f32) as i64 - i64::from(side / 2);
            let y = ((1.0 - clip.y / clip.w) / 2.0 * h as f32) as i64 - i64::from(side / 2);
            let origin = wgpu::Origin3d {
                x: x.clamp(0, i64::from(w - side)) as u32,
                y: y.clamp(0, i64::from(h - side)) as u32,
                z: 0,
            };
            // Round, as Vivecraft's lens: one copy per row, as wide as the circle there.
            let r = side as f32 / 2.0;
            for row in 0..side {
                let dy = row as f32 + 0.5 - r;
                let half = (r * r - dy * dy).max(0.0).sqrt() as u32;
                if half == 0 {
                    continue;
                }
                let x0 = side / 2 - half.min(side / 2);
                let width = (2 * half).min(side - x0);
                encoder.copy_texture_to_texture(
                    wgpu::TexelCopyTextureInfo {
                        origin: wgpu::Origin3d {
                            x: x0,
                            y: row,
                            z: 0,
                        },
                        ..lens.as_image_copy()
                    },
                    wgpu::TexelCopyTextureInfo {
                        origin: wgpu::Origin3d {
                            x: origin.x + x0,
                            y: origin.y + row,
                            z: 0,
                        },
                        ..held.as_image_copy()
                    },
                    wgpu::Extent3d {
                        width,
                        height: 1,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
    }
    // DUAL waits for the right eye, the others take the left as soon as it is done.
    if eye == usize::from(MIRROR_MODE.load(std::sync::atomic::Ordering::Relaxed) == 7) {
        run.mirror_eye(device, queue, encoder, depth);
    }
    run.eye_ready[eye] = true;
}

impl Running {
    /// The window's picture from the finished eyes: `FIRST_PERSON` (Visor's centre view, else
    /// the mirror eye fitted to the window), `CROPPED`, `SINGLE` and `DUAL` (`MirrorHelper`).
    fn mirror_eye(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        depth: &wgpu::TextureView,
    ) {
        let e = MIRROR_EYE.load(std::sync::atomic::Ordering::Relaxed);
        let mode = MIRROR_MODE.load(std::sync::atomic::Ordering::Relaxed);
        let center = self.center.and(self.center_held.as_ref());
        let (Some(format), Some(held)) = (self.mirror_format, center.or(self.eye_held[e].as_ref())) else {
            return;
        };
        let grid = mirror_mixed() && visor_mixed().is_some_and(|v| v.grid);
        if mode == 7 {
            let [w, h] = self.mirror_size;
            if w < 32 || h < 16 {
                return;
            }
            for (k, size) in [(0, [w / 2, h]), (1, [w - w / 2, h])] {
                let Some(held) = self.eye_held[k].as_ref() else { continue };
                let slot = if k == 0 { &mut self.eye_mirror } else { &mut self.eye_mirror_right };
                if slot.as_ref().is_none_or(|m| m.format != format) {
                    *slot = Some(Mixed::new(device, format, None));
                }
                slot.as_mut().expect("made above").draw(device, queue, encoder, held, depth, 2.0, size, Some([1.0, 1.0]));
            }
            return;
        }
        if !grid && matches!(mode, 3 | 4) {
            return;
        }
        let size = if grid {
            [self.mirror_size[0] - self.mirror_size[0] / 2, self.mirror_size[1] - self.mirror_size[1] / 2]
        } else {
            self.mirror_size
        };
        if (mirror_camera() && !grid) || size[0] < 16 || size[1] < 16 {
            return;
        }
        let (ea, wa) = (held.width() as f32 / held.height().max(1) as f32, size[0] as f32 / size[1] as f32);
        let fit = if wa > ea { [1.0, ea / wa] } else { [wa / ea, 1.0] };
        // `CROPPED`: `blitCropped` with `mirrorCrop` 0.15 a side, keeping the aspect; `SINGLE`:
        // the whole eye stretched.
        let crop = match mode {
            5 if !grid => fit.map(|c| c * (1.0 - 2.0 * 0.15)),
            6 if !grid => [1.0, 1.0],
            _ => fit,
        };
        if self.eye_mirror.as_ref().is_none_or(|m| m.format != format) {
            self.eye_mirror = Some(Mixed::new(device, format, None));
        }
        self.mirror_crop = crop;
        let held = self.center.and(self.center_held.as_ref()).or(self.eye_held[e].as_ref()).expect("checked above");
        self.eye_mirror
            .as_mut()
            .expect("made above")
            .draw(device, queue, encoder, held, depth, 2.0, size, Some(crop));
    }
}

/// Each quad of the menu/HUD picture (`size`): the panel (the menu, or the HUD), then Visor's HUD
/// pieces (custom `hud`-template overlays, each its SCREEN_REGION at its own pose): centre,
/// rotation, width, height (meters), the picture's rectangle, and what lights it, `Lit::Depth` if it
/// is a depth one (`isHudLayer` off: drawn in the eyes, behind blocks, not over everything).
fn panel_specs(
    size: [u32; 2],
    panel: Option<(glam::Vec3, glam::Quat)>,
    hud: bool,
) -> Vec<(glam::Vec3, glam::Quat, f32, f32, [i32; 4], Lit)> {
    let lit = |o, hud| if overlay_options::get(o).hud_layer.unwrap_or(true) { hud } else { Lit::Depth(o) };
    let mut specs = Vec::new();
    if let Some((centre, turn)) = panel {
        let width = if hud { hud_width() } else { menu_width() };
        let crop = if hud && visor_hud() {
            overlay_options::crop(overlay_options::get(overlay_options::Overlay::Hud).region, size)
        } else {
            [0, 0, size[0] as i32, size[1] as i32]
        };
        let of = if hud && visor_hud() { lit(overlay_options::Overlay::Hud, Lit::Panel) } else { Lit::Panel };
        specs.push((centre, turn, width, width * crop[3] as f32 / crop[2].max(1) as f32, crop, of));
    }
    if hud && visor_hud() {
        for o in overlay_options::all() {
            // Buttons and chats have pictures of their own.
            if !overlay_options::piece(o).is_some_and(|p| p.template() == "hud") {
                continue;
            }
            if let Some((pos, rot, width)) = overlay_pose(o) {
                let crop = overlay_options::crop(overlay_options::get(o).region, size);
                specs.push((pos, rot, width, width * crop[3] as f32 / crop[2].max(1) as f32, crop, lit(o, Lit::Piece(o))));
            }
        }
    }
    specs
}

/// [`panel_specs`] without the depth overlays.
fn hud_layer_specs(
    size: [u32; 2],
    panel: Option<(glam::Vec3, glam::Quat)>,
    hud: bool,
) -> Vec<(glam::Vec3, glam::Quat, f32, f32, [i32; 4], Lit)> {
    panel_specs(size, panel, hud).into_iter().filter(|s| !matches!(s.5, Lit::Depth(_))).collect()
}

/// Clip-space corners (top left, top right, bottom left, bottom right) of a quad of `w` x `h`
/// meters at `centre`/`turn`, seen by an eye at `eye` through the symmetric `tan` half-angles,
/// its picture's middle shown scaled by `crop` (`Mixed`'s mode 2). z is half of w, so the GPU
/// clips what is behind the eye.
fn quad_clip(eye: xr::Posef, tan: [f32; 2], crop: [f32; 2], centre: glam::Vec3, turn: glam::Quat, w: f32, h: f32) -> [glam::Vec4; 4] {
    let inv = quat(eye.orientation).inverse();
    let at = vec3(eye.position);
    [(-0.5, 0.5), (0.5, 0.5), (-0.5, -0.5), (0.5, -0.5)].map(|(x, y)| {
        let v = inv * (centre + turn * glam::Vec3::new(x * w, y * h, 0.0) - at);
        let cw = -v.z;
        glam::Vec4::new(v.x / tan[0] / crop[0], v.y / tan[1] / crop[1], 0.5 * cw, cw)
    })
}

#[cfg(test)]
#[test]
fn demo_follows_like_visor() {
    use overlay_options::{Overlay, PoseAnchor};
    let opts = Overlay::Chat.defaults().pose;
    let fixed = overlay_options::PoseOptions { tick: false, ..opts };
    let demo = |emulating, applied| Demo { target: Some(Overlay::Chat), emulating, applied, at: None };
    assert_eq!(demo(true, true).follows(&opts, None), Some(opts));
    assert_eq!(demo(false, false).follows(&opts, None), None);
    // One that does not tick takes its pose once, emulating or not; a hand carries either.
    assert_eq!(demo(false, false).follows(&fixed, None), Some(fixed));
    assert_eq!(demo(true, true).follows(&fixed, None), None);
    let held = demo(false, true).follows(&fixed, Some(PoseAnchor::MainHand)).unwrap();
    assert_eq!((held.position_anchor, held.offset), (PoseAnchor::MainHand, overlay_options::MOVE_OFFSET));
    // The whole GUI at scale 4: red lines of 2 GUI pixels round it, no green.
    let (size, edges) = demo_screen(Overlay::Chat);
    assert_eq!((size, edges.len(), edges[0]), ([1920, 1080], 4, ([0, 0, 1920, 8], 0)));
    assert_eq!(demo_screen(Overlay::MovementState).1[2], ([0, 2, 2, 396], 0));
}

#[cfg(test)]
#[test]
fn room_world_round_trip() {
    let room = Room { origin: [1e4, 64.0, -3.0], rotation: 1.1, scale: 0.8 };
    let p = glam::Vec3::new(0.3, 1.6, -0.7);
    assert!(room.from_world(room.to_world(p)).distance(p) < 1e-4);
}

#[cfg(test)]
#[test]
fn mirror_panel_ahead_projects_centred() {
    let eye = xr::Posef { orientation: xr::Quaternionf::IDENTITY, position: xr::Vector3f { x: 0.0, y: 1.0, z: 0.0 } };
    let c = quad_clip(eye, [1.0, 1.0], [1.0, 1.0], glam::Vec3::new(0.0, 1.0, -2.0), glam::Quat::IDENTITY, 2.0, 1.0);
    let ndc = c.map(|v| v.truncate().truncate() / v.w);
    assert_eq!(ndc[0], glam::Vec2::new(-0.5, 0.25));
    assert_eq!(ndc[3], glam::Vec2::new(0.5, -0.25));
    assert!(c.iter().all(|v| v.w == 2.0 && v.z == 1.0));
}

const PANEL_WGSL: &str = r#"
struct U { corners: array<vec4<f32>, 4>, rect: vec4<f32>, light: vec4<f32> };
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var<uniform> u: U;
struct O { @builtin(position) p: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(@builtin(vertex_index) v: u32) -> O {
    var order = array<u32, 6>(0u, 1u, 2u, 2u, 1u, 3u);
    let c = order[v];
    var o: O;
    o.p = u.corners[c];
    o.uv = vec2<f32>(f32(c & 1u), f32(c >> 1u));
    return o;
}
fn lit(uv: vec2<f32>) -> vec4<f32> {
    let px = u.rect.xy + clamp(uv, vec2<f32>(0.0), vec2<f32>(0.9999)) * u.rect.zw;
    let c = textureLoad(tex, vec2<i32>(px), 0);
    return vec4<f32>(c.rgb * u.light.rgb, c.a);
}
@fragment fn fs(o: O) -> @location(0) vec4<f32> {
    return lit(o.uv);
}
// position_tex_color.fsh: a see-through texel leaves no colour or depth.
@fragment fn fs_cut(o: O) -> @location(0) vec4<f32> {
    let c = lit(o.uv);
    if c.a == 0.0 {
        discard;
    }
    return c;
}
"#;

/// The menu/HUD picture's quads drawn into the desktop mirror's eye (`Running::mirror_hud`).
struct PanelBlit {
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

impl Running {
    /// Visor's `renderDepthOverlays`: the overlays that are not HUD layers (the buttons, HUD
    /// pieces with `is_hud_layer` off) drawn into the eye against its depth, so blocks hide them.
    fn depth_overlays(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        eye: usize,
        depth: &wgpu::TextureView,
        view_proj: glam::Mat4,
    ) {
        let Some(target) = self.eye_held[eye].clone() else { return };
        if self.depth_blit.as_ref().is_none_or(|b| b.format != target.format()) {
            self.depth_blit = Some(PanelBlit::new(device, target.format(), true));
        }
        let blit = self.depth_blit.as_ref().expect("made above");
        let (room, cam) = (self.room, self.eye_cameras[eye]);
        let clip = |centre: glam::Vec3, turn: glam::Quat, w: f32, h: f32| {
            [(-0.5, 0.5), (0.5, 0.5), (-0.5, -0.5), (0.5, -0.5)].map(|(x, y)| {
                let p = room.to_world(centre + turn * glam::Vec3::new(x * w, y * h, 0.0));
                view_proj * glam::Vec4::new((p[0] - cam[0]) as f32, (p[1] - cam[1]) as f32, (p[2] - cam[2]) as f32, 1.0)
            })
        };
        let viewport = [0.0, 0.0, target.width() as f32, target.height() as f32];
        let light = |of| overlay_light(of).map_or([1.0; 3], |l| light_factor(l, target.format()));
        if let Some(held) = self.held.as_ref() {
            let panel = GUI.lock().unwrap_or_else(|e| e.into_inner()).panel;
            for (c, t, w, h, rect, of) in panel_specs([held.width(), held.height()], panel, hud_shown()) {
                if matches!(of, Lit::Depth(_)) {
                    blit.draw(device, encoder, held, &target, viewport, clip(c, t, w, h), rect, Some(depth), light(of));
                }
            }
        }
        // Visor's button overlays (`VROverlayButton`, never a HUD layer), each its own picture.
        let shown = shown_buttons();
        self.button_textures.retain(|b| shown.iter().any(|s| s.id == b.0));
        let hover = BUTTONS.lock().unwrap_or_else(|e| e.into_inner()).hover.clone();
        let px = overlay_options::BUTTON_PX as u32;
        for b in shown {
            let hovered = hover.as_deref() == Some(b.id.as_str());
            let picture = {
                let st = BUTTONS.lock().unwrap_or_else(|e| e.into_inner());
                st.pictures.iter().find(|p| p.0 == b.id).map(|p| (p.1, p.2[usize::from(hovered)].clone()))
            };
            let Some((generation, pixels)) = picture else { continue };
            if pixels.len() != (px * px * 4) as usize {
                continue;
            }
            let k = match self.button_textures.iter().position(|t| t.0 == b.id) {
                Some(k) => k,
                None => {
                    let texture = device.create_texture(&wgpu::TextureDescriptor {
                        label: Some("Horizon VR button"),
                        size: wgpu::Extent3d { width: px, height: px, depth_or_array_layers: 1 },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Rgba8UnormSrgb,
                        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    });
                    self.button_textures.push((b.id.clone(), (u64::MAX, false), texture));
                    self.button_textures.len() - 1
                }
            };
            let (_, held, texture) = &mut self.button_textures[k];
            if *held != (generation, hovered) {
                queue.write_texture(
                    texture.as_image_copy(),
                    &pixels,
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(px * 4), rows_per_image: Some(px) },
                    wgpu::Extent3d { width: px, height: px, depth_or_array_layers: 1 },
                );
                *held = (generation, hovered);
            }
            let rect = [0, 0, px as i32, px as i32];
            blit.draw(device, encoder, texture, &target, viewport, clip(b.pos, b.rot, b.width, b.width), rect, Some(depth), light(Lit::Depth(overlay_options::Overlay::Piece(b.piece))));
        }
    }
}

impl PanelBlit {
    /// `depth`: Visor's depth overlays in an eye (`GL_LEQUAL` with depth written; the eyes' depth
    /// is reversed), straight alpha; else the mirror's quads, over everything.
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat, depth: bool) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Horizon VR mirror panels"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Horizon VR mirror panels"),
            source: wgpu::ShaderSource::Wgsl(PANEL_WGSL.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Horizon VR mirror panels"),
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Horizon VR mirror panels"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: depth.then(|| wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(if depth { "fs_cut" } else { "fs" }),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(if depth {
                        wgpu::BlendState::ALPHA_BLENDING
                    } else {
                        wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self { format, pipeline, layout }
    }

    /// Draws `rect` of `src` at the clip-space `corners`, in `viewport` (x, y, w, h) of `target`.
    fn draw(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
        target: &wgpu::Texture,
        viewport: [f32; 4],
        corners: [glam::Vec4; 4],
        rect: [i32; 4],
        depth: Option<&wgpu::TextureView>,
        light: [f32; 3],
    ) {
        use wgpu::util::DeviceExt as _;
        let mut data = [0f32; 24];
        for (k, c) in corners.iter().enumerate() {
            data[k * 4..k * 4 + 4].copy_from_slice(&c.to_array());
        }
        data[16..20].copy_from_slice(&rect.map(|v| v as f32));
        data[20..23].copy_from_slice(&light);
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Horizon VR mirror panel"),
            contents: bytemuck::cast_slice(&data),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let src_view = src.create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Horizon VR mirror panel"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&src_view) },
                wgpu::BindGroupEntry { binding: 1, resource: uniform.as_entire_binding() },
            ],
        });
        let view = target.create_view(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Horizon VR mirror panel"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: depth.map(|view| wgpu::RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.set_viewport(viewport[0], viewport[1], viewport[2], viewport[3], 0.0, 1.0);
        pass.draw(0..6, 0..1);
    }
}

fn quat(o: xr::Quaternionf) -> glam::Quat {
    glam::Quat::from_xyzw(o.x, o.y, o.z, o.w)
}

fn vec3(p: xr::Vector3f) -> glam::Vec3 {
    glam::Vec3::new(p.x, p.y, p.z)
}

/// A tracked device in the room (meters, OpenXR axes: x right, y up, -z ahead), as Vivecraft's
/// `VRDevicePose` holds it before the room's origin, rotation and scale.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub position: [f32; 3],
    /// x, y, z, w.
    pub orientation: [f32; 4],
}

impl Pose {
    fn from_xr(p: xr::Posef) -> Self {
        Self {
            position: [p.position.x, p.position.y, p.position.z],
            orientation: [
                p.orientation.x,
                p.orientation.y,
                p.orientation.z,
                p.orientation.w,
            ],
        }
    }
    pub fn rotation(&self) -> glam::Quat {
        let [x, y, z, w] = self.orientation;
        glam::Quat::from_xyzw(x, y, z, w)
    }
    pub fn translation(&self) -> glam::Vec3 {
        glam::Vec3::from_array(self.position)
    }
    /// Where the device points (its -Z), in the room.
    pub fn direction(&self) -> glam::Vec3 {
        self.rotation() * glam::Vec3::NEG_Z
    }
}

/// Everything tracked this frame, in the room: the game's Vivecraft port reads it each tick.
/// Hands are Vivecraft's order: 0 the main (right) hand, 1 the offhand (left).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Poses {
    pub hmd: Pose,
    pub eyes: [Pose; 2],
    /// The controllers' pointing rays (`c0`, `c1`).
    pub aim: [Option<Pose>; 2],
    /// The controllers' grips (`h0`, `h1`).
    pub grip: [Option<Pose>; 2],
    /// The right stick's x, which turns the room (`keyRotateAxis`).
    pub turn: f32,
}

static POSES: Mutex<Option<Poses>> = Mutex::new(None);

/// The last frame's tracking, while the headset shows the game.
pub fn poses() -> Option<Poses> {
    *POSES.lock().unwrap_or_else(|e| e.into_inner())
}

/// Vivecraft's room transform (`VRData.origin`, `rotation_radians`, `worldScale`): a device's
/// world position is `origin + rotateY(rotation) * (scale * room position)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub origin: [f64; 3],
    pub rotation: f32,
    pub scale: f32,
}

impl Room {
    pub fn turn(&self) -> glam::Quat {
        glam::Quat::from_rotation_y(self.rotation)
    }
    /// A room position in the world (`VRDevicePose.getPosition`).
    pub fn to_world(&self, p: glam::Vec3) -> [f64; 3] {
        let v = self.turn() * (p * self.scale);
        [
            self.origin[0] + f64::from(v.x),
            self.origin[1] + f64::from(v.y),
            self.origin[2] + f64::from(v.z),
        ]
    }
    /// `to_world`'s inverse.
    pub fn from_world(&self, p: [f64; 3]) -> glam::Vec3 {
        let d = glam::Vec3::from_array([0, 1, 2].map(|k| (p[k] - self.origin[k]) as f32));
        self.turn().inverse() * d / self.scale.max(1e-3)
    }
    /// A room direction in the world (`VRDevicePose.getDirection`).
    pub fn dir_to_world(&self, d: glam::Vec3) -> glam::Vec3 {
        self.turn() * d
    }
}

struct RoomState {
    from: Room,
    to: Room,
    at: std::time::Instant,
}

static ROOM: Mutex<Option<RoomState>> = Mutex::new(None);

/// The game's room after a tick; frames ease from the last one to it over the tick
/// (`VRPlayer.preRender`'s interpolation).
pub fn set_room(room: Option<Room>) {
    let mut lock = ROOM.lock().unwrap_or_else(|e| e.into_inner());
    *lock = room.map(|to| RoomState {
        from: lock.as_ref().map_or(to, RoomState::now),
        to,
        at: std::time::Instant::now(),
    });
}

impl RoomState {
    fn now(&self) -> Room {
        let t = (self.at.elapsed().as_secs_f64() / 0.05).clamp(0.0, 1.0);
        let lerp = |a: f64, b: f64| a + (b - a) * t;
        Room {
            origin: std::array::from_fn(|i| lerp(self.from.origin[i], self.to.origin[i])),
            // Turns snap, as a 45 degree snap turn eases over one tick in Vivecraft.
            rotation: self.to.rotation,
            scale: lerp(f64::from(self.from.scale), f64::from(self.to.scale)) as f32,
        }
    }
}

/// The room this frame: the game's, else one that stands the headset at the player's eyes
/// facing their yaw (before the game's port has a room, on the first frames).
fn frame_room(player: [f64; 3], yaw: f32, hmd: Pose) -> Room {
    if let Some(room) = ROOM.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return room.now();
    }
    let rotation = std::f32::consts::PI - yaw.to_radians();
    let head = glam::Quat::from_rotation_y(rotation) * hmd.translation();
    Room {
        origin: [
            player[0] - f64::from(head.x),
            player[1] - f64::from(head.y),
            player[2] - f64::from(head.z),
        ],
        rotation,
        scale: 1.0,
    }
}

/// The camera an eye's pose gives in Horizon's world. Horizon's camera
/// (`camera::view_matrix_rolled`) is the rotation Y(180° - yaw), X(-pitch), Z(-roll) of a camera
/// looking down -Z, as an OpenXR view is.
fn eye_camera(room: Room, pose: xr::Posef) -> ([f64; 3], f32, f32, f32) {
    use std::f32::consts::PI;
    let (a, b, c) = (room.turn() * quat(pose.orientation)).to_euler(glam::EulerRot::YXZ);
    (
        room.to_world(vec3(pose.position)),
        (PI - a).to_degrees(),
        -b.to_degrees(),
        -c.to_degrees(),
    )
}

impl Running {
    fn frame_eyes(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        player: [f64; 3],
        yaw: f32,
    ) -> Result<Option<[Eye; 2]>, String> {
        self.poll()?;
        if let Some(photo) = self.photo.take() {
            photo.save(device);
        }
        if let Some(open) = self.open.take() {
            self.end_eyes(device, queue, open)?;
        }
        if !self.active {
            return Ok(None);
        }
        let state = self.waiter.wait().map_err(|e| e.to_string())?;
        self.stream.begin().map_err(|e| e.to_string())?;
        // `VisorClient.idleVRFrame`.
        if idle() {
            *POSES.lock().unwrap_or_else(|e| e.into_inner()) = None;
            *PAD.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return self
                .stream
                .end(state.predicted_display_time, xr::EnvironmentBlendMode::OPAQUE, &[])
                .map(|()| None)
                .map_err(|e| e.to_string());
        }
        self.tracking.configure(&self.session);
        let synced = self.focused
            && self
                .tracking
                .sync_actions(&self.session, self.input.as_ref().map(|i| &i.set))
                .is_ok();
        self.read_controllers(synced);
        self.locate_devices(state.predicted_display_time);
        self.tracking.locate(
            &self.session,
            &self.space,
            state.predicted_display_time,
            self.focused,
            synced,
        );
        self.place_gui();
        let room = frame_room(player, yaw, self.hmd);
        self.room = room;
        let views = if state.should_render {
            self.session
                .locate_views(
                    xr::ViewConfigurationType::PRIMARY_STEREO,
                    state.predicted_display_time,
                    &self.space,
                )
                .map_err(|e| e.to_string())?
                .1
        } else {
            Vec::new()
        };
        if views.len() < 2 {
            self.stream
                .end(
                    state.predicted_display_time,
                    xr::EnvironmentBlendMode::OPAQUE,
                    &[],
                )
                .map_err(|e| e.to_string())?;
            return Ok(None);
        }
        let mut eyes = [None, None];
        let mut fovs = [xr::Fovf::default(); 2];
        let mut sizes = [[0; 2]; 2];
        for (k, view) in views.iter().take(2).enumerate() {
            // Horizon's views are symmetric: the widest half-angles each way, told to the
            // runtime as drawn, so it reprojects them right.
            let f = view.fov;
            let h = f.angle_right.max(-f.angle_left);
            let v = f.angle_up.max(-f.angle_down);
            let scale = f32::from_bits(RENDER_SCALE.load(std::sync::atomic::Ordering::Relaxed));
            let height = ((self.recommended[1] as f32 * scale) as u32).clamp(16, 4096);
            let width = ((height as f32 * h.tan() / v.tan()).round() as u32).clamp(16, 4096);
            fovs[k] = xr::Fovf {
                angle_left: -h,
                angle_right: h,
                angle_up: v,
                angle_down: -v,
            };
            sizes[k] = [width, height];
            let (camera, yaw, pitch, roll) = eye_camera(room, view.pose);
            self.eye_cameras[k] = camera;
            eyes[k] = Some(Eye {
                camera,
                yaw,
                pitch,
                roll,
                fov_degrees: (2.0 * v).to_degrees(),
                size: [width, height],
            });
        }
        self.lens = self.lens_view(room, &views, sizes[0][1]);
        let camera_size = if mirror_mixed() && self.mirror_size[0] >= 32 && self.mirror_size[1] >= 16 {
            // `updateMirrorSize`: half the window's width, and half its height as a 2x2 grid.
            let grid = visor_mixed().is_some_and(|v| v.grid);
            [(self.mirror_size[0] / 2).min(4096), (self.mirror_size[1] / if grid { 2 } else { 1 }).min(4096)]
        } else if mirror_camera() && self.mirror_size[0] >= 16 && self.mirror_size[1] >= 16 {
            self.mirror_size.map(|v| v.min(4096))
        } else {
            CAMERA_SIZE
        };
        self.camera = camera_view(room, camera_size);
        // `getActivePasses`: the centre for the first person mirror and for the mixed reality
        // grid with the first person. shortcut: in a world only, the title mirrors an eye.
        let mixed = if mirror_mixed() { visor_mixed() } else { None };
        let center_size = if MIRROR_MODE.load(std::sync::atomic::Ordering::Relaxed) == 0 {
            self.mirror_size
        } else {
            self.mirror_size.map(|v| v - v / 2)
        }
        .map(|v| v.min(4096));
        self.center = (visor_hud()
            && IN_WORLD.load(std::sync::atomic::Ordering::Relaxed)
            && (MIRROR_MODE.load(std::sync::atomic::Ordering::Relaxed) == 0 || mixed.is_some_and(|m| m.grid && m.first_person))
            && center_size.iter().all(|&v| v >= 16))
        .then(|| {
            let ([x, y, z], [qx, qy, qz, qw]) = (self.hmd.position, self.hmd.orientation);
            let pose = xr::Posef {
                orientation: xr::Quaternionf { x: qx, y: qy, z: qz, w: qw },
                position: xr::Vector3f { x, y, z },
            };
            let (camera, yaw, pitch, roll) = eye_camera(room, pose);
            let fov_degrees = f32::from_bits(CENTER_FOV_BITS.load(std::sync::atomic::Ordering::Relaxed));
            (Eye { camera, yaw, pitch, roll, fov_degrees, size: center_size }, pose)
        });
        self.mirror_views = Some((
            [views[0].pose, views[1].pose],
            fovs.map(|f| [f.angle_right.tan(), f.angle_up.tan()]),
        ));
        self.eye_ready = [false, false];
        self.open = Some(Open {
            time: state.predicted_display_time,
            poses: [views[0].pose, views[1].pose],
            fovs,
            sizes,
        });
        Ok(Some([eyes[0].expect("set"), eyes[1].expect("set")]))
    }

    /// Ends the frame `open` began: each eye's kept picture onto its swapchain, both as one
    /// projection layer. An eye not drawn (a frame without the world) ends it empty.
    fn end_eyes(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        open: Open,
    ) -> Result<(), String> {
        self.draw_menu_scene(device, queue, &open);
        let ready = self.eye_ready == [true, true]
            && self
                .eye_held
                .iter()
                .zip(open.sizes)
                .all(|(h, s)| h.as_ref().is_some_and(|h| [h.width(), h.height()] == s));
        let panel = self.gui_panel_ready() && self.prepare_panel(device)?;
        let camera = self.camera_screen(device, queue)?;
        let icon = self.icon_frame(device, queue)?;
        let keyboard = self.keyboard_frame(device, queue)?;
        let chat = self.chat_frame(device, queue)?;
        let demo = self.demo_frame(device, queue)?;
        let camera_quad = camera.filter(|_| CAMERA_POSE.lock().unwrap_or_else(|e| e.into_inner()).is_some()).and_then(|(pose, [w, h])| {
            let chain = self.camera_chain.as_ref()?;
            let size = chain.size;
            Some(
                xr::CompositionLayerQuad::new()
                    .space(&self.space)
                    .eye_visibility(xr::EyeVisibility::BOTH)
                    .sub_image(
                        xr::SwapchainSubImage::new()
                            .swapchain(&chain.swapchain)
                            .image_rect(xr::Rect2Di {
                                offset: xr::Offset2Di { x: 0, y: 0 },
                                extent: xr::Extent2Di {
                                    width: size[0] as i32,
                                    height: size[1] as i32,
                                },
                            }),
                    )
                    .pose(xr::Posef {
                        orientation: xr::Quaternionf {
                            x: pose.orientation[0],
                            y: pose.orientation[1],
                            z: pose.orientation[2],
                            w: pose.orientation[3],
                        },
                        position: xr::Vector3f {
                            x: pose.position[0],
                            y: pose.position[1],
                            z: pose.position[2],
                        },
                    })
                    .size(xr::Extent2Df {
                        width: w,
                        height: h,
                    }),
            )
        });
        let icon_quad = icon.zip(self.icon_chain.as_ref()).map(|((pos, rot, side), chain)| {
            xr::CompositionLayerQuad::new()
                .space(&self.space)
                .layer_flags(xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA)
                .eye_visibility(xr::EyeVisibility::BOTH)
                .sub_image(xr::SwapchainSubImage::new().swapchain(&chain.swapchain).image_rect(xr::Rect2Di {
                    offset: xr::Offset2Di { x: 0, y: 0 },
                    extent: xr::Extent2Di { width: chain.size[0] as i32, height: chain.size[1] as i32 },
                }))
                .pose(xr::Posef {
                    orientation: xr::Quaternionf { x: rot.x, y: rot.y, z: rot.z, w: rot.w },
                    position: xr::Vector3f { x: pos.x, y: pos.y, z: pos.z },
                })
                .size(xr::Extent2Df { width: side, height: side })
        });
        // `VROverlayChat` is a HUD layer: over the world, under the keyboard; the demo
        // (`ComponentPriority.HIGHEST`) over both.
        let chat_quads: Vec<_> =
            chat.into_iter().zip(&self.chat_chains).map(|(at, chain)| overlay_quad(&self.space, at, chain)).collect();
        let keyboard_quad = keyboard.zip(self.keyboard_chain.as_ref()).map(|(at, chain)| overlay_quad(&self.space, at, chain));
        let demo_quad = demo.zip(self.demo_chain.as_ref()).map(|(at, chain)| overlay_quad(&self.space, at, chain));
        let after: Vec<&xr::CompositionLayerBase<'_, xr::Vulkan>> =
            chat_quads.iter().chain(&keyboard_quad).chain(&demo_quad).map(|q| &**q).collect();
        if !ready && panel {
            let before: Vec<&xr::CompositionLayerBase<'_, xr::Vulkan>> =
                camera_quad.iter().chain(icon_quad.iter()).map(|q| &**q).collect();
            return end_panel(
                &mut self.stream,
                &self.space,
                self.screen.as_mut().expect("prepared"),
                &mut self.piece_chains,
                &mut self.lights[0],
                &mut self.wheel_chains,
                &mut self.handle_chain,
                self.held.as_ref().expect("prepared"),
                device,
                queue,
                open.time,
                &before,
                &after,
            );
        }
        if !ready {
            static SAID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            if SAID.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 900 == 0 {
                log::info!(
                    "Horizon VR: eyes not ready (drawn {:?}, kept {:?}, wanted {:?})",
                    self.eye_ready,
                    self.eye_held
                        .each_ref()
                        .map(|h| h.as_ref().map(|h| [h.width(), h.height()])),
                    open.sizes
                );
            }
            return self
                .stream
                .end(open.time, xr::EnvironmentBlendMode::OPAQUE, &[])
                .map_err(|e| e.to_string());
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut indices = [0u32; 2];
        for k in 0..2 {
            let held = self.eye_held[k].as_ref().expect("checked");
            let size = [held.width(), held.height()];
            if self.eye_chains[k]
                .as_ref()
                .is_none_or(|c| c.size != size || c.format != held.format())
            {
                self.eye_chains[k] = Some(self.make_screen(device, size, held.format())?);
            }
            let chain = self.eye_chains[k].as_mut().expect("made above");
            indices[k] = chain.swapchain.acquire_image().map_err(|e| e.to_string())?;
            chain
                .swapchain
                .wait_image(xr::Duration::INFINITE)
                .map_err(|e| e.to_string())?;
            encoder.copy_texture_to_texture(
                held.as_image_copy(),
                chain.images[indices[k] as usize].as_image_copy(),
                held.size(),
            );
        }
        queue.submit([encoder.finish()]);
        for chain in self.eye_chains.iter_mut().flatten() {
            chain.swapchain.release_image().map_err(|e| e.to_string())?;
        }
        let [left, right] = [0, 1].map(|k| {
            let chain = self.eye_chains[k].as_ref().expect("made above");
            xr::CompositionLayerProjectionView::new()
                .pose(open.poses[k])
                .fov(open.fovs[k])
                .sub_image(
                    xr::SwapchainSubImage::new()
                        .swapchain(&chain.swapchain)
                        .image_rect(xr::Rect2Di {
                            offset: xr::Offset2Di { x: 0, y: 0 },
                            extent: xr::Extent2Di {
                                width: open.sizes[k][0] as i32,
                                height: open.sizes[k][1] as i32,
                            },
                        }),
                )
        });
        let views = [left, right];
        let layer = xr::CompositionLayerProjection::new()
            .space(&self.space)
            .views(&views);
        let mut before: Vec<&xr::CompositionLayerBase<'_, xr::Vulkan>> = vec![&layer];
        before.extend(camera_quad.iter().chain(icon_quad.iter()).map(|q| &**q));
        if panel {
            return end_panel(
                &mut self.stream,
                &self.space,
                self.screen.as_mut().expect("prepared"),
                &mut self.piece_chains,
                &mut self.lights[0],
                &mut self.wheel_chains,
                &mut self.handle_chain,
                self.held.as_ref().expect("prepared"),
                device,
                queue,
                open.time,
                &before,
                &after,
            );
        }
        before.extend(&after);
        self.stream
            .end(open.time, xr::EnvironmentBlendMode::OPAQUE, &before)
            .map_err(|e| e.to_string())
    }
}

/// The Quest controllers as a gamepad, for Horizon's controller support (`docs/controllers.md`):
/// sticks -1..1 with up positive, triggers 0..1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pad {
    pub left: [f32; 2],
    pub right: [f32; 2],
    pub triggers: [f32; 2],
    /// A, B, X, Y as a pad's South, East, West, North.
    pub south: bool,
    pub east: bool,
    pub west: bool,
    pub north: bool,
    /// The grips, as the bumpers (hotbar left/right).
    pub left_bumper: bool,
    pub right_bumper: bool,
    /// The left controller's menu button, as Start (pause).
    pub start: bool,
    pub left_stick: bool,
    pub right_stick: bool,
}

static PAD: Mutex<Option<Pad>> = Mutex::new(None);
/// Visor's `rotate` action's x this frame (`GameActionRotate`), for the snap turn.
static VISOR_TURN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The pad made from Visor's actions (main hand first, as after the hand swap): the mouse
/// actions as the triggers (left click) and A / X (right click), `jump` as B, `menu` as Start,
/// `shift` as the right stick's click, `sprint` as the left's, the hotbars as the grips,
/// `movement` and `rotate` (or, over a menu, the scroll) as the sticks.
fn visor_pad(a: &visor_input::Acts) -> Pad {
    let scroll = a.scroll[cursor_hand()];
    let f = |b: bool| if b { 1.0 } else { 0.0 };
    Pad {
        left: a.movement,
        right: if a.game { a.rotate } else { scroll },
        triggers: [f(a.mouse_left[1]), f(a.mouse_left[0])],
        south: a.mouse_right[0],
        east: a.jump,
        west: a.mouse_right[1],
        north: false,
        left_bumper: a.hotbar[1],
        right_bumper: a.hotbar[0],
        start: a.menu,
        left_stick: a.sprint,
        right_stick: a.shift,
    }
}
static HOLD_Y: Mutex<HoldY> = Mutex::new(HoldY { since: None, tap_until: None });

/// Y: a tap is North (the inventory), a hold is Start (pause), since the runtime can take the
/// left menu button (SteamVR's dashboard on a Quest).
struct HoldY {
    since: Option<std::time::Instant>,
    /// A tap shows as North until then, long enough for the game to see the press.
    tap_until: Option<std::time::Instant>,
}

impl HoldY {
    const HOLD: std::time::Duration = std::time::Duration::from_millis(500);
    const TAP: std::time::Duration = std::time::Duration::from_millis(100);

    /// This frame's (North, Start) from whether Y is down.
    fn step(&mut self, down: bool, now: std::time::Instant) -> (bool, bool) {
        if down {
            let since = *self.since.get_or_insert(now);
            return (false, now - since >= Self::HOLD);
        }
        if let Some(since) = self.since.take()
            && now - since < Self::HOLD
        {
            self.tap_until = Some(now + Self::TAP);
        }
        (self.tap_until.is_some_and(|t| now < t), false)
    }
}

#[cfg(test)]
mod hold_y_tests {
    use super::HoldY;
    use std::time::{Duration, Instant};

    #[test]
    fn a_tap_is_north_and_a_hold_is_start() {
        let t = Instant::now();
        let ms = |n| t + Duration::from_millis(n);
        let mut y = HoldY { since: None, tap_until: None };
        // Tap: nothing while down, North for a moment after the release.
        assert_eq!(y.step(true, ms(0)), (false, false));
        assert_eq!(y.step(false, ms(200)), (true, false));
        assert_eq!(y.step(false, ms(250)), (true, false));
        assert_eq!(y.step(false, ms(400)), (false, false));
        // Hold: Start from half a second while down, no North after.
        assert_eq!(y.step(true, ms(1000)), (false, false));
        assert_eq!(y.step(true, ms(1600)), (false, true));
        assert_eq!(y.step(false, ms(1700)), (false, false));
    }
}

/// The controllers as they were at the last frame, while VR runs with the headset on.
pub fn pad() -> Option<Pad> {
    *PAD.lock().unwrap_or_else(|e| e.into_inner())
}

struct Input {
    set: xr::ActionSet,
    walk: xr::Action<xr::Vector2f>,
    turn: xr::Action<xr::Vector2f>,
    triggers: [xr::Action<f32>; 2],
    grips: [xr::Action<f32>; 2],
    /// A, B, X, Y, menu, left stick click, right stick click.
    buttons: [xr::Action<bool>; 7],
    /// The hands' grips (left, right) and the right hand's pointing ray, as spaces.
    grip_spaces: [xr::Space; 2],
    aim_spaces: [xr::Space; 2],
    _poses: [xr::Action<xr::Posef>; 4],
    /// Vibration for the main (right) and offhand (left) controllers.
    haptics: [xr::Action<xr::Haptic>; 2],
    /// AtumVR's raw inputs for Visor's bindings: per profile, per input (`visor_input::PROFILES`).
    visor: Vec<Vec<RawAction>>,
    /// Each input's last reading: a value button's hysteresis, and what changed.
    visor_last: Vec<Vec<(bool, [f32; 2])>>,
    /// The controllers' profile (`XRProfileManager.getActiveProfile`), read again after
    /// `InteractionProfileChanged`.
    profile: Option<usize>,
    profile_dirty: bool,
}

/// One AtumVR input as an OpenXR action.
enum RawAction {
    Bool(xr::Action<bool>),
    Float(xr::Action<f32>),
    Vec2(xr::Action<xr::Vector2f>),
}

impl Input {
    fn new(instance: &xr::Instance, session: &xr::Session<xr::Vulkan>) -> Result<Self, String> {
        let e = |e: xr::sys::Result| e.to_string();
        let set = instance
            .create_action_set("gameplay", "Gameplay", 0)
            .map_err(e)?;
        let walk = set.create_action("walk", "Walk", &[]).map_err(e)?;
        let turn = set.create_action("turn", "Turn", &[]).map_err(e)?;
        let triggers = [
            set.create_action("use", "Use / place", &[]).map_err(e)?,
            set.create_action("attack", "Attack / break", &[])
                .map_err(e)?,
        ];
        let grips = [
            set.create_action("hotbar_left", "Hotbar left", &[])
                .map_err(e)?,
            set.create_action("hotbar_right", "Hotbar right", &[])
                .map_err(e)?,
        ];
        let buttons = [
            set.create_action("jump", "Jump", &[]).map_err(e)?,
            set.create_action("b", "B", &[]).map_err(e)?,
            set.create_action("x", "X", &[]).map_err(e)?,
            set.create_action("inventory", "Inventory", &[])
                .map_err(e)?,
            set.create_action("pause", "Pause", &[]).map_err(e)?,
            set.create_action("sprint", "Sprint", &[]).map_err(e)?,
            set.create_action("sneak", "Sneak", &[]).map_err(e)?,
        ];
        let poses = [
            set.create_action("left_hand", "Left hand", &[])
                .map_err(e)?,
            set.create_action("right_hand", "Right hand", &[])
                .map_err(e)?,
            set.create_action("aim", "Aim", &[]).map_err(e)?,
            set.create_action("left_aim", "Left aim", &[]).map_err(e)?,
        ];
        let haptics = [
            set.create_action("haptic_main", "Main hand vibration", &[])
                .map_err(e)?,
            set.create_action("haptic_off", "Offhand vibration", &[])
                .map_err(e)?,
        ];
        let path = |p: &str| instance.string_to_path(p).map_err(e);
        let profile = path("/interaction_profiles/oculus/touch_controller")?;
        let mut bindings = vec![
            xr::Binding::new(&walk, path("/user/hand/left/input/thumbstick")?),
            xr::Binding::new(&turn, path("/user/hand/right/input/thumbstick")?),
            xr::Binding::new(&triggers[0], path("/user/hand/left/input/trigger/value")?),
            xr::Binding::new(&triggers[1], path("/user/hand/right/input/trigger/value")?),
            xr::Binding::new(&grips[0], path("/user/hand/left/input/squeeze/value")?),
            xr::Binding::new(&grips[1], path("/user/hand/right/input/squeeze/value")?),
            xr::Binding::new(&poses[0], path("/user/hand/left/input/grip/pose")?),
            xr::Binding::new(&poses[1], path("/user/hand/right/input/grip/pose")?),
            xr::Binding::new(&poses[2], path("/user/hand/right/input/aim/pose")?),
            xr::Binding::new(&poses[3], path("/user/hand/left/input/aim/pose")?),
            xr::Binding::new(&haptics[0], path("/user/hand/right/output/haptic")?),
            xr::Binding::new(&haptics[1], path("/user/hand/left/output/haptic")?),
        ];
        for (action, p) in buttons.iter().zip([
            "/user/hand/right/input/a/click",
            "/user/hand/right/input/b/click",
            "/user/hand/left/input/x/click",
            "/user/hand/left/input/y/click",
            "/user/hand/left/input/menu/click",
            "/user/hand/left/input/thumbstick/click",
            "/user/hand/right/input/thumbstick/click",
        ]) {
            bindings.push(xr::Binding::new(action, path(p)?));
        }
        // AtumVR's profiles' raw inputs (`XRInteractionProfile`), each its own action, with the
        // hands' poses and vibration and the gameplay sticks, triggers and grips on the profiles
        // besides Touch.
        let mut visor = Vec::new();
        for (k, p) in visor_input::PROFILES.iter().enumerate() {
            let mut row = Vec::new();
            for input in p.inputs {
                let name = format!("v{k}_{}", input.id.replace('.', "_"));
                let label = format!("{} {}", p.name, input.id);
                row.push(match input.kind {
                    visor_input::Kind::Bool => RawAction::Bool(set.create_action(&name, &label, &[]).map_err(e)?),
                    visor_input::Kind::Float(..) => RawAction::Float(set.create_action(&name, &label, &[]).map_err(e)?),
                    visor_input::Kind::Vec2 => RawAction::Vec2(set.create_action(&name, &label, &[]).map_err(e)?),
                });
            }
            visor.push(row);
        }
        let raw_bindings = |k: usize| -> Result<Vec<xr::Binding<'_>>, String> {
            let p = &visor_input::PROFILES[k];
            let mut out = Vec::new();
            for (input, action) in p.inputs.iter().zip(&visor[k]) {
                let at = path(input.path)?;
                out.push(match action {
                    RawAction::Bool(a) => xr::Binding::new(a, at),
                    RawAction::Float(a) => xr::Binding::new(a, at),
                    RawAction::Vec2(a) => xr::Binding::new(a, at),
                });
            }
            Ok(out)
        };
        let touch = visor_input::profile_index("OCULUS_TOUCH").expect("in the table");
        let mut all = bindings.clone();
        all.extend(raw_bindings(touch)?);
        if let Err(err) = instance.suggest_interaction_profile_bindings(profile, &all) {
            log::warn!("Horizon VR: Visor's Touch inputs refused ({err}), Touch bindings only");
            instance
                .suggest_interaction_profile_bindings(profile, &bindings)
                .map_err(|e| format!("Touch controller bindings: {e}"))?;
        }
        for (k, p) in visor_input::PROFILES.iter().enumerate() {
            if k == touch {
                continue;
            }
            let has = |id: &str| p.inputs.iter().find(|i| i.id == id).map(|i| i.path);
            let mut b = raw_bindings(k)?;
            b.push(xr::Binding::new(&poses[0], path("/user/hand/left/input/grip/pose")?));
            b.push(xr::Binding::new(&poses[1], path("/user/hand/right/input/grip/pose")?));
            b.push(xr::Binding::new(&poses[2], path("/user/hand/right/input/aim/pose")?));
            b.push(xr::Binding::new(&poses[3], path("/user/hand/left/input/aim/pose")?));
            b.push(xr::Binding::new(&haptics[0], path("/user/hand/right/output/haptic")?));
            b.push(xr::Binding::new(&haptics[1], path("/user/hand/left/output/haptic")?));
            for (side, i) in [("left", 0), ("right", 1)] {
                let stick = has(&format!("vec2.thumbstick.{side}")).or_else(|| has(&format!("vec2.trackpad.{side}")));
                if let Some(at) = stick {
                    b.push(xr::Binding::new(if i == 0 { &walk } else { &turn }, path(at)?));
                }
                if let Some(at) = has(&format!("button.trigger.{side}")) {
                    b.push(xr::Binding::new(&triggers[i], path(at)?));
                }
                if let Some(at) = has(&format!("button.grip.{side}")) {
                    b.push(xr::Binding::new(&grips[i], path(at)?));
                }
            }
            match path(p.path).and_then(|pp| instance.suggest_interaction_profile_bindings(pp, &b).map_err(|e| e.to_string())) {
                Ok(()) => log::info!("Horizon VR: {} bindings suggested", p.name),
                Err(err) => log::info!("Horizon VR: no {} bindings ({err})", p.name),
            }
        }
        let visor_last = visor.iter().map(|r| vec![(false, [0.0; 2]); r.len()]).collect();
        let space = |a: &xr::Action<xr::Posef>| {
            a.create_space(session, xr::Path::NULL, xr::Posef::IDENTITY)
                .map_err(e)
        };
        let grip_spaces = [space(&poses[0])?, space(&poses[1])?];
        let aim_spaces = [space(&poses[3])?, space(&poses[2])?];
        log::info!("Horizon VR: controllers ready (Touch bindings)");
        Ok(Self {
            grip_spaces,
            aim_spaces,
            haptics,
            _poses: poses,
            set,
            walk,
            turn,
            triggers,
            grips,
            buttons,
            visor,
            visor_last,
            profile: None,
            profile_dirty: true,
        })
    }

    /// `XRProfileManager`: the profile the runtime gave the hands (the right, else the left).
    fn current_profile(&self, instance: &xr::Instance, session: &xr::Session<xr::Vulkan>) -> Option<usize> {
        ["/user/hand/right", "/user/hand/left"].iter().find_map(|hand| {
            let hand = instance.string_to_path(hand).ok()?;
            let p = session.current_interaction_profile(hand).ok()?;
            if p == xr::Path::NULL {
                return None;
            }
            let name = instance.path_to_string(p).ok()?;
            visor_input::PROFILES.iter().position(|q| q.path == name)
        })
    }

    /// The current profile's raw inputs this frame (`VRActionDataButton` / `VRActionDataVec2`).
    fn visor_raw(&mut self, session: &xr::Session<xr::Vulkan>) -> Option<visor_input::Raw> {
        let k = self.profile?;
        let inputs = visor_input::PROFILES[k].inputs;
        let mut raw = visor_input::Raw { profile: k, buttons: Vec::new(), vec2s: Vec::new() };
        for ((input, action), last) in inputs.iter().zip(&self.visor[k]).zip(self.visor_last[k].iter_mut()) {
            let (button, vec2) = match (action, input.kind) {
                (RawAction::Bool(a), _) => {
                    let s = a.state(session, xr::Path::NULL).ok();
                    let pressed = s.is_some_and(|s| s.current_state);
                    let b = visor_input::Button { active: s.is_some_and(|s| s.is_active), pressed, changed: pressed != last.0 };
                    last.0 = pressed;
                    (Some(b), None)
                }
                (RawAction::Float(a), visor_input::Kind::Float(on, off)) => {
                    let s = a.state(session, xr::Path::NULL).ok();
                    let v = s.map_or(0.0, |s| s.current_state);
                    // AtumVR's `FloatButtonMultiAction`: pressed past `on`, let go under `off`.
                    let pressed = if last.0 { v > off } else { v >= on };
                    let b = visor_input::Button { active: s.is_some_and(|s| s.is_active), pressed, changed: pressed != last.0 };
                    last.0 = pressed;
                    (Some(b), None)
                }
                (RawAction::Vec2(a), _) => {
                    let s = a.state(session, xr::Path::NULL).ok();
                    let v = s.map_or([0.0; 2], |s| [s.current_state.x, s.current_state.y]);
                    let d = visor_input::Vec2 { active: s.is_some_and(|s| s.is_active), value: v, changed: v != last.1 };
                    last.1 = v;
                    (None, Some(d))
                }
                _ => (None, None),
            };
            raw.buttons.push(button);
            raw.vec2s.push(vec2);
        }
        Some(raw)
    }
}

impl Running {
    /// Reads the controllers into [`pad`]; none while the headset isn't focused on the game.
    fn read_controllers(&mut self, synced: bool) {
        // Visor's bindings: the current profile's raw inputs through the active action set.
        let visor_pad = visor_hud().then(|| {
            let raw = match self.input.as_mut().filter(|_| synced) {
                Some(input) => {
                    if input.profile_dirty
                        && let Some(k) = input.current_profile(&self.instance, &self.session)
                    {
                        input.profile = Some(k);
                        input.profile_dirty = false;
                    }
                    input.visor_raw(&self.session)
                }
                None => None,
            };
            // shortcut: "has a player" is taken as true (with no world a screen is always open, so the
            // menu set runs); pass the client's player state if a screenless no-world view appears.
            let acts = visor_input::step(raw.as_ref(), gui_open(), true, reversed());
            VISOR_TURN.store(
                if acts.game { acts.rotate[0] } else { 0.0 }.to_bits(),
                std::sync::atomic::Ordering::Relaxed,
            );
            raw.map(|_| visor_pad(&acts))
        });
        let pad = self
            .input
            .as_ref()
            .filter(|_| synced)
            .map(|input| {
                let session = &self.session;
                let v2 = |a: &xr::Action<xr::Vector2f>| {
                    a.state(session, xr::Path::NULL)
                        .map(|s| [s.current_state.x, s.current_state.y])
                        .unwrap_or_default()
                };
                let f = |a: &xr::Action<f32>| {
                    a.state(session, xr::Path::NULL)
                        .map(|s| s.current_state)
                        .unwrap_or_default()
                };
                let b = |k: usize| {
                    input.buttons[k]
                        .state(session, xr::Path::NULL)
                        .is_ok_and(|s| s.current_state)
                };
                // SteamVR on a Quest keeps the left menu button for its own menu: holding Y pauses.
                let y = HOLD_Y
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .step(b(3), std::time::Instant::now());
                // Visor's `ActionMenu` (Y, right-handed): a press opens its menu, no inventory.
                let y = if visor_hud() { (false, b(3)) } else { y };
                Pad {
                    left: v2(&input.walk),
                    // The right stick snap-turns the body (`Running::snap_turn`), the right hand aims.
                    right: v2(&input.turn),
                    triggers: [f(&input.triggers[0]), f(&input.triggers[1])],
                    south: b(0),
                    east: b(1),
                    west: b(2),
                    north: y.0,
                    left_bumper: f(&input.grips[0]) > 0.6,
                    right_bumper: f(&input.grips[1]) > 0.6,
                    start: b(4) || y.1,
                    left_stick: b(5),
                    right_stick: b(6),
                }
            });
        if pad.is_none() {
            // Unfocused: forget a held Y, or coming back would pause at once.
            *HOLD_Y.lock().unwrap_or_else(|e| e.into_inner()) = HoldY { since: None, tap_until: None };
        }
        // `reverseHands`: the left controller is the main one; every binding moves with its hand.
        // Visor's bindings have their own left-handed layout.
        let pad = pad.map(|p| {
            if let Some(v) = visor_pad {
                return v.unwrap_or(p);
            }
            if !reversed() {
                return p;
            }
            Pad {
                left: p.right,
                right: p.left,
                triggers: [p.triggers[1], p.triggers[0]],
                south: p.west,
                east: p.north,
                west: p.south,
                north: p.east,
                left_bumper: p.right_bumper,
                right_bumper: p.left_bumper,
                start: p.start,
                left_stick: p.right_stick,
                right_stick: p.left_stick,
            }
        });
        *PAD.lock().unwrap_or_else(|e| e.into_inner()) = pad;
        let pulses = std::mem::take(&mut *HAPTICS.lock().unwrap_or_else(|e| e.into_inner()));
        if let Some(input) = self.input.as_ref().filter(|_| self.focused) {
            for (c, micros, strength) in pulses {
                let vibration = xr::HapticVibration::new()
                    .amplitude(strength)
                    .frequency(xr::FREQUENCY_UNSPECIFIED)
                    .duration(xr::Duration::from_nanos(i64::from(micros) * 1000));
                let c = if reversed() { 1 - c.min(1) } else { c.min(1) };
                let _ = input.haptics[c].apply_feedback(
                    &self.session,
                    xr::Path::NULL,
                    &vibration,
                );
            }
        }
    }
}

impl Running {
    /// The headset, eyes and controllers at the frame's display time, published as [`poses`].
    fn locate_devices(&mut self, time: xr::Time) {
        let tracked = |l: xr::SpaceLocation| {
            l.location_flags
                .contains(
                    xr::SpaceLocationFlags::POSITION_VALID
                        | xr::SpaceLocationFlags::ORIENTATION_VALID,
                )
                .then_some(Pose::from_xr(l.pose))
        };
        if let Ok(l) = self.view_space.locate(&self.space, time)
            && let Some(hmd) = tracked(l)
        {
            self.hmd = hmd;
        }
        let eyes = self
            .session
            .locate_views(xr::ViewConfigurationType::PRIMARY_STEREO, time, &self.space)
            .ok()
            .filter(|(_, v)| v.len() >= 2)
            .map(|(_, v)| [Pose::from_xr(v[0].pose), Pose::from_xr(v[1].pose)])
            .unwrap_or([self.hmd; 2]);
        let (aim, grip, turn) = match self.input.as_ref() {
            Some(input) => {
                let at = |space: &xr::Space| space.locate(&self.space, time).ok().and_then(tracked);
                let turn = if self.focused && visor_hud() {
                    f32::from_bits(VISOR_TURN.load(std::sync::atomic::Ordering::Relaxed))
                } else if self.focused {
                    (if reversed() { &input.walk } else { &input.turn })
                        .state(&self.session, xr::Path::NULL)
                        .map_or(0.0, |s| s.current_state.x)
                } else {
                    0.0
                };
                // Vivecraft's order: main (right, or left with `reverseHands`) hand first.
                let [m, o] = if reversed() { [0, 1] } else { [1, 0] };
                (
                    [at(&input.aim_spaces[m]), at(&input.aim_spaces[o])],
                    [at(&input.grip_spaces[m]), at(&input.grip_spaces[o])],
                    turn,
                )
            }
            None => ([None; 2], [None; 2], 0.0),
        };
        self.hands = grip;
        let poses = Poses {
            hmd: self.hmd,
            eyes,
            aim,
            grip,
            turn,
        };
        *POSES.lock().unwrap_or_else(|e| e.into_inner()) = self.focused.then_some(poses);
    }

    /// Draws a block for each tracked hand into an eye's picture.
    #[allow(clippy::too_many_arguments)]
    fn draw_hands(
        &mut self,
        eye: usize,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        color: &wgpu::Texture,
        depth: &wgpu::TextureView,
        view_proj: glam::Mat4,
    ) {
        if self.hands.iter().all(Option::is_none) {
            return;
        }
        let format = color.format();
        if self.hand_draw.as_ref().is_none_or(|d| d.format != format) {
            self.hand_draw = Some(HandDraw::new(device, format));
        }
        let draw = self.hand_draw.as_ref().expect("made above");
        let room = self.room;
        let camera = self.eye_cameras[eye];
        let mut slots = Vec::new();
        for (k, hand) in self.hands.iter().enumerate() {
            let Some(pose) = hand else {
                continue;
            };
            let at = room.to_world(pose.translation());
            // The hand relative to this eye's camera, as `view_proj` takes the world.
            let offset = glam::Vec3::new(
                (at[0] - camera[0]) as f32,
                (at[1] - camera[1]) as f32,
                (at[2] - camera[2]) as f32,
            );
            // A fist about the grip: 8 cm wide, 9 cm tall, 14 cm long, centred a little ahead.
            let model =
                glam::Mat4::from_rotation_translation(room.turn() * pose.rotation(), offset)
                    * glam::Mat4::from_scale(glam::Vec3::splat(room.scale))
                    * glam::Mat4::from_translation(glam::Vec3::new(0.0, -0.01, 0.02))
                    * glam::Mat4::from_scale(glam::Vec3::new(0.08, 0.09, 0.14));
            let slot = eye * 2 + k;
            let uniform = HandUniform {
                mvp: (view_proj * model).to_cols_array(),
                color: [0.78, 0.6, 0.45, 1.0],
            };
            queue.write_buffer(&draw.uniforms, (slot * HAND_SLOT) as u64, &uniform.bytes());
            slots.push(slot);
        }
        let view = color.create_view(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Horizon VR hands"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&draw.pipeline);
        pass.set_vertex_buffer(0, draw.cube.slice(..));
        for slot in slots {
            pass.set_bind_group(0, &draw.bind_group, &[(slot * HAND_SLOT) as u32]);
            pass.draw(0..36, 0..1);
        }
    }
}

/// One hand's draw: its transform and colour, at a 256-byte slot (eye * 2 + hand).
const HAND_SLOT: usize = 256;

struct HandUniform {
    mvp: [f32; 16],
    color: [f32; 4],
}

impl HandUniform {
    fn bytes(&self) -> Vec<u8> {
        self.mvp
            .iter()
            .chain(&self.color)
            .flat_map(|f| f.to_le_bytes())
            .collect()
    }
}

/// The hands' pipeline: unit cubes, shaded by face, depth-tested against the eye's world.
struct HandDraw {
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    cube: wgpu::Buffer,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

const HAND_SHADER: &str = r"
struct Hand { mvp: mat4x4<f32>, color: vec4<f32> };
@group(0) @binding(0) var<uniform> hand: Hand;
struct Out { @builtin(position) pos: vec4<f32>, @location(0) shade: f32 };
@vertex fn vs(@location(0) pos: vec3<f32>, @location(1) shade: f32) -> Out {
    var out: Out;
    out.pos = hand.mvp * vec4<f32>(pos, 1.0);
    out.shade = shade;
    return out;
}
@fragment fn fs(in: Out) -> @location(0) vec4<f32> {
    return vec4<f32>(hand.color.rgb * in.shade, 1.0);
}
";

impl HandDraw {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Horizon VR hands"),
            source: wgpu::ShaderSource::Wgsl(HAND_SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Horizon VR hands"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Horizon VR hands"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Horizon VR hands"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 16,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32],
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            // Horizon's depth is reversed: nearer is greater.
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let cube = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Horizon VR hand cube"),
            size: (36 * 16) as u64,
            usage: wgpu::BufferUsages::VERTEX,
            mapped_at_creation: true,
        });
        cube.slice(..)
            .get_mapped_range_mut()
            .expect("mapped at creation")
            .copy_from_slice(&cube_vertices());
        cube.unmap();
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Horizon VR hands"),
            size: (4 * HAND_SLOT) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Horizon VR hands"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &uniforms,
                    offset: 0,
                    size: std::num::NonZeroU64::new(80),
                }),
            }],
        });
        Self {
            format,
            pipeline,
            cube,
            uniforms,
            bind_group,
        }
    }
}

/// A cube from -0.5 to 0.5, both windings drawn (no culling): position and a shade per face.
fn cube_vertices() -> Vec<u8> {
    let faces: [([f32; 3], [f32; 3], [f32; 3], f32); 6] = [
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], 0.8),
        ([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], 0.8),
        ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 1.0),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.5),
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 0.65),
        ([0.0, 0.0, -1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 0.65),
    ];
    let mut out = Vec::new();
    for (n, u, v, shade) in faces {
        let corner =
            |a: f32, b: f32| [0, 1, 2].map(|i| 0.5 * n[i] + 0.5 * a * u[i] + 0.5 * b * v[i]);
        for (a, b) in [
            (-1.0, -1.0),
            (1.0, -1.0),
            (1.0, 1.0),
            (-1.0, -1.0),
            (1.0, 1.0),
            (-1.0, 1.0),
        ] {
            for f in corner(a, b).iter().chain(std::iter::once(&shade)) {
                out.extend_from_slice(&f.to_le_bytes());
            }
        }
    }
    out
}

static HAPTICS: Mutex<Vec<(usize, u32, f32)>> = Mutex::new(Vec::new());

/// `MCVR.triggerHapticPulse(controller, durationMicros)`: 0 the main hand, 1 the offhand.
pub fn haptic(controller: usize, micros: u32) {
    let mut queue = HAPTICS.lock().unwrap_or_else(|e| e.into_inner());
    if queue.len() < 16 {
        queue.push((controller, micros.max(2000), 1.0));
    }
}

/// The room as this frame draws it (eased between ticks), for placing things at the hands.
pub fn render_room() -> Option<Room> {
    ROOM.lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(RoomState::now)
}

/// Vivecraft's `GuiHandler`: menus on a panel in the room, pointed at with the main controller.
struct Gui {
    open: bool,
    /// The panel's centre and turn in the room, placed in front of the head as a menu opens.
    panel: Option<(glam::Vec3, glam::Quat)>,
    /// Where the main controller's ray meets the panel, 0..1 across and down.
    pointer: Option<[f32; 2]>,
    /// The game is in a world with no menu: the HUD shows on the offhand's wrist.
    hud: bool,
    /// The panel's size (meters) when placed.
    size: [f32; 2],
    /// `VROverlayGameScreen.overlayScale`: the panel's width times this, in a world.
    scale: f32,
    /// Where the main laser meets the panel's plane, unclamped (u, v as `pointer`).
    raw: Option<[f32; 2]>,
    /// A drag or resize by the drag bar or resize handle in progress, and last frame's trigger.
    drag: Option<overlay_drag::Drag>,
    resize: Option<overlay_drag::Resize>,
    trigger: bool,
    place: PanelPlace,
    /// The panel was last placed for the main menu or the end credits, at their scale.
    in_menu_room: bool,
}

impl Gui {
    /// `supportsDragging`: outside the menu room (`willBeInMenuRoom`).
    fn movable(&self) -> bool {
        self.open
            && IN_WORLD.load(std::sync::atomic::Ordering::Relaxed)
            && !matches!(self.place, PanelPlace::Win | PanelPlace::Loading)
    }

    /// Where a hand's laser meets the panel's plane (0..1 across and down on the panel), and how
    /// far; in Visor Mode facing it, within 5 m (`VRCursorHandlerImpl.getCursorResult`).
    fn cursor(&self, hand: usize) -> Option<([f32; 2], f32)> {
        let (centre, turn) = self.panel?;
        let aim = poses()?.aim[hand]?;
        let (from, dir) = (aim.translation(), aim.direction());
        if visor_hud() {
            let pose = overlay_drag::OverlayPose { pos: centre, rot: turn, scale: self.size[0] / overlay_drag::QUAD_SCALE };
            let aspect = self.size[1] / self.size[0];
            if !overlay_drag::is_facing_overlay(pose, aspect, from, dir) {
                return None;
            }
            return overlay_drag::cursor_hit(pose, aspect, [1.0, 1.0], from, dir).map(|(u, v, t)| ([u, v], t));
        }
        let normal = turn * glam::Vec3::Z;
        let denom = dir.dot(normal);
        if denom.abs() < 1e-5 {
            return None;
        }
        let t = (centre - from).dot(normal) / denom;
        if t < 0.0 {
            return None;
        }
        let local = turn.inverse() * (from + dir * t - centre);
        Some(([local.x / self.size[0] + 0.5, 0.5 - local.y / self.size[1]], t))
    }
}

fn on_panel([u, v]: [f32; 2]) -> bool {
    (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v)
}

/// The locomotion treadmill, detected the first time it is turned on (`setTreadmillEnabled`).
static TREADMILL: Mutex<Option<treadmill::Treadmill>> = Mutex::new(None);

/// Turns the treadmill on or off and reads it once; its sample while on.
pub fn treadmill_view(enabled: bool) -> Option<treadmill::TreadmillView> {
    let mut t = TREADMILL.lock().unwrap_or_else(|e| e.into_inner());
    if !enabled {
        if let Some(t) = t.as_mut() {
            t.set_enabled(false);
        }
        return None;
    }
    let t = t.get_or_insert_with(treadmill::Treadmill::new);
    t.set_enabled(true);
    t.poll();
    Some(t.view())
}

static GUI: Mutex<Gui> = Mutex::new(Gui {
    open: false,
    panel: None,
    pointer: None,
    hud: false,
    size: [0.0; 2],
    scale: 1.0,
    raw: None,
    drag: None,
    resize: None,
    trigger: false,
    place: PanelPlace::Screen,
    in_menu_room: false,
});

/// What the menu panel shows, for where it opens (`VROverlayGameScreen.orient`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PanelPlace {
    #[default]
    Screen,
    /// `ChatScreen`.
    Chat,
    /// `BookEditScreen`, `AbstractSignEditScreen`.
    Writing,
    /// `WinScreen`.
    Win,
    /// A level transition screen or loading overlay: no handles.
    Loading,
}

/// The HUD on the wrist this frame (`HUDLock.WRIST`, `HUD_POPUP`): its centre, rotation (in the
/// room, x right and y up across the picture) and size in meters.
pub fn wrist_hud() -> Option<(glam::Vec3, glam::Quat, [f32; 2])> {
    let g = GUI.lock().unwrap_or_else(|e| e.into_inner());
    (g.hud && !g.open && !HUD_HEAD.load(std::sync::atomic::Ordering::Relaxed) && !visor_hud())
        .then_some(g.panel.map(|(c, r)| (c, r, g.size)))
        .flatten()
}

/// `VRSettings.vrHudLockMode = WRIST`: the HUD panel's width on the wrist (meters).
const HUD_WIDTH: f32 = 0.4;
static MIRROR_MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// `displayMirrorMode`: 0 first person, 1 `THIRD_PERSON` (the handheld camera), 2
/// `MIXED_REALITY` (the camera, and beside it what is nearer to it than the player, on green),
/// 3 `OFF`, 4 `GUI`, 5 `CROPPED`, 6 `SINGLE`, 7 `DUAL`.
/// Visor's `render_scale`: pixels per eye against the runtime's recommended (1.0).
static RENDER_SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3F80_0000);
/// Visor's `mirror_eye`: 0 left, 1 right.
static MIRROR_EYE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn set_render_scale(scale: f32) {
    RENDER_SCALE.store(scale.clamp(0.5, 5.0).to_bits(), std::sync::atomic::Ordering::Relaxed);
}

pub fn set_mirror_eye(right: bool) {
    MIRROR_EYE.store(usize::from(right), std::sync::atomic::Ordering::Relaxed);
}

pub fn set_mirror_mode(mode: u8) {
    MIRROR_MODE.store(mode.min(7), std::sync::atomic::Ordering::Relaxed);
}

fn mirror_camera() -> bool {
    matches!(MIRROR_MODE.load(std::sync::atomic::Ordering::Relaxed), 1 | 2)
}

fn mirror_mixed() -> bool {
    MIRROR_MODE.load(std::sync::atomic::Ordering::Relaxed) == 2
}

/// `MIXED_REALITY`'s picture: the camera view left, its foreground keyed on green right.

/// Vivecraft's face effects in the eyes (`VREffectsHelper`: pumpkin, portal, freeze, low health,
/// fire): a colour over the eye's picture, `vignette` 1 keeps it to the edges.
static EYE_TINT: Mutex<Option<([f32; 4], f32)>> = Mutex::new(None);

/// The eyes' picture size and vertical field of view (degrees) this frame, for the screen
/// effects drawn over them ([`overlay_eyes`]).
pub fn eye_screen() -> Option<([u32; 2], f32)> {
    let lock = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    let open = lock.as_ref()?.open.as_ref()?;
    let f = open.fovs[0];
    Some((open.sizes[0], (f.angle_up - f.angle_down).to_degrees()))
}

/// Mods' screen effects and camera overlays (`block_screen_effect_draw`), drawn by the renderer
/// at [`eye_screen`]'s size after the eyes, onto both eyes this frame: `multiply` (vignette
/// blend, white is none) first, then `over` (premultiplied alpha).
pub fn overlay_eyes(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    encoder: &mut wgpu::CommandEncoder,
    over: &wgpu::Texture,
    multiply: &wgpu::Texture,
) {
    let mut lock = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    let Some(run) = lock.as_mut() else {
        return;
    };
    if HEAD_IN_BLOCK.load(std::sync::atomic::Ordering::Relaxed) || run.eye_ready != [true, true] {
        return;
    }
    let Some(format) = run.eye_held[0].as_ref().map(wgpu::Texture::format) else {
        return;
    };
    if run.eye_overlay.as_ref().is_none_or(|m| m.0.format != format) {
        let multiply_blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::Src,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        run.eye_overlay = Some((
            Mixed::new(device, format, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING)),
            Mixed::new(device, format, Some(multiply_blend)),
        ));
    }
    // Mode 3 reads no depth, but the layout binds one.
    let depth = run.overlay_depth.get_or_insert_with(|| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Horizon VR screen effects depth"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
    });
    let depth = depth.create_view(&Default::default());
    let (over_mix, multiply_mix) = run.eye_overlay.as_ref().expect("made above");
    for held in run.eye_held.iter().flatten() {
        multiply_mix.over(device, encoder, multiply, &depth, held);
        over_mix.over(device, encoder, over, &depth, held);
    }
    // The first-person mirror took the left eye before these; again, with them.
    run.mirror_eye(device, queue, encoder, &depth);
}

/// This frame's face effect (`None`: none).
pub fn set_eye_tint(tint: Option<([f32; 4], f32)>) {
    *EYE_TINT.lock().unwrap_or_else(|e| e.into_inner()) = tint;
}

/// Visor's `updateDesaturation`: where it goes, how far it is and when it last moved.
static DRAIN: Mutex<(bool, f32, Option<std::time::Instant>)> = Mutex::new((false, 0.0, None));

/// Drain the eyes' colours, or bring them back (Visor: while the window is fullscreen).
pub fn set_desaturation(on: bool) {
    DRAIN.lock().unwrap_or_else(|e| e.into_inner()).0 = on;
}

/// The colours drained at `now`: 0.6 s either way, eased.
fn desaturation(now: std::time::Instant) -> f32 {
    let mut d = DRAIN.lock().unwrap_or_else(|e| e.into_inner());
    let step = d.2.map_or(0.0, |last| now.duration_since(last).as_secs_f32().min(0.1)) / 0.6;
    d.1 = (d.1 + if d.0 { step } else { -step }).clamp(0.0, 1.0);
    d.2 = Some(now);
    d.1 * d.1 * (3.0 - 2.0 * d.1)
}

#[test]
fn vr_visor_colours_drain_in_six_tenths_of_a_second() {
    let start = std::time::Instant::now();
    let at = |ms| desaturation(start + std::time::Duration::from_millis(ms));
    set_desaturation(true);
    assert_eq!(at(0), 0.0);
    let half = (1..=3).map(|i| at(i * 100)).last().unwrap();
    assert!((half - 0.5).abs() < 1e-3, "{half}");
    let full = (4..=7).map(|i| at(i * 100)).last().unwrap();
    assert_eq!(full, 1.0);
    set_desaturation(false);
    assert_eq!((8..=15).map(|i| at(i * 100)).last().unwrap(), 0.0);
}

/// `applyDesaturation`, on the colours as they are stored (GL's are not sRGB textures).
const DRAIN_WGSL: &str = r#"
@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var<uniform> amount: vec4<f32>;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0);
}
@fragment fn fs(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let c = textureLoad(picture, vec2<i32>(at.xy), 0);
    let stored = select(c.rgb, pow(max(c.rgb, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2)), amount.y > 0.5);
    let luma = dot(stored, vec3<f32>(0.2126, 0.7152, 0.0722));
    let out = mix(stored, vec3<f32>(luma), amount.x);
    return vec4<f32>(select(out, pow(out, vec3<f32>(2.2)), amount.y > 0.5), c.a);
}
"#;

struct Drain {
    copy: wgpu::Texture,
    pipeline: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    uniform: wgpu::Buffer,
}

impl Drain {
    fn new(device: &wgpu::Device, eye: &wgpu::Texture) -> Self {
        let label = Some("Horizon VR drained colours");
        let copy = device.create_texture(&wgpu::TextureDescriptor {
            label,
            size: eye.size(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: eye.format(),
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label,
            source: wgpu::ShaderSource::Wgsl(DRAIN_WGSL.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label,
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(eye.format().into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label,
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&copy.create_view(&Default::default())),
                },
                wgpu::BindGroupEntry { binding: 1, resource: uniform.as_entire_binding() },
            ],
        });
        Self { copy, pipeline, group, uniform }
    }

    fn draw(&self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, eye: &wgpu::Texture, amount: f32) {
        let srgb = if eye.format().is_srgb() { 1.0f32 } else { 0.0 };
        let bytes: Vec<u8> = [amount, srgb, 0.0, 0.0].iter().flat_map(|f| f.to_le_bytes()).collect();
        queue.write_buffer(&self.uniform, 0, &bytes);
        encoder.copy_texture_to_texture(eye.as_image_copy(), self.copy.as_image_copy(), eye.size());
        let view = eye.create_view(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Horizon VR drained colours"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

const TINT_WGSL: &str = r#"
struct Tint { color: vec4<f32>, vignette: vec4<f32> };
@group(0) @binding(0) var<uniform> tint: Tint;
struct Out { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(@builtin(vertex_index) i: u32) -> Out {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: Out;
    o.pos = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    o.uv = p * 2.0 - 1.0;
    return o;
}
@fragment fn fs(o: Out) -> @location(0) vec4<f32> {
    // A negative vignette: multiply the picture by the colour (Visor's eye tints).
    if (tint.vignette.x < 0.0) {
        return vec4<f32>(tint.color.rgb, 1.0);
    }
    // 2: Visor's `vr_in_block_vignette`, the colour's alpha the proximity.
    if (tint.vignette.x > 1.5) {
        let near = tint.color.a;
        let radius = mix(1.2, -0.5, near);
        let soft = mix(0.15, 0.5, near);
        let dark = smoothstep(radius - soft, radius + soft, length(o.uv) * 0.5);
        return vec4<f32>(tint.color.rgb, max(dark, smoothstep(0.85, 1.0, near)));
    }
    let edge = smoothstep(0.35, 1.1, length(o.uv));
    let a = tint.color.a * mix(1.0, edge, tint.vignette.x);
    return vec4<f32>(tint.color.rgb, a);
}
"#;

struct Tint {
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    multiply: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    uniform: wgpu::Buffer,
}

impl Tint {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Horizon VR face effect"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Horizon VR face effect"),
            source: wgpu::ShaderSource::Wgsl(TINT_WGSL.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Horizon VR face effect"),
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let make = |blend: wgpu::BlendState| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Horizon VR face effect"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let pipeline = make(wgpu::BlendState::ALPHA_BLENDING);
        let keep = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let multiply = make(wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Dst, dst_factor: wgpu::BlendFactor::Zero, operation: wgpu::BlendOperation::Add },
            alpha: keep,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Horizon VR face effect"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Horizon VR face effect"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }],
        });
        Self { format, pipeline, multiply, group, uniform }
    }

    fn draw(&self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, target: &wgpu::Texture, tint: ([f32; 4], f32)) {
        let mut data = [0f32; 8];
        data[..4].copy_from_slice(&tint.0);
        data[4] = tint.1;
        let bytes: Vec<u8> = data.iter().flat_map(|f| f.to_le_bytes()).collect();
        queue.write_buffer(&self.uniform, 0, &bytes);
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Horizon VR face effect"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        pass.set_pipeline(if tint.1 < 0.0 { &self.multiply } else { &self.pipeline });
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// `renderOverlayQuad`'s lit path: an overlay's picture times the light at it.
fn light_picture(
    pass: &mut Option<Tint>,
    of: Lit,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    encoder: &mut wgpu::CommandEncoder,
    picture: &wgpu::Texture,
) {
    let Some(light) = overlay_light(of) else { return };
    if pass.as_ref().is_none_or(|p| p.format != picture.format()) {
        *pass = Some(Tint::new(device, picture.format()));
    }
    let [r, g, b] = light_factor(light, picture.format());
    pass.as_ref().expect("made above").draw(queue, encoder, picture, ([r, g, b, 1.0], -1.0));
}

/// Visor's mixed reality settings (`VRClientSettings.mixedReality*`), in Visor Mode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisorMixed {
    pub grid: bool,
    pub alpha_mask: bool,
    pub first_person: bool,
    /// RGB, 0..1.
    pub key_color: [f32; 3],
}

static VISOR_MIXED: Mutex<Option<VisorMixed>> = Mutex::new(None);

/// Visor Mode's mixed reality mirror (`None`: the Vivecraft one).
pub fn set_visor_mixed(settings: Option<VisorMixed>) {
    *VISOR_MIXED.lock().unwrap_or_else(|e| e.into_inner()) = settings;
}

fn visor_mixed() -> Option<VisorMixed> {
    *VISOR_MIXED.lock().unwrap_or_else(|e| e.into_inner())
}

/// `drawMirror`'s uniforms: the camera's clip space to the world around it, the head relative
/// to the camera, the plane's normal (the camera's direction, flat, reversed).
struct VisorMixUniforms {
    inverse_view_proj: glam::Mat4,
    head: glam::Vec3,
    normal: glam::Vec3,
    settings: VisorMixed,
}

/// `vr_mixed_reality.fsh` (VisorModStudio/Visor, MPL-2.0), for wgpu's reversed depth and
/// top-down texture rows.
const VISOR_MIX_WGSL: &str = r#"
@group(0) @binding(0) var color_tex: texture_2d<f32>;
@group(0) @binding(1) var depth_tex: texture_depth_2d;
struct U {
    inverse_view_proj: mat4x4<f32>,
    head: vec4<f32>,
    normal: vec4<f32>,
    key: vec4<f32>,
    // x: as a 2x2 grid, y: alpha mode
    flags: vec4<f32>,
}
@group(0) @binding(2) var<uniform> u: U;
struct O {
    @builtin(position) p: vec4<f32>,
    @location(0) uv: vec2<f32>,
}
@vertex fn vs(@builtin(vertex_index) v: u32) -> O {
    let uv = vec2<f32>(f32((v << 1u) & 2u), f32(v & 2u));
    var o: O;
    o.p = vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    o.uv = uv;
    return o;
}
fn texel(uv: vec2<f32>) -> vec2<i32> {
    return vec2<i32>(clamp(uv, vec2<f32>(0.0), vec2<f32>(0.9999)) * vec2<f32>(textureDimensions(color_tex)));
}
fn nudge_off_key_color(color: vec3<f32>) -> vec3<f32> {
    let eps = 0.004;
    let mask = f32(all(abs(color - u.key.rgb) <= vec3<f32>(eps)));
    let adjust = mix(vec3<f32>(-eps), vec3<f32>(eps), f32(all(u.key.rgb <= vec3<f32>(eps))));
    return color + mask * adjust;
}
// In front of the head's plane: nearer the camera than the player.
fn in_front(uv: vec2<f32>) -> bool {
    let depth = textureLoad(depth_tex, texel(uv), 0);
    if (depth <= 0.0) {
        return false;
    }
    let clip = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    let world = u.inverse_view_proj * clip;
    return dot(world.xyz / world.w - u.head.xyz, u.normal.xyz) >= 0.0;
}
@fragment fn fs(o: O) -> @location(0) vec4<f32> {
    let t = o.uv;
    var out = vec4<f32>(u.key.rgb, 1.0);
    let alpha_mode = u.flags.y > 0.5;
    if (u.flags.x > 0.5) {
        let s = fract(t * 2.0);
        if (t.x < 0.5 && t.y >= 0.5) {
            // bottom left: the full third person
            out = vec4<f32>(textureLoad(color_tex, texel(s), 0).rgb, 1.0);
        } else if (t.y < 0.5 && in_front(s)) {
            if (t.x < 0.5) {
                var c = textureLoad(color_tex, texel(s), 0).rgb;
                if (!alpha_mode) {
                    c = nudge_off_key_color(c);
                }
                out = vec4<f32>(c, 1.0);
            } else if (alpha_mode) {
                out = vec4<f32>(1.0);
            }
        }
    } else {
        let s = fract(t * vec2<f32>(2.0, 1.0));
        if (t.x >= 0.5) {
            out = vec4<f32>(textureLoad(color_tex, texel(s), 0).rgb, 1.0);
        } else if (in_front(s)) {
            out = vec4<f32>(nudge_off_key_color(textureLoad(color_tex, texel(s), 0).rgb), 1.0);
        }
    }
    return out;
}
"#;

struct VisorMix {
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    out: Option<wgpu::Texture>,
}

impl VisorMix {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let mixed = Mixed::new(device, format, None);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Horizon VR Visor mixed reality"),
            source: wgpu::ShaderSource::Wgsl(VISOR_MIX_WGSL.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Horizon VR Visor mixed reality"),
            bind_group_layouts: &[Some(&mixed.layout)],
            ..Default::default()
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Horizon VR Visor mixed reality"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Horizon VR Visor mixed reality"),
            size: 128,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self { format, pipeline, layout: mixed.layout, uniform, out: None }
    }

    /// The window's picture (`size`) from the camera's colour and depth.
    #[allow(clippy::too_many_arguments)]
    fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        color: &wgpu::Texture,
        depth: &wgpu::TextureView,
        size: [u32; 2],
        u: VisorMixUniforms,
    ) {
        if self.out.as_ref().is_none_or(|t| [t.width(), t.height()] != size) {
            self.out = Some(device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Horizon VR Visor mixed reality picture"),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            }));
        }
        let alpha = u.settings.grid && u.settings.alpha_mask;
        let key = if alpha { [0.0; 3] } else { u.settings.key_color };
        let mut floats = [0f32; 32];
        floats[..16].copy_from_slice(&u.inverse_view_proj.to_cols_array());
        floats[16..19].copy_from_slice(&u.head.to_array());
        floats[20..23].copy_from_slice(&u.normal.to_array());
        floats[24..27].copy_from_slice(&key);
        floats[28] = f32::from(u8::from(u.settings.grid));
        floats[29] = f32::from(u8::from(alpha));
        let bytes: Vec<u8> = floats.iter().flat_map(|f| f.to_le_bytes()).collect();
        queue.write_buffer(&self.uniform, 0, &bytes);
        let color_view = color.create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Horizon VR Visor mixed reality"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&color_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(depth) },
                wgpu::BindGroupEntry { binding: 2, resource: self.uniform.as_entire_binding() },
            ],
        });
        let view = self.out.as_ref().expect("made above").create_view(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Horizon VR Visor mixed reality"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

struct Mixed {
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    out: Option<wgpu::Texture>,
}

const MIXED_WGSL: &str = r#"
@group(0) @binding(0) var color_tex: texture_2d<f32>;
@group(0) @binding(1) var depth_tex: texture_depth_2d;
@group(0) @binding(2) var<uniform> u: vec4<f32>;
struct O {
    @builtin(position) p: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) mode: u32,
}
@vertex fn vs(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> O {
    let uv = vec2<f32>(f32((v << 1u) & 2u), f32(v & 2u));
    var o: O;
    o.p = vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    o.uv = uv;
    o.mode = i;
    return o;
}
@fragment fn fs(o: O) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(color_tex));
    let px = vec2<i32>(clamp(o.uv, vec2<f32>(0.0), vec2<f32>(0.9999)) * dims);
    if (o.mode == 2u) {
        // The first-person mirror: the eye's middle, cropped to the window.
        let uv = vec2<f32>(0.5) + (o.uv - vec2<f32>(0.5)) * u.yz;
        let q = vec2<i32>(clamp(uv, vec2<f32>(0.0), vec2<f32>(0.9999)) * dims);
        return vec4<f32>(textureLoad(color_tex, q, 0).rgb, 1.0);
    }
    let c = textureLoad(color_tex, px, 0);
    if (o.mode == 3u) {
        // The screen effects over an eye, as drawn (premultiplied).
        return c;
    }
    if (o.mode == 0u) {
        return vec4<f32>(c.rgb, 1.0);
    }
    // Reversed depth: bigger is nearer. Nearer than the player is the foreground.
    if (textureLoad(depth_tex, px, 0) > u.x) {
        return vec4<f32>(c.rgb, 1.0);
    }
    return vec4<f32>(0.0, 1.0, 0.0, 1.0);
}
"#;

impl Mixed {
    /// Lays `src` (premultiplied) over all of `target`.
    #[allow(clippy::too_many_arguments)]
    fn over(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
        depth: &wgpu::TextureView,
        target: &wgpu::Texture,
    ) {
        let src_view = src.create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Horizon VR screen effects"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&src_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(depth) },
                wgpu::BindGroupEntry { binding: 2, resource: self.uniform.as_entire_binding() },
            ],
        });
        let view = target.create_view(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Horizon VR screen effects"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 3..4);
    }

    fn new(device: &wgpu::Device, format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Horizon VR mixed reality"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Horizon VR mixed reality"),
            source: wgpu::ShaderSource::Wgsl(MIXED_WGSL.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Horizon VR mixed reality"),
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Horizon VR mixed reality"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Horizon VR mixed reality threshold"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self { format, pipeline, layout, uniform, out: None }
    }

    /// Draws the window's picture (`size`) from the camera's colour and depth; `threshold` is
    /// the player's depth in the camera.
    #[allow(clippy::too_many_arguments)]
    fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        color: &wgpu::Texture,
        depth: &wgpu::TextureView,
        threshold: f32,
        size: [u32; 2],
        crop: Option<[f32; 2]>,
    ) {
        if self.out.as_ref().is_none_or(|t| [t.width(), t.height()] != size) {
            self.out = Some(device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Horizon VR mixed reality picture"),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            }));
        }
        queue.write_buffer(&self.uniform, 0, &bytemuck_f32(&[threshold, crop.map_or(1.0, |c| c[0]), crop.map_or(1.0, |c| c[1]), 0.0]));
        let color_view = color.create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Horizon VR mixed reality"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&color_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(depth) },
                wgpu::BindGroupEntry { binding: 2, resource: self.uniform.as_entire_binding() },
            ],
        });
        let out = self.out.as_ref().expect("made above");
        let view = out.create_view(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Horizon VR mixed reality"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        if crop.is_some() {
            pass.draw(0..3, 2..3);
            return;
        }
        let half = size[0] / 2;
        pass.set_viewport(0.0, 0.0, half as f32, size[1] as f32, 0.0, 1.0);
        pass.draw(0..3, 0..1);
        pass.set_viewport(half as f32, 0.0, (size[0] - half) as f32, size[1] as f32, 0.0, 1.0);
        pass.draw(0..3, 1..2);
    }
}

fn bytemuck_f32(v: &[f32; 4]) -> [u8; 16] {
    let mut out = [0; 16];
    for (i, f) in v.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&f.to_le_bytes());
    }
    out
}

static REVERSE_HANDS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `reverseHands`: left-handed, the left controller is the main hand.
pub fn set_reverse_hands(on: bool) {
    REVERSE_HANDS.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn reversed() -> bool {
    REVERSE_HANDS.load(std::sync::atomic::Ordering::Relaxed)
}

/// `HUDLock.HEAD`: `hudDistance` ahead of the head, as wide as the menu panel.
const HUD_DISTANCE: f32 = 1.25;

static HUD_HEAD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `vrHudLockMode`: HEAD (true) or WRIST.
pub fn set_hud_head(head: bool) {
    HUD_HEAD.store(head, std::sync::atomic::Ordering::Relaxed);
}

/// Visor Mode: the HUD is `VROverlayHUD`, placed by its overlay options (`overlay_options`).
static VISOR_HUD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_visor_hud(on: bool) {
    VISOR_HUD.store(on, std::sync::atomic::Ordering::Relaxed);
    if !on {
        CURSOR_HAND.store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

fn visor_hud() -> bool {
    VISOR_HUD.load(std::sync::atomic::Ordering::Relaxed)
}

fn hud_width() -> f32 {
    if visor_hud() {
        overlay_drag::QUAD_SCALE * overlay_options::get(overlay_options::Overlay::Hud).pose.scale
    } else if HUD_HEAD.load(std::sync::atomic::Ordering::Relaxed) {
        GUI_WIDTH
    } else {
        HUD_WIDTH
    }
}

static CAMERA_FOV_BITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x428C_0000); // 70.0

/// `handCameraFov`, degrees.
pub fn set_camera_fov(fov: f32) {
    CAMERA_FOV_BITS.store(fov.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// Whether the game shows its HUD this frame (in a world, no menu); it then draws the HUD over
/// a cleared picture (`hud_wanted`) for the wrist panel.
pub fn set_hud(shown: bool) {
    GUI.lock().unwrap_or_else(|e| e.into_inner()).hud = shown;
}

fn hud_shown() -> bool {
    let g = GUI.lock().unwrap_or_else(|e| e.into_inner());
    g.hud && !g.open
}

/// Whether the renderer should clear the world from the window's picture before the HUD, so the
/// HUD's picture has only the HUD (VR in 3D, in a world, no menu).
pub fn hud_wanted() -> bool {
    !screen_mode()
        && hud_shown()
        && RUNNING
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .is_some_and(|r| r.active)
}

static IN_WORLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The game is in a world (not the title screen): a menu's panel then shows the menu alone.
pub fn set_in_world(in_world: bool) {
    IN_WORLD.store(in_world, std::sync::atomic::Ordering::Relaxed);
    // A face effect belongs to a world: none on the title screen or while loading.
    if !in_world {
        set_eye_tint(None);
    }
}

/// Whether the renderer should clear the world from the window's picture before the GUI: the
/// wrist HUD, or a menu over a world (Vivecraft's GUI panel shows the menu, with the headset's
/// own world behind it, not the window's copy of the world).
pub fn panel_clear_wanted() -> bool {
    let menu = GUI.lock().unwrap_or_else(|e| e.into_inner()).open
        && IN_WORLD.load(std::sync::atomic::Ordering::Relaxed);
    !screen_mode()
        && (hud_shown() || menu)
        && RUNNING
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .is_some_and(|r| r.active)
}

/// The panel's width in the room (meters); its height follows the game window's shape.
const GUI_WIDTH: f32 = 1.3;
/// How far ahead of the head it opens.
const GUI_DISTANCE: f32 = 1.1;

/// `WIN_SCREEN_DISTANCE`.
const WIN_DISTANCE: f32 = 2.5;

/// `VROverlayGameScreen.orient`: where the panel opens for `place`, from the head.
fn panel_place(place: PanelPlace, in_world: bool, pos: glam::Vec3, turn: glam::Quat) -> (glam::Vec3, glam::Quat) {
    if !in_world {
        // `orientMainMenu`, the play area 2 m deep.
        return (glam::Vec3::new(0.02, 1.3, -1.5), glam::Quat::IDENTITY);
    }
    let facing = |d: glam::Vec3| std::f32::consts::PI + d.x.atan2(d.z);
    if place == PanelPlace::Win {
        let ahead = turn * glam::Vec3::NEG_Z;
        let flat = glam::Vec3::new(ahead.x, 0.0, ahead.z);
        let flat = if flat.length_squared() < 1.0e-4 { glam::Vec3::NEG_Z } else { flat.normalize() } * WIN_DISTANCE;
        return (pos + flat, glam::Quat::from_rotation_y(facing(flat)));
    }
    let up = match place {
        PanelPlace::Chat => 0.5,
        PanelPlace::Writing => 0.25,
        _ => 0.0,
    };
    let d = turn * glam::Vec3::new(0.0, up, -2.0) / 2.0;
    let pitch = (d.y / d.length()).asin();
    (pos + d, glam::Quat::from_rotation_y(facing(d)) * glam::Quat::from_rotation_x(pitch))
}

#[cfg(test)]
#[test]
fn vr_visor_panel_opens_where_visor_puts_it() {
    let (head, level) = (glam::Vec3::new(0.0, 1.6, 0.0), glam::Quat::IDENTITY);
    let at = |p| panel_place(p, true, head, level);
    assert!(at(PanelPlace::Screen).0.distance(glam::Vec3::new(0.0, 1.6, -1.0)) < 1e-5);
    assert!(at(PanelPlace::Chat).0.distance(glam::Vec3::new(0.0, 1.85, -1.0)) < 1e-5);
    assert!(at(PanelPlace::Win).0.distance(glam::Vec3::new(0.0, 1.6, -2.5)) < 1e-5);
    // It faces the head.
    for p in [PanelPlace::Screen, PanelPlace::Chat, PanelPlace::Writing, PanelPlace::Win] {
        let (pos, turn) = at(p);
        assert!((turn * glam::Vec3::Z).distance((head - pos).normalize()) < 1e-4, "{p:?}");
    }
    assert_eq!(panel_place(PanelPlace::Screen, false, head, level).1, glam::Quat::IDENTITY);
}

/// Whether a menu is open and what it is (the game tells each frame, after [`set_in_world`]):
/// the panel shows while it is.
pub fn set_gui_open(open: bool, place: PanelPlace) {
    let mut gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
    if visor_hud() && open {
        let in_world = IN_WORLD.load(std::sync::atomic::Ordering::Relaxed);
        let changed = std::mem::replace(&mut gui.place, place) != place;
        // These open in front of the head even from another screen.
        if !in_world {
            gui.panel = Some(panel_place(place, false, glam::Vec3::ZERO, glam::Quat::IDENTITY));
        } else if changed && matches!(place, PanelPlace::Chat | PanelPlace::Writing | PanelPlace::Win) {
            gui.panel = None;
        }
        if !in_world || place == PanelPlace::Win {
            gui.scale = 2.0;
        } else if (changed || gui.in_menu_room) && gui.open {
            gui.scale = overlay_options::resizing_scale("game_screen").unwrap_or(1.0);
        }
        gui.in_menu_room = !in_world || place == PanelPlace::Win;
    }
    // A menu opening is placed afresh in the gaze, not where the wrist HUD last was.
    if open && !gui.open {
        gui.panel = None;
        // `orient`: the saved resize scale (`RESIZING`), in a world only.
        gui.scale = if visor_hud() && gui.in_menu_room {
            2.0
        } else if IN_WORLD.load(std::sync::atomic::Ordering::Relaxed) {
            overlay_options::resizing_scale("game_screen").unwrap_or(1.0)
        } else {
            1.0
        };
    }
    if !open {
        gui.drag = None;
        gui.resize = None;
    }
    gui.open = open;
}

/// The menu panel's width: `overlayScale` (1 outside a world, but for Visor's main menu) times
/// Visor's overlay quad, or Vivecraft's panel.
fn menu_width() -> f32 {
    GUI.lock().unwrap_or_else(|e| e.into_inner()).scale * if visor_hud() { overlay_drag::QUAD_SCALE } else { GUI_WIDTH }
}

/// `VROverlayGameScreen`'s drag bar and resize handle under the panel, from the main trigger this
/// frame: a press on the bar carries the panel with the main laser, on the handle scales it by
/// the hands' spread, until let go; the scale is then saved (`stopResizing`). In a world only
/// (`supportsDragging`). True while it takes the trigger.
pub fn panel_handles(trigger: bool) -> bool {
    let Some(poses) = poses() else {
        return false;
    };
    let mut guard = GUI.lock().unwrap_or_else(|e| e.into_inner());
    let gui = &mut *guard;
    let was = std::mem::replace(&mut gui.trigger, trigger);
    if !gui.movable() {
        gui.drag = None;
        gui.resize = None;
        return false;
    }
    let Some((pos, rot)) = gui.panel else {
        return false;
    };
    let pose = overlay_drag::OverlayPose { pos, rot, scale: gui.scale };
    // `getGripHand`: the grip's turn at the aim's position.
    let grips = poses.aim.map(|g| g.map(|g| g.translation()));
    if trigger && !was && gui.drag.is_none() && gui.resize.is_none() {
        let handle = gui
            .raw
            .and_then(|uv| overlay_drag::pressed_handle(glam::Vec2::from_array(uv), [1.0, 1.0], [0.0, 0.0, 1.0, 1.0]));
        match handle {
            Some(overlay_drag::Handle::Resize) => {
                if let [Some(a), Some(b)] = grips {
                    gui.resize = Some(overlay_drag::Resize::new(pose, a, b));
                }
            }
            Some(overlay_drag::Handle::Drag) => {
                if let Some(aim) = poses.aim[cursor_hand()] {
                    gui.drag = Some(overlay_drag::Drag::new(pose, aim.translation(), aim.rotation()));
                }
            }
            None => {}
        }
    }
    let mut taken = false;
    if let Some(drag) = &gui.drag {
        taken = true;
        match poses.aim[cursor_hand()].filter(|_| trigger) {
            Some(aim) => {
                let p = drag.update(aim.translation(), aim.rotation());
                gui.panel = Some((p.pos, p.rot));
            }
            // `onFinishedDragging`: it stays where it was let go, for this menu.
            None => gui.drag = None,
        }
    }
    if let Some(resize) = &gui.resize {
        taken = true;
        match grips {
            [Some(a), Some(b)] if trigger => gui.scale = resize.update(a, b).scale,
            _ => {
                gui.resize = None;
                overlay_options::save_resizing_scale("game_screen", gui.scale);
            }
        }
    }
    taken
}

/// The handles to draw this frame (`drawDragHandle`: dragged, resized, or the laser on the panel
/// or its bar) and which is in use.
fn panel_handles_shown() -> Option<Option<overlay_drag::Handle>> {
    let gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
    if !gui.movable() || gui.hud {
        return None;
    }
    if gui.resize.is_some() {
        return Some(Some(overlay_drag::Handle::Resize));
    }
    if gui.drag.is_some() {
        return Some(Some(overlay_drag::Handle::Drag));
    }
    let raw @ [u, v] = gui.raw?;
    let on = if visor_hud() {
        on_panel(raw) || panel_handle_at(raw).is_some()
    } else {
        (0.0..=1.0).contains(&u) && (0.0..=1.15).contains(&v)
    };
    on.then_some(None)
}

fn panel_handle_at(uv: [f32; 2]) -> Option<overlay_drag::Handle> {
    overlay_drag::pressed_handle(glam::Vec2::from_array(uv), [1.0, 1.0], [0.0, 0.0, 1.0, 1.0])
}

pub fn gui_open() -> bool {
    GUI.lock().unwrap_or_else(|e| e.into_inner()).open
}

/// Where the cursor hand's laser points on the menu, 0..1 across and down.
pub fn gui_pointer() -> Option<[f32; 2]> {
    panel_pointer(cursor_hand())
}

/// Where the offhand laser points on the open menu, for the VR keyboard.
pub fn gui_offhand_pointer() -> Option<[f32; 2]> {
    panel_pointer(1)
}

/// A hand's laser on the menu panel, unless another overlay is in front of it there.
fn panel_pointer(hand: usize) -> Option<[f32; 2]> {
    cursor_focus(hand).filter(|f| f.0 == Focus::Panel)?;
    panel_hit(hand).map(|(uv, _)| uv).filter(|&uv| on_panel(uv))
}

/// Where a hand's laser meets the open menu (0..1 across and down) or, in Visor Mode, its handles
/// under it, and how far.
fn panel_hit(hand: usize) -> Option<([f32; 2], f32)> {
    let g = GUI.lock().unwrap_or_else(|e| e.into_inner());
    if !g.open {
        return None;
    }
    let hit = g.cursor(hand)?;
    (on_panel(hit.0) || (visor_hud() && g.movable() && panel_handle_at(hit.0).is_some())).then_some(hit)
}

impl Running {
    /// The game's picture for the panel (`held`), copied with this frame's commands.
    /// The desktop window (and a stream of it) shows what the headset's panels show: this
    /// frame's HUD or menu (`held`, drawn over see-through) laid over the mirrored picture.
    fn mirror_hud(&mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, frame: &wgpu::Texture) {
        let Some(held) = self.held.as_ref() else {
            return;
        };
        if !((gui_open() || hud_shown()) && self.active)
            || held.format() != frame.format()
            || !frame.usage().contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
        {
            return;
        }
        let mode = MIRROR_MODE.load(std::sync::atomic::Ordering::Relaxed);
        if matches!(mode, 0 | 5 | 6 | 7)
            && let Some((mut poses, mut tans)) = self.mirror_views
        {
            if let (0, Some((eye, pose))) = (mode, self.center) {
                let up = (eye.fov_degrees.to_radians() / 2.0).tan();
                poses = [pose; 2];
                tans = [[up * eye.size[0] as f32 / eye.size[1] as f32, up]; 2];
            }
            if self.mirror_panels.as_ref().is_none_or(|m| m.format != frame.format()) {
                self.mirror_panels = Some(PanelBlit::new(device, frame.format(), false));
            }
            let panel = GUI.lock().unwrap_or_else(|e| e.into_inner()).panel;
            let specs = panel_specs([held.width(), held.height()], panel, hud_shown());
            let (w, h) = (frame.width() as f32, frame.height() as f32);
            let eyes: Vec<(usize, [f32; 4], [f32; 2])> = if mode == 7 {
                let half = (w / 2.0).floor();
                vec![(0, [0.0, 0.0, half, h], [1.0, 1.0]), (1, [half, 0.0, w - half, h], [1.0, 1.0])]
            } else {
                vec![(MIRROR_EYE.load(std::sync::atomic::Ordering::Relaxed), [0.0, 0.0, w, h], self.mirror_crop)]
            };
            let held = self.held.as_ref().expect("checked above");
            let blit = self.mirror_panels.as_ref().expect("made above");
            for (e, viewport, crop) in eyes {
                for &(centre, turn, qw, qh, rect, of) in &specs {
                    let corners = quad_clip(poses[e], tans[e], crop, centre, turn, qw, qh);
                    let light = overlay_light(of).map_or([1.0; 3], |l| light_factor(l, frame.format()));
                    blit.draw(device, encoder, held, frame, viewport, corners, rect, None, light);
                }
            }
            return;
        }
        if self.mirror_hud.as_ref().is_none_or(|m| m.format != frame.format()) {
            self.mirror_hud = Some(Mixed::new(device, frame.format(), Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING)));
        }
        // Mode 3 reads no depth, but the layout binds one.
        let depth = self.overlay_depth.get_or_insert_with(|| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Horizon VR screen effects depth"),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        });
        let depth = depth.create_view(&Default::default());
        let held = self.held.as_ref().expect("checked above");
        self.mirror_hud.as_ref().expect("made above").over(device, encoder, held, &depth, frame);
    }

    fn keep_frame(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        frame: &wgpu::Texture,
    ) {
        let size = frame.size();
        let reuse = self
            .held
            .as_ref()
            .is_some_and(|h| h.size() == size && h.format() == frame.format());
        if !reuse {
            self.held = Some(device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Horizon VR menu"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: frame.format(),
                usage: wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            }));
        }
        let held = self.held.as_ref().expect("made above");
        encoder.copy_texture_to_texture(frame.as_image_copy(), held.as_image_copy(), size);
    }

    fn gui_panel_ready(&self) -> bool {
        // Visor's HUD pieces and wheels show without the HUD itself too.
        self.held.is_some()
            && ((visor_hud() && hud_shown())
                || GUI.lock().unwrap_or_else(|e| e.into_inner()).panel.is_some())
    }

    fn panel_size(&self) -> [f32; 2] {
        let aspect = self
            .held
            .as_ref()
            .map_or(9.0 / 16.0, |h| h.height() as f32 / h.width().max(1) as f32);
        let width = if hud_shown() { hud_width() } else { menu_width() };
        [width, width * aspect]
    }

    /// Opens the panel ahead of the head, level, facing it; finds where the laser meets it.
    fn place_gui(&mut self) {
        let size = self.panel_size();
        let mut gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
        gui.size = size;
        if !gui.open {
            gui.panel = None;
            gui.pointer = None;
            if gui.hud && visor_hud() {
                // `VROverlayHUD`'s visibility and pose options.
                gui.panel = overlay_pose(overlay_options::Overlay::Hud).map(|(p, r, _)| (p, r));
            } else if gui.hud && HUD_HEAD.load(std::sync::atomic::Ordering::Relaxed) {
                let hmd = self.hmd;
                gui.panel = Some((hmd.translation() + hmd.direction() * HUD_DISTANCE, hmd.rotation()));
            } else if gui.hud {
                // `GuiHandler`'s WRIST lock: on the inside of the offhand's wrist, its top toward
                // the fingers, facing the body.
                let grip = POSES
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .and_then(|p| p.grip[1]);
                if let Some(grip) = grip {
                    let r = grip.rotation();
                    let turn = glam::Quat::from_mat3(&glam::Mat3::from_cols(
                        r * glam::Vec3::NEG_Y,
                        r * glam::Vec3::NEG_Z,
                        r * glam::Vec3::X,
                    ))
                    .normalize();
                    // The hotbar (the picture's bottom edge) at the wrist, the rest toward the
                    // fingers, so it sits on the hand and not down the forearm.
                    let centre = grip.translation()
                        + r * glam::Vec3::new(0.06, 0.0, 0.04)
                        + turn * glam::Vec3::Y * (size[1] / 2.0 - 0.03);
                    gui.panel = Some((centre, turn));
                }
            }
            return;
        }
        let hmd = self.hmd;
        if gui.panel.is_none() && visor_hud() {
            let in_world = IN_WORLD.load(std::sync::atomic::Ordering::Relaxed);
            gui.panel = Some(panel_place(gui.place, in_world, hmd.translation(), hmd.rotation()));
        }
        if gui.panel.is_none() {
            // `GuiHandler.onScreenChanged`: 1 m along the head's look (up and down too, so it
            // opens in the middle of the view), facing the head (`rotationY(yaw).rotateX(pitch)`).
            let look = hmd.direction().normalize_or(glam::Vec3::NEG_Z);
            let centre = hmd.translation() + look * GUI_DISTANCE;
            let pitch = look.y.clamp(-1.0, 1.0).asin();
            let yaw = std::f32::consts::PI + look.x.atan2(look.z);
            let turn = glam::Quat::from_rotation_y(yaw) * glam::Quat::from_rotation_x(pitch);
            gui.panel = Some((centre, turn));
        }
        gui.raw = gui.cursor(cursor_hand()).map(|(uv, _)| uv);
        gui.pointer = gui.raw.filter(|&uv| on_panel(uv));
    }

    /// The panel's swapchain, sized to the menu's picture.
    fn prepare_panel(&mut self, device: &wgpu::Device) -> Result<bool, String> {
        let Some(held) = self.held.as_ref() else {
            return Ok(false);
        };
        let size = [held.width(), held.height()];
        let format = held.format();
        if self
            .screen
            .as_ref()
            .is_none_or(|s| s.size != size || s.format != format)
        {
            self.screen = Some(self.make_screen(device, size, format)?);
        }
        let panel = GUI.lock().unwrap_or_else(|e| e.into_inner()).panel;
        let pieces = hud_layer_specs(size, panel, hud_shown()).into_iter().filter(|s| s.5 != Lit::Panel);
        for (k, s) in pieces.enumerate() {
            let crop = [s.4[2].max(1) as u32, s.4[3].max(1) as u32];
            match self.piece_chains.get(k) {
                Some(c) if c.size == crop && c.format == format => {}
                Some(_) => self.piece_chains[k] = self.make_screen(device, crop, format)?,
                None => self.piece_chains.push(self.make_screen(device, crop, format)?),
            }
        }
        let wheels = *WHEELS.lock().unwrap_or_else(|e| e.into_inner());
        for (k, wheel) in wheels.iter().enumerate() {
            if wheel.is_none() {
                continue;
            }
            let canvas = WHEEL_CANVAS.lock().unwrap_or_else(|e| e.into_inner())[k].as_ref().map(wgpu::Texture::format);
            let Some(format) = canvas else {
                continue;
            };
            if self.wheel_chains[k].as_ref().is_none_or(|s| s.size != WHEEL_PX || s.format != format) {
                self.wheel_chains[k] = Some(self.make_screen(device, WHEEL_PX, format)?);
            }
        }
        if self.handle_chain.is_none() && panel_handles_shown().is_some() {
            self.handle_chain = Some(self.make_screen(device, [4, 4], wgpu::TextureFormat::Rgba8Unorm)?);
        }
        Ok(true)
    }
}

/// A Visor hotbar wheel (`VROverlayHotBar`): its own overlay screen ([`wheel_canvas`]) shown at
/// its own pose in the room, `size` meters.
#[derive(Clone, Copy, Debug)]
pub struct Wheel {
    pub centre: glam::Vec3,
    pub turn: glam::Quat,
    pub size: [f32; 2],
}

/// The overlay screens drawn into canvases of their own: the two hotbar wheels, then
/// [`SETTINGS_CANVAS`], [`OPTIONS_CANVAS`] and [`WARNING_CANVAS`].
pub const CANVASES: usize = 5;
pub const SETTINGS_CANVAS: usize = 2;
pub const OPTIONS_CANVAS: usize = 3;
pub const WARNING_CANVAS: usize = 4;

static WHEELS: Mutex<[Option<Wheel>; CANVASES]> = Mutex::new([None; CANVASES]);

/// The wheels shown this frame (main hand, offhand).
pub fn set_wheels(wheels: [Option<Wheel>; 2]) {
    WHEELS.lock().unwrap_or_else(|e| e.into_inner())[..2].copy_from_slice(&wheels);
}

/// Where another overlay screen (`canvas` 2 and up) shows this frame.
pub fn set_canvas(canvas: usize, at: Option<Wheel>) {
    WHEELS.lock().unwrap_or_else(|e| e.into_inner())[canvas] = at;
}

/// A Visor overlay screen's render target: `VRGuiManagerImpl`'s 1920 x 1080 GUI.
pub const WHEEL_PX: [u32; 2] = [1920, 1080];

/// Each wheel's canvas (main hand, offhand), drawn by the renderer each frame it shows.
static WHEEL_CANVAS: Mutex<[Option<wgpu::Texture>; CANVASES]> = Mutex::new([const { None }; CANVASES]);

/// The canvas the renderer draws wheel `hand` into, `WHEEL_PX` in `format`; nothing when it is
/// not shown (and its canvas is let go).
pub fn wheel_canvas(device: &wgpu::Device, hand: usize, format: wgpu::TextureFormat) -> Option<wgpu::Texture> {
    let shown = WHEELS.lock().unwrap_or_else(|e| e.into_inner()).get(hand).copied().flatten().is_some();
    let mut canvases = WHEEL_CANVAS.lock().unwrap_or_else(|e| e.into_inner());
    let slot = canvases.get_mut(hand)?;
    if !shown || poses().is_none() {
        *slot = None;
        return None;
    }
    if slot.as_ref().is_none_or(|t| t.format() != format) {
        *slot = Some(device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Horizon VR hotbar wheel"),
            size: wgpu::Extent3d { width: WHEEL_PX[0], height: WHEEL_PX[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        }));
    }
    slot.clone()
}

/// Ends the frame with the menu panel over the world (`projection`, when the eyes drew).
#[allow(clippy::too_many_arguments)]
fn end_panel(
    stream: &mut xr::FrameStream<xr::Vulkan>,
    space: &xr::Space,
    screen: &mut Screen,
    piece_chains: &mut [Screen],
    light: &mut Option<Tint>,
    wheel_chains: &mut [Option<Screen>; CANVASES],
    handle_chain: &mut Option<Screen>,
    held: &wgpu::Texture,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    time: xr::Time,
    before: &[&xr::CompositionLayerBase<'_, xr::Vulkan>],
    after: &[&xr::CompositionLayerBase<'_, xr::Vulkan>],
) -> Result<(), String> {
    let wheels = *WHEELS.lock().unwrap_or_else(|e| e.into_inner());
    {
        let size = [held.width(), held.height()];
        let format = held.format();

        let index = screen
            .swapchain
            .acquire_image()
            .map_err(|e| e.to_string())?;
        screen
            .swapchain
            .wait_image(xr::Duration::INFINITE)
            .map_err(|e| e.to_string())?;
        let image = &screen.images[index as usize];
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_texture(held.as_image_copy(), image.as_image_copy(), held.size());
        light_picture(light, Lit::Panel, device, queue, &mut encoder, image);
        queue.submit([encoder.finish()]);
        // Each wheel's own canvas (`VROverlayHotBar`'s render target) to its swapchain.
        let canvases = WHEEL_CANVAS.lock().unwrap_or_else(|e| e.into_inner()).clone();
        for (k, wheel) in wheels.iter().enumerate() {
            let (Some(_), Some(chain), Some(canvas)) = (wheel, wheel_chains[k].as_mut(), canvases[k].as_ref()) else {
                continue;
            };
            if chain.size != WHEEL_PX || chain.format != canvas.format() || [canvas.width(), canvas.height()] != WHEEL_PX {
                continue;
            }
            let i = chain.swapchain.acquire_image().map_err(|e| e.to_string())?;
            chain.swapchain.wait_image(xr::Duration::INFINITE).map_err(|e| e.to_string())?;
            let mut encoder = device.create_command_encoder(&Default::default());
            encoder.copy_texture_to_texture(canvas.as_image_copy(), chain.images[i as usize].as_image_copy(), canvas.size());
            queue.submit([encoder.finish()]);
            chain.swapchain.release_image().map_err(|e| e.to_string())?;
        }
        // The laser's dot on the menu.
        let (pointer, panel) = {
            let gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
            (gui.pointer, gui.panel)
        };
        // Visor has no dot, only the laser (`renderCursorLine`).
        if let Some([u, v]) = pointer.filter(|_| !visor_hud()) {
            let dot = (size[0] / 160).max(6);
            let x = ((u * size[0] as f32) as u32)
                .saturating_sub(dot / 2)
                .min(size[0].saturating_sub(dot));
            let y = ((v * size[1] as f32) as u32)
                .saturating_sub(dot / 2)
                .min(size[1].saturating_sub(dot));
            let red: [u8; 4] = match format {
                wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => {
                    [0, 0, 255, 255]
                }
                _ => [255, 0, 0, 255],
            };
            if matches!(
                format,
                wgpu::TextureFormat::Bgra8Unorm
                    | wgpu::TextureFormat::Bgra8UnormSrgb
                    | wgpu::TextureFormat::Rgba8Unorm
                    | wgpu::TextureFormat::Rgba8UnormSrgb
            ) {
                let pixels: Vec<u8> = std::iter::repeat_n(red, (dot * dot) as usize)
                    .flatten()
                    .collect();
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: image,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x, y, z: 0 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    &pixels,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(dot * 4),
                        rows_per_image: Some(dot),
                    },
                    wgpu::Extent3d {
                        width: dot,
                        height: dot,
                        depth_or_array_layers: 1,
                    },
                );
                queue.submit(std::iter::empty());
            }
        }
        screen
            .swapchain
            .release_image()
            .map_err(|e| e.to_string())?;
        let hud = hud_shown();
        let specs = hud_layer_specs(size, panel, hud);
        // Each piece's part of the picture in the light where that piece is.
        for (s, chain) in specs.iter().filter(|s| s.5 != Lit::Panel).zip(piece_chains.iter_mut()) {
            let i = chain.swapchain.acquire_image().map_err(|e| e.to_string())?;
            chain.swapchain.wait_image(xr::Duration::INFINITE).map_err(|e| e.to_string())?;
            let image = &chain.images[i as usize];
            let [x, y] = [s.4[0] as u32, s.4[1] as u32];
            let mut encoder = device.create_command_encoder(&Default::default());
            encoder.copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo { origin: wgpu::Origin3d { x, y, z: 0 }, ..held.as_image_copy() },
                image.as_image_copy(),
                image.size(),
            );
            light_picture(light, s.5, device, queue, &mut encoder, image);
            queue.submit([encoder.finish()]);
            chain.swapchain.release_image().map_err(|e| e.to_string())?;
        }
        // See-through where the picture was cleared (`panel_clear_wanted`): the HUD, a menu in a world.
        let flags = if hud || IN_WORLD.load(std::sync::atomic::Ordering::Relaxed) {
            xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA | xr::CompositionLayerFlags::UNPREMULTIPLIED_ALPHA
        } else {
            xr::CompositionLayerFlags::EMPTY
        };
        let mut pieces = piece_chains.iter();
        let picture_quads: Vec<xr::CompositionLayerQuad<'_, xr::Vulkan>> = specs
            .iter()
            .map(|&(centre, turn, w, h, [cx, cy, cw, ch], of)| {
                let (swapchain, cx, cy) = match (of != Lit::Panel).then(|| pieces.next()).flatten() {
                    Some(chain) => (&chain.swapchain, 0, 0),
                    None => (&screen.swapchain, cx, cy),
                };
                xr::CompositionLayerQuad::new()
                    .space(space)
                    .layer_flags(flags)
                    .eye_visibility(xr::EyeVisibility::BOTH)
                    .sub_image(xr::SwapchainSubImage::new().swapchain(swapchain).image_rect(xr::Rect2Di {
                        offset: xr::Offset2Di { x: cx, y: cy },
                        extent: xr::Extent2Di { width: cw, height: ch },
                    }))
                    .pose(xr::Posef {
                        orientation: xr::Quaternionf { x: turn.x, y: turn.y, z: turn.z, w: turn.w },
                        position: xr::Vector3f { x: centre.x, y: centre.y, z: centre.z },
                    })
                    .size(xr::Extent2Df { width: w, height: h })
            })
            .collect();
        // The fullscreen warning is `ComponentPriority.HIGHEST`: over everything.
        let warned = wheels[WARNING_CANVAS].is_some() && wheel_chains[WARNING_CANVAS].is_some();
        let wheel_quads: Vec<xr::CompositionLayerQuad<'_, xr::Vulkan>> = wheels
            .iter()
            .zip(wheel_chains.iter())
            .filter_map(|(wheel, chain)| {
                let (wheel, chain) = (wheel.as_ref()?, chain.as_ref()?);
                let [w, h] = WHEEL_PX;
                (chain.size == WHEEL_PX).then(|| {
                    xr::CompositionLayerQuad::new()
                        .space(space)
                        .layer_flags(
                            xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA
                                | xr::CompositionLayerFlags::UNPREMULTIPLIED_ALPHA,
                        )
                        .eye_visibility(xr::EyeVisibility::BOTH)
                        .sub_image(xr::SwapchainSubImage::new().swapchain(&chain.swapchain).image_rect(xr::Rect2Di {
                            offset: xr::Offset2Di { x: 0, y: 0 },
                            extent: xr::Extent2Di { width: w as i32, height: h as i32 },
                        }))
                        .pose(xr::Posef {
                            orientation: xr::Quaternionf { x: wheel.turn.x, y: wheel.turn.y, z: wheel.turn.z, w: wheel.turn.w },
                            position: xr::Vector3f { x: wheel.centre.x, y: wheel.centre.y, z: wheel.centre.z },
                        })
                        .size(xr::Extent2Df { width: wheel.size[0], height: wheel.size[1] })
                })
            })
            .collect();
        // `RenderGuiHelper.drawHandles`: the drag bar and resize handle under the menu panel.
        let mut handle_quads: Vec<xr::CompositionLayerQuad<'_, xr::Vulkan>> = Vec::new();
        let menu = panel.filter(|_| !hud).and_then(|_| specs.first().copied());
        if let (Some((centre, turn, w, h, _, _)), Some(active), Some(chain)) =
            (menu, panel_handles_shown(), handle_chain.as_mut())
        {
            let i = chain.swapchain.acquire_image().map_err(|e| e.to_string())?;
            chain.swapchain.wait_image(xr::Duration::INFINITE).map_err(|e| e.to_string())?;
            let pixels: Vec<u8> = std::iter::repeat_n(overlay_drag::handle_rgba(active), 16).flatten().collect();
            queue.write_texture(
                chain.images[i as usize].as_image_copy(),
                &pixels,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(16), rows_per_image: Some(4) },
                wgpu::Extent3d { width: 4, height: 4, depth_or_array_layers: 1 },
            );
            queue.submit(std::iter::empty());
            chain.swapchain.release_image().map_err(|e| e.to_string())?;
            let chain = &*chain;
            for [x, y, qw, qh] in overlay_drag::handle_quads(w, h, active == Some(overlay_drag::Handle::Resize)) {
                let at = centre + turn * glam::Vec3::new(x, y, 0.0);
                handle_quads.push(
                    xr::CompositionLayerQuad::new()
                        .space(space)
                        .layer_flags(
                            xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA
                                | xr::CompositionLayerFlags::UNPREMULTIPLIED_ALPHA,
                        )
                        .eye_visibility(xr::EyeVisibility::BOTH)
                        .sub_image(xr::SwapchainSubImage::new().swapchain(&chain.swapchain).image_rect(xr::Rect2Di {
                            offset: xr::Offset2Di { x: 0, y: 0 },
                            extent: xr::Extent2Di { width: 4, height: 4 },
                        }))
                        .pose(xr::Posef {
                            orientation: xr::Quaternionf { x: turn.x, y: turn.y, z: turn.z, w: turn.w },
                            position: xr::Vector3f { x: at.x, y: at.y, z: at.z },
                        })
                        .size(xr::Extent2Df { width: qw, height: qh }),
                );
            }
        }
        let mut layers = before.to_vec();
        layers.extend(picture_quads.iter().map(|q| &**q));
        layers.extend(handle_quads.iter().map(|q| &**q));
        let (wheel_quads, warning) = wheel_quads.split_at(wheel_quads.len() - usize::from(warned));
        layers.extend(wheel_quads.iter().map(|q| &**q));
        layers.extend(after);
        layers.extend(warning.iter().map(|q| &**q));
        stream
            .end(time, xr::EnvironmentBlendMode::OPAQUE, &layers)
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
fn now<T>(f: impl Future<Output = T>) -> T {
    let mut f = std::pin::pin!(f);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

/// Draws once with every headset-only pipeline on the real graphics card (the simulator runs
/// none of them): a shader or layout wgpu refuses panics here instead of in the headset.
#[cfg(test)]
#[test]
fn vr_pipelines_draw_on_the_gpu() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let Ok(adapter) = now(instance.request_adapter(&Default::default())) else {
        eprintln!("skipped: no graphics card");
        return;
    };
    let (device, queue) = now(adapter.request_device(&Default::default())).expect("a device");
    let make = |format, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: 64, height: 64, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | usage,
            view_formats: &[],
        })
    };
    let depth = make(wgpu::TextureFormat::Depth32Float, wgpu::TextureUsages::empty()).create_view(&Default::default());
    let corners = [(-1.0, 1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].map(|(x, y)| glam::Vec4::new(x, y, 0.5, 1.0));
    let (viewport, rect) = ([0.0, 0.0, 64.0, 64.0], [0, 0, 64, 64]);
    // The eyes', the runtime's and the window's formats (HDR included).
    for format in [
        menu_scene::FORMAT,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        wgpu::TextureFormat::Bgra8Unorm,
        wgpu::TextureFormat::Bgra8UnormSrgb,
        wgpu::TextureFormat::Rgb10a2Unorm,
        wgpu::TextureFormat::Rgba16Float,
    ] {
        let copies = wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST;
        let (src, target) = (make(format, copies), make(format, copies));
        let mut encoder = device.create_command_encoder(&Default::default());
        PanelBlit::new(&device, format, false).draw(&device, &mut encoder, &src, &target, viewport, corners, rect, None, [1.0; 3]);
        PanelBlit::new(&device, format, true).draw(&device, &mut encoder, &src, &target, viewport, corners, rect, Some(&depth), [1.0; 3]);
        Mixed::new(&device, format, None).draw(&device, &queue, &mut encoder, &src, &depth, 0.5, [64, 64], None);
        Mixed::new(&device, format, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING)).over(&device, &mut encoder, &src, &depth, &target);
        for vignette in [-1.0, 0.0, 1.0, 2.0] {
            Tint::new(&device, format).draw(&queue, &mut encoder, &target, ([0.5; 4], vignette));
        }
        Drain::new(&device, &target).draw(&queue, &mut encoder, &target, 0.5);
        let settings = VisorMixed { grid: true, alpha_mask: false, first_person: false, key_color: [0.0, 1.0, 0.0] };
        let u = VisorMixUniforms { inverse_view_proj: glam::Mat4::IDENTITY, head: glam::Vec3::ZERO, normal: glam::Vec3::Z, settings };
        VisorMix::new(&device, format).draw(&device, &queue, &mut encoder, &src, &depth, [64, 64], u);
        queue.submit([encoder.finish()]);
    }
    use menu_scene::{Batch, Blend, Tex};
    let mut batches = Vec::new();
    for tex in [Tex::White, Tex::EndPortal] {
        for blend in [Blend::Opaque, Blend::Alpha, Blend::Additive] {
            for (test, write) in [(false, false), (false, true), (true, false), (true, true)] {
                let mut b = Batch::new(tex, blend, test, write);
                b.verts = vec![Default::default(); 3];
                batches.push(b);
            }
        }
    }
    let eyes = [(); 2].map(|()| make(menu_scene::FORMAT, wgpu::TextureUsages::empty()));
    menu_scene::Renderer::new(&device).draw(&device, &queue, [&eyes[0], &eyes[1]], [glam::Mat4::IDENTITY; 2], 0.0, &batches);
    device.poll(wgpu::PollType::wait_indefinitely()).expect("the draws finish");
}

/// Remakes a headset screen as a resized menu does, drawing to each: SteamVR deletes an old
/// one's images a few frames later, and crashes in the driver if they are already gone.
#[cfg(test)]
#[test]
#[ignore = "needs SteamVR running with a headset, HORIZON_VR=1 and openxr_loader.dll on PATH"]
fn vr_screens_survive_being_remade() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = now(instance.request_adapter(&Default::default())).expect("a graphics card");
    let adapter = pick_adapter(&instance, &adapter).unwrap_or(adapter);
    let (device, queue) = open_device(&adapter, &Default::default()).expect("a headset").expect("a device");
    let lock = RUNNING.lock().unwrap();
    let run = lock.as_ref().expect("a session");
    for k in 0..40 {
        let size = if k % 2 == 0 { [1280, 720] } else { [1920, 1080] };
        let mut screen = run.make_screen(&device, size, wgpu::TextureFormat::Bgra8Unorm).expect("a screen");
        for _ in 0..4 {
            let i = screen.swapchain.acquire_image().expect("acquired");
            screen.swapchain.wait_image(xr::Duration::INFINITE).expect("waited");
            let mut encoder = device.create_command_encoder(&Default::default());
            let view = screen.images[i as usize].create_view(&Default::default());
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            queue.submit([encoder.finish()]);
            screen.swapchain.release_image().expect("released");
        }
    }
}
