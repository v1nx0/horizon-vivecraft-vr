/* SPDX-License-Identifier: MPL-2.0 */
/* Ported from Visor by VisorModStudio, under the Mozilla Public License 2.0. */
//! Visor's small world mixins: what its client anchors to the hands and the headset (leads,
//! guardian beams, the fishing line, the boost's sparks, name tags, the totem), and its pulses.

use super::Game;
use super::vr_player::{VrData, vr_player, yaw_of};
use glam::{DVec3, Mat4, Vec3};
use horizon_assets::item_model::DisplayContext;
use horizon_client::hud::HudBatch;
use horizon_client::{items::ItemStack, text::Text, ui};
use std::sync::Mutex;

/// What pulsed last tick: the own hook biting, the player dead.
static PULSED: Mutex<[bool; 2]> = Mutex::new([false; 2]);

/// Yaw and pitch (degrees) looking along `d`.
fn look_along(d: DVec3) -> (f32, f32) {
    let d = d.normalize_or_zero().as_vec3();
    (yaw_of(d), -d.y.clamp(-1.0, 1.0).asin().to_degrees())
}

/// The win screen's Leave button (80x20, 8 from the corner).
fn leave_button(w: f32, h: f32) -> [f32; 4] {
    [w - 88.0, h - 28.0, 80.0, 20.0]
}

impl Game<'_> {
    /// `VisorState.isActive`, in a world.
    pub(crate) fn visor_on(&self) -> bool {
        super::vr_settings::vr_settings().visor && self.vr_running()
    }

    /// `PlayerPoseType.RENDER`.
    fn visor_render_pose(&self) -> Option<VrData> {
        if !self.visor_on() {
            return None;
        }
        Some(VrData { poses: horizon_vr::poses()?, room: horizon_vr::render_room()? })
    }

    /// `LocalPlayerMixin.visor$ropeFromHand`: leads end at the main hand.
    pub(crate) fn visor_rope_hold(&self) -> Option<DVec3> {
        Some(self.visor_render_pose()?.controller_pos(0).into())
    }

    /// `GuardianRendererMixin`: the beam meets the player 0.3 under the headset.
    pub(crate) fn visor_beam_target(&self) -> Option<DVec3> {
        let pose = self.visor_render_pose()?;
        Some(DVec3::from(pose.hmd_pos()) - DVec3::Y * f64::from(0.3 * pose.room.scale))
    }

    /// `FishingHookRendererMixin.visor$vrLineAnchor`: the rod's tip, off the grip.
    pub(crate) fn visor_line_anchor(&self) -> Option<DVec3> {
        let pose = self.visor_render_pose()?;
        let hand = usize::from(!self.main_hand_rod());
        let tip = grip_vector(&pose, hand, Vec3::new(-0.05, -0.06, -1.0)) * (0.525 * pose.room.scale);
        Some(DVec3::from(pose.controller_pos(hand)) + tip.as_dvec3())
    }

    /// `FireworkRocketEntityMixin`: the boost's sparks leave the rocket's hand.
    pub(crate) fn visor_rocket_hand(&self) -> Option<[f64; 3]> {
        let pose = self.visor_render_pose()?;
        let rocket = |s: Option<&ItemStack>| s.is_some_and(|s| &*s.item == "minecraft:firework_rocket");
        let hand = usize::from(rocket(self.stack_in(super::shield::OFFHAND_SLOT)) || !rocket(self.held()));
        Some((DVec3::from(pose.hand_pos(hand)) + (grip_vector(&pose, hand, Vec3::NEG_Z) * 0.3).as_dvec3()).to_array())
    }

    /// `EntityRendererMixin.visor$nameTagCamera`: a name at `at` faces the headset itself.
    pub(crate) fn visor_name_tag_look(&self, at: DVec3) -> Option<(f32, f32)> {
        Some(look_along(at - DVec3::from(self.visor_render_pose()?.hmd_pos())))
    }

    /// `ScreenEffectRendererMixin` (`GameEffectVanilla`): the totem pops up a metre before the
    /// eyes, drawn in the world.
    pub(crate) fn visor_totem_geometry(&self, partial: f32, camera: DVec3, out: &mut Vec<super::Vertex>) {
        if self.ui.hide_gui {
            return;
        }
        let Some(pose) = self.visor_render_pose() else { return };
        let (Some(stack), Some((size, spin))) = (self.item_activation.active(), self.item_activation.vr_pose(partial)) else {
            return;
        };
        let dir = pose.hmd_dir();
        let at = (DVec3::from(pose.hmd_pos()) - camera).as_vec3() + dir * (1.0 - size);
        let facing = Mat4::from_rotation_y(-yaw_of(dir).to_radians()) * Mat4::from_rotation_x(-dir.y.clamp(-1.0, 1.0).asin());
        let place = Mat4::from_translation(at) * Mat4::from_scale(Vec3::splat(size * self.pvp_totem_scale())) * facing * spin;
        let state = self.resolve_item(stack, DisplayContext::Fixed, None, 0);
        let lights = horizon_client::item_render::gui::items_3d_lights();
        self.submit_item_lit(&state, place, horizon_client::block_entity_render::vertex_light(0xFF), lights, out);
    }

    /// `FishingHookMixin.visor$hapticFeedback` and `visor$afterDie`, each tick.
    pub(crate) fn visor_pulses_tick(&self) {
        let Some(p) = self.player.as_ref().filter(|_| self.visor_on()) else { return };
        let now = [self.hook.as_ref().is_some_and(|h| h.biting()), p.health.dead_or_dying()];
        let was = std::mem::replace(&mut *PULSED.lock().unwrap_or_else(|e| e.into_inner()), now);
        if now[0] && !was[0] {
            horizon_vr::haptic(usize::from(!self.main_hand_rod()), 5_000); // FISHING_BITE
        }
        if now[1] && !was[1] {
            horizon_vr::haptic(0, 2_000_000); // DEATH
            horizon_vr::haptic(1, 2_000_000);
        }
    }

    /// `LevelRendererHapticsMixin`: doors broken and anvils used within 5 blocks.
    pub(crate) fn visor_event_pulse(&self, id: i32, pos: [i32; 3]) {
        let Some((hands, micros)) = event_pulse(id) else { return };
        let Some(p) = self.player.as_ref().filter(|p| self.visor_on() && !p.health.dead_or_dying()) else { return };
        let at = [p.position.x, p.position.y, p.position.z].map(|v| v.floor() as i32);
        if (0..3).map(|i| f64::from(at[i] - pos[i]).powi(2)).sum::<f64>() < 25.0 {
            (0..hands).for_each(|c| horizon_vr::haptic(c, micros));
        }
    }

    /// `WinScreenMixin.visor$addLeaveButton`.
    pub(crate) fn visor_win_draw(&self, batch: &mut HudBatch) {
        if !self.visor_on() {
            return;
        }
        let [x, y, w, h] = leave_button(batch.width, batch.height);
        let hover = ui::hovered(self.cursor, x, y, w, h);
        ui::button(batch, &self.gui.atlas, x, y, w, h, &Text::translate("visor.screen.win_screen.button.leave", &[]), true, hover);
    }

    pub(crate) fn visor_win_click(&mut self) -> horizon_client::Result<()> {
        let (w, h) = self.gui_size();
        let [x, y, w, h] = leave_button(w, h);
        if self.visor_on() && ui::hovered(self.cursor, x, y, w, h) {
            self.audio.play_button_click();
            self.close_win_screen()?;
        }
        Ok(())
    }
}

/// The hands pulsed (from the main one) and for how long.
fn event_pulse(id: i32) -> Option<(usize, u32)> {
    Some(match id {
        1019..=1021 => (2, 7_500), // WORLD_DOOR_HIT
        1030 => (1, 5_000),        // WORLD_ANVIL_USE
        1031 => (2, 12_500),       // WORLD_ANVIL_LAND
        _ => return None,
    })
}

/// `getGripHand(c).transformDirection`.
fn grip_vector(pose: &VrData, c: usize, v: Vec3) -> Vec3 {
    match pose.poses.grip[c].as_ref() {
        Some(p) => pose.room.turn() * p.rotation() * v,
        None => pose.controller_vector(c, v),
    }
}

#[test]
fn vr_visor_names_face_the_headset() {
    let (yaw, pitch) = look_along(DVec3::new(0.0, 0.0, 4.0));
    assert!(yaw.abs() < 1e-4 && pitch.abs() < 1e-4);
    let (yaw, pitch) = look_along(DVec3::new(-3.0, 3.0, 0.0));
    assert!((yaw - 90.0).abs() < 1e-3 && (pitch + 45.0).abs() < 1e-3, "{yaw} {pitch}");
    assert_eq!(event_pulse(1030), Some((1, 5_000)));
    assert_eq!(event_pulse(1010), None);
    assert_eq!(leave_button(480.0, 270.0), [392.0, 242.0, 80.0, 20.0]);
}

/// Visor's server mixins, for this window's own player: the internal server runs in this process
/// and reads the pose itself.
impl Game<'_> {
    /// `VisorServer.getVRPlayer(player).getPoseData()` for the player acting; none when they are
    /// not this window's player in Visor Mode.
    fn visor_server_pose(&self) -> Option<VrData> {
        self.visor_pose_of(self.lan_acting)
    }

    /// The same for the guest `conn`, else the game's own player.
    fn visor_pose_of(&self, conn: Option<u32>) -> Option<VrData> {
        let own = match conn {
            Some(conn) => self.vr_owner(conn),
            None => self.remote.is_none() && self.vr_running(),
        };
        if !own || !super::vr_settings::vr_settings().visor {
            return None;
        }
        Some(vr_player().as_ref().filter(|v| v.placed)?.data(horizon_vr::poses()?))
    }

    /// `getActiveHand`: the hand in use.
    fn visor_server_hand(&self) -> Option<(DVec3, DVec3)> {
        let pose = self.visor_server_pose()?;
        let hand = usize::from(self.hand == super::Hand::Off || super::visor_net::visor_server().off_hand_acts);
        Some((pose.controller_pos(hand).into(), pose.controller_dir(hand).as_dvec3()))
    }

    /// `ProjectileMixin` and the projectiles' constructors: a shot leaves `ahead` of the active
    /// hand, along it. Where it starts, its pitch and its yaw.
    pub(crate) fn visor_launch(&self, ahead: f64) -> Option<([f64; 3], f32, f32)> {
        let (at, dir) = self.visor_server_hand()?;
        let (yaw, pitch) = look_along(dir);
        Some(((at + dir * ahead).to_array(), pitch, yaw))
    }

    /// `Common_LivingEntityMixin.visor$vrItemDrop`: a dropped item leaves the main hand.
    pub(crate) fn visor_drop(&self) -> Option<([f64; 3], [f64; 3])> {
        let pose = self.visor_server_pose()?;
        let v = (pose.controller_dir(0) * 0.3).as_dvec3();
        Some(((DVec3::from(pose.controller_pos(0)) + v).to_array(), v.to_array()))
    }

    /// `ServerPlayerMixin.visor$sweepParticles`: the arc at the hand, and its spread.
    pub(crate) fn visor_sweep(&self) -> Option<([f64; 3], [f64; 3])> {
        let (at, dir) = self.visor_server_hand()?;
        let flat = DVec3::new(dir.x, 0.0, dir.z).normalize_or(DVec3::Z);
        Some(((at + flat).to_array(), flat.to_array()))
    }

    /// `visor$spawnVRItemParticles`: crumbs 0.8 under the hand that eats.
    pub(crate) fn visor_crumbs(&self) -> Option<[f64; 3]> {
        let pose = self.visor_server_pose().or_else(|| self.visor_render_pose())?;
        let hand = usize::from(self.used_hand() == Some(super::Hand::Off));
        Some((DVec3::from(pose.controller_pos(hand)) - DVec3::Y * 0.8).to_array())
    }

    /// What endermen and creakings see of the player's gaze (`isLookingAtMe`): the headset.
    pub(crate) fn visor_gaze(&self) -> Option<([f64; 3], [f64; 3])> {
        let pose = self.visor_server_pose()?;
        Some((pose.hmd_pos(), pose.hmd_dir().normalize_or_zero().as_dvec3().to_array()))
    }

    /// `AbstractHurtingProjectileMixin.visor$onDeflectByVRPlayer`.
    pub(crate) fn visor_hmd_look(&self, conn: Option<u32>) -> Option<[f64; 3]> {
        Some(self.visor_pose_of(conn)?.hmd_dir().normalize_or_zero().as_dvec3().to_array())
    }

    /// `ThrownTridentMixin`: Loyalty brings it to the hand, not to `eye`.
    pub(crate) fn visor_trident_home(&self, conn: Option<u32>, eye: horizon_core::geometry::Vec3) -> horizon_core::geometry::Vec3 {
        self.visor_pose_of(conn).map_or(eye, |pose| {
            let [x, y, z] = pose.controller_pos(0);
            horizon_core::geometry::Vec3::new(x, y, z)
        })
    }

    /// `visor$poseBlocks` (`roomscaleShieldBlocking`): the slot of a shield held, not raised, in
    /// the way of a hit from `from`.
    pub(crate) fn visor_pose_shield(&self, from: Option<[f64; 3]>, projectile: bool, pierce: bool) -> Option<usize> {
        if pierce {
            return None;
        }
        let pose = self.visor_server_pose()?;
        let (from, p) = (DVec3::from(from?), self.player.as_ref()?.position);
        let left_handed = horizon_vr::reversed();
        (0..2).find_map(|c| {
            let slot = if c == 0 { self.selected } else { super::shield::OFFHAND_SLOT };
            self.blocks_attacks(self.stack_in(slot)?)?;
            if self.shield_cooldown > 0 {
                return None;
            }
            let palm = if (c == 0) == left_handed { Vec3::NEG_X } else { Vec3::X };
            let facing = pose.controller_vector(c, palm).as_dvec3();
            shield_covers(facing, DVec3::from(pose.controller_pos(c)), DVec3::new(p.x, p.y, p.z), from, projectile)
                .then_some(slot)
        })
    }
}

/// `visor$shieldCovers`: within 60 degrees of the shield's face, flat for a blow.
fn shield_covers(facing: DVec3, hand: DVec3, feet: DVec3, threat: DVec3, projectile: bool) -> bool {
    let flat = |v: DVec3| DVec3::new(v.x, 0.0, v.z).normalize_or_zero();
    let cover = if projectile {
        facing.dot((threat - hand).normalize_or_zero())
    } else {
        flat(facing).dot(flat(threat - feet))
    };
    cover > 0.5
}

#[test]
fn vr_visor_a_shield_covers_what_it_faces() {
    let hand = DVec3::new(0.0, 1.5, 0.0);
    let covers = |facing, threat, projectile| shield_covers(facing, hand, DVec3::ZERO, threat, projectile);
    assert!(covers(DVec3::X, DVec3::new(2.0, 0.0, 0.5), false));
    assert!(!covers(DVec3::X, DVec3::new(0.0, 0.0, 2.0), false));
    assert!(!covers(DVec3::X, DVec3::new(-2.0, 1.5, 0.0), true));
    // A blow ignores height, a projectile does not.
    assert!(covers(DVec3::X, DVec3::new(1.0, 9.0, 0.0), false));
    assert!(!covers(DVec3::X, DVec3::new(1.0, 9.0, 0.0), true));
}
