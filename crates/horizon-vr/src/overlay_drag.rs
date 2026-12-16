//! Room-space port of Visor's draggable and resizable keyboard overlay.

use glam::{Quat, Vec2, Vec3};

pub const QUAD_SCALE: f32 = 1.5;
pub const KEYBOARD_SIZE: [f32; 2] = [480.0, 270.0];
pub const KEYBOARD_BOUNDS: [f32; 4] = [0.0, 10.0, 418.0, 152.0];

/// Overlay center and unit rotation in room space, with local +Z facing the viewer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayPose {
    pub pos: Vec3,
    pub rot: Quat,
    pub scale: f32,
}

/// Ports VRCursorHandlerImpl.findCursorPosition3D and getCursorResult's distance gate.
pub fn cursor_hit(
    pose: OverlayPose,
    aspect: f32,
    px_size: [f32; 2],
    ray_origin: Vec3,
    ray_dir: Vec3,
) -> Option<(f32, f32, f32)> {
    let size = Vec2::from_array(px_size);
    let width = QUAD_SCALE * pose.scale;
    let height = width * aspect;
    if !(size.is_finite()
        && size.cmpgt(Vec2::ZERO).all()
        && width.is_finite()
        && height.is_finite()
        && width > 0.0
        && height > 0.0)
    {
        return None;
    }

    // Room-space units already account for Visor's render-space world scale.
    let dir = ray_dir.try_normalize()?;
    let normal = pose.rot * Vec3::Z;
    let denom = normal.dot(dir);
    if denom.abs() < 1e-5 {
        return None;
    }
    let distance = normal.dot(pose.pos - ray_origin) / denom;
    if !(0.0..=5.0).contains(&distance) || distance == 0.0 {
        return None;
    }

    let local = pose.rot.inverse() * (ray_origin + dir * distance - pose.pos);
    let x = (local.x / width + 0.5) * size.x;
    let y = (1.0 - (local.y / height + 0.5)) * size.y;
    // Visor projects onto the whole plane. The caller checks bounds and handles.
    Some((x, y, distance))
}

/// Ports VRCursorHandlerImpl.isFacingOverlay with its cursor-focus arguments.
pub fn is_facing_overlay(pose: OverlayPose, aspect: f32, origin: Vec3, dir: Vec3) -> bool {
    let half_width = QUAD_SCALE * pose.scale * 0.5;
    let half_height = half_width * aspect;
    if !(half_width > 0.0 && half_height > 0.0) {
        return false;
    }
    let local_origin = pose.rot.inverse() * (origin - pose.pos);
    let closest = Vec3::new(
        local_origin.x.clamp(-half_width, half_width),
        local_origin.y.clamp(-half_height, half_height),
        0.0,
    );
    let toward = closest - local_origin;
    let length = toward.length();
    if length < 1e-6 {
        return false;
    }
    let toward = toward / length;
    (pose.rot.inverse() * dir.normalize_or_zero()).dot(toward) > 0.2 && toward.z < -0.2
}

struct HandleStrip {
    left: f32,
    top: f32,
    center: f32,
    half_width: f32,
}

impl HandleStrip {
    /// Ports the cursor-bound normalization shared by VROverlay.isCursorOnDragHandle and isCursorOnResizeHandle.
    fn new([width, height]: [f32; 2], [x, y, w, h]: [f32; 4]) -> Option<Self> {
        if !(width > 0.0 && height > 0.0) {
            return None;
        }
        let x = x.max(0.0);
        let y = y.max(0.0);
        let w = if w < 0.0 { width } else { w };
        let h = if h < 0.0 { height } else { h };
        let left = x / width;
        let right = (x + w) / width;
        Some(Self {
            left,
            top: (y + h) / height,
            center: (left + right) * 0.5,
            half_width: (right - left) * 0.18,
        })
    }

    /// Ports VROverlay.isCursorOnResizeHandle's left edge, shared with drawHandles.
    fn resize_left(&self) -> f32 {
        self.center + self.half_width + self.half_width * 0.20
    }

    /// Ports VROverlay.isCursorOnDragHandle and isCursorOnResizeHandle's vertical test.
    fn contains_y(&self, y: f32) -> bool {
        y > self.top && y <= self.top + 0.15
    }
}

/// Ports VROverlay.isCursorOnDragHandle for pixel coordinates and [x, y, width, height] bounds.
pub fn on_drag_handle(raw: Vec2, px_size: [f32; 2], bounds: [f32; 4]) -> bool {
    let Some(strip) = HandleStrip::new(px_size, bounds) else {
        return false;
    };
    let uv = raw / Vec2::from_array(px_size);
    (strip.left..=strip.resize_left()).contains(&uv.x) && strip.contains_y(uv.y)
}

/// Ports VROverlay.isCursorOnResizeHandle for pixel coordinates and [x, y, width, height] bounds.
pub fn on_resize_handle(raw: Vec2, px_size: [f32; 2], bounds: [f32; 4]) -> bool {
    let Some(strip) = HandleStrip::new(px_size, bounds) else {
        return false;
    };
    let uv = raw / Vec2::from_array(px_size);
    let left = strip.resize_left();
    (left..=left + strip.half_width * 0.55).contains(&uv.x) && strip.contains_y(uv.y)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    Drag,
    Resize,
}

// shortcut: Input routing owns hand switching, overlay focus and synthetic releases on focus loss.
/// Ports VROverlayScreen.onMouseClicked for a routed GUI left-click press, with resize taking priority.
pub fn pressed_handle(raw: Vec2, px_size: [f32; 2], bounds: [f32; 4]) -> Option<Handle> {
    if on_resize_handle(raw, px_size, bounds) {
        Some(Handle::Resize)
    } else if on_drag_handle(raw, px_size, bounds) {
        Some(Handle::Drag)
    } else {
        None
    }
}

/// Discard on GUI left-click release and retain the last room pose, as in the keyboard's onStoppedDragging.
pub struct Drag {
    offset: Vec3,
    rotation: Quat,
    scale: f32,
}

impl Drag {
    /// Ports VROverlayScreen.startDragging using the active cursor hand's pose.
    pub fn new(overlay: OverlayPose, controller_pos: Vec3, controller_rot: Quat) -> Self {
        let inverse = controller_rot.inverse();
        Self {
            offset: inverse * (overlay.pos - controller_pos),
            rotation: inverse * overlay.rot,
            scale: overlay.scale,
        }
    }

    /// Ports VROverlayScreen.applyForcedPose using the same hand's current room pose.
    pub fn update(&self, controller_pos: Vec3, controller_rot: Quat) -> OverlayPose {
        OverlayPose {
            pos: controller_pos + controller_rot * self.offset,
            rot: controller_rot * self.rotation,
            scale: self.scale,
        }
    }
}

/// Discard on GUI left-click release and retain the last scale, as in VROverlayScreen.stopResizing.
pub struct Resize {
    start: OverlayPose,
    distance: f32,
}

impl Resize {
    /// Ports VROverlayScreen.startResizing using both hands' grip positions.
    pub fn new(overlay: OverlayPose, a: Vec3, b: Vec3) -> Self {
        Self {
            start: overlay,
            distance: a.distance(b),
        }
    }

    /// Ports VROverlayScreen.applyResizePose and VROverlay.getMinScale/getMaxScale.
    pub fn update(&self, a: Vec3, b: Vec3) -> OverlayPose {
        let distance = a.distance(b);
        let mut pose = self.start;
        if self.distance > 1e-4 && distance > 1e-4 {
            pose.scale = (pose.scale * (distance / self.distance)).clamp(0.25, 4.0);
        }
        pose
    }
}

// shortcut: The caller keeps the final room pose and owns any option persistence and stop callbacks.

/// Rectangles use [left, top, right, bottom] in texture pixels, with +Y down.
pub struct HandleDraw {
    pub drag: [f32; 4],
    pub resize: [f32; 4],
    pub resize_border: Option<[[f32; 4]; 4]>,
    pub rgba: [u8; 4],
}

/// Ports RenderGuiHelper.drawHandles and renderOverlayQuad's shared handle color selection.
pub fn draw_handles(
    px_size: [f32; 2],
    bounds: [f32; 4],
    aspect: f32,
    active: Option<Handle>,
) -> Option<HandleDraw> {
    let strip = HandleStrip::new(px_size, bounds)?;
    if !(aspect.is_finite() && aspect > 0.0) {
        return None;
    }
    let [width, height] = px_size;
    let half_height = height * (0.025 * 0.5);
    let center_y = (strip.top + 0.04 * 0.5) * height + half_height;
    let resize_left = strip.resize_left() * width;
    let resize_half_height = half_height * 1.3;
    let resize_width = 2.0 * resize_half_height / height * aspect * width;
    let resizing = active == Some(Handle::Resize);
    let border_x = width * (0.012 * 0.5);
    let border_y = height * (0.012 * 0.5) / aspect;
    Some(HandleDraw {
        drag: [
            (strip.center - strip.half_width) * width,
            center_y - half_height,
            (strip.center + strip.half_width) * width,
            center_y + half_height,
        ],
        resize: [
            resize_left,
            center_y - resize_half_height,
            resize_left + resize_width,
            center_y + resize_half_height,
        ],
        resize_border: resizing.then_some([
            [0.0, 0.0, width, border_y],
            [0.0, height - border_y, width, height],
            [0.0, border_y, border_x, height - border_y],
            [width - border_x, border_y, width, height - border_y],
        ]),
        // Visor uses the brighter gray while dragging. Hover alone uses idle gray.
        rgba: match active {
            None => [190, 190, 190, 85],
            Some(Handle::Drag) => [220, 220, 220, 110],
            Some(Handle::Resize) => [120, 220, 255, 160],
        },
    })
}

/// `RenderGuiHelper.drawHandles` on a `w` x `h` meter quad: the drag bar, the resize square and,
/// while resizing, the border, each `[centre x, centre y, width, height]` in meters from the
/// quad's centre, y up.
pub fn handle_quads(w: f32, h: f32, resizing: bool) -> Vec<[f32; 4]> {
    let (hw, hh) = (w * 0.5, h * 0.5);
    let bar_hw = w * 0.18;
    let bar_hh = hh * 0.025;
    let cy = -hh - hh * 0.04 - bar_hh;
    let side = bar_hh * 1.3;
    let left = bar_hw * 1.2;
    let mut quads = vec![[0.0, cy, bar_hw * 2.0, bar_hh * 2.0], [left + side, cy, side * 2.0, side * 2.0]];
    if resizing {
        let t = hw * 0.012;
        quads.extend([
            [0.0, hh - t * 0.5, w, t],
            [0.0, -hh + t * 0.5, w, t],
            [-hw + t * 0.5, 0.0, t, h - 2.0 * t],
            [hw - t * 0.5, 0.0, t, h - 2.0 * t],
        ]);
    }
    quads
}

/// `drawHandles`' colour: idle, dragging, resizing.
pub fn handle_rgba(active: Option<Handle>) -> [u8; 4] {
    match active {
        None => [190, 190, 190, 85],
        Some(Handle::Drag) => [220, 220, 220, 110],
        Some(Handle::Resize) => [120, 220, 255, 160],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vr_overlay_panel_handles_sit_under_the_quad() {
        let q = handle_quads(1.5, 0.84375, false);
        assert_eq!(q.len(), 2);
        // The bar below the bottom edge, centred; the square right of it, same height.
        assert!(q[0][0] == 0.0 && q[0][1] + q[0][3] * 0.5 < -0.84375 * 0.5);
        assert!(q[1][0] - q[1][2] * 0.5 > q[0][2] * 0.5 && (q[1][1] - q[0][1]).abs() < 1e-6);
        assert_eq!(handle_quads(1.5, 0.84375, true).len(), 6);
        // Its hit strip covers the bar.
        let v = 0.5 - q[0][1] / 0.84375;
        assert!(on_drag_handle(Vec2::new(0.5, v), [1.0, 1.0], [0.0, 0.0, 1.0, 1.0]));
    }

    const POSE: OverlayPose = OverlayPose {
        pos: Vec3::ZERO,
        rot: Quat::IDENTITY,
        scale: 1.0,
    };

    /// Checks VROverlay.isCursorOnDragHandle/isCursorOnResizeHandle and VROverlayScreen.onMouseClicked.
    #[test]
    fn vr_overlay_drag_handles() {
        let at = |x, y| pressed_handle(Vec2::new(x, y), KEYBOARD_SIZE, KEYBOARD_BOUNDS);
        assert_eq!(at(209.0, 162.0), None);
        assert_eq!(at(0.0, 163.0), Some(Handle::Drag));
        assert_eq!(at(299.0, 202.49), Some(Handle::Drag));
        assert_eq!(at(300.0, 202.49), Some(Handle::Resize));
        assert_eq!(at(340.0, 175.0), Some(Handle::Resize));
        assert_eq!(at(341.0, 175.0), None);
        assert_eq!(at(209.0, 202.51), None);
    }

    /// Checks VROverlayScreen.startDragging and applyForcedPose with a rotating controller.
    #[test]
    fn vr_overlay_drag_follows_controller() {
        let start_rot = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let overlay = OverlayPose {
            pos: Vec3::Y,
            rot: start_rot,
            scale: 1.5,
        };
        let drag = Drag::new(overlay, Vec3::ZERO, start_rot);
        let moved = drag.update(Vec3::Z, Quat::IDENTITY);
        assert!(moved.pos.abs_diff_eq(Vec3::X + Vec3::Z, 1e-6));
        assert!((moved.rot * Vec3::X).abs_diff_eq(Vec3::X, 1e-6));
        assert_eq!(moved.scale, 1.5);
    }

    /// Checks VROverlayScreen.applyResizePose's clamps, fixed pose and coincident hands.
    #[test]
    fn vr_overlay_resize_clamps() {
        let resize = Resize::new(POSE, Vec3::ZERO, Vec3::X);
        assert_eq!(resize.update(Vec3::Y, Vec3::Y + 2.0 * Vec3::X).scale, 2.0);
        assert_eq!(resize.update(Vec3::ZERO, 10.0 * Vec3::X).scale, 4.0);
        assert_eq!(resize.update(Vec3::ZERO, 0.1 * Vec3::X).scale, 0.25);
        assert_eq!(resize.update(Vec3::Y, Vec3::Y), POSE);
        assert_eq!(resize.update(Vec3::Y, Vec3::Y + Vec3::X), POSE);
        let coincident = Resize::new(POSE, Vec3::ZERO, Vec3::ZERO);
        assert_eq!(coincident.update(Vec3::ZERO, Vec3::X), POSE);
    }

    /// Checks VRCursorHandlerImpl.findCursorPosition3D's y-down projection and getCursorResult's range.
    #[test]
    fn vr_overlay_cursor_projects_to_pixels() {
        let origin = Vec3::new(0.375, 0.1875, 5.0);
        let hit = cursor_hit(POSE, 0.5, KEYBOARD_SIZE, origin, -2.0 * Vec3::Z);
        assert_eq!(hit, Some((360.0, 67.5, 5.0)));
        assert!(cursor_hit(POSE, 0.5, KEYBOARD_SIZE, origin + Vec3::Z, -Vec3::Z).is_none());
    }

    /// Checks VRCursorHandlerImpl.isFacingOverlay's front-side and pointing gates.
    #[test]
    fn vr_overlay_cursor_facing() {
        assert!(is_facing_overlay(POSE, 0.5, Vec3::Z, -Vec3::Z));
        assert!(!is_facing_overlay(POSE, 0.5, -Vec3::Z, Vec3::Z));
        assert!(!is_facing_overlay(POSE, 0.5, Vec3::Z, Vec3::X));
    }

    /// Checks RenderGuiHelper.drawHandles' visible geometry and resizing border.
    #[test]
    fn vr_overlay_draw_handles() {
        let draw = draw_handles(
            KEYBOARD_SIZE,
            KEYBOARD_BOUNDS,
            270.0 / 480.0,
            Some(Handle::Resize),
        )
        .unwrap();
        let expected = [133.76, 167.4, 284.24, 174.15];
        for (actual, expected) in draw.drag.into_iter().zip(expected) {
            assert!((actual - expected).abs() < 1e-4);
        }
        assert!((draw.resize[2] - draw.resize[0] - 8.775).abs() < 1e-4);
        assert!((draw.resize_border.unwrap()[0][3] - 2.88).abs() < 1e-4);
        assert_eq!(draw.rgba, [120, 220, 255, 160]);
    }
}
