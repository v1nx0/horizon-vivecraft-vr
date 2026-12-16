/* SPDX-License-Identifier: MPL-2.0 */
/* Ported from Visor by VisorModStudio, under the Mozilla Public License 2.0. */
//! The render-stage pose from Visor's VRRemotePlayerImpl and RemotePlayerPose.

use super::Game;
use super::visor_net::{RemoteVr, remote_vr};
use super::visor_proto::{PoseData, PoseElement};
use glam::{DVec3, Quat, Vec3};
use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy)]
struct Sample {
    raw: [PoseElement; 3],
    scale: f32,
    turn: f32,
}

impl Sample {
    fn new(player: &RemoteVr, pose: &PoseData) -> Self {
        let turn = if player.rotation_y.is_finite() {
            player.rotation_y
        } else {
            0.0
        };
        let undo_turn = Quat::from_rotation_y(-turn);
        Self {
            raw: [pose.hmd, pose.main_hand, pose.offhand].map(|mut element| {
                element.position = if element.position.is_finite() {
                    undo_turn * element.position
                } else {
                    Vec3::ZERO
                };
                let length = element.orientation.length();
                element.orientation = undo_turn
                    * if length.is_finite() && length > 1e-6 {
                        element.orientation / length
                    } else {
                        Quat::IDENTITY
                    };
                element
            }),
            scale: if player.world_scale.is_finite() && player.world_scale > 0.0 {
                player.world_scale
            } else {
                1.0
            },
            turn,
        }
    }
}

pub(super) struct RenderPose {
    pub elements: [PoseElement; 3],
    pub origin: DVec3,
}

fn interpolate([previous, current]: [Sample; 2], origin: DVec3, partial: f32) -> RenderPose {
    let (mut from, mut to) = (previous.turn, current.turn);
    if (to - from).abs() > PI {
        if to > from {
            from += TAU;
        } else {
            to += TAU;
        }
    }
    let turn = Quat::from_rotation_y(from * (1.0 - partial) + to * partial);
    let scale = previous.scale * (1.0 - partial) + current.scale * partial;
    let elements = std::array::from_fn(|i| {
        let (a, b) = (previous.raw[i], current.raw[i]);
        PoseElement {
            kind: b.kind,
            // Keep the offset separate so distant entities retain the precision of their feet.
            position: turn * (a.position.lerp(b.position, partial) * scale),
            orientation: turn * a.orientation.slerp(b.orientation, partial).normalize(),
        }
    });
    RenderPose { elements, origin }
}

#[derive(Default)]
pub(super) struct ArmState {
    pub yaw: Option<f32>,
    pub anchor: Option<f32>,
}

#[derive(Default)]
struct PlayerState {
    samples: Option<[Sample; 2]>,
    arms: [ArmState; 2],
}

thread_local! {
    static PLAYERS: RefCell<HashMap<u128, PlayerState>> = RefCell::default();
}

pub(super) fn clear() {
    PLAYERS.with_borrow_mut(HashMap::clear);
}

impl Game<'_> {
    pub(super) fn tick_visor_remote_poses(&self) {
        let Some(remote) = &self.remote else { return };
        PLAYERS.with_borrow_mut(|players| {
            let mut previous = std::mem::take(players);
            for &uuid in remote.level_players.values() {
                let Some(vr) = remote_vr(uuid) else { continue };
                let state = previous.remove(&uuid).unwrap_or_default();
                let current = Sample::new(&vr, &vr.pose);
                let old = state
                    .samples
                    .map_or_else(|| Sample::new(&vr, &vr.prev_pose), |s| s[1]);
                players.insert(
                    uuid,
                    PlayerState {
                        samples: Some([old, current]),
                        ..state
                    },
                );
            }
        });
    }
}

pub(super) fn with_render_pose<T>(
    uuid: u128,
    vr: &RemoteVr,
    origin: DVec3,
    partial: f32,
    draw: impl FnOnce(RenderPose, &mut [ArmState; 2]) -> T,
) -> T {
    PLAYERS.with_borrow_mut(|players| {
        let state = players.entry(uuid).or_default();
        let samples = state
            .samples
            .unwrap_or_else(|| [Sample::new(vr, &vr.prev_pose), Sample::new(vr, &vr.pose)]);
        draw(interpolate(samples, origin, partial), &mut state.arms)
    })
}

#[cfg(test)]
mod tests {
    use super::super::visor_proto::BodyPart;
    use super::*;

    #[test]
    fn vr_visor_remote_interpolates_room_pose_across_turn_wrap() {
        let element = PoseElement {
            kind: BodyPart::Head,
            position: Vec3::X,
            orientation: Quat::IDENTITY,
        };
        let previous = Sample {
            raw: [element; 3],
            scale: 1.0,
            turn: 350_f32.to_radians(),
        };
        let current = Sample {
            raw: [PoseElement {
                position: Vec3::new(3.0, 2.0, 0.0),
                orientation: Quat::from_rotation_x(PI / 2.0),
                ..element
            }; 3],
            scale: 3.0,
            turn: 10_f32.to_radians(),
        };
        let feet = DVec3::new(10.0, 20.0, 30.0);
        let pose = interpolate([previous, current], feet, 0.5);
        let hmd = pose.elements[0];
        assert!(
            (pose.origin + hmd.position.as_dvec3() - DVec3::new(14.0, 22.0, 30.0)).length() < 1e-5
        );
        let direction = hmd.orientation * Vec3::NEG_Z;
        assert!((direction - Vec3::new(0.0, 1.0, -1.0).normalize()).length() < 1e-5);
    }
}
