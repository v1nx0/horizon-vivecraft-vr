//! Visor's third-person camera overlay (VisorModStudio/Visor, MPL-2.0): `VROverlayThirdPersonCamera`
//! and the "Reposition camera" button of `VRSettingsThirdPerson` / `VRSettingsMixedReality`.
//! The overlay's `camera.png` shows at the room camera while the camera draws. Repositioning holds
//! it out along the main hand's laser (the stick moves it, as Visor's scroll does), the camera
//! looking back at the hand and following it, until the trigger clicks.
use super::vr_settings::{Mirror, vr_settings};
use glam::{Quat, Vec3};
use std::f32::consts::PI;
use std::sync::Mutex;
use std::time::Instant;

/// `super(owner, id, HIGHER, 0.35f)`: 0.35 of the 1.5 m overlay quad, 480 GUI px across, of which
/// `camera.png` takes 256.
const ICON: f32 = 0.35 * 1.5 * 256.0 / 480.0;
/// `posDragOffset.z` at the start, and the nearest `onTick` lets it come.
const START_Z: f32 = -0.3;
const NEAREST_Z: f32 = -0.1;
/// `offsetZWaiting += -scrollDelta * 0.01f`, a scroll step a tick at a full push.
const Z_PER_SECOND: f32 = 0.01 * 20.0;

struct State {
    /// `changingPosition`, with its `posDragOffset.z` and the last frame's time.
    drag: Option<(f32, Instant)>,
    trigger: bool,
    /// The click that ended a drag, held until the trigger lets go, is the overlay's.
    swallow: bool,
}

static STATE: Mutex<State> = Mutex::new(State { drag: None, trigger: false, swallow: false });

/// The button: `setChangingPosition(true)` while VR is on.
pub(crate) fn vr_reposition_camera() {
    if horizon_vr::poses().is_none() {
        return;
    }
    STATE.lock().unwrap_or_else(|e| e.into_inner()).drag = Some((START_Z, Instant::now()));
}

/// The overlay's pose while the hand holds it at `z` along its laser (`applyPose` with the hand
/// as both anchors, aimed): facing the hand.
fn held(aim: horizon_vr::Pose, z: f32) -> (Vec3, Quat) {
    let pos = aim.translation() + aim.rotation() * Vec3::new(0.0, 0.0, z);
    let d = pos - aim.translation();
    let pitch = (d.y / d.length().max(1e-6)).asin();
    let yaw = PI + d.x.atan2(d.z);
    (pos, Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch))
}

/// Each frame, with the main trigger held and the main stick's push: the overlay (`onUpdatePose`),
/// the camera following it while repositioned (`updateCameraPose`), and the trigger's click ending
/// that (`onMouseClicked`). True while the trigger is the overlay's, not the menu's.
pub(crate) fn vr_third_camera_frame(trigger: bool, stick: f32) -> bool {
    let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let was = std::mem::replace(&mut st.trigger, trigger);
    let s = vr_settings();
    // `updateVisibility`: the third-person pass draws (Visor's third person or mixed reality).
    let shown = s.visor && s.mirror != Mirror::FirstPerson;
    let poses = horizon_vr::poses();
    if !shown || poses.is_none() {
        horizon_vr::set_camera_icon(None);
        return false;
    }
    if st.swallow {
        st.swallow = trigger;
        return true;
    }
    let aim = poses.and_then(|p| p.aim[0]);
    if let (Some((z, last)), Some(aim)) = (st.drag, aim) {
        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f32().min(0.1);
        let z = (z - stick * Z_PER_SECOND * dt).min(NEAREST_Z);
        let (pos, turn) = held(aim, z);
        horizon_vr::set_camera_icon(Some((pos, turn, ICON)));
        super::vr_settings::set_room_camera(pos, turn * Quat::from_rotation_y(PI));
        st.drag = Some((z, now));
        if trigger && !was {
            // setChangingPosition(false)
            st.drag = None;
            st.swallow = true;
        }
        return true;
    }
    let (pos, rot) = super::vr_settings::room_camera(&s);
    horizon_vr::set_camera_icon(Some((pos, rot * Quat::from_rotation_y(PI), ICON)));
    false
}

#[cfg(test)]
mod tests {
    use super::held;
    use glam::{Quat, Vec3};

    #[test]
    fn vr_held_camera_faces_the_hand() {
        // A hand at the origin pointing -Z: the overlay 0.3 m ahead, its face (+Z) back at the hand,
        // so the camera (its -Z) looks at the player.
        let aim = horizon_vr::Pose { position: [0.0, 0.0, 0.0], orientation: [0.0, 0.0, 0.0, 1.0] };
        let (pos, turn) = held(aim, -0.3);
        assert!(pos.distance(Vec3::new(0.0, 0.0, -0.3)) < 1e-5);
        assert!((turn * Vec3::Z).distance(Vec3::Z) < 1e-5);
        let cam = turn * Quat::from_rotation_y(std::f32::consts::PI);
        assert!((cam * Vec3::NEG_Z).distance(Vec3::Z) < 1e-5);
    }
}
