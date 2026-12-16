//! Vivecraft's in-world crosshair (`renderInGameCrosshairMode` ALWAYS, ported from VivecraftMod,
//! LGPL-3.0, `VREffectsHelper.renderCrosshairAtDepth`): in VR there is no screen centre, so the `hud/crosshair` sprite
//! lies on the block face the main controller's laser hits, flat against it.
use super::Game;

impl Game<'_> {
    pub(crate) fn vr_crosshair_geometry(&mut self, camera: [f64; 3], out: &mut Vec<super::Vertex>) {
        if self.screen != super::Screen::Playing
            || !super::vr_settings::vr_settings().crosshair
            || horizon_vr::poses().is_none()
            || super::vr_radial::vr_radial_showing()
            || self.visor_climb_hides_aim_effects()
            || self.ui.hide_gui
        {
            return;
        }
        // HandEffectCrosshair.isVisible: both tracked picks in two-handed VR. Vivecraft: the main
        // controller's (`VRPlayer.crossVec`), on a block, a mob or at the reach's end.
        let (hands, active, scale) = if self.visor_two_handed() {
            let Some(scale) = self.visor_crosshair_scale() else {
                return;
            };
            (0..2, usize::from(self.visor_active_hand() == super::Hand::Off), Some(scale))
        } else {
            // Visor's crosshair keeps its size at any distance, and hides in a block.
            let visor = super::vr_settings::vr_settings().visor;
            let scale = if visor { self.visor_crosshair_scale() } else { None };
            if visor && (scale.is_none() || self.visor_gui_hand(0)) {
                return;
            }
            (0..1, 0, scale)
        };
        {
            for hand in hands {
                if scale.is_some() && self.visor_gui_hand(hand) {
                    continue;
                }
                let Some((origin, dir)) = self.vr_aim_hand(hand) else {
                    continue;
                };
                let block = self.clip_targeting_ray(origin, dir, self.block_reach);
                let distance = block.map_or(self.block_reach.max(self.entity_reach), |hit| {
                    glam::DVec3::from_array(hit.point).distance(glam::DVec3::from_array(origin))
                });
                // VRAimPicker.pickWithHand also considers entities before the block face.
                let entity = self.mob_hit_from(origin, dir, self.entity_reach.min(distance));
                let (point, normal, hit) = match (entity, block) {
                    (Some((_, distance, _)), _) => (
                        std::array::from_fn(|axis| origin[axis] + dir[axis] * distance),
                        dir.map(|x| -x),
                        true,
                    ),
                    (None, Some(hit)) => (hit.point, hit.face.map(f64::from), true),
                    (None, None) => (
                        std::array::from_fn(|axis| origin[axis] + dir[axis] * self.block_reach),
                        dir.map(|x| -x),
                        false,
                    ),
                };
                let brightness =
                    (if hit { 1.0 } else { 0.5 }) * if hand == active { 1.0 } else { 0.4 };
                let scale = scale.unwrap_or_else(|| {
                    // `crosshairScalesWithDistance`, by the distance from the controller.
                    let d = glam::DVec3::from_array(point).distance(glam::DVec3::from_array(origin)) as f32;
                    0.125 * super::vr_settings::vr_settings().world_scale.sqrt() * (0.3 + 0.2 * d)
                });
                self.vr_crosshair_quad(camera, out, point, normal, dir, brightness, scale);
            }
        }
    }

    fn vr_crosshair_quad(
        &self,
        camera: [f64; 3],
        out: &mut Vec<super::Vertex>,
        point: [f64; 3],
        n: [f64; 3],
        dir: [f64; 3],
        brightness: f32,
        half: f32,
    ) {
        // Just off the face, so it isn't hidden in it.
        let at = std::array::from_fn::<f64, 3, _>(|i| point[i] + n[i] * 0.01 - camera[i]);
        let Some(r) = self.gui.atlas.sprites.get("gui/sprites/hud/crosshair").copied() else {
            return;
        };
        let o = glam::Vec3::from_array(at.map(|v| v as f32));
        // Two axes in the face's plane: upright on a wall, turned with the controller on a floor
        // or ceiling, facing the controller off the blocks.
        let n = glam::DVec3::from_array(n).as_vec3();
        let wall = n.y.abs() < 1e-3;
        let across = if wall { n } else { glam::DVec3::from_array(dir).as_vec3() };
        let a = across.cross(glam::Vec3::Y).try_normalize().unwrap_or(glam::Vec3::X) * half;
        let b = n.cross(a);
        let light = horizon_client::block_entity_render::vertex_light(0xFF);
        let color = 0xFF00_0000 | ((brightness * 255.0) as u32 * 0x010101);
        // Same order as `name_tag_quads`: the corners from the bottom left.
        let corners = [
            (o - a - b, [r.u0, r.v1]),
            (o + a - b, [r.u1, r.v1]),
            (o + a + b, [r.u1, r.v0]),
            (o - a + b, [r.u0, r.v0]),
        ];
        // One quad, seen from both sides (the crosshair pipeline culls nothing): a second, back
        // face would invert the inverted pixels back.
        for (p, uv) in corners {
            out.push(super::Vertex {
                normal: [0; 4],
                pos: p.to_array(),
                uv,
                layer: 0,
                color,
                light,
                glint_uv: [0.0, 0.0],
            });
        }
    }
}
