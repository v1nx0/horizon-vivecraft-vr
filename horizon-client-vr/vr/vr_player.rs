//! Vivecraft's `VRPlayer` and `VRData`, ported from VivecraftMod (LGPL-3.0,
//! https://github.com/Vivecraft/VivecraftMod, `client_vr/gameplay/VRPlayer.java`, `client_vr/VRData.java`).
//!
//! The room (`roomOrigin`, `worldRotation`, `worldScale`) sits in the world: every tracked device's
//! world pose is the room's transform of its pose in the room (`horizon_vr::Room`). The player
//! follows the headset around the room (`doPlayerMoveInRoom`), the room follows the player when the
//! game moves them (`LocalPlayerVRMixin.move`/`setPos`), the right stick turns the room about the
//! head (`rotateOriginAround`), and the player looks where the main controller aims
//! (`doPermanentLookOverride`) while walking goes where the offhand controller points
//! (`freemoveDirection`, standing `FreeMove.CONTROLLER`).
use super::{Game, Screen};
use glam::Vec3;
use horizon_core::geometry::{Aabb, Axis, Vec3 as WVec3};
use horizon_vr::{Poses, Room};
use std::sync::{Mutex, MutexGuard};

/// `VRSettings` defaults the port follows.
pub(super) mod settings {
    use super::super::vr_settings::vr_settings;
    /// `worldRotationIncrement`: degrees per snap turn, 0 smooth.
    pub fn world_rotation_increment() -> f32 {
        vr_settings().rotation_increment
    }
    /// `walkUpBlocks`: roomscale steps up blocks.
    pub fn walk_up_blocks() -> bool {
        vr_settings().walk_up_blocks
    }
}

/// `VRCameraOverlaps`' `inBlockEffectStart`.
const WALL_REACH: f32 = 0.3;

/// `RenderHelper.distanceToNearestSolidBlockSurface` within [`WALL_REACH`].
fn nearest_solid(from: [f64; 3], solid: impl Fn([i32; 3]) -> bool) -> f32 {
    let reach = f64::from(WALL_REACH);
    let range = |k: usize| (from[k] - reach).floor() as i32..=(from[k] + reach).floor() as i32;
    let mut best = reach * reach;
    for x in range(0) {
        for y in range(1) {
            for z in range(2) {
                let off = [x, y, z].into_iter().zip(from).map(|(b, p)| {
                    let b = f64::from(b);
                    (b - p).max(p - b - 1.0).max(0.0).powi(2)
                });
                let distance: f64 = off.sum();
                if distance < best && solid([x, y, z]) {
                    best = distance;
                }
            }
        }
    }
    best.sqrt() as f32
}

#[cfg(test)]
#[test]
fn vr_walls_measure_to_the_nearest_solid_block() {
    let at = |from| nearest_solid(from, |b| b == [1, 0, 0]);
    assert!((at([0.9, 0.5, 0.5]) - 0.1).abs() < 1e-6);
    assert_eq!(at([1.5, 0.5, 0.5]), 0.0);
    assert_eq!(at([0.5, 0.5, 0.5]), WALL_REACH);
    assert_eq!(at([-0.5, -3.0, 0.5]), WALL_REACH);
}

/// One tick's tracking in the world: `VRData` (the room's transform of the tracked poses).
#[derive(Clone, Copy, Debug)]
pub(super) struct VrData {
    pub poses: Poses,
    pub room: Room,
}

impl VrData {
    fn pos(&self, p: Vec3) -> [f64; 3] {
        self.room.to_world(p)
    }
    pub fn hmd_pos(&self) -> [f64; 3] {
        self.pos(self.poses.hmd.translation())
    }
    pub fn hmd_dir(&self) -> Vec3 {
        self.room.dir_to_world(self.poses.hmd.direction())
    }
    /// `getController(c)`: the controller's aim, else the headset's.
    pub fn controller_pos(&self, c: usize) -> [f64; 3] {
        self.poses.aim[c].map_or(self.hmd_pos(), |p| self.pos(p.translation()))
    }
    pub fn controller_dir(&self, c: usize) -> Vec3 {
        self.poses.aim[c].map_or(self.hmd_dir(), |p| self.room.dir_to_world(p.direction()))
    }
    pub fn controller_tracked(&self, c: usize) -> bool {
        self.poses.aim[c].is_some()
    }
    /// A controller-local vector in the world (`VRDevicePose.getCustomVector`).
    pub fn controller_vector(&self, c: usize, axis: Vec3) -> Vec3 {
        let rotation = self.poses.aim[c].map_or(self.poses.hmd.rotation(), |p| p.rotation());
        self.room.turn() * rotation * axis
    }
    /// The grip, else the aim.
    pub fn hand_pos(&self, c: usize) -> [f64; 3] {
        self.poses.grip[c].map_or(self.controller_pos(c), |p| self.pos(p.translation()))
    }
    /// The head's pivot (`getHeadPivotOffset`): 10 cm below and behind the eyes, scaled.
    fn head_pivot_offset(&self, scale: f32) -> Vec3 {
        self.room.turn() * self.poses.hmd.rotation() * Vec3::new(0.0, -0.1 * scale, 0.1 * scale)
    }
    pub fn head_pivot(&self) -> [f64; 3] {
        let o = self.head_pivot_offset(self.room.scale);
        add(self.hmd_pos(), o)
    }
    /// `getNewHeadPivot`: the pivot with another room origin and scale.
    pub fn new_head_pivot(&self, origin: [f64; 3], scale: f32) -> [f64; 3] {
        let eye = self.hmd_pos();
        let moved = std::array::from_fn(|i| eye[i] - self.room.origin[i] + origin[i]);
        add(moved, self.head_pivot_offset(scale))
    }
    /// `getHeadRear`: 20 cm below and behind the eyes.
    pub fn head_rear(&self) -> [f64; 3] {
        let o = self.room.turn()
            * self.poses.hmd.rotation()
            * Vec3::new(0.0, -0.2 * self.room.scale, 0.2 * self.room.scale);
        add(self.hmd_pos(), o)
    }
    /// The headset's height above the room floor, in the room (meters).
    pub fn hmd_height(&self) -> f32 {
        self.poses.hmd.position[1]
    }
}

fn add(p: [f64; 3], v: Vec3) -> [f64; 3] {
    [
        p[0] + f64::from(v.x),
        p[1] + f64::from(v.y),
        p[2] + f64::from(v.z),
    ]
}

/// A world direction's yaw (`atan2(-x, z)`, degrees), Minecraft's.
/// The hand (bit 0) / body (bit 1) tracking last applied (`u8::MAX` before the first tick).
static TRACKING_APPLIED: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(u8::MAX);

/// The player swims (bit 0) / flies (bit 1), for [`vr_treadmill_move`]'s rotation element.
static TREADMILL_SWIM_FLY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Visor's `TreadmillInput.pollMovement`: the treadmill's gait as the walk stick (x right,
/// y forward), relative to the rotation element; `None` while it is off or standing still.
pub(crate) fn vr_treadmill_move() -> Option<[f32; 2]> {
    const FULL_SPEED_MPS: f32 = 2.0;
    const MIN_IMPULSE: f32 = 0.02;
    let vs = super::vr_settings::vr_settings();
    let t = horizon_vr::treadmill_view(vs.visor && vs.treadmill_enabled)?;
    if !t.active || t.speed <= 0.0 || t.motion.length_squared() == 0.0 {
        return None;
    }
    let impulse = (t.speed * vs.treadmill_speed_scale / FULL_SPEED_MPS).min(1.0);
    if impulse < MIN_IMPULSE {
        return None;
    }
    // Both yaws in room space: the room's rotation (Visor's rotationY) cancels out.
    let yaw = |d: Vec3| (-d.x).atan2(d.z);
    let poses = horizon_vr::poses()?;
    let hmd = yaw(poses.hmd.direction());
    let travel = match t.velocity {
        Some(v) => (-v.x).atan2(v.z),
        // No direction sensor: the gait is relative to the headset's facing.
        None => hmd + t.motion.x.atan2(t.motion.y),
    };
    let bits = TREADMILL_SWIM_FLY.load(std::sync::atomic::Ordering::Relaxed);
    use super::vr_settings::RotationMode;
    let hand = |c: usize| poses.aim[c].map_or(hmd, |p| yaw(p.direction()));
    let element = match if bits & 2 != 0 { vs.rotation_fly_mode } else { vs.rotation_mode } {
        _ if bits & 1 != 0 => hmd,
        RotationMode::Hmd => hmd,
        RotationMode::MainHand => hand(0),
        RotationMode::Offhand => hand(1),
    };
    let rel = travel - element;
    Some([impulse * rel.sin(), impulse * rel.cos()])
}

pub(super) fn yaw_of(d: Vec3) -> f32 {
    (-d.x).atan2(d.z).to_degrees()
}

/// A world direction's pitch as Vivecraft's `getPitch` (up positive, degrees).
pub(super) fn pitch_of(d: Vec3) -> f32 {
    let len = d.length();
    if len == 0.0 {
        0.0
    } else {
        (d.y / len).clamp(-1.0, 1.0).asin().to_degrees()
    }
}

pub(super) fn wrap_degrees(a: f32) -> f32 {
    (a + 180.0).rem_euclid(360.0) - 180.0
}

/// `VRPlayer`'s state between ticks.
pub(super) struct VrPlayer {
    /// `roomOrigin`.
    pub room_origin: [f64; 3],
    /// `vrSettings.worldRotation`, degrees.
    pub world_rotation: f32,
    /// `worldScale`.
    pub world_scale: f32,
    /// `VehicleTracker`: the player's yaw when the tick began while riding.
    vehicle_yaw: Option<f32>,
    /// The room was placed under the player (`snapRoomOriginToPlayerEntity` at the first tick).
    pub placed: bool,
    /// The local player's join the room was placed for: a new world (or respawn) places it again,
    /// or the room stays where the last world left it (inside blocks: a black view).
    joined: horizon_client::join_seq::JoinSeq,
    /// The right stick was pushed past the snap threshold (`keyRotateAxis.consumeClick`).
    snapped: bool,
    /// `roomScaleMovementDelay`.
    pub room_scale_movement_delay: i32,
    /// `visor$roomYOffsetApplied`: the room sinks while crawling, gliding or spinning.
    y_offset: f64,
    /// `vrdata_world_pre`: this tick's tracking with last tick's room.
    pub pre: Option<VrData>,
    /// `crossVec`: where the main controller's aim reaches.
    pub cross_vec: Option<[f64; 3]>,
    /// The player's position before the tick's physics, for the room to follow.
    before: Option<[f64; 3]>,
    /// The player's feet as the last tick ended: a teleport lands between ticks.
    after: Option<[f64; 3]>,
    /// Trackers' state.
    pub trackers: super::vr_trackers::Trackers,
    /// ImmersiveMC's tracked immersives (`vr_immersive`).
    pub immersive: super::vr_immersive::ImmersiveState,
}

static VR_PLAYER: Mutex<Option<VrPlayer>> = Mutex::new(None);

/// The port's state while VR runs: `None` until the headset first shows the game.
pub(super) fn vr_player() -> MutexGuard<'static, Option<VrPlayer>> {
    VR_PLAYER.lock().unwrap_or_else(|e| e.into_inner())
}

impl VrPlayer {
    fn new() -> Self {
        Self {
            room_origin: [0.0; 3],
            world_rotation: 0.0,
            vehicle_yaw: None,
            world_scale: 1.0,
            placed: false,
            joined: Default::default(),
            snapped: false,
            room_scale_movement_delay: 0,
            y_offset: 0.0,
            pre: None,
            cross_vec: None,
            before: None,
            after: None,
            trackers: Default::default(),
            immersive: Default::default(),
        }
    }
    pub fn room(&self) -> Room {
        // Visor's recenterOrigin: the room sits `getCameraOffsetWorld` above the player.
        let offset = f64::from(super::vr_height::camera_offset() * self.world_scale) + self.y_offset;
        Room {
            origin: [self.room_origin[0], self.room_origin[1] + offset, self.room_origin[2]],
            rotation: self.world_rotation.to_radians(),
            scale: self.world_scale,
        }
    }
    pub fn data(&self, poses: Poses) -> VrData {
        VrData {
            poses,
            room: self.room(),
        }
    }
    /// `rotateOriginAround`.
    fn rotate_origin_around(&mut self, degrees: f32, pivot: [f64; 3]) {
        let rads = f64::from(degrees.to_radians());
        if rads != 0.0 {
            let p = self.room_origin;
            let (s, c) = rads.sin_cos();
            self.room_origin = [
                c * (p[0] - pivot[0]) - s * (p[2] - pivot[2]) + pivot[0],
                p[1],
                s * (p[0] - pivot[0]) + c * (p[2] - pivot[2]) + pivot[2],
            ];
        }
    }
    /// The right stick's snap turn (`MCVR` axis snap turning).
    fn snap_turn(&mut self, axis: f32) {
        let increment = settings::world_rotation_increment();
        let vs = super::vr_settings::vr_settings();
        if vs.visor {
            // Visor's GameActionRotate: smooth turns by the sensitivity (radians) a tick, a snap
            // past 0.5 waits for the stick to come back under 0.5.
            if self.snapped {
                if axis.abs() < 0.5 {
                    self.snapped = false;
                }
                return;
            }
            if increment == 0.0 {
                if axis != 0.0 {
                    self.world_rotation = (self.world_rotation - (axis * vs.smooth_sensitivity).to_degrees()) % 360.0;
                }
            } else if axis.abs() > 0.5 {
                self.world_rotation = (self.world_rotation - increment * axis.signum()) % 360.0;
                self.snapped = true;
            }
            return;
        }
        if increment == 0.0 {
            // Smooth rotation: `worldRotationXSensitivity` 1, 10 degrees at a full push.
            // shortcut: per tick, where Vivecraft turns per frame.
            if axis.abs() > 0.1 {
                self.world_rotation = (self.world_rotation - 10.0 * axis) % 360.0;
            }
            return;
        }
        if !self.snapped && axis.abs() > 0.5 {
            self.world_rotation -= increment * axis.signum();
            self.world_rotation %= 360.0;
            self.snapped = true;
        } else if axis.abs() < 0.3 {
            self.snapped = false;
        }
    }
}

/// MouseClickHandler.processGame keeps the active hand when both buttons are down.
pub(super) fn visor_click_hand(previous: [bool; 2], pressed: [bool; 2]) -> Option<super::Hand> {
    match pressed {
        [true, false] if !previous[0] => Some(super::Hand::Off),
        [false, true] if !previous[1] => Some(super::Hand::Main),
        _ => None,
    }
}

#[test]
fn vr_visor_two_handed_click_keeps_active_hand_until_new_press() {
    assert_eq!(visor_click_hand([false; 2], [true, false]), Some(super::Hand::Off));
    assert_eq!(visor_click_hand([true; 2], [false, true]), None);
    assert_eq!(visor_click_hand([true, false], [true; 2]), None);
}

static SIM_LOOK: std::sync::Mutex<Option<(f32, f32)>> = std::sync::Mutex::new(None);

impl Game<'_> {
    /// Whether the port drives the player: VR shows the game and a player is in a world.
    pub(super) fn vr_running(&self) -> bool {
        // The server thread's own `Game` (`serving`) shares the process's VR state: never it.
        self.serving.is_none()
            && horizon_vr::poses().is_some()
            && self.player.is_some()
            && self.title.is_none()
    }

    pub(super) fn visor_two_handed(&self) -> bool {
        self.remote.is_some() && self.vr_running() && super::vr_hotbar::two_handed()
    }

    /// VRLocalPlayerImpl.getActiveHand.
    pub(super) fn visor_active_hand(&self) -> super::Hand {
        if self.visor_two_handed() {
            self.visor_active_hand
        } else if self.visor_server_offhand().is_some() && super::visor_net::visor_server().active_off {
            super::Hand::Off
        } else {
            super::Hand::Main
        }
    }

    /// VRLocalPlayerImpl.setActiveHand refreshes the pick and informs the server immediately.
    pub(super) fn visor_set_active_hand(&mut self, hand: super::Hand) {
        if !self.visor_two_handed() {
            return;
        }
        self.visor_sync_swing_slots();
        if self.visor_active_hand != hand {
            self.visor_active_hand = hand;
            self.tick_hit.set(None);
            self.tick_mob = None;
            self.visor_net_active_hand(hand == super::Hand::Main);
        }
    }

    /// `aim()` in VR: the main controller's ray (`getAim`, `AimDevice.CONTROLLER`).
    pub(super) fn vr_aim(&self) -> Option<([f64; 3], [f64; 3])> {
        self.vr_aim_hand(usize::from(self.visor_active_hand() == super::Hand::Off))
    }

    /// VRAimPicker.pickWithHand uses the requested tracked controller.
    pub(super) fn vr_aim_hand(&self, hand: usize) -> Option<([f64; 3], [f64; 3])> {
        if !self.vr_running() {
            return None;
        }
        let poses = horizon_vr::poses()?;
        let guard = vr_player();
        let vr = guard.as_ref().filter(|v| v.placed)?;
        if self.visor_two_handed()
            && hand != usize::from(self.visor_active_hand() == super::Hand::Off)
        {
            poses.aim[hand]?;
        }
        let data = vr.data(poses);
        let d = data.controller_dir(hand).normalize_or_zero();
        Some((
            data.controller_pos(hand),
            [f64::from(d.x), f64::from(d.y), f64::from(d.z)],
        ))
    }

    fn visor_wall_distance(&self, from: [f64; 3]) -> f32 {
        nearest_solid(from, |b| {
            self.res.facts().get(self.world.block(b[0], b[1], b[2])).solid_render
        })
    }

    /// `VRCameraOverlaps.isInBlock`: closer than two near planes to a solid block.
    pub(super) fn visor_in_block(&self, from: [f64; 3]) -> bool {
        self.visor_wall_distance(from) < 0.04
    }

    /// `VRCameraOverlaps.updateCameraOverlaps`, each frame in Visor Mode.
    pub(super) fn visor_walls(&self) {
        let data = || Some(vr_player().as_ref().filter(|v| v.placed)?.data(horizon_vr::poses()?));
        let alive = self.player.as_ref().is_some_and(|p| !p.spectator && !p.health.dead_or_dying());
        let Some(data) = alive.then(data).flatten() else {
            horizon_vr::set_walls([0.0; 3], false);
            return;
        };
        let near = |pose: horizon_vr::Pose| {
            (1.0 - self.visor_wall_distance(data.room.to_world(pose.translation())) / WALL_REACH).max(0.0)
        };
        let [left, right] = data.poses.eyes;
        let camera = horizon_vr::camera().is_some_and(|eye| self.visor_in_block(eye.camera));
        horizon_vr::set_walls([near(left), near(right), near(data.poses.hmd)], camera);
    }

    pub(super) fn visor_crosshair_scale(&self) -> Option<f32> {
        let poses = horizon_vr::poses()?;
        let guard = vr_player();
        let vr = guard.as_ref().filter(|v| v.placed)?;
        (!self.visor_in_block(vr.data(poses).hmd_pos()))
            .then_some(0.125 * vr.world_scale.sqrt())
    }

    /// `preTick`, before the player's physics: this tick's tracking with last tick's room, the
    /// snap turn, and the walking direction (`freemoveDirection`, the offhand controller).
    pub(super) fn vr_pre_tick(&mut self) {
        if !self.vr_running() {
            self.visor_room_climb_clear();
            self.visor_active_hand = super::Hand::Main;
            let mut guard = vr_player();
            if guard.is_some() {
                *guard = None;
                horizon_vr::set_room(None);
                horizon_vr::set_head_in_block(false);
                horizon_vr::set_eye_tint(None);
                horizon_vr::set_walls([0.0; 3], false);
                super::vr_camera::vr_camera_reset();
            }
            drop(guard);
            // These trackers own transient input and pose state.  Clear it when tracking ends
            // so a desktop player cannot inherit a VR crawl, run input, grip, or radial menu.
            if let Some(player) = self.player.as_mut() {
                player.vr_crawl = false;
                player.vr_step_up = false;
                player.vr_move_rise = None;
            }
            if self.serving.is_none() {
                super::vr_crawl::vr_crawl_stop();
            }
            super::vr_run::vr_run_reset();
            super::vr_climb_claws::vr_boots_reset();
            super::vr_radial::vr_radial_reset();
            super::vr_hotbar::vr_hotbar_reset();
            // A simulated look can have been saved in `vr_pre_tick` but never consumed if
            // tracking stops before `vr_post_tick`.  Do not apply it to a later real-VR tick.
            *SIM_LOOK.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return;
        }
        let Some(poses) = horizon_vr::poses() else {
            self.visor_room_climb_clear();
            return;
        };
        let Some(position) = self.player.as_ref().map(|p| p.position) else {
            self.visor_room_climb_clear();
            return;
        };
        let player_yaw = self.yaw;
        let joined = self.resident_entities.local_player.join();
        for (key, arg) in super::vr_height::tick(&poses, self.screen != Screen::Playing) {
            let args: Vec<horizon_client::text::Text> = arg.into_iter().map(horizon_client::text::Text::literal).collect();
            self.chat_line(horizon_client::text::Text::translate(key, &args));
        }
        // Visor: the world scale times `getHeightFactor`.
        let world_scale = super::vr_settings::vr_settings().world_scale * super::vr_height::height_factor();
        let sink = self.visor_room_sink(&poses, world_scale);
        let mut guard = vr_player();
        let vr = guard.get_or_insert_with(VrPlayer::new);
        vr.world_scale = world_scale;
        vr.y_offset += (sink - vr.y_offset).clamp(-0.06, 0.06);
        let replacing_room = !vr.placed || vr.joined != joined;
        if replacing_room {
            super::vr_height::snap();
            vr.joined = joined;
            // The headset faces the player's yaw: the room turns by the difference.
            let room_yaw = yaw_of(poses.hmd.direction());
            vr.world_rotation = wrap_degrees(room_yaw - player_yaw);
            vr.room_origin = [position.x, position.y, position.z];
            let data = vr.data(poses);
            snap_room_origin(vr, &data, [position.x, position.y, position.z]);
            vr.placed = true;
            log::info!(
                "Horizon VR: room placed at {:?}, rotation {:.1}",
                vr.room_origin,
                vr.world_rotation
            );
        }
        // What moved the player since the last tick (a command's or the server's teleport).
        if let Some(after) = vr.after.take().filter(|_| !replacing_room && self.riding.is_none()) {
            follow_player(vr, poses, after, [position.x, position.y, position.z]);
        }
        // Visor's `setFbtEnabled` / `setHandTrackingEnabled`: the trackers follow the settings.
        {
            let vs = super::vr_settings::vr_settings();
            let want = u8::from(vs.visor && vs.hand_tracking) | u8::from(vs.visor && vs.fbt) << 1;
            if TRACKING_APPLIED.swap(want, std::sync::atomic::Ordering::Relaxed) != want {
                horizon_vr::set_hand_tracking_enabled(want & 1 != 0);
                horizon_vr::set_body_tracking_enabled(want & 2 != 0);
            }
        }
        // Visor's `ROTATION_Y` from the server (`setRotationY`, kept within a turn).
        if let Some(r) = super::visor_net::take_rotation_y().filter(|r| r.is_finite()) {
            vr.world_rotation = r.to_degrees() % 360.0;
        }
        let data = vr.data(poses);
        vr.pre = Some(data);
        vr.before = Some([position.x, position.y, position.z]);
        vr.snap_turn(poses.turn);
        vr.vehicle_yaw = self.riding.is_some().then_some(player_yaw);
        drop(guard);
        if replacing_room {
            self.visor_room_climb_clear();
        }
        self.visor_room_climb_pre_tick();
        // `HORIZON_VR=sim`: the simulated hands follow the desktop look, so the look is kept
        // across the tick instead of following them (it would feed back into itself).
        if horizon_vr::sim_mode() {
            *SIM_LOOK.lock().unwrap_or_else(|e| e.into_inner()) = Some((self.yaw, self.pitch));
        }
        if let Some(p) = self.player.as_mut() {
            p.vr_move_rise = None;
        }
        // Walking goes where the offhand controller points (the yaw the physics reads).
        // `freemoveDirection` by `vrFreeMoveMode`.
        if !self.riding.is_some() {
            let s = super::vr_settings::vr_settings();
            let flying = self.player.as_ref().is_some_and(|p| p.flying);
            let swimming = self.player.as_ref().is_some_and(|p| p.swimming);
            TREADMILL_SWIM_FLY.store(u8::from(swimming) | u8::from(flying) << 1, std::sync::atomic::Ordering::Relaxed);
            if s.visor && !s.seated {
                // Visor's getRotationElement (the headset while swimming).
                use super::vr_settings::RotationMode;
                let mode = if flying { s.rotation_fly_mode } else { s.rotation_mode };
                let dir = match mode {
                    RotationMode::MainHand if !swimming => data.controller_dir(0),
                    RotationMode::Offhand if !swimming => data.controller_dir(1),
                    _ => data.hmd_dir(),
                };
                self.yaw = yaw_of(dir);
                if let Some(p) = self.player.as_mut() {
                    p.vr_move_rise = Some(dir.normalize_or_zero().y);
                }
            } else {
            self.yaw = match if s.seated { super::vr_settings::FreeMove::Hmd } else { s.free_move } {
                super::vr_settings::FreeMove::Controller => yaw_of(data.controller_dir(1)),
                super::vr_settings::FreeMove::Hmd => yaw_of(data.room.dir_to_world(poses.hmd.direction())),
                super::vr_settings::FreeMove::RunInPlace => super::vr_run::vr_run_yaw().unwrap_or(self.yaw),
            };
            }
        }
        self.visor_step_up_tick();
    }

    /// After the player's physics: the room follows the game's moves, the player follows the
    /// headset (`doPlayerMoveInRoom`), the trackers run, the snap turn turns the room about the
    /// head (`postTick`) and the player looks where the main controller aims.
    pub(super) fn vr_post_tick(&mut self) -> horizon_client::Result<()> {
        self.visor_pulses_tick();
        // `VehicleTracker` (vehicleRotation on): the room turns with the vehicle's turn this tick.
        if super::vr_settings::vr_settings().visor {
            // The guard drops here: `visor_vehicle_tick` takes it again (an `if let` would hold it).
            let pre = vr_player().as_mut().and_then(|vr| {
                vr.vehicle_yaw = None;
                vr.pre
            });
            if let Some(pre) = pre {
                self.visor_vehicle_tick(&pre);
            }
        } else if let Some(vr) = vr_player().as_mut()
            && let Some(before) = vr.vehicle_yaw.take()
            && self.riding.is_some()
        {
            vr.world_rotation = (vr.world_rotation - wrap_degrees(self.yaw - before)) % 360.0;
        }
        if let Some((yaw, pitch)) = SIM_LOOK.lock().unwrap_or_else(|e| e.into_inner()).take() {
            self.yaw = yaw;
            self.pitch = pitch;
        }
        // ImmersiveMC without VR (`vr_immersive`).
        self.vr_immersive_desktop_tick();
        let Some(poses) = horizon_vr::poses() else {
            return Ok(());
        };
        let Some(position) = self.player.as_ref().map(|p| p.position) else {
            return Ok(());
        };
        let riding = self.riding.is_some();
        let _ = position;
        {
            let position = self.player.as_ref().map(|p| p.position).unwrap_or(position);
            let mut guard = vr_player();
            let Some(vr) = guard.as_mut() else {
                return Ok(());
            };
            // Hanging from a ladder or vine: no gravity (`setNoGravity`), the hands move the player.
            if !super::vr_settings::vr_settings().visor && vr.trackers.climb.hanging
                && let Some(before) = vr.before
                && let Some(p) = self.player.as_mut()
            {
                p.position.x = before[0];
                p.position.y = before[1];
                p.position.z = before[2];
                p.velocity.y = 0.0;
                p.fall_distance = 0.0;
                vr.before = None;
            }
            // Visor's `injectSetPos` for a passenger: the room's origin is the seat less where the
            // head was on mounting (turned as the room was before the tick).
            if riding && super::vr_settings::vr_settings().visor {
                vr.before = None;
                if let Some(pre) = vr.pre {
                    let head = vr.trackers.hmd_pivot_history.latest();
                    let [x, z] = super::vr_trackers::visor_premount().unwrap_or([head.x, head.z]);
                    let off = pre.room.turn() * (Vec3::new(x, 0.0, z) * vr.world_scale);
                    vr.room_origin = [position.x - f64::from(off.x), position.y, position.z - f64::from(off.z)];
                }
            }
            // `setPos`/`move`: the room moves with the player the game moved.
            if let Some(before) = vr.before.take()
                && !riding
            {
                follow_player(vr, poses, before, [position.x, position.y, position.z]);
            }
        }
        let seated = super::vr_settings::vr_settings().seated;
        if seated {
            // Seated: the room stays on the player each tick (`snapRoomOriginToPlayerEntity`),
            // the head at standing eye height.
            if let (Some(p), Some(vr)) = (self.player.as_ref().map(|p| p.position), vr_player().as_mut()) {
                let data = vr.data(poses);
                snap_room_origin(vr, &data, [p.x, p.y, p.z]);
                // shortcut: a fixed 1.62 m eye; Vivecraft calibrates the seated height.
                vr.room_origin[1] += f64::from(1.62 - poses.hmd.position[1] * vr.world_scale);
            }
        } else {
            self.vr_move_in_room(poses)?;
        }
        self.vr_tick_trackers(poses)?;
        let mut guard = vr_player();
        let Some(vr) = guard.as_mut() else {
            return Ok(());
        };
        // `postTick`: turn the room about the head by this tick's snap turn.
        if let Some(pre) = vr.pre {
            let start = pre.room.rotation.to_degrees();
            let end = vr.world_rotation;
            let pivot = pre.new_head_pivot(vr.room_origin, vr.world_scale);
            vr.rotate_origin_around(-end + start, pivot);
        }
        vr.after = self.player.as_ref().map(|p| [p.position.x, p.position.y, p.position.z]);
        let post = vr.data(poses);
        horizon_vr::set_room(Some(post.room));
        let head = post.room.to_world(poses.hmd.translation()).map(|v| v.floor() as i32);
        // Visor darkens each eye by its nearness to a wall instead (`visor_walls`).
        horizon_vr::set_head_in_block(!super::vr_settings::vr_settings().visor && self.state_suffocating(self.world.block(head[0], head[1], head[2])));
        // VRAimPicker's active ray also drives Visor's look override.
        let reach = self.block_reach;
        let hand = usize::from(self.visor_active_hand() == super::Hand::Off);
        let d = post.controller_dir(hand).normalize_or_zero();
        let from = post.controller_pos(hand);
        vr.cross_vec = Some(std::array::from_fn(|i| {
            from[i] + f64::from([d.x, d.y, d.z][i]) * reach
        }));
        let cross = vr.cross_vec;
        drop(guard);
        if horizon_vr::sim_mode() {
            return Ok(());
        }
        self.vr_look_override(post, cross);
        Ok(())
    }

    /// `doPermanentLookOverride`: the player looks at where the main controller aims, else
    /// where the headset looks; swimming and gliding look with the headset.
    fn vr_look_override(&mut self, data: VrData, cross: Option<[f64; 3]>) {
        let Some(eye) = self.eye_position() else {
            return;
        };
        let (gliding, swimming) = self
            .player
            .as_ref()
            .map_or((false, false), |p| (p.fall_flying, p.swimming));
        let vs = super::vr_settings::vr_settings();
        if vs.visor {
            // Visor's look: the blocking hand, the using hand (compatible look), the walking
            // device while sprint-jumping, gliding or swimming forward, the aim (not compatible),
            // else the headset.
            use super::vr_settings::RotationMode;
            // `getHand`: the aim.
            let hand_look = |c: usize| {
                let d = data.controller_dir(c);
                (yaw_of(d), -pitch_of(d))
            };
            if let Some(id) = self.riding {
                // `updatePlayerLook` for a passenger: only `TaskVehicle.getVehicleLookDirection`.
                let look = |c: Option<usize>| match c {
                    Some(c) => hand_look(c),
                    None => {
                        let d = data.hmd_dir();
                        (yaw_of(d), -pitch_of(d))
                    }
                };
                let forward = self.player.as_ref().is_some_and(|p| p.move_vector[1] > 0.0);
                let element = || match vs.rotation_mode {
                    RotationMode::MainHand => look(Some(0)),
                    RotationMode::Offhand => look(Some(1)),
                    RotationMode::Hmd => look(None),
                };
                let stick = |c: usize| {
                    self.vr_hand_stack(c).is_some_and(|s| {
                        matches!(&*s.item, "minecraft:carrot_on_a_stick" | "minecraft:warped_fungus_on_a_stick")
                    })
                };
                let species = self.mobs.iter().find(|m| m.id == id).map(|m| m.species());
                let boat = self.boats.iter().any(|b| b.id == id);
                use horizon_client::mobs::Species;
                let steered = species.is_some_and(|s| match s {
                    Species::Pig | Species::Strider => stick(0) || stick(1),
                    Species::HappyGhast => true,
                    s => horizon_client::mobs::nautilus::is_nautilus(s),
                });
                let target = if boat || species.is_some_and(horizon_client::mobs::equine::is_equine) {
                    forward.then(element)
                } else if steered {
                    Some(look(Some(if stick(0) { 0 } else { 1 })))
                } else {
                    None
                };
                if let Some((yaw, pitch)) = target {
                    self.turn_player(f64::from(wrap_degrees(yaw - self.yaw) / 0.15), f64::from((pitch - self.pitch) / 0.15));
                }
                return;
            }
            let p = self.player.as_ref();
            let used = self.used_hand().map(|h| usize::from(h == super::Hand::Off));
            let blocking = used.filter(|&c| self.vr_hand_stack(c).is_some_and(|s| &*s.item == "minecraft:shield"));
            let sprint_jump = p.is_some_and(|p| p.sprinting && p.jumping);
            let forward_swim = swimming && horizon_vr::pad().is_some_and(|pad| pad.left[1] > 0.0);
            let flying = p.is_some_and(|p| p.flying);
            let (yaw, pitch) = if let Some(c) = blocking {
                hand_look(c)
            } else if let (true, Some(c)) = (vs.compatible_look_direction, used) {
                hand_look(c)
            } else if sprint_jump || gliding || forward_swim {
                match if flying { vs.rotation_fly_mode } else { vs.rotation_mode } {
                    RotationMode::MainHand => hand_look(0),
                    RotationMode::Offhand => hand_look(1),
                    RotationMode::Hmd => {
                        let d = data.hmd_dir();
                        (yaw_of(d), -pitch_of(d))
                    }
                }
            } else if let (false, Some(cross)) = (vs.compatible_look_direction, cross) {
                let d = [cross[0] - eye[0], cross[1] - eye[1], cross[2] - eye[2]];
                let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                if len == 0.0 {
                    return;
                }
                ((-d[0]).atan2(d[2]).to_degrees() as f32, (-d[1] / len).clamp(-1.0, 1.0).asin().to_degrees() as f32)
            } else {
                let d = data.hmd_dir();
                (yaw_of(d), -pitch_of(d))
            };
            let turn = wrap_degrees(yaw - self.yaw);
            self.turn_player(f64::from(turn / 0.15), f64::from((pitch - self.pitch) / 0.15));
            return;
        }
        let (yaw, pitch) = match cross {
            Some(cross) if !gliding && !swimming => {
                // Backwards: from the crosshair to the eyes.
                let d = [eye[0] - cross[0], eye[1] - cross[1], eye[2] - cross[2]];
                let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                if len == 0.0 {
                    return;
                }
                let pitch = (d[1] / len).clamp(-1.0, 1.0).asin().to_degrees() as f32;
                let yaw = d[0].atan2(-d[2]).to_degrees() as f32;
                (yaw, pitch)
            }
            _ => {
                let d = data.hmd_dir();
                (yaw_of(d), -pitch_of(d))
            }
        };
        let turn = wrap_degrees(yaw - self.yaw);
        self.turn_player(
            f64::from(turn / 0.15),
            f64::from((pitch - self.pitch) / 0.15),
        );
    }

    /// `doPlayerMoveInRoom`: the player's feet go under the head's pivot where they fit, step up
    /// a block in the way, and stay where the game holds them (sneaking, jumping, climbing).
    /// `CommonUtils.hasInteractableBlock`: a block with a menu under `bounds`, at its feet.
    fn visor_menu_block(&self, bounds: Aabb) -> bool {
        let lo = |a| bounds.min(a).floor() as i32;
        let hi = |a| (bounds.max(a) - 1.0e-7).floor() as i32;
        let y = lo(Axis::Y);
        (lo(Axis::X)..=hi(Axis::X)).any(|x| {
            (lo(Axis::Z)..=hi(Axis::Z)).any(|z| {
                self.block_opens_menu(&super::Hit { pos: [x, y, z], face: [0, 1, 0], point: [0.0; 3], inside: false })
            })
        })
    }

    /// `getBlockJumpFactor`.
    pub(super) fn visor_jump_factor(&self) -> f32 {
        self.player.as_ref().map_or(1.0, |p| {
            horizon_client::motion::block_jump_factor_at(&self.world, &self.motion.blocks, &self.loop_context, p.position, p.ground.supporting_block)
        })
    }

    /// `visor$getJumpFactor` and `visor$getSpeedFactor`'s share of what the player is stuck in
    /// (a cobweb, a berry bush): 1 when nothing.
    pub(super) fn visor_stuck_factors(&self) -> [f64; 2] {
        let m = self.player.as_ref().map_or(WVec3::ZERO, |p| p.vr_stuck_multiplier);
        if m.length_squared() > 0.0 { [m.y, (m.x + m.z) / 2.0] } else { [1.0; 2] }
    }

    /// `visor$wrapMove`'s step height: a block with walk-up on, unless the player heads for a
    /// block with a menu.
    fn visor_step_up_tick(&mut self) {
        let vs = super::vr_settings::vr_settings();
        let up = vs.visor
            && vs.walk_up_blocks
            && self.visor_jump_factor() == 1.0
            && self.player.as_ref().is_some_and(|p| {
                // The move the physics makes next: what is left of the last one, and the stick.
                let (sin, cos) = f64::from(self.yaw).to_radians().sin_cos();
                let [left, forward] = p.move_vector.map(|v| f64::from(v) * 0.1);
                let (x, z) = (p.velocity.x + left * cos - forward * sin, p.velocity.z + forward * cos + left * sin);
                let speed = (x * x + z * z).sqrt();
                let ahead = WVec3::new(x / speed * 0.4, 0.0, z / speed * 0.4);
                speed * speed < 1.0e-7 || !self.visor_menu_block(p.bounds().move_by(ahead))
            });
        if let Some(p) = self.player.as_mut() {
            p.vr_step_up = up;
        }
    }

    /// `visor$tickRoomYOffset`'s target: the eyes come down to 0.4 while gliding, spinning or
    /// swimming, and while crawling where the real head has no room.
    fn visor_room_sink(&mut self, poses: &Poses, scale: f32) -> f64 {
        use horizon_client::pose::Pose;
        let Some((pose, crawl, b)) = self.player.as_ref().map(|p| (p.pose, p.vr_crawl, p.bounds())) else {
            return 0.0;
        };
        if !super::vr_settings::vr_settings().visor {
            return 0.0;
        }
        let eye = f64::from((poses.hmd.position[1] + super::vr_height::camera_offset()) * scale);
        let lowered = match pose {
            Pose::SpinAttack | Pose::FallFlying => true,
            Pose::Swimming => {
                !crawl || {
                    let room = Aabb::new(
                        WVec3::new(b.min(Axis::X), b.min(Axis::Y), b.min(Axis::Z)),
                        WVec3::new(b.max(Axis::X), b.min(Axis::Y) + eye + 0.1, b.max(Axis::Z)),
                    );
                    !self.vr_no_collision(room).unwrap_or(true)
                }
            }
            _ => false,
        };
        if lowered { 0.4 - eye } else { 0.0 }
    }

    /// `isRoomPathClear`: no wall between the player and where the headset went.
    fn visor_room_path_clear(&mut self, to: Aabb) -> horizon_client::Result<bool> {
        let Some((from, width)) = self.player.as_ref().map(|p| (p.bounds(), f64::from(p.dimensions.width))) else {
            return Ok(true);
        };
        let (dx, dz) = (to.min(Axis::X) - from.min(Axis::X), to.min(Axis::Z) - from.min(Axis::Z));
        let stops = ((dx * dx + dz * dz).sqrt() / (width / 2.0)) as i32;
        if stops == 0 || !self.vr_no_collision(from)? {
            return Ok(true);
        }
        for i in 1..=stops {
            let t = f64::from(i) / (f64::from(stops) + 1.0);
            if !self.vr_no_collision(from.move_by(WVec3::new(dx * t, 0.0, dz * t)))? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn vr_move_in_room(&mut self, poses: Poses) -> horizon_client::Result<()> {
        let (pivot, climbing) = {
            let mut guard = vr_player();
            let Some(vr) = guard.as_mut() else {
                return Ok(());
            };
            if vr.room_scale_movement_delay > 0 {
                vr.room_scale_movement_delay -= 1;
                return Ok(());
            }
            let Some(pre) = vr.pre else {
                return Ok(());
            };
            if vr.trackers.jump.is_jumping() {
                return Ok(());
            }
            let _ = poses;
            (
                pre.new_head_pivot(vr.room_origin, vr.world_scale),
                vr.trackers.climb.is_grabbing_ladder(),
            )
        };
        if climbing || self.sleeping.is_some() || self.riding.is_some() {
            return Ok(());
        }
        let Some(player) = self.player.as_ref() else {
            return Ok(());
        };
        if player.shift_key_down || player.spectator || self.screen == Screen::Dead {
            return Ok(());
        }
        let half = f64::from(player.dimensions.width) / 2.0;
        let height = f64::from(player.dimensions.height);
        let fall = player.fall_distance;
        let (x, y, z) = (pivot[0], player.position.y, pivot[2]);
        let bb = Aabb::new(
            WVec3::new(x - half, y, z - half),
            WVec3::new(x + half, y + height, z + half),
        );
        let visor = super::vr_settings::vr_settings().visor;
        if self.vr_no_collision(bb)? {
            if visor && !self.visor_room_path_clear(bb)? {
                return Ok(());
            }
            let player = self.player.as_mut().expect("checked");
            player.position.x = x;
            player.position.z = z;
            player.fall_distance = 0.0;
            return Ok(());
        }
        if !(settings::walk_up_blocks() || climbing) || fall != 0.0 {
            return Ok(());
        }
        if visor && ((f64::from(self.visor_jump_factor()) * self.visor_stuck_factors()[0]) as f32 != 1.0 || self.visor_menu_block(bb)) {
            return Ok(());
        }
        // Colliding: is the player well inside a block? Then try up to a block higher.
        let shrink =
            half - f64::from(self.player.as_ref().expect("checked").dimensions.width) * 0.45;
        let climb = Aabb::new(
            WVec3::new(x - shrink, bb.min(Axis::Y), z - shrink),
            WVec3::new(x + shrink, bb.max(Axis::Y), z + shrink),
        );
        if self.vr_no_collision(climb)? {
            return Ok(());
        }
        let extra = if !visor && self.player.as_ref().is_some_and(|p| p.on_climbable) {
            6
        } else {
            0
        };
        let mut up = bb;
        for i in 0..=(10 + extra) {
            up = up.move_by(WVec3::new(0.0, 0.1, 0.0));
            // ImmersiveMC: no stepping up onto a block with an immersive.
            let (lo, hi) = ([up.min(Axis::X), up.min(Axis::Y), up.min(Axis::Z)], [up.max(Axis::X), up.max(Axis::Y), up.max(Axis::Z)]);
            if self.vr_immersive_blocks(lo, hi) {
                break;
            }
            if self.vr_no_collision(up)? {
                let player = self.player.as_mut().expect("checked");
                player.position.x = x;
                player.position.y = up.min(Axis::Y);
                player.position.z = z;
                player.fall_distance = 0.0;
                if let Some(vr) = vr_player().as_mut() {
                    vr.room_origin[1] += 0.1 * f64::from(i + 1);
                }
                if visor {
                    let at = [x, up.min(Axis::Y), z];
                    self.visor_step_sound(at.map(|v| v.floor() as i32), at);
                }
                break;
            }
        }
        Ok(())
    }

    /// `Level.noCollision(player, bounds)` for the local player.
    pub(super) fn vr_no_collision(&mut self, bounds: Aabb) -> horizon_client::Result<bool> {
        self.vr_no_collision_with_entities(bounds, &[])
    }

    pub(super) fn vr_no_collision_with_entities(&mut self, bounds: Aabb, entities: &[Aabb]) -> horizon_client::Result<bool> {
        let Some(player) = self.player.as_mut() else {
            return Ok(true);
        };
        let mut world = horizon_client::motion::MotionWorld {
            entities,
            player,
            scene: &mut self.world,
            assets: &self.pack.assets,
            collision_binding: self.collision,
            resources: self.motion,
            health: &self.health_resources,
            loop_context: &self.loop_context,
            damage_hooks: &self.damage_hooks,
            tag_items: None,
            block_registries: None,
        };
        world.no_player_collision(bounds)
    }
}

/// `setPos`/`move`: the room moves with the player the game moved.
fn follow_player(vr: &mut VrPlayer, poses: Poses, before: [f64; 3], now: [f64; 3]) {
    for i in 0..3 {
        vr.room_origin[i] += now[i] - before[i];
    }
    // A teleport or respawn: the room lands under the player.
    let jump: f64 = (0..3).map(|i| (now[i] - before[i]).powi(2)).sum();
    if jump > 64.0 {
        let data = vr.data(poses);
        snap_room_origin(vr, &data, now);
    }
}

/// `snapRoomOriginToPlayerEntity`: the room under `at` (the player's feet), the head's pivot
/// over it.
fn snap_room_origin(vr: &mut VrPlayer, data: &VrData, at: [f64; 3]) {
    let pivot = data.new_head_pivot(vr.room_origin, vr.world_scale);
    let cam = [pivot[0] - vr.room_origin[0], pivot[2] - vr.room_origin[2]];
    vr.room_origin = [at[0] - cam[0], at[1], at[2] - cam[1]];
}
