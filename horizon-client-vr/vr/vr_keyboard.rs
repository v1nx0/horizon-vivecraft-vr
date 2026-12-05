//! Visor's VR keyboard (VisorModStudio/Visor, MPL-2.0): `VRKeyboardScreen`'s keys, `KeyboardLayout`,
//! `KeyboardLayouts` and `VROverlayKeyboard`'s show and hide, in Visor Mode. Either trigger types
//! the key its laser points at; held keys repeat after `pressTick` reaches 20 ticks, then every tick.
//! shortcut: drawn on the GUI panel (the half away from the field, as the controller keyboard is),
//! not as Visor's own overlay under the head, and never shown without a screen (Visor's pause
//! menu button, typing into the world with fallback keys); upgrade with a second quad layer.
use horizon_client::hud::{HudAtlas, HudBatch};
use horizon_client::text::Text;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// `KeyboardLayout`: the enum's name, its label and the rows `numbers`, `top`, `home`, `bottom`
/// (normal, with Shift).
type Layout = (&'static str, &'static str, [(&'static str, &'static str); 4]);
pub(crate) const LAYOUTS: [Layout; 9] = [
    ("ENGLISH", "EN", [("`1234567890-=", "~!@#$%^&*()_+"), ("qwertyuiop[]\\", "QWERTYUIOP{}|"), ("asdfghjkl;'", "ASDFGHJKL:\""), ("zxcvbnm,./", "ZXCVBNM<>?")]),
    ("RUSSIAN", "RU", [("ё1234567890-=", "Ё!\"№;%:?*()_+"), ("йцукенгшщзхъ\\", "ЙЦУКЕНГШЩЗХЪ/"), ("фывапролджэ", "ФЫВАПРОЛДЖЭ"), ("ячсмитьбю.", "ЯЧСМИТЬБЮ,")]),
    ("UKRAINIAN", "UA", [("'1234567890-=", "₴!\"№;%:?*()_+"), ("йцукенгшщзхїґ", "ЙЦУКЕНГШЩЗХЇҐ"), ("фівапролджє", "ФІВАПРОЛДЖЄ"), ("ячсмитьбю.", "ЯЧСМИТЬБЮ,")]),
    ("GERMAN", "DE", [("^1234567890ß´", "°!\"§$%&/()=?`"), ("qwertzuiopü+#", "QWERTZUIOPÜ*'"), ("asdfghjklöä", "ASDFGHJKLÖÄ"), ("yxcvbnm,.-", "YXCVBNM;:_")]),
    ("FRENCH", "FR", [("²&é\"'(-è_çà)=", "³1234567890°+"), ("azertyuiop^$*", "AZERTYUIOP¨£µ"), ("qsdfghjklmù", "QSDFGHJKLM%"), ("wxcvbn,;:!", "WXCVBN?./§")]),
    ("SPANISH", "ES", [("º1234567890'¡", "ª!\"·$%&/()=?¿"), ("qwertyuiop`+ç", "QWERTYUIOP^*Ç"), ("asdfghjklñ´", "ASDFGHJKLÑ¨"), ("zxcvbnm,.-", "ZXCVBNM;:_")]),
    ("ITALIAN", "IT", [("\\1234567890'ì", "|!\"£$%&/()=?^"), ("qwertyuiopè+ù", "QWERTYUIOPé*§"), ("asdfghjklòà", "ASDFGHJKLç°"), ("zxcvbnm,.-", "ZXCVBNM;:_")]),
    ("PORTUGUESE", "PT", [("\\1234567890'«", "|!\"#$%&/()=?»"), ("qwertyuiop+´~", "QWERTYUIOP*`^"), ("asdfghjklçº", "ASDFGHJKLÇª"), ("zxcvbnm,.-", "ZXCVBNM;:_")]),
    ("HUNGARIAN", "HU", [("0123456789öüó", "§'\"+!%/=()ÖÜÓ"), ("qwertzuiopőúű", "QWERTZUIOPŐÚŰ"), ("asdfghjkléá", "ASDFGHJKLÉÁ"), ("yxcvbnm,.-í", "YXCVBNM?:_Í")]),
];
/// `KeyboardLayout.fromLangCode`'s prefixes, in `LAYOUTS` order.
const LANG_PREFIXES: [&str; 9] = ["en", "ru", "uk", "de", "fr", "es", "it", "pt", "hu"];

/// `KeyboardLayouts.deserialize`: comma-separated enum names, unknown ones dropped.
pub(crate) fn parse_layouts(raw: &str) -> u16 {
    raw.split(',')
        .filter_map(|p| LAYOUTS.iter().position(|l| l.0.eq_ignore_ascii_case(p.trim())))
        .fold(0, |bits, i| bits | 1 << i)
}
/// `KeyboardLayouts.serialize`.
pub(crate) fn layout_names(bits: u16) -> String {
    (0..LAYOUTS.len()).filter(|i| bits & 1 << i != 0).map(|i| LAYOUTS[i].0).collect::<Vec<_>>().join(",")
}
/// `getEffectiveSelected`: the chosen layouts, the game language's added when Auto Keyboard is on
/// (after English if none is chosen), English when there are none.
fn effective(bits: u16, auto: bool, lang: &str) -> Vec<usize> {
    let mut list: Vec<usize> = (0..LAYOUTS.len()).filter(|i| bits & 1 << i != 0).collect();
    let lang = lang.to_lowercase();
    if let Some(a) = LANG_PREFIXES.iter().position(|p| lang.starts_with(p)).filter(|_| auto)
        && !list.contains(&a)
    {
        if list.is_empty() {
            list.push(0);
        }
        list.push(a);
    }
    if list.is_empty() {
        list.push(0);
    }
    list
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Act {
    Char(char),
    Shift,
    Layout,
    Space,
    Backspace,
    Enter,
    Tab,
    Close,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Cut,
    Copy,
    Paste,
}

struct Key {
    x: f32,
    y: f32,
    w: f32,
    label: String,
    act: Act,
    active: bool,
    /// `usePressTask`: held, it presses again.
    repeat: bool,
}

const H: f32 = 20.0;
/// `cursorBounds`: every key lies in x 0..418, y 10..162 of the 480x270 screen.
const BOUNDS: [f32; 4] = [0.0, 10.0, 418.0, 162.0];
/// `cursorBounds` as x, y, width, height.
const BOUNDS_XYWH: [f32; 4] = [BOUNDS[0], BOUNDS[1], BOUNDS[2] - BOUNDS[0], BOUNDS[3] - BOUNDS[1]];
/// `VRKeyboardScreen`'s size in GUI px.
pub(crate) const SCREEN: [f32; 2] = [480.0, 270.0];

/// `VRKeyboardScreen.init`.
fn keys(layout: usize, shift: bool, many: bool) -> Vec<Key> {
    let (start, gap, kw, small, side, shift_w, lang_w) = (32.0, 2.0, 25.0, 30.0, 35.0, 50.0, 38.0);
    let rows: Vec<Vec<char>> =
        LAYOUTS[layout].2.iter().map(|r| if shift { r.1 } else { r.0 }.chars().collect()).collect();
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    let step = kw + gap;
    let right = start + cols as f32 * step;
    let line = H + gap;
    let mut out = Vec::new();
    let mut add = |x: f32, y: f32, w: f32, label: &str, act: Act, repeat: bool| {
        out.push(Key { x, y, w, label: label.into(), act, active: true, repeat });
    };
    for (r, row) in rows.iter().enumerate() {
        // Integer arithmetic, as Visor's: an odd gap rounds down.
        let x0 = start + (((cols - row.len()) * (kw + gap) as usize) / 2) as f32;
        for (c, &ch) in row.iter().enumerate() {
            add(x0 + c as f32 * step, start + r as f32 * line, kw, &ch.to_string(), Act::Char(ch), true);
        }
    }
    let bottom = start + rows.len() as f32 * line;
    let space_x = start + ((cols - 5) / 2) as f32 * step;
    let shift_label = if shift { "SHIFT" } else { "Shift" };
    add(0.0, start + (rows.len() - 1) as f32 * line, shift_w + if shift { 2.0 } else { 0.0 }, shift_label, Act::Shift, false);
    add(3.0 * (side + gap) + start, start - line, lang_w, LAYOUTS[layout].1, Act::Layout, false);
    add(space_x, bottom, 5.0 * step, " ", Act::Space, true);
    add(right, start, side, "BKSP", Act::Backspace, true);
    add(right, start + 2.0 * line, side, "ENTER", Act::Enter, false);
    add(0.0, start + line, small, "TAB", Act::Tab, false);
    add(0.0, start - line, small, "§cx", Act::Close, false);
    add(0.0, start, small, "ESC", Act::Escape, false);
    let col = |c: f32| c * step + start;
    let cols = cols as f32;
    add(col(cols - 1.0), bottom, kw, "↑", Act::Up, true);
    add(col(cols - 1.0), bottom + line, kw, "↓", Act::Down, true);
    add(col(cols - 2.0), bottom + line, kw, "←", Act::Left, true);
    add(col(cols), bottom + line, kw, "→", Act::Right, true);
    add(start, start - line, side, "CUT", Act::Cut, false);
    add(side + gap + start, start - line, side, "COPY", Act::Copy, false);
    add(2.0 * (side + gap) + start, start - line, side, "PASTE", Act::Paste, false);
    // `languageButton.active = hasMultipleLayouts()`
    for k in &mut out {
        k.active = k.act != Act::Layout || many;
    }
    out
}

#[derive(Clone, Copy)]
struct Placement {
    x: f32,
    y: f32,
    scale: f32,
}

impl Placement {
    fn new(width: f32, height: f32, at_top: bool) -> Self {
        let margin = 2.0;
        let scale = ((width - 2.0 * margin) / BOUNDS[2]).clamp(0.0, 1.0);
        let x = if scale < 1.0 { margin } else { ((width - BOUNDS[2]) / 2.0).floor() };
        let y = if at_top { margin - BOUNDS[1] * scale } else { height - BOUNDS[3] * scale - margin };
        Self { x, y, scale }
    }

    fn local(self, (x, y): (f32, f32)) -> (f32, f32) {
        ((x - self.x) / self.scale, (y - self.y) / self.scale)
    }
}

struct Hand {
    trigger: bool,
    /// The trigger went down on the keyboard: it is the keyboard's until let go.
    captured: bool,
    /// `pressedTask` and when it was pressed, with its last repeat.
    held: Option<(Act, Instant, Instant)>,
}

struct State {
    shown: bool,
    /// Index into the effective layouts.
    layout: usize,
    shift: bool,
    /// The transform from keyboard coordinates to the GUI as last drawn.
    placement: Option<Placement>,
    hands: [Hand; 2],
}
static STATE: Mutex<State> = Mutex::new(State {
    shown: false,
    layout: 0,
    shift: false,
    placement: None,
    hands: [const { Hand { trigger: false, captured: false, held: None } }; 2],
});
fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn layouts() -> Vec<usize> {
    let s = super::vr_settings::vr_settings();
    effective(s.keyboard_layouts, s.keyboard_auto_layout, &horizon_client::lang::code())
}

/// `setVisible(true)`: Shift off, the first layout.
pub(crate) fn show() {
    let mut st = state();
    st.shown = true;
    st.shift = false;
    st.layout = 0;
}
pub(crate) fn hide() {
    let mut st = state();
    st.shown = false;
    st.placement = None;
    for hand in &mut st.hands {
        hand.held = None;
    }
}
pub(crate) fn shown() -> bool {
    state().shown
}

/// Both GUI cursors and triggers, main hand first. Returns main trigger capture and the acts to type.
/// Each act comes with the Shift it was pressed under.
pub(crate) fn frame(cursors: [Option<(f32, f32)>; 2], triggers: [bool; 2]) -> (bool, Vec<(Act, bool)>) {
    let mut st = state();
    st.shown &= super::vr_settings::vr_settings().visor;
    let mut main_taken = false;
    let mut acts = Vec::new();
    // Both hands press the keys as shown this frame: one hand's Shift or layout key changes
    // what the other hits only from the next frame.
    let all = layouts();
    let shown_shift = st.shift;
    let map = keys(all[st.layout % all.len()], shown_shift, all.len() > 1);
    for (i, (cursor, trigger)) in cursors.into_iter().zip(triggers).enumerate() {
        let cursor = st
            .placement
            .filter(|p| st.shown && p.scale > 0.0)
            .zip(cursor)
            .map(|(p, at)| p.local(at));
        let inside = cursor.is_some_and(|(x, y)| {
            (BOUNDS[0]..BOUNDS[2]).contains(&x) && (BOUNDS[1]..BOUNDS[3]).contains(&y)
        });
        let hand = &mut st.hands[i];
        let was = std::mem::replace(&mut hand.trigger, trigger);
        let taken = hand.captured;
        hand.captured &= trigger;
        if i == 0 {
            main_taken = taken;
        }
        if !trigger || !inside {
            hand.held = None;
            continue;
        }
        if !was {
            hand.captured = true;
            if i == 0 {
                main_taken = true;
            }
            let hit = map
                .iter()
                .find(|k| cursor.is_some_and(|at| key_hovered(k, at)));
            if let Some(k) = hit {
                let now = Instant::now();
                // Visor's one `pressedTask`: a new press replaces the other hand's.
                for hand in &mut st.hands {
                    hand.held = None;
                }
                st.hands[i].held = k.repeat.then_some((k.act, now, now));
                match k.act {
                    Act::Shift => st.shift = !st.shift,
                    Act::Layout => st.layout = (st.layout + 1) % all.len(),
                    Act::Close => st.shown = false,
                    act => acts.push((act, shown_shift)),
                }
            }
        } else if let Some((act, since, last)) = hand.held {
            // `tick`: after 20 ticks of `pressTick`, the task runs every tick.
            let now = Instant::now();
            if now - since >= Duration::from_secs(1) && now - last >= Duration::from_millis(50) {
                hand.held = Some((act, since, now));
                acts.push((act, st.shift));
            }
        }
    }
    (main_taken, acts)
}

fn key_hovered(k: &Key, cursor: (f32, f32)) -> bool {
    k.active && horizon_client::ui::hovered(cursor, k.x, k.y, k.w, H)
}

/// The keys, Visor's plain buttons, centred across the GUI at its top or bottom.
pub(crate) fn draw(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    cursors: [Option<(f32, f32)>; 2],
    at_top: bool,
) {
    draw_at(batch, atlas, cursors, Placement::new(batch.width, batch.height, at_top));
}

/// `VRKeyboardScreen`'s 480x270 screen for Visor's own overlay quad (`VROverlayKeyboard`):
/// drawn at the batch's top left, shrunk to fit. `uvs` are where each hand's ray meets the
/// quad (0..1 across and down). Returns the drawn screen's rect in GUI px.
pub(crate) fn draw_overlay(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    uvs: [Option<[f32; 2]>; 2],
    handles: Option<Option<horizon_vr::overlay_drag::Handle>>,
) -> Option<[f32; 4]> {
    if !shown() {
        return None;
    }
    let scale = (batch.width / SCREEN[0]).min(batch.height / SCREEN[1]).min(1.0);
    let (w, h) = (SCREEN[0] * scale, SCREEN[1] * scale);
    let cursors = uvs.map(|uv| uv.map(|[u, v]| (u * w, v * h)));
    let start = batch.vertices.len() as u32;
    draw_at(batch, atlas, cursors, Placement { x: 0.0, y: 0.0, scale });
    // `RenderGuiHelper.drawHandles`, drawn into the keyboard's picture below its keys.
    if let Some(active) = handles
        && let Some(d) = horizon_vr::overlay_drag::draw_handles(SCREEN, BOUNDS_XYWH, SCREEN[1] / SCREEN[0], active)
    {
        let [r, g, b, a] = d.rgba;
        let colour = horizon_client::hud::rgba(r, g, b, a);
        for [x0, y0, x1, y1] in [d.drag, d.resize].into_iter().chain(d.resize_border.into_iter().flatten()) {
            batch.fill(atlas, x0 * scale, y0 * scale, (x1 - x0) * scale, (y1 - y0) * scale, colour);
        }
    }
    let rect = [0.0, 0.0, w / batch.width, h / batch.height];
    *OVERLAY_DRAWN.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((start..batch.vertices.len() as u32, rect));
    Some([0.0, 0.0, w, h])
}

/// What [`draw_overlay`] drew into this frame's HUD batch: its vertices and the screen's rect
/// as fractions of the window, for `Frame::vr_keyboard`.
static OVERLAY_DRAWN: Mutex<Option<(std::ops::Range<u32>, [f32; 4])>> = Mutex::new(None);

pub(crate) fn take_overlay_drawn() -> Option<(std::ops::Range<u32>, [f32; 4])> {
    OVERLAY_DRAWN.lock().unwrap_or_else(|e| e.into_inner()).take()
}

fn draw_at(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    cursors: [Option<(f32, f32)>; 2],
    placement: Placement,
) {
    let mut st = state();
    if !st.shown {
        return;
    }
    st.placement = Some(placement);
    let Placement { x, y, scale } = placement;
    if scale == 0.0 {
        return;
    }
    let cursors = cursors.map(|at| at.map(|at| placement.local(at)));
    let all = layouts();
    let layout = all[st.layout % all.len()];
    let start = batch.vertices.len();
    for k in keys(layout, st.shift, all.len() > 1) {
        let hover = cursors.into_iter().flatten().any(|at| key_hovered(&k, at));
        let label = Text::legacy(&k.label);
        // The narrated (and focusable) box is the scaled one that is drawn.
        let at = |r: [f32; 4]| [x + (r[0] - x) * scale, y + (r[1] - y) * scale, r[2] * scale, r[3] * scale];
        horizon_client::ui::button_as(batch, atlas, x + k.x, y + k.y, k.w, H, &label, k.active, hover, |r| {
            horizon_client::widgets::Narratable::button(label.plain(), at(r), k.active)
        });
    }
    if scale < 1.0 {
        batch.scale_since(start, x, y, scale, scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vr_keyboard_layouts_and_keys() {
        assert_eq!(parse_layouts("english, russian,nope"), 0b11);
        assert_eq!(layout_names(0b11), "ENGLISH,RUSSIAN");
        assert_eq!(effective(0, true, "ru_ru"), vec![0, 1]);
        assert_eq!(effective(0, false, "ru_ru"), vec![0]);
        assert_eq!(effective(1 << 3, true, "de_de"), vec![3]);
        let k = keys(0, false, false);
        let bksp = k.iter().find(|k| k.act == Act::Backspace).unwrap();
        assert_eq!((bksp.x, bksp.y), (383.0, 32.0));
        assert_eq!(Placement::new(480.0, 270.0, true).scale, 1.0);
        for at_top in [false, true] {
            let p = Placement::new(320.0, 240.0, at_top);
            assert_eq!(p.x, 2.0);
            assert!((p.x + BOUNDS[2] * p.scale - 318.0).abs() < 0.001);
            for act in [Act::Escape, Act::Backspace, Act::Enter] {
                let key = k.iter().find(|k| k.act == act).unwrap();
                let x = p.x + (key.x + key.w / 2.0) * p.scale;
                let y = p.y + (key.y + H / 2.0) * p.scale;
                assert!(key_hovered(key, p.local((x, y))));
            }
        }
        let space = k.iter().find(|k| k.act == Act::Space).unwrap();
        assert_eq!((space.x, space.y, space.w), (140.0, 120.0, 135.0));
        // `home` (11 keys) is centred under 13 columns: (2 * 27) / 2 = 27 in.
        assert!(k.iter().any(|k| k.act == Act::Char('a') && k.x == 59.0 && k.y == 76.0));
        assert!(k.iter().all(|k| k.x >= BOUNDS[0] && k.x + k.w <= BOUNDS[2] && k.y >= BOUNDS[1] && k.y + H <= BOUNDS[3]));
    }
}
