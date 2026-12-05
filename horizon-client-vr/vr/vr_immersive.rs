//! ImmersiveMC's immersives, ported from ImmersiveMC by hammy275 (LGPL-3.0,
//! github.com/hammy275/immersive-mc). Off by default (VR Settings "ImmersiveMC",
//! `vr.immersiveMC` in `horizon-vr.txt`). Each piece names the ImmersiveMC file it comes from.
//!
//! ImmersiveMC runs half of itself on its server mod. Horizon has none on remote servers, so
//! everything here acts through vanilla's packets (a use on the block, menu clicks).
use super::Game;
use super::vr_player::{VrData, vr_player};
use super::vr_immersive_settings::{Crouch, Im, im_active, im_on, im_settings};
use horizon_client::first_person::Hand;

/// `VRRumble.rumbleIfVR` with `doVRControllerRumble`.
fn rumble(c: usize, micros: u32) {
    if im_settings().rumble {
        horizon_vr::haptic(c, micros);
    }
}

/// `CrouchMode.BYPASS_IMMERSIVE` while crouching: the immersives step aside.
fn bypassed(game: &Game<'_>) -> bool {
    im_settings().crouch == Crouch::Bypass && game.player.as_ref().is_some_and(|p| p.shift_key_down)
}

/// Vivecraft's hand-in-block use leaves this block to an immersive (`vr_right_clickable`).
pub(super) fn vr_immersive_takes(name: &str) -> bool {
    vr_container_kind(name).is_some()
        || name.ends_with("jukebox") && im_on(Im::Jukebox)
        || name.ends_with("chiseled_bookshelf") && im_on(Im::ChiseledBookshelf)
        || name.ends_with("_button") && im_on(Im::Button)
}

/// An axis-aligned box, min then max, in world coordinates.
type Box3 = [[f64; 3]; 2];

/// An oriented box: its centre and three half-extent vectors.
struct Obb {
    c: [f64; 3],
    axes: [[f64; 3]; 3],
}
impl Obb {
    fn contains(&self, h: [f64; 3]) -> bool {
        let d = [h[0] - self.c[0], h[1] - self.c[1], h[2] - self.c[2]];
        self.axes.iter().all(|a| {
            let l2 = a[0] * a[0] + a[1] * a[1] + a[2] * a[2];
            l2 > 0.0 && (d[0] * a[0] + d[1] * a[1] + d[2] * a[2]).abs() <= l2
        })
    }
}

/// `AABB.ofSize`.
fn of_size(c: [f64; 3], s: [f64; 3]) -> Box3 {
    [[c[0] - s[0] / 2.0, c[1] - s[1] / 2.0, c[2] - s[2] / 2.0], [c[0] + s[0] / 2.0, c[1] + s[1] / 2.0, c[2] + s[2] / 2.0]]
}
fn inflate(b: Box3, x: f64, y: f64, z: f64) -> Box3 {
    [[b[0][0] - x, b[0][1] - y, b[0][2] - z], [b[1][0] + x, b[1][1] + y, b[1][2] + z]]
}
fn contains(b: &Box3, p: [f64; 3]) -> bool {
    (0..3).all(|i| p[i] >= b[0][i] && p[i] < b[1][i])
}
/// A box from block-pixel bounds (`Block.box`) at `pos`.
fn px(pos: [i32; 3], a: [f64; 3], b: [f64; 3]) -> Box3 {
    let o = pos.map(f64::from);
    [[o[0] + a[0] / 16.0, o[1] + a[1] / 16.0, o[2] + a[2] / 16.0], [o[0] + b[0] / 16.0, o[1] + b[1] / 16.0, o[2] + b[2] / 16.0]]
}
fn dir(name: &str) -> [f64; 3] {
    match name {
        "north" => [0.0, 0.0, -1.0],
        "south" => [0.0, 0.0, 1.0],
        "west" => [-1.0, 0.0, 0.0],
        "east" => [1.0, 0.0, 0.0],
        "up" => [0.0, 1.0, 0.0],
        _ => [0.0, -1.0, 0.0],
    }
}
fn add(a: [f64; 3], d: [f64; 3], k: f64) -> [f64; 3] {
    [a[0] + d[0] * k, a[1] + d[1] * k, a[2] + d[2] * k]
}
/// `Direction.getClockWise` (seen from above).
fn cw(d: &str) -> &'static str {
    match d {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}
fn ccw(d: &str) -> &'static str {
    cw(cw(cw(d)))
}
/// The shape of a closed door or open trapdoor against side `d` (`DoorBlock` / `TrapDoorBlock` AABBs).
fn side_slab(pos: [i32; 3], d: &str) -> Box3 {
    match d {
        "north" => px(pos, [0.0, 0.0, 13.0], [16.0, 16.0, 16.0]),
        "south" => px(pos, [0.0, 0.0, 0.0], [16.0, 16.0, 3.0]),
        "west" => px(pos, [13.0, 0.0, 0.0], [16.0, 16.0, 16.0]),
        _ => px(pos, [0.0, 0.0, 0.0], [3.0, 16.0, 16.0]),
    }
}

/// `AbstractDragImmersive`'s per-block info: its hitboxes, the box a drag starts from, and the
/// boxes that keep a drag going but never count as its ends (`AutoDragSettings.nonInteractables`).
struct Drag {
    kind: DragKind,
    boxes: Vec<Box3>,
    start: i8,
    non_interactable: Option<i8>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DragKind {
    Lever,
    Repeater,
    Door,
    Trapdoor,
}

/// `AbstractDragImmersive.trackedObjects`' `grabbedBox`: per block, the box each hand was last in.
#[derive(Default)]
pub(super) struct ImmersiveState {
    grabbed: Vec<([i32; 3], [i8; 2])>,
    /// Each hand (main, off) on a container or a slot this tick: its trigger is ours.
    pub(super) touch: [bool; 2],
    last_trigger: [bool; 2],
    /// The triggers before this tick (`last_trigger` holds this tick's once the containers ran).
    prev_trigger: [bool; 2],
    /// Last tick's hand positions, for their speed (`VRUtil.changeForVelocity`).
    last_hand: Option<[[f64; 3]; 2]>,
    /// The hands two ticks ago (`VRPoseHistory.netMovement(hand, 2)`).
    hand_2ago: Option<[[f64; 3]; 2]>,
    /// `PetTicker`'s cooldown per hand (`setCooldown`), ticks.
    pet_cool: [u8; 2],
    /// `ThrowTicker.holdTime`.
    throw_hold: u32,
    /// Ticks until the next reel (one flick, one reel).
    reel_cooldown: u32,
    /// `RangedGrabTickerClient.selected`: the dropped item the main hand points at.
    grab: Option<u32>,
    /// `WrittenBookImmersive`: the held book's open page.
    book_page: usize,
    /// What each hand touched last tick (`vr_world_hand_tick`): one use per touch.
    world_touch: [Option<(u8, [i32; 3])>; 2],
    /// `CampfireTicker.CookInfo`: ticks each hand has held food over a lit campfire.
    cook: [u32; 2],
    ticks: u32,
    /// Each hand at the bag's spot last tick (for opening without the trigger).
    bag_reach: [bool; 2],
}

/// What a hand can touch for `vr_world_hand_tick`, by kind.
const T_ARMOR: u8 = 0;
const T_BUTTON: u8 = 1;
const T_CAULDRON: u8 = 2;
const T_FLUID: u8 = 3;
const T_VAULT: u8 = 4;
const T_FEED: u8 = 5;
const T_CAMPFIRE: u8 = 6;

/// `ArmorTicker`: the armor slot an item goes in (0 head .. 3 feet) and where on the body.
/// Vivecraft's `VRBodyPartData.getRoll`: the controller's turn about its aim, radians, 0 upright.
fn hand_roll(data: &VrData, c: usize) -> f64 {
    let d = data.controller_dir(c);
    let up = data.controller_vector(c, glam::Vec3::Y);
    let (d, up) = ([d.x as f64, d.y as f64, d.z as f64], [up.x as f64, up.y as f64, up.z as f64]);
    // Right of the aim, and the aim's own up with no roll.
    let right = [-d[2], 0.0, d[0]];
    let l = (right[0] * right[0] + right[2] * right[2]).sqrt();
    if l < 1e-6 {
        return 0.0;
    }
    let right = [right[0] / l, 0.0, right[2] / l];
    let flat = [right[1] * d[2] - right[2] * d[1], right[2] * d[0] - right[0] * d[2], right[0] * d[1] - right[1] * d[0]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    dot(up, right).atan2(dot(up, flat))
}

/// `ButtonBlock`'s unpressed shape in its block (`face`, `facing`), in blocks.
fn button_shape(face: &str, facing: &str) -> Box3 {
    let p = |a: [f64; 3], b: [f64; 3]| [a.map(|v| v / 16.0), b.map(|v| v / 16.0)];
    let ns = matches!(facing, "north" | "south");
    match face {
        "floor" if ns => p([5.0, 0.0, 6.0], [11.0, 2.0, 10.0]),
        "floor" => p([6.0, 0.0, 5.0], [10.0, 2.0, 11.0]),
        "ceiling" if ns => p([5.0, 14.0, 6.0], [11.0, 16.0, 10.0]),
        "ceiling" => p([6.0, 14.0, 5.0], [10.0, 16.0, 11.0]),
        _ => match facing {
            "north" => p([5.0, 6.0, 14.0], [11.0, 10.0, 16.0]),
            "south" => p([5.0, 6.0, 0.0], [11.0, 10.0, 2.0]),
            "west" => p([14.0, 6.0, 5.0], [16.0, 10.0, 11.0]),
            _ => p([0.0, 6.0, 5.0], [2.0, 10.0, 11.0]),
        },
    }
}

fn armor_slot(item: &str) -> Option<usize> {
    let n = item.trim_start_matches("minecraft:");
    // `getEquipmentSlotForItem`: heads and the carved pumpkin are worn too.
    Some(if n.ends_with("_helmet") || n.ends_with("_head") || n.ends_with("_skull") || n == "carved_pumpkin" {
        0
    } else if n.ends_with("_chestplate") || n == "elytra" {
        1
    } else if n.ends_with("_leggings") {
        2
    } else if n.ends_with("_boots") {
        3
    } else {
        return None;
    })
}

/// ImmersiveMC's server channel (`NetworkPacket.ID`): an int packet id (`NetworkChannel`
/// registration order, `ImmersiveMC.java`), then the packet.
pub(crate) const IMC_CHANNEL: &str = "immersivemc:network2";
const IMC_GRAB: i32 = 3;
const IMC_CONFIG: i32 = 4;
const IMC_THROW: i32 = 7;

/// What a server with ImmersiveMC said in its `ConfigSyncPacket`; None: no ImmersiveMC there.
#[derive(Clone, Copy, Default)]
struct ImcServer {
    throw: bool,
    grab: bool,
}
static IMC: std::sync::Mutex<Option<ImcServer>> = std::sync::Mutex::new(None);

fn imc() -> Option<ImcServer> {
    *IMC.lock().unwrap_or_else(|e| e.into_inner())
}

/// Joining or respawning on a server: until it says so, it has no ImmersiveMC.
pub(crate) fn vr_imc_reset() {
    *IMC.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// `RegistryFriendlyByteBuf.writeUtf`: a varint length, then UTF-8.
fn put_utf(b: &mut Vec<u8>, s: &str) {
    let mut n = s.len() as u32;
    loop {
        let byte = (n & 0x7F) as u8;
        n >>= 7;
        b.push(if n == 0 { byte } else { byte | 0x80 });
        if n == 0 {
            break;
        }
    }
    b.extend_from_slice(s.as_bytes());
}

/// `ConfigSyncPacket.decode` of the server's config: (fieldsHash, its JSON).
fn read_config(data: &[u8]) -> Option<(i32, String)> {
    let hash = i32::from_be_bytes(data.get(1..5)?.try_into().ok()?);
    let (mut len, mut shift, mut i) = (0usize, 0, 5);
    loop {
        let b = *data.get(i)?;
        len |= ((b & 0x7F) as usize) << shift;
        i += 1;
        if b & 0x80 == 0 {
            break;
        }
        shift += 7;
        if shift > 28 {
            return None;
        }
    }
    let json = std::str::from_utf8(data.get(i..i + len)?).ok()?;
    Some((hash, json.to_owned()))
}

/// The client's answer (`ConfigSyncPacket` C2S): a client config with the server's own field
/// hash and values (the client-only fields keep their defaults), and no handler ids.
fn config_reply(hash: i32, json: &str) -> Vec<u8> {
    let mut b = IMC_CONFIG.to_be_bytes().to_vec();
    b.push(1);
    b.extend_from_slice(&hash.to_be_bytes());
    put_utf(&mut b, json);
    b.extend_from_slice(&0i32.to_be_bytes());
    b
}

/// Items `ThrowTicker` throws with a swing.
fn throwable(item: &str) -> bool {
    matches!(
        item.trim_start_matches("minecraft:"),
        // `Util.isThrowableItem`; `EggItem` is the three eggs.
        "experience_bottle" | "egg" | "blue_egg" | "brown_egg" | "ender_pearl" | "splash_potion" | "lingering_potion" | "snowball" | "trident" | "fishing_rod"
    )
}

/// Plain text in lines of about `width` characters, at spaces and new lines.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for w in para.split(' ') {
            if line.len() + w.len() > width && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(w);
        }
        lines.push(line);
    }
    lines
}

/// The slab test: where along `d` (unit) from `o` the ray enters `b`, within `len`.
fn ray_box(o: [f64; 3], d: [f64; 3], len: f64, b: &Box3) -> Option<f64> {
    let (mut t0, mut t1) = (0.0f64, len);
    for i in 0..3 {
        if d[i].abs() < 1e-9 {
            if o[i] < b[0][i] || o[i] > b[1][i] {
                return None;
            }
            continue;
        }
        let (a, c) = ((b[0][i] - o[i]) / d[i], (b[1][i] - o[i]) / d[i]);
        t0 = t0.max(a.min(c));
        t1 = t1.min(a.max(c));
    }
    (t0 <= t1).then_some(t0)
}

#[derive(Clone, Copy)]
struct Open {
    pos: [i32; 3],
    kind: Container,
    /// `ChestInfo.rowNum`: which nine of a chest's slots are on top.
    page: usize,
    /// Ticks since the use: a server's menu takes a moment to come.
    age: u32,
    /// The beacon's chosen powers (`BeaconScreen`'s primary and secondary).
    sel: [Option<usize>; 2],
    /// The bag's place and facing (`ImmersiveBag`: where it was opened, in front of the player).
    anchor: [f64; 3],
    fwd: [f64; 3],
}

impl Open {
    fn new(pos: [i32; 3], kind: Container) -> Self {
        Open { pos, kind, page: 0, age: 0, sel: [None; 2], anchor: [0.0; 3], fwd: [0.0; 3] }
    }
}

/// The container immersives (`ImmersiveChest`, `ImmersiveBarrel`, `ImmersiveShulker`,
/// `ImmersiveHopper`, `ImmersiveFurnace`, `ImmersiveCrafting`, `ImmersiveBrewing` in
/// `client/immersive/Immersives.java` and their `common/immersive/handler` handlers).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Container {
    /// Chests, ender chests, barrels, shulker boxes, hoppers.
    Chest,
    Furnace,
    Crafting,
    Brewing,
    /// `Immersives.immersiveAnvil`: two inputs and the result along the anvil.
    Anvil,
    /// `immersiveSmithingTable`: template, base, addition, the result above.
    Smithing,
    /// `immersiveGrindstone`: two inputs, the result above.
    Grindstone,
    /// `immersiveETable`: the item and lapis, the three enchantments floating above.
    Enchanting,
    /// `ImmersiveBeacon`: the payment on top, the powers around it, then confirm.
    Beacon,
    /// `ImmersiveLectern`: the open book's page above the lectern, turned by hand.
    Lectern,
    /// `ImmersiveBag`: the player's own inventory and 2x2 crafting, opened behind the back.
    Bag,
}

/// The container immersive of a block, if its switch is on.
pub(super) fn vr_container_kind(name: &str) -> Option<Container> {
    let n = name.trim_start_matches("minecraft:");
    let (kind, im) = match n {
        "chest" | "trapped_chest" | "ender_chest" => (Container::Chest, Im::Chest),
        "barrel" => (Container::Chest, Im::Barrel),
        "hopper" => (Container::Chest, Im::Hopper),
        _ if n.ends_with("shulker_box") => (Container::Chest, Im::Shulker),
        "furnace" | "smoker" | "blast_furnace" => (Container::Furnace, Im::Furnace),
        "crafting_table" => (Container::Crafting, Im::Crafting),
        "brewing_stand" => (Container::Brewing, Im::Brewing),
        "anvil" | "chipped_anvil" | "damaged_anvil" => (Container::Anvil, Im::Anvil),
        "smithing_table" => (Container::Smithing, Im::SmithingTable),
        "grindstone" => (Container::Grindstone, Im::Grindstone),
        "enchanting_table" => (Container::Enchanting, Im::EnchantingTable),
        "beacon" => (Container::Beacon, Im::Beacon),
        "lectern" => (Container::Lectern, Im::Lectern),
        _ => return None,
    };
    im_on(im).then_some(kind)
}

/// The container a hand (or, without VR, the mouse) opened, its screen hidden
/// (`AbstractBlockBasedImmersive`'s tracked info).
static OPEN: std::sync::Mutex<Option<Open>> = std::sync::Mutex::new(None);

/// A server's lectern menu a hand opened: its block, pages (plain) and page; its screen stays shut.
static HIDDEN_LECTERN: std::sync::Mutex<Option<((i32, i32, i32), Vec<horizon_client::text::Text>, usize)>> = std::sync::Mutex::new(None);

fn hidden_lectern() -> std::sync::MutexGuard<'static, Option<((i32, i32, i32), Vec<horizon_client::text::Text>, usize)>> {
    HIDDEN_LECTERN.lock().unwrap_or_else(|e| e.into_inner())
}
/// `remote_open_lectern`'s first word: true takes the menu without its screen.
pub(crate) fn vr_lectern_hide(key: (i32, i32, i32)) -> bool {
    if !vr_hide_menu() {
        return false;
    }
    *hidden_lectern() = Some((key, Vec::new(), 0));
    true
}
pub(crate) fn vr_lectern_pages(pages: Vec<horizon_client::text::Text>) -> bool {
    let mut h = hidden_lectern();
    let Some(h) = h.as_mut() else { return false };
    h.1 = pages;
    h.2 = h.2.min(h.1.len().saturating_sub(1));
    true
}
pub(crate) fn vr_lectern_page(value: i32) -> bool {
    let mut h = hidden_lectern();
    let Some(h) = h.as_mut() else { return false };
    h.2 = (value.max(0) as usize).min(h.1.len().saturating_sub(1));
    true
}
pub(crate) fn vr_lectern_closed() -> bool {
    hidden_lectern().take().is_some()
}

/// The lectern's page turn under way: when it started and whether to the next pages.
static TURN: std::sync::Mutex<Option<(std::time::Instant, bool)>> = std::sync::Mutex::new(None);

/// `CommonBookData.pageTurnerHandIndex`, the way (`RIGHT_TO_LEFT` is to the next pages) and
/// how far the hand has taken the page, 0..1.
static HAND_TURN: std::sync::Mutex<Option<(usize, bool, f32)>> = std::sync::Mutex::new(None);

/// `CommonBookData`'s sizes (`scaleSize` 1).
const PAGE_W: f64 = 0.3;
const PAGE_HALF_H: f64 = 0.25;
const TEXT_UP: f64 = 0.1875 / 2.0;
const TEXT_PX: f64 = 0.0025;

/// The turn's progress 0..1 (0.05 a tick, `CommonBookData.tick`) and its way, while it runs.
fn lectern_turn() -> Option<(f32, bool)> {
    let mut t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let Some((at, next)) = *t else {
        // A hand holding the page part way (`leftPageTurn` / `rightPageTurn`).
        return HAND_TURN.lock().unwrap_or_else(|e| e.into_inner()).map(|(_, next, p)| (p, next));
    };
    let p = at.elapsed().as_secs_f32();
    if p >= 1.0 {
        *t = None;
        return None;
    }
    Some((p, next))
}

/// `LecternData.getLecternPosRot` and `CommonBookData`'s left / right / away vectors.
struct BookFrame {
    pos: [f64; 3],
    yaw: f32,
    pitch: f32,
    left: [f64; 3],
    right: [f64; 3],
    away: [f64; 3],
    up: [f64; 3],
}

/// A character's width in font pixels as `Font.width` counts it (bold one more).
fn glyph_width(font: &horizon_client::font::Font, c: char, style: &horizon_client::text::Style) -> f32 {
    let g = font.glyph_styled(c, style);
    g.advance + if style.is_bold() { g.offset } else { 0.0 }
}

/// `Font.split(text, width)`: lines of styled runs, broken at the last space that fits (or
/// mid-word when none does) and at line breaks.
fn split_styled(font: &horizon_client::font::Font, text: &horizon_client::text::Text, width: f32) -> Vec<Vec<(String, horizon_client::text::Style)>> {
    let chars: Vec<(char, horizon_client::text::Style)> =
        text.clone().into_spans().into_iter().flat_map(|s| s.text.chars().map(|c| (c, s.style.clone())).collect::<Vec<_>>()).collect();
    let mut lines: Vec<Vec<(char, horizon_client::text::Style)>> = vec![Vec::new()];
    let mut w = 0.0;
    for (c, st) in chars {
        if c == '\n' {
            lines.push(Vec::new());
            w = 0.0;
            continue;
        }
        let cw = glyph_width(font, c, &st);
        if w + cw > width && !lines.last().is_some_and(|l| l.is_empty()) {
            let cur = lines.last_mut().expect("a line");
            // Break after the last space, carrying the word over.
            let carry = match cur.iter().rposition(|(ch, _)| *ch == ' ') {
                Some(sp) if c != ' ' => cur.split_off(sp + 1),
                _ => Vec::new(),
            };
            w = carry.iter().map(|(ch, s)| glyph_width(font, *ch, s)).sum();
            lines.push(carry);
            if c == ' ' {
                continue;
            }
        }
        w += cw;
        lines.last_mut().expect("a line").push((c, st));
    }
    // Consecutive characters of one style as one run.
    lines
        .into_iter()
        .map(|l| {
            let mut runs: Vec<(String, horizon_client::text::Style)> = Vec::new();
            for (c, st) in l {
                match runs.last_mut() {
                    Some((t, s)) if *s == st => t.push(c),
                    _ => runs.push((c.to_string(), st)),
                }
            }
            runs
        })
        .collect()
}

/// Blocks a hand opens by their lid: chests (`ImmersiveChest`) and barrels.
fn lid_block(name: &str) -> bool {
    match name.trim_start_matches("minecraft:") {
        // `rightClickChestInteractions`: chests open on a use instead.
        "chest" | "trapped_chest" | "ender_chest" => !im_settings().right_click_chest,
        "barrel" => true,
        _ => false,
    }
}

/// The hands' places last tick and each hand's grinding run (`GrindHand`: ticks in a row).
static LAST_HANDS: std::sync::Mutex<Option<[[f64; 3]; 2]>> = std::sync::Mutex::new(None);
static GRIND: std::sync::Mutex<[(u32, u32); 2]> = std::sync::Mutex::new([(0, 0); 2]);
/// `HeldImageImmersive` for the beacon: the hand holding a power's picture and which.
static BEACON_HELD: std::sync::Mutex<Option<(usize, usize)>> = std::sync::Mutex::new(None);

/// `ImmersiveBeacon.useGrabBeacon`: in VR with `useGrabBeaconInVR`.
fn grab_beacon() -> bool {
    im_settings().grab_beacon && vr_player().as_ref().is_some_and(|vr| vr.pre.is_some())
}
/// The chest lid a hand holds: the hand, the chest and the lid's openness.
static LID_HOLD: std::sync::Mutex<Option<(usize, [i32; 3], f32)>> = std::sync::Mutex::new(None);
/// A ground item's hand, waiting for the grindstone's result (a server's comes a tick later).
static GRIND_TAKE: std::sync::Mutex<Option<(usize, std::time::Instant)>> = std::sync::Mutex::new(None);

/// `ImmersiveBag`'s frame on the bag hand: where the model sits, its top centre, and the
/// hand's look, down and right (scaled 0.25, mirrored for a right-hand bag).
struct BagFrame {
    render: [f64; 3],
    top: [f64; 3],
    look: [f64; 3],
    down: [f64; 3],
    right: [f64; 3],
}

fn lectern_frame(pos: [i32; 3], facing: [f64; 3]) -> BookFrame {
    let at = add([pos[0] as f64 + 0.5, pos[1] as f64 + 1.0, pos[2] as f64 + 0.5], facing, 0.1);
    // `lecternDir.getOpposite().toYRot()`.
    let yaw = facing[0].atan2(-facing[2]) as f32;
    let pitch = std::f32::consts::FRAC_PI_8;
    let rot = glam::Mat3::from_rotation_y(-yaw) * glam::Mat3::from_rotation_x(-pitch);
    let v = |x: glam::Vec3| [f64::from(x.x), f64::from(x.y), f64::from(x.z)];
    let side = |deg: f32| v(rot * glam::Mat3::from_rotation_y(-deg.to_radians()) * glam::Vec3::Z);
    // `getDir` of `getLookAngle(-pi/8, -yaw)`.
    let up = [f64::from((-yaw).sin() * pitch.cos()), f64::from(pitch.sin()), f64::from((-yaw).cos() * pitch.cos())];
    BookFrame { pos: at, yaw, pitch, left: side(270.0), right: side(90.0), away: v(rot * glam::Vec3::Y), up }
}

fn open_now() -> Option<Open> {
    *OPEN.lock().unwrap_or_else(|e| e.into_inner())
}
fn set_open(o: Option<Open>) {
    *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = o;
}
fn take_open() -> Option<Open> {
    OPEN.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Our own use on a container (the open), which the use hook lets through.
static OWN_USE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Set just before a hand's use opens a container: its menu comes without its screen.
/// `ClientConstants.defaultCooldownTicks` (8 ticks): a use the hook took holds off the next
/// (held use repeats every 4 ticks), so one click does one thing.
static COOLDOWN_UNTIL: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
static HIDE_UNTIL: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// `set_screen`'s question: is the container screen coming one a hand opened?
pub(crate) fn vr_hide_menu() -> bool {
    let g = HIDE_UNTIL.lock().unwrap_or_else(|e| e.into_inner());
    // Not taken: a server's open comes as more than one `set_screen` (seen in single player).
    g.is_some_and(|t| std::time::Instant::now() < t)
}

// `ClientConstants.itemScaleSize*`: an item's drawn size, in blocks.
const CRAFTING: f32 = 3.0 / 16.0;
const CHEST: f32 = 0.25;
const BARREL: f32 = 0.2;
const SHULKER: f32 = 0.15;
const HOPPER: f32 = 0.15;
const FURNACE: f32 = 0.5;
const BREWING: f32 = 1.0 / 3.0;
const ANVIL: f32 = 0.3333;
const GRINDSTONE: f32 = 0.25;
const ETABLE: f32 = 0.42;
const BEACON: f32 = 0.42;
const BAG: f32 = 0.2;
/// `ClientConstants.sizeScaleForHover`.
const HOVER: f32 = 1.25;

/// How a slot's item is drawn (`ImmersiveRenderHelpersImpl.renderItem`'s `facing` / `upDown`).
#[derive(Clone, Copy)]
enum Look {
    /// Lying on its face (`upDown` UP), its top toward the direction (FIXED).
    Flat([f64; 3]),
    /// Face down under a block's bottom (`upDown` DOWN), its top toward the direction.
    FlatDown([f64; 3]),
    /// Standing, its front toward the direction (FIXED).
    Upright([f64; 3]),
    /// Standing and spinning (`itemSpins`).
    Spin,
    /// Turned to the viewer (`facing` null, GROUND).
    Face,
}

/// One slot of an open immersive: its game slot, hitbox centre and size, drawn size and look;
/// `input` slots show the item guide when empty.
#[derive(Clone, Copy)]
struct Slot {
    id: usize,
    at: [f64; 3],
    hit: f64,
    size: f32,
    look: Look,
    input: bool,
}

/// `Direction.getCounterClockWise` / `getClockWise` of a horizontal unit vector.
fn ccw_v(d: [f64; 3]) -> [f64; 3] {
    [d[2], 0.0, -d[0]]
}
fn cw_v(d: [f64; 3]) -> [f64; 3] {
    [-d[2], 0.0, d[0]]
}

impl Game<'_> {
    /// The drag immersive at `pos`, if its block has one.
    fn vr_drag_at(&self, pos: [i32; 3]) -> Option<Drag> {
        let name = self.vr_block_name(pos);
        let prop = |k: &str| self.vr_block_property(pos, k).unwrap_or_default();
        let center = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
        if name == "minecraft:lever" && im_on(Im::Lever) {
            // `ImmersiveLever.buildInfo`.
            let facing = prop("facing");
            let (base, on) = match prop("face").as_str() {
                "wall" => (dir(&facing).map(|v| -v), dir("down")),
                "ceiling" => (dir("up"), dir(&facing)),
                _ => (dir("down"), dir(&facing)),
            };
            let c = add(center, base, 0.25);
            return Some(Drag {
                kind: DragKind::Lever,
                boxes: vec![of_size(add(c, on, -0.25), [0.5; 3]), of_size(add(c, on, 0.25), [0.5; 3])],
                start: if prop("powered") == "true" { 1 } else { 0 },
                non_interactable: None,
            });
        }
        if name == "minecraft:repeater" && im_on(Im::Repeater) {
            // `ImmersiveRepeater.makeHitboxes`: four boxes along the torch's track.
            let forward = dir(&prop("facing")).map(|v| -v);
            let c = [center[0], pos[1] as f64 + 1.0 - 0.675, center[2]];
            let boxes = [1.0, -1.0, -3.0, -5.0]
                .map(|k| inflate(of_size(add(c, forward, k / 16.0), [1.0 / 7.0; 3]), 0.0, 0.2, 0.0))
                .to_vec();
            let delay: i8 = prop("delay").parse().unwrap_or(1);
            return Some(Drag { kind: DragKind::Repeater, boxes, start: delay - 1, non_interactable: None });
        }
        if name.ends_with("_door") && name != "minecraft:iron_door" && im_on(Im::Door) {
            // `ImmersiveDoor.makeHitboxes`: from the door's shape out into the rest of its block.
            let facing = prop("facing");
            let side = match (prop("open") == "true", prop("hinge") == "right") {
                (false, _) => facing.clone(),
                (true, true) => ccw(&facing).to_string(),
                (true, false) => cw(&facing).to_string(),
            };
            let shape = side_slab(pos, &side);
            let block = inflate(px(pos, [0.0; 3], [16.0; 3]), 0.0001, 0.0001, 0.0001);
            return Some(Drag {
                kind: DragKind::Door,
                boxes: vec![inflate(shape, 0.1, 0.1, 0.1), block],
                start: 0,
                non_interactable: None,
            });
        }
        // `BlockTags.WOODEN_TRAPDOORS`: not iron or copper.
        if name.ends_with("_trapdoor") && name != "minecraft:iron_trapdoor" && !name.contains("copper") && im_on(Im::Trapdoor) {
            // `ImmersiveTrapdoor.makeHitboxes`: from its shape to where it would swing to.
            let facing = prop("facing");
            let top = prop("half") == "top";
            let open = prop("open") == "true";
            let shape = match (open, top) {
                (true, _) => side_slab(pos, &facing),
                (false, true) => px(pos, [0.0, 13.0, 0.0], [16.0, 16.0, 16.0]),
                (false, false) => px(pos, [0.0; 3], [16.0, 3.0, 16.0]),
            };
            let bottom = [center[0], pos[1] as f64, center[2]];
            let end = if open {
                of_size(add(bottom, [0.0, 1.0, 0.0], if top { 13.0 / 16.0 } else { 3.0 / 16.0 }), [1.0, 6.0 / 16.0, 1.0])
            } else {
                let wall = dir(&facing).map(|v| -v);
                let x = if wall[0] != 0.0 { 6.0 / 16.0 } else { 1.0 };
                let z = if x == 1.0 { 6.0 / 16.0 } else { 1.0 };
                of_size(add(add(bottom, wall, 5.0 / 16.0), [0.0, 1.0, 0.0], 0.5), [x, 1.0, z])
            };
            let e = 0.0001;
            return Some(Drag {
                kind: DragKind::Trapdoor,
                boxes: vec![
                    inflate(shape, e, e, e),
                    inflate(end, e, e, e),
                    inflate(px(pos, [0.0; 3], [16.0; 3]), 0.001, 0.001, 0.001),
                ],
                start: 0,
                non_interactable: Some(2),
            });
        }
        None
    }

    /// One tick of every immersive (ImmersiveMC's `Immersives` list, ticked by `ClientLogic`).
    pub(super) fn vr_immersive_tick(&mut self, data: VrData) -> horizon_client::Result<()> {
        let on = im_active() && self.screen == super::Screen::Playing && !self.spectator();
        if !on {
            let open = vr_player().as_mut().and_then(|vr| {
                vr.immersive.grabbed.clear();
                vr.immersive.touch = [false; 2];
                take_open()
            });
            let open = open.or_else(take_open);
            // Off, or a screen came over it: a hidden container closes (not one now on screen).
            if open.is_some() && self.screen == super::Screen::Playing && self.container.is_some() {
                self.close_container();
            }
            return Ok(());
        }
        self.vr_drag_tick(data)?;
        self.vr_container_tick(data)?;
        self.vr_hand_items_tick(data)
    }

    /// ImmersiveMC's hand tickers and item immersives: `ThrowTicker` (hold the trigger, swing,
    /// let go), `FishingReelTicker` (flick the rod up to reel in), `RangedGrabTickerClient`
    /// (point at a dropped item, hold the trigger and flick up: it comes to the hand) and
    /// `WrittenBookImmersive` (a held book's page above it; the other hand's trigger at its
    /// left or right turns it).
    fn vr_hand_items_tick(&mut self, data: VrData) -> horizon_client::Result<()> {
        // A server with ImmersiveMC runs these itself from the hand poses Vivecraft's channel sends.
        if !(self.remote.is_some() && imc().is_some()) {
            self.vr_world_hand_tick(&data)?;
        }
        let hands = [data.controller_pos(0), data.controller_pos(1)];
        let pad = horizon_vr::pad();
        let now = pad.map_or([false; 2], |p| [p.triggers[1] > 0.5, p.triggers[0] > 0.5]);
        let (net2, vel, mut hold, mut reel, pressed) = {
            let mut g = vr_player();
            let Some(vr) = g.as_mut() else { return Ok(()) };
            let s = &mut vr.immersive;
            let last = s.last_hand.replace(hands).unwrap_or(hands);
            let two = s.hand_2ago.replace(last).unwrap_or(last);
            let vel = [0, 1].map(|c| [hands[c][0] - last[c][0], hands[c][1] - last[c][1], hands[c][2] - last[c][2]]);
            s.reel_cooldown = s.reel_cooldown.saturating_sub(1);
            let net = [0, 1].map(|c| [hands[c][0] - two[c][0], hands[c][1] - two[c][1], hands[c][2] - two[c][2]]);
            (net, vel, s.throw_hold, s.reel_cooldown, s.prev_trigger)
        };
        let speed2 = |v: [f64; 3]| v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
        let main = self.held().map(|s| s.item.to_string()).unwrap_or_default();
        let mut take_main = false;
        // `FishingReelTicker`: 0.175 a tick squared, upward.
        if im_on(Im::Throw) && self.main_hand_rod() && self.hook.is_some() && reel == 0 && vel[0][1] > 0.0 && speed2(vel[0]) >= 0.175 {
            self.vr_use_in_air()?;
            reel = 10;
            rumble(0, 250);
        }
        // `ThrowTicker`: the use waits for the swing; the throw is the hand's net movement over
        // two ticks, and a trident goes where the hand points.
        if throwable(&main) && im_on(Im::Throw) {
            if now[0] {
                hold += 1;
                take_main = true;
            } else {
                let net = net2[0];
                let l = speed2(net).sqrt();
                let aim = data.controller_dir(0);
                let dir = if main.ends_with("trident") { [aim.x as f64, aim.y as f64, aim.z as f64] } else { net.map(|v| v / l) };
                if hold > 4 && l > 0.0 && self.remote.is_some() && imc().is_some_and(|s| s.throw) {
                    // `ThrowPacket`: the server throws.
                    let mut b = IMC_THROW.to_be_bytes().to_vec();
                    for v in net.into_iter().chain(dir) {
                        b.extend_from_slice(&v.to_be_bytes());
                    }
                    self.vr_imc_send(b);
                    rumble(0, 250);
                } else if hold > 4 && l > 0.0 {
                    let before = self.creatures.projectiles.iter().map(|q| q.id).max().unwrap_or(0);
                    self.vr_use_in_air()?;
                    self.vr_throw_speed(before, net, dir);
                    rumble(0, 250);
                }
                hold = 0;
            }
        } else {
            hold = 0;
        }
        // `RangedGrabTickerClient`: in this process's world only (a server's items need
        // ImmersiveMC's GrabItemPacket).
        let mut grab = None;
        let server_grab = self.remote.is_some() && imc().is_some_and(|s| s.grab);
        // `rangedGrabRange`: blocks, or -1 for the reach.
        let range = match im_settings().ranged_grab_range {
            -1 => 4.5,
            r => f64::from(r),
        };
        // `ImmersiveMC.RANGED_GRAB_KEY`: grabs at once, no flick.
        let key = horizon_client::keybinds::key_code(&im_settings().grab_key).is_some_and(|k| self.physical_keys.contains(&k));
        if im_on(Im::RangedGrab) && (self.remote.is_none() || server_grab) {
            let o = hands[0];
            let d = data.controller_dir(0);
            let d = [d.x as f64, d.y as f64, d.z as f64];
            let r = 0.125 + 1.0 / 3.0;
            grab = self
                .dropped
                .iter()
                .filter_map(|it| {
                    let q = it.position;
                    let b = [[q.x - r, q.y - r + 0.125, q.z - r], [q.x + r, q.y + r + 0.125, q.z + r]];
                    ray_box(o, d, range, &b).map(|t| (t, it.id))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|x| x.1);
            if let Some(id) = grab
                && (key || now[0] && vel[0][1] > 0.1)
                && server_grab
            {
                // `GrabItemPacket`: the server pulls it to the hand.
                let mut b = IMC_GRAB.to_be_bytes().to_vec();
                b.extend_from_slice(&(id as i32).to_be_bytes());
                self.vr_imc_send(b);
                rumble(0, 250);
                grab = None;
            } else if let Some(id) = grab
                && (key || now[0] && vel[0][1] > 0.1)
                && let Some(it) = self.dropped.iter_mut().find(|it| it.id == id)
            {
                let h = hands[0];
                it.position = horizon_core::geometry::Vec3::new(h[0], h[1] - 0.2, h[2]);
                it.previous = it.position;
                it.velocity = horizon_core::geometry::Vec3::ZERO;
                rumble(0, 250);
                grab = None;
            }
        }
        // `WrittenBookImmersive`: pages turn with the other hand's trigger.
        let book_hand = (0..2).find(|&c| self.vr_book_in(c).is_some()).filter(|_| im_on(Im::WrittenBook));
        let mut turn = 0i32;
        if let Some(bh) = book_hand {
            let other = 1 - bh;
            let (anchor, right) = self.vr_book_frame(&data, bh);
            for (k, side) in [(-1, -0.2), (1, 0.2)] {
                let p = add(anchor, right, side);
                if contains(&of_size(p, [0.2; 3]), hands[other]) {
                    take_main |= other == 0;
                    if now[other] && !pressed[other] {
                        turn = k;
                    }
                }
            }
        }
        // `RangedGrabTickerClient`: a dust particle over the item pointed at, in the
        // ranged grab colour, its alpha the dust's scale.
        if let Some(it) = grab.and_then(|id| self.dropped.iter().find(|it| it.id == id)) {
            let c = im_settings().guide_colors(self.started.elapsed().as_millis() as u64).2;
            let rgb = [16, 8, 0].map(|sh| (c >> sh & 0xFF) as f32 / 255.0);
            let dust = horizon_client::particles::ParticleOptions::dust(rgb, (c >> 24) as f32 / 255.0);
            let p = [it.position.x, it.position.y + 0.2, it.position.z];
            self.add_particle(&dust, p, [0.01, 0.01, 0.01]);
        }
        if let Some(vr) = vr_player().as_mut() {
            let s = &mut vr.immersive;
            s.throw_hold = hold;
            s.reel_cooldown = reel;
            s.grab = grab;
            s.touch[0] |= take_main;
            if book_hand.is_none() {
                s.book_page = 0;
            } else if turn != 0 {
                s.book_page = (s.book_page as i32 + turn).max(0) as usize;
            }
        }
        Ok(())
    }

    /// A payload on ImmersiveMC's channel. Only the config handshake comes to a client that
    /// isn't tracking anything (`ServerSubscriber.onPlayerJoin`); it's answered as
    /// `ConfigSyncPacket.handle` does.
    pub(crate) fn vr_imc_receive(&mut self, data: &[u8]) {
        let Some(id) = data.get(..4).map(|b| i32::from_be_bytes(b.try_into().unwrap_or_default())) else { return };
        if id != IMC_CONFIG {
            return;
        }
        let Some((hash, json)) = read_config(&data[4..]) else { return };
        let v: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
        let on = |k: &str| v.get(k).and_then(serde_json::Value::as_bool).unwrap_or(false);
        *IMC.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(ImcServer { throw: on("useThrowingImmersive"), grab: on("useRangedGrabImmersive") });
        log::info!("Horizon VR: the server has ImmersiveMC");
        self.vr_imc_send(config_reply(hash, &json));
    }

    fn vr_imc_send(&self, data: Vec<u8>) {
        use horizon_protocol::packets::{configuration::CustomPayload, play::Serverbound as S};
        self.send(S::CustomPayload(CustomPayload { channel: IMC_CHANNEL.into(), data }));
    }

    /// `ThrowRedirect.shootFromRotation` with `getVelocityMod`: the throw goes along the swing,
    /// as fast as it was (vanilla's 1.5 at a 0.175-a-tick swing, slower below). Only in this
    /// process's world: a server's throws need ImmersiveMC's `ThrowPacket`.
    /// `ThrowRedirect.shootFromRotation` in this process's world: the projectile vanilla just
    /// shot goes along `dir` at its own speed times `getVelocityMod` (with
    /// `allowThrowingBeyondVanillaMaxRange`, on by default), no inaccuracy, plus the
    /// player's movement (not its fall when on the ground).
    fn vr_throw_speed(&mut self, before: u32, net: [f64; 3], dir: [f64; 3]) {
        if self.remote.is_some() {
            return;
        }
        let v = (net[0] * net[0] + net[1] * net[1] + net[2] * net[2]).sqrt();
        let m = (v.min(0.175) * std::f64::consts::FRAC_PI_2 / 0.175).sin() + ((v - 0.175) / 4.0).min(0.05);
        let Some((pv, ground)) = self.player.as_ref().map(|p| (p.velocity, p.ground.on_ground)) else { return };
        let add = horizon_core::geometry::Vec3::new(pv.x, if ground { 0.0 } else { pv.y }, pv.z);
        self.creatures.projectiles.for_each_mut(|q| {
            if q.id > before && q.owner == Some(horizon_client::mobs::Who::Player) {
                // Vanilla's `shoot` speed, without the movement it added.
                let o = [q.velocity.x - add.x, q.velocity.y - add.y, q.velocity.z - add.z];
                let speed = (o[0] * o[0] + o[1] * o[1] + o[2] * o[2]).sqrt() * m;
                q.velocity = horizon_core::geometry::Vec3::new(dir[0] * speed + add.x, dir[1] * speed + add.y, dir[2] * speed + add.z);
            }
        });
    }

    /// ImmersiveMC's server hand tickers, done here with vanilla uses so they work on any server:
    /// `ArmorTicker` (armor held to its place on the body is put on), `ButtonPushTicker` (a hand
    /// in a button presses it), `CauldronTicker` (a bucket or bottle dipped in a cauldron),
    /// `BottleAndBucketTicker` (an empty bucket or bottle dipped in water or lava fills),
    /// `VaultTicker` (a trial key pushed into a vault), `FeedAnimalsTicker` (food held to an
    /// animal), `CampfireTicker` (food held over a lit campfire for a second: placed on it to
    /// cook, which vanilla does without ImmersiveMC) and `PetTicker` (a hand stroking a tame
    /// animal shows hearts).
    fn vr_world_hand_tick(&mut self, data: &VrData) -> horizon_client::Result<()> {
        if bypassed(self) {
            return Ok(());
        }
        let (last, mut cook, ticks, before, mut pet_cool) = match vr_player().as_mut() {
            Some(vr) => {
                vr.immersive.ticks = vr.immersive.ticks.wrapping_add(1);
                vr.immersive.pet_cool = vr.immersive.pet_cool.map(|t| t.saturating_sub(1));
                (vr.immersive.world_touch, vr.immersive.cook, vr.immersive.ticks, vr.immersive.last_hand, vr.immersive.pet_cool)
            }
            None => return Ok(()),
        };
        let Some(feet) = self.player.as_ref().map(|p| [p.position.x, p.position.y, p.position.z]) else { return Ok(()) };
        let eye = self.eye_position().unwrap_or(feet);
        let mut touch = [None; 2];
        for c in 0..2 {
            let h = data.controller_pos(c);
            let hand = if c == 0 { Hand::Main } else { Hand::Off };
            let stack = if c == 0 { self.held().cloned() } else { self.offhand.clone() };
            let item = stack.as_ref().map(|s| s.item.to_string()).unwrap_or_default();
            let pos = h.map(|v| v.floor() as i32);
            let name = self.vr_block_name(pos);
            let below = self.vr_block_name([pos[0], pos[1] - 1, pos[2]]);
            let d2 = |a: [f64; 3], b: [f64; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>();
            let hit = |p: [i32; 3]| super::Hit { pos: p, face: [0, 1, 0], point: h, inside: true };
            // `ArmorTicker`: the hand in the player's box at the slot's spot, the slot empty.
            if c == 0
                && im_on(Im::Armor)
                && let Some(slot) = armor_slot(&item)
                && self.armor[3 - slot].is_none()
            {
                let (at, r) = match slot {
                    0 => (eye, 0.5),
                    1 => ([feet[0], feet[1] + 1.2, feet[2]], 0.5),
                    2 => ([feet[0], feet[1] + 0.7, feet[2]], 0.375),
                    _ => (feet, 0.5),
                };
                // `shouldTickHand`: the hand in the player's box.
                let in_box = self.player.as_ref().is_some_and(|p| p.bounds().contains(horizon_core::geometry::Vec3::new(h[0], h[1], h[2])));
                if in_box && d2(h, at) <= r * r {
                    touch[c] = Some((T_ARMOR, pos));
                    if last[c] != touch[c] {
                        self.vr_use_in_air()?;
                        rumble(c, 500);
                    }
                    continue;
                }
            }
            let roll = hand_roll(data, c).abs();
            let local = [h[0] - pos[0] as f64, h[1] - pos[1] as f64, h[2] - pos[2] as f64];
            // `CauldronTicker`: in the cauldron, or in the air just over it.
            let cauldron = if name.ends_with("cauldron") {
                Some(pos)
            } else if below.ends_with("cauldron") && (name.is_empty() || name.ends_with("air")) {
                Some([pos[0], pos[1] - 1, pos[2]])
            } else {
                None
            };
            let n = item.trim_start_matches("minecraft:");
            let filled = n.ends_with("_bucket") && !matches!(n, "milk_bucket") || n == "potion";
            let cauldron_use = cauldron.filter(|_| im_on(Im::Cauldron) && !n.is_empty()).filter(|&cp| {
                let inside = cp == pos;
                if inside && matches!(n, "glass_bottle" | "bucket") {
                    // Empty, upright, to scoop.
                    roll < std::f64::consts::FRAC_PI_2
                } else if filled {
                    // Full, upside down (20 degrees from it), to pour.
                    roll > std::f64::consts::PI - 20f64.to_radians()
                } else {
                    // Anything else the cauldron takes (dyed armor, banners), dipped in.
                    inside
                }
            });
            let kind = if name.ends_with("_button") && im_on(Im::Button) && self.vr_block_property(pos, "powered").as_deref() != Some("true") {
                // `ButtonPushTicker`: the hand in the button's shape.
                let face = self.vr_block_property(pos, "face").unwrap_or_default();
                let facing = self.vr_block_property(pos, "facing").unwrap_or_default();
                let b = button_shape(&face, &facing);
                let inside = (0..3).all(|i| local[i] >= b[0][i] - if i == 1 { 0.01 } else { 0.0 } && local[i] <= b[1][i] + if i == 1 { 0.01 } else { 0.0 });
                inside.then_some((T_BUTTON, pos))
            } else if let Some(cp) = cauldron_use {
                Some((T_CAULDRON, cp))
            } else if im_on(Im::BottleBucket)
                && roll < std::f64::consts::FRAC_PI_2
                && (item == "minecraft:bucket"
                    && (name == "minecraft:water" || name == "minecraft:lava" || name == "minecraft:powder_snow")
                    && (name == "minecraft:powder_snow" || self.vr_block_property(pos, "level").as_deref() == Some("0"))
                    || item == "minecraft:glass_bottle" && name == "minecraft:water" && self.vr_block_property(pos, "level").as_deref() == Some("0"))
            {
                Some((T_FLUID, pos))
            } else if name == "minecraft:vault" && im_on(Im::Vault) && item.ends_with("trial_key") {
                Some((T_VAULT, pos))
            } else {
                None
            };
            if let Some((k, p)) = kind {
                touch[c] = Some((k, p));
                if last[c] != touch[c] {
                    match k {
                        T_FLUID if c == 0 => self.vr_use_in_air()?,
                        T_FLUID => {}
                        _ => self.vr_use_on(hit(p), hand)?,
                    }
                    rumble(c, 500);
                }
                continue;
            }
            // `CampfireTicker`: a lit campfire at or under the hand, the food held there a while.
            let fire = [pos, [pos[0], pos[1] - 1, pos[2]]]
                .into_iter()
                .zip([&name, &below])
                .find(|(_, n)| n.ends_with("campfire"))
                .map(|(p, _)| p)
                .filter(|p| self.vr_block_property(*p, "lit").as_deref() == Some("true"));
            if let Some(f) = fire
                && im_on(Im::Campfire)
                && stack.is_some()
            {
                touch[c] = Some((T_CAMPFIRE, f));
                cook[c] += 1;
                if cook[c] == 20 {
                    self.vr_use_on(hit(f), hand)?;
                    rumble(c, 500);
                } else if cook[c] % 5 == 0 {
                    let smoke = horizon_client::particles::ParticleOptions::simple(horizon_client::particles::ParticleType::Smoke);
                    self.add_particle(&smoke, h, [0.0, 0.02, 0.0]);
                }
                continue;
            }
            cook[c] = 0;
            // The mob the hand is in (`PetTicker`'s box grown by 0.2).
            let point = horizon_core::geometry::Vec3::new(h[0], h[1], h[2]);
            let vehicle = self.riding;
            let mob = self.mobs.iter().enumerate().find(|(_, m)| {
                !m.removed && Some(m.id) != vehicle && m.bounds().inflate(horizon_core::geometry::Vec3::new(0.2, 0.2, 0.2)).contains(point)
            });
            let Some((k, m)) = mob else { continue };
            let animal = horizon_client::mobs::drops::is_animal(m.species());
            let (tame, id, species, baby) = (m.extra.tame, m.id, m.species(), m.is_baby());
            let mob_at = [m.position.x, m.position.y, m.position.z];
            // `FeedAnimalsTicker`: both hands at the mouth (`getMouthHitbox`: at the eyes,
            // 2.25 widths across, half the height), within 0.5 of each other.
            let mouth = {
                let (z, c) = (m.bounds().size(), m.bounds().center());
                of_size([c.x, m.eye_y(), c.z], [z.x * 2.25, z.y * 0.5, z.x * 2.25])
            };
            let other = data.controller_pos(1 - c);
            let fed = contains(&mouth, h) && contains(&mouth, other) && d2(h, other) < 0.5;
            if c == 0 && animal && fed && (stack.is_some() || self.offhand.is_some()) && im_on(Im::FeedAnimals) {
                touch[c] = Some((T_FEED, [id as i32, 0, 0]));
                if last[c] != touch[c] {
                    self.vr_interact_mob(k)?;
                    rumble(c, 250);
                }
                continue;
            }
            // `PetTicker`: a moving hand on a tame animal, 1 tick in 20 at random.
            // `THRESHOLD`: 0.02 a tick.
            let moved = before.is_some_and(|b| d2(h, b[c]) >= 0.02 * 0.02);
            let _ = ticks;
            // `allowPettingAnythingLiving`: any mob, not only tame ones.
            use horizon_core::random::RandomSource;
            let (roll20, hearts, roll5) = {
                let rng = self.particles.level_random();
                (rng.next_int_bound(20).unwrap_or(1), rng.next_int_bound(5).unwrap_or(0) + 1, rng.next_int_bound(5).unwrap_or(1))
            };
            let cooling = pet_cool[c] > 0;
            if (tame || im_settings().pet_any) && moved && roll20 == 0 && !cooling && im_on(Im::Pet) {
                // `sendParticles(HEART, 1 to 5, spread 0.25 / 0.1 / 0.25)`.
                let heart = horizon_client::particles::ParticleOptions::simple(horizon_client::particles::ParticleType::Heart);
                for _ in 0..hearts {
                    let (dx, dy, dz) = {
                        let rng = self.particles.level_random();
                        (rng.next_gaussian() * 0.25, rng.next_gaussian() * 0.1, rng.next_gaussian() * 0.25)
                    };
                    self.add_particle(&heart, [h[0] + dx, h[1] + dy, h[2] + dz], [0.0; 3]);
                }
                // `VanillaMobsPettingHandler.doPetEffect`: a tame pet's sound 1 in 5, then 10 ticks off.
                let sound = match species {
                    horizon_client::mobs::Species::Wolf => Some("entity.wolf.pant"),
                    horizon_client::mobs::Species::Cat => Some("entity.cat.purreow"),
                    horizon_client::mobs::Species::Horse if baby => Some("entity.baby_horse.ambient"),
                    horizon_client::mobs::Species::Horse => Some("entity.horse.ambient"),
                    horizon_client::mobs::Species::Donkey => Some("entity.donkey.ambient"),
                    horizon_client::mobs::Species::Mule => Some("entity.mule.ambient"),
                    _ => None,
                };
                if tame && roll5 == 0 {
                    if let Some(snd) = sound {
                        self.audio.play(&format!("minecraft:{snd}"), Some(mob_at), 1.0, 1.0);
                    }
                    pet_cool[c] = 10;
                }
                rumble(c, 250);
            }
        }
        if let Some(vr) = vr_player().as_mut() {
            vr.immersive.world_touch = touch;
            vr.immersive.cook = cook;
            vr.immersive.pet_cool = pet_cool;
        }
        Ok(())
    }

    /// The main hand's item used in the air (no block, no mob aimed at), as the use key would.
    pub(super) fn vr_use_in_air(&mut self) -> horizon_client::Result<()> {
        let saved = (self.tick_mob, self.tick_hit.get());
        self.tick_mob = Some(None);
        self.tick_hit.set(Some(None));
        // A server's world (single player's too) takes uses only as its packets.
        let r = if self.remote.is_some() {
            // Not an immersive's use: the hook lets it through.
            OWN_USE.store(true, std::sync::atomic::Ordering::Relaxed);
            self.remote_use(mod_api::InteractionAttempt::Press);
            OWN_USE.store(false, std::sync::atomic::Ordering::Relaxed);
            Ok(())
        } else {
            self.use_with_hand()
        };
        self.tick_mob = saved.0;
        self.tick_hit.set(saved.1);
        r
    }

    /// The written or writable book in hand `c` (0 main, 1 off).
    fn vr_book_in(&self, c: usize) -> Option<horizon_client::items::ItemStack> {
        let s = if c == 0 { self.held().cloned() } else { self.offhand.clone() }?;
        (s.item.ends_with("written_book") || s.item.ends_with("writable_book")).then_some(s)
    }

    /// Where a held book's page shows: above the hand, facing the head; and its right.
    fn vr_book_frame(&self, data: &VrData, c: usize) -> ([f64; 3], [f64; 3]) {
        let h = data.controller_pos(c);
        let head = data.hmd_pos();
        let to = [head[0] - h[0], 0.0, head[2] - h[2]];
        let l = (to[0] * to[0] + to[2] * to[2]).sqrt().max(1e-6);
        let f = [to[0] / l, 0.0, to[2] / l];
        (add(h, [0.0, 1.0, 0.0], 0.25), [f[2], 0.0, -f[0]])
    }

    /// Where an open container's slots float: (game slot, centre).
    /// The VR hand motions: lifting or pushing a chest lid (`ChestLidInteractModule`, 0.03 a
    /// tick up opens, down closes), pulling a barrel's lid out or in (its movement hitbox, 0.05
    /// along the facing), and grinding at a grindstone (`GrindstoneData`: 10 ticks of moving
    /// 0.03 a tick in the wheel's box with an item in hand puts it through).
    /// `CommonBookData.tick`'s VR page turn: a hand at a page's edge takes it, carries it
    /// over the book (`pageTurnBoxes[2]`), and past the middle lets it fall the rest of the
    /// way; leaving the book drops it back.
    fn vr_lectern_hand_turn(&mut self, hands: [[f64; 3]; 2], open: &mut Option<Open>) {
        let Some(o) = open.as_mut().filter(|o| o.kind == Container::Lectern) else {
            *HAND_TURN.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return;
        };
        if TURN.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
            return;
        }
        let Some((pages, page)) = self.vr_lectern_book(o.pos) else { return };
        let bf = dir(self.vr_block_property(o.pos, "facing").as_deref().unwrap_or("south"));
        let f = lectern_frame(o.pos, bf);
        let mid = add(f.pos, f.away, TEXT_UP);
        let edges = [add(mid, f.left, PAGE_W * 1.25), add(mid, f.right, PAGE_W * 1.25)];
        let (r, a) = (f.right, f.away);
        let spine = [r[1] * a[2] - r[2] * a[1], r[2] * a[0] - r[0] * a[2], r[0] * a[1] - r[1] * a[0]];
        // In the book's frame: across, away from the pages, along the spine (the OBBs' axes).
        let inside = |c: [f64; 3], size: [f64; 3], h: [f64; 3]| {
            let d = [h[0] - c[0], h[1] - c[1], h[2] - c[2]];
            let dot = |v: [f64; 3]| d[0] * v[0] + d[1] * v[1] + d[2] * v[2];
            dot(r).abs() <= size[0] / 2.0 && dot(a).abs() <= size[1] / 2.0 && dot(spine).abs() <= size[2] / 2.0
        };
        let dist = |p: [f64; 3], h: [f64; 3]| ((p[0] - h[0]).powi(2) + (p[1] - h[1]).powi(2) + (p[2] - h[2]).powi(2)).sqrt();
        let held = *HAND_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let next_state = match held {
            None => (0..2).find_map(|c| {
                if inside(edges[0], [0.2, 0.2, PAGE_HALF_H * 2.0], hands[c]) && page > 0 {
                    Some((c, false, 0.0))
                } else if inside(edges[1], [0.2, 0.2, PAGE_HALF_H * 2.0], hands[c]) && page + 2 < pages.len() {
                    Some((c, true, 0.0))
                } else {
                    None
                }
            }),
            Some((c, next, _)) => {
                let up = add(mid, f.away, PAGE_W * 0.5);
                let h = hands[c];
                if !inside(up, [PAGE_W * 11.0 / 3.0, PAGE_W * 2.0, PAGE_HALF_H * 2.25], h) {
                    None
                } else {
                    let (dl, dr) = (dist(edges[0], h), dist(edges[1], h));
                    if next && dl < dr || !next && dr < dl {
                        // Past the middle: the page falls the rest of the way (0.05 a tick).
                        let p = if next { dr / (dl + dr) } else { dl / (dl + dr) } as f32;
                        self.vr_container_press(o, if next { 741 } else { 740 }, c);
                        if let Some((at, _)) = TURN.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                            *at -= std::time::Duration::from_secs_f32(p.clamp(0.0, 0.99));
                        }
                        None
                    } else {
                        Some((c, next, if next { dr / (dl + dr) } else { dl / (dl + dr) } as f32))
                    }
                }
            }
        };
        *HAND_TURN.lock().unwrap_or_else(|e| e.into_inner()) = next_state;
    }

    fn vr_gesture_tick(&mut self, hands: [[f64; 3]; 2], trigger: [bool; 2], open: &mut Option<Open>) -> horizon_client::Result<()> {
        self.vr_lectern_hand_turn(hands, open);
        // `ImmersiveBeacon.setHitboxesAndPositions`: a weaker pyramid drops a power it can no
        // longer give (level 1 keeps the first two, level 2 the first four), and regeneration
        // below level 4.
        if let Some(o) = open.as_mut().filter(|o| o.kind == Container::Beacon) {
            let levels = self.beacon_levels();
            let kept = match levels {
                ..=0 => 0,
                1 => 2,
                2 => 4,
                _ => 5,
            };
            if o.sel[0].is_some_and(|e| e < 5 && e >= kept) {
                o.sel[0] = None;
            }
            if levels < 4 {
                o.sel[1] = None;
            }
        }
        // The ground item comes back to the hand it went from, once the result is there.
        let take = *GRIND_TAKE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((c, at)) = take {
            let held_slot = if c == 0 { self.selected as usize } else { 504 };
            if at.elapsed().as_secs() >= 1 || open.is_none_or(|o| o.kind != Container::Grindstone) {
                *GRIND_TAKE.lock().unwrap_or_else(|e| e.into_inner()) = None;
            } else if self.slot_view(650).is_some() && self.slot_view(held_slot).is_none() {
                use horizon_client::menu::Input;
                let screen = std::mem::replace(&mut self.screen, super::Screen::Inventory);
                self.menu_ops(&[(Some(650), if c == 0 { self.selected as i32 } else { 40 }, Input::Swap)]);
                self.screen = screen;
                *GRIND_TAKE.lock().unwrap_or_else(|e| e.into_inner()) = None;
            }
        }
        let prev = LAST_HANDS.lock().unwrap_or_else(|e| e.into_inner()).replace(hands);
        let Some(prev) = prev else { return Ok(()) };
        self.vr_lid_hold_tick(hands, prev, trigger, open)?;
        for c in 0..2 {
            let (h, p) = (hands[c], prev[c]);
            let d = [h[0] - p[0], h[1] - p[1], h[2] - p[2]];
            // A chest's lid: the 0.3 thick box on top when shut, the space above it when open.
            for pos in [h.map(|v| v.floor() as i32), [h[0].floor() as i32, h[1].floor() as i32 - 1, h[2].floor() as i32]] {
                let name = self.vr_block_name(pos);
                let n = name.trim_start_matches("minecraft:");
                let is_open = open.is_some_and(|o| o.pos == pos);
                // `ChestLidInteractModule.isActive`: the trigger in `openCloseHitboxes` takes the lid.
                if matches!(n, "chest" | "trapped_chest" | "ender_chest") && lid_block(n) && self.vr_in_lid(pos, h) {
                    let mut held = LID_HOLD.lock().unwrap_or_else(|e| e.into_inner());
                    if trigger[c] && held.is_none() && (is_open || open.is_none()) {
                        *held = Some((c, pos, 0.0));
                        rumble(c, 150);
                    }
                    break;
                }
                if n == "barrel" {
                    let facing = self.vr_block_property(pos, "facing").unwrap_or_default();
                    let f = dir(&facing);
                    let c0 = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
                    // `immersiveBarrel`'s lid box: (0.25, 1/16, 0.15) on the face, 0.35 x 0.35 x 0.5.
                    let x = if f[1] == 0.0 { ccw_v(f) } else { [-1.0, 0.0, 0.0] };
                    let y = if f[1] == 0.0 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
                    let at = add(add(add(add(c0, f, 0.5), x, 0.25), y, 1.0 / 16.0), f, 0.15);
                    let rel = [h[0] - at[0], h[1] - at[1], h[2] - at[2]];
                    let along = d[0] * f[0] + d[1] * f[1] + d[2] * f[2];
                    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
                    if dot(rel, x).abs() < 0.175 && dot(rel, y).abs() < 0.175 && dot(rel, f).abs() < 0.25 && along.abs() >= 0.05 {
                        if is_open {
                            *open = None;
                            self.close_container();
                        } else if open.is_none() {
                            self.vr_container_act(open, c, None, Some((pos, Container::Chest)))?;
                        }
                        rumble(c, 250);
                    }
                    break;
                }
            }
            // The grindstone: its 0.875 box over the wheel.
            if let Some(o) = open.filter(|o| o.kind == Container::Grindstone && im_settings().grind_motion) {
                let bf = dir(self.vr_block_property(o.pos, "facing").as_deref().unwrap_or("south"));
                let face = self.vr_block_property(o.pos, "face").unwrap_or_default();
                let c0 = [o.pos[0] as f64 + 0.5, o.pos[1] as f64 + 0.5, o.pos[2] as f64 + 0.5];
                let at = if face == "wall" {
                    add(add(c0, [0.0, 1.0, 0.0], -0.5), bf, 0.125)
                } else {
                    let f = [-bf[0], 0.0, -bf[2]];
                    add(add(add(c0, f, 0.5), [0.0, 1.0, 0.0], if face == "ceiling" { -0.125 } else { 0.125 }), f, -0.5)
                };
                let held_slot = if c == 0 { self.selected as usize } else { 504 };
                let moving = d.iter().any(|v| v.abs() >= 0.03);
                let mut g = GRIND.lock().unwrap_or_else(|e| e.into_inner());
                g[c].1 += 1;
                if contains(&of_size(at, [0.875; 3]), h) && moving && self.slot_view(held_slot).is_some() {
                    // `GrindHand.grindTick`: a run allows a tick's gap.
                    g[c] = if g[c].1 <= 2 { (g[c].0 + 1, 0) } else { (1, 0) };
                    if g[c].0 < 10 {
                        // `ELECTRIC_SPARK`s at the hand: 1 to 4, flying up and out at random.
                        use horizon_core::random::RandomSource;
                        let options = horizon_client::particles::ParticleOptions::simple(horizon_client::particles::ParticleType::ElectricSpark);
                        let rng = self.particles.level_random();
                        let n = rng.next_int_bound(4).unwrap_or(0) + 1;
                        let sparks: Vec<[f64; 3]> = (0..n).map(|_| [rng.next_double() - 0.5, 0.2, rng.next_double() - 0.5]).collect();
                        for v in sparks {
                            self.particles.add(&options, h, v);
                        }
                    }
                    if g[c].0 >= 10 {
                        g[c] = (0, 0);
                        drop(g);
                        // `GrindstoneHandler.swap` slot 3: the held item in, the result to the hand.
                        use horizon_client::menu::Input;
                        let button = if c == 0 { self.selected as i32 } else { 40 };
                        let screen = std::mem::replace(&mut self.screen, super::Screen::Inventory);
                        self.menu_ops(&[(Some(600), button, Input::Swap)]);
                        self.screen = screen;
                        *GRIND_TAKE.lock().unwrap_or_else(|e| e.into_inner()) = Some((c, std::time::Instant::now()));
                        rumble(c, 500);
                    }
                }
            }
        }
        Ok(())
    }

    /// `ChestLidInteractModule.onHoldTick` / `onRelease`: while the trigger holds the lid it
    /// follows the hand along the line from the front at 0.625 up to the back at 1.125; let go,
    /// it opens when the hand was still going up (0.03 a tick) or it is 0.9 open, else it shuts.
    /// `ImmersiveChest.tick`'s `openCloseHitboxes`: the lid's own box (0.9 across, 1.8 for a
    /// double chest, 0.3 thick, 1.2 long) turning with it, and when fully open the space
    /// above the chest.
    fn vr_lid_obbs(&self, pos: [i32; 3]) -> Vec<Obb> {
        let bf = dir(self.vr_block_property(pos, "facing").as_deref().unwrap_or("south"));
        let other = match self.vr_block_property(pos, "type").as_deref() {
            Some("left") => Some(cw_v(bf)),
            Some("right") => Some(ccw_v(bf)),
            _ => None,
        };
        let o = self.be_anims.chests.get(&pos).map_or(0.0, |l| f64::from(l.openness));
        let o = 1.0 - (1.0 - o).powi(3);
        let x_rot = o * std::f64::consts::FRAC_PI_2;
        let lid = [bf[0] * x_rot.cos(), x_rot.sin(), bf[2] * x_rot.cos()];
        let back_top = [pos[0] as f64 + 0.5 - bf[0] * 0.5, pos[1] as f64 + 10.0 / 16.0, pos[2] as f64 + 0.5 - bf[2] * 0.5];
        let mut at = add(back_top, lid, 0.5);
        if let Some(d) = other {
            at = add(at, d, 0.5);
        }
        let normal = [-bf[0] * x_rot.sin(), x_rot.cos(), -bf[2] * x_rot.sin()];
        let wide = if other.is_some() { 1.8 } else { 0.9 };
        let mut v = vec![Obb { c: at, axes: [cw_v(bf).map(|x| x * wide / 2.0), normal.map(|x| x * 0.15), lid.map(|x| x * 0.6)] }];
        // Fully open: 0.425 up and 0.65 forward of the lid, 0.35 tall, 1 deep.
        if o >= 1.0 {
            let c = add(add(at, [0.0, 1.0, 0.0], 0.425), bf, 0.65);
            let (ax, az) = if bf[0] != 0.0 { (1.0, wide) } else { (wide, 1.0) };
            v.push(Obb { c, axes: [[ax / 2.0, 0.0, 0.0], [0.0, 0.175, 0.0], [0.0, 0.0, az / 2.0]] });
        }
        v
    }

    fn vr_in_lid(&self, pos: [i32; 3], h: [f64; 3]) -> bool {
        self.vr_lid_obbs(pos).iter().any(|b| b.contains(h))
    }

    /// An oriented box's twelve edges as thin bars (`OBBClientUtil.renderOBB`).
    fn vr_outline_obb(&self, camera: [f64; 3], b: &Obb, color: u32, out: &mut Vec<super::Vertex>) {
        let Some(white) = self.gui.atlas.sprites.get("horizon/white").copied() else { return };
        let uv = [(white.u0 + white.u1) / 2.0, (white.v0 + white.v1) / 2.0];
        let light = horizon_client::block_entity_render::vertex_light(0xFF);
        let t = 0.003;
        let corner = |s: [f64; 3]| (0..3).fold(b.c, |p, i| add(p, b.axes[i], s[i]));
        let unit = |v: [f64; 3]| {
            let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
            v.map(|x| x / l * t)
        };
        for i in 0..3 {
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            let (u, w) = (unit(b.axes[j]), unit(b.axes[k]));
            for (sj, sk) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let mut s0 = [0.0; 3];
                s0[j] = sj;
                s0[k] = sk;
                let mut s1 = s0;
                s0[i] = -1.0;
                s1[i] = 1.0;
                let (p0, p1) = (corner(s0), corner(s1));
                let q = |p: [f64; 3], a: f64, c: f64| {
                    let v = add(add(p, u, a), w, c);
                    [v[0] - camera[0], v[1] - camera[1], v[2] - camera[2]].map(|x| x as f32)
                };
                // The bar's four long sides, each drawn both ways round.
                for (a0, c0, a1, c1) in [(-1.0, -1.0, 1.0, -1.0), (1.0, -1.0, 1.0, 1.0), (1.0, 1.0, -1.0, 1.0), (-1.0, 1.0, -1.0, -1.0)] {
                    let quad = [q(p0, a0, c0), q(p0, a1, c1), q(p1, a1, c1), q(p1, a0, c0)];
                    for order in [[0, 1, 2, 3], [3, 2, 1, 0]] {
                        for n in order {
                            out.push(super::Vertex { normal: [0; 4], pos: quad[n], uv, layer: 0, color, light, glint_uv: [0.0, 0.0] });
                        }
                    }
                }
            }
        }
    }

    fn vr_lid_hold_tick(&mut self, hands: [[f64; 3]; 2], prev: [[f64; 3]; 2], trigger: [bool; 2], open: &mut Option<Open>) -> horizon_client::Result<()> {
        let held = *LID_HOLD.lock().unwrap_or_else(|e| e.into_inner());
        let Some((c, pos, openness)) = held else {
            *horizon_client::block_entity_anim::VR_HELD_LID.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return Ok(());
        };
        let name = self.vr_block_name(pos);
        if !matches!(name.trim_start_matches("minecraft:"), "chest" | "trapped_chest" | "ender_chest") {
            *LID_HOLD.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return Ok(());
        }
        let bf = dir(self.vr_block_property(pos, "facing").as_deref().unwrap_or("south"));
        let other = match self.vr_block_property(pos, "type").as_deref() {
            Some("left") => Some(cw_v(bf)),
            Some("right") => Some(ccw_v(bf)),
            _ => None,
        };
        let opos = other.map_or(pos, |o| [pos[0] + o[0] as i32, pos[1], pos[2] + o[2] as i32]);
        let mut bottom = [pos[0] as f64 + 0.5, pos[1] as f64, pos[2] as f64 + 0.5];
        if let Some(o) = other {
            bottom = add(bottom, o, 0.5);
        }
        if !trigger[c] {
            let rising = hands[c][1] - prev[c][1] >= 0.03;
            *LID_HOLD.lock().unwrap_or_else(|e| e.into_inner()) = None;
            *horizon_client::block_entity_anim::VR_HELD_LID.lock().unwrap_or_else(|e| e.into_inner()) = None;
            let is_open = open.is_some_and(|o| o.pos == pos || o.pos == opos);
            // The lid goes on from where the hand left it.
            for p in [pos, opos] {
                let lid = self.be_anims.chests.entry(p).or_default();
                (lid.openness, lid.o_openness) = (openness, openness);
            }
            if rising || openness >= 0.9 {
                if !is_open && open.is_none() {
                    self.vr_container_act(open, c, None, Some((pos, Container::Chest)))?;
                }
            } else if is_open {
                *open = None;
                self.close_container();
            }
            rumble(c, 250);
            return Ok(());
        }
        let start = add(add(bottom, [0.0, 1.0, 0.0], 0.625), bf, 0.5);
        let end = add(add(bottom, [0.0, 1.0, 0.0], 1.125), bf, -0.5);
        let line = [end[0] - start[0], end[1] - start[1], end[2] - start[2]];
        let len = (line[0] * line[0] + line[1] * line[1] + line[2] * line[2]).sqrt();
        let u = line.map(|v| v / len);
        let h = hands[c];
        let t = (h[0] - start[0]) * u[0] + (h[1] - start[1]) * u[1] + (h[2] - start[2]) * u[2];
        let at = add(start, u, t);
        let to_end = ((at[0] - end[0]).powi(2) + (at[1] - end[1]).powi(2) + (at[2] - end[2]).powi(2)).sqrt();
        let openness = ((len - to_end) / len).clamp(0.0, 1.0) as f32;
        *LID_HOLD.lock().unwrap_or_else(|e| e.into_inner()) = Some((c, pos, openness));
        *horizon_client::block_entity_anim::VR_HELD_LID.lock().unwrap_or_else(|e| e.into_inner()) = Some(([pos, opos], openness));
        Ok(())
    }

    /// `WrittenBookHelpers.BookTextRenderer`: each page's text split at 114 font pixels
    /// (`Font.split`) with its styles, black unless coloured, lying on the page from its top
    /// centre at x -56, y 32 + 9 a line, 0.0025 a pixel; the pages tilted 11 degrees up from
    /// the spine (`pageTilt`).
    fn vr_lectern_text(&self, camera: [f64; 3], pos: [i32; 3], f: &BookFrame, light: u32, out: &mut Vec<super::Vertex>) {
        let Some((pages, page)) = self.vr_lectern_book(pos) else { return };
        let g = |v: [f64; 3]| glam::Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32);
        let (right, down, away) = (g(f.right), -g(f.up), g(f.away));
        let (tc, ts) = (11f32.to_radians().cos(), 11f32.to_radians().sin());
        let font = &self.gui.atlas.font;
        let px = TEXT_PX as f32;
        for (k, left) in [(0usize, true), (1, false)] {
            let Some(text) = pages.get(page + k) else { continue };
            let x = if left { right * tc - away * ts } else { right * tc + away * ts };
            let side = if left { f.left } else { f.right };
            let top = add(add(add(f.pos, side, PAGE_W / 2.0), f.away, TEXT_UP), f.up, PAGE_HALF_H);
            let o = g([top[0] - camera[0], top[1] - camera[1], top[2] - camera[2]]);
            let matrix = glam::Mat4::from_cols((x * px).extend(0.0), (down * px).extend(0.0), (away * px).extend(0.0), o.extend(1.0));
            for (n, line) in split_styled(font, text, 114.0).into_iter().enumerate() {
                let mut pen = -56.0;
                for (chunk, style) in line {
                    let run = horizon_client::block_entity_render::TextRun {
                        matrix,
                        x: pen,
                        y: 32.0 + 9.0 * n as f32,
                        text: &chunk,
                        style: &style,
                        color: 0xFF00_0000 | style.color.unwrap_or(0),
                        outline: 0,
                        light,
                        tier: 0,
                    };
                    horizon_client::block_entity_render::push_text(&|c| font.glyph_styled(c, &style), Some(font.white()), &run, out);
                    pen += chunk.chars().map(|c| glyph_width(font, c, &style)).sum::<f32>();
                }
            }
        }
    }

    /// `ImmersiveBeacon.render`'s `renderImage`s, turned to the player: each power's effect
    /// icon 0.05 below its box (1.25 hovered, 1.5 chosen), the chosen one again by the beacon,
    /// regeneration and ImmersiveMC's "add" for level 4, and its tick to confirm once a power is
    /// chosen and paid for.
    fn vr_beacon_images(&self, camera: [f64; 3], open: Open, slots: &[Slot], out: &mut Vec<super::Vertex>) {
        let pf = self.vr_player_side(open.pos);
        let right = cw_v([-pf[0], 0.0, -pf[2]]);
        let at = add([open.pos[0] as f64 + 0.5, open.pos[1] as f64 + 1.5, open.pos[2] as f64 + 0.5], [0.0, 1.0, 0.0], 0.5);
        let light = horizon_client::block_entity_render::vertex_light(self.world.light(at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32));
        let looked = self.vr_desktop_slot(slots);
        let hands = vr_player().as_ref().and_then(|vr| vr.pre).map(|d| [d.controller_pos(0), d.controller_pos(1)]);
        let hovered = |s: &Slot| looked == Some(s.id) || hands.is_some_and(|h| h.iter().any(|h| contains(&of_size(s.at, [s.hit; 3]), *h)));
        let mut image = |center: [f64; 3], size: f64, sprite: &str| {
            let Some(r) = self.gui.atlas.sprites.get(sprite).copied() else { return };
            let half = size / 2.0;
            let corners = [(-1.0, -1.0, r.u0, r.v1), (1.0, -1.0, r.u1, r.v1), (1.0, 1.0, r.u1, r.v0), (-1.0, 1.0, r.u0, r.v0)];
            let mut quad: Vec<super::Vertex> = corners
                .iter()
                .map(|&(x, y, u, v)| {
                    let p = add(add(center, right, x * half), [0.0, 1.0, 0.0], y * half);
                    super::Vertex { normal: [0; 4], pos: [(p[0] - camera[0]) as f32, (p[1] - camera[1]) as f32, (p[2] - camera[2]) as f32], uv: [u, v], layer: 0, color: 0xFFFF_FFFF, light, glint_uv: [0.0, 0.0] }
                })
                .collect();
            // Both faces, so no culling hides it.
            let back: Vec<_> = quad.iter().rev().copied().collect();
            quad.extend(back);
            out.extend(quad);
        };
        let down = |p: [f64; 3], k: f64| add(p, [0.0, 1.0, 0.0], -k);
        for s in slots {
            let size = if hovered(s) { 1.25 } else { 1.0 };
            match s.id {
                710..=714 => {
                    let e = s.id - 710;
                    let chosen = open.sel[0] == Some(e);
                    image(down(s.at, 0.05), 0.2 * if chosen { 1.5 } else { size }, &format!("mob_effect/{}", super::beacon::EFFECTS[e].0));
                }
                715 => image(down(s.at, 0.05), 0.2 * size, "mob_effect/regeneration"),
                716 => image(down(s.at, 0.05), 0.2 * size, "immersivemc:immersive/beacon/add"),
                717 if open.sel[0].is_some() && self.slot_view(600).is_some() && !grab_beacon() => {
                    image(down(s.at, 0.1), f64::from(BEACON) * size, "immersivemc:immersive/beacon/confirm");
                }
                _ => {}
            }
        }
        // A picture held in a hand (grab beacon), a third of a block.
        let held = *BEACON_HELD.lock().unwrap_or_else(|e| e.into_inner());
        if let (Some((c, slot)), Some(d)) = (held, vr_player().as_ref().and_then(|vr| vr.pre)) {
            let sprite = match slot {
                710..=714 => format!("mob_effect/{}", super::beacon::EFFECTS[slot - 710].0),
                715 => "mob_effect/regeneration".into(),
                _ => "immersivemc:immersive/beacon/add".into(),
            };
            image(d.controller_pos(c), 1.0 / 3.0, &sprite);
        }
        // The chosen power shown by the beacon (`effectSelectedDisplayPos`).
        if let Some(e) = open.sel[0].filter(|&e| e < 5 && !grab_beacon()) {
            let lv = cw_v(pf);
            let shown = add(add(add(add([open.pos[0] as f64 + 0.5, open.pos[1] as f64 + 0.5, open.pos[2] as f64 + 0.5], [0.0, 1.0, 0.0], 1.125), lv, -1.0 / 3.0), pf, 0.45), [0.0, 1.0, 0.0], -0.05);
            image(shown, 0.2, &format!("mob_effect/{}", super::beacon::EFFECTS[e].0));
        }
    }

    /// The lid boxes a hand takes hold of (`ImmersiveChest.openCloseHitboxes`, the barrel's
    /// movement box), axis-aligned.
    fn vr_lid_boxes(&self, open: Open) -> Vec<Box3> {
        let pos = open.pos;
        let name = self.vr_block_name(pos);
        let c = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
        match name.trim_start_matches("minecraft:") {
            "barrel" => {
                let f = dir(&self.vr_block_property(pos, "facing").unwrap_or_default());
                let x = if f[1] == 0.0 { ccw_v(f) } else { [-1.0, 0.0, 0.0] };
                let y = if f[1] == 0.0 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
                let at = add(add(add(add(c, f, 0.5), x, 0.25), y, 1.0 / 16.0), f, 0.15);
                let size = [0.0, 1.0, 2.0].map(|i: f64| {
                    let i = i as usize;
                    0.35 * (x[i].abs() + y[i].abs()) + 0.5 * f[i].abs()
                });
                vec![of_size(at, size)]
            }
            _ => Vec::new(),
        }
    }

    /// A box's twelve edges as thin white bars (`renderHitbox`).
    fn vr_outline(&self, camera: [f64; 3], b: Box3, color: u32, out: &mut Vec<super::Vertex>) {
        let Some(white) = self.gui.atlas.sprites.get("horizon/white").copied() else { return };
        let uv = [(white.u0 + white.u1) / 2.0, (white.v0 + white.v1) / 2.0];
        let light = horizon_client::block_entity_render::vertex_light(0xFF);
        let t = 0.003;
        let c = [(b[0][0] + b[1][0]) / 2.0, (b[0][1] + b[1][1]) / 2.0, (b[0][2] + b[1][2]) / 2.0];
        let r = [(b[1][0] - b[0][0]) / 2.0, (b[1][1] - b[0][1]) / 2.0, (b[1][2] - b[0][2]) / 2.0];
        for i in 0..3 {
            let (u, v) = ((i + 1) % 3, (i + 2) % 3);
            for (a, bb) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let mut p = c;
                p[u] += a * r[u];
                p[v] += bb * r[v];
                let mut half = [t; 3];
                half[i] = r[i] + t;
                let o = [p[0] - camera[0], p[1] - camera[1], p[2] - camera[2]].map(|v| v as f32);
                let h = half.map(|v| v as f32);
                for (axis, sign) in [(0, 1.0f32), (0, -1.0), (1, 1.0), (1, -1.0), (2, 1.0), (2, -1.0)] {
                    let (fu, fv) = ((axis + 1) % 3, (axis + 2) % 3);
                    for (x, y) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                        let mut q = o;
                        q[axis] += sign * h[axis];
                        q[fu] += x * h[fu] * sign;
                        q[fv] += y * h[fv];
                        out.push(super::Vertex { normal: [0; 4], pos: q, uv, layer: 0, color, light, glint_uv: [0.0, 0.0] });
                    }
                }
            }
        }
    }

    /// `ClientMixinProxy.collideDoPlayerMoveInRoomRedirect` (`dontAutoStepOnImmersiveBlocksInVR`):
    /// a box that reaches into, or stands on, a block with an immersive counts as blocked.
    pub(super) fn vr_immersive_blocks(&self, min: [f64; 3], max: [f64; 3]) -> bool {
        if !im_active() || !im_settings().no_step_up {
            return false;
        }
        let (x0, y0, z0) = (min[0].floor() as i32, (min[1] - 0.500001).floor() as i32, min[2].floor() as i32);
        let (x1, y1, z1) = (max[0].floor() as i32, max[1].floor() as i32, max[2].floor() as i32);
        (x0..=x1).any(|x| (y0..=y1).any(|y| (z0..=z1).any(|z| vr_immersive_takes(&self.vr_block_name([x, y, z])))))
    }

    /// `ImmersiveBag.calculatePositions`' frame: from the bag hand in VR, else where it opened.
    fn vr_bag_frame(&self, open: Open) -> BagFrame {
        let v = |x: glam::Vec3| [f64::from(x.x), f64::from(x.y), f64::from(x.z)];
        let c = if im_settings().swap_bag_hand { 0 } else { 1 };
        let (hand, look, down, mut right) = match vr_player().as_ref().and_then(|vr| vr.pre) {
            Some(d) => (d.hand_pos(c), v(d.controller_dir(c)), v(d.controller_vector(c, glam::Vec3::NEG_Y)), v(d.controller_vector(c, glam::Vec3::X))),
            None => (add(open.anchor, [0.0, 1.0, 0.0], 0.75), open.fwd, [0.0, -1.0, 0.0], [-open.fwd[2], 0.0, open.fwd[0]]),
        };
        right = right.map(|x| x * 0.25);
        // `leftHanded`: a bag on the right hand mirrors the layout.
        if c == 0 {
            right = right.map(|x| -x);
        }
        let render = add(add(add(hand, down, 0.75), look, -1.0 / 6.0), right, 1.0);
        BagFrame { render, top: add(render, down, -0.7), look, down, right }
    }

    /// The horizontal side of `pos` the player is on (`getHorizontalBlockForward`).
    fn vr_player_side(&self, pos: [i32; 3]) -> [f64; 3] {
        let eye = self.eye_position().unwrap_or([pos[0] as f64 + 0.5, 0.0, pos[2] as f64 + 1.5]);
        let (dx, dz) = (eye[0] - pos[0] as f64 - 0.5, eye[2] - pos[2] as f64 - 0.5);
        if dx.abs() > dz.abs() { [dx.signum(), 0.0, 0.0] } else { [0.0, 0.0, if dz < 0.0 { -1.0 } else { 1.0 }] }
    }

    /// Each slot's centre, hitbox and item look, from `Immersives.java` / `ImmersiveChest` and
    /// `RelativeHitboxInfoImpl.recalculate`'s positioning modes (sizes from `ClientConstants`).
    fn vr_container_layout(&self, open: Open) -> Vec<Slot> {
        let pos = open.pos;
        let c = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5];
        let up = [0.0, 1.0, 0.0];
        let facing = self.vr_block_property(pos, "facing").filter(|f| f != "up" && f != "down");
        let bf = dir(facing.as_deref().unwrap_or("south"));
        let pf = self.vr_player_side(pos);
        // `Vec3.atBottomCenterOf(pos).add(0, 1, 0)`: the top face's centre.
        let top = add(c, up, 0.5);
        let slot = |id, at, hit: f64, size: f32, look, input| Slot { id, at, hit, size, look, input };
        // `TOP_PLAYER_FACING` / `TOP_BLOCK_FACING`: x, y on the top face, z up.
        let on_top = |x: [f64; 3], y: [f64; 3], o: [f64; 3]| add(add(add(top, x, o[0]), y, o[1]), up, o[2]);
        // `HORIZONTAL_*_FACING`: x, y on the face toward `f`, z out of it.
        let on_face = |f: [f64; 3], o: [f64; 3]| add(add(add(add(c, f, 0.5), ccw_v(f), o[0]), up, o[1]), f, o[2]);
        // `add3x3Grid`: row 0 at +y (far), column 0 at -x.
        let grid = |i: usize, s: f64| [((i % 3) as f64 - 1.0) * s, (1.0 - (i / 3) as f64) * s, 0.0];
        match open.kind {
            Container::Chest => {
                let n = self.open_container_size();
                let row = open.page % 3;
                let name = self.vr_block_name(pos);
                let name = name.trim_start_matches("minecraft:");
                let full = self.vr_block_property(pos, "facing").unwrap_or_default();
                let fv = dir(&full);
                // `Util.getForwardFromPlayerUpAndDown(FilterBlockFacing)`: up / down by the feet's height.
                let feet = self.eye_position().map_or(pos[1] as f64, |e| e[1] - 1.62);
                let vert = |filter: bool| {
                    if filter && (full == "up" || full == "down") {
                        None
                    } else if feet >= pos[1] as f64 + 0.625 {
                        Some(1.0)
                    } else if feet <= pos[1] as f64 - 0.625 {
                        Some(-1.0)
                    } else {
                        None
                    }
                };
                // `recalcTopBottomBlockFacing`: x clockwise of `f`, y along `f`, z up from the top
                // (or bottom) centre.
                let top_bottom = |f: [f64; 3], bottom: bool, o: [f64; 3]| {
                    let base = add(c, up, if bottom { -0.5 } else { 0.5 });
                    add(add(add(base, cw_v(f), o[0]), f, o[1]), up, o[2])
                };
                if name == "hopper" {
                    // `immersiveHopper`, `PLAYER_FACING_NO_DOWN`: a plus on top from above,
                    // else five in a row 0.375 up the face toward the player.
                    let k = f64::from(HOPPER);
                    let above = vert(false) == Some(1.0);
                    let (x, y) = (ccw_v(pf), [-pf[0], 0.0, -pf[2]]);
                    let offs: [[f64; 2]; 5] = if above {
                        [[0.0, 3.0 / 16.0], [-1.1 * k, 0.0], [0.0, 0.0], [1.1 * k, 0.0], [0.0, -3.0 / 16.0]]
                    } else {
                        [[-2.2 * k, 0.375], [-1.1 * k, 0.375], [0.0, 0.375], [1.1 * k, 0.375], [2.2 * k, 0.375]]
                    };
                    return offs
                        .iter()
                        .enumerate()
                        .take(n)
                        .map(|(i, o)| {
                            let (at, look) = if above { (on_top(x, y, [o[0], o[1], 0.0]), Look::Flat(pf)) } else { (on_face(pf, [o[0], o[1], 0.0]), Look::Upright(pf)) };
                            slot(300 + i, at, k, HOPPER, look, true)
                        })
                        .collect();
                }
                if name == "barrel" {
                    // `immersiveBarrel`, `BLOCK_FACING_NEG_X`: the current row's 3x3 on the lid.
                    return (row * 9..(row * 9 + 9).min(n))
                        .map(|i| {
                            let g = grid(i - row * 9, 3.0 / 16.0);
                            let (at, look) = if full == "up" || full == "down" {
                                (top_bottom([0.0, 0.0, 1.0], full == "down", g), if full == "down" { Look::FlatDown([0.0, 0.0, 1.0]) } else { Look::Flat([0.0, 0.0, 1.0]) })
                            } else {
                                (on_face(fv, g), Look::Upright(fv))
                            };
                            slot(300 + i, at, 0.175, BARREL, look, true)
                        })
                        .collect();
                }
                if name.ends_with("shulker_box") {
                    // `immersiveShulker`, `PLAYER_FACING_FILTER_BLOCK_FACING`: all three rows, the
                    // current one in front, the others a third deeper each (`offsetIn`).
                    let lit = if full.is_empty() { up } else { fv };
                    let toward = vert(true).map(|s| [0.0, s, 0.0]);
                    return (0..n.min(27))
                        .map(|i| {
                            let r = i / 9;
                            let depth = (r + 3 - row) % 3;
                            let g = grid(i % 9, 0.15);
                            let o = [g[0], g[1] + 0.25, -(depth as f64) / 3.0];
                            let (at, look) = match toward {
                                Some(t) => (top_bottom(lit, t[1] < 0.0, o), if t[1] < 0.0 { Look::FlatDown(lit) } else { Look::Flat(lit) }),
                                None => {
                                    let xv = if lit[1] == 0.0 { up } else { ccw_v(pf) };
                                    (add(add(add(add(c, pf, 0.5), xv, o[0]), lit, o[1]), pf, o[2]), Look::Upright(pf))
                                }
                            };
                            slot(300 + i, at, if depth == 0 { 0.14 } else { 0.0 }, SHULKER, look, depth == 0)
                        })
                        .collect();
                }
                // `ImmersiveChest`: `get3x3HorizontalGrid` on each half; the current row 0.2 down
                // into the open chest, the next 0.325, the last 0.45 (shown, not hit).
                // A double chest's first 27 are the `type=right` half (`ChestBlock.getBlockType`).
                let ty = self.vr_block_property(pos, "type").unwrap_or_default();
                let other = match ty.as_str() {
                    "left" => Some(cw_v(bf)),
                    "right" => Some(ccw_v(bf)),
                    _ => None,
                };
                let mut halves = vec![c];
                if let Some(o) = other.filter(|_| n >= 54) {
                    let oc = add(c, o, 1.0);
                    halves = if ty == "right" { vec![c, oc] } else { vec![oc, c] };
                }
                let x = ccw_v(bf);
                let hit = f64::from(CHEST) / 3.0 * 2.2;
                let mut v = Vec::new();
                for (h, hc) in halves.iter().enumerate() {
                    let ht = add(*hc, up, 0.5);
                    for i in 0..27.min(n - h * 27) {
                        let depth = (i / 9 + 3 - row) % 3;
                        let g = grid(i % 9, 3.0 / 16.0);
                        let at = add(add(add(ht, x, g[0]), [-bf[0], 0.0, -bf[2]], g[1]), up, -[0.2, 0.325, 0.45][depth]);
                        v.push(slot(300 + h * 27 + i, at, if depth == 0 { hit } else { 0.0 }, CHEST, Look::Flat(bf), depth == 0));
                    }
                }
                v
            }
            Container::Crafting => {
                let (x, y) = (ccw_v(pf), [-pf[0], 0.0, -pf[2]]);
                let mut v: Vec<_> = (0..9)
                    .map(|i| slot(100 + i, on_top(x, y, grid(i, 3.0 / 16.0)), f64::from(CRAFTING) / 1.5, CRAFTING, Look::Flat(pf), true))
                    .collect();
                // The result: half a block up, spinning, three times the size.
                v.push(slot(200, on_top(x, y, [0.0, 0.0, 0.5]), f64::from(CRAFTING) * 1.5, CRAFTING * 3.0, Look::Spin, false));
                v
            }
            Container::Furnace => {
                // `immersiveFurnace`: the output only while it holds something;
                // `autoCenterFurnaceImmersive` moves the input and output to the middle as they
                // empty; `compatFor3dResourcePacks` puts all 1/16 further out.
                let h = f64::from(FURNACE) / 1.5;
                let s = im_settings();
                let z = if s.compat_3d { 1.0 / 16.0 } else { 0.0 };
                let (input, output) = (self.slot_view(300).is_some(), self.slot_view(302).is_some());
                let (inp, out): (Option<[f64; 2]>, Option<[f64; 2]>) = if s.center_furnace {
                    match (input, output) {
                        (_, false) => (Some([0.0, 0.25]), None),
                        (false, true) => (None, Some([0.0, 0.25])),
                        (true, true) => (Some([-0.25, 0.25]), Some([0.25, 0.25])),
                    }
                } else {
                    (Some([-0.25, 0.25]), output.then_some([0.25, 0.0]))
                };
                let fuel = if s.center_furnace { [0.0, -0.25] } else { [-0.25, -0.25] };
                let mut v = Vec::new();
                if let Some(o) = inp {
                    v.push(slot(300, on_face(bf, [o[0], o[1], z]), h, FURNACE, Look::Upright(bf), true));
                }
                v.push(slot(301, on_face(bf, [fuel[0], fuel[1], z]), h, FURNACE, Look::Upright(bf), true));
                if let Some(o) = out {
                    v.push(slot(302, on_face(bf, [o[0], o[1], z]), h, FURNACE, Look::Upright(bf), false));
                }
                v
            }
            Container::Brewing => {
                let h = f64::from(BREWING) / 1.5;
                let s = |id, x, y| slot(id, on_face(pf, [x, y, 0.0]), h, BREWING, Look::Upright(pf), true);
                // `autoCenterBrewingStandImmersive` lines the middle column up.
                if im_settings().center_brewing {
                    vec![s(300, -0.25, -1.0 / 6.0), s(301, 0.0, -1.0 / 6.0), s(302, 0.25, -1.0 / 6.0), s(303, 0.0, 0.1), s(304, 0.0, 0.35)]
                } else {
                    vec![s(300, -0.25, -1.0 / 6.0), s(301, 0.0, -0.25), s(302, 0.25, -1.0 / 6.0), s(303, 0.0, 0.25), s(304, -0.25, 0.25)]
                }
            }
            Container::Anvil => {
                // `TOP_BLOCK_FACING`, items turned clockwise (`ItemRotationType.CLOCKWISE`).
                let (x, look) = (cw_v(bf), Look::Flat(cw_v(bf)));
                let h = f64::from(ANVIL);
                vec![
                    slot(600, on_top(x, bf, [0.0, -1.0 / 3.0, 0.0]), h, ANVIL, look, true),
                    slot(601, on_top(x, bf, [0.0, 0.0, 0.0]), h, ANVIL, look, true),
                    slot(650, on_top(x, bf, [0.0, 1.0 / 3.0, 0.0]), h, ANVIL, look, false),
                ]
            }
            Container::Smithing => {
                let (x, y) = (ccw_v(pf), [-pf[0], 0.0, -pf[2]]);
                let h = f64::from(ANVIL) / 1.025;
                let mut v: Vec<_> = (0..3)
                    .map(|i| slot(600 + i, on_top(x, y, [(i as f64 - 1.0) / 3.0, 0.0, 0.0]), h, ANVIL, Look::Flat(pf), true))
                    .collect();
                v.push(slot(650, on_top(x, y, [0.0, 0.0, 0.5]), h, ANVIL * 1.5, Look::Spin, false));
                v
            }
            Container::Grindstone => {
                // `HORIZONTAL_BLOCK_FACING_ATTACHED_FLOOR_CEILING_REVERSED` on the floor.
                // Floor / ceiling: facing reversed, y up (down on the ceiling). Wall: x ccw, y the
                // facing, z down from the bottom centre.
                // `grindGrindstone` (VR, `useGrindMotionGrindstoneInVR`): no slots, the wheel is
                // ground by hand instead (`vr_gesture_tick`).
                if im_settings().grind_motion && vr_player().as_ref().is_some_and(|vr| vr.pre.is_some()) {
                    return Vec::new();
                }
                let face = self.vr_block_property(pos, "face").unwrap_or_default();
                let h = f64::from(GRINDSTONE);
                let (at, look, rlook): (Box<dyn Fn([f64; 3]) -> [f64; 3]>, Look, Look) = if face == "wall" {
                    let base = add(c, up, -0.5);
                    (Box::new(move |o: [f64; 3]| add(add(add(base, ccw_v(bf), o[0]), bf, o[1]), up, -o[2])), Look::Upright(bf), Look::FlatDown(bf))
                } else {
                    let f = [-bf[0], 0.0, -bf[2]];
                    let y = if face == "ceiling" { -1.0 } else { 1.0 };
                    (Box::new(move |o: [f64; 3]| add(add(add(add(c, f, 0.5), ccw_v(f), o[0]), up, o[1] * y), f, o[2])), if y < 0.0 { Look::FlatDown(f) } else { Look::Flat(f) }, Look::Upright(f))
                };
                vec![
                    slot(600, at([0.0, 0.5, -0.65]), h, GRINDSTONE, look, true),
                    slot(601, at([0.0, 0.5, -0.35]), h, GRINDSTONE, look, true),
                    slot(650, at([0.0, 0.125, -0.125]), h * 1.5, GRINDSTONE * 2.0, rlook, false),
                ]
            }
            Container::Enchanting => {
                let h = f64::from(ETABLE);
                // `immersiveETable`: the item; lapis comes from the inventory (`ETableHandler`).
                let mut v = vec![slot(600, on_face(pf, [0.0, 0.9, -0.5]), h, ETABLE, Look::Upright(pf), true)];
                // The three offers circle the table, 5 s apart on a 15 s round, bobbing, while an
                // item is in.
                let t = self.started.elapsed().as_secs_f64() * 20.0;
                for i in (0..3).filter(|_| self.slot_view(600).is_some()) {
                    let rad = std::f64::consts::TAU * ((t + 100.0 * i as f64) % 300.0 / 300.0);
                    let bob = (t % 40.0 / 40.0 * std::f64::consts::TAU).sin() * 0.05;
                    v.push(slot(700 + i, on_face(pf, [rad.sin(), 1.25 + bob, rad.cos() - 1.0]), h, ETABLE, Look::Upright(pf), false));
                }
                v
            }
            Container::Beacon => {
                // Pseudo slots 710..716: the six powers in a ring, 716 the upgrade, 717 confirm.
                // `ImmersiveBeacon.tick`: the payment at the player's side of the foot, confirm
                // 0.25 above it, the powers turning on a 0.2 circle (9 s a round) above the block,
                // as many as the pyramid allows; at level 4 regeneration and the upgrade.
                // `areaAboveIsAir`: the 3x3 one and two blocks up must all be replaceable, or
                // nothing shows.
                let clear = (-1..=1).all(|x| {
                    (1..=2).all(|y| {
                        (-1..=1).all(|z| {
                            let state = self.world.block(pos[0] + x, pos[1] + y, pos[2] + z);
                            self.res.facts().get(state).replaceable
                        })
                    })
                });
                if !clear {
                    return Vec::new();
                }
                let b = f64::from(BEACON);
                let lv = cw_v(pf);
                let pay = add(add(c, pf, 0.25 + b / 2.0), up, -0.5 + b / 2.0 + 0.01);
                let mut v = vec![slot(600, pay, b, BEACON, Look::Upright(pf), true)];
                let center = add(c, up, 1.0);
                let shown = add(add(add(center, up, 0.125), lv, -1.0 / 3.0), pf, 0.45);
                let levels = self.beacon_levels();
                let r = 0.2;
                let fp = add(add(add(center, lv, 0.8), up, r), pf, 0.45);
                let flip = pf == [0.0, 0.0, 1.0] || pf == [-1.0, 0.0, 0.0];
                let a = if lv[0] != 0.0 { 0 } else { 2 };
                let rot = |t: f64| {
                    let t = if flip { -t } else { t };
                    let mut p = fp;
                    p[a] = fp[a] + r * t.cos() - r * t.sin();
                    p[1] = fp[1] - r + r * t.sin() + r * t.cos();
                    p
                };
                let n = match levels {
                    0 => 0,
                    1 => 2,
                    2 => 4,
                    _ => 5,
                };
                let r0 = (self.started.elapsed().as_millis() % 9000) as f64 / 9000.0 * std::f64::consts::TAU;
                for e in 0..n {
                    v.push(slot(710 + e, rot(r0 + e as f64 * std::f64::consts::TAU / n as f64), 0.2, 0.2, Look::Face, false));
                }
                if levels >= 4 {
                    if grab_beacon() {
                        // `useGrabBeacon`: regeneration and the upgrade side by side, 0.1 down.
                        let g = add(add(shown, lv, -0.25), up, -0.1);
                        v.push(slot(715, add(g, lv, -0.11), 0.2, 0.2, Look::Face, false));
                        v.push(slot(716, add(g, lv, 0.11), 0.2, 0.2, Look::Face, false));
                    } else {
                        v.push(slot(715, add(shown, lv, -0.25), 0.2, 0.2, Look::Face, false));
                        v.push(slot(716, add(shown, up, -0.25), 0.2, 0.2, Look::Face, false));
                    }
                }
                // Confirm: by the payment, or with `useGrabBeaconInVR` the beacon itself, which a
                // held picture is put into.
                if grab_beacon() {
                    v.push(slot(717, c, 1.002, BEACON, Look::Face, false));
                } else {
                    v.push(slot(717, add(pay, up, b / 2.0 + 0.25), b, BEACON, Look::Face, false));
                }
                v
            }
            // Pseudo slots 740 / 741: the left and right page.
            Container::Lectern => {
                // `CommonBookData.tick`: the page-turn boxes at the page edges.
                let f = lectern_frame(pos, bf);
                let mid = add(f.pos, f.away, TEXT_UP);
                vec![
                    slot(740, add(mid, f.left, PAGE_W * 1.25), 0.2, 0.2, Look::Face, false),
                    slot(741, add(mid, f.right, PAGE_W * 1.25), 0.2, 0.2, Look::Face, false),
                ]
            }
            Container::Bag => {
                // `ImmersiveBag.calculatePositions`: on the bag hand, three rows of the
                // inventory (9..36, the top row level, the others 0.105 down each), the 2x2
                // grid (100..103) and its result (200) beside them; 730 the next row.
                let f = self.vr_bag_frame(open);
                let left = f.right.map(|x| -x);
                let (lo, ro) = (left.map(|x| x * 0.375), f.right.map(|x| x * 0.375));
                let (to, bo) = (f.look.map(|x| x * 0.375 / 4.0), f.look.map(|x| -x * 0.375 / 4.0));
                let z = [0.0; 3];
                let grid = [
                    [lo, to], [z, to], [ro, to],
                    [lo, z], [z, z], [ro, z],
                    [lo, bo], [z, bo], [ro, bo],
                ];
                let up = f.down.map(|x| -x);
                let top = open.page % 3;
                let mut v: Vec<_> = (0..27)
                    .map(|i| {
                        let depth = (i / 9 + 3 - top) % 3;
                        let at = add(add(add(f.top, grid[i % 9][0], 1.0), grid[i % 9][1], 1.0), f.down, 0.105 * depth as f64);
                        slot(9 + i, at, 0.1, BAG, Look::Flat(f.look), true)
                    })
                    .collect();
                let craft = |k: f64| add(add(f.top, f.right, k * 4.0), up, 0.05);
                let (l, r) = (craft(0.3125), craft(0.4375));
                for (i, p) in [add(l, to, 0.625), add(r, to, 0.625), add(l, bo, 0.625), add(r, bo, 0.625)].into_iter().enumerate() {
                    v.push(slot(100 + i, p, 0.1, BAG, Look::Flat(f.look), true));
                }
                v.push(slot(200, add(craft(0.375), up, 0.125), 0.1, BAG, Look::Spin, false));
                v.push(slot(730, add(f.top, f.right, -0.25 * 1.5), 0.1, 0.1, Look::Face, false));
                v
            }
        }
    }

    /// The container immersives' tick: a hand in the block with the trigger opens it hidden;
    /// a hand in a slot with the trigger swaps the held item with it (`sendSwapPacket` and each
    /// handler's `swap`, done with vanilla menu clicks).
    fn vr_container_tick(&mut self, data: VrData) -> horizon_client::Result<()> {
        let hands = [data.controller_pos(0), data.controller_pos(1)];
        let pad = horizon_vr::pad();
        let now = pad.map_or([false; 2], |p| [p.triggers[1] > 0.5, p.triggers[0] > 0.5]);
        let last = match vr_player().as_mut() {
            Some(vr) => {
                let l = vr.immersive.last_trigger;
                vr.immersive.prev_trigger = l;
                vr.immersive.last_trigger = now;
                l
            }
            None => return Ok(()),
        };
        let mut open = self.vr_container_still(open_now(), data.hmd_pos());
        self.vr_gesture_tick(hands, now, &mut open)?;
        let slots = open.map(|o| self.vr_container_layout(o)).unwrap_or_default();
        let im = im_settings();
        let bypass = bypassed(self);
        let mut last_back = vr_player().as_ref().map_or([false; 2], |vr| vr.immersive.bag_reach);
        let mut touch = [false; 2];
        let mut acts = Vec::new();
        for c in 0..2 {
            let h = hands[c];
            let slot = slots.iter().find(|s| contains(&of_size(s.at, [s.hit; 3]), h)).map(|s| s.id);
            let block = h.map(|v| v.floor() as i32);
            // Chests and barrels open by their lids (`ChestLidInteractModule`, the barrel's
            // movement hitbox), not a trigger in the block.
            let on_block = vr_container_kind(&self.vr_block_name(block))
                .filter(|_| !lid_block(&self.vr_block_name(block)))
                .map(|k| (block, k));
            let direct = if slot.is_none() { self.vr_direct_hit(h) } else { None };
            // `ImmersiveHitboxes` BAG_BACK: the off hand behind the back (trigger, as
            // `requireTriggerForBagOpen`, so Vivecraft's backpack swap keeps the plain reach).
            // `swapBagHand`: the main hand reaches for it instead.
            let bag_hand = if im.swap_bag_hand { 0 } else { 1 };
            let back = c == bag_hand && im_on(Im::Bag) && slot.is_none() && on_block.is_none() && {
                use super::vr_immersive_settings::Reach;
                let head = data.hmd_pos();
                let d = data.hmd_dir();
                let flat = [d.x as f64, 0.0, d.z as f64];
                let l = (flat[0] * flat[0] + flat[2] * flat[2]).sqrt().max(1e-6);
                let rel = [h[0] - head[0], h[1] - head[1], h[2] - head[2]];
                let behind = (rel[0] * flat[0] + rel[2] * flat[2]) / l;
                // BEHIND_BACK: the back's box; OVER_SHOULDER: up by the head and behind it.
                let at_back = behind < -0.1 && behind > -0.6 && rel[1] > -0.9 && rel[1] < 0.1;
                let shoulder = behind < -0.05 && rel[1] > -0.15 && rel[1] < 0.3;
                match im.reach {
                    Reach::BehindBack => at_back,
                    Reach::OverShoulder => shoulder,
                    Reach::Both => at_back || shoulder,
                    Reach::None => false,
                }
            };
            // `CrouchMode.BYPASS_IMMERSIVE`: the trigger is the block's own again.
            touch[c] = !bypass && (slot.is_some() || on_block.is_some() || direct.is_some() || back);
            // `requireTriggerForBagOpen` off: reaching there is enough.
            let reached = back && !last_back[c];
            last_back[c] = back;
            if bypass {
                continue;
            }
            if back && (if im.bag_trigger { now[c] && !last[c] } else { reached }) {
                if open.is_some_and(|o| o.kind == Container::Bag) {
                    open = None;
                } else if open.is_none() && self.container.is_none() && self.station.is_none() {
                    let head = data.hmd_pos();
                    let d = data.hmd_dir();
                    let l = ((d.x * d.x + d.z * d.z) as f64).sqrt().max(1e-6);
                    let fwd = [d.x as f64 / l, 0.0, d.z as f64 / l];
                    let mut o = Open::new(head.map(|v| v.floor() as i32), Container::Bag);
                    o.anchor = add(add(head, fwd, 0.45), [0.0, 1.0, 0.0], -0.55);
                    o.fwd = fwd;
                    open = Some(o);
                }
                rumble(c, 500);
                continue;
            }
            if now[c] && !last[c] {
                if let Some(hit) = direct {
                    self.vr_use_on(hit, if c == 0 { Hand::Main } else { Hand::Off })?;
                    rumble(c, 250);
                    continue;
                }
                acts.push((c, slot, on_block));
            }
        }
        for (c, slot, on_block) in acts {
            self.vr_container_act(&mut open, c, slot, on_block)?;
        }
        set_open(open);
        if let Some(vr) = vr_player().as_mut() {
            vr.immersive.touch = touch;
            vr.immersive.bag_reach = last_back;
        }
        Ok(())
    }

    /// Still valid (`AbstractBlockBasedImmersive.shouldTrack`): the menu, the block, in reach
    /// of `head`; else it closes.
    fn vr_container_still(&mut self, mut open: Option<Open>, head: [f64; 3]) -> Option<Open> {
        if let Some(o) = open.as_mut() {
            o.age += 1;
        }
        let o = open?;
        let far = (0..3).map(|i| (head[i] - (o.pos[i] as f64 + 0.5)).powi(2)).sum::<f64>() > 5.0 * 5.0;
        let menu = match o.kind {
            Container::Crafting => self.craft_size == 3,
            Container::Anvil | Container::Smithing | Container::Grindstone | Container::Enchanting | Container::Beacon => {
                self.station.is_some()
            }
            Container::Lectern => self.vr_lectern_book(o.pos).is_some(),
            Container::Bag => self.container.is_none() && self.station.is_none(),
            _ => self.container.is_some(),
        };
        let (far, gone) = if o.kind == Container::Bag {
            let a = o.anchor;
            ((0..3).map(|i| (head[i] - a[i]).powi(2)).sum::<f64>() > 2.0 * 2.0, !menu)
        } else {
            (far, vr_container_kind(&self.vr_block_name(o.pos)) != Some(o.kind) || !menu && o.age > 40)
        };
        if far || gone {
            if o.kind != Container::Bag
                && o.kind != Container::Lectern
                && (self.container.is_some() || self.craft_size == 3 || self.station.is_some())
            {
                self.close_container();
            }
            if o.kind == Container::Lectern && vr_lectern_closed() {
                self.close_container();
            }
            return None;
        }
        open
    }

    /// A press (hand `c`'s trigger, or without VR the use key) on a slot or on a container block.
    fn vr_container_act(
        &mut self,
        open: &mut Option<Open>,
        c: usize,
        slot: Option<usize>,
        on_block: Option<([i32; 3], Container)>,
    ) -> horizon_client::Result<()> {
        match (slot, on_block) {
            (Some(s), _) => {
                if let Some(o) = open.as_mut() {
                    self.vr_container_press(o, s, c);
                    rumble(c, 250);
                }
            }
            (None, Some((pos, kind))) => match *open {
                // `ChestInfo.nextRow`: the trigger on an open chest shows its next nine,
                // then closes it.
                Some(o) if o.pos == pos && kind == Container::Chest && (o.page + 1) * 9 < self.open_container_size().min(27) => {
                    *open = Some(Open { page: o.page + 1, ..o });
                }
                Some(o) if o.pos == pos => {
                    if o.kind != Container::Lectern || vr_lectern_closed() {
                        self.close_container();
                    }
                    *open = None;
                }
                // `ImmersiveLectern`: a server's lectern book comes only with its screen.
                _ if kind == Container::Lectern => {
                    if self.has_singleplayer_server() && self.remote.is_none() {
                        *open = self.vr_lectern_book(pos).map(|_| Open::new(pos, kind));
                    } else {
                        // A server's lectern: its menu, the screen hidden (`vr_lectern_hide`).
                        *HIDE_UNTIL.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some(std::time::Instant::now() + std::time::Duration::from_secs(2));
                        self.vr_immersive_use(pos, c)?;
                        *open = Some(Open::new(pos, kind));
                    }
                }
                _ => {
                    if open.is_some_and(|o| o.kind != Container::Bag && o.kind != Container::Lectern) {
                        self.close_container();
                    }
                    *HIDE_UNTIL.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some(std::time::Instant::now() + std::time::Duration::from_secs(2));
                    self.vr_immersive_use(pos, 0)?;
                    *open = Some(Open::new(pos, kind));
                    rumble(c, 500);
                }
            },
            (None, None) => {}
        }
        Ok(())
    }

    /// ImmersiveMC without VR (its desktop mode): a tick keeps the open container valid.
    pub(crate) fn vr_immersive_desktop_tick(&mut self) {
        if !im_active() || horizon_vr::poses().is_some() {
            return;
        }
        let Some(eye) = self.eye_position() else { return };
        let open = if self.screen == super::Screen::Playing { self.vr_container_still(open_now(), eye) } else { None };
        set_open(open);
    }

    /// The look's ray from the eye (desktop mode's "hand").
    fn vr_desktop_ray(&self) -> Option<([f64; 3], [f64; 3])> {
        // In VR (`rightClickImmersiveInteractionsInVR`) the main hand's laser.
        if let Some(d) = vr_player().as_ref().and_then(|vr| vr.pre) {
            let v = d.controller_dir(0);
            return Some((d.controller_pos(0), [f64::from(v.x), f64::from(v.y), f64::from(v.z)]));
        }
        let eye = self.eye_position()?;
        let (y, p) = (f64::from(self.yaw).to_radians(), f64::from(self.pitch).to_radians());
        Some((eye, [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]))
    }

    /// The slot the desktop look points at, nearest first.
    fn vr_desktop_slot(&self, slots: &[Slot]) -> Option<usize> {
        let (o, d) = self.vr_desktop_ray()?;
        slots
            .iter()
            .filter(|s| s.hit > 0.0)
            .filter_map(|s| ray_box(o, d, 5.0, &of_size(s.at, [s.hit; 3])).map(|t| (t, s.id)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|x| x.1)
    }

    /// `use_with_hand`'s first word (ImmersiveMC's `ClientLogicSubscriber.onClick`): true when
    /// an immersive took the use. Without VR: a slot looked at is pressed, and a supported block
    /// opens as an immersive (crouching keeps its own use). In VR, the laser's use on one does so
    /// only with "Disable Vanilla Interactions".
    pub(crate) fn vr_immersive_use_hook(&mut self) -> horizon_client::Result<bool> {
        if OWN_USE.load(std::sync::atomic::Ordering::Relaxed) || !im_active() || self.screen != super::Screen::Playing {
            return Ok(false);
        }
        let desktop = horizon_vr::poses().is_none();
        let crouch = self.player.as_ref().is_some_and(|p| p.shift_key_down);
        // In VR the laser's use goes to the block, unless vanilla's screens are off or
        // `rightClickImmersiveInteractionsInVR` lets it press the immersives.
        if !desktop && !im_settings().disable_vanilla && !im_settings().right_click_vr || crouch && im_settings().crouch != Crouch::None {
            return Ok(false);
        }
        let now = std::time::Instant::now();
        // `handleRightClick` returns the cooldown while it runs: the use is still taken.
        if COOLDOWN_UNTIL.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|t| now < t) {
            return Ok(true);
        }
        let took = self.vr_immersive_take(desktop)?;
        if took {
            *COOLDOWN_UNTIL.lock().unwrap_or_else(|e| e.into_inner()) = Some(now + std::time::Duration::from_millis(400));
        }
        Ok(took)
    }

    fn vr_immersive_take(&mut self, desktop: bool) -> horizon_client::Result<bool> {
        let mut open = open_now();
        if (desktop || im_settings().right_click_vr)
            && let Some(o) = open
            && let Some(s) = self.vr_desktop_slot(&self.vr_container_layout(o))
        {
            self.vr_container_act(&mut open, 0, Some(s), None)?;
            set_open(open);
            return Ok(true);
        }
        // In VR only `disableVanillaInteractions` makes the laser open the block itself.
        if !desktop && !im_settings().disable_vanilla {
            return Ok(false);
        }
        let Some(hit) = self.pick() else { return Ok(false) };
        let Some(kind) = vr_container_kind(&self.vr_block_name(hit.pos)) else { return Ok(false) };
        self.vr_container_act(&mut open, 0, None, Some((hit.pos, kind)))?;
        set_open(open);
        Ok(true)
    }

    /// The immersives that are a use on a spot of the block, no menu: `immersiveJukebox` (the
    /// disc slot on top: the held disc goes in, or the one in comes out) and
    /// `immersiveChiseledBookshelf` (its six slots on the front: vanilla picks the slot from where
    /// the use lands, `ChiseledBookShelfBlock.getHitSlot`).
    fn vr_direct_hit(&self, h: [f64; 3]) -> Option<super::Hit> {
        let at = h.map(|v| v.floor() as i32);
        // The hitboxes reach out of their block: the hand's block and the ones around it.
        for o in [[0, 0, 0], [0, -1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]] {
            let pos = [at[0] + o[0], at[1] + o[1], at[2] + o[2]];
            let local = [h[0] - pos[0] as f64, h[1] - pos[1] as f64, h[2] - pos[2] as f64];
            match self.vr_block_name(pos).as_str() {
                // `TOP_LITERAL` box at the top's center, 0.125 x 0.125 x 0.625.
                "minecraft:jukebox"
                    if im_on(Im::Jukebox)
                        && (local[0] - 0.5).abs() <= 0.0625
                        && (local[1] - 1.0).abs() <= 0.0625
                        && (local[2] - 0.5).abs() <= 0.3125 =>
                {
                    return Some(super::Hit { pos, face: [0, 1, 0], point: h, inside: true });
                }
                "minecraft:chiseled_bookshelf" if im_on(Im::ChiseledBookshelf) => {
                    let f = dir(&self.vr_block_property(pos, "facing").unwrap_or_default());
                    // `slotOffsets`' boxes cover the front, 0.25 deep, centered on its face.
                    let depth = (0..3).map(|i| f[i] * (local[i] - 0.5)).sum::<f64>();
                    let side = (0..3).all(|i| f[i] != 0.0 || (-0.0..=1.0).contains(&local[i]));
                    if !side || (depth - 0.5).abs() > 0.125 {
                        continue;
                    }
                    let point = std::array::from_fn(|i| if f[i] != 0.0 { pos[i] as f64 + (f[i] + 1.0) / 2.0 } else { h[i] });
                    return Some(super::Hit { pos, face: f.map(|v| v as i32), point, inside: false });
                }
                _ => {}
            }
        }
        None
    }

    /// The book on a lectern of this world (its pages, and the open one).
    fn vr_lectern_book(&self, pos: [i32; 3]) -> Option<(Vec<horizon_client::text::Text>, usize)> {
        let key = (pos[0], pos[1], pos[2]);
        if let Some((k, pages, page)) = hidden_lectern().as_ref()
            && *k == key
            && !pages.is_empty()
        {
            return Some((pages.clone(), *page));
        }
        let Some(horizon_client::containers::BlockEntity::Lectern(l)) = self.world.block_entities.get(&key) else {
            return None;
        };
        let book = l.book.as_ref()?;
        let pages = super::books::view_pages(book.data());
        let page = (l.page.max(0) as usize).min(pages.len().saturating_sub(1));
        Some((pages, page))
    }

    /// A trigger on a slot or a pseudo slot of the open immersive.
    fn vr_container_press(&mut self, o: &mut Open, slot: usize, c: usize) {
        // `setHeldImage`: with grab beacon a power's picture stays in the hand that chose it.
        if (710..=716).contains(&slot) && o.kind == Container::Beacon && grab_beacon() {
            *BEACON_HELD.lock().unwrap_or_else(|e| e.into_inner()) = Some((c, slot));
        }
        match slot {
            // `ImmersiveBag`: the next row of the inventory.
            730 => o.page += 1,
            // `LecternMenu` buttons 1 (previous page) and 2 (next page).
            // ImmersiveMC shows two pages at a time, so a turn moves two.
            740 | 741 => {
                let Some((pages, page)) = self.vr_lectern_book(o.pos) else { return };
                let next = slot == 741;
                if (next && page + 2 >= pages.len()) || (!next && page == 0) {
                    return;
                }
                for _ in 0..if next { 2.min(pages.len() - 1 - page) } else { 2.min(page) } {
                    self.lectern_button((o.pos[0], o.pos[1], o.pos[2]), if next { 2 } else { 1 });
                }
                *TURN.lock().unwrap_or_else(|e| e.into_inner()) = Some((std::time::Instant::now(), next));
            }
            // `BeaconScreen`'s power buttons, as `beacon_click` picks them.
            710..=715 => {
                let e = slot - 710;
                let levels = self.beacon_levels();
                let tier = super::beacon::EFFECTS[e].1;
                let primary = e < 5;
                if tier <= levels.min(if primary { 3 } else { 4 }) && (primary || levels >= 4) {
                    if primary {
                        if o.sel[1] != Some(e) {
                            o.sel[1] = None;
                        }
                        o.sel[0] = Some(e);
                    } else {
                        o.sel[1] = Some(e);
                    }
                }
            }
            716 => {
                if self.beacon_levels() >= 4 && o.sel[0].is_some() {
                    o.sel[1] = o.sel[0];
                }
            }
            717 => {
                // Grab beacon: only with a picture in hand, put into the beacon.
                if grab_beacon() && BEACON_HELD.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
                    return;
                }
                let paid = self.station.as_ref().is_some_and(|s| s.inputs[0].is_some());
                if paid && o.sel[0].is_some() {
                    self.confirm_beacon(o.sel);
                    self.close_container();
                    *BEACON_HELD.lock().unwrap_or_else(|e| e.into_inner()) = None;
                }
            }
            _ => self.vr_container_swap(o.kind, slot, c),
        }
    }

    /// What each pseudo slot says, and the other immersives' labels: (text, where).
    fn vr_immersive_texts(&self, open: Open, slots: &[(usize, [f64; 3])]) -> Vec<(String, [f64; 3])> {
        let mut out = Vec::new();
        let at = |s: usize| slots.iter().find(|x| x.0 == s).map(|x| x.1);
        match open.kind {
            // `immersivemc.immersive.anvil.levels_needed`.
            Container::Anvil => {
                let cost = self.station.as_ref().map_or(0, |s| s.anvil.cost);
                if cost > 0
                    && let Some(p) = at(650)
                {
                    out.push((format!("{cost} levels"), add(p, [0.0, 1.0, 0.0], 0.25)));
                }
            }
            Container::Enchanting => {
                // `textSupplier`: only on the offer looked at or touched, the levels above it and
                // the clue below; "no enchantment" where it has none.
                let layout = self.vr_container_layout(open);
                let looked = self.vr_desktop_slot(&layout);
                let hands = vr_player().as_ref().and_then(|vr| vr.pre).map(|d| [d.controller_pos(0), d.controller_pos(1)]);
                let hovered = |id: usize| {
                    looked == Some(id)
                        || layout.iter().find(|s| s.id == id).is_some_and(|s| hands.is_some_and(|h| h.iter().any(|h| contains(&of_size(s.at, [s.hit; 3]), *h))))
                };
                if let Some(s) = self.station.as_ref() {
                    for i in 0..3 {
                        let cost = s.offers.costs[i];
                        let Some(p) = at(700 + i) else { continue };
                        if !hovered(700 + i) {
                            continue;
                        }
                        if cost <= 0 {
                            let t = self.translate_with_fallback("immersivemc.immersive.etable.no_ench", "No Enchantment!");
                            out.push((t, add(p, [0.0, 1.0, 0.0], -0.33)));
                            continue;
                        }
                        out.push((format!("{cost} ({})", i + 1), add(p, [0.0, 1.0, 0.0], 0.33)));
                        if let Some((id, lvl)) = s.offers.clues[i].as_ref() {
                            let key = format!("enchantment.{}", id.replace(':', "."));
                            out.push((format!("{} {lvl}...?", self.translate_with_fallback(&key, id)), add(p, [0.0, 1.0, 0.0], -0.32)));
                        }
                    }
                }
            }
            // `ImmersiveBeacon.render` draws pictures, no text (`vr_beacon_images`).
            Container::Beacon => {}
            Container::Lectern => {
                // The pages' text is drawn flat on them (`vr_lectern_text`).
            }
            Container::Bag => {
                if let Some(p) = at(730) {
                    out.push((">".into(), p));
                }
            }
            _ => {}
        }
        out
    }

    /// `ChestHandler.swap` / `FurnaceHandler.swap` / `CraftingHandler.swap` as menu clicks: the
    /// hand's stack and the slot's change places; one item goes into a crafting grid; a result
    /// is taken out (shift-click).
    fn vr_container_swap(&mut self, kind: Container, slot: usize, c: usize) {
        use horizon_client::menu::Input;
        let hand = if c == 0 { self.selected as usize } else { 504 };
        let button = if c == 0 { self.selected as i32 } else { 40 };
        let held = self.slot_view(hand).is_some();
        // `ETableHandler.swap` past the item slots: enchant with option `slot - 700`.
        if slot >= 700 {
            // `ETableHandler.swap` pays the lapis out of the inventory: shift-clicked into the
            // table's lapis slot first (`EnchantmentMenu.quickMoveStack`).
            let need = (slot - 700) as u32 + 1;
            if self.slot_view(601).map_or(0, |l| l.count) < need
                && let Some(i) = (0..36).find(|&i| self.slot_view(i).is_some_and(|s| &*s.item == "minecraft:lapis_lazuli"))
            {
                // Pick the stack up, put in one at a time what is missing, put the rest back.
                let have = self.slot_view(601).map_or(0, |l| l.count);
                let mut ops = vec![(Some(i), 0, Input::Pickup)];
                ops.extend((have..need).map(|_| (Some(601), 1, Input::Pickup)));
                ops.push((Some(i), 0, Input::Pickup));
                let screen = std::mem::replace(&mut self.screen, super::Screen::Inventory);
                self.menu_ops(&ops);
                self.screen = screen;
            }
            self.click_enchant(slot - 700);
            return;
        }
        let ops: Vec<(Option<usize>, i32, Input)> = match (kind, slot) {
            (Container::Crafting, 200) | (Container::Furnace, 302) | (_, 650) => {
                vec![(Some(slot), 0, Input::QuickMove)]
            }
            (Container::Crafting, _) if held => {
                vec![(Some(hand), 0, Input::Pickup), (Some(slot), 1, Input::Pickup), (Some(hand), 0, Input::Pickup)]
            }
            // `SwapUtil.handleSwap` merges the same item into the slot: pick up, drop all on the
            // slot (it stacks), put the rest back.
            _ if held
                && self
                    .slot_view(slot)
                    .zip(self.slot_view(hand))
                    .is_some_and(|(s, h)| s.same_item_same_components(&h)) =>
            {
                vec![(Some(hand), 0, Input::Pickup), (Some(slot), 0, Input::Pickup), (Some(hand), 0, Input::Pickup)]
            }
            // `CrouchMode.SWAP_ALL`: standing puts one item in, crouching swaps the stacks.
            _ if held
                && im_settings().crouch == Crouch::SwapAll
                && !self.player.as_ref().is_some_and(|p| p.shift_key_down)
                && self.slot_view(slot).is_none() =>
            {
                vec![(Some(hand), 0, Input::Pickup), (Some(slot), 1, Input::Pickup), (Some(hand), 0, Input::Pickup)]
            }
            _ => vec![(Some(slot), button, Input::Swap)],
        };
        // A server's menu clicks are sent while its screen is up; it is, unseen.
        let screen = std::mem::replace(&mut self.screen, super::Screen::Inventory);
        self.menu_ops(&ops);
        self.screen = screen;
    }

    /// The open container's slot items floating where they are touched.
    pub(crate) fn vr_immersive_geometry(&mut self, camera: [f64; 3], out: &mut Vec<super::Vertex>) {
        let (page, data) = match vr_player().as_ref() {
            Some(vr) => (vr.immersive.book_page, vr.pre),
            None => (0, None),
        };
        let mut texts = Vec::new();
        if let Some(data) = data
            && let Some((c, book)) = (0..2).find_map(|c| self.vr_book_in(c).map(|b| (c, b)))
        {
            let pages = super::books::view_pages(book.data());
            let (anchor, right) = self.vr_book_frame(&data, c);
            let page = page.min(pages.len().saturating_sub(1));
            let text = pages.get(page).map(|t| t.plain()).unwrap_or_default();
            let mut lines = vec![format!("{}/{}", page + 1, pages.len().max(1))];
            lines.extend(wrap(&text, 24).into_iter().take(14));
            for (i, l) in lines.into_iter().enumerate() {
                texts.push((l, add(anchor, [0.0, 1.0, 0.0], 0.5 - 0.035 * i as f64)));
            }
            texts.push(("<".into(), add(anchor, right, -0.2)));
            texts.push((">".into(), add(anchor, right, 0.2)));
        }
        self.vr_draw_texts(camera, texts, 0.004, out);
        // `HeldImageImmersive`: a held map shown big above the hand, facing the head.
        if let Some(data) = data {
            for c in 0..2 {
                let stack = if c == 0 { self.held().cloned() } else { self.offhand.clone() };
                let Some(id) = stack.as_ref().and_then(super::maps::map_id) else { continue };
                let h = data.controller_pos(c);
                let head = data.hmd_pos();
                let at = glam::Vec3::new((h[0] - camera[0]) as f32, (h[1] + 0.3 - camera[1]) as f32, (h[2] - camera[2]) as f32);
                let to = glam::Vec3::new((head[0] - h[0]) as f32, 0.0, (head[2] - h[2]) as f32).normalize_or(glam::Vec3::Z);
                let m = glam::Mat4::from_translation(at)
                    * glam::Mat4::from_quat(glam::Quat::from_rotation_arc(glam::Vec3::Z, to))
                    * glam::Mat4::from_scale(glam::Vec3::splat(1.2));
                let light = horizon_client::block_entity_render::vertex_light(0xFF);
                self.held_map(m, id, light, out);
            }
        }
        // The vanilla lectern book is skipped while ImmersiveMC's own is drawn.
        let lectern = open_now().filter(|o| o.kind == Container::Lectern && self.vr_lectern_book(o.pos).is_some()).map(|o| o.pos);
        *horizon_client::block_entity_render::VR_HIDDEN_LECTERN.lock().unwrap_or_else(|e| e.into_inner()) = lectern;
        let Some(open) = open_now() else { return };
        let slots = self.vr_container_layout(open);
        if lectern.is_some() {
            // `BookDataRenderState.render`: the book model open 1.1, its pages turning.
            let bf = dir(self.vr_block_property(open.pos, "facing").as_deref().unwrap_or("south"));
            let f = lectern_frame(open.pos, bf);
            let o = glam::Vec3::new((f.pos[0] - camera[0]) as f32, (f.pos[1] - camera[1]) as f32, (f.pos[2] - camera[2]) as f32);
            let pose = glam::Mat4::from_translation(o)
                * glam::Mat4::from_rotation_y(-(f.yaw + std::f32::consts::FRAC_PI_2))
                * glam::Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2 + f.pitch);
            let (p1, p2) = match lectern_turn() {
                Some((t, true)) => (0.0, 1.0 - t),
                Some((t, false)) => (t, 1.0),
                None => (0.0, 1.0),
            };
            let at = add(f.pos, [0.0, 1.0, 0.0], 0.2);
            let light = horizon_client::block_entity_render::vertex_light(self.world.light(at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32));
            let mut sink = horizon_client::item_render::WorldSink {
                out: &mut *out,
                light,
                lights: Some(horizon_client::block_entity_render::diffuse_lights(self.nether_lighting())),
                glint: self.glint(),
                tier: 0,
            };
            horizon_client::item_render::gui::submit_world_book(&self.pack.item_renderer, &self.gui.atlas.sprites, pose, 1.1, p1, p2, &mut sink);
            if p1 == 0.0 && p2 == 1.0 {
                self.vr_lectern_text(camera, open.pos, &f, light, out);
            }
        }
        if open.kind == Container::Bag {
            self.vr_backpack_geometry(camera, open, out);
        }
        if open.kind == Container::Beacon {
            self.vr_beacon_images(camera, open, &slots, out);
        }
        // F3+B (`renderHitbox` with entity hitboxes on): every hitbox, in white.
        if self.debug_entry("entity_hitboxes") {
            let mut boxes: Vec<Box3> = slots.iter().filter(|s| s.hit > 0.0).map(|s| of_size(s.at, [s.hit; 3])).collect();
            boxes.extend(self.vr_lid_boxes(open));
            for b in boxes {
                self.vr_outline(camera, b, 0xFFFF_FFFF, out);
            }
            if matches!(self.vr_block_name(open.pos).trim_start_matches("minecraft:"), "chest" | "trapped_chest" | "ender_chest") {
                for b in self.vr_lid_obbs(open.pos) {
                    self.vr_outline_obb(camera, &b, 0xFFFF_FFFF, out);
                }
            }
        }
        let hands = vr_player().as_ref().and_then(|vr| vr.pre).map(|d| [d.controller_pos(0), d.controller_pos(1)]);
        // Without VR the look points at one (desktop mode).
        let looked = if hands.is_none() { self.vr_desktop_slot(&slots) } else { None };
        let hovered: Vec<bool> = slots
            .iter()
            .map(|s| looked == Some(s.id) || hands.is_some_and(|h| h.iter().any(|h| contains(&of_size(s.at, [s.hit; 3]), *h))))
            .collect();
        let tuples: Vec<_> = slots.iter().map(|s| (s.id, s.at)).collect();
        let mut texts = self.vr_immersive_texts(open, &tuples);
        let mut counts = Vec::new();
        // `itemSpins`: `ticksExisted % 100 * 3.6` degrees.
        let spin = (self.started.elapsed().as_secs_f64() * 20.0 % 100.0 * 3.6).to_radians() as f32;
        for (s, &hover) in slots.iter().zip(&hovered) {
            let stack = if s.id >= 703 {
                None
            } else if s.id >= 700 {
                // `setExtraStorageConsumer`: the item (a book as an enchanted book), glinting where
                // that offer is; nothing when the table offers none.
                let costs = self.station.as_ref().map_or([0; 3], |st| st.offers.costs);
                self.slot_view(600).filter(|_| costs.iter().any(|&c| c > 0)).map(|item| {
                    if &*item.item == "minecraft:book" {
                        return horizon_client::items::ItemStack::new("minecraft:enchanted_book", 1);
                    }
                    let mut shown = horizon_client::items::ItemStack::new(&item.item, 1);
                    if costs[s.id - 700] > 0 {
                        let glint = horizon_core::nbt::Tag::compound([("minecraft:enchantment_glint_override", horizon_core::nbt::Tag::Byte(1))]);
                        (shown.damage, shown.extra) = horizon_client::item_data::decode_components(Some(&glint));
                    }
                    shown
                })
            } else {
                self.slot_view(s.id)
            };
            let Some(stack) = stack else { continue };
            let o = glam::Vec3::new((s.at[0] - camera[0]) as f32, (s.at[1] - camera[1]) as f32, (s.at[2] - camera[2]) as f32);
            // `renderItem`: N 0, W 90, S 180, E 270 degrees about Y; UP lays it down 90 about X.
            let yaw = |d: [f64; 3]| glam::Mat4::from_rotation_y((-d[0]).atan2(-d[2]) as f32);
            let fixed = horizon_assets::item_model::DisplayContext::Fixed;
            let (rot, display, text_at) = match s.look {
                Look::Flat(d) => (yaw(d) * glam::Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2), fixed, add(s.at, [0.0, 1.0, 0.0], 0.15)),
                Look::FlatDown(d) => (yaw(d) * glam::Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2), fixed, add(s.at, [0.0, 1.0, 0.0], -0.15)),
                Look::Upright(d) => (yaw(d), fixed, add(s.at, d, 0.15)),
                // `spinSomeImmersiveOutputs` off: the output stands still, turned to the player.
                Look::Spin if !im_settings().spin_outputs => {
                    let to = [-f64::from(o.x), 0.0, -f64::from(o.z)];
                    (yaw([-to[0], 0.0, -to[2]]), fixed, s.at)
                }
                Look::Spin => (glam::Mat4::from_rotation_y(spin), fixed, s.at),
                Look::Face => {
                    let to = [-f64::from(o.x), 0.0, -f64::from(o.z)];
                    (yaw([-to[0], 0.0, -to[2]]), horizon_assets::item_model::DisplayContext::Ground, s.at)
                }
            };
            let size = s.size * if hover { HOVER } else { 1.0 };
            let pose = glam::Mat4::from_translation(o) * glam::Mat4::from_scale(glam::Vec3::splat(size)) * rot;
            // Lit from the air in front of the face or above the top, not the block's inside.
            let lit = match s.look {
                Look::Upright(d) => add(s.at, d, 0.1),
                Look::FlatDown(_) => add(s.at, [0.0, 1.0, 0.0], -0.1),
                _ => add(s.at, [0.0, 1.0, 0.0], 0.1),
            };
            let light = horizon_client::block_entity_render::vertex_light(self.world.light(
                lit[0].floor() as i32,
                lit[1].floor() as i32,
                lit[2].floor() as i32,
            ));
            let state = self.resolve_item(&stack, display, None, 0);
            self.submit_item_world(&state, pose, light, out);
            if stack.count > 1 {
                counts.push((stack.count.to_string(), text_at));
            }
        }
        // Text, as name tags draw it (ImmersiveMC's `renderText`, 0.02; counts at 0.01).
        // A book's lines at its own size (`textStackScaleSize`, 0.0025).
        let unit = if open.kind == Container::Lectern { TEXT_PX as f32 } else { 0.008 };
        self.vr_draw_texts(camera, std::mem::take(&mut texts), unit, out);
        self.vr_draw_texts(camera, counts, 0.004, out);
        self.vr_guide_geometry(camera, &slots, &hovered, out);
    }

    /// `ClientRenderSubscriber.renderItemGuide`: a translucent cube the hitbox's size at each
    /// empty input slot (CUBE), or its outline (OUTLINE); the slot a hand is in shows its
    /// outline in the selected colour.
    fn vr_guide_geometry(&self, camera: [f64; 3], slots: &[Slot], hovered: &[bool], out: &mut Vec<super::Vertex>) {
        use super::vr_immersive_settings::Guide;
        let s = im_settings();
        if s.guide == Guide::Off {
            return;
        }
        let Some(white) = self.gui.atlas.sprites.get("horizon/white").copied() else { return };
        let uv = [(white.u0 + white.u1) / 2.0, (white.v0 + white.v1) / 2.0];
        let light = horizon_client::block_entity_render::vertex_light(0xFF);
        // The guide blends (`RenderTypes.entityTranslucent`).
        self.mark_translucent_entity(out.len(), "");
        let (color, selected, _) = s.guide_colors(self.started.elapsed().as_millis() as u64);
        // ARGB to the vertex's ABGR.
        let abgr = |c: u32| (c & 0xFF00_FF00) | (c >> 16 & 0xFF) | (c & 0xFF) << 16;
        let mut cube = |c: [f64; 3], half: [f64; 3], color: u32| {
            let o = [c[0] - camera[0], c[1] - camera[1], c[2] - camera[2]].map(|v| v as f32);
            let h = half.map(|v| v as f32);
            // Six faces, each from the bottom left round.
            for (axis, sign) in [(0, 1.0f32), (0, -1.0), (1, 1.0), (1, -1.0), (2, 1.0), (2, -1.0)] {
                let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                for (a, b) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    let mut p = o;
                    p[axis] += sign * h[axis];
                    p[u] += a * h[u] * sign;
                    p[v] += b * h[v];
                    out.push(super::Vertex { normal: [0; 4], pos: p, uv, layer: 0, color: abgr(color), light, glint_uv: [0.0, 0.0] });
                }
            }
        };
        for (slot, &hover) in slots.iter().zip(hovered) {
            // Only where an item can go and none is.
            if !slot.input || self.slot_view(slot.id).is_some() {
                continue;
            }
            let size = slot.hit * f64::from(if hover { s.guide_selected_size } else { s.guide_size });
            let r = size / 2.0;
            if hover || s.guide == Guide::Outline {
                // The box's twelve edges, as thin bars (`renderHitbox`'s lines).
                let t = 0.004;
                for i in 0..3 {
                    for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                        let (u, v) = ((i + 1) % 3, (i + 2) % 3);
                        let mut p = slot.at;
                        p[u] += a * r;
                        p[v] += b * r;
                        let mut half = [t; 3];
                        half[i] = r + t;
                        cube(p, half, if hover { selected } else { color });
                    }
                }
            } else {
                cube(slot.at, [r; 3], color);
            }
        }
    }

    /// `ImmersiveBag.render`: `BackpackBundleModel` (the default `bagMode`, BUNDLE) and
    /// `BackpackCraftingModel` beside it, with ImmersiveMC's textures, posed on the bag hand:
    /// half size, turned over, 3 up; the crafting table 0.75 to the side and 0.25 down.
    fn vr_backpack_geometry(&self, camera: [f64; 3], open: Open, out: &mut Vec<super::Vertex>) {
        use horizon_client::block_entity_render::{Paint, draw_part, ModelPart as Part};
        use mod_api::{CubeListBuilder as C, LayerDefinition, MeshDefinition, PartPose};
        // A baked mod-API part as the renderer's (pixels, 0..1 UVs).
        fn convert(p: &mod_api::ModelPart) -> Part {
            Part {
                pose: [p.x, p.y, p.z, p.x_rot, p.y_rot, p.z_rot, p.x_scale, p.y_scale, p.z_scale],
                polygons: p.polygons.iter().map(|q| q.vertices.map(|v| [v.pos[0], v.pos[1], v.pos[2], v.u, v.v])).collect(),
                children: p.children().map(|(n, c)| (n.to_owned(), convert(c))).collect(),
            }
        }
        let mut bundle = MeshDefinition::new();
        let root = bundle.root();
        bundle.add_or_replace_child(
            root,
            "bone",
            C::create()
                .tex_offs(0, 0).add_box([-7.0, -1.0, -7.0], [14.0, 1.0, 14.0])
                .tex_offs(40, 37).add_box([-7.0, -11.0, -7.0], [14.0, 10.0, 1.0])
                .tex_offs(36, 15).add_box([-7.0, -11.0, 6.0], [14.0, 10.0, 1.0])
                .tex_offs(36, 30).add_box([-7.0, -11.0, 7.0], [14.0, 3.0, 1.0])
                .tex_offs(36, 26).add_box([-7.0, -11.0, -8.0], [14.0, 3.0, 1.0])
                .tex_offs(18, 18).add_box([-8.0, -11.0, -8.0], [1.0, 3.0, 16.0])
                .tex_offs(0, 15).add_box([7.0, -11.0, -8.0], [1.0, 3.0, 16.0])
                .tex_offs(26, 37).add_box([6.0, -11.0, -6.0], [1.0, 10.0, 12.0])
                .tex_offs(0, 34).add_box([-7.0, -11.0, -6.0], [1.0, 10.0, 12.0]),
            PartPose::offset_and_rotation(0.0, 35.0, 0.0, 0.0, -1.5708, 0.0),
        );
        let bundle = convert(&LayerDefinition::create(bundle, 128, 128).bake_root());
        // `BackpackModel` / `BackpackLowDetailModel`: the bucket bags, in white wool.
        let bucket = |low: bool| {
            let mut m = MeshDefinition::new();
            let root = m.root();
            let wall = m.add_or_replace_child(root, "wall", C::create(), PartPose::offset(0.0, 24.0, 0.0));
            if low {
                m.add_or_replace_child(
                    wall,
                    "lower",
                    C::create()
                        .tex_offs(42, 13).add_box([-7.0, 0.0, -8.0], [14.0, 11.0, 1.0])
                        .tex_offs(36, 0).add_box([-7.0, 0.0, 7.0], [14.0, 11.0, 1.0])
                        .tex_offs(14, 23).add_box([-8.0, 0.0, -7.0], [1.0, 11.0, 14.0])
                        .tex_offs(0, 13).add_box([7.0, 0.0, -7.0], [1.0, 11.0, 14.0]),
                    PartPose::ZERO,
                );
                m.add_or_replace_child(root, "bb_main", C::create().tex_offs(0, 0).add_box([-7.0, 11.0, -7.0], [14.0, 1.0, 14.0]), PartPose::offset(0.0, 24.0, 0.0));
            } else {
                m.add_or_replace_child(
                    wall,
                    "lower",
                    C::create()
                        .tex_offs(42, 13).add_box([-6.0, 1.0, -7.0], [12.0, 10.0, 1.0])
                        .tex_offs(36, 0).add_box([-6.0, 1.0, 6.0], [12.0, 10.0, 1.0])
                        .tex_offs(14, 23).add_box([-7.0, 1.0, -6.0], [1.0, 10.0, 12.0])
                        .tex_offs(0, 13).add_box([6.0, 1.0, -6.0], [1.0, 10.0, 12.0]),
                    PartPose::ZERO,
                );
                m.add_or_replace_child(
                    wall,
                    "upper",
                    C::create()
                        .tex_offs(3, 3).add_box([-7.0, 0.0, -7.0], [1.0, 1.0, 1.0])
                        .tex_offs(3, 1).add_box([6.0, 0.0, -7.0], [1.0, 1.0, 1.0])
                        .tex_offs(0, 2).add_box([6.0, 0.0, 6.0], [1.0, 1.0, 1.0])
                        .tex_offs(0, 0).add_box([-7.0, 0.0, 6.0], [1.0, 1.0, 1.0])
                        .tex_offs(14, 15).add_box([-6.0, 0.0, -8.0], [12.0, 1.0, 1.0])
                        .tex_offs(14, 13).add_box([-6.0, 0.0, 7.0], [12.0, 1.0, 1.0])
                        .tex_offs(28, 33).add_box([-8.0, 0.0, -6.0], [1.0, 1.0, 12.0])
                        .tex_offs(28, 13).add_box([7.0, 0.0, -6.0], [1.0, 1.0, 12.0]),
                    PartPose::ZERO,
                );
                m.add_or_replace_child(root, "bb_main", C::create().tex_offs(0, 0).add_box([-6.0, 11.0, -6.0], [12.0, 1.0, 12.0]), PartPose::offset(0.0, 24.0, 0.0));
            }
            convert(&LayerDefinition::create(m, 128, 128).bake_root())
        };
        use super::vr_immersive_settings::BagMode;
        let mode = im_settings().bag_mode;
        let (bag, bag_key) = match mode {
            BagMode::Bundle => (bundle, "immersivemc:immersive/bag/nahnotfox_bundle_bag"),
            BagMode::BundleColorable => (bundle, "immersivemc:immersive/bag/nahnotfox_bundle_bag_colorable"),
            BagMode::Original => (bucket(false), "block/white_wool"),
            BagMode::OriginalLowDetail => (bucket(true), "block/white_wool"),
        };
        // `getBackpackColor`: `bagColor` on the colorable bags, else white.
        let tint = if mode.colorable() { im_settings().bag_color } else { 0xFFFFFF };
        let mut table = MeshDefinition::new();
        let root = table.root();
        table.add_or_replace_child(root, "table", C::create().tex_offs(0, 0).add_box([-4.0, -4.0, -4.0], [8.0, 8.0, 8.0]), PartPose::offset(0.0, 24.0, 0.0));
        let table = convert(&LayerDefinition::create(table, 32, 32).bake_root());
        let sprites = &self.gui.atlas.sprites;
        let (Some(bag_tex), Some(table_tex)) = (
            sprites.get(bag_key).or_else(|| sprites.get("horizon/white")).copied(),
            sprites.get("immersivemc:immersive/bag/crafting").copied(),
        ) else {
            return;
        };
        let f = self.vr_bag_frame(open);
        let lit = f.render;
        let light = horizon_client::block_entity_render::vertex_light(self.world.light(lit[0].floor() as i32, lit[1].floor() as i32, lit[2].floor() as i32));
        let lights = horizon_client::block_entity_render::diffuse_lights(self.nether_lighting());
        let g = |v: [f64; 3]| glam::Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32);
        // The hand's frame as Java's yaw / pitch / roll turn it: x left, y up, z forward.
        let left = g(f.right).normalize_or_zero() * -1.0;
        let up = g(f.down) * -1.0;
        let rot = glam::Mat4::from_cols(left.extend(0.0), up.extend(0.0), g(f.look).extend(0.0), glam::Vec4::W);
        let o = g([f.render[0] - camera[0], f.render[1] - camera[1], f.render[2] - camera[2]]);
        let m = glam::Mat4::from_translation(o)
            * glam::Mat4::from_scale(glam::Vec3::splat(0.5))
            * rot
            * glam::Mat4::from_rotation_z(std::f32::consts::PI)
            * glam::Mat4::from_translation(glam::Vec3::new(0.0, -3.0, 0.0));
        let paint = |sprite, tint| Paint { sprite, tint, light, lights, glow: None };
        let none = |_: &str, _: &mut [f32; 9]| {};
        draw_part(&bag, "root", m, &none, paint(bag_tex, tint), out);
        // `leftHanded` (a right-hand bag) puts the table on the other side.
        let side = if im_settings().swap_bag_hand { -0.75 } else { 0.75 };
        draw_part(&table, "root", m * glam::Mat4::from_translation(glam::Vec3::new(side, 0.25, 0.0)), &none, paint(table_tex, 0xFFFFFF), out);
    }

    /// Lines of text at world points, as name tags draw them.
    fn vr_draw_texts(&mut self, camera: [f64; 3], texts: Vec<(String, [f64; 3])>, unit: f32, out: &mut Vec<super::Vertex>) {
        // `textScale`.
        let unit = unit * im_settings().text_scale;
        let light = horizon_client::block_entity_render::vertex_light(0xFF);
        for (text, p) in texts {
            let o = glam::DVec3::new(p[0] - camera[0], p[1] - camera[1], p[2] - camera[2]);
            let lines = [(horizon_client::text::Text::literal(text), 0.0)];
            let patches = self.name_tag_quads(o, &lines, 0xFF, true, 0, light, unit, out);
            self.map_patches.extend(patches);
        }
    }

    /// `AbstractDragImmersive.tick`: a hand moving from the start box into another box drags.
    fn vr_drag_tick(&mut self, data: VrData) -> horizon_client::Result<()> {
        if bypassed(self) {
            return Ok(());
        }
        let hands = [data.controller_pos(0), data.controller_pos(1)];
        // Blocks near either hand (door shapes reach 0.1 out of their block).
        let mut near: Vec<[i32; 3]> = Vec::new();
        for h in hands {
            let b = h.map(|v| v.floor() as i32);
            for d in [[0, 0, 0], [1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
                let p = [b[0] + d[0], b[1] + d[1], b[2] + d[2]];
                if !near.contains(&p) {
                    near.push(p);
                }
            }
        }
        let old = vr_player().as_mut().map(|vr| std::mem::take(&mut vr.immersive.grabbed)).unwrap_or_default();
        let mut kept = Vec::new();
        let mut actions = Vec::new();
        for pos in near {
            let Some(drag) = self.vr_drag_at(pos) else { continue };
            let mut last = old.iter().find(|(p, _)| *p == pos).map_or([-1; 2], |(_, g)| *g);
            for (c, hand) in hands.iter().enumerate() {
                let grabbed = drag.boxes.iter().position(|b| contains(b, *hand)).map_or(-1, |i| i as i8);
                let interactable = Some(grabbed) != drag.non_interactable;
                if last[c] == drag.start && grabbed > -1 && last[c] != grabbed && interactable {
                    actions.push((pos, drag.kind, c, grabbed));
                }
                if interactable {
                    last[c] = grabbed;
                }
            }
            if last != [-1; 2] {
                kept.push((pos, last));
            }
        }
        if let Some(vr) = vr_player().as_mut() {
            vr.immersive.grabbed = kept;
        }
        for (pos, kind, c, new) in actions {
            let uses = match kind {
                DragKind::Lever => 1,
                DragKind::Door | DragKind::Trapdoor => usize::from(new == 1),
                // `SetRepeaterPacket` needs ImmersiveMC's server; a use steps the delay by one.
                DragKind::Repeater => {
                    let now: i8 = self.vr_block_property(pos, "delay").and_then(|d| d.parse().ok()).unwrap_or(1);
                    (new + 1 - now).rem_euclid(4) as usize
                }
            };
            for _ in 0..uses {
                self.vr_immersive_use(pos, c)?;
            }
            if uses > 0 {
                rumble(c, 250);
            }
        }
        Ok(())
    }

    /// ImmersiveMC's `UsePacket`: a use on the block's center, as a click on it would.
    fn vr_immersive_use(&mut self, pos: [i32; 3], c: usize) -> horizon_client::Result<()> {
        let hit = super::Hit {
            pos,
            face: [0, 1, 0],
            point: [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5],
            inside: true,
        };
        OWN_USE.store(true, std::sync::atomic::Ordering::Relaxed);
        let r = self.vr_use_on(hit, if c == 0 { Hand::Main } else { Hand::Off });
        OWN_USE.store(false, std::sync::atomic::Ordering::Relaxed);
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn config_round_trip() {
        let mut b = vec![1];
        b.extend_from_slice(&123i32.to_be_bytes());
        let json = "x".repeat(200);
        put_utf(&mut b, &json);
        assert_eq!(read_config(&b), Some((123, json.clone())));
        let reply = config_reply(123, &json);
        assert_eq!(&reply[..4], &IMC_CONFIG.to_be_bytes());
        assert_eq!(read_config(&reply[4..]), Some((123, json)));
    }
    #[test]
    fn wrap_and_ray() {
        assert_eq!(wrap("aa bb cc", 5), ["aa bb", "cc"]);
        let b = [[1.0, -0.5, -0.5], [2.0, 0.5, 0.5]];
        assert_eq!(ray_box([0.0; 3], [1.0, 0.0, 0.0], 4.0, &b), Some(1.0));
        assert_eq!(ray_box([0.0; 3], [-1.0, 0.0, 0.0], 4.0, &b), None);
        assert!(throwable("minecraft:snowball") && throwable("minecraft:egg") && !throwable("minecraft:pig_spawn_egg"));
    }
    #[test]
    fn closed_door_north_is_at_the_south_edge() {
        let b = side_slab([0, 0, 0], "north");
        assert!(contains(&b, [0.5, 0.5, 0.9]) && !contains(&b, [0.5, 0.5, 0.5]));
        assert_eq!(ccw("north"), "west");
        assert_eq!(cw("west"), "north");
    }
}
