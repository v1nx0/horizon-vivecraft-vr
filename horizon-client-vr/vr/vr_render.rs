//! Vivecraft's hands in view, ported from VivecraftMod (LGPL-3.0,
//! https://github.com/Vivecraft/VivecraftMod): `RenderHelper.setupRenderingAtController`,
//! `VRArmHelper.renderVRHand_Main/Offhand`, the first person arm
//! (`FirstPersonHandsAndItemsRendererVRMixin.vrPlayerArm`) and the held item's transforms
//! (`VivecraftItemRendering.applyFirstPersonItemTransforms`).
use super::Game;
use glam::{Mat4, Quat, Vec3};

/// One hand's pose for drawing: the controller (`getController(c)`, its aim) relative to `eye`,
/// scaled by the world scale, and the controller's gun angle (`MCVR.getGunAngle`).
#[derive(Clone, Copy)]
pub(super) struct VrHand {
    pub to_world: Mat4,
    pub gun_angle: f32,
    /// The turn from the controller's aim to its grip (Visor's `getAimToGripRotation`).
    pub aim_to_grip: Quat,
}

/// `VivecraftItemTransformType`, by what the hand holds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum ItemTransform {
    Item,
    Block3d,
    BlockStick,
    Noms,
    Map,
    Bow,
    BowDrawing,
    Horn,
    Mace,
    Sword,
    Shield,
    Spear,
    Crossbow,
    Compass,
    Tool,
    ToolRod,
    Arrow,
}

fn rx(d: f32) -> Quat {
    Quat::from_rotation_x(d.to_radians())
}
fn ry(d: f32) -> Quat {
    Quat::from_rotation_y(d.to_radians())
}
fn rz(d: f32) -> Quat {
    Quat::from_rotation_z(d.to_radians())
}

/// `applyFirstPersonItemTransforms`: the item's place in the hand.
pub(super) fn item_transform(kind: ItemTransform, main_hand: bool, gun: f32, use_ticks: f32) -> Mat4 {
    let mut scale = 0.7;
    let (mut tx, mut ty, mut tz) = (-0.05f32, 0.005f32, 0.0f32);
    let mut pre = Quat::IDENTITY;
    let mut rotation = rx(-110.0 + gun);
    match kind {
        ItemTransform::Bow => {
            pre = rotation;
            rotation = Quat::IDENTITY;
            tx -= 0.0225;
            ty -= 0.25;
            tz += 0.025 + 0.03 * gun / 40.0;
            scale = 1.0;
        }
        ItemTransform::BowDrawing => {
            pre = rotation;
            rotation = Quat::IDENTITY;
            tx -= 0.0225;
            ty -= 0.25;
            tz += 0.025 + 0.03 * gun / 40.0;
            scale = 1.0;
        }
        ItemTransform::Crossbow => {
            rotation = ry(10.0);
            tx += 0.01;
            tz -= 0.02;
            ty -= 0.02;
            scale = 0.5;
        }
        ItemTransform::Map => {
            rotation = rx(-45.0);
            tx = 0.0;
            ty = 0.16;
            tz = -0.075;
            scale = 0.75;
        }
        ItemTransform::Noms => {
            rotation = rz(180.0) * rx(-135.0);
            tx += 0.08;
            tz += 0.02 + 0.006 * use_ticks.sin();
            scale = 0.4;
        }
        ItemTransform::Item => {
            rotation = rz(180.0) * rx(-135.0);
            tx += 0.08;
            tz += -0.08;
            scale = 0.4;
        }
        ItemTransform::Compass => {
            rotation = ry(90.0) * rx(25.0);
            scale = 0.4;
        }
        ItemTransform::Block3d => {
            tx += 0.05;
            tz -= 0.1;
            rotation *= rx(90.0 - gun);
            scale = 0.3;
        }
        ItemTransform::BlockStick | ItemTransform::Horn => {
            rotation = rx(-45.0 + gun);
            ty += -0.105 + 0.06 * gun / 40.0;
            tz -= 0.1;
            if kind == ItemTransform::Horn {
                scale = 0.3;
            }
        }
        ItemTransform::Shield => {
            let side = if main_hand { 1.0 } else { -1.0 };
            scale = 0.4;
            ty += 0.18;
            if side > 0.0 {
                rotation *= rx(105.0 - gun);
                tx += 0.11;
            } else {
                rotation *= rx(115.0 - gun);
                tx -= 0.015;
            }
            tz += 0.1;
            rotation *= ry(side * -90.0);
        }
        ItemTransform::Spear => {
            rotation = Quat::IDENTITY;
            tx -= 0.135;
            tz += 0.575;
            scale = 0.6;
            ty += 0.2 * gun / 40.0;
            rotation *= rx(gun);
            rotation *= rx(-65.0);
            tz += -0.75;
        }
        ItemTransform::ToolRod => {
            rotation *= rx(40.0);
            ty += -0.02 + gun / 40.0 * 0.1;
            tx += 0.05;
            tz -= 0.15;
            scale = 0.8;
        }
        ItemTransform::Arrow => {
            pre = rz(-180.0);
            rotation *= rx(-gun);
        }
        ItemTransform::Mace => {
            pre = rx(gun);
            rotation *= rx(-gun);
            tx = 0.0;
            ty = 0.0125;
            tz = -0.06;
            scale = 0.56;
        }
        ItemTransform::Sword | ItemTransform::Tool => {}
    }
    Mat4::from_quat(pre)
        * Mat4::from_translation(Vec3::new(tx, ty, tz))
        * Mat4::from_quat(rotation)
        * Mat4::from_scale(Vec3::splat(scale))
}

/// The first person arm at the controller (`vivecraft$vrPlayerArm`): along the controller,
/// shoulder end away from the hand.
pub(super) fn arm_transform(right_hand: bool, slim: bool) -> Mat4 {
    let dir = if right_hand { 1.0 } else { -1.0 };
    Mat4::from_scale(Vec3::splat(0.4))
        * Mat4::from_translation(Vec3::new(if slim { -0.34375 } else { -0.375 } * dir, 0.0, 0.75))
        * Mat4::from_quat(rx(-90.0))
        * Mat4::from_quat(ry(180.0))
}

impl Game<'_> {
    /// Where to draw each hand (main, offhand) while VR shows the game, relative to the eyes the
    /// hand geometry is built around.
    pub(super) fn vr_hands(&self) -> Option<[Option<VrHand>; 2]> {
        if !self.vr_running() {
            return None;
        }
        let poses = horizon_vr::poses()?;
        let room = horizon_vr::render_room()?;
        let eye = self.eye_position()?;
        Some([0, 1].map(|c| {
            let aim = poses.aim[c]?;
            let at = room.to_world(aim.translation());
            let offset = Vec3::new(
                (at[0] - eye[0]) as f32,
                (at[1] - eye[1]) as f32,
                (at[2] - eye[2]) as f32,
            );
            let rotation = room.turn() * aim.rotation();
            // The angle between where the controller points and how the hand holds it.
            let gun_angle = poses.grip[c].map_or(0.0, |g| {
                aim.direction().dot(g.direction()).abs().min(1.0).acos().to_degrees()
            });
            let aim_to_grip = poses.grip[c]
                .map_or(rx(60.0), |g| aim.rotation().inverse() * g.rotation());
            Some(VrHand {
                to_world: Mat4::from_translation(offset)
                    * Mat4::from_quat(rotation)
                    * Mat4::from_scale(Vec3::splat(room.scale)),
                gun_angle,
                aim_to_grip,
            })
        }))
    }

    /// `VivecraftItemRendering.getTransformType`.
    pub(super) fn vr_item_transform_kind(&self, item: &str, main_hand: bool) -> ItemTransform {
        use horizon_core::use_animation::UseAnimation;
        let n = item.trim_start_matches("minecraft:");
        let animation = self
            .vr_stack_for(main_hand)
            .map_or(UseAnimation::None, |s| self.item_use_animation(&s));
        match animation {
            UseAnimation::Eat | UseAnimation::Drink => return ItemTransform::Noms,
            UseAnimation::Bow => {
                let drawing = super::vr_player::vr_player()
                    .as_ref()
                    .is_some_and(|v| v.trackers.bow.drawing);
                return if drawing { ItemTransform::BowDrawing } else { ItemTransform::Bow };
            }
            UseAnimation::TootHorn => return ItemTransform::Horn,
            _ => {}
        }
        if n.ends_with("torch") || n == "lantern" || n == "soul_lantern" {
            return ItemTransform::BlockStick;
        }
        if n.ends_with("filled_map") || n == "map" {
            return ItemTransform::Map;
        }
        if n == "mace" {
            return ItemTransform::Mace;
        }
        if n.ends_with("_sword") {
            return ItemTransform::Sword;
        }
        if n == "shield" {
            return ItemTransform::Shield;
        }
        if n == "trident" {
            return ItemTransform::Spear;
        }
        if n == "crossbow" {
            return ItemTransform::Crossbow;
        }
        if n.ends_with("compass") || n == "clock" {
            return ItemTransform::Compass;
        }
        if n == "fishing_rod" || n.ends_with("_on_a_stick") {
            return ItemTransform::ToolRod;
        }
        if n.ends_with("arrow") {
            return ItemTransform::Arrow;
        }
        if n.ends_with("_pickaxe")
            || n.ends_with("_axe")
            || n.ends_with("_shovel")
            || n.ends_with("_hoe")
            || matches!(n, "shears" | "bone" | "blaze_rod" | "bamboo" | "stick" | "debug_stick" | "flint_and_steel" | "brush")
        {
            return ItemTransform::Tool;
        }
        // A block's item (`BlockItem`) is held as a block.
        if self.pack.assets.registry.default_state(item).is_some() {
            return ItemTransform::Block3d;
        }
        ItemTransform::Item
    }

    fn vr_stack_for(&self, main_hand: bool) -> Option<horizon_client::items::ItemStack> {
        if main_hand {
            self.held().cloned()
        } else {
            self.offhand.clone()
        }
    }
}

/// Visor's `VRItemPoseDefault.TransformType`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum VisorKind {
    Default,
    Block3d,
    Bed,
    Banner,
    Consumable,
    Brush,
    FlintAndSteel,
    Tool,
    Stick,
    Torch,
    Map,
    FishingRod,
    Crossbow,
    Bow,
    Sword,
    Mace,
    Shield,
    Trident,
    Spear,
}

/// Visor's `VRItemPoseDefault.getTransformType`, from the item id and its use animation.
pub(super) fn visor_kind(item: &str, eats: bool, horn: bool, block: bool, flat: bool) -> VisorKind {
    let n = item.trim_start_matches("minecraft:");
    if eats {
        return VisorKind::Consumable;
    }
    if n == "shield" {
        return VisorKind::Shield;
    }
    if n.ends_with("_spear") {
        return VisorKind::Spear;
    }
    match n {
        "brush" => return VisorKind::Brush,
        "flint_and_steel" => return VisorKind::FlintAndSteel,
        "fishing_rod" => return VisorKind::FishingRod,
        "debug_stick" | "bone" | "blaze_rod" | "bamboo" | "stick" => return VisorKind::Stick,
        "torch" | "soul_torch" | "redstone_torch" | "copper_torch" => return VisorKind::Torch,
        _ => {}
    }
    if n.ends_with("_on_a_stick") {
        return VisorKind::FishingRod;
    }
    if n.ends_with("_pickaxe") || n.ends_with("_axe") || n.ends_with("_shovel") || n.ends_with("_hoe") {
        return VisorKind::Tool;
    }
    if block {
        return if n.ends_with("torch") {
            VisorKind::Consumable // TorchBlock: BLOCK_STICK shares the consumable pose
        } else if flat {
            VisorKind::Default // BLOCK_ITEM
        } else if n.ends_with("_bed") {
            VisorKind::Bed
        } else if n.ends_with("_banner") {
            VisorKind::Banner
        } else {
            VisorKind::Block3d
        };
    }
    if n.ends_with("filled_map") || n == "map" {
        return VisorKind::Map;
    }
    if n == "bow" {
        return VisorKind::Bow;
    }
    if horn {
        return VisorKind::Consumable;
    }
    if n == "mace" {
        return VisorKind::Mace;
    }
    if n.ends_with("_sword") {
        return VisorKind::Sword;
    }
    if n == "trident" {
        return VisorKind::Trident;
    }
    if n == "crossbow" {
        return VisorKind::Crossbow;
    }
    if n.ends_with("compass") || n == "clock" {
        return VisorKind::Consumable;
    }
    VisorKind::Default
}

/// Visor's `VRHandRenderer.renderWorldArmWithItem` and `VRItemPoseDefault.applyPose`: the
/// held item on the controller's aim, drawn in the third person hand context. `use_left` is
/// the ticks left of this hand's use, when it is using.
pub(super) struct VisorTrident {
    pub riptide: f32,
    /// `isInWaterOrRain`.
    pub wet: bool,
    /// `isAutoSpinAttack` with riptide.
    pub spinning: bool,
    pub tick: f32,
    pub partial: f32,
}

pub(super) fn visor_item_transform(kind: VisorKind, main_hand: bool, aim_to_grip: Quat, use_left: Option<f32>, using_for: f32, t: VisorTrident, spear: (f32, f32, f32)) -> Mat4 {
    let d = if main_hand { 1.0 } else { -1.0 };
    let (mut scale, mut pre_yaw, mut pre_pitch) = (0.8f32, 0.0f32, 0.0f32);
    let (mut tx, mut ty, mut tz) = (0.0f32, 0.0f32, 0.0f32);
    let (mut yaw, mut pitch, mut roll) = (0.0f32, 0.0f32, 0.0f32);
    match kind {
        VisorKind::Default => {
            (scale, pre_yaw, tx, ty, tz, pitch) = (1.0, -20.0, -0.055, -0.1, -0.2, 90.0);
        }
        VisorKind::Block3d | VisorKind::Bed => {
            (scale, ty, tz) = (0.7, 0.005 - 0.05, -0.13);
            yaw = if kind == VisorKind::Bed { -30.0 } else { -90.0 };
        }
        VisorKind::Banner => (scale, ty, tz, pitch) = (1.4, 0.0, -0.13, 180.0),
        VisorKind::Consumable => {
            ty = 0.005;
            tz = 0.006 * use_left.unwrap_or(0.0).sin() + 0.02;
            roll = 180.0;
            yaw = -135.0;
        }
        VisorKind::Brush => (scale, yaw, pitch, roll) = (0.9, -90.0, -40.0, 90.0),
        VisorKind::FlintAndSteel => (scale, pre_yaw, tx, tz, pitch) = (1.0, -15.0, 0.06, -0.25, -90.0),
        VisorKind::Tool => (scale, ty, tz, yaw) = (1.45, 0.005 - 0.1, -0.08, -25.0),
        VisorKind::Stick => (ty, tz, yaw) = (0.005, -0.05, -20.0),
        VisorKind::Torch => (scale, pre_yaw, tx, tz, pitch) = (1.8, -10.0, -0.11, 0.08, 90.0),
        VisorKind::Map => (scale, ty, tz, yaw) = (1.0, 0.16, -0.075, -45.0),
        VisorKind::FishingRod => (scale, yaw) = (1.45, -50.0),
        VisorKind::Crossbow => (scale, tx, pitch) = (0.9, d * -0.065, d * 15.0),
        VisorKind::Bow => (scale, tx, ty, tz, yaw, roll) = (0.9, d * 0.075, 0.1, -0.1, -7.0, d * -10.0),
        VisorKind::Sword => (scale, tz, ty, yaw) = (1.3, -0.08, 0.005 - 0.04, -25.0),
        VisorKind::Mace => (scale, tz, ty, yaw) = (1.1, -0.1, 0.005 - 0.04, -25.0),
        VisorKind::Shield => {
            scale = 1.0;
            if use_left.is_some() {
                tx = if main_hand { -0.25 } else { 0.17 };
                ty = if main_hand { -0.04 } else { 0.0 };
                yaw = -45.0;
                pitch = d * 45.0;
            }
        }
        VisorKind::Trident => {
            scale = 1.3;
            pre_yaw = 90.0;
            if use_left.is_some_and(|l| l > 0.0) {
                let mut progress = 0.0;
                if t.riptide <= 0.0 || t.wet {
                    progress = using_for + t.partial;
                    if progress > 10.0 {
                        // TridentItem.THROW_THRESHOLD_TIME
                        let spin = progress - 10.0;
                        progress = 10.0;
                        if t.riptide > 0.0 && t.wet {
                            pitch = -spin * 10.0 * t.riptide;
                        }
                        if t.tick as i64 % 2 == 0 {
                            horizon_vr::haptic(if main_hand { 0 } else { 1 }, 200); // HapticFeedback.RIPTIDE_SPIN
                        }
                        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()) as f32;
                        tx += 0.005 * ms.sin();
                    }
                }
                tx += d * 0.01;
                ty = 0.005 - 0.55 + progress / 10.0 * 0.25;
            } else if t.spinning {
                (pre_yaw, tx, ty) = (-90.0, d * -0.02, 0.005 + 0.75);
                pitch = (-t.tick * 50.0) % 360.0 - t.partial * 10.0 * t.riptide;
            } else {
                (pre_yaw, tx, ty, tz, pitch) = (-30.0, d * -0.02, 0.2, -0.05, d * 30.0);
            }
        }
        VisorKind::Spear => {
            (scale, yaw, roll) = (1.3, -90.0, -90.0);
            let (slide, dip, sway) = spear;
            pre_yaw = dip;
            pre_pitch = sway;
            // SPEAR_GRIP turned back by the dip and sway, so the spear pivots about the grip.
            let grip = Vec3::new(0.0, -0.2743, 0.121);
            let pivot = (ry(pre_pitch) * rx(pre_yaw)).inverse() * grip - grip;
            tx = -0.1625 + pivot.x;
            ty = -0.2743 + pivot.y;
            tz = -0.0773 + pivot.z - slide;
        }
    }
    let aim_locked = kind == VisorKind::Spear;
    if !aim_locked {
        yaw -= 60.0; // VRPlayer.DEFAULT_GUN_ANGLE
    }
    let mut rotation = rz(roll) * ry(pitch) * rx(yaw);
    if !aim_locked {
        rotation *= aim_to_grip;
    }
    // renderWorldArmWithItem's anchor: entity scale, controller to model (twice) and the grip.
    // `playerModelArmsScale` (0.5) about the grip, as ItemInHandLayerMixin anchors it.
    const ARMS: f32 = 0.5;
    const GRIP_Y: f32 = 0.65;
    let anchor = Mat4::from_scale(Vec3::splat(0.9375))
        * Mat4::from_quat(rx(-90.0) * ry(180.0))
        * Mat4::from_scale(Vec3::new(ARMS, 1.0, ARMS))
        * Mat4::from_translation(Vec3::new(0.0, GRIP_Y, 0.0))
        * Mat4::from_scale(Vec3::new(1.0, ARMS, 1.0))
        * Mat4::from_translation(Vec3::new(0.0, -GRIP_Y, 0.0))
        * Mat4::from_quat(rx(-90.0) * ry(180.0))
        * Mat4::from_translation(Vec3::new(0.0, 0.125, 0.625));
    anchor
        * Mat4::from_quat(ry(pre_pitch) * rx(pre_yaw))
        * Mat4::from_translation(Vec3::new(tx, ty, tz))
        * Mat4::from_quat(rotation)
        * Mat4::from_scale(Vec3::splat(scale))
}

/// Visor's `applySwingPose`: an attack tips the hand forward about a point 0.2 behind it, a
/// use (`startUseItem`'s swing) pushes it forward.
pub(super) fn visor_swing(progress: f32, use_swing: bool) -> Mat4 {
    use std::f32::consts::{PI, TAU};
    if progress == 0.0 {
        return Mat4::IDENTITY;
    }
    if use_swing {
        let push = if progress > 0.25 { (progress * PI / 2.0 + PI).sin() } else { (progress * TAU).sin() };
        return Mat4::from_translation(Vec3::new(0.0, 0.0, -0.1 * (1.0 + push)));
    }
    let wave = if progress > 0.5 { (progress * PI + PI).sin() } else { (progress * 3.0 * PI).sin() };
    Mat4::from_translation(Vec3::new(0.0, 0.0, 0.2))
        * Mat4::from_quat(rx(wave * 30.0))
        * Mat4::from_translation(Vec3::new(0.0, 0.0, -0.2))
}

/// A box of eight corners (near face then far, each counter-clockwise), both sides of each face,
/// in the ordinary entity material, full bright.
fn ordinary_box(out: &mut Vec<super::Vertex>, c: [[f32; 3]; 8], color: u32, uv: [f32; 2]) {
    let light = horizon_client::block_entity_render::vertex_light(0xFF);
    for f in [[0, 1, 2, 3], [7, 6, 5, 4], [0, 4, 5, 1], [3, 2, 6, 7], [0, 3, 7, 4], [1, 5, 6, 2]] {
        for order in [f, [f[3], f[2], f[1], f[0]]] {
            for n in order {
                out.push(super::Vertex { normal: [0; 4], pos: c[n], uv, layer: 0, color, light, glint_uv: [0.0, 0.0] });
            }
        }
    }
}

/// Swing type of the last swing (`VRHandRenderer.swingType`): true after `startUseItem`.
pub(crate) static VISOR_USE_SWING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl Game<'_> {
    /// Visor's GUI hands (`VRHandRenderer.renderGuiHand`): while a screen is open each tracked
    /// hand is a dark box 0.18 long along the controller, dimmed by the light at the head.
    pub(crate) fn vr_visor_gui_hands_geometry(&self, camera: [f64; 3], out: &mut Vec<super::Vertex>) {
        if !super::vr_settings::vr_settings().visor || !self.visor_gui_hands() {
            return;
        }
        let (Some(hands), Some(eye)) = (self.vr_hands(), self.eye_position()) else { return };
        let Some(white) = self.gui.atlas.sprites.get("horizon/white").copied() else { return };
        let uv = [(white.u0 + white.u1) / 2.0, (white.v0 + white.v1) / 2.0];
        let g = (64.0 * self.visor_local_light(eye)).floor() as u32;
        let color = 0xFF00_0000 | g << 16 | g << 8 | g;
        let d = Vec3::new((eye[0] - camera[0]) as f32, (eye[1] - camera[1]) as f32, (eye[2] - camera[2]) as f32);
        for vh in hands.into_iter().flatten() {
            let p = |x: f32, y: f32, z: f32| (vh.to_world.transform_point3(Vec3::new(x, y, z)) + d).to_array();
            let (x, y, z) = (0.02, 0.0125, -0.18);
            ordinary_box(out, [p(-x, -y, 0.0), p(x, -y, 0.0), p(x, y, 0.0), p(-x, y, 0.0), p(-x, -y, z), p(x, -y, z), p(x, y, z), p(-x, y, z)], color, uv);
        }
    }

    /// `dimByLocalLight`'s share: the brighter of the block and sky light at the head, of 15.
    fn visor_local_light(&self, eye: [f64; 3]) -> f32 {
        let l = self.world.light(eye[0].floor() as i32, eye[1].floor() as i32, eye[2].floor() as i32);
        (l >> 4).max(l & 15) as f32 / 15.0
    }

    /// Visor's cursor ray (`VRHandRenderer.renderCursorLine`): a 3.2 mm white box from the main
    /// hand to where its laser meets the menu, dimmed by the light at the head.
    pub(crate) fn vr_visor_cursor_geometry(&self, camera: [f64; 3], out: &mut Vec<super::Vertex>) {
        if !super::vr_settings::vr_settings().visor {
            return;
        }
        // shortcut: the menu panel only, not Visor's other overlays (hotbar wheel, camera).
        let (Some(hit), Some(aim), Some(eye)) =
            (horizon_vr::gui_cursor_point(), horizon_vr::poses().and_then(|p| p.aim[0]), self.eye_position())
        else {
            return;
        };
        let Some(white) = self.gui.atlas.sprites.get("horizon/white").copied() else { return };
        let uv = [(white.u0 + white.u1) / 2.0, (white.v0 + white.v1) / 2.0];
        let length = aim.translation().distance(hit);
        if length <= 0.0 {
            return;
        }
        let lit = self.visor_local_light(eye);
        let c = (228.0 * lit).floor() as u32;
        let color = 0xFF00_0000 | c << 16 | c << 8 | c;
        let Some(room) = horizon_vr::render_room() else { return };
        let (h, z) = (0.0016, -length);
        let rot = aim.rotation();
        let p = |x: f32, y: f32, z: f32| {
            let w = room.to_world(aim.translation() + rot * Vec3::new(x, y, z));
            [(w[0] - camera[0]) as f32, (w[1] - camera[1]) as f32, (w[2] - camera[2]) as f32]
        };
        ordinary_box(out, [p(-h, -h, 0.0), p(h, -h, 0.0), p(h, h, 0.0), p(-h, h, 0.0), p(-h, -h, z), p(h, -h, z), p(h, h, z), p(-h, h, z)], color, uv);
    }

    /// `DecorationRendererImpl`'s GUI hand: a screen is up (no world hands) or the player spectates.
    pub(crate) fn visor_gui_hands(&self) -> bool {
        self.screen != super::Screen::Playing || self.spectator()
    }
}

#[cfg(test)]
mod visor_tests {
    use super::*;
    #[test]
    fn visor_kinds_and_swing() {
        assert_eq!(visor_kind("minecraft:diamond_sword", false, false, false, false), VisorKind::Sword);
        assert_eq!(visor_kind("minecraft:bread", true, false, false, false), VisorKind::Consumable);
        assert_eq!(visor_kind("minecraft:red_bed", false, false, true, false), VisorKind::Bed);
        assert_eq!(visor_kind("minecraft:torch", false, false, true, true), VisorKind::Torch);
        assert_eq!(visor_swing(0.0, false), Mat4::IDENTITY);
        assert!(visor_item_transform(VisorKind::Sword, true, Quat::IDENTITY, None, 0.0, VisorTrident { riptide: 0.0, wet: false, spinning: false, tick: 0.0, partial: 0.0 }, (0.0, 0.0, 0.0)).is_finite());
    }
}

/// Visor's `VRItemPoseDefault.spearMotion`: (slide, dip, sway). `stab` is this hand's stab
/// swing progress, `used` the ticks this hand has held use (with the partial tick), `hit` the
/// ticks since the last kinetic hit feedback.
pub(super) fn visor_spear_motion(item: &str, stab: Option<f32>, used: Option<f32>, hit: f32) -> (f32, f32, f32) {
    use horizon_client::spear::*;
    fn progress(time: f32, start: f32, end: f32) -> f32 {
        if end <= start {
            return if time >= end { 1.0 } else { 0.0 };
        }
        ((time - start) / (end - start)).clamp(0.0, 1.0)
    }
    let weapon = Kinetic::of(item);
    let reach = weapon.as_ref().map_or(0.38, |w| w.forward_movement);
    let (mut slide, mut dip, mut sway) = (0.0, 0.0, 0.0);
    if let Some(attack) = stab {
        let wind_up = in_out_sine(progress(attack, 0.0, 0.05));
        let thrust = out_back(progress(attack, 0.05, 0.2));
        let retract = in_out_expo(progress(attack, 0.4, 1.0));
        slide += reach * (thrust - retract) - 0.08 * (wind_up - thrust);
    }
    if let (Some(w), Some(time)) = (weapon, used) {
        let delay = w.delay_ticks as f32;
        let dismount_end = delay + w.dismount.max_duration_ticks as f32;
        let knockback_end = delay + w.knockback.max_duration_ticks as f32;
        let damage_end = delay + w.damage.max_duration_ticks as f32;
        let spent = progress(time, damage_end - 5.0, damage_end);
        let sway_amount = out_circ(progress(time, dismount_end - 20.0, dismount_end)) * (1.0 - in_circ(spent));
        let recoil = out_quart(progress(hit, 1.0, 3.0)) - in_out_sine(progress(hit, 3.0, 10.0));
        slide += reach * in_out_back(progress(time, 0.0, delay)) * (1.0 - spent) - 0.25 * recoil;
        dip = -15.0 * in_out_sine(progress(time, knockback_end - 20.0, knockback_end + 20.0)) * (1.0 - spent)
            + sway_amount * (time * 30.0).to_radians().sin();
        sway = 2.5 * sway_amount * (time * 19.0).to_radians().sin();
    }
    (slide, dip, sway)
}

impl Game<'_> {
    /// Visor's `GameEffectShadow` ("Self Shadow"): a flat quad of the player's box under the
    /// feet, black at 64/255, not while dead, riding, swimming, gliding or spin-attacking.
    pub(crate) fn vr_self_shadow_geometry(&self, camera: [f64; 3], out: &mut Vec<super::Vertex>) {
        let s = super::vr_settings::vr_settings();
        if !s.visor || !s.self_shadow || self.riding.is_some() || self.screen == super::Screen::Dead {
            return;
        }
        let Some(p) = self.player.as_ref() else { return };
        use horizon_client::pose::Pose;
        if matches!(p.pose, Pose::Swimming | Pose::FallFlying | Pose::SpinAttack) {
            return;
        }
        let t = self.clock.fraction();
        let (o, n) = (p.old_position, p.position);
        let lerp = |a: f64, b: f64| a + (b - a) * t;
        let at = [lerp(o.x, n.x), lerp(o.y, n.y), lerp(o.z, n.z)];
        let c = Vec3::new((at[0] - camera[0]) as f32, (at[1] - camera[1] + 0.005) as f32, (at[2] - camera[2]) as f32);
        let half = Vec3::new(p.dimensions.width / 2.0, 0.0, p.dimensions.width / 2.0);
        let uv = horizon_client::gfx::lightning::white_uv(&self.gui.atlas.font.white());
        super::vr_teleport::turned_box(out, c, Quat::IDENTITY, half, u32::from_le_bytes([0, 0, 0, 64]), uv);
    }
}
