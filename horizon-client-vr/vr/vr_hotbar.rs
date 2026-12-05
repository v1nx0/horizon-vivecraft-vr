//! Visor's hotbar wheel (VisorModStudio/Visor, MPL-2.0): `VROverlayHotBar`, `HotBarSlice`,
//! `VROverlayRadialSelector` and `TaskHotBar`. Holding a hand's hotbar button (the grip) shows
//! that hand's wheel, a Visor overlay screen of 480 x 270 GUI px over a 1.5 m quad, placed 0.6 m
//! out from the hand facing the head; the hand's laser picks a slice and the slot follows.
//!
//! The wheel is drawn as GUI into the HUD picture (Visor's textures, the items and their
//! decorations, the name) and shown from there as its own quad (`horizon_vr::set_wheels`).
use super::Game;
use glam::{Quat, Vec3};
use horizon_client::hud::HudBatch;
use horizon_client::hud_layout::{self, Blend, GuiDraw};
use std::f32::consts::PI;
use std::sync::Mutex;

/// `HOTBAR_IMAGE_SIZE` and `SLOT_NUMBERS_IMAGE_DIFF`.
const SIZE: i32 = 98;
const NUMBERS_DIFF: i32 = (112 - SIZE) / 2;
const NAME_GAP: i32 = 4;
const NAME_PAD_X: i32 = 3;
const NAME_PAD_Y: i32 = 2;
const NAME_BACKGROUND: u32 = 0x8000_0000;
/// `VRGuiManagerImpl`: a 1920 x 1080 GUI at `calculateScale(0, ..)` (4) is 480 x 270 GUI px, and
/// `VROverlayPose.QUAD_SCALE` makes the overlay 1.5 m wide at scale 1.
const SCREEN: [f32; 2] = [480.0, 270.0];
const QUAD: f32 = 1.5;
const PX_PER_M: f32 = SCREEN[0] / QUAD;
/// The part of the overlay screen the wheel draws in, around its centre (GUI px): wide enough for
/// a long name, tall enough for the slot numbers and the name under them.
const HALF: [i32; 2] = [120, SIZE / 2 + NUMBERS_DIFF + NAME_GAP + 8 + NAME_PAD_Y + 2];
const SECTOR_HALF: f32 = PI / 8.0;
const STICKY_RADIUS: f32 = 8.0;
/// `HapticFeedback`.
const UI_SLICE_CHANGE: u32 = 500;
const HOTBAR_SHOW: u32 = 2_000;
const HOTBAR_HIDE: u32 = 3_000;
/// `TaskHotBar.NOT_SELECTED` / `NULL`.
const NOT_SELECTED: i32 = -1;
const NULL: i32 = -2;

/// `SelectionBoxHotBar`s: (slot, item x, item y, sector angle) in the 98 px image, y down.
const BOXES: [(i32, i32, i32, f32); 9] = [
    (0, 41, 41, 0.0),
    (8, 5, 5, -3.0 * PI / 4.0),
    (1, 41, 5, -PI / 2.0),
    (2, 77, 5, -PI / 4.0),
    (3, 77, 41, 0.0),
    (4, 77, 77, PI / 4.0),
    (5, 41, 77, PI / 2.0),
    (6, 5, 77, 3.0 * PI / 4.0),
    (7, 5, 41, PI),
];

/// `HotBarSlice`: slot 0..8 and its background, `NOT_SELECTED` the default one.
const SLICES: [&str; 9] =
    ["default", "top", "top_right", "right", "bottom_right", "bottom", "bottom_left", "left", "top_left"];

fn background(slice: i32) -> &'static str {
    usize::try_from(slice).ok().and_then(|s| SLICES.get(s)).copied().unwrap_or("default")
}

/// One hand's `VROverlayHotBar`.
#[derive(Default, Clone)]
struct Overlay {
    enabled: bool,
    /// `orientPosOffsetRender` (from the head) and the rotation, set on enable.
    offset: Vec3,
    turn: Quat,
    selected: i32,
    disabled: Vec<i32>,
}

/// `TaskHotBar`'s state.
struct Task {
    overlays: [Overlay; 2],
    slot_main: i32,
    slot_offhand: i32,
    slot_main_back: i32,
    slot_offhand_back: i32,
    reset: bool,
    pressed: [bool; 2],
    /// Whether `onRun` ran last tick (else `onClear` once).
    running: bool,
}

impl Default for Task {
    fn default() -> Self {
        let overlay = Overlay { selected: NOT_SELECTED, ..Overlay::default() };
        Self {
            overlays: [overlay.clone(), overlay],
            slot_main: 0,
            slot_offhand: NOT_SELECTED,
            slot_main_back: NULL,
            slot_offhand_back: NULL,
            reset: true,
            pressed: [false; 2],
            running: false,
        }
    }
}

static TASK: Mutex<Option<Task>> = Mutex::new(None);

fn task<T>(f: impl FnOnce(&mut Task) -> T) -> T {
    f(TASK.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default))
}

pub(crate) fn vr_hotbar_reset() {
    *TASK.lock().unwrap_or_else(|e| e.into_inner()) = None;
    horizon_vr::set_wheels([None, None]);
}

/// `VRServerSettings.isTwoHandedVR`: a server without Visor (`joinedDedicatedServer`) has it
/// off, and no server Horizon joins (its own included) speaks Visor's protocol.
fn two_handed() -> bool {
    false
}

/// `VRLocalPlayer.getOffhandSlot`.
pub(crate) fn vr_offhand_slot() -> i32 {
    task(|t| t.slot_offhand)
}

/// Visor takes the grips (`GameActionHotBar`: the grip on Touch controllers) for the wheels.
pub(crate) fn vr_hotbar_takes_grip() -> bool {
    super::vr_settings::vr_settings().visor && horizon_vr::poses().is_some()
}

/// `GuiMixin.visor$noVanillaHotbar`: Visor hides the HUD hotbar unless "Disable in HUD" is off.
pub(crate) fn vr_hides_hud_hotbar() -> bool {
    let s = super::vr_settings::vr_settings();
    s.visor && s.hotbar_hud_disabled && horizon_vr::poses().is_some()
}

/// `disableAimEffectsAndMouse`: a hand's shown wheel takes its aim.
pub(crate) fn vr_hotbar_shown(hand: usize) -> bool {
    task(|t| t.overlays[hand].enabled)
}

fn wrap(a: f32) -> f32 {
    let a = a % (2.0 * PI);
    if a > PI {
        a - 2.0 * PI
    } else if a < -PI {
        a + 2.0 * PI
    } else {
        a
    }
}

/// `SelectionBoxHotBar.isInBox` (`x`, `y` in px from the centre, y down).
fn in_box(slot: i32, angle: f32, x: f32, y: f32, angle_margin: f32, radius_margin: f32) -> bool {
    let centre = super::vr_settings::vr_settings().hotbar_center_radius;
    let d = x.hypot(y);
    if slot == 0 {
        return d <= centre + radius_margin;
    }
    if d < centre - radius_margin {
        return false;
    }
    wrap(y.atan2(x) - angle).abs() <= SECTOR_HALF + angle_margin
}

/// `getSliceFromPos`.
fn slice(selected: i32, disabled: &[i32], x: f32, y: f32) -> i32 {
    let margin = super::vr_settings::vr_settings().hotbar_hysteresis.to_radians();
    if let Some(&(s, _, _, a)) = BOXES.iter().find(|b| b.0 == selected)
        && !disabled.contains(&s)
        && in_box(s, a, x, y, margin, STICKY_RADIUS)
    {
        return s;
    }
    // Visor walks a HashMap keyed by slot: slot order.
    let mut boxes = BOXES;
    boxes.sort_by_key(|b| b.0);
    for &(s, _, _, a) in &boxes {
        if in_box(s, a, x, y, 0.0, 0.0) {
            return if disabled.contains(&s) { NOT_SELECTED } else { s };
        }
    }
    NOT_SELECTED
}

/// `findCursorPosition2D` and the centred coordinates: the hand's laser on the overlay quad, in
/// GUI px from its centre (y down), or nothing off it.
fn cursor(hand: usize, centre: Vec3, turn: Quat) -> Option<(f32, f32)> {
    let aim = horizon_vr::poses()?.aim[hand]?;
    let normal = turn * Vec3::Z;
    let dir = aim.direction();
    let denom = dir.dot(normal);
    if denom.abs() < 1e-5 {
        return None;
    }
    let t = (centre - aim.translation()).dot(normal) / denom;
    if t < 0.0 {
        return None;
    }
    let local = turn.inverse() * (aim.translation() + dir * t - centre);
    let (x, y) = (local.x * PX_PER_M, -local.y * PX_PER_M);
    (x.abs() <= SCREEN[0] / 2.0 && y.abs() <= SCREEN[1] / 2.0).then_some((x, y))
}

impl Game<'_> {
    /// `TaskHotBar.onRun` / `onClear` (`isActive`: a player, no screen, not a spectator).
    pub(super) fn vr_hotbar_tick(&mut self) {
        let Some(poses) = horizon_vr::poses() else {
            return;
        };
        let visor = super::vr_settings::vr_settings().visor;
        let active = visor && self.screen == super::Screen::Playing && !horizon_vr::gui_open() && !self.spectator();
        if !active {
            task(|t| {
                if t.running {
                    // onClear
                    t.overlays[0].enabled = false;
                    t.overlays[1].enabled = false;
                    t.pressed = [false; 2];
                    t.slot_main_back = NULL;
                    t.slot_offhand_back = NULL;
                    t.reset = true;
                    t.running = false;
                }
            });
            return;
        }
        let pad = horizon_vr::pad();
        // `GameActionHotBar`: the grips (the pad's bumpers, before any hand swap).
        // The handheld camera and the climbing boots keep the grips they hold.
        let free = !super::vr_camera::vr_camera_touched() && !super::vr_climb_claws::vr_boots_take_grips();
        let input = [free && pad.is_some_and(|p| p.right_bumper), free && pad.is_some_and(|p| p.left_bumper)];
        let selected_now = self.selected as i32;
        let mut select = None;
        let enable = |o: &mut Overlay, hand: usize| {
            // onEnable: the hand's aim + (0, 0, -0.6) in its frame, facing from the head.
            let Some(aim) = poses.aim[hand] else {
                return;
            };
            let pos = aim.translation() + aim.rotation() * Vec3::new(0.0, 0.0, -0.6);
            let d = pos - poses.hmd.translation();
            let pitch = (d.y / d.length().max(1e-6)).asin();
            let yaw = PI + d.x.atan2(d.z);
            o.turn = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch);
            o.offset = d;
            o.enabled = true;
            o.disabled.clear();
        };
        task(|t| {
            t.running = true;
            if t.reset || selected_now != t.slot_main {
                t.slot_main = selected_now;
                t.reset = false;
            }
            // OFFHAND
            if two_handed() {
                if input[1] && !t.pressed[1] {
                    horizon_vr::haptic(1, HOTBAR_SHOW);
                    enable(&mut t.overlays[1], 1);
                    t.pressed[1] = t.overlays[1].enabled;
                }
                if t.pressed[1] {
                    t.slot_offhand = t.overlays[1].selected;
                    if t.slot_offhand != NOT_SELECTED {
                        if t.slot_main_back != NULL && t.slot_offhand != t.slot_main_back {
                            t.slot_main = t.slot_main_back;
                            select = Some(t.slot_main);
                            t.slot_main_back = NULL;
                        } else if t.slot_offhand == t.slot_main {
                            // handleSlotCollision(MAIN, true)
                            t.slot_main_back = t.slot_main;
                            t.slot_main = if t.slot_offhand == 8 { 0 } else { t.slot_offhand + 1 };
                            select = Some(t.slot_main);
                        }
                    }
                    if !input[1] {
                        horizon_vr::haptic(1, HOTBAR_HIDE);
                        t.overlays[1].enabled = false;
                        t.pressed[1] = false;
                        t.slot_offhand_back = NULL;
                        t.slot_main_back = NULL;
                    }
                }
            }
            // MAIN HAND
            if input[0] && !t.pressed[0] {
                horizon_vr::haptic(0, HOTBAR_SHOW);
                enable(&mut t.overlays[0], 0);
                t.pressed[0] = t.overlays[0].enabled;
            }
            if t.pressed[0] {
                t.slot_main = t.overlays[0].selected;
                if t.slot_main != NOT_SELECTED {
                    select = Some(t.slot_main);
                    if t.slot_offhand_back != NULL && t.slot_main != t.slot_offhand_back {
                        t.slot_offhand = t.slot_offhand_back;
                        t.slot_offhand_back = NULL;
                    } else if t.slot_main == t.slot_offhand {
                        // handleSlotCollision(OFFHAND, true)
                        t.slot_offhand_back = t.slot_offhand;
                        t.slot_offhand = NOT_SELECTED;
                    }
                }
                if !input[0] {
                    horizon_vr::haptic(0, HOTBAR_HIDE);
                    t.overlays[0].enabled = false;
                    t.pressed[0] = false;
                    t.slot_offhand_back = NULL;
                    t.slot_main_back = NULL;
                }
            }
            if t.slot_offhand == t.slot_main {
                t.slot_offhand = NOT_SELECTED;
            }
        });
        if let Some(s) = select.and_then(|s| usize::try_from(s).ok())
            && s != self.selected
        {
            self.hotbar_presses.push(s);
        }
    }

    /// Each shown wheel's frame: `onPreRender` (the laser picks a slice), the disabled slices of
    /// `onRender`, then `renderRadialImage` into the HUD picture, and the wheel's quad.
    pub(crate) fn vr_hotbar_draw(&mut self, batch: &mut HudBatch) {
        let Some(poses) = horizon_vr::poses() else {
            horizon_vr::set_wheels([None, None]);
            return;
        };
        let head = poses.hmd.translation();
        let (w, h) = (batch.width as i32, batch.height as i32);
        let half = [HALF[0].min(w / 4), HALF[1].min(h / 2)];
        let mut wheels = [None, None];
        for hand in 0..2 {
            if !task(|t| t.overlays[hand].enabled) {
                continue;
            }
            // onPreRender
            let (offset, turn) = task(|t| (t.overlays[hand].offset, t.overlays[hand].turn));
            let centre = head + offset;
            if let Some((x, y)) = cursor(hand, centre, turn) {
                let new = task(|t| slice(t.overlays[hand].selected, &t.overlays[hand].disabled, x, y));
                if new != NOT_SELECTED && task(|t| std::mem::replace(&mut t.overlays[hand].selected, new)) != new {
                    horizon_vr::haptic(hand, UI_SLICE_CHANGE);
                }
            }
            // onRender: one hand's selection is the other's disabled slice.
            task(|t| {
                let other = 1 - hand;
                if hand == 1 && t.overlays[0].enabled && t.overlays[0].selected == 0 && t.overlays[1].selected == 0 {
                    t.overlays[1].selected = 1;
                }
                t.overlays[other].disabled.clear();
                let mine = t.overlays[hand].selected;
                if mine != NOT_SELECTED {
                    t.overlays[other].disabled.push(mine);
                }
                if !t.overlays[other].enabled {
                    t.overlays[hand].disabled.clear();
                }
            });
            // Main left of the middle, offhand right: each in its own part of the picture.
            let cx = if hand == 0 { w / 2 - half[0] } else { w / 2 + half[0] };
            let cy = h / 2;
            self.vr_hotbar_paint(batch, hand, cx - SIZE / 2, cy - SIZE / 2);
            let (x0, y0) = (cx - half[0], cy - half[1]);
            wheels[hand] = Some(horizon_vr::Wheel {
                rect: [
                    x0 as f32 / w as f32,
                    y0 as f32 / h as f32,
                    (2 * half[0]) as f32 / w as f32,
                    (2 * half[1]) as f32 / h as f32,
                ],
                centre,
                turn,
                size: [(2 * half[0]) as f32 / PX_PER_M, (2 * half[1]) as f32 / PX_PER_M],
            });
        }
        horizon_vr::set_wheels(wheels);
    }

    /// `VROverlayHotBar.renderRadialImage` at `(x, y)`, 98 px.
    fn vr_hotbar_paint(&self, batch: &mut HudBatch, hand: usize, x: i32, y: i32) {
        let (selected, slot_main, slot_offhand) = task(|t| (t.overlays[hand].selected, t.slot_main, t.slot_offhand));
        let numbers = super::vr_settings::vr_settings().hotbar_slot_numbers;
        let sprite = |name: &str, x: i32, y: i32, size: i32| GuiDraw::Sprite {
            sprite: format!("horizon/visor/hotbar/{name}").into(),
            x,
            y,
            w: size,
            h: size,
            region: None,
            color: 0xFFFF_FFFF,
            blend: Blend::Textured,
        };
        let mut draws = vec![sprite(background(selected), x, y, SIZE)];
        if numbers {
            draws.push(sprite("slot_numbers", x - NUMBERS_DIFF, y - NUMBERS_DIFF, SIZE + 2 * NUMBERS_DIFF));
        }
        hud_layout::paint(batch, &self.gui.atlas, &draws);
        // Items
        for &(slot, ix, iy, _) in &BOXES {
            if let Some(stack) = self.inventory[slot as usize].as_ref() {
                self.draw_item(batch, stack, (x + ix) as f32, (y + iy) as f32);
                self.draw_item_decorations(batch, stack, (x + ix) as f32, (y + iy) as f32, None);
            }
        }
        let mut draws = Vec::new();
        // renderSelectedItemName
        if let Some(name) = usize::try_from(selected).ok().filter(|&s| s < 9).and_then(|s| self.slot_name(s)) {
            let text = name.styled();
            let width = hud_layout::width(&self.gui.atlas.font, &text);
            let nx = x + (SIZE - width) / 2;
            let ny = y + SIZE + NAME_GAP + if numbers { NUMBERS_DIFF } else { 0 };
            draws.push(hud_layout::fill(
                nx - NAME_PAD_X,
                ny - NAME_PAD_Y,
                nx + width + NAME_PAD_X,
                ny + 8 + NAME_PAD_Y,
                NAME_BACKGROUND,
            ));
            draws.push(GuiDraw::Text { text, x: nx, y: ny, color: 0xFFFF_FFFF, shadow: true });
        }
        // The selected slots' highlights: the main hand's, then (if any) the offhand's.
        for (slot, kind) in [(slot_main, "main"), (slot_offhand, "offhand")] {
            let Some(&(s, ix, iy, _)) = BOXES.iter().find(|b| b.0 == slot) else {
                break;
            };
            let tex = format!("hotbar_{kind}_selected{}", u8::from(s == 0));
            draws.push(sprite(&tex, x + ix - 5, y + iy - 5, 26));
        }
        hud_layout::paint(batch, &self.gui.atlas, &draws);
    }
}

#[cfg(test)]
mod tests {
    use super::{NOT_SELECTED, slice};

    #[test]
    fn slices() {
        // Centre radius 50 by default: the middle is slot 0, straight up slot 1, left slot 7.
        assert_eq!(slice(NOT_SELECTED, &[], 0.0, 0.0), 0);
        assert_eq!(slice(NOT_SELECTED, &[], 0.0, -60.0), 1);
        assert_eq!(slice(NOT_SELECTED, &[], -60.0, 0.0), 7);
        assert_eq!(slice(NOT_SELECTED, &[1], 0.0, -60.0), NOT_SELECTED);
        // Sticky: 5 degrees past the edge keeps slot 1 (7 degree margin).
        let a = -std::f32::consts::PI / 2.0 + std::f32::consts::PI / 8.0 + 5f32.to_radians();
        assert_eq!(slice(1, &[], a.cos() * 60.0, a.sin() * 60.0), 1);
        assert_eq!(slice(NOT_SELECTED, &[], a.cos() * 60.0, a.sin() * 60.0), 2);
    }
}
