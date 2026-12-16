//! Vivecraft's VR settings (`VRSettings`) the port follows, with Vivecraft's defaults, saved in
//! `horizon-vr.txt` and set on the "VR Settings" page of the pause menu (Vivecraft's
//! `GuiMainVRSettings` / `GuiStandingSettings` / `GuiRoomscaleSettings` / `GuiHUDSettings` /
//! `GuiRadialConfiguration` rows the port has). From VivecraftMod (LGPL-3.0).
use horizon_hooks::pages::{Act, Label, Page, Place, Row};
use horizon_hooks::settings::Store;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// `VRSettings.FreeMove` (the ones a standing player picks).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FreeMove {
    Controller,
    Hmd,
    RunInPlace,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct VrSettings {
    pub free_move: FreeMove,
    /// `worldRotationIncrement`: degrees per snap, 0 smooth.
    pub rotation_increment: f32,
    pub world_scale: f32,
    /// Teleporting with the right stick at all, and `vrLimitedSurvivalTeleport`.
    pub teleport: bool,
    pub limited_teleport: bool,
    pub jump: bool,
    pub sneak: bool,
    pub climb: bool,
    pub room_climb: bool,
    pub swim: bool,
    pub row: bool,
    pub crawl: bool,
    /// `vrHudLockMode`: the wrist, else the head.
    pub hud_head: bool,
    pub radial_hold: bool,
    pub radial_repeat: bool,
    pub walk_up_blocks: bool,
    pub simulate_falling: bool,
    pub camera_fov: f32,
    /// `seated`: no roomscale; the room stays on the player, walking goes where the head looks.
    pub seated: bool,
    /// `reverseHands`: left-handed.
    pub reverse_hands: bool,
    /// Visor's `vrPlayMode`: 0 disabled, 1 enabled, 2 world only (`horizon_vr::set_play_mode`).
    pub play_mode: u8,
    /// Visor's `defaultVrBody`: `full_body`, else `hands_only`.
    pub full_body: bool,
    /// `displayMirrorMode`: what the desktop window shows.
    pub mirror: Mirror,
    /// Full-body trackers sent over OSC (`OSCTrackerReceiver`, port `oscTrackerPort` 9000).
    pub osc_trackers: bool,
    /// `renderDebugDeviceAxes` / `renderDebugPlayerAxes` (`DebugRenderHelper`).
    pub debug_device_axes: bool,
    pub debug_player_axes: bool,
    /// `weaponCollision` (on: Vivecraft's AUTO, off in creative): swinging a hand hits and mines.
    pub weapon_collision: bool,
    /// `renderInGameCrosshairMode` ALWAYS, else NEVER.
    pub crosshair: bool,
    /// `useFOVReduction`: darken the eyes' edges while walking (comfort vignette).
    pub fov_reduction: bool,
    /// Visor mode (VisorModStudio/Visor, MPL-2.0): Visor's hands and Visor's room tasks
    /// instead of Vivecraft's.
    pub visor: bool,
    /// Visor's `room_sneak.threshold`, `room_crawl.threshold`, `room_jump.threshold`: head
    /// height over full height.
    pub room_sneak_threshold: f32,
    pub room_crawl_threshold: f32,
    pub room_jump_threshold: f32,
    /// Visor's `swing.speed_threshold` and `swing.in_creative`.
    pub swing_speed_threshold: f32,
    pub swing_in_creative: bool,
    /// Visor's `rotation_mode` / `rotation_fly_mode`: what walking (flying) follows.
    pub rotation_mode: RotationMode,
    pub rotation_fly_mode: RotationMode,
    /// Visor's `world_rotation.smooth_sensitivity` (radians per tick at a full push).
    pub smooth_sensitivity: f32,
    /// Visor's `gui.hotbar.*`.
    pub hotbar_hud_disabled: bool,
    /// Visor's `rendering.render_scale` and `rendering.mirror_eye` (right when true).
    pub render_scale: f32,
    /// Visor's `third_person.fov`, `effects.self_shadow`, `vr_body.body_haptics`.
    pub third_person_fov: f32,
    /// Visor's `third_person.camera.blockPos` and `camera.rotation`: the room camera (x, y, z;
    /// x, y, z, w), its -Z looking.
    pub third_person_camera_pos: [f32; 3],
    pub third_person_camera_rot: [f32; 4],
    /// Visor's `mixed_reality.*`: `render_hands`, `as_grid_2_x_2`, `with_first_person`,
    /// `alpha_mask`, `fov`, `keyColor` (RGB), `aspectRatio`.
    pub mr_render_hands: bool,
    pub mr_grid: bool,
    pub mr_first_person: bool,
    pub mr_alpha_mask: bool,
    pub mr_fov: f32,
    pub mr_key_color: [u8; 3],
    pub mr_aspect: f32,
    /// Visor's `keyboardLayoutsRaw` (a bit per `vr_keyboard::LAYOUTS`) and `keyboardAutoLayout`.
    pub keyboard_layouts: u16,
    pub keyboard_auto_layout: bool,
    pub self_shadow: bool,
    /// Visor's `gui.settings_text_scale`, `rendering.graphics_api` (AUTO, OPENGL, VULKAN) and
    /// `rendering.scaling_filter` (LANCZOS, MITCHELL, BILINEAR).
    pub settings_text_scale: f32,
    pub graphics_api: u8,
    pub scaling_filter: u8,
    pub body_haptics: bool,
    pub mirror_eye_right: bool,
    pub hotbar_center_radius: f32,
    pub hotbar_hysteresis: f32,
    pub hotbar_slot_numbers: bool,
    pub compatible_look_direction: bool,
    pub auto_sprint: bool,
    pub sprint_threshold: f32,
    /// Visor's `treadmill.enabled` / `treadmill.speed_scale`.
    pub treadmill_enabled: bool,
    pub treadmill_speed_scale: f32,
    /// Visor's `fbt` / `hand_tracking`: body trackers and finger tracking, sent to the server.
    pub fbt: bool,
    pub hand_tracking: bool,
    /// Visor's movement `mode`: Teleport (else Controller), the server may override it.
    pub movement_teleport: bool,
    pub room_dismount_vehicle: bool,
    pub room_consume: bool,
    /// Visor's eye effects: `low_health_indicator`, `hit_indicator`, `freeze`, `pumpkin`.
    pub low_health_indicator: bool,
    pub hit_indicator: bool,
    pub freeze_effect: bool,
    pub pumpkin_effect: bool,
    /// Visor's height: `mode`, `adjustment`, `units` (imperial), `auto`, `standing` (the head
    /// pivot's height, -1 unmeasured).
    pub height_mode: HeightMode,
    pub height_adjustment: HeightAdjustment,
    pub height_imperial: bool,
    pub height_auto: bool,
    pub full_height: f32,
}

/// Visor's `HeightMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HeightMode {
    MatchModel,
    RealSize,
}
/// Visor's `HeightAdjustment`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HeightAdjustment {
    WorldScale,
    CameraOffset,
}

/// Visor's `RotationMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RotationMode {
    Offhand,
    MainHand,
    Hmd,
}

impl RotationMode {
    const ALL: [Self; 3] = [Self::Offhand, Self::MainHand, Self::Hmd];
    fn key(self) -> &'static str {
        match self {
            Self::Offhand => "OFFHAND",
            Self::MainHand => "MAIN_HAND",
            Self::Hmd => "HMD",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Offhand => "visor.options.enum.rotation_mode.offhand",
            Self::MainHand => "visor.options.enum.rotation_mode.main_hand",
            Self::Hmd => "visor.options.enum.rotation_mode.hmd",
        }
    }
    fn parse(v: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.key() == v)
    }
    fn next(self, back: bool) -> Self {
        let i = Self::ALL.iter().position(|m| *m == self).unwrap_or(0);
        Self::ALL[(i + if back { 2 } else { 1 }) % 3]
    }
}

/// `VRSettings.MirrorMode` (the ones the port draws).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mirror {
    /// `OFF`'s neighbour Horizon draws anyway: the game's own view (the HUD over the world when
    /// no headset HUD is wanted).
    FirstPerson,
    /// `THIRD_PERSON`: the handheld camera's picture, while it is out.
    ThirdPerson,
    /// `MIXED_REALITY`: the camera's picture, and beside it its foreground on green (for keying).
    MixedReality,
    /// `OFF`: a black window.
    Off,
    /// `GUI`: the game's own picture.
    Gui,
    /// `CROPPED`: the mirror eye, 15% cut off each side.
    Cropped,
    /// `SINGLE`: the whole mirror eye.
    Single,
    /// `DUAL`: both eyes side by side.
    Dual,
}

impl Mirror {
    /// Vivecraft's and Visor's `MirrorMode` order (the settings cycle), with its saved name.
    const ALL: [(Self, &'static str); 8] = [
        (Self::Off, "OFF"),
        (Self::Gui, "GUI"),
        (Self::Cropped, "CROPPED"),
        (Self::Single, "SINGLE"),
        (Self::Dual, "DUAL"),
        (Self::FirstPerson, "FIRST_PERSON"),
        (Self::ThirdPerson, "THIRD_PERSON"),
        (Self::MixedReality, "MIXED_REALITY"),
    ];
    fn step(self, by: usize) -> Self {
        let i = Self::ALL.iter().position(|(m, _)| *m == self).unwrap_or(5);
        Self::ALL[(i + by) % Self::ALL.len()].0
    }
    fn name(self) -> &'static str {
        Self::ALL.iter().find(|(m, _)| *m == self).map_or("FIRST_PERSON", |(_, n)| n)
    }
    /// The room camera's modes.
    pub(crate) fn camera(self) -> bool {
        matches!(self, Self::ThirdPerson | Self::MixedReality)
    }
}

impl Default for VrSettings {
    fn default() -> Self {
        Self {
            free_move: FreeMove::Controller,
            rotation_increment: 45.0,
            world_scale: 1.0,
            teleport: true,
            limited_teleport: true,
            jump: true,
            sneak: true,
            climb: true,
            room_climb: true,
            swim: true,
            row: true,
            crawl: true,
            hud_head: false,
            radial_hold: true,
            radial_repeat: true,
            walk_up_blocks: true,
            simulate_falling: true,
            camera_fov: 70.0,
            seated: false,
            reverse_hands: false,
            play_mode: 1,
            full_body: false,
            mirror: Mirror::Cropped,
            osc_trackers: false,
            debug_device_axes: false,
            debug_player_axes: false,
            weapon_collision: true,
            crosshair: true,
            fov_reduction: false,
            visor: false,
            room_sneak_threshold: 0.85,
            room_crawl_threshold: 0.7,
            room_jump_threshold: 1.05,
            swing_speed_threshold: 3.0,
            swing_in_creative: true,
            rotation_mode: RotationMode::Hmd,
            rotation_fly_mode: RotationMode::Offhand,
            smooth_sensitivity: 0.06,
            hotbar_hud_disabled: true,
            render_scale: 1.0,
            third_person_fov: 40.0,
            third_person_camera_pos: [-1.0, 2.4, 2.75],
            third_person_camera_rot: [0.2246, 0.1873, 0.0440, -0.9552],
            mr_render_hands: false,
            mr_grid: true,
            mr_first_person: true,
            mr_alpha_mask: false,
            mr_fov: 40.0,
            mr_key_color: [0, 0, 0],
            mr_aspect: 16.0 / 9.0,
            keyboard_layouts: 1,
            keyboard_auto_layout: true,
            self_shadow: true,
            settings_text_scale: 0.85,
            graphics_api: 0,
            scaling_filter: 0,
            body_haptics: false,
            mirror_eye_right: false,
            hotbar_center_radius: 50.0,
            hotbar_hysteresis: 7.0,
            hotbar_slot_numbers: false,
            compatible_look_direction: true,
            auto_sprint: true,
            sprint_threshold: 0.9,
            treadmill_enabled: false,
            treadmill_speed_scale: 1.0,
            fbt: false,
            hand_tracking: false,
            movement_teleport: false,
            room_dismount_vehicle: true,
            room_consume: true,
            low_health_indicator: true,
            hit_indicator: true,
            freeze_effect: true,
            pumpkin_effect: true,
            height_mode: HeightMode::MatchModel,
            height_adjustment: HeightAdjustment::CameraOffset,
            height_imperial: false,
            height_auto: true,
            full_height: -1.0,
        }
    }
}

static SETTINGS: Mutex<Option<VrSettings>> = Mutex::new(None);

/// Visor's main menu options (`main_menu.*`, file only, as in Visor): the scene, the panorama's
/// pictures (front, back, right, left, up, below) and the floor's, as resource ids.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MenuScene {
    pub panorama: bool,
    pub faces: [String; 6],
    pub floor: String,
}

impl Default for MenuScene {
    fn default() -> Self {
        Self {
            panorama: false,
            faces: ["front", "back", "right", "left", "up", "below"]
                .map(|f| format!("visor:textures/mainmenu/panorama_{f}.png")),
            floor: "minecraft:textures/block/moss_block.png".into(),
        }
    }
}

static MENU_SCENE: Mutex<Option<MenuScene>> = Mutex::new(None);

pub(crate) fn menu_scene() -> MenuScene {
    MENU_SCENE.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

/// The `MenuScene` keys (`mainMenuScene`, `panoramaFront`..., `mainMenuFloor`).
const PANORAMA_KEYS: [&str; 6] =
    ["panoramaFront", "panoramaBack", "panoramaRight", "panoramaLeft", "panoramaUp", "panoramaBelow"];

/// The settings now.
/// `VRPlayMode`, in its order.
pub(crate) const PLAY_MODES: [&str; 3] = ["DISABLED", "ENABLED", "WORLD_ONLY"];

/// The mirror's next mode; the caller saves.
pub(crate) fn next_mirror() {
    change(|s| s.mirror = s.mirror.step(1));
}

pub(crate) fn set_full_body(full: bool) {
    change(|s| s.full_body = full);
}

/// `VisorState.setVrPlayMode`; the caller saves.
pub(crate) fn set_play_mode(mode: u8) {
    change(|s| s.play_mode = mode);
    horizon_vr::set_play_mode(mode);
}

pub(crate) fn vr_settings() -> VrSettings {
    SETTINGS.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or_default()
}

fn change(f: impl FnOnce(&mut VrSettings)) {
    let mut lock = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = lock.unwrap_or_default();
    f(&mut s);
    *lock = Some(s);
    drop(lock);
    push(s);
}

/// What the `horizon_vr` crate reads itself.
fn push(s: VrSettings) {
    // Visor keeps each overlay's YAML in config/visor/overlays/built_in/visor.
    static OVERLAY_DIR: std::sync::Once = std::sync::Once::new();
    OVERLAY_DIR.call_once(|| {
        horizon_vr::set_overlay_dir(
            horizon_client::logging::player_dir().join("config/visor/overlays/built_in/visor"),
        );
        // `VRActionSet`'s files: config/visor/controls/<set>.json.
        horizon_vr::visor_input::set_dir(horizon_client::logging::player_dir().join("config/visor/controls"));
    });
    // Seated keeps the HUD where the player chose (wrist by default), not in the middle of the view.
    horizon_vr::set_hud_head(s.hud_head);
    horizon_vr::set_visor_hud(s.visor);
    horizon_vr::set_reverse_hands(s.reverse_hands);
    horizon_vr::set_mirror_mode(match s.mirror {
        Mirror::FirstPerson => 0,
        Mirror::ThirdPerson => 1,
        Mirror::MixedReality => 2,
        Mirror::Off => 3,
        Mirror::Gui => 4,
        Mirror::Cropped => 5,
        Mirror::Single => 6,
        Mirror::Dual => 7,
    });
    // Visor's third person and mixed reality: a camera fixed in the room (`thirdPersonCameraPos`,
    // `..Rotation`), at the mode's FOV.
    let visor_third = s.visor && s.mirror.camera();
    horizon_vr::set_room_camera(visor_third.then(|| room_camera(&s)));
    horizon_vr::set_camera_fov(match s.mirror {
        Mirror::ThirdPerson if s.visor => s.third_person_fov,
        Mirror::MixedReality if s.visor => s.mr_fov,
        _ => s.camera_fov,
    });
    horizon_vr::set_visor_mixed(s.visor.then_some(horizon_vr::VisorMixed {
        grid: s.mr_grid,
        alpha_mask: s.mr_alpha_mask,
        first_person: s.mr_first_person,
        key_color: s.mr_key_color.map(|c| f32::from(c) / 255.0),
    }));
    horizon_vr::set_render_scale(if s.visor { s.render_scale } else { 1.0 });
    horizon_vr::set_mirror_eye(s.visor && s.mirror_eye_right);
}

/// The room camera's pose from the settings.
pub(crate) fn room_camera(s: &VrSettings) -> (glam::Vec3, glam::Quat) {
    let r = s.third_person_camera_rot;
    let q = glam::Quat::from_xyzw(r[0], r[1], r[2], r[3]);
    (glam::Vec3::from_array(s.third_person_camera_pos), if q.length_squared() > 1e-6 { q.normalize() } else { glam::Quat::IDENTITY })
}

/// `VRClientSettings.updateThirdPersonCamera` (saved with the options).
pub(crate) fn set_room_camera(pos: glam::Vec3, rot: glam::Quat) {
    change(|s| {
        s.third_person_camera_pos = pos.to_array();
        s.third_person_camera_rot = rot.to_array();
    });
}

/// Comma-separated floats, `N` of them.
fn floats<const N: usize>(v: &str) -> Option<[f32; N]> {
    let mut out = [0.0; N];
    let mut it = v.split(',');
    for o in &mut out {
        *o = it.next()?.trim().parse().ok().filter(|f: &f32| f.is_finite())?;
    }
    it.next().is_none().then_some(out)
}

fn joined(v: &[f32]) -> String {
    v.iter().map(f32::to_string).collect::<Vec<_>>().join(",")
}

const INCREMENTS: [f32; 6] = [0.0, 10.0, 30.0, 45.0, 90.0, 180.0];
const FILE: &str = "horizon-vr.txt";
const PREFIX: &str = "vr.";

pub(crate) static STORE: Lines = Lines;
pub(crate) struct Lines;

fn on(v: &str) -> Option<bool> {
    v.parse().ok()
}

impl Store for Lines {
    fn file(&self) -> &'static str {
        FILE
    }
    fn owns(&self, key: &str) -> bool {
        key.starts_with(PREFIX)
    }
    fn load(&self, key: &str, value: &str) {
        let key = &key[PREFIX.len()..];
        change(|s| {
            let flag = |b: &mut bool| {
                if let Some(v) = on(value) {
                    *b = v;
                }
            };
            match key {
                "freeMove" => {
                    s.free_move = match value {
                        "HMD" => FreeMove::Hmd,
                        "RUN_IN_PLACE" => FreeMove::RunInPlace,
                        _ => FreeMove::Controller,
                    }
                }
                "worldRotationIncrement" => {
                    if let Ok(v) = value.parse::<f32>()
                        && INCREMENTS.contains(&v)
                    {
                        s.rotation_increment = v;
                    }
                }
                "worldScale" => {
                    if let Ok(v) = value.parse::<f32>() {
                        s.world_scale = v.clamp(0.1, 100.0);
                    }
                }
                "handCameraFov" => {
                    if let Ok(v) = value.parse::<f32>() {
                        s.camera_fov = v.clamp(1.0, 179.0);
                    }
                }
                "teleport" => flag(&mut s.teleport),
                "limitedTeleport" => flag(&mut s.limited_teleport),
                "realisticJump" => flag(&mut s.jump),
                "realisticSneak" => flag(&mut s.sneak),
                "realisticClimb" => flag(&mut s.climb),
                "roomClimb" => flag(&mut s.room_climb),
                "realisticSwim" => flag(&mut s.swim),
                "realisticRow" => flag(&mut s.row),
                "allowCrawling" => flag(&mut s.crawl),
                "hudHead" => flag(&mut s.hud_head),
                "radialModeHold" => flag(&mut s.radial_hold),
                "radialRepeat" => flag(&mut s.radial_repeat),
                "walkUpBlocks" => flag(&mut s.walk_up_blocks),
                "simulateFalling" => flag(&mut s.simulate_falling),
                "seated" => flag(&mut s.seated),
                "reverseHands" => flag(&mut s.reverse_hands),
                "oscTrackers" => flag(&mut s.osc_trackers),
                "renderDebugDeviceAxes" => flag(&mut s.debug_device_axes),
                "renderDebugPlayerAxes" => flag(&mut s.debug_player_axes),
                "weaponCollision" => flag(&mut s.weapon_collision),
                "crosshair" => flag(&mut s.crosshair),
                "fovReduction" => flag(&mut s.fov_reduction),
                "visor" => flag(&mut s.visor),
                "swingInCreative" => flag(&mut s.swing_in_creative),
                "hotbarHudDisabled" => flag(&mut s.hotbar_hud_disabled),
                "hotbarSlotNumbers" => flag(&mut s.hotbar_slot_numbers),
                "selfShadow" => flag(&mut s.self_shadow),
                "keyboardAutoLayout" => flag(&mut s.keyboard_auto_layout),
                "treadmillEnabled" => flag(&mut s.treadmill_enabled),
                "fbtEnabled" => flag(&mut s.fbt),
                "handTrackingEnabled" => flag(&mut s.hand_tracking),
                "movementMode" => s.movement_teleport = value.eq_ignore_ascii_case("TELEPORT"),
                "treadmillSpeedScale" => {
                    if let Ok(v) = value.parse::<f32>() {
                        s.treadmill_speed_scale = v.clamp(0.25, 3.0);
                    }
                }
                "keyboardLayoutsRaw" => s.keyboard_layouts = super::vr_keyboard::parse_layouts(value),
                "mainMenuScene" | "mainMenuFloor" | "panoramaFront" | "panoramaBack" | "panoramaRight"
                | "panoramaLeft" | "panoramaUp" | "panoramaBelow" => {
                    let mut lock = MENU_SCENE.lock().unwrap_or_else(|e| e.into_inner());
                    let m = lock.get_or_insert_with(MenuScene::default);
                    match key {
                        "mainMenuScene" => m.panorama = value.eq_ignore_ascii_case("PANORAMA"),
                        "mainMenuFloor" => m.floor = value.to_string(),
                        face => {
                            let i = PANORAMA_KEYS.iter().position(|k| *k == face).expect("matched above");
                            m.faces[i] = value.to_string();
                        }
                    }
                }
                "bodyHaptics" => flag(&mut s.body_haptics),
                "settingsTextScale" => {
                    if let Ok(v) = value.parse::<f32>() {
                        s.settings_text_scale = TEXT_SCALES[nearest(&TEXT_SCALES, v)];
                    }
                }
                "graphicsApi" => s.graphics_api = GRAPHICS_APIS.iter().position(|k| *k == value).unwrap_or(0) as u8,
                "scalingFilter" => s.scaling_filter = SCALING_FILTERS.iter().position(|k| *k == value).unwrap_or(0) as u8,
                "thirdPersonFov" => {
                    if let Ok(v) = value.parse::<f32>() {
                        s.third_person_fov = v.round().clamp(0.0, 150.0);
                    }
                }
                "mirrorEye" => s.mirror_eye_right = value == "RIGHT",
                "thirdPersonCameraPos" => {
                    if let Some(v) = floats::<3>(value) {
                        s.third_person_camera_pos = v;
                    }
                }
                "thirdPersonCameraRotation" => {
                    if let Some(v) = floats::<4>(value) {
                        s.third_person_camera_rot = v;
                    }
                }
                "mixedRealityRenderHands" => flag(&mut s.mr_render_hands),
                "mixedRealityAsGrid2x2" => flag(&mut s.mr_grid),
                "mixedRealityWithFirstPerson" => flag(&mut s.mr_first_person),
                "mixedRealityAlphaMask" => flag(&mut s.mr_alpha_mask),
                "mixedRealityFov" => {
                    if let Ok(v) = value.parse::<f32>() {
                        s.mr_fov = v.round().clamp(0.0, 150.0);
                    }
                }
                "mixedRealityKeyColor" => {
                    if let Some(v) = floats::<3>(value) {
                        s.mr_key_color = v.map(|c| c.clamp(0.0, 255.0) as u8);
                    }
                }
                "mixedRealityAspectRatio" => {
                    if let Ok(v) = value.parse::<f32>()
                        && v.is_finite()
                        && v > 0.0
                    {
                        s.mr_aspect = v;
                    }
                }
                "renderScale" => {
                    if let Ok(v) = value.parse::<f32>() {
                        s.render_scale = nearest_of(&SCALES, v);
                    }
                }
                "hotbarCenterRadius" => {
                    if let Ok(v) = value.parse::<f32>() {
                        s.hotbar_center_radius = nearest_of(&RADII, v);
                    }
                }
                "hotbarHysteresis" => {
                    if let Ok(v) = value.parse::<f32>() {
                        s.hotbar_hysteresis = nearest_of(&MARGINS, v);
                    }
                }
                "compatibleLookDirection" => flag(&mut s.compatible_look_direction),
                "autoSprint" => flag(&mut s.auto_sprint),
                "roomDismountVehicle" => flag(&mut s.room_dismount_vehicle),
                "roomConsume" => flag(&mut s.room_consume),
                "lowHealthIndicator" => flag(&mut s.low_health_indicator),
                "hitIndicator" => flag(&mut s.hit_indicator),
                "freezeEffect" => flag(&mut s.freeze_effect),
                "pumpkinEffect" => flag(&mut s.pumpkin_effect),
                "heightAuto" => flag(&mut s.height_auto),
                "heightMode" => s.height_mode = if value == "REAL_SIZE" { HeightMode::RealSize } else { HeightMode::MatchModel },
                "heightAdjustment" => {
                    s.height_adjustment = if value == "WORLD_SCALE" { HeightAdjustment::WorldScale } else { HeightAdjustment::CameraOffset }
                }
                "heightUnits" => s.height_imperial = value == "IMPERIAL",
                "fullHeight" => {
                    if let Ok(v) = value.parse::<f32>() {
                        s.full_height = if v >= super::vr_height::MIN_HEIGHT && v <= 2.6 { v } else { -1.0 };
                    }
                }
                "rotationMode" => s.rotation_mode = RotationMode::parse(value).unwrap_or(s.rotation_mode),
                "rotationFlyMode" => s.rotation_fly_mode = RotationMode::parse(value).unwrap_or(s.rotation_fly_mode),
                "smoothSensitivity" => {
                    if let Ok(v) = value.parse::<f32>() {
                        s.smooth_sensitivity = v.clamp(0.01, 0.2);
                    }
                }
                "sprintThreshold" => {
                    if let Ok(v) = value.parse::<f32>() {
                        s.sprint_threshold = v.clamp(0.1, 1.0);
                    }
                }
                "roomSneakThreshold" | "roomCrawlThreshold" | "roomJumpThreshold" | "swingSpeedThreshold" => {
                    if let Ok(v) = value.parse::<f32>() {
                        let v = v.clamp(0.0, 10.0);
                        match key {
                            "roomSneakThreshold" => s.room_sneak_threshold = v,
                            "roomCrawlThreshold" => s.room_crawl_threshold = v,
                            "roomJumpThreshold" => s.room_jump_threshold = v,
                            _ => s.swing_speed_threshold = v,
                        }
                    }
                }
                // 0.4 betas kept ImmersiveMC here; it has its own file now (`vr_immersive_settings`).
                "immersiveMC" if on(value) == Some(true) => super::vr_immersive_settings::install(),
                "defaultVrBody" => s.full_body = value == "full_body",
                "vrPlayMode" => {
                    s.play_mode = PLAY_MODES.iter().position(|n| *n == value).unwrap_or(1) as u8;
                    horizon_vr::set_play_mode(s.play_mode);
                }
                "displayMirrorMode" => {
                    s.mirror = Mirror::ALL.iter().find(|(_, n)| *n == value).map_or(Mirror::FirstPerson, |(m, _)| *m)
                }
                _ => {}
            }
        });
    }
    fn save(&self, line: &mut dyn FnMut(&str, &str)) {
        let s = vr_settings();
        let b = |v: bool| if v { "true" } else { "false" };
        let free = match s.free_move {
            FreeMove::Controller => "CONTROLLER",
            FreeMove::Hmd => "HMD",
            FreeMove::RunInPlace => "RUN_IN_PLACE",
        };
        line("vr.freeMove", free);
        line("vr.worldRotationIncrement", &s.rotation_increment.to_string());
        line("vr.worldScale", &s.world_scale.to_string());
        line("vr.handCameraFov", &s.camera_fov.to_string());
        line("vr.roomSneakThreshold", &s.room_sneak_threshold.to_string());
        line("vr.roomCrawlThreshold", &s.room_crawl_threshold.to_string());
        line("vr.roomJumpThreshold", &s.room_jump_threshold.to_string());
        line("vr.swingSpeedThreshold", &s.swing_speed_threshold.to_string());
        line("vr.rotationMode", s.rotation_mode.key());
        line("vr.movementMode", if s.movement_teleport { "TELEPORT" } else { "CONTROLLER" });
        line("vr.rotationFlyMode", s.rotation_fly_mode.key());
        line("vr.smoothSensitivity", &s.smooth_sensitivity.to_string());
        line("vr.hotbarCenterRadius", &s.hotbar_center_radius.to_string());
        line("vr.hotbarHysteresis", &s.hotbar_hysteresis.to_string());
        line("vr.renderScale", &s.render_scale.to_string());
        line("vr.thirdPersonFov", &s.third_person_fov.to_string());
        line("vr.settingsTextScale", &s.settings_text_scale.to_string());
        line("vr.graphicsApi", GRAPHICS_APIS[usize::from(s.graphics_api).min(2)]);
        line("vr.scalingFilter", SCALING_FILTERS[usize::from(s.scaling_filter).min(2)]);
        line("vr.mirrorEye", if s.mirror_eye_right { "RIGHT" } else { "LEFT" });
        line("vr.thirdPersonCameraPos", &joined(&s.third_person_camera_pos));
        line("vr.thirdPersonCameraRotation", &joined(&s.third_person_camera_rot));
        line("vr.mixedRealityFov", &s.mr_fov.to_string());
        line("vr.mixedRealityKeyColor", &joined(&s.mr_key_color.map(f32::from)));
        line("vr.mixedRealityAspectRatio", &s.mr_aspect.to_string());
        line("vr.keyboardLayoutsRaw", &super::vr_keyboard::layout_names(s.keyboard_layouts));
        let m = menu_scene();
        line("vr.mainMenuScene", if m.panorama { "PANORAMA" } else { "SKY" });
        for (key, path) in PANORAMA_KEYS.iter().zip(&m.faces) {
            line(&format!("vr.{key}"), path);
        }
        line("vr.mainMenuFloor", &m.floor);
        line("vr.sprintThreshold", &s.sprint_threshold.to_string());
        line("vr.treadmillSpeedScale", &s.treadmill_speed_scale.to_string());
        line("vr.heightMode", if s.height_mode == HeightMode::RealSize { "REAL_SIZE" } else { "MATCH_MODEL" });
        line(
            "vr.heightAdjustment",
            if s.height_adjustment == HeightAdjustment::WorldScale { "WORLD_SCALE" } else { "CAMERA_OFFSET" },
        );
        line("vr.heightUnits", if s.height_imperial { "IMPERIAL" } else { "METRIC" });
        line("vr.fullHeight", &s.full_height.to_string());
        line("vr.defaultVrBody", if s.full_body { "full_body" } else { "hands_only" });
        line("vr.vrPlayMode", PLAY_MODES[usize::from(s.play_mode)]);
        line("vr.displayMirrorMode", s.mirror.name());
        for (k, v) in [
            ("vr.teleport", s.teleport),
            ("vr.limitedTeleport", s.limited_teleport),
            ("vr.realisticJump", s.jump),
            ("vr.realisticSneak", s.sneak),
            ("vr.realisticClimb", s.climb),
            ("vr.roomClimb", s.room_climb),
            ("vr.realisticSwim", s.swim),
            ("vr.realisticRow", s.row),
            ("vr.allowCrawling", s.crawl),
            ("vr.hudHead", s.hud_head),
            ("vr.radialModeHold", s.radial_hold),
            ("vr.radialRepeat", s.radial_repeat),
            ("vr.walkUpBlocks", s.walk_up_blocks),
            ("vr.simulateFalling", s.simulate_falling),
            ("vr.seated", s.seated),
            ("vr.reverseHands", s.reverse_hands),
            ("vr.oscTrackers", s.osc_trackers),
            ("vr.renderDebugDeviceAxes", s.debug_device_axes),
            ("vr.renderDebugPlayerAxes", s.debug_player_axes),
            ("vr.weaponCollision", s.weapon_collision),
            ("vr.crosshair", s.crosshair),
            ("vr.fovReduction", s.fov_reduction),
            ("vr.visor", s.visor),
            ("vr.swingInCreative", s.swing_in_creative),
            ("vr.hotbarHudDisabled", s.hotbar_hud_disabled),
            ("vr.hotbarSlotNumbers", s.hotbar_slot_numbers),
            ("vr.selfShadow", s.self_shadow),
            ("vr.keyboardAutoLayout", s.keyboard_auto_layout),
            ("vr.treadmillEnabled", s.treadmill_enabled),
            ("vr.fbtEnabled", s.fbt),
            ("vr.handTrackingEnabled", s.hand_tracking),
            ("vr.bodyHaptics", s.body_haptics),
            ("vr.compatibleLookDirection", s.compatible_look_direction),
            ("vr.autoSprint", s.auto_sprint),
            ("vr.roomDismountVehicle", s.room_dismount_vehicle),
            ("vr.roomConsume", s.room_consume),
            ("vr.lowHealthIndicator", s.low_health_indicator),
            ("vr.hitIndicator", s.hit_indicator),
            ("vr.freezeEffect", s.freeze_effect),
            ("vr.pumpkinEffect", s.pumpkin_effect),
            ("vr.heightAuto", s.height_auto),
            ("vr.mixedRealityRenderHands", s.mr_render_hands),
            ("vr.mixedRealityAsGrid2x2", s.mr_grid),
            ("vr.mixedRealityWithFirstPerson", s.mr_first_person),
            ("vr.mixedRealityAlphaMask", s.mr_alpha_mask),
        ] {
            line(k, b(v));
        }
    }
    fn is_default(&self) -> bool {
        vr_settings() == VrSettings::default()
    }
}

/// The page's rows, in order.
/// Visor's `HOTBAR_CENTER_RADIUS` / `HOTBAR_HYSTERESIS_MARGIN` entries.
const RADII: [f32; 9] = [10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0, 90.0];
const MARGINS: [f32; 6] = [0.0, 3.0, 5.0, 7.0, 10.0, 15.0];
/// Visor's `RENDER_SCALE` entries.
const SCALES: [f32; 24] = [
    0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8, 1.9, 2.0, 2.25, 2.5, 2.75, 3.0, 3.5, 4.0, 4.5, 5.0,
];

fn nearest_of(all: &[f32], v: f32) -> f32 {
    all[nearest(all, v)]
}

const KEYBOARD_LAYOUTS_BUTTON: &str = "visor.options.controls.keyboard_layouts.button";
const KEYBOARD_LAYOUTS_TITLE: &str = "visor.options.controls.keyboard_layouts.title";
const KEYBOARD_LAYOUTS_NOTE: &str = "visor.options.controls.keyboard_layouts.always_enabled";
pub(crate) const KEYBOARD_LAYOUTS_ROW: usize = 66;
pub(crate) const LAYOUT_LABELS: [&str; super::vr_keyboard::LAYOUTS.len()] = [
    "horizon.vr.keyboard_layout.english",
    "horizon.vr.keyboard_layout.russian",
    "horizon.vr.keyboard_layout.ukrainian",
    "horizon.vr.keyboard_layout.german",
    "horizon.vr.keyboard_layout.french",
    "horizon.vr.keyboard_layout.spanish",
    "horizon.vr.keyboard_layout.italian",
    "horizon.vr.keyboard_layout.portuguese",
    "horizon.vr.keyboard_layout.hungarian",
];

/// Visor's treadmill rows; the speed row (last, so no index moves) only while it is on.
const TREADMILL_ROW: usize = 67;
const FBT_ROW: usize = 68;
const HAND_TRACKING_ROW: usize = 69;
const ROOM_CLIMB_ROW: usize = 70;
const MOVEMENT_MODE_ROW: usize = 71;
/// Visor's "Setup Overlays (VR)": the overlay list, then one overlay's pose editor.
pub(crate) const OVERLAYS_ROW: usize = 72;
const OVERLAYS_BUTTON: &str = "visor.options.main.overlay_settings";
/// Visor's "Presets" (`VRSettingsPresets`): the built-in presets, picked then applied.
pub(crate) const PRESETS_ROW: usize = 73;
const PRESETS_BUTTON: &str = "visor.options.presets.button";
const TREADMILL_SPEED_ROW: usize = 74;
pub(crate) const SETTINGS_TEXT_SCALE_ROW: usize = 75;
pub(crate) const GRAPHICS_API_ROW: usize = 76;
pub(crate) const SCALING_FILTER_ROW: usize = 77;
const ROW_COUNT: usize = 78;
/// `SETTINGS_TEXT_SCALE`'s slider entries.
const TEXT_SCALES: [f32; 12] = [0.5, 0.55, 0.6, 0.65, 0.7, 0.75, 0.8, 0.85, 0.9, 0.95, 1.0, 1.1];
const GRAPHICS_APIS: [&str; 3] = ["AUTO", "OPENGL", "VULKAN"];
const SCALING_FILTERS: [&str; 3] = ["LANCZOS", "MITCHELL", "BILINEAR"];
const TREADMILL_SPEEDS: [f32; 10] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];

const ROWS: [&str; ROW_COUNT] = [
    "vivecraft.options.FREEMOVE_MODE",
    "vivecraft.options.WORLD_ROTATION_INCREMENT",
    "vivecraft.options.WORLD_SCALE",
    "vivecraft.options.TELEPORT",
    "vivecraft.options.LIMIT_TELEPORT",
    "vivecraft.options.REALISTIC_JUMP",
    "vivecraft.options.REALISTIC_SNEAK",
    "vivecraft.options.REALISTIC_CLIMB",
    "vivecraft.options.REALISTIC_SWIM",
    "vivecraft.options.REALISTIC_ROW",
    "vivecraft.options.ALLOW_CRAWLING",
    "vivecraft.options.HUD_LOCK_TO",
    "vivecraft.options.RADIAL_MODE",
    "vivecraft.options.RADIAL_REPEAT",
    "vivecraft.options.WALK_UP_BLOCKS",
    "vivecraft.options.SIMULATE_FALLING",
    "vivecraft.options.HANDHELD_CAMERA_FOV",
    "vivecraft.options.SEATED",
    "vivecraft.options.REVERSE_HANDS",
    "vivecraft.options.MIRROR_DISPLAY",
    "vivecraft.options.OSC_TRACKERS",
    "vivecraft.options.RENDER_DEBUG_DEVICE_AXES",
    "vivecraft.options.RENDER_DEBUG_PLAYER_AXES",
    "vivecraft.options.WEAPON_COLLISION",
    "vivecraft.options.crosshair",
    "vivecraft.options.FOV_REDUCTION",
    "horizon.vr.visor",
    "visor.options.immersion.advanced.room_sneak.threshold",
    "visor.options.immersion.advanced.room_crawl.threshold",
    "visor.options.immersion.advanced.room_jump.threshold",
    "visor.options.immersion.advanced.swing.speed_threshold",
    "visor.options.immersion.advanced.swing.in_creative",
    "visor.options.movement.rotation_mode",
    "visor.options.movement.rotation_fly_mode",
    "visor.options.movement.world_rotation.smooth_sensitivity",
    "visor.options.movement.compatible_look_direction",
    "visor.options.movement.auto_sprint",
    "visor.options.movement.sprintThreshold",
    "visor.options.immersion.room_dismount_vehicle",
    "visor.options.immersion.room_consume",
    "visor.options.rendering.effects.eye_effects.low_health_indicator",
    "visor.options.rendering.effects.eye_effects.hit_indicator",
    "visor.options.rendering.effects.eye_effects.freeze",
    "visor.options.rendering.effects.eye_effects.pumpkin",
    "visor.options.vr_body.height.mode",
    "visor.options.vr_body.height.adjustment",
    "visor.options.vr_body.height.units",
    "visor.options.vr_body.height.auto",
    "visor.options.vr_body.height.standing",
    "visor.options.vr_body.height.measure",
    "visor.options.gui.hotbar.hud_disabled",
    "visor.options.gui.hotbar.center_radius",
    "visor.options.gui.hotbar.hysteresis_margin",
    "visor.options.gui.hotbar.slot_numbers",
    "visor.options.rendering.render_scale",
    "visor.options.rendering.mirror_eye",
    "visor.options.rendering.third_person.fov",
    "visor.options.rendering.effects.self_shadow",
    "visor.options.vr_body.body_haptics",
    "visor.options.rendering.third_person.reposition_camera",
    "visor.options.rendering.mixed_reality.render_hands",
    "visor.options.rendering.mixed_reality.as_grid_2_x_2",
    "visor.options.rendering.mixed_reality.with_first_person",
    "visor.options.rendering.mixed_reality.alpha_mask",
    "visor.options.rendering.mixed_reality.fov",
    "visor.options.gui.keyboard.auto_layout",
    KEYBOARD_LAYOUTS_BUTTON,
    "visor.options.movement.treadmill.enabled",
    "visor.options.vr_body.fbt",
    "visor.options.vr_body.hand_tracking",
    "visor.options.immersion.room_climb",
    "visor.options.movement.mode",
    OVERLAYS_BUTTON,
    PRESETS_BUTTON,
    "visor.options.movement.treadmill.speed_scale",
    "visor.options.gui.settings_text_scale",
    "visor.options.rendering.graphics_api",
    "visor.options.rendering.scaling_filter",
];

pub(crate) static PAGE: VrPage = VrPage {
    keyboard_layouts_open: AtomicBool::new(false),
    overlays: AtomicU8::new(0),
    presets: Mutex::new(PRESETS_CLOSED),
    overlay_ui: Mutex::new(OVERLAY_UI),
};
pub(crate) struct VrPage {
    // The registered page framework has no nested navigation; swap its rows in place.
    keyboard_layouts_open: AtomicBool,
    /// 0 closed, 1 the overlay list, 2 + i overlay i's editor.
    overlays: AtomicU8,
    /// The presets page (`VRSettingsPresets`).
    presets: Mutex<PresetsUi>,
    /// The overlay pages' create page and remove confirm.
    overlay_ui: Mutex<OverlayUi>,
}

/// `CreateOverlayWidgetSet` (the template, `button` or `hud`, and the name typed), the remove
/// button's confirm, and the colours being typed (background, hover, text) until they parse.
pub(crate) struct OverlayUi {
    creating: bool,
    button_template: bool,
    name: String,
    confirm_remove: bool,
    colors: [Option<String>; 3],
}

const OVERLAY_UI: OverlayUi =
    OverlayUi { creating: false, button_template: true, name: String::new(), confirm_remove: false, colors: [None, None, None] };

/// What a button overlay's own rows set (`OptionsScreenButtonTemplate`), or Remove.
#[derive(Clone, Debug, PartialEq)]
enum ExtraAct {
    HudLayer,
    Region(usize),
    UpdateOptions,
    Description,
    Icon,
    Text,
    Action,
    Key,
    Command,
    Overlay(String),
    Mode,
    Color(usize),
    Texture,
    HoverTexture,
    Width,
    Height,
    Visible,
    Remove,
}

/// The editor's rows under Bring to View: a button's `BUTTON_TEMPLATE`, and Remove for a
/// custom overlay.
fn editor_extra(o: Overlay, ui: &OverlayUi) -> Vec<(Row, Option<ExtraAct>)> {
    let mut out = Vec::new();
    let x = overlays::get(o);
    // `OptionsScreenGeneral`: the HUD template's HUD layer.
    if let Some(on) = x.hud_layer {
        out.push((Row::Heading("visor.overlay.options.general"), None));
        out.push((Row::Toggle { label: "visor.overlay.property.hud_layer", on }, Some(ExtraAct::HudLayer)));
    }
    // `OptionsScreenRegion`: the part of the GUI shown, in its 1920x1080 pixels.
    if let Some(region) = x.region {
        out.push((Row::Heading("visor.overlay.options.screen_region"), None));
        let shown = overlays::region_shown(region);
        for (axis, label) in [
            "visor.overlay.options.screen_region.x",
            "visor.overlay.options.screen_region.y",
            "visor.overlay.options.screen_region.width",
            "visor.overlay.options.screen_region.height",
        ]
        .into_iter()
        .enumerate()
        {
            let full = overlays::GUI_PX[axis % 2] as f32;
            out.push((
                Row::Slider { label, value: shown[axis] as f32 / full, text: Label::Value(shown[axis].to_string()) },
                Some(ExtraAct::Region(axis)),
            ));
        }
    }
    // `OptionsScreenMisc`: OFF, TICK or FRAME.
    if let Some(u) = x.update_options {
        out.push((Row::Heading("visor.overlay.options.misc"), None));
        let value = match u {
            "TICK" => "visor.button.tick",
            "FRAME" => "visor.button.frame",
            _ => "options.off",
        };
        out.push((Row::Cycle { label: "visor.overlay.options.misc.update_options", value: Label::Key(value) }, Some(ExtraAct::UpdateOptions)));
    }
    // `OptionsScreenIdentity`: the name is the row under the heading; then these.
    if let Some(p) = overlays::piece(o) {
        out.push((Row::Heading("visor.overlay.options.identity"), None));
        out.push((
            Row::field("visor.overlay.options.overlays.create_overlay.type_description", p.description).max(256),
            Some(ExtraAct::Description),
        ));
        out.push((Row::field("visor.overlay.options.overlays.create_overlay.type_icon_path", p.icon).max(256), Some(ExtraAct::Icon)));
    }
    if let Some(b) = overlays::button(o) {
        use overlays::{ButtonAction, VisibilityAction};
        out.push((Row::Heading("visor.overlay.options.button_template"), None));
        out.push((Row::field("visor.overlay.options.button_template.text", b.text.clone()).max(64), Some(ExtraAct::Text)));
        let action = match b.action {
            ButtonAction::Key => "visor.overlay.options.button_template.action.key",
            ButtonAction::Command => "visor.overlay.options.button_template.action.command",
            ButtonAction::OverlayVisibility => "visor.overlay.options.button_template.action.overlay_visibility",
            ButtonAction::VrAction => "visor.overlay.options.button_template.action.vr_action",
        };
        out.push((Row::Cycle { label: "visor.overlay.options.button_template.action", value: Label::Key(action) }, Some(ExtraAct::Action)));
        match b.action {
            ButtonAction::Key => {
                out.push((Row::field("visor.overlay.options.button_template.key", b.key.clone()).max(32), Some(ExtraAct::Key)));
            }
            ButtonAction::Command => out.push((
                Row::field("visor.overlay.options.button_template.command", b.command.clone()).max(256),
                Some(ExtraAct::Command),
            )),
            ButtonAction::OverlayVisibility => {
                for other in overlays::all().into_iter().filter(|&x| x != o) {
                    let id = overlays::piece_id(other).unwrap_or_else(|| other.id().to_string());
                    let name = overlays::name(other).unwrap_or_else(|| horizon_client::lang::get(other.label()));
                    let state = match b.overlay_actions.iter().find(|(i, _)| *i == id).map(|a| a.1) {
                        None => "visor.overlay.options.button_template.overlays.state.none",
                        Some(VisibilityAction::Toggle) => "visor.overlay.options.button_template.overlays.state.toggle",
                        Some(VisibilityAction::Show) => "visor.overlay.options.button_template.overlays.state.show",
                        Some(VisibilityAction::Hide) => "visor.overlay.options.button_template.overlays.state.hide",
                    };
                    out.push((
                        Row::Cycle {
                            label: "visor.overlay.options.button_template.overlays.title",
                            value: Label::Value(format!("{name}: {}", horizon_client::lang::get(state))),
                        },
                        Some(ExtraAct::Overlay(id)),
                    ));
                }
            }
            // Visor's input actions: Horizon maps controllers itself.
            ButtonAction::VrAction => out.push((
                Row::text(horizon_client::lang::get("visor.overlay.options.button_template.vr_action.unknown")).quiet(),
                None,
            )),
        }
        let mode = if b.texture_mode { "visor.overlay.options.button_template.texture" } else { "visor.overlay.options.button_template.fill_color" };
        out.push((Row::Cycle { label: "visor.overlay.options.button_template.mode", value: Label::Key(mode) }, Some(ExtraAct::Mode)));
        if b.texture_mode {
            out.push((Row::field("visor.overlay.options.button_template.texture", b.texture.clone()).max(256), Some(ExtraAct::Texture)));
            out.push((
                Row::field("visor.overlay.options.button_template.hover_texture", b.hover_texture.clone()).max(256),
                Some(ExtraAct::HoverTexture),
            ));
        } else {
            let color = |k: usize, v: String| ui.colors[k].clone().unwrap_or(v);
            // A see-through background (`transparentBackground`) is the colour with alpha 00.
            let background = format!("{}{}", overlays::color_text(b.color), if b.transparent { "00" } else { "" });
            out.push((Row::field("visor.overlay.options.button_template.color", color(0, background)).max(9), Some(ExtraAct::Color(0))));
            let hover = b.hover_color.map(overlays::color_text).unwrap_or_default();
            out.push((Row::field("visor.overlay.options.button_template.hover_color", color(1, hover)).max(9), Some(ExtraAct::Color(1))));
            out.push((
                Row::field("visor.overlay.options.button_template.text_color", color(2, overlays::color_text(b.text_color))).max(9),
                Some(ExtraAct::Color(2)),
            ));
        }
        for (label, v, act) in [
            ("visor.overlay.options.button_template.width", b.width, ExtraAct::Width),
            ("visor.overlay.options.button_template.height", b.height, ExtraAct::Height),
        ] {
            out.push((
                Row::Slider { label, value: (v.clamp(10, BUTTON_SIZE) - 10) as f32 / (BUTTON_SIZE - 10) as f32, text: Label::Value(v.to_string()) },
                Some(act),
            ));
        }
        let visible = if b.world_only { "visor.overlay.options.button_template.visible.world" } else { "visor.overlay.options.button_template.visible.always" };
        out.push((Row::Cycle { label: "visor.overlay.options.button_template.visible", value: Label::Key(visible) }, Some(ExtraAct::Visible)));
    }
    if matches!(o, Overlay::Piece(_)) {
        let remove = if ui.confirm_remove { "visor.overlay.options.overlays.confirm_remove" } else { "visor.overlay.options.overlays.remove" };
        out.push((Row::button(remove), Some(ExtraAct::Remove)));
    }
    out
}

/// The button's largest width and height: the overlay's 200 px.
const BUTTON_SIZE: i32 = overlays::BUTTON_PX;

/// A button row's act; Some(page) when it leaves the editor.
fn extra_act(o: Overlay, x: ExtraAct, act: Act, ui: &mut OverlayUi) -> Option<u8> {
    use overlays::{ButtonAction, VisibilityAction};
    let press = matches!(act, Act::Press | Act::PressBack);
    let back = matches!(act, Act::PressBack);
    if x != ExtraAct::Remove {
        ui.confirm_remove = false;
    }
    match (x, act) {
        (ExtraAct::HudLayer, _) if press => overlays::change(o, |x| x.hud_layer = x.hud_layer.map(|h| !h)),
        (ExtraAct::Region(axis), Act::Slide(t)) => overlays::change(o, |x| {
            let full = overlays::GUI_PX[axis % 2] as f32;
            x.region = x.region.map(|r| overlays::region_set(r, axis, (t.clamp(0.0, 1.0) * full).round() as i32));
        }),
        // OFF, TICK, FRAME, round (`OptionsUpdaterType.next`).
        (ExtraAct::UpdateOptions, _) if press => overlays::change(o, |x| {
            let order = ["OFF", "TICK", "FRAME"];
            let i = order.iter().position(|&u| Some(u) == x.update_options).unwrap_or(0);
            x.update_options = Some(order[if back { (i + 2) % 3 } else { (i + 1) % 3 }]);
        }),
        (ExtraAct::Description, Act::Edit(t)) => overlays::change_identity(o, |_, d, _| *d = t),
        (ExtraAct::Icon, Act::Edit(t)) => overlays::change_identity(o, |_, _, i| *i = t.trim().to_string()),
        (ExtraAct::Text, Act::Edit(t)) => overlays::change_button(o, |b| b.text = t),
        (ExtraAct::Key, Act::Edit(t)) => overlays::change_button(o, |b| b.key = t.trim().to_string()),
        (ExtraAct::Command, Act::Edit(t)) => overlays::change_button(o, |b| b.command = t),
        (ExtraAct::Texture, Act::Edit(t)) => overlays::change_button(o, |b| b.texture = t.trim().to_string()),
        (ExtraAct::HoverTexture, Act::Edit(t)) => overlays::change_button(o, |b| b.hover_texture = t.trim().to_string()),
        (ExtraAct::Action, _) if press => overlays::change_button(o, |b| {
            let n = ButtonAction::ALL.len();
            let i = ButtonAction::ALL.iter().position(|&a| a == b.action).unwrap_or(0);
            b.action = ButtonAction::ALL[if back { (i + n - 1) % n } else { (i + 1) % n }];
        }),
        // None, Toggle, Show, Hide, round (`OverlaysVisibilityListWidgetSet`).
        (ExtraAct::Overlay(id), _) if press => overlays::change_button(o, |b| {
            let order = [None, Some(VisibilityAction::Toggle), Some(VisibilityAction::Show), Some(VisibilityAction::Hide)];
            let now = b.overlay_actions.iter().find(|(i, _)| *i == id).map(|a| a.1);
            let i = order.iter().position(|&s| s == now).unwrap_or(0);
            let next = order[if back { (i + 3) % 4 } else { (i + 1) % 4 }];
            match (next, b.overlay_actions.iter().position(|(i, _)| *i == id)) {
                (None, Some(k)) => drop(b.overlay_actions.remove(k)),
                (Some(a), Some(k)) => b.overlay_actions[k].1 = a,
                (Some(a), None) => b.overlay_actions.push((id, a)),
                (None, None) => {}
            }
        }),
        (ExtraAct::Mode, _) if press => overlays::change_button(o, |b| b.texture_mode = !b.texture_mode),
        // A colour applies once it parses; an empty hover colour is none.
        (ExtraAct::Color(k), Act::Edit(t)) => {
            let parsed = overlays::parse_color(&t);
            match (k, parsed) {
                (0, Some(c)) => overlays::change_button(o, |b| {
                    b.color = [c[0], c[1], c[2]];
                    b.transparent = c[3] == 0;
                }),
                (1, _) if t.trim().is_empty() => overlays::change_button(o, |b| b.hover_color = None),
                (1, Some(c)) => overlays::change_button(o, |b| b.hover_color = (c[3] != 0).then_some([c[0], c[1], c[2]])),
                (2, Some(c)) => overlays::change_button(o, |b| b.text_color = [c[0], c[1], c[2]]),
                _ => {}
            }
            ui.colors[k] = Some(t);
        }
        (ExtraAct::Width, Act::Slide(t)) => {
            overlays::change_button(o, |b| b.width = 10 + (t.clamp(0.0, 1.0) * (BUTTON_SIZE - 10) as f32).round() as i32)
        }
        (ExtraAct::Height, Act::Slide(t)) => {
            overlays::change_button(o, |b| b.height = 10 + (t.clamp(0.0, 1.0) * (BUTTON_SIZE - 10) as f32).round() as i32)
        }
        (ExtraAct::Visible, _) if press => overlays::change_button(o, |b| b.world_only = !b.world_only),
        (ExtraAct::Remove, _) if press => {
            if !ui.confirm_remove {
                ui.confirm_remove = true;
                return None;
            }
            ui.confirm_remove = false;
            horizon_vr::end_carry();
            overlays::remove_piece(o);
            return Some(1);
        }
        _ => {}
    }
    None
}

use horizon_vr::overlay_options::{self as overlays, Overlay};

const OFFSET_RANGE: f32 = 1.0;
const SCALE_RANGE: (f32, f32) = (0.1, 3.0);
const AXES: [&str; 3] = ["X", "Y", "Z"];

/// An overlay's rotation as Visor's ZYX Euler angles, in degrees: (x, y, z).
fn overlay_euler(q: glam::Quat) -> [f32; 3] {
    let (z, y, x) = q.to_euler(glam::EulerRot::ZYX);
    [x.to_degrees(), y.to_degrees(), z.to_degrees()]
}

/// The overlay list (`page` 1) or one overlay's pose editor (`2 + i`); false when closed.
fn overlay_rows(page: u8, ui: &Mutex<OverlayUi>, rows: &mut Vec<Row>) -> bool {
    let ui = ui.lock().unwrap_or_else(|e| e.into_inner());
    match page {
        0 => return false,
        1 if ui.creating => {
            rows.push(Row::Heading("visor.overlay.options.overlays.create_overlay"));
            let template = if ui.button_template { "visor.overlay.template.button.name" } else { "visor.overlay.template.hud.name" };
            rows.push(Row::Cycle { label: "visor.overlay.options.overlays.create_overlay.select_template", value: Label::Key(template) });
            rows.push(Row::field("visor.overlay.options.overlays.create_overlay.type_name", ui.name.clone()).max(64));
            rows.push(Row::button("visor.overlay.options.overlays.create_overlay.create").active(!ui.name.trim().is_empty()));
            rows.push(Row::button("gui.back"));
        }
        1 => {
            rows.push(Row::Heading(OVERLAYS_BUTTON));
            rows.extend(overlays::all().into_iter().map(|o| match overlays::name(o) {
                // A HUD piece (custom `hud` overlay): its own name.
                // An empty name shows the id, as Visor's `getName`.
                Some(name) if name.trim().is_empty() => {
                    Row::Cycle { label: o.label(), value: Label::Value(overlays::piece_id(o).unwrap_or_default()) }
                }
                Some(name) => Row::Cycle { label: o.label(), value: Label::Value(name) },
                None => Row::button(o.label()),
            }));
            rows.push(Row::button("visor.overlay.options.overlays.create_overlay"));
            rows.push(Row::button("gui.back"));
        }
        _ => {
            let Some(o) = overlay_at(page) else {
                rows.push(Row::button("gui.back"));
                return true;
            };
            let x = overlays::get(o);
            let p = x.pose;
            rows.push(Row::Heading(o.label()));
            rows.push(match overlays::name(o) {
                Some(name) => Row::field("visor.overlay.options.overlays.create_overlay.type_name", name).max(64),
                None => Row::Space(0),
            });
            rows.push(Row::Toggle { label: "visor.overlay.options.visibility", on: x.visible });
            rows.push(Row::Cycle { label: "visor.overlay.options.pose.position", value: Label::Key(p.position_anchor.label()) });
            rows.push(Row::Cycle { label: "visor.overlay.options.pose.rotation", value: Label::Key(p.rotation_anchor.label()) });
            rows.push(Row::Toggle { label: "visor.overlay.options.pose.aimed", on: p.aimed });
            for (i, v) in p.offset.to_array().into_iter().enumerate() {
                rows.push(Row::Slider {
                    label: "visor.overlay.options.pose.position",
                    value: (v / OFFSET_RANGE + 1.0) * 0.5,
                    text: Label::Value(format!("{} {v:.3}", AXES[i])),
                });
            }
            for (i, d) in overlay_euler(p.rotation).into_iter().enumerate() {
                rows.push(Row::Slider {
                    label: "visor.overlay.options.pose.rotation",
                    value: (d + 180.0) / 360.0,
                    text: Label::Value(format!("{} {d:.0}°", AXES[i])),
                });
            }
            rows.push(Row::Slider {
                label: "visor.overlay.options.pose.scale",
                value: (p.scale - SCALE_RANGE.0) / (SCALE_RANGE.1 - SCALE_RANGE.0),
                text: Label::Value(format!("{:.2}", p.scale)),
            });
            rows.push(Row::Toggle { label: "visor.overlay.options.pose.drag", on: horizon_vr::overlay_carried() == Some(o) });
            rows.push(Row::button("visor.overlay.options.pose.teleport"));
            rows.extend(editor_extra(o, &ui).into_iter().map(|(r, _)| r));
            rows.push(Row::button("visor.button.load_defaults").half());
            rows.push(Row::button("gui.back").half());
        }
    }
    true
}

/// The overlay a page `2 + i` edits.
fn overlay_at(page: u8) -> Option<Overlay> {
    overlays::all().get((page as usize).checked_sub(2)?).copied()
}

/// Visor's built-in presets: `defaults`, `defaults_hand_hud`.
pub(crate) const PRESETS: [(&str, &str); 2] = [
    ("visor.options.presets.types.defaults.name", "visor.options.presets.types.defaults.description"),
    ("visor.options.presets.types.defaults_hand_hud.name", "visor.options.presets.types.defaults_hand_hud.description"),
];

/// The presets page's tab (`BuiltInWidgetSet`, `CustomWidgetSet`, `CreateWidgetSet`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PresetTab {
    BuiltIn,
    Custom,
    Create,
}

/// `VRSettingsPresets`' state: open, the tab, the picked preset, a remove waiting for its
/// confirm, and the create form.
struct PresetsUi {
    open: bool,
    tab: PresetTab,
    pick: usize,
    confirm_remove: bool,
    name: String,
    description: String,
    general: bool,
    overlays: bool,
}

const PRESETS_CLOSED: PresetsUi = PresetsUi {
    open: false,
    tab: PresetTab::BuiltIn,
    pick: 0,
    confirm_remove: false,
    name: String::new(),
    description: String::new(),
    general: false,
    overlays: false,
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum PresetAct {
    Tab(PresetTab),
    Pick(usize),
    Apply,
    Remove,
    Folder,
    Name,
    Description,
    General,
    Overlays,
    Confirm,
    Close,
}

/// The presets page's rows and what each does (one list, so rows and acts agree).
fn preset_page(ui: &PresetsUi) -> Vec<(Row, Option<PresetAct>)> {
    let mut out = vec![
        (Row::button("visor.options.presets.built_in").half().active(ui.tab != PresetTab::BuiltIn), Some(PresetAct::Tab(PresetTab::BuiltIn))),
        (Row::button("visor.options.presets.custom").half().active(ui.tab != PresetTab::Custom), Some(PresetAct::Tab(PresetTab::Custom))),
    ];
    match ui.tab {
        PresetTab::BuiltIn => {
            for (i, (name, _)) in PRESETS.iter().enumerate() {
                out.push((Row::Toggle { label: name, on: ui.pick == i }, Some(PresetAct::Pick(i))));
            }
            let (_, description) = PRESETS[ui.pick.min(PRESETS.len() - 1)];
            out.push((Row::text(horizon_client::lang::get(description)).quiet(), None));
            out.push((Row::button("visor.options.presets.apply_preset").half(), Some(PresetAct::Apply)));
            out.push((Row::button("gui.back").half(), Some(PresetAct::Close)));
        }
        PresetTab::Custom => {
            let all = super::visor_presets::list();
            for (i, p) in all.iter().enumerate() {
                let mark = if ui.pick == i { "» " } else { "" };
                out.push((
                    Row::Cycle { label: "visor.options.presets.name", value: Label::Value(format!("{mark}{}", p.name)) },
                    Some(PresetAct::Pick(i)),
                ));
            }
            let picked = all.get(ui.pick);
            if let Some(p) = picked {
                let kinds: Vec<String> = [(p.general, "visor.options.presets.settings_type.general"), (p.overlays, "visor.options.presets.settings_type.overlays")]
                    .into_iter()
                    .filter(|(on, _)| *on)
                    .map(|(_, k)| horizon_client::lang::get(k))
                    .collect();
                let text = format!(
                    "{}: {}\n{}: {}\n{}: {}",
                    horizon_client::lang::get("visor.options.presets.id"),
                    p.id,
                    horizon_client::lang::get("visor.options.presets.description"),
                    p.description,
                    horizon_client::lang::get("visor.options.presets.saved_settings"),
                    kinds.join(", ")
                );
                out.push((Row::text(text).quiet(), None));
            }
            out.push((Row::button("visor.options.presets.apply_preset").half().active(picked.is_some()), Some(PresetAct::Apply)));
            let remove = if ui.confirm_remove { "visor.options.presets.confirm_remove" } else { "visor.options.presets.remove" };
            out.push((Row::button(remove).half().active(picked.is_some()), Some(PresetAct::Remove)));
            out.push((Row::button("visor.options.presets.create_preset").half(), Some(PresetAct::Tab(PresetTab::Create))));
            out.push((Row::button("visor.options.presets.presets_folder").half(), Some(PresetAct::Folder)));
            out.push((Row::button("gui.back"), Some(PresetAct::Close)));
        }
        PresetTab::Create => {
            out.push((Row::field("visor.options.presets.name", ui.name.clone()).max(64), Some(PresetAct::Name)));
            out.push((Row::field("visor.options.presets.description", ui.description.clone()).max(256), Some(PresetAct::Description)));
            out.push((Row::Heading("visor.options.presets.specify_settings"), None));
            out.push((Row::Toggle { label: "visor.options.presets.settings_type.general", on: ui.general }, Some(PresetAct::General)));
            out.push((Row::Toggle { label: "visor.options.presets.settings_type.overlays", on: ui.overlays }, Some(PresetAct::Overlays)));
            let ok = super::visor_presets::can_create(&ui.name, ui.general, ui.overlays);
            out.push((Row::button("visor.options.presets.confirm_creation").half().active(ok), Some(PresetAct::Confirm)));
            out.push((Row::button("gui.back").half(), Some(PresetAct::Tab(PresetTab::Custom))));
        }
    }
    out
}

/// The presets page's rows; false when closed.
fn preset_rows(ui: &Mutex<PresetsUi>, rows: &mut Vec<Row>) -> bool {
    let ui = ui.lock().unwrap_or_else(|e| e.into_inner());
    if !ui.open {
        return false;
    }
    rows.extend(preset_page(&ui).into_iter().map(|(row, _)| row));
    true
}

/// Acts on the presets page; false when it is closed.
fn preset_act(ui: &Mutex<PresetsUi>, row: usize, act: Act) -> bool {
    let mut ui = ui.lock().unwrap_or_else(|e| e.into_inner());
    if !ui.open {
        return false;
    }
    let Some(what) = preset_page(&ui).get(row).and_then(|(_, a)| *a) else {
        return true;
    };
    let press = matches!(act, Act::Press | Act::PressBack);
    if what != PresetAct::Remove && press {
        ui.confirm_remove = false;
    }
    match (what, act) {
        (PresetAct::Name, Act::Edit(text)) => ui.name = text,
        (PresetAct::Description, Act::Edit(text)) => ui.description = text,
        (_, _) if !press => {}
        (PresetAct::Tab(tab), _) => {
            if tab == PresetTab::Create {
                (ui.name, ui.description, ui.general, ui.overlays) = (String::new(), String::new(), false, false);
            }
            ui.tab = tab;
            ui.pick = 0;
        }
        (PresetAct::Pick(i), _) => ui.pick = i,
        (PresetAct::Apply, _) => match ui.tab {
            PresetTab::BuiltIn => apply_preset(ui.pick),
            _ => {
                if let Some(p) = super::visor_presets::list().get(ui.pick) {
                    super::visor_presets::apply(&p.id);
                }
            }
        },
        // `removePressed` asks, `removeConfirmed` deletes.
        (PresetAct::Remove, _) => {
            if !ui.confirm_remove {
                ui.confirm_remove = true;
            } else if let Some(p) = super::visor_presets::list().get(ui.pick) {
                super::visor_presets::remove(&p.id);
                ui.confirm_remove = false;
                ui.pick = 0;
            }
        }
        (PresetAct::Folder, _) => super::visor_presets::open_folder(),
        (PresetAct::General, _) => ui.general = !ui.general,
        (PresetAct::Overlays, _) => ui.overlays = !ui.overlays,
        (PresetAct::Confirm, _) => {
            if super::visor_presets::can_create(&ui.name, ui.general, ui.overlays) {
                match super::visor_presets::create(&ui.name, &ui.description, ui.general, ui.overlays) {
                    Ok(id) => {
                        ui.tab = PresetTab::Custom;
                        ui.pick = super::visor_presets::list().iter().position(|p| p.id == id).unwrap_or(0);
                    }
                    Err(e) => log::warn!("Horizon VR: could not create preset: {e}"),
                }
            }
        }
        (PresetAct::Close, _) => {
            ui.open = false;
            ui.tab = PresetTab::BuiltIn;
            ui.pick = 0;
        }
        (PresetAct::Name | PresetAct::Description, _) => {}
    }
    true
}

/// `VRSettingsPreset.apply`: the defaults put every setting back (Visor Mode kept, as Visor keeps
/// its play mode) and every overlay; Hand HUD changes only the overlays (its preset file has
/// only an `overlays` section).
pub(crate) fn apply_preset(i: usize) {
    if i == 0 {
        change(|s| {
            let visor = s.visor;
            *s = VrSettings::default();
            s.visor = visor;
        });
    }
    horizon_vr::apply_overlay_preset(i == 1);
}

/// Acts on the overlay pages; returns the page to show next.
fn overlay_act(page: u8, ui: &Mutex<OverlayUi>, row: usize, act: Act) -> u8 {
    let press = matches!(act, Act::Press | Act::PressBack);
    let mut ui = ui.lock().unwrap_or_else(|e| e.into_inner());
    if page == 1 && ui.creating {
        match (row, act) {
            (1, _) if press => ui.button_template = !ui.button_template,
            (2, Act::Edit(t)) => ui.name = t,
            // `create`: its id from the name (`ComponentIds.generateId`), then its editor.
            (3, _) if press && !ui.name.trim().is_empty() => {
                let name = ui.name.trim().to_string();
                let template = if ui.button_template { "button" } else { "hud" };
                let id = super::visor_presets::generate_id(&name, Some(template), overlays::id_taken);
                ui.creating = false;
                ui.name.clear();
                let made = overlays::add_piece(&id, &name, template);
                return made.and_then(|o| overlays::all().iter().position(|&x| x == o)).map_or(1, |i| (i + 2).min(255) as u8);
            }
            (4, _) if press => ui.creating = false,
            _ => {}
        }
        return 1;
    }
    if page == 1 {
        let n = overlays::all().len();
        ui.confirm_remove = false;
        ui.colors = [None, None, None];
        return match row {
            r if press && (1..=n).contains(&r) => (r + 1).min(255) as u8,
            r if press && r == n + 1 => {
                ui.creating = true;
                1
            }
            r if press && r == n + 2 => 0,
            _ => 1,
        };
    }
    let Some(o) = overlay_at(page) else {
        return if press { 1 } else { page };
    };
    // Row 1 is the piece's name (or nothing): the rows below are one further down.
    if row == 1
        && let Act::Edit(t) = &act
    {
        overlays::change_identity(o, |n, _, _| *n = t.clone());
    }
    let Some(row) = row.checked_sub(1).filter(|&r| r > 0) else {
        return page;
    };
    // A button's rows and Remove sit between Bring to View and the last two.
    let extra = editor_extra(o, &ui);
    let n = extra.len();
    if (14..14 + n).contains(&row) {
        if let Some(x) = extra[row - 14].1.clone()
            && let Some(to) = extra_act(o, x, act, &mut ui)
        {
            return to;
        }
        return page;
    }
    ui.confirm_remove = false;
    let row = if row >= 14 + n { row - n } else { row };
    let back = matches!(act, Act::PressBack);
    match (row, act) {
        (1, _) if press => overlays::change(o, |x| x.visible = !x.visible),
        (2, _) if press => overlays::change(o, |x| x.pose.position_anchor = x.pose.position_anchor.next(back)),
        (3, _) if press => overlays::change(o, |x| x.pose.rotation_anchor = x.pose.rotation_anchor.next(back)),
        (4, _) if press => overlays::change(o, |x| x.pose.aimed = !x.pose.aimed),
        // Visor steps position by 0.002.
        (5..=7, Act::Slide(t)) => overlays::change(o, |x| {
            let v = ((t.clamp(0.0, 1.0) * 2.0 - 1.0) * OFFSET_RANGE / 0.002).round() * 0.002;
            match row {
                5 => x.pose.offset.x = v,
                6 => x.pose.offset.y = v,
                _ => x.pose.offset.z = v,
            }
        }),
        (8..=10, Act::Slide(t)) => overlays::change(o, |x| {
            let mut e = overlay_euler(x.pose.rotation);
            e[row - 8] = (t.clamp(0.0, 1.0) * 360.0 - 180.0).round();
            x.pose.rotation = overlays::rotation_zyx(glam::Vec3::from(e.map(f32::to_radians)));
        }),
        (11, Act::Slide(t)) => overlays::change(o, |x| {
            let s = SCALE_RANGE.0 + t.clamp(0.0, 1.0) * (SCALE_RANGE.1 - SCALE_RANGE.0);
            x.pose.scale = (s * 100.0).round() / 100.0;
        }),
        // Move by hand (`setHandDragging`): a second press drops it, as its trigger does.
        (12, _) if press => match horizon_vr::overlay_carried() {
            Some(_) => horizon_vr::stop_carry(),
            None => horizon_vr::start_carry(o),
        },
        (13, _) if press => horizon_vr::overlay_to_view(o),
        (14, _) if press => {
            horizon_vr::end_carry();
            overlays::reset(o);
        }
        // Leaving drops an unsaved move, as Visor's `onClose`.
        (15, _) if press => {
            horizon_vr::end_carry();
            return 1;
        }
        _ => {}
    }
    page
}

fn onoff(v: bool) -> Label {
    Label::Key(if v { "options.on" } else { "options.off" })
}

/// A world scale slider position (0..1) as the scale: 0.1 to 100, logarithmic.
fn scale_of(t: f32) -> f32 {
    let s = 10f32.powf(t * 3.0 - 1.0);
    (s * 100.0).round() / 100.0
}

fn slider_of_scale(s: f32) -> f32 {
    ((s.clamp(0.1, 100.0).log10() + 1.0) / 3.0).clamp(0.0, 1.0)
}

impl Page for VrPage {
    fn id(&self) -> &'static str {
        "horizon-vr.settings"
    }
    fn title(&self) -> &'static str {
        "vivecraft.options.screen.main"
    }
    fn place(&self) -> Place {
        Place::Pause
    }
    /// Visor's `settingsTextScale` (0.85), in Visor Mode.
    fn text_scale(&self) -> f32 {
        let s = vr_settings();
        if s.visor { s.settings_text_scale } else { 1.0 }
    }
    fn rows(&self, rows: &mut Vec<Row>) {
        let s = vr_settings();
        if overlay_rows(self.overlays.load(Ordering::Relaxed), &self.overlay_ui, rows) || preset_rows(&self.presets, rows) {
            return;
        }
        if self.keyboard_layouts_open.load(Ordering::Relaxed) {
            rows.push(Row::Heading(KEYBOARD_LAYOUTS_TITLE));
            rows.extend(
                LAYOUT_LABELS.iter().enumerate().map(|(i, &label)| Row::Toggle {
                    label,
                    on: s.keyboard_layouts & (1 << i) != 0,
                }),
            );
            rows.push(Row::text(horizon_client::lang::get(KEYBOARD_LAYOUTS_NOTE)).quiet());
            rows.push(Row::button("visor.button.load_defaults").half());
            rows.push(Row::button("gui.back").half());
            return;
        }
        let free = match s.free_move {
            FreeMove::Controller => "vivecraft.options.freemove.controller",
            FreeMove::Hmd => "vivecraft.options.freemove.hmd",
            FreeMove::RunInPlace => "vivecraft.options.freemove.runinplace",
        };
        let inc = if s.rotation_increment == 0.0 {
            Label::Key("vivecraft.options.rotationincrement.smooth")
        } else {
            Label::Value(format!("{}°", s.rotation_increment))
        };
        for (i, label) in ROWS.iter().copied().enumerate() {
            if i == TREADMILL_SPEED_ROW && !s.treadmill_enabled {
                continue;
            }
            rows.push(match i {
                KEYBOARD_LAYOUTS_ROW | OVERLAYS_ROW | PRESETS_ROW => Row::button(label),
                SETTINGS_TEXT_SCALE_ROW => Row::Slider {
                    label,
                    value: nearest(&TEXT_SCALES, s.settings_text_scale) as f32 / (TEXT_SCALES.len() - 1) as f32,
                    text: Label::Value(s.settings_text_scale.to_string()),
                },
                GRAPHICS_API_ROW => Row::Cycle {
                    label,
                    value: Label::Key(["visor.options.enums.GraphicsApi.AUTO", "visor.options.enums.GraphicsApi.OPENGL", "visor.options.enums.GraphicsApi.VULKAN"][usize::from(s.graphics_api).min(2)]),
                },
                SCALING_FILTER_ROW => Row::Cycle {
                    label,
                    value: Label::Key(["visor.options.enums.ScalingFilter.LANCZOS", "visor.options.enums.ScalingFilter.MITCHELL", "visor.options.enums.ScalingFilter.BILINEAR"][usize::from(s.scaling_filter).min(2)]),
                },
                0 => Row::Cycle { label, value: Label::Key(free) },
                1 => Row::Cycle { label, value: inc.clone() },
                2 => Row::Slider {
                    label,
                    value: slider_of_scale(s.world_scale),
                    text: Label::Value(format!("{:.2}x", s.world_scale)),
                },
                11 => Row::Cycle {
                    label,
                    value: Label::Key(if s.hud_head { "vivecraft.options.hudlock.head" } else { "vivecraft.options.hudlock.wrist" }),
                },
                12 => Row::Cycle {
                    label,
                    value: Label::Key(if s.radial_hold { "vivecraft.options.radialmode.hold" } else { "vivecraft.options.radialmode.toggle" }),
                },
                16 => Row::Slider {
                    label,
                    value: (s.camera_fov - 30.0) / 80.0,
                    text: Label::Value(format!("{:.0}°", s.camera_fov)),
                },
                19 => Row::Cycle {
                    label,
                    value: Label::Key(match s.mirror {
                        Mirror::FirstPerson => "vivecraft.options.mirror.first_person",
                        Mirror::ThirdPerson => "vivecraft.options.mirror.third_person",
                        Mirror::MixedReality => "vivecraft.options.mirror.mixed_reality",
                        Mirror::Off => "vivecraft.options.mirror.off",
                        Mirror::Gui => "vivecraft.options.mirror.gui",
                        Mirror::Cropped => "vivecraft.options.mirror.cropped",
                        Mirror::Single => "vivecraft.options.mirror.single",
                        Mirror::Dual => "vivecraft.options.mirror.dual",
                    }),
                },
                27..=30 => {
                    let (v, lo, hi) = match i {
                        27 => (s.room_sneak_threshold, 0.5, 1.0),
                        28 => (s.room_crawl_threshold, 0.3, 0.9),
                        29 => (s.room_jump_threshold, 1.0, 1.2),
                        _ => (s.swing_speed_threshold, 0.5, 6.0),
                    };
                    Row::Slider { label, value: (v - lo) / (hi - lo), text: Label::Value(format!("{v:.2}")) }
                }
                32 => Row::Cycle { label, value: Label::Key(s.rotation_mode.label()) },
                MOVEMENT_MODE_ROW => Row::Cycle {
                    label,
                    value: Label::Key(if s.movement_teleport {
                        "visor.options.enums.MovementMode.TELEPORT"
                    } else {
                        "visor.options.enums.MovementMode.CONTROLLER"
                    }),
                },
                33 => Row::Cycle { label, value: Label::Key(s.rotation_fly_mode.label()) },
                34 => Row::Slider {
                    label,
                    value: (s.smooth_sensitivity - 0.01) / 0.19,
                    text: Label::Value(format!("{:.2}", s.smooth_sensitivity)),
                },
                37 => Row::Slider {
                    label,
                    value: (s.sprint_threshold - 0.1) / 0.9,
                    text: Label::Value(format!("{:.2}", s.sprint_threshold)),
                },
                44 => Row::Cycle {
                    label,
                    value: Label::Key(if s.height_mode == HeightMode::RealSize { "visor.options.enum.height_mode.real_size" } else { "visor.options.enum.height_mode.match_model" }),
                },
                45 => Row::Cycle {
                    label,
                    value: Label::Key(if s.height_adjustment == HeightAdjustment::WorldScale {
                        "visor.options.enum.height_adjustment.world_scale"
                    } else {
                        "visor.options.enum.height_adjustment.camera_offset"
                    }),
                },
                46 => Row::Cycle {
                    label,
                    value: Label::Key(if s.height_imperial { "visor.options.enum.height_units.imperial" } else { "visor.options.enum.height_units.metric" }),
                },
                48 => {
                    let all = super::vr_height::entries(s.height_imperial);
                    let h = super::vr_height::full_height();
                    let i = nearest(&all, h);
                    Row::Slider {
                        label,
                        value: i as f32 / (all.len() - 1).max(1) as f32,
                        text: Label::Value(super::vr_height::format(h, s.height_imperial)),
                    }
                }
                49 => Row::Cycle { label, value: Label::Key("visor.options.vr_body.height.measure.go") },
                59 => Row::button(label),
                TREADMILL_SPEED_ROW => Row::Slider {
                    label,
                    value: nearest(&TREADMILL_SPEEDS, s.treadmill_speed_scale) as f32 / (TREADMILL_SPEEDS.len() - 1) as f32,
                    text: Label::Value(format!("x{:.2}", s.treadmill_speed_scale)),
                },
                64 => Row::Slider {
                    label,
                    value: s.mr_fov / 150.0,
                    text: Label::Value(format!("{:.0}°", s.mr_fov)),
                },
                56 => Row::Slider {
                    label,
                    value: s.third_person_fov / 150.0,
                    text: Label::Value(format!("{:.0}°", s.third_person_fov)),
                },
                54 => Row::Slider {
                    label,
                    value: nearest(&SCALES, s.render_scale) as f32 / (SCALES.len() - 1) as f32,
                    text: Label::Value(format!("{:.0}%", s.render_scale * 100.0)),
                },
                55 => Row::Cycle { label, value: Label::Key(if s.mirror_eye_right { "visor.options.enum.eye.right" } else { "visor.options.enum.eye.left" }) },
                51 | 52 => {
                    let (all, v, unit): (&[f32], f32, &str) =
                        if i == 51 { (&RADII, s.hotbar_center_radius, "") } else { (&MARGINS, s.hotbar_hysteresis, "°") };
                    Row::Slider {
                        label,
                        value: nearest(all, v) as f32 / (all.len() - 1) as f32,
                        text: Label::Value(format!("{v:.0}{unit}")),
                    }
                }
                _ => Row::Cycle { label, value: onoff(self.flag(&s, i)) },
            });
        }
    }
    fn act(&self, row: usize, act: Act) {
        let page = self.overlays.load(Ordering::Relaxed);
        if page != 0 {
            self.overlays.store(overlay_act(page, &self.overlay_ui, row, act), Ordering::Relaxed);
            return;
        }
        if row == OVERLAYS_ROW && matches!(act, Act::Press | Act::PressBack) {
            self.overlays.store(1, Ordering::Relaxed);
            return;
        }
        if preset_act(&self.presets, row, act.clone()) {
            return;
        }
        if row == PRESETS_ROW && matches!(act, Act::Press | Act::PressBack) {
            self.presets.lock().unwrap_or_else(|e| e.into_inner()).open = true;
            return;
        }
        if self.keyboard_layouts_open.load(Ordering::Relaxed) {
            if matches!(act, Act::Press | Act::PressBack) {
                let count = LAYOUT_LABELS.len();
                if (1..=count).contains(&row) {
                    change(|s| s.keyboard_layouts ^= 1 << (row - 1));
                } else if row == count + 2 {
                    change(|s| s.keyboard_layouts = VrSettings::default().keyboard_layouts);
                } else if row == count + 3 {
                    self.keyboard_layouts_open.store(false, Ordering::Relaxed);
                }
            }
            return;
        }
        if row == KEYBOARD_LAYOUTS_ROW && matches!(act, Act::Press | Act::PressBack) {
            self.keyboard_layouts_open.store(true, Ordering::Relaxed);
            return;
        }
        let back = matches!(act, Act::PressBack);
        change(|s| match (row, act) {
            (2, Act::Slide(t)) => s.world_scale = scale_of(t),
            (27..=30, Act::Slide(t)) => {
                let t = t.clamp(0.0, 1.0);
                let step = |lo: f32, hi: f32| ((lo + t * (hi - lo)) * 100.0).round() / 100.0;
                match row {
                    27 => s.room_sneak_threshold = step(0.5, 1.0),
                    28 => s.room_crawl_threshold = step(0.3, 0.9),
                    29 => s.room_jump_threshold = step(1.0, 1.2),
                    _ => s.swing_speed_threshold = step(0.5, 6.0),
                }
            }
            (32, Act::Press | Act::PressBack) => s.rotation_mode = s.rotation_mode.next(back),
            (MOVEMENT_MODE_ROW, Act::Press | Act::PressBack) => s.movement_teleport = !s.movement_teleport,
            (33, Act::Press | Act::PressBack) => s.rotation_fly_mode = s.rotation_fly_mode.next(back),
            (56, Act::Slide(t)) => s.third_person_fov = (t.clamp(0.0, 1.0) * 150.0).round(),
            (TREADMILL_SPEED_ROW, Act::Slide(t)) => {
                s.treadmill_speed_scale = TREADMILL_SPEEDS[(t.clamp(0.0, 1.0) * 9.0).round() as usize]
            }
            (64, Act::Slide(t)) => s.mr_fov = (t.clamp(0.0, 1.0) * 150.0).round(),
            (59, Act::Press | Act::PressBack) => super::vr_third_camera::vr_reposition_camera(),
            (54, Act::Slide(t)) => s.render_scale = SCALES[(t.clamp(0.0, 1.0) * 23.0).round() as usize],
            (55, Act::Press | Act::PressBack) => s.mirror_eye_right = !s.mirror_eye_right,
            (SETTINGS_TEXT_SCALE_ROW, Act::Slide(t)) => {
                s.settings_text_scale = TEXT_SCALES[(t.clamp(0.0, 1.0) * (TEXT_SCALES.len() - 1) as f32).round() as usize]
            }
            (GRAPHICS_API_ROW, Act::Press | Act::PressBack) => s.graphics_api = (s.graphics_api + if back { 2 } else { 1 }) % 3,
            (SCALING_FILTER_ROW, Act::Press | Act::PressBack) => s.scaling_filter = (s.scaling_filter + if back { 2 } else { 1 }) % 3,
            (51, Act::Slide(t)) => s.hotbar_center_radius = RADII[(t.clamp(0.0, 1.0) * 8.0).round() as usize],
            (52, Act::Slide(t)) => s.hotbar_hysteresis = MARGINS[(t.clamp(0.0, 1.0) * 5.0).round() as usize],
            (34, Act::Slide(t)) => s.smooth_sensitivity = ((0.01 + t.clamp(0.0, 1.0) * 0.19) * 100.0).round() / 100.0,
            (37, Act::Slide(t)) => s.sprint_threshold = ((0.1 + t.clamp(0.0, 1.0) * 0.9) * 100.0).round() / 100.0,
            (44, Act::Press | Act::PressBack) => {
                s.height_mode = if s.height_mode == HeightMode::RealSize { HeightMode::MatchModel } else { HeightMode::RealSize }
            }
            (45, Act::Press | Act::PressBack) => {
                s.height_adjustment = if s.height_adjustment == HeightAdjustment::WorldScale {
                    HeightAdjustment::CameraOffset
                } else {
                    HeightAdjustment::WorldScale
                }
            }
            (46, Act::Press | Act::PressBack) => s.height_imperial = !s.height_imperial,
            (48, Act::Slide(t)) => {
                let all = super::vr_height::entries(s.height_imperial);
                let i = (t.clamp(0.0, 1.0) * (all.len() - 1) as f32).round() as usize;
                s.full_height = all[i.min(all.len() - 1)];
            }
            (49, Act::Press | Act::PressBack) => super::vr_height::start_measure(),
            (16, Act::Slide(t)) => s.camera_fov = (30.0 + t.clamp(0.0, 1.0) * 80.0).round(),
            (0, Act::Press | Act::PressBack) => {
                let all = [FreeMove::Controller, FreeMove::Hmd, FreeMove::RunInPlace];
                let i = all.iter().position(|m| *m == s.free_move).unwrap_or(0);
                s.free_move = all[(i + if back { 2 } else { 1 }) % 3];
            }
            (1, Act::Press | Act::PressBack) => {
                let n = INCREMENTS.len();
                let i = INCREMENTS.iter().position(|v| *v == s.rotation_increment).unwrap_or(3);
                s.rotation_increment = INCREMENTS[(i + if back { n - 1 } else { 1 }) % n];
            }
            (11, Act::Press | Act::PressBack) => s.hud_head = !s.hud_head,
            (12, Act::Press | Act::PressBack) => s.radial_hold = !s.radial_hold,
            (19, Act::Press | Act::PressBack) => {
                s.mirror = s.mirror.step(if back { Mirror::ALL.len() - 1 } else { 1 });
            }
            (i, Act::Press | Act::PressBack) => {
                if let Some(b) = Self::flag_mut(s, i) {
                    *b = !*b;
                }
            }
            _ => {}
        });
    }
}

impl VrPage {
    fn flag(&self, s: &VrSettings, i: usize) -> bool {
        let mut copy = *s;
        Self::flag_mut(&mut copy, i).is_some_and(|b| *b)
    }
    fn flag_mut(s: &mut VrSettings, i: usize) -> Option<&mut bool> {
        Some(match i {
            3 => &mut s.teleport,
            4 => &mut s.limited_teleport,
            5 => &mut s.jump,
            6 => &mut s.sneak,
            7 => &mut s.climb,
            8 => &mut s.swim,
            9 => &mut s.row,
            10 => &mut s.crawl,
            13 => &mut s.radial_repeat,
            14 => &mut s.walk_up_blocks,
            15 => &mut s.simulate_falling,
            17 => &mut s.seated,
            18 => &mut s.reverse_hands,
            20 => &mut s.osc_trackers,
            21 => &mut s.debug_device_axes,
            22 => &mut s.debug_player_axes,
            23 => &mut s.weapon_collision,
            24 => &mut s.crosshair,
            25 => &mut s.fov_reduction,
            26 => &mut s.visor,
            31 => &mut s.swing_in_creative,
            35 => &mut s.compatible_look_direction,
            36 => &mut s.auto_sprint,
            38 => &mut s.room_dismount_vehicle,
            39 => &mut s.room_consume,
            40 => &mut s.low_health_indicator,
            41 => &mut s.hit_indicator,
            42 => &mut s.freeze_effect,
            43 => &mut s.pumpkin_effect,
            47 => &mut s.height_auto,
            50 => &mut s.hotbar_hud_disabled,
            53 => &mut s.hotbar_slot_numbers,
            57 => &mut s.self_shadow,
            58 => &mut s.body_haptics,
            60 => &mut s.mr_render_hands,
            61 => &mut s.mr_grid,
            62 => &mut s.mr_first_person,
            63 => &mut s.mr_alpha_mask,
            65 => &mut s.keyboard_auto_layout,
            TREADMILL_ROW => &mut s.treadmill_enabled,
            FBT_ROW => &mut s.fbt,
            HAND_TRACKING_ROW => &mut s.hand_tracking,
            ROOM_CLIMB_ROW => &mut s.room_climb,
            _ => return None,
        })
    }
}

#[cfg(test)]
#[test]
fn vr_keyboard_layouts_page_opens_and_returns() {
    let page = VrPage {
        keyboard_layouts_open: AtomicBool::new(false),
        overlays: AtomicU8::new(0),
        presets: Mutex::new(PRESETS_CLOSED),
    overlay_ui: Mutex::new(OVERLAY_UI),
    };
    let mut rows = Vec::new();
    page.rows(&mut rows);
    let entry = rows
        .iter()
        .position(|row| *row == Row::button(KEYBOARD_LAYOUTS_BUTTON))
        .unwrap();
    page.act(entry, Act::Press);

    rows.clear();
    page.rows(&mut rows);
    assert_eq!(rows.first(), Some(&Row::Heading(KEYBOARD_LAYOUTS_TITLE)));
    assert_eq!(
        rows.iter().filter(|row| matches!(row, Row::Toggle { .. })).count(),
        super::vr_keyboard::LAYOUTS.len()
    );
    let back = rows
        .iter()
        .position(|row| *row == Row::button("gui.back").half())
        .unwrap();
    page.act(back, Act::Press);
    rows.clear();
    page.rows(&mut rows);
    assert_eq!(rows.get(entry), Some(&Row::button(KEYBOARD_LAYOUTS_BUTTON)));
}

#[cfg(test)]
#[test]
fn vr_overlay_editor_pages_navigate() {
    let mut rows = Vec::new();
    let oui = Mutex::new(OVERLAY_UI);
    assert!(overlay_rows(1, &oui, &mut rows));
    let n = overlays::all().len();
    assert_eq!(rows.len(), n + 3);
    // HUD's editor, back to the list, back to settings.
    assert_eq!(overlay_act(1, &oui, 1, Act::Press), 2);
    rows.clear();
    overlay_rows(2, &oui, &mut rows);
    // The pose rows, General's HUD layer and the region's four, then Load defaults and Back.
    assert_eq!(rows.len(), 17 + 2 + 5);
    assert_eq!(rows[15], Row::Heading("visor.overlay.options.general"));
    assert_eq!(rows[17], Row::Heading("visor.overlay.options.screen_region"));
    assert_eq!(rows[23], Row::button("gui.back").half());
    assert_eq!(overlay_act(2, &oui, 23, Act::Press), 1);
    // Create Overlay: its page, a name, back without creating (that writes a file).
    assert_eq!(overlay_act(1, &oui, n + 1, Act::Press), 1);
    rows.clear();
    overlay_rows(1, &oui, &mut rows);
    assert_eq!(rows[3], Row::button("visor.overlay.options.overlays.create_overlay.create").active(false));
    overlay_act(1, &oui, 2, Act::Edit("Jump".into()));
    rows.clear();
    overlay_rows(1, &oui, &mut rows);
    assert_eq!(rows[3], Row::button("visor.overlay.options.overlays.create_overlay.create").active(true));
    assert_eq!(overlay_act(1, &oui, 4, Act::Press), 1);
    assert!(!oui.lock().unwrap().creating);
    assert_eq!(overlay_act(1, &oui, n + 2, Act::Press), 0);
    // Presets: pick Hand HUD, open Create, back to Custom, back closes (no Apply or Confirm
    // here: they write files).
    let ui = Mutex::new(PRESETS_CLOSED);
    rows.clear();
    assert!(!preset_rows(&ui, &mut rows));
    ui.lock().unwrap().open = true;
    assert!(preset_rows(&ui, &mut rows));
    assert_eq!(rows.len(), 2 + PRESETS.len() + 3);
    assert!(preset_act(&ui, 3, Act::Press));
    assert_eq!(ui.lock().unwrap().pick, 1);
    assert!(preset_act(&ui, 1, Act::Press));
    let create = preset_page(&ui.lock().unwrap())
        .iter()
        .position(|(_, a)| *a == Some(PresetAct::Tab(PresetTab::Create)))
        .unwrap();
    assert!(preset_act(&ui, create, Act::Press));
    assert!(preset_act(&ui, 2, Act::Edit("ab".into())));
    assert!(preset_act(&ui, 5, Act::Press));
    rows.clear();
    preset_rows(&ui, &mut rows);
    // Two characters: Confirm stays off until a third.
    assert_eq!(rows[7], Row::button("visor.options.presets.confirm_creation").half().active(false));
    assert!(preset_act(&ui, 2, Act::Edit("abc".into())));
    rows.clear();
    preset_rows(&ui, &mut rows);
    assert_eq!(rows[7], Row::button("visor.options.presets.confirm_creation").half());
    assert!(preset_act(&ui, 8, Act::Press));
    assert_eq!(ui.lock().unwrap().tab, PresetTab::Custom);
    let close = preset_page(&ui.lock().unwrap()).iter().position(|(_, a)| *a == Some(PresetAct::Close)).unwrap();
    assert!(preset_act(&ui, close, Act::Press));
    assert!(!ui.lock().unwrap().open);
    // ZYX Euler round trip.
    let e = overlay_euler(overlays::rotation_zyx(glam::Vec3::new(0.3, 0.5, -0.2)));
    assert!((e[0] - 0.3f32.to_degrees()).abs() < 0.01 && (e[2] + 0.2f32.to_degrees()).abs() < 0.01);
}

/// Vivecraft's English names for the rows (its `assets/vivecraft/lang/en_us.json` wording).
static LANG: &horizon_hooks::lang::Files = &[("en_us", r#"{
"visor.screen.pause_menu.title": "Game Menu",
"visor.screen.vr_inactive.title": "Your VR is inactive, please put on your headset",
"visor.screen.vr_inactive.button.exit_vr": "Exit VR mode",
"visor.screen.pause_menu.tab.main": "Main",
"visor.screen.pause_menu.tab.commands": "Commands",
"visor.screen.pause_menu.tab.tools": "Tools",
"visor.screen.pause_menu.button.inventory": "Inventory",
"visor.screen.pause_menu.button.measure_height": "Calibrate Height",
"visor.screen.pause_menu.button.keyboard": "Keyboard",
"visor.screen.pause_menu.button.chat": "Chat",
"visor.screen.pause_menu.button.pause_menu": "Pause Menu",
"visor.screen.pause_menu.button.vr_settings": "VR Settings",
"visor.screen.pause_menu.button.survival": "Survival",
"visor.screen.pause_menu.button.creative": "Creative",
"visor.screen.pause_menu.button.spectator": "Spectator",
"visor.screen.pause_menu.button.adventure": "Adventure",
"visor.screen.pause_menu.button.dawn": "Dawn",
"visor.screen.pause_menu.button.noon": "Noon",
"visor.screen.pause_menu.button.dusk": "Dusk",
"visor.screen.pause_menu.button.night": "Night",
"visor.screen.pause_menu.button.clear": "Clear",
"visor.screen.pause_menu.button.rain": "Rain",
"visor.screen.pause_menu.button.thunder": "Thunder",
"visor.screen.pause_menu.button.hitboxes": "Hitboxes",
"visor.screen.pause_menu.button.chunk_borders": "Chunk Borders",
"visor.screen.pause_menu.button.reload_chunks": "Reload Chunks",
"visor.screen.pause_menu.button.clear_chat": "Clear Chat",
"visor.screen.pause_menu.section.game_mode": "GAME MODE",
"visor.screen.pause_menu.section.time": "TIME",
"visor.screen.pause_menu.section.weather": "WEATHER",
"visor.messages.height_measure_countdown": "Stand straight… %s",
"vivecraft.options.screen.main": "VR Settings",
"vivecraft.options.FREEMOVE_MODE": "Free Move Type",
"vivecraft.options.freemove.controller": "Controller",
"vivecraft.options.freemove.hmd": "HMD",
"vivecraft.options.freemove.runinplace": "Run In Place",
"vivecraft.options.WORLD_ROTATION_INCREMENT": "Rotation Increment",
"vivecraft.options.rotationincrement.smooth": "Smooth",
"vivecraft.options.WORLD_SCALE": "World Scale",
"vivecraft.options.TELEPORT": "Teleport",
"vivecraft.options.LIMIT_TELEPORT": "Limit in Survival",
"vivecraft.options.REALISTIC_JUMP": "Roomscale Jumping",
"vivecraft.options.REALISTIC_SNEAK": "Roomscale Sneaking",
"vivecraft.options.REALISTIC_CLIMB": "Roomscale Climbing",
"visor.options.immersion.room_climb": "Visor Room Climbing",
"visor.options.movement.mode": "Movement",
"visor.options.enums.MovementMode.CONTROLLER": "Controller",
"visor.options.enums.MovementMode.TELEPORT": "Teleport",
"visor.options.main.overlay_settings": "Setup Overlays (VR)",
"visor.overlay.hud.name": "HUD",
"visor.overlay.chat.name": "Chat",
"visor.overlay.movement_state.name": "Movement State",
"visor.overlay.options.visibility": "Visibility",
"visor.overlay.options.pose.position": "Position",
"visor.overlay.options.pose.rotation": "Rotation",
"visor.overlay.options.pose.scale": "Scale",
"visor.overlay.options.pose.aimed": "Rotation Aimed",
"visor.overlay.options.pose.drag": "Move by Hand",
"visor.options.presets.button": "Presets",
"visor.options.presets.apply_preset": "Apply",
"visor.options.presets.built_in": "Built-in",
"visor.options.presets.custom": "Custom",
"visor.options.presets.create_preset": "Create Preset",
"visor.options.presets.presets_folder": "Presets Folder",
"visor.options.presets.id": "Id",
"visor.options.presets.name": "Name",
"visor.options.presets.description": "Description",
"visor.options.presets.specify_settings": "Settings to save",
"visor.options.presets.saved_settings": "Saved settings",
"visor.options.presets.confirm_creation": "Confirm",
"visor.options.presets.remove": "Remove",
"visor.options.presets.confirm_remove": "Confirm",
"visor.options.presets.settings_type.general": "General",
"visor.options.presets.settings_type.overlays": "Overlays",
"visor.options.presets.types.defaults.name": "Defaults",
"visor.options.presets.types.defaults.description": "The preset with default settings for everything",
"visor.options.presets.types.defaults_hand_hud.name": "Defaults: Hand HUD",
"visor.options.presets.types.defaults_hand_hud.description": "The defaults preset alternative with HUD elements attached to hand",
"visor.overlay.options.pose.teleport": "Bring to View",
"visor.overlay.template.button.name": "Button",
"visor.overlay.options.general": "General",
"visor.overlay.property.hud_layer": "HUD layer",
"visor.overlay.options.screen_region": "Screen region",
"visor.overlay.options.screen_region.x": "Region X",
"visor.overlay.options.screen_region.y": "Region Y",
"visor.overlay.options.screen_region.width": "Region width",
"visor.overlay.options.screen_region.height": "Region height",
"visor.overlay.options.misc": "Miscellaneous",
"visor.overlay.options.misc.update_options": "Update Options",
"visor.button.tick": "Tick",
"visor.button.frame": "Frame",
"visor.overlay.options.identity": "Identity",
"visor.overlay.options.overlays.create_overlay.type_description": "Description",
"visor.overlay.options.overlays.create_overlay.type_icon_path": "Icon",
"visor.overlay.template.hud.name": "HUD",
"visor.overlay.options.overlays.remove": "Remove",
"visor.overlay.options.overlays.confirm_remove": "Confirm remove",
"visor.overlay.options.overlays.create_overlay": "Create Overlay",
"visor.overlay.options.overlays.create_overlay.type_name": "Name",
"visor.overlay.options.overlays.create_overlay.select_template": "Template",
"visor.overlay.options.overlays.create_overlay.create": "Create",
"visor.overlay.options.button_template": "Button",
"visor.overlay.options.button_template.width": "Width",
"visor.overlay.options.button_template.height": "Height",
"visor.overlay.options.button_template.key": "Key",
"visor.overlay.options.button_template.color": "Background Color",
"visor.overlay.options.button_template.fill_color": "Color",
"visor.overlay.options.button_template.hover_color": "Hover",
"visor.overlay.options.button_template.text_color": "Text color",
"visor.overlay.options.button_template.text": "Text",
"visor.overlay.options.button_template.texture": "Texture",
"visor.overlay.options.button_template.hover_texture": "Hover Texture",
"visor.overlay.options.button_template.visible": "Visible",
"visor.overlay.options.button_template.visible.world": "In-Game",
"visor.overlay.options.button_template.visible.always": "Always",
"visor.overlay.options.button_template.mode": "Mode",
"visor.overlay.options.button_template.action": "Action",
"visor.overlay.options.button_template.action.key": "Key",
"visor.overlay.options.button_template.action.command": "Command",
"visor.overlay.options.button_template.action.overlay_visibility": "Overlays",
"visor.overlay.options.button_template.action.vr_action": "VR Action",
"visor.overlay.options.button_template.command": "Command",
"visor.overlay.options.button_template.overlays.title": "Toggle overlays",
"visor.overlay.options.button_template.overlays.state.none": "None",
"visor.overlay.options.button_template.overlays.state.toggle": "Toggle",
"visor.overlay.options.button_template.overlays.state.show": "Show",
"visor.overlay.options.button_template.overlays.state.hide": "Hide",
"visor.overlay.options.button_template.vr_action.unknown": "Unknown action",
"visor.options.enums.PoseAnchor.NONE": "None",
"visor.options.enums.PoseAnchor.HMD": "HMD",
"visor.options.enums.PoseAnchor.MAIN_HAND": "Main Hand",
"visor.options.enums.PoseAnchor.OFFHAND": "Offhand",
"vivecraft.options.REALISTIC_SWIM": "Roomscale Swimming",
"vivecraft.options.REALISTIC_ROW": "Roomscale Rowing",
"vivecraft.options.ALLOW_CRAWLING": "Roomscale Crawling",
"vivecraft.options.HUD_LOCK_TO": "HUD Locked To",
"vivecraft.options.hudlock.wrist": "Wrist",
"vivecraft.options.hudlock.head": "Head",
"vivecraft.options.RADIAL_MODE": "Radial Menu Mode",
"vivecraft.options.radialmode.hold": "Hold",
"vivecraft.options.radialmode.toggle": "Press",
"vivecraft.options.RADIAL_REPEAT": "Radial Repeat",
"vivecraft.options.WALK_UP_BLOCKS": "Walk Up Blocks",
"vivecraft.options.SIMULATE_FALLING": "Simulate Falling",
"vivecraft.options.HANDHELD_CAMERA_FOV": "Camera FOV",
"vivecraft.options.SEATED": "Seated Mode",
"vivecraft.options.REVERSE_HANDS": "Reverse Hands",
"vivecraft.options.MIRROR_DISPLAY": "Desktop Mirror",
"vivecraft.options.mirror.first_person": "First Person",
"vivecraft.options.mirror.third_person": "Third Person (Camera)",
"vivecraft.options.mirror.mixed_reality": "Mixed Reality",
"vivecraft.options.mirror.off": "OFF",
"vivecraft.options.mirror.gui": "GUI",
"vivecraft.options.mirror.cropped": "Cropped",
"vivecraft.options.mirror.single": "Single",
"vivecraft.options.mirror.dual": "Dual",
"vivecraft.options.OSC_TRACKERS": "OSC Trackers (port 9000)",
"vivecraft.options.RENDER_DEBUG_DEVICE_AXES": "Local Device Axes",
"vivecraft.options.RENDER_DEBUG_PLAYER_AXES": "Remote Device Axes",
"vivecraft.options.WEAPON_COLLISION": "Weapon Collision (Swing to Mine)",
"vivecraft.options.crosshair": "Crosshair",
"vivecraft.options.FOV_REDUCTION": "Comfort Vignette",
"horizon.vr.visor": "Visor Mode",
"visor.options.immersion.advanced.room_sneak.threshold": "Sneak Threshold",
"visor.options.immersion.advanced.room_crawl.threshold": "Crawl Threshold",
"visor.options.immersion.advanced.room_jump.threshold": "Jump Threshold",
"visor.options.immersion.advanced.swing.speed_threshold": "Swing Threshold",
"visor.options.immersion.advanced.swing.in_creative": "Swing In Creative",
"visor.options.movement.rotation_mode": "Rotation",
"visor.options.movement.rotation_fly_mode": "Rotation Fly",
"visor.options.movement.world_rotation.smooth_sensitivity": "Smooth rotation",
"visor.options.movement.compatible_look_direction": "Compatible Look",
"visor.options.movement.auto_sprint": "Auto Sprint",
"visor.options.movement.sprintThreshold": "Sprint Threshold",
"visor.options.immersion.room_dismount_vehicle": "Dismount vehicle",
"visor.options.immersion.room_consume": "Consume",
"visor.options.rendering.effects.eye_effects.low_health_indicator": "Health Indicator",
"visor.options.rendering.effects.eye_effects.hit_indicator": "Hit Indicator",
"visor.options.rendering.effects.eye_effects.freeze": "Freeze Effect",
"visor.options.rendering.effects.eye_effects.pumpkin": "Pumpkin Effect",
"visor.options.vr_body.height.mode": "Height Mode",
"visor.options.vr_body.height.adjustment": "Adjustment",
"visor.options.vr_body.height.units": "Units",
"visor.options.vr_body.height.auto": "Auto Height",
"visor.options.vr_body.height.standing": "Your Height",
"visor.options.vr_body.height.measure": "Measure Height",
"visor.options.vr_body.height.measure.go": "Stand straight (3 s)",
"visor.options.gui.hotbar.hud_disabled": "Disable in HUD",
"visor.options.gui.hotbar.center_radius": "Center radius",
"visor.options.gui.hotbar.hysteresis_margin": "Hysteresis",
"visor.options.gui.hotbar.slot_numbers": "Slot numbers",
"visor.options.rendering.render_scale": "Render Scale",
"visor.options.rendering.mirror_eye": "Mirror Eye",
"visor.options.rendering.third_person.fov": "Third Person FOV",
"visor.options.rendering.effects.self_shadow": "Self Shadow",
"visor.options.rendering.third_person.reposition_camera": "Reposition camera",
"visor.messages.height_auto_hint": "Stand up straight for a moment so Visor can measure your height.",
"visor.messages.height_auto_set": "Height set to %s. You can adjust it in VR Settings -> VR Body",
"visor.messages.height_measured": "Height measured: %s",
"visor.messages.height_calibration_failed": "Height measurement failed: headset pose unavailable. Make sure your headset is on and tracking, then try again.",
"visor.options.rendering.mixed_reality.fov": "FOV",
"visor.options.gui.keyboard.auto_layout": "Auto Keyboard",
"visor.options.movement.treadmill.enabled": "Treadmill",
"visor.options.movement.treadmill.speed_scale": "Treadmill Speed",
"visor.options.vr_body.fbt": "FBT",
"visor.options.vr_body.hand_tracking": "Hand Tracking",
"visor.options.controls.keyboard_layouts.button": "Keyboard Layouts...",
"visor.options.controls.keyboard_layouts.title": "Keyboard layouts",
"visor.options.controls.keyboard_layouts.always_enabled": "If all layouts are off, English (US) is used as fallback",
"visor.button.load_defaults": "Load Defaults",
"horizon.vr.keyboard_layout.english": "English",
"horizon.vr.keyboard_layout.russian": "Russian",
"horizon.vr.keyboard_layout.ukrainian": "Ukrainian",
"horizon.vr.keyboard_layout.german": "German",
"horizon.vr.keyboard_layout.french": "French",
"horizon.vr.keyboard_layout.spanish": "Spanish",
"horizon.vr.keyboard_layout.italian": "Italian",
"horizon.vr.keyboard_layout.portuguese": "Portuguese",
"horizon.vr.keyboard_layout.hungarian": "Hungarian",
"visor.options.rendering.mixed_reality.alpha_mask": "Alpha Mask",
"visor.options.rendering.mixed_reality.with_first_person": "First Person",
"visor.options.rendering.mixed_reality.as_grid_2_x_2": "As 2x2 Grid",
"visor.options.rendering.mixed_reality.render_hands": "Render VR Hands",
"visor.options.vr_body.body_haptics": "Body Haptics",
"visor.options.enum.eye.left": "Left",
"visor.options.enum.eye.right": "Right",
"visor.options.enum.height_mode.match_model": "Match Model",
"visor.options.enum.height_mode.real_size": "Real Size",
"visor.options.enum.height_adjustment.world_scale": "World Scale",
"visor.options.enum.height_adjustment.camera_offset": "Camera Offset",
"visor.options.enum.height_units.metric": "Metric",
"visor.options.enum.height_units.imperial": "Imperial",
"visor.options.enum.rotation_mode.offhand": "Offhand",
"visor.options.enum.rotation_mode.main_hand": "Main Hand",
"visor.options.enum.rotation_mode.hmd": "HMD"
}"#)];

/// Visor's own `assets/visor/lang` files, every string its screens use.
static VISOR_LANG: &horizon_hooks::lang::Files = &[
    ("en_us", include_str!("visor_lang/en_us.json")),
    ("fr_fr", include_str!("visor_lang/fr_fr.json")),
    ("hu_hu", include_str!("visor_lang/hu_hu.json")),
    ("ru_ru", include_str!("visor_lang/ru_ru.json")),
    ("uk_ua", include_str!("visor_lang/uk_ua.json")),
];

/// Every settings row as `VrPage` shows it with none of its sub-pages open, indexed as `ROWS`
/// (the treadmill speed row is absent while the treadmill is off).
pub(crate) fn visor_rows() -> Vec<Row> {
    let page = &PAGE;
    let overlays = page.overlays.swap(0, Ordering::Relaxed);
    let keyboard = page.keyboard_layouts_open.swap(false, Ordering::Relaxed);
    let presets = std::mem::replace(&mut page.presets.lock().unwrap_or_else(|e| e.into_inner()).open, false);
    let mut rows = Vec::new();
    page.rows(&mut rows);
    page.overlays.store(overlays, Ordering::Relaxed);
    page.keyboard_layouts_open.store(keyboard, Ordering::Relaxed);
    page.presets.lock().unwrap_or_else(|e| e.into_inner()).open = presets;
    rows
}

/// Acts on `ROWS[row]` as `VrPage` does with none of its sub-pages open.
pub(crate) fn visor_act(row: usize, act: Act) {
    PAGE.act(row, act);
}

/// Closes every sub-page.
pub(crate) fn close_subs() {
    PAGE.overlays.store(0, Ordering::Relaxed);
    PAGE.keyboard_layouts_open.store(false, Ordering::Relaxed);
    PAGE.presets.lock().unwrap_or_else(|e| e.into_inner()).open = false;
}

/// `VRSettingsKeyboardLayouts.saveSelectedLayouts`: layout `i` on or off.
pub(crate) fn toggle_layout(i: usize) {
    change(|s| s.keyboard_layouts ^= 1 << i);
}

/// `VROptionsSet.loadDefaults`: these rows back to their defaults, saved.
pub(crate) fn reset_rows(rows: &[usize]) {
    let d = VrSettings::default();
    change(|s| {
        for &i in rows {
            if let Some(b) = VrPage::flag_mut(s, i) {
                *b = VrPage::flag(&PAGE, &d, i);
                continue;
            }
            match i {
                0 => s.free_move = d.free_move,
                1 => s.rotation_increment = d.rotation_increment,
                2 => s.world_scale = d.world_scale,
                11 => s.hud_head = d.hud_head,
                12 => s.radial_hold = d.radial_hold,
                16 => s.camera_fov = d.camera_fov,
                19 => s.mirror = d.mirror,
                27 => s.room_sneak_threshold = d.room_sneak_threshold,
                28 => s.room_crawl_threshold = d.room_crawl_threshold,
                29 => s.room_jump_threshold = d.room_jump_threshold,
                30 => s.swing_speed_threshold = d.swing_speed_threshold,
                32 => s.rotation_mode = d.rotation_mode,
                33 => s.rotation_fly_mode = d.rotation_fly_mode,
                34 => s.smooth_sensitivity = d.smooth_sensitivity,
                37 => s.sprint_threshold = d.sprint_threshold,
                44 => s.height_mode = d.height_mode,
                45 => s.height_adjustment = d.height_adjustment,
                46 => s.height_imperial = d.height_imperial,
                48 => s.full_height = d.full_height,
                51 => s.hotbar_center_radius = d.hotbar_center_radius,
                52 => s.hotbar_hysteresis = d.hotbar_hysteresis,
                54 => s.render_scale = d.render_scale,
                55 => s.mirror_eye_right = d.mirror_eye_right,
                56 => s.third_person_fov = d.third_person_fov,
                64 => s.mr_fov = d.mr_fov,
                KEYBOARD_LAYOUTS_ROW => s.keyboard_layouts = d.keyboard_layouts,
                MOVEMENT_MODE_ROW => s.movement_teleport = d.movement_teleport,
                TREADMILL_SPEED_ROW => s.treadmill_speed_scale = d.treadmill_speed_scale,
                SETTINGS_TEXT_SCALE_ROW => s.settings_text_scale = d.settings_text_scale,
                GRAPHICS_API_ROW => s.graphics_api = d.graphics_api,
                SCALING_FILTER_ROW => s.scaling_filter = d.scaling_filter,
                _ => {}
            }
        }
    });
}

/// Registers the settings' file, their page and their names. Before the game starts.
pub(crate) fn register() -> Result<(), horizon_hooks::TooLate> {
    horizon_hooks::settings::register(&STORE)?;
    horizon_hooks::pages::register(&PAGE)?;
    horizon_hooks::lang::register(VISOR_LANG)?;
    horizon_hooks::lang::register(LANG)?;
    push(vr_settings());
    Ok(())
}

/// Vivecraft's FOV reduction (`PostProcessRenderState`): how dark the eyes' edges are this frame,
/// 0 to 0.75. It closes in at 0.05 a tick while `moving` and opens at 0.01 a tick.
pub(crate) fn comfort_vignette(moving: bool) -> f32 {
    static STATE: Mutex<(f32, Option<std::time::Instant>)> = Mutex::new((0.0, None));
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let now = std::time::Instant::now();
    let ticks = s.1.map_or(0.0, |t| (now - t).as_secs_f32().min(0.1) * 20.0);
    s.1 = Some(now);
    let on = moving && vr_settings().fov_reduction;
    let step = if on { 0.05 } else { -0.01 };
    s.0 = (s.0 + step * ticks).clamp(0.0, 0.75);
    s.0
}

fn nearest(all: &[f32], h: f32) -> usize {
    (0..all.len()).min_by(|&a, &b| (all[a] - h).abs().total_cmp(&(all[b] - h).abs())).unwrap_or(0)
}

/// Store a measured or estimated full height (`VRClientSettings.setFullHeight`).
pub(crate) fn set_full_height(h: f32) {
    change(|s| s.full_height = h);
}
