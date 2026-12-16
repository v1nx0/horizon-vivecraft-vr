/* SPDX-License-Identifier: MPL-2.0 */
/* Ported from Visor by VisorModStudio, under the Mozilla Public License 2.0. */
//! Visor's two third-person avatar renderers share CenteredArmsPlayerMesh.

use super::Game;
use super::visor_net::remote_vr;
use super::visor_remote::{ArmState, with_render_pose};
use glam::{DVec3, Mat4, Quat, Vec3};
use horizon_client::mobs::{Mob, Part, anim};
use horizon_core::geometry::trig::{Mth, atan2};
use std::cell::RefCell;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::{Arc, Mutex, Weak};

type MeshCache = [Option<(Weak<Part>, Arc<Part>)>; 2];
thread_local! {
    static MESHES: RefCell<MeshCache> = const { RefCell::new([None, None]) };
}

fn mk_mesh(source: &Arc<Part>, slim: bool) -> Arc<Part> {
    MESHES.with_borrow_mut(|meshes| {
        let slot = &mut meshes[usize::from(slim)];
        if let Some((original, mesh)) = slot
            && original.as_ptr() == Arc::as_ptr(source)
        {
            return mesh.clone();
        }

        let mut model = (**source).clone();
        let half_width = if slim { 1.5 } else { 2.0 };
        for arm in &mut model.children {
            let side = match arm.name.as_str() {
                "left_arm" => 1.0,
                "right_arm" => -1.0,
                _ => continue,
            };
            let shift = side * (half_width - 1.0);
            for v in arm.polygons.iter_mut().flat_map(|p| &mut p.vertices) {
                v[0] -= shift;
            }
            for v in arm
                .children
                .iter_mut()
                .flat_map(|p| &mut p.polygons)
                .flat_map(|p| &mut p.vertices)
            {
                v[0] -= shift;
                if slim {
                    // Visor's slim sleeve expands 0.12 pixels on each face.
                    v[0] -= v[0].signum() * 0.13;
                    v[1] -= (v[1] - 4.0).signum() * 0.13;
                    v[2] -= v[2].signum() * 0.13;
                }
            }
        }

        let mesh = Arc::new(model);
        *slot = Some((Arc::downgrade(source), mesh.clone()));
        mesh
    })
}

fn yaw(x: f32, z: f32) -> f32 {
    atan2(f64::from(-x), f64::from(z)) as f32
}

fn pitch(direction: Vec3) -> f32 {
    let length = direction.length();
    if length > 1e-6 {
        (direction.y / length).clamp(-1.0, 1.0).asin()
    } else {
        0.0
    }
}

fn head_yaw(orientation: Quat, forward: Vec3) -> f32 {
    if forward.x * forward.x + forward.z * forward.z > 0.05 {
        return yaw(forward.x, forward.z);
    }
    // Remove the roll about local Z before deriving yaw near the vertical pole.
    let (z, w) = (orientation.z, orientation.w);
    let twist = z * z + w * w;
    if twist <= 1e-8 {
        return 0.0;
    }
    let n = twist.sqrt();
    let up = orientation * Quat::from_xyzw(0.0, 0.0, -z / n, w / n) * Vec3::Y;
    if forward.y >= 0.0 {
        yaw(-up.x, -up.z)
    } else {
        yaw(up.x, up.z)
    }
}

fn wrap(angle: f32) -> f32 {
    let angle = angle % TAU;
    if angle > PI {
        angle - TAU
    } else if angle < -PI {
        angle + TAU
    } else {
        angle
    }
}

fn arm_pose(
    forward: Vec3,
    body_yaw: f32,
    left: bool,
    slim: bool,
    state: &mut ArmState,
) -> [f32; 6] {
    if forward.x * forward.x + forward.z * forward.z > 0.05 * 0.05 {
        state.yaw = Some(yaw(forward.x, forward.z));
    }
    let delta = wrap(state.yaw.unwrap_or(body_yaw) - body_yaw);
    let cross = 35_f32.to_radians();
    let behind = 170_f32.to_radians();
    let (lo, hi) = if left {
        (-behind, cross)
    } else {
        (-cross, behind)
    };
    let delta = if (lo..=hi).contains(&delta) {
        state.anchor = None;
        delta
    } else {
        *state.anchor.get_or_insert_with(|| {
            if wrap(lo - delta).abs() <= wrap(hi - delta).abs() {
                lo
            } else {
                hi
            }
        })
    };

    let pivot = if slim { 5.5 } else { 6.0 };
    [
        if left { pivot } else { -pivot },
        if slim { 2.5 } else { 2.0 },
        0.0,
        -FRAC_PI_2 - pitch(forward),
        delta,
        0.0,
    ]
}

/// How far the hand is rolled about where it points, from upright (`visor$applyHandPose`).
fn aim_roll(turn: Quat) -> f32 {
    let aim = turn * Vec3::NEG_Z;
    let across = |v: Vec3| v - aim * v.dot(aim);
    let mut upright = across(Vec3::Y);
    if upright.length_squared() < 1e-6 {
        upright = across(Vec3::NEG_Z);
    }
    let (upright, up) = (upright.normalize_or_zero(), across(turn * Vec3::Y).normalize_or_zero());
    upright.cross(up).dot(aim).atan2(upright.dot(up).clamp(-1.0, 1.0))
}

#[test]
fn vr_visor_a_held_item_rolls_with_the_hand() {
    assert!(aim_roll(Quat::from_rotation_y(1.0)).abs() < 1e-6);
    // About local Z, which points back along the aim.
    assert!((aim_roll(Quat::from_rotation_x(0.4) * Quat::from_rotation_z(0.5)) + 0.5).abs() < 1e-5);
}

impl Game<'_> {
    /// `VRItemPoseDefault.getTransformType` of a held stack.
    pub(super) fn visor_kind_of(&self, s: &super::ItemStack, main_hand: bool) -> super::vr_render::VisorKind {
        use horizon_core::use_animation::UseAnimation;
        let anim = self.item_use_animation(s);
        let block = self.pack.assets.registry.default_state(&s.item).is_some();
        // ItemModelResolver at GROUND: a block item lit like a block is 3D.
        let flat = block && {
            let owner = self.player_owner(Some(s));
            let cit = if main_hand { horizon_client::cit::Hand::Main } else { horizon_client::cit::Hand::Off };
            !self
                .resolve_item_in_hand(s, horizon_assets::item_model::DisplayContext::Ground, Some(&owner), 0, cit)
                .uses_block_light()
        };
        super::vr_render::visor_kind(
            &s.item,
            matches!(anim, UseAnimation::Eat | UseAnimation::Drink),
            matches!(anim, UseAnimation::TootHorn),
            block,
            flat,
        )
    }

    /// `ItemInHandLayerMixin.visor$applyHandPose`: a tracked avatar holds its item as Visor's
    /// hands do, rolled with the controller.
    pub(super) fn visor_avatar_item(&self, m: &Mob, off_hand: bool, stack: &super::ItemStack, partial: f32) -> Option<Mat4> {
        m.extra.tracked_avatar_pose?;
        let hand = usize::from(off_hand);
        let own = self.player_model.as_ref().is_some_and(|p| p.id == m.id);
        let (turn, aim_to_grip) = if own {
            let aim = horizon_vr::poses()?.aim[hand]?;
            (horizon_vr::render_room()?.turn() * aim.rotation(), self.vr_hands()?[hand].as_ref()?.aim_to_grip)
        } else {
            let uuid = self.remote_player_uuid(m.id)?;
            let vr = remote_vr(uuid)?;
            let turn = with_render_pose(uuid, &vr, DVec3::ZERO, partial, |pose, _| pose.elements[1 + hand].orientation);
            (turn, Quat::from_rotation_x(vr.gun_angle.to_radians()))
        };
        let used = (m.extra.using_item > 0 && m.extra.using_off_hand == off_hand).then_some(m.extra.using_item as f32);
        let riptide = stack.enchantment_level("minecraft:riptide") as f32;
        let trident = super::vr_render::VisorTrident {
            riptide,
            wet: riptide > 0.0 && m.extra.swim.in_water,
            spinning: riptide > 0.0 && m.extra.auto_spin_attack,
            tick: self.world.game_time as f32,
            partial,
            own: false,
        };
        let swings = m.extra.swing_right_arm.map_or(!off_hand, |right| right == (off_hand == m.main_arm_left()));
        let stab = (m.extra.swing_stab && swings).then(|| anim::state(m, partial).swing);
        let spear = super::vr_render::visor_spear_motion(&stack.item, stab, used.map(|t| t + partial), 0.0);
        let use_left = used.map(|t| (self.use_duration(stack) as f32 - t).max(0.0));
        Some(
            Mat4::from_rotation_z(-aim_roll(turn))
                * super::vr_render::visor_item_pose(
                    self.visor_kind_of(stack, !off_hand),
                    !off_hand,
                    aim_to_grip,
                    use_left,
                    used.unwrap_or(0.0),
                    trident,
                    spear,
                ),
        )
    }

    /// Prepare a render-only avatar so armor, held items and other layers see the same pose.
    pub(super) fn visor_remote_avatar(&self, mob: &Mob, partial: f32) -> Option<Mob> {
        let uuid = self.remote_player_uuid(mob.id)?;
        let vr = remote_vr(uuid)?;
        // The registry falls back to hands_only for unknown body types. Both draw
        // the whole skin in third person, including the vanilla animated legs.
        let full = vr.body_type == "full_body";
        let feet = |p: horizon_core::geometry::Vec3| DVec3::new(p.x, p.y, p.z);
        let origin = feet(mob.previous).lerp(feet(mob.position), f64::from(partial));
        Some(with_render_pose(
            uuid,
            &vr,
            origin,
            partial,
            |pose, arms| {
                let [hmd, main, off] = pose.elements;
                let hmd_y = pose.origin.y + f64::from(hmd.position.y);
                let turns = [hmd.orientation, main.orientation, off.orientation];
                let mut avatar = vr_avatar(mob, partial, turns, vr.left_handed, full, hmd_y, 1.0, arms);
                if vr.full_height.is_finite() && vr.full_height > 0.0 {
                    avatar.extra.model_scale = mob.model_scale() * (vr.full_height / 1.52);
                }
                avatar
            },
        ))
    }

    /// The player's own body shows to themself: Visor's full body (`VRRenderState.isSelfModelRender`).
    pub(crate) fn visor_full_body(&self) -> bool {
        let s = super::vr_settings::vr_settings();
        s.visor && s.full_body && self.visor_self_tracked()
    }

    /// Visor's third-person camera is on: it alone sees the player's whole model
    /// (`isSelfModelRenderCamera`).
    pub(crate) fn visor_camera_body(&self) -> bool {
        super::vr_settings::vr_settings().visor && horizon_vr::camera().is_some() && self.visor_self_tracked()
    }

    fn visor_self_tracked(&self) -> bool {
        self.vr_running()
            && !self.own_body_in_view()
            && self.player.as_ref().is_some_and(|p| !p.health.dead_or_dying())
    }

    /// The player's own model posed by their own headset and hands, as others see it.
    pub(crate) fn visor_own_avatar(&self, mob: &Mob, partial: f32) -> Option<Mob> {
        static ARMS: Mutex<Option<[ArmState; 2]>> = Mutex::new(None);
        let (poses, room) = (horizon_vr::poses()?, horizon_vr::render_room()?);
        let turn = |p: &horizon_vr::Pose| room.turn() * p.rotation();
        let hmd = turn(&poses.hmd);
        let turns = [hmd, poses.aim[0].as_ref().map_or(hmd, turn), poses.aim[1].as_ref().map_or(hmd, turn)];
        let hmd_y = room.to_world(poses.hmd.translation())[1];
        let full = super::vr_settings::vr_settings().full_body;
        let mut arms = ARMS.lock().unwrap_or_else(|e| e.into_inner());
        let arms = arms.get_or_insert_with(Default::default);
        Some(vr_avatar(mob, partial, turns, horizon_vr::reversed(), full, hmd_y, room.scale, arms))
    }

    /// `VRPlayerModelFull` of the player themself (`WITHOUT_HANDS`): the vanilla animations under
    /// the headset's yaw.
    pub(crate) fn visor_full_body_geometry(&self, camera: DVec3, alpha: f64, out: &mut Vec<super::Vertex>) {
        if !self.visor_full_body() {
            return;
        }
        let Some(m) = self.player_model.as_ref() else { return };
        let Some(mut m) = self.visor_own_avatar(m, alpha as f32) else { return };
        m.extra.tracked_avatar_pose = None;
        self.own_model_geometry(&m, true, camera, alpha, out);
    }
}

/// `VRPlayerRendererFull` and `VRPlayerModelFull`: `mob` turned and posed by its headset and
/// hands (`turns`: head, main, offhand, in the world), the headset at `hmd_y`.
#[allow(clippy::too_many_arguments)]
fn vr_avatar(
    mob: &Mob,
    partial: f32,
    [hmd, main, off]: [Quat; 3],
    left_handed: bool,
    full: bool,
    hmd_y: f64,
    world_scale: f32,
    arms: &mut [ArmState; 2],
) -> Mob {
    let gaze = hmd * Vec3::NEG_Z;
    let body_yaw = head_yaw(hmd, gaze);
    let (right, left) = if left_handed { (off, main) } else { (main, off) };
    let mut right = arm_pose(
        right * Vec3::NEG_Z,
        body_yaw,
        false,
        mob.slim,
        &mut arms[0],
    );
    let mut left = arm_pose(
        left * Vec3::NEG_Z,
        body_yaw,
        true,
        mob.slim,
        &mut arms[1],
    );
    let swing = anim::state(mob, partial).swing;
    if let Some(right_swing) = mob.extra.swing_right_arm
        && swing > 0.0
        && !mob.extra.swing_stab
    {
        let twist = (swing.sqrt() * TAU).msin() * if right_swing { 0.2 } else { -0.2 };
        right[4] += twist;
        left[4] += twist;
        let arm = if right_swing { &mut right } else { &mut left };
        let ease = 1.0 - (1.0 - swing).powi(4);
        arm[3] -= (ease * PI).msin() * 1.2;
        arm[4] += twist;
        arm[5] -= (swing * PI).msin() * 0.4;
    }

    let mut avatar = mob.clone();
    avatar.extra.tracked_avatar_pose =
        Some([[0.0, 0.0, 0.0, -pitch(gaze), 0.0, 0.0], right, left]);
    avatar.extra.centered_slim_grip = !full;
    avatar.extra.held_arm_pose = [None; 2];
    avatar.extra.vr_leg_angles = None;
    avatar.extra.vehicle_body = None;
    avatar.previous_body_yaw = body_yaw.to_degrees();
    avatar.body_yaw = avatar.previous_body_yaw;
    let source = mob
        .kind
        .layer(if mob.slim { "player_slim#main" } else { "main" })
        .unwrap_or(&mob.kind.model);
    avatar.skin_3d = Some(mk_mesh(source, mob.slim));

    let mut offset = 0.0;
    if full && mob.extra.swim.visually {
        avatar.extra.crouching = false;
        offset -= 0.125 * f64::from(world_scale);
    }
    if mob.extra.auto_spin_attack {
        let view_pitch = mob.previous_head_pitch
            + (mob.head_pitch - mob.previous_head_pitch) * partial;
        offset += hmd_y + f64::from(0.2 * (view_pitch / 90.0));
    }
    avatar.position.y += offset;
    avatar.previous.y += offset;
    avatar
}
