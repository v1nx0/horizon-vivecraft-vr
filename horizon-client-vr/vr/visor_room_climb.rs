//! VisorModStudio's Visor `TaskRoomClimb` and `RoomTasksUtils.isBodyFree`.
//! This Source Code Form is subject to the Mozilla Public License, v. 2.0.
//! If a copy of the MPL was not distributed with this file, see https://mozilla.org/MPL/2.0/.

use super::vr_player::VrData;
use super::vr_settings::vr_settings;
use super::vr_trackers::{Grab, block_of, bounds, grab_box};
use super::{Game, Screen};
use glam::{DVec3, Vec3};
use horizon_client::Result;
use horizon_core::geometry::{Aabb, Vec3 as WorldVec3};
use std::sync::{Mutex, MutexGuard};

const HAND_DIRECTION_OFFSET: f64 = 0.2;
const HAND_DISTANCE_THRESHOLD: f64 = 0.5;
const TOP_OF_BLOCK_FRACTION: f64 = 0.82;
const CLIMB_GRAB_MICROS: u32 = 2_000;

#[derive(Clone, Copy)]
struct Contact {
    at: DVec3,
    block: [i32; 3],
    face: Grab,
    top: Option<f64>,
}

#[derive(Clone, Copy)]
struct Anchor {
    contact: Contact,
    room: Vec3,
}

#[derive(Default)]
struct RoomClimb {
    inside: [Option<Contact>; 2],
    /// Each hand's `anchoredPos` (kept after the hand lets go).
    last: [Option<Contact>; 2],
    anchor: Option<(usize, Anchor)>,
}

static CLIMB: Mutex<RoomClimb> = Mutex::new(RoomClimb {
    inside: [None; 2],
    last: [None; 2],
    anchor: None,
});

fn climb() -> MutexGuard<'static, RoomClimb> {
    CLIMB.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn climbing() -> bool {
    climb().anchor.is_some()
}

pub(super) fn is_climbable(name: &str) -> bool {
    matches!(name, "minecraft:ladder" | "minecraft:vine")
}

fn near_hand(data: VrData, hand: usize) -> Option<(Vec3, DVec3, DVec3)> {
    // `getHand`: the aim.
    let pose = data.poses.aim[hand]?;
    let room = pose.translation();
    let at = DVec3::from_array(data.room.to_world(room));
    let back = at - data.room.dir_to_world(pose.direction()).as_dvec3() * HAND_DIRECTION_OFFSET;
    Some((room, at, back))
}

fn pull(old: DVec3, delta: DVec3, block: [i32; 3], face: Grab, scale: f32) -> DVec3 {
    let mut next = old - delta;
    let offset = (1.0 - f64::from(scale.min(1.0))) * 0.5;
    match face {
        Grab::North => next.z = f64::from(block[2]) + 0.5 + offset,
        Grab::South => next.z = f64::from(block[2]) + 0.5 - offset,
        Grab::West => next.x = f64::from(block[0]) + 0.5 + offset,
        Grab::East => next.x = f64::from(block[0]) + 0.5 - offset,
    }
    next
}

impl Game<'_> {
    pub(super) fn visor_climb_hides_aim_effects(&self) -> bool {
        let hand = usize::from(self.visor_active_hand() == super::Hand::Off);
        // `TaskTeleport.onAllowClientFeaturesEvent`: the active hand aiming a teleport, too.
        climb().anchor.is_some_and(|(c, _)| c == hand) || (hand == 1 && super::visor_teleport::arc().is_some())
    }

    fn visor_room_climb_active(&self) -> bool {
        let settings = vr_settings();
        settings.visor
            && settings.room_climb
            && !settings.seated
            && (self.has_singleplayer_server() || super::visor_net::server_settings().room_climbing)
            && self.screen == Screen::Playing
            && !horizon_vr::gui_open()
            && self.sleeping.is_none()
            && self.riding.is_none()
            && self.player.as_ref().is_some_and(|p| {
                !p.health.dead_or_dying()
                    && !p.spectator
                    && !p.flying
                    && !p.fall_flying
                    && p.auto_spin_attack_ticks <= 0
                    && p.move_vector == [0.0, 0.0]
            })
    }

    /// `onClear`: lets go; the hands' inside flags and anchors stay.
    pub(super) fn visor_room_climb_clear(&mut self) {
        climb().anchor = None;
        if let Some(p) = self.player.as_mut() {
            p.vr_climb_no_gravity = false;
        }
    }

    pub(super) fn visor_room_climb_pre_tick(&mut self) {
        if !self.visor_room_climb_active() {
            self.visor_room_climb_clear();
        } else if let Some(p) = self.player.as_mut() {
            p.vr_climb_no_gravity = climb().anchor.is_some();
        }
    }

    /// The second result says whether a ladder or vine was examined, even if its wall was missed.
    fn visor_climb_contact(&self, at: DVec3, back: DVec3) -> (Option<Contact>, bool) {
        let mut point = at;
        let mut block = block_of(at.to_array());
        let mut name = self.vr_block_name(block);
        if !is_climbable(&name) {
            block = block_of(back.to_array());
            name = self.vr_block_name(block);
            if !is_climbable(&name) || self.block_collision_shape(block).is_empty() {
                return (None, false);
            }
            point = back;
        }
        let hand_box = bounds(at.to_array(), back.to_array());
        let intersects = |face| {
            let [x, y, z, xx, yy, zz] = grab_box(face);
            let [bx, by, bz] = block.map(f64::from);
            hand_box.intersects(Aabb::new(
                WorldVec3::new(bx + x, by + y, bz + z),
                WorldVec3::new(bx + xx, by + yy, bz + zz),
            ))
        };
        let (face, top) = if name == "minecraft:ladder" {
            let face = match self.vr_block_property(block, "facing").as_deref() {
                Some("north") => Some(Grab::North),
                Some("south") => Some(Grab::South),
                Some("east") => Some(Grab::East),
                Some("west") => Some(Grab::West),
                _ => None,
            };
            let top = self
                .block_collision_shape(block)
                .boxes()
                .iter()
                .map(|b| b.max_position().y)
                .reduce(f64::max);
            (face.filter(|&face| intersects(face)), top)
        } else {
            let [x, y, z] = block;
            let face = [
                ("east", [x + 1, y, z], Grab::West),
                ("west", [x - 1, y, z], Grab::East),
                ("north", [x, y, z - 1], Grab::South),
                ("south", [x, y, z + 1], Grab::North),
            ]
            .into_iter()
            .find_map(|(side, [x, y, z], face)| {
                (self.vr_block_property(block, side).as_deref() == Some("true")
                    && self.res.facts().get(self.world.block(x, y, z)).can_occlude
                    && intersects(face))
                .then_some(face)
            });
            (face, Some(1.0))
        };
        (
            face.map(|face| Contact {
                at: point,
                block,
                face,
                top,
            }),
            true,
        )
    }

    pub(super) fn visor_room_climb_tick(&mut self, data: VrData) -> Result<()> {
        if !self.visor_room_climb_active() {
            self.visor_room_climb_clear();
            return Ok(());
        }
        let mut state = climb();
        let mut anchored_this_tick = false;
        let mut hands = [None; 2];
        for c in 0..2 {
            let was_inside = state.inside[c];
            let hand = near_hand(data, c);
            hands[c] = hand;
            let last = state.last[c];
            let contact = hand.and_then(|(_, at, back)| {
                let (contact, climbable) = self.visor_climb_contact(at, back);
                if climbable {
                    return contact;
                }
                let contact = last?;
                (was_inside.is_some()
                    && contact.at.distance(at) <= HAND_DISTANCE_THRESHOLD
                    && is_climbable(&self.vr_block_name(block_of(contact.at.to_array()))))
                .then_some(contact)
            });
            state.inside[c] = contact;
            if let Some((hand, anchor)) = state.anchor.as_mut()
                && *hand == c
            {
                if let Some(contact) = contact {
                    anchor.contact.face = contact.face;
                } else {
                    state.anchor = None;
                }
            } else if !anchored_this_tick
                && was_inside.is_none()
                && let (Some(contact), Some((room, _, _))) = (contact, hand)
            {
                state.anchor = Some((c, Anchor { contact, room }));
                state.last[c] = Some(contact);
                anchored_this_tick = true;
                horizon_vr::haptic(c, CLIMB_GRAB_MICROS);
                self.visor_step_sound(contact.block, contact.at.to_array());
            }
        }
        if state.anchor.is_none() {
            for (c, hand) in hands.iter().enumerate() {
                if let (Some(contact), Some((room, _, _))) = (state.inside[c], *hand) {
                    state.anchor = Some((c, Anchor { contact, room }));
                    state.last[c] = Some(contact);
                    anchored_this_tick = true;
                    horizon_vr::haptic(c, CLIMB_GRAB_MICROS);
                    break;
                }
            }
        }
        let p = self
            .player
            .as_mut()
            .expect("room climbing requires a player");
        let Some((c, mut anchor)) = state.anchor else {
            p.vr_climb_no_gravity = false;
            return Ok(());
        };
        let (room, at, _) = hands[c].expect("an anchored hand has a pose");
        let delta = at - DVec3::from_array(data.room.to_world(anchor.room));
        anchor.room = room;
        state.anchor = Some((c, anchor));
        drop(state);

        p.vr_climb_no_gravity = true;
        p.velocity.y = 0.0;
        if !anchored_this_tick {
            p.velocity.x = 0.0;
            p.velocity.z = 0.0;
        }
        p.fall_distance = 0.0;
        let old = DVec3::new(p.position.x, p.position.y, p.position.z);
        let Contact { at, face, top, .. } = anchor.contact;
        let block = block_of(at.to_array());
        let mut next = pull(old, delta, block, face, data.room.scale).to_array();
        let entities = self.player_entity_collisions();
        let hmd = data.poses.hmd;
        let pivot_y = (hmd.translation() + hmd.rotation() * Vec3::new(0.0, -0.1, 0.1)).y;
        if let Some(top) = top
            && room.y <= pivot_y / 2.0
            && at.y > f64::from(block[1]) + top * TOP_OF_BLOCK_FRACTION
        {
            // Visor projects the HMD direction onto X for the mantle nudge.
            let nudge = Vec3::new(data.hmd_dir().x * 0.1, 0.0, 0.0);
            let dx = if nudge.length() < 1e-5 {
                0.0
            } else {
                f64::from(nudge.x.signum()) * 0.1
            };
            let up = [old.x + dx, f64::from(block[1]) + top, old.z];
            if let Some(bb) = self.vr_player_box_at(up)
                && self.vr_no_collision_with_entities(bb, &entities)?
            {
                next = up;
                // Visor also forgets both hands' inside flags here.
                let mut state = climb();
                state.anchor = None;
                state.inside = [None; 2];
                drop(state);
                self.player.as_mut().unwrap().vr_climb_no_gravity = false;
            }
        }
        let valid = self.vr_find_valid_pos(next, false, |game, [x, y, z], bounds| {
            // Visor sets the feet before asking for collisions. Some block shapes read
            // those coordinates. Move the room only once, to the successful candidate.
            let previous = std::mem::replace(
                &mut game.player.as_mut().unwrap().position,
                WorldVec3::new(x, y, z),
            );
            let clear = game.vr_no_collision_with_entities(bounds, &entities);
            game.player.as_mut().unwrap().position = previous;
            clear
        })?;
        self.vr_set_player_pos(valid);
        self.visor_climb_reset_server_fall();
        Ok(())
    }

    fn visor_climb_reset_server_fall(&self) {
        if let Some(server) = self.integrated.as_ref() {
            let uuid = self.own_uuid();
            server.post(move |game| {
                if let Some(host) = game.lan.as_mut() {
                    let conn = host
                        .hub
                        .online_players()
                        .find(|p| p.uuid == uuid)
                        .map(|p| p.conn);
                    if let Some(conn) = conn {
                        host.hub.update_guest(conn, |guest| {
                            if let Some(p) = guest.motion.as_mut() {
                                p.fall_distance = 0.0;
                            }
                        });
                    }
                }
            });
        } else if !self.has_singleplayer_server() {
            self.visor_net_climbing();
        }
    }
}

#[cfg(test)]
#[test]
fn vr_visor_room_climb_pulls_along_wall_and_centers_at_world_scale() {
    let old = DVec3::new(10.0, 20.0, 30.0);
    let delta = DVec3::new(0.25, -0.5, -0.25);
    assert_eq!(
        pull(old, delta, [10, 20, 30], Grab::North, 0.5),
        DVec3::new(9.75, 20.5, 30.75)
    );
    assert_eq!(
        pull(old, delta, [10, 20, 30], Grab::East, 2.0),
        DVec3::new(10.5, 20.5, 30.25)
    );
}
