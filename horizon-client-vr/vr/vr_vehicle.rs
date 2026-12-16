//! Vivecraft's boat controls in standing VR, ported from VivecraftMod (LGPL-3.0,
//! https://github.com/Vivecraft/VivecraftMod): `AbstractBoatMixin` (stick turning, tank controls
//! with `vehicleRotation`) and `RowTracker` (`realisticRowEnabled`: swing both arms to row).
use super::vr_player::{vr_player, wrap_degrees, yaw_of};
use std::sync::Mutex;

/// Visor's `TaskBoat` oars this tick: right, left, forward (zero while inactive).
static VISOR_OARS: Mutex<[f32; 3]> = Mutex::new([0.0; 3]);

impl super::Game<'_> {
    /// Visor's `TaskBoat.onRun`: hands focused on an overlay or using an item do not row; past
    /// 0.2 forward the boat goes straight.
    pub(super) fn visor_boat_tracker(&mut self) {
        let vs = super::vr_settings::vr_settings();
        // `isActive`: alive, no screen, riding a boat.
        let active = vs.visor
            && vs.row
            && self.screen == super::Screen::Playing
            && !horizon_vr::gui_open()
            && self.player.as_ref().is_some_and(|p| !p.health.dead_or_dying())
            && self.riding.is_some_and(|id| self.boats.iter().any(|b| b.id == id));
        let used = self.used_hand();
        let speed = |hand: usize, h: &super::vr_trackers::History| {
            let hand_enum = if hand == 0 { super::Hand::Main } else { super::Hand::Off };
            if horizon_vr::cursor_focus(hand).is_some() || used == Some(hand_enum) {
                0.0
            } else {
                h.average_speed(0.5)
            }
        };
        let oars = vr_player().as_ref().filter(|_| active).map_or([0.0; 3], |vr| {
            let h = &vr.trackers.controller_history;
            let mut r = (speed(0, &h[0]) - 0.5).max(0.0);
            let mut l = (speed(1, &h[1]) - 0.5).max(0.0);
            let f = if r > 0.0 && l > 0.0 { ((r + l) / 2.0).min(2.0) } else { 0.0 };
            r = r.min(1.0);
            l = l.min(1.0);
            if f > 0.2 {
                (r, l) = (0.0, 0.0);
            }
            [r, l, f]
        });
        *VISOR_OARS.lock().unwrap_or_else(|e| e.into_inner()) = oars;
    }
}

/// Visor's `TaskVehicle` turning state.
struct VisorVehicle {
    riding: Option<u32>,
    rotation_deg: f32,
    cooldown: u8,
    minecart_timer: u8,
}

static VISOR_VEHICLE: Mutex<VisorVehicle> =
    Mutex::new(VisorVehicle { riding: None, rotation_deg: 0.0, cooldown: 0, minecart_timer: 3 });

impl super::Game<'_> {
    /// The vehicle's yaw, and for a minecart its move this tick and its velocity.
    fn visor_vehicle(&self, id: u32) -> Option<(f32, Option<([f64; 3], [f64; 3])>)> {
        if let Some(c) = self.carts.iter().find(|c| c.id == id) {
            let d = [c.position.x - c.previous.x, c.position.y - c.previous.y, c.position.z - c.previous.z];
            return Some((c.yaw, Some((d, [c.velocity.x, c.velocity.y, c.velocity.z]))));
        }
        if let Some(b) = self.boats.iter().find(|b| b.id == id) {
            return Some((b.yaw, None));
        }
        self.mobs.iter().find(|m| m.id == id).map(|m| (m.yaw, None))
    }

    /// Visor's `TaskVehicle`: on mounting (not a minecart) the room turns so the headset faces
    /// the vehicle; a moving minecart turns the room with its track, by at most
    /// `max(200 * speed², 10)` degrees a tick. Other vehicles leave the room's turn alone.
    pub(super) fn visor_vehicle_tick(&mut self, data: &super::vr_player::VrData) {
        let riding = self.riding.and_then(|id| self.visor_vehicle(id).map(|v| (id, v)));
        let mut guard = vr_player();
        let Some(vr) = guard.as_mut() else { return };
        let mut t = VISOR_VEHICLE.lock().unwrap_or_else(|e| e.into_inner());
        let Some((id, (yaw, cart))) = riding else {
            // onStopRiding / not a passenger.
            t.riding = None;
            t.minecart_timer = 3;
            return;
        };
        if t.riding != Some(id) {
            // onStartRiding.
            t.riding = Some(id);
            t.rotation_deg = vr.world_rotation;
            t.cooldown = 2;
            if cart.is_none() {
                let hmd_yaw = yaw_of(data.room.dir_to_world(data.poses.hmd.direction()));
                vr.world_rotation = (vr.world_rotation - wrap_degrees(yaw % 360.0 - hmd_yaw)) % 360.0;
            }
        }
        t.cooldown = t.cooldown.saturating_sub(1);
        if t.cooldown > 0 {
            t.minecart_timer = 3;
            t.rotation_deg = yaw;
            return;
        }
        let Some((delta, velocity)) = cart else { return };
        let moving = (delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]).sqrt() > 0.001;
        if moving {
            t.minecart_timer = t.minecart_timer.saturating_sub(1);
        } else {
            t.minecart_timer = 3;
        }
        let target = if moving {
            (-delta[0]).atan2(delta[2]).to_degrees() as f32 - 180.0
        } else {
            t.rotation_deg
        };
        if t.minecart_timer > 0 {
            t.rotation_deg = target;
        }
        let speed = (velocity[0] * velocity[0] + velocity[2] * velocity[2]).sqrt() as f32;
        let max_step = (200.0 * speed * speed).max(10.0);
        let step = wrap_degrees(target - t.rotation_deg).clamp(-max_step, max_step);
        vr.world_rotation = (vr.world_rotation - step) % 360.0;
        t.rotation_deg = (t.rotation_deg + step) % 360.0;
        if t.rotation_deg < 0.0 {
            t.rotation_deg += 360.0;
        }
    }
}

/// Visor's `BoatMixin` analog steering: the turn step is the walk stick's left impulse.
pub(crate) fn visor_turn_steps() -> Option<(f32, f32)> {
    if !super::vr_settings::vr_settings().visor {
        return None;
    }
    let left = horizon_vr::pad().map_or(0.0, |p| -p.left[0]);
    Some((left, -left))
}

/// Visor's `BoatMixin.applyRowing`, before the push: forward held steers toward the offhand,
/// else the oars row (or the stick's turn and push are damped). Returns the forward push and
/// the inputs for the paddles.
pub(crate) fn visor_control_boat(input: [bool; 4], boat_yaw: f32, delta_rotation: &mut f32, forward: f32) -> (f32, [bool; 4]) {
    let hand_yaw = input[2]
        .then(|| vr_player().as_ref().and_then(|v| v.pre).map(|d| yaw_of(d.controller_dir(1))))
        .flatten()
        .unwrap_or(boat_yaw);
    let oars = *VISOR_OARS.lock().unwrap_or_else(|e| e.into_inner());
    visor_boat_push(input, boat_yaw, hand_yaw, oars, delta_rotation, forward)
}

/// [`visor_control_boat`] given the offhand's yaw and `TaskBoat`'s oars (right, left, forward).
fn visor_boat_push(
    input: [bool; 4],
    boat_yaw: f32,
    hand_yaw: f32,
    [r, l, f]: [f32; 3],
    delta_rotation: &mut f32,
    forward: f32,
) -> (f32, [bool; 4]) {
    let [mut left, mut right, mut up, down] = input;
    if up {
        *delta_rotation = 0.0;
        let off = wrap_degrees(boat_yaw - hand_yaw).abs();
        let forward = if off < 60.0 {
            0.06
        } else if off > 150.0 {
            -0.01
        } else {
            0.008
        };
        return (forward, input);
    }
    if r + l + f <= 0.1 {
        *delta_rotation *= 0.8;
        return (forward * 0.7, input);
    }
    *delta_rotation += (l - r) / 1.5;
    left |= *delta_rotation < 0.0;
    right |= *delta_rotation > 0.0;
    let rowed = (0.06 * f).min(0.04);
    up |= rowed > 0.0;
    (rowed, [left, right, up, down])
}

/// `RowTracker.activeProcess`'s oars: right, left, forward.
fn oars() -> [f32; 3] {
    const MIN_SPEED: f32 = 0.5;
    const MAX_SPEED: f32 = 2.0;
    let guard = vr_player();
    let Some(vr) = guard.as_ref() else {
        return [0.0; 3];
    };
    // RowTracker.isActive: `realisticRowEnabled`, no rowing while the bow is notched.
    if !super::vr_settings::vr_settings().row || vr.trackers.bow.is_notched() {
        return [0.0; 3];
    }
    let h = &vr.trackers.controller_history;
    let r = (h[0].average_speed(0.5) - MIN_SPEED).max(0.0);
    let l = (h[1].average_speed(0.5) - MIN_SPEED).max(0.0);
    let f = if r > 0.0 && l > 0.0 { (r + l) / 2.0 } else { 0.0 };
    [r.min(MAX_SPEED), l.min(MAX_SPEED), f.min(MAX_SPEED)]
}

/// `controlBoat` in VR: the boat's inputs `[left, right, up, down]`, its yaw, and its
/// `delta_rotation` and `acceleration` as vanilla left them before the push; returns the
/// acceleration and the inputs (for the paddles) Vivecraft leaves.
pub(crate) fn vr_control_boat(
    input: [bool; 4],
    boat_yaw: f32,
    delta_rotation: &mut f32,
    acceleration: f32,
) -> (f32, [bool; 4]) {
    let Some(pad) = horizon_vr::pad() else {
        return (acceleration, input);
    };
    let [mut left, mut right, mut up, down] = input;
    // `vivecraft$inputLeft/Right`: turning by the stick's amount, not 1.
    let move_x = -pad.left[0];
    if left {
        *delta_rotation += 1.0 - move_x;
    }
    if right {
        *delta_rotation += -move_x - 1.0;
    }
    let mut acceleration = acceleration;
    if up {
        // The offhand controller's yaw (`FreeMove.CONTROLLER`), tank controls.
        let Some(yaw) = vr_player()
            .as_ref()
            .and_then(|v| v.pre)
            .map(|d| yaw_of(d.controller_dir(1)))
        else {
            return (acceleration, input);
        };
        let difference = wrap_degrees(boat_yaw - yaw);
        acceleration = if difference.abs() < 30.0 {
            0.04
        } else if difference.abs() > 150.0 {
            -0.005
        } else if difference != 0.0 {
            0.005
        } else {
            0.0
        };
        if difference.abs() > 10.0 && difference.abs() < 150.0 {
            *delta_rotation -= difference.signum() * ((difference.abs() - 25.0).max(0.0) / 40.0).min(1.0);
        }
    } else {
        let [r, l, f] = oars();
        if r + l + f > 0.0 {
            *delta_rotation += l / 1.5;
            *delta_rotation -= r / 1.5;
            if *delta_rotation < 0.0 {
                left = true;
            }
            if *delta_rotation > 0.0 {
                right = true;
            }
            acceleration = (0.06 * f).min(0.04);
            if acceleration > 0.0 {
                up = true;
            }
        }
    }
    (acceleration, [left, right, up, down])
}

#[cfg(test)]
#[test]
fn vr_visor_boat_steers_to_hand_and_rows() {
    let mut turn = 5.0;
    // Forward held: ahead, sideways, behind the boat.
    assert_eq!(visor_boat_push([false, false, true, false], 90.0, 100.0, [0.0; 3], &mut turn, 0.04).0, 0.06);
    assert_eq!(turn, 0.0);
    assert_eq!(visor_boat_push([false, false, true, false], 90.0, 180.0, [0.0; 3], &mut turn, 0.04).0, 0.008);
    assert_eq!(visor_boat_push([false, false, true, false], 90.0, -90.0, [0.0; 3], &mut turn, 0.04).0, -0.01);
    // Not rowing: the stick's turn and push are damped.
    let mut turn = 10.0;
    assert_eq!(visor_boat_push([true, false, false, false], 0.0, 0.0, [0.0; 3], &mut turn, 0.1).0, 0.1 * 0.7);
    assert_eq!(turn, 8.0);
    // Left oar alone turns right (the boat's delta rotation grows) and pushes nothing.
    let mut turn = 0.0;
    let (push, [left, right, up, _]) = visor_boat_push([false; 4], 0.0, 0.0, [0.0, 0.6, 0.0], &mut turn, 0.0);
    assert!((turn - 0.4).abs() < 1e-6 && right && !left && !up && push == 0.0);
    // Both oars: forward capped at vanilla's 0.04.
    let (push, [_, _, up, _]) = visor_boat_push([false; 4], 0.0, 0.0, [0.0, 0.0, 1.0], &mut 0.0, 0.0);
    assert!(push == 0.04 && up);
}
