//! Visor's `TaskTeleport` and `MovementMode` (VisorModStudio/Visor, MPL-2.0) in Visor Mode: in
//! Teleport mode the walk stick aims an arc from the offhand (pushed past 0.7 forward, held while
//! moved past 0.1) and letting go lands on its destination; the stick does not walk.
use super::vr_player::VrData;
use super::{Game, Hit, Screen};
use glam::Vec3;
use horizon_core::geometry::{Aabb, Vec3 as WVec3};
use std::sync::Mutex;

const MAX_ENERGY: f32 = 100.0;
const ARC_POINT_CAPACITY: usize = 26;
const ENERGY_PER_BLOCK: f32 = 4.0;
const LIMIT_TOLERANCE: f64 = 0.2;
const SNEAK_DROP_TOLERANCE: f64 = 0.2;
const LANDING_HEADROOM: f64 = 0.125;
const SPRINT_EXHAUSTION_PER_BLOCK: f64 = 0.1;
const SUB_BLOCK_LANDING_SLACK: f64 = 0.05;
/// The offhand: the hand with Visor's movement action.
const HAND: usize = 1;

struct Teleport {
    energy: f32,
    pressed_pre: bool,
    arc_active: bool,
    destination: Option<[f64; 3]>,
    arc: Vec<[f64; 3]>,
}

static TELEPORT: Mutex<Teleport> =
    Mutex::new(Teleport { energy: 0.0, pressed_pre: false, arc_active: false, destination: None, arc: Vec::new() });

/// The walk stick aims the teleport this tick (`GameActionMovement` in Teleport mode).
static STICK_TELEPORTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn stick_teleports() -> bool {
    super::vr_settings::vr_settings().visor && STICK_TELEPORTS.load(std::sync::atomic::Ordering::Relaxed)
}

fn teleport() -> std::sync::MutexGuard<'static, Teleport> {
    TELEPORT.lock().unwrap_or_else(|e| e.into_inner())
}

/// `VRClientSettings.getMoveMode == TELEPORT`: the chosen mode unless the server allows only
/// one; riding or flying always walks with the stick.
pub(crate) fn teleport_mode(riding: bool, flying: bool) -> bool {
    let vs = super::vr_settings::vr_settings();
    vs.visor
        && !riding
        && !flying
        && match super::visor_net::server_settings().movement {
            super::visor_net::Supported::Both => vs.movement_teleport,
            super::visor_net::Supported::First => false,
            super::visor_net::Supported::Second => true,
        }
}

/// The arc while aiming, and whether it lands, for drawing.
pub(crate) fn arc() -> Option<(Vec<[f64; 3]>, bool)> {
    let t = teleport();
    t.arc_active.then(|| (t.arc.clone(), t.destination.is_some()))
}

/// The hand's down without its roll (`rotateZ(-roll)` on the hand's rotation).
fn down_without_roll(dir: Vec3) -> Vec3 {
    let up = Vec3::Y - dir * dir.dot(Vec3::Y);
    if up.length_squared() < 1.0e-8 { Vec3::NEG_Y } else { -up.normalize() }
}

impl Game<'_> {
    /// `GameActionMovement.preTick` in Teleport mode, then `TaskTeleport.onRun` (or `onClear`).
    pub(super) fn visor_teleport_tracker(&mut self) -> horizon_client::Result<()> {
        let flying = self.player.as_ref().is_some_and(|p| p.flying);
        let mode = teleport_mode(self.riding.is_some(), flying);
        STICK_TELEPORTS.store(mode, std::sync::atomic::Ordering::Relaxed);
        if mode
            && !horizon_vr::gui_open()
            && horizon_vr::cursor_focus(HAND).is_none()
            && let Some(pad) = horizon_vr::pad()
        {
            // updateInputState.
            let mut t = teleport();
            let [x, y] = pad.left;
            t.pressed_pre = if t.pressed_pre { x.abs() > 0.1 || y.abs() > 0.1 } else { y > 0.7 };
        }
        let active = mode
            && self.screen == Screen::Playing
            && self.player.as_ref().is_some_and(|p| !p.health.dead_or_dying())
            && self.sleeping.is_none()
            && !super::visor_room_climb::climbing();
        if !active {
            let mut t = teleport();
            t.destination = None;
            t.arc.clear();
            t.arc_active = false;
            return Ok(());
        }
        let triggered = {
            let mut t = teleport();
            if t.energy < MAX_ENERGY {
                t.energy += 1.0;
            }
            if t.pressed_pre {
                t.arc_active = true;
                None
            } else {
                let fire = t.arc_active.then_some(t.destination).flatten();
                t.arc_active = false;
                t.arc.clear();
                fire
            }
        };
        if let Some(dest) = triggered {
            self.visor_perform_teleport(dest)?;
        }
        Ok(())
    }

    /// `updateTeleportDestination`: each frame with no screen open, from the render pose.
    pub(in crate::game) fn visor_teleport_frame(&mut self) -> horizon_client::Result<()> {
        if self.screen != Screen::Playing || !super::vr_settings::vr_settings().visor {
            return Ok(());
        }
        let aiming = {
            let mut t = teleport();
            t.destination = None;
            t.arc_active
        };
        if aiming && let Some((poses, room)) = horizon_vr::poses().zip(horizon_vr::render_room()) {
            self.visor_teleport_arc(VrData { poses, room })?;
        }
        Ok(())
    }

    /// `performTeleport` and `onTeleportEffects`.
    fn visor_perform_teleport(&mut self, dest: [f64; 3]) -> horizon_client::Result<()> {
        let Some(pos) = self.player.as_ref().map(|p| [p.position.x, p.position.y, p.position.z]) else {
            return Ok(());
        };
        let distance = (0..3).map(|i| (dest[i] - pos[i]).powi(2)).sum::<f64>().sqrt();
        if super::visor_net::server_supports_visor() {
            // `visor$setTeleported`: the server takes the move (`TeleportMovePayloadToServer`).
            self.vr_set_player_pos(dest);
            self.visor_net_teleport(dest);
        } else if distance <= super::vr_teleport::DIRECT_MOVE {
            self.vr_set_player_pos(dest);
        } else {
            // A vanilla server rejects a long move: the teleport is a command.
            self.send_command(&format!("tp {} {} {}", dest[0], dest[1], dest[2]));
        }
        let creative = self.creative;
        let limited = super::vr_settings::vr_settings().limited_teleport;
        if let Some(p) = self.player.as_mut() {
            p.fall_distance = 0.0;
            if limited && !creative && !p.spectator {
                p.cause_food_exhaustion((distance * SPRINT_EXHAUSTION_PER_BLOCK) as f32);
            }
        }
        // `hasMissTime`: survival and adventure pay energy.
        if limited && !creative && !self.player.as_ref().is_some_and(|p| p.spectator) {
            teleport().energy -= distance as f32 * ENERGY_PER_BLOCK;
        }
        self.visor_step_sound(dest.map(|v| v.floor() as i32), dest);
        Ok(())
    }

    /// `LocalPlayerExtension.visor$stepSound`: the step sound of the block at `pos` (snow on it
    /// wins) at `at`, in the player's source; none while silent or on a liquid.
    pub(super) fn visor_step_sound(&mut self, pos: [i32; 3], at: [f64; 3]) {
        if self.player_silent() {
            return;
        }
        let name = self.vr_block_name(pos);
        if matches!(name.as_str(), "minecraft:water" | "minecraft:lava") {
            return;
        }
        let above = [pos[0], pos[1] + 1, pos[2]];
        let block = if self.vr_block_name(above) == "minecraft:snow" { above } else { pos };
        let state = self.world.block(block[0], block[1], block[2]);
        let sounds = self.own_sound_type(block, state, mod_api::BlockSoundCause::Step);
        let sound = super::level_sounds::LevelSound::new(&sounds.step, at, sounds.volume, sounds.pitch)
            .in_source(mod_api::SoundSource::Players);
        self.play_client_local_sound(sound);
    }

    /// `updateTeleportArc`: from the hand at 0.5 a tick, falling 0.0975 along the hand's
    /// rollless down, a block's energy a step, to what it hits.
    fn visor_teleport_arc(&mut self, data: VrData) -> horizon_client::Result<()> {
        let energy = teleport().energy;
        // RENDER pose `getHand`: the aim.
        let start = data.controller_pos(HAND);
        let dir = data.controller_dir(HAND);
        let g = down_without_roll(dir) * 0.0975;
        let gravity = [g.x, g.y, g.z].map(f64::from);
        let mut velocity = [dir.x, dir.y, dir.z].map(|v| f64::from(v) * 0.5);
        let mut arc = vec![start];
        let mut p = start;
        let mut destination = None;
        let mut step = 1;
        while step < ARC_POINT_CAPACITY && step as f32 * ENERGY_PER_BLOCK <= energy {
            let next = [p[0] + velocity[0], p[1] + velocity[1], p[2] + velocity[2]];
            let len = velocity.iter().map(|v| v * v).sum::<f64>().sqrt();
            let hit = (len > 1e-9).then(|| self.clip_ray_fluids(p, velocity.map(|v| v / len), len, true)).flatten();
            let Some(hit) = hit else {
                p = next;
                arc.push(next);
                for k in 0..3 {
                    velocity[k] += gravity[k];
                }
                step += 1;
                continue;
            };
            arc.push(hit.point);
            destination = self.visor_teleport_destination(&hit)?;
            if destination.is_some_and(|d| !self.visor_teleport_allowed(d)) {
                destination = None;
            }
            break;
        }
        // generateArcPointsManually: a far last point bends a curve to the destination.
        if let Some(dest) = destination
            && let Some(last) = arc.last()
            && (0..3).map(|i| (last[i] - dest[i]).powi(2)).sum::<f64>().sqrt() > 0.3
            && arc.len() > 1
        {
            let n = arc.len();
            let control = [(start[0] + dest[0]) / 2.0, start[1].max(dest[1]) + 1.5, (start[2] + dest[2]) / 2.0];
            for (i, point) in arc.iter_mut().enumerate() {
                let t = i as f64 / (n - 1) as f64;
                let u = 1.0 - t;
                *point = std::array::from_fn(|k| u * u * start[k] + 2.0 * u * t * control[k] + t * t * dest[k]);
            }
        }
        let mut t = teleport();
        t.arc = arc;
        t.destination = destination;
        Ok(())
    }

    /// `isTeleportDestinationAllowed`: sneaking drops no further than 0.2; limited survival
    /// teleport keeps to the server's limits (0 none).
    fn visor_teleport_allowed(&self, dest: [f64; 3]) -> bool {
        let Some(p) = self.player.as_ref() else { return false };
        let diff = [p.position.x - dest[0], p.position.y - dest[1], p.position.z - dest[2]];
        let horiz = (diff[0] * diff[0] + diff[2] * diff[2]).sqrt();
        if p.shift_key_down && diff[1] >= SNEAK_DROP_TOLERANCE {
            return false;
        }
        if p.may_fly || !super::vr_settings::vr_settings().limited_teleport {
            return true;
        }
        let s = super::visor_net::server_settings();
        // `visor$getJumpFactor` / `visor$getSpeedFactor`.
        let stuck = self.visor_stuck_factors();
        let factor = |jump: bool| {
            let f = if jump { horizon_client::motion::block_jump_factor_at } else { horizon_client::motion::block_speed_factor_at };
            f64::from(f(&self.world, &self.motion.blocks, &self.loop_context, p.position, p.ground.supporting_block))
                * stuck[usize::from(!jump)]
        };
        let over = |limit: i32, scale: f64, by: f64| limit > 0 && by > f64::from(limit) * scale + LIMIT_TOLERANCE;
        !(over(s.teleport_down, 1.0, diff[1])
            || over(s.teleport_up, factor(true), -diff[1])
            || over(s.teleport_forward, factor(false), horiz))
    }

    /// `updateDestination`.
    fn visor_teleport_destination(&mut self, hit: &Hit) -> horizon_client::Result<Option<[f64; 3]>> {
        let Some(mayfly) = self.player.as_ref().map(|p| p.may_fly) else { return Ok(None) };
        if self.visor_fluid_at(hit.pos) {
            if let Some(d) = self.visor_fluid_destination(hit)? {
                return Ok(Some(d));
            }
        } else if hit.face != [0, 1, 0] {
            let name = self.vr_block_name(hit.pos);
            if super::visor_room_climb::is_climbable(&name) {
                // updateClimbableDestination.
                let [x, y, z] = hit.pos.map(f64::from);
                let below = self.vr_block_name([hit.pos[0], hit.pos[1] - 1, hit.pos[2]]);
                let y = if below == name { y - 0.5 } else { y + 0.5 };
                return Ok(Some([x + 0.5, y, z + 0.5]));
            }
            if !mayfly && super::vr_settings::vr_settings().limited_teleport {
                return Ok(None);
            }
        }
        self.visor_solid_destination(hit)
    }

    /// Any fluid in the block (`!getFluidState(pos).isEmpty()`).
    fn visor_fluid_at(&self, pos: [i32; 3]) -> bool {
        use horizon_world::fluid::{FluidKind, FluidState};
        let state = self.world.block(pos[0], pos[1], pos[2]);
        self.pack
            .assets
            .registry
            .state(state)
            .and_then(|s| FluidState::from_block(s).ok())
            .is_some_and(|f| f.kind() != FluidKind::Empty)
    }

    /// The player's box with its feet at `at`.
    fn visor_player_box(&self, at: [f64; 3]) -> Option<Aabb> {
        let p = self.player.as_ref()?;
        let half = f64::from(p.dimensions.width) / 2.0;
        let height = f64::from(p.dimensions.height);
        Some(Aabb::new(
            WVec3::new(at[0] - half, at[1], at[2] - half),
            WVec3::new(at[0] + half, at[1] + height, at[2] + half),
        ))
    }

    /// `updateFluidDestination`: feet at the fluid block's bottom, at the hit or its centre.
    fn visor_fluid_destination(&mut self, hit: &Hit) -> horizon_client::Result<Option<[f64; 3]>> {
        let [bx, by, bz] = hit.pos.map(f64::from);
        let entities = self.player_entity_collisions();
        for at in [[hit.point[0], by, hit.point[2]], [bx + 0.5, by, bz + 0.5]] {
            let Some(bb) = self.visor_player_box(at) else { return Ok(None) };
            if self.vr_no_collision_with_entities(bb, &entities)? {
                return Ok(Some(at));
            }
        }
        Ok(None)
    }

    /// `updateSolidDestination`: on the collision top of the block below the hit or the hit
    /// block, where the player fits with ground within 0.125 (0.175 on a partial block).
    fn visor_solid_destination(&mut self, hit: &Hit) -> horizon_client::Result<Option<[f64; 3]>> {
        let entities = self.player_entity_collisions();
        let mut below = [hit.pos[0], hit.pos[1] - 1, hit.pos[2]];
        for _ in 0..2 {
            let top = self.block_collision_shape(below).boxes().iter().map(|b| b.max_position().y).reduce(f64::max);
            let Some(max_y) = top else {
                below[1] += 1;
                continue;
            };
            let y = f64::from(below[1]) + max_y;
            let extra = if max_y < 1.0 { SUB_BLOCK_LANDING_SLACK } else { 0.0 };
            let [bx, bz] = [f64::from(below[0]) + 0.5, f64::from(below[2]) + 0.5];
            for at in [[hit.point[0], y, hit.point[2]], [bx, y, bz]] {
                let Some(bb) = self.visor_player_box(at) else { return Ok(None) };
                let grow = LANDING_HEADROOM + extra;
                let (lo, hi) = (bb.min_position(), bb.max_position());
                let grown = Aabb::new(WVec3::new(lo.x, lo.y - grow, lo.z), WVec3::new(hi.x, hi.y + grow, hi.z));
                if self.vr_no_collision_with_entities(bb, &entities)?
                    && !self.vr_no_collision_with_entities(grown, &entities)?
                {
                    return Ok(Some(at));
                }
            }
            below[1] += 1;
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn vr_visor_teleport_gravity_ignores_roll() {
        let flat = super::down_without_roll(glam::Vec3::NEG_Z);
        assert!((flat - glam::Vec3::NEG_Y).length() < 1e-6);
        let up = super::down_without_roll(glam::Vec3::new(0.0, 0.6, -0.8));
        assert!(up.dot(glam::Vec3::new(0.0, 0.6, -0.8)).abs() < 1e-6 && up.y < 0.0);
    }
}
