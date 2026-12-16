//! Visor's `VRSettingsScreen`: the background panel, the category list (Presets pinned, the rest
//! scrolling), close, back and load-defaults, the Overlays, Addons and Community buttons, and each
//! category's two-column grid of option widgets (`VROptionsSet`, `OptionWidgetEntry`,
//! `OptionBehaviourFactory`, `ButtonImaged`, `SliderWidget`). The options themselves are
//! `vr_settings`' rows: this screen draws and works them as Visor does.

use super::vr_settings::{self as vs, Mirror};
use super::{Game, Screen};
use horizon_client::hud::{HudAtlas, HudBatch, Rect};
use horizon_client::hud_layout::abgr;
use horizon_client::{Result, lang, text::Text, ui};
use horizon_hooks::pages::{Act, Label, Row};
use std::sync::Mutex;

#[path = "visor_settings_parts/bindings.rs"]
mod bindings;

/// `BACKGROUND`'s size: `GuiScaleHelper`'s origin.
const BG_W: f32 = 256.0;
const BG_H: f32 = 159.0;
const CATEGORY_LIST_TOP: i32 = 27;
const CATEGORY_SCROLL_TOP: i32 = 45;
const CATEGORY_SCROLL_HEIGHT: i32 = 88;
const CATEGORY_BUTTON_HEIGHT: i32 = 12;
const CATEGORY_STEP: i32 = 14;
/// `OptionTextures`: the flat colours, and the highlights (ARGB).
const BLACK: u32 = 0xFF0D_0D0D;
const GRAY: u32 = 0xFF22_2222;
const LIGHT_GRAY: u32 = 0xFF96_9696;
const LIGHT_GRAY_2: u32 = 0xFF74_7474;
const HOVERED_HIGHLIGHT: u32 = 0xFF4A_6A88;
const SELECTED_HIGHLIGHT: u32 = 0xFF6B_6B6B;
const WHITE: u32 = 0xFFFF_FFFF;
/// `VRSettingsScreen.INACTIVE_COLOR`, and `VRSettingsBodyHeight.INACTIVE_TEXT`.
const INACTIVE_COLOR: u32 = 0xFF5B_5B5B;
const HEIGHT_INACTIVE: u32 = 0xFF6E_6E6E;

/// `VRSettingsCategory`, in order: the list's buttons.
const CATEGORIES: [(Set, &str); 8] = [
    (Set::Presets, "visor.options.presets.button"),
    (Set::Rendering, "visor.options.rendering.button"),
    (Set::Body, "visor.options.vr_body.button"),
    (Set::Controls, "visor.options.controls.button"),
    (Set::Movement, "visor.options.movement.button"),
    (Set::Immersion, "visor.options.immersion.button"),
    (Set::Gui, "visor.options.gui.button"),
    (Set::World, "visor.options.world.button"),
];

/// A `VROptionsSet`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Set {
    Presets,
    Rendering,
    Effects,
    EyeEffects,
    ThirdPerson,
    MixedReality,
    Body,
    BodySelect,
    BodyHeight,
    Controls,
    Movement,
    Immersion,
    ImmersionAdvanced,
    Gui,
    GuiHotbar,
    KeyboardLayouts,
    World,
    /// `VRSettingsActionSets` and the pages it opens.
    ActionSets,
    Actions,
    ActionBinding,
    CrossBinding,
    CreateAction,
    SelectKey,
}

impl Set {
    /// `getPreviousOptions`: the set a sub-page button opened this from.
    fn previous(self) -> Option<Set> {
        Some(match self {
            Set::Effects => Set::Rendering,
            Set::EyeEffects => Set::Effects,
            Set::ThirdPerson | Set::MixedReality => Set::Rendering,
            Set::BodyHeight | Set::BodySelect => Set::Body,
            Set::ImmersionAdvanced => Set::Immersion,
            Set::GuiHotbar | Set::KeyboardLayouts => Set::Gui,
            Set::ActionSets => Set::Controls,
            Set::Actions => Set::ActionSets,
            Set::ActionBinding | Set::CrossBinding | Set::CreateAction => Set::Actions,
            Set::SelectKey => Set::CreateAction,
            _ => return None,
        })
    }
    /// `canLoadDefaults`.
    fn can_load_defaults(self, world_locked: bool) -> bool {
        match self {
            Set::BodyHeight | Set::BodySelect | Set::Presets => false,
            Set::ActionSets | Set::ActionBinding | Set::CrossBinding | Set::CreateAction | Set::SelectKey => false,
            // `VRSettingsWorld.isEditable`: only with no world loaded.
            Set::World => !world_locked,
            _ => true,
        }
    }
}

/// What an `OptionWidgetEntry` is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Entry {
    /// A `VROptionWidgetType`: `vr_settings`' row.
    Opt(usize),
    /// `VRServerSettings`' option `k` (`VROptionCategory.WORLD`, in order).
    World(u8),
    /// A sub-page button.
    Sub(Set, &'static str),
    /// A plain action button (`OptionWidgetEntry(Runnable)`): presses `vr_settings`' row.
    Action(usize, &'static str),
}

/// A widget placed in a set's grid: column (0 LEFT, 1 RIGHT), row.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cell {
    col: u8,
    row: u8,
    entry: Entry,
}

/// `VROptionsSet.initWidgets`: the entries where they say, then the types alternating
/// LEFT/RIGHT from the entries' count on (`initOptionTypes`; `None` is `EMPTY`).
fn grid(entries: &[Cell], types: &[Option<Entry>]) -> Vec<Cell> {
    let mut out = entries.to_vec();
    for (k, t) in types.iter().enumerate() {
        let i = entries.len() + k;
        if let Some(entry) = *t {
            out.push(Cell { col: (i % 2) as u8, row: (i / 2) as u8, entry });
        }
    }
    out
}

const fn at(col: u8, row: u8, entry: Entry) -> Cell {
    Cell { col, row, entry }
}

fn opts(rows: &[usize]) -> Vec<Option<Entry>> {
    rows.iter().map(|&r| Some(Entry::Opt(r))).collect()
}

/// Each set's widgets.
fn cells(set: Set, s: &vs::VrSettings) -> Vec<Cell> {
    use Entry::{Action, Opt, Sub};
    match set {
        // `VRSettingsRendering` (no Iris, no Distant Horizons).
        Set::Rendering => {
            let mut c = vec![
                at(0, 0, Opt(19)),
                at(1, 0, Sub(Set::Effects, "visor.options.rendering.effects.button")),
                at(1, 1, Opt(vs::GRAPHICS_API_ROW)),
                at(1, 2, Opt(54)),
                at(1, 3, Opt(vs::SCALING_FILTER_ROW)),
            ];
            match s.mirror {
                Mirror::Cropped | Mirror::Single => c.push(at(0, 1, Opt(55))),
                Mirror::ThirdPerson => {
                    c.push(at(0, 1, Sub(Set::ThirdPerson, "visor.options.rendering.third_person.button")))
                }
                Mirror::MixedReality => {
                    c.push(at(0, 1, Sub(Set::MixedReality, "visor.options.rendering.mixed_reality.button")))
                }
                _ => {}
            }
            c
        }
        Set::Effects => vec![
            at(0, 0, Sub(Set::EyeEffects, "visor.options.rendering.effects.eye_effects.button")),
            at(1, 0, Opt(57)),
        ],
        Set::EyeEffects => grid(&[], &opts(&[40, 41, 42, 43])),
        Set::ThirdPerson => vec![
            at(0, 1, Opt(56)),
            at(1, 1, Action(59, "visor.options.rendering.third_person.reposition_camera")),
        ],
        Set::MixedReality => grid(
            &[at(1, 5, Action(59, "visor.options.rendering.third_person.reposition_camera"))],
            &opts(&[64, 63, 62, 61, 60]),
        ),
        // `VRSettingsBody`: Body Select (LEFT, 0) and Height (RIGHT, 0), then the options.
        Set::Body => grid(
            &[
                at(0, 0, Sub(Set::BodySelect, "visor.options.vr_body.select.button")),
                at(1, 0, Sub(Set::BodyHeight, "visor.options.vr_body.height.button")),
            ],
            &opts(&[68, 69, 58]),
        ),
        Set::Controls => vec![at(0, 0, Opt(18)), at(1, 0, Sub(Set::ActionSets, "visor.options.controls.action_sets.button"))],
        Set::Movement => {
            let mut rows = vec![71, 32, 33, 14, 36, 35, 1, 34, 67];
            if s.treadmill_enabled {
                rows.push(74);
            }
            grid(&[], &opts(&rows))
        }
        Set::Immersion => grid(
            &[at(0, 0, Sub(Set::ImmersionAdvanced, "visor.options.immersion.advanced.button"))],
            &opts(&[6, 10, 70, 5, 8, 38, 9, 39]),
        ),
        Set::ImmersionAdvanced => grid(&[], &opts(&[27, 28, 29, 30, 31])),
        Set::Gui => grid(
            &[
                at(0, 0, Sub(Set::KeyboardLayouts, "visor.options.controls.keyboard_layouts.button")),
                at(1, 0, Sub(Set::GuiHotbar, "visor.options.gui.hotbar.button")),
            ],
            &opts(&[vs::SETTINGS_TEXT_SCALE_ROW, 65]),
        ),
        Set::GuiHotbar => grid(&[], &opts(&[50, 51, 52, 53])),
        Set::World => {
            let mut t = vec![None, None];
            t.extend((0..8).map(|k| Some(Entry::World(k))));
            grid(&[], &t)
        }
        // Drawn by their own builders.
        Set::Presets | Set::KeyboardLayouts | Set::BodyHeight | Set::BodySelect => Vec::new(),
        Set::ActionSets | Set::Actions | Set::ActionBinding | Set::CrossBinding | Set::CreateAction | Set::SelectKey => Vec::new(),
    }
}

/// `VROptionWidgetType.WORLD`'s keys.
const WORLD_KEYS: [&str; 8] = [
    "world.two_handed",
    "world.better_swinging",
    "world.roomscale_shield",
    "world.attacks_while_blocking",
    "world.room_crawling",
    "world.room_climbing",
    "world.supported_movement",
    "world.supported_height_mode",
];

/// The screen's state.
struct State {
    set: Set,
    /// The selected category's index.
    category: usize,
    scroll: i32,
    /// The slider being dragged: its widget's index in this frame's list.
    drag: Option<usize>,
    /// The pointer's height when a dragged scrollbar last moved.
    bar_y: f32,
    presets: Presets,
}

/// `VRSettingsPresets`' sub-menu (`BuiltInWidgetSet`, `CustomWidgetSet`, `CreateWidgetSet`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    BuiltIn,
    Custom,
    Create,
}

/// The presets page's widgets' state.
struct Presets {
    tab: Tab,
    /// The selected built-in preset, and custom preset (by id).
    built_in: Option<usize>,
    custom: Option<String>,
    /// `settingTypesList`'s selection (it only shows what the preset saved).
    custom_type: Option<usize>,
    /// `removePressed`: confirm and cancel shown.
    removing: bool,
    /// Scroll of the preset list, the settings-types list and the description box.
    list_scroll: f32,
    types_scroll: f32,
    desc_scroll: f32,
    /// The keyboard layouts list's scroll.
    layouts_scroll: f32,
    /// `CreateWidgetSet`: the chosen kinds (general, overlays), the name and description boxes,
    /// and which has the focus (1 the name, 2 the description).
    create_types: [bool; 2],
    name: Option<ui::EditBox>,
    description: Option<ui::EditBox>,
    focus: u8,
}

static STATE: Mutex<State> = Mutex::new(State {
    set: Set::Presets,
    category: 0,
    scroll: 0,
    drag: None,
    bar_y: 0.0,
    presets: Presets {
        tab: Tab::BuiltIn,
        built_in: None,
        custom: None,
        custom_type: None,
        removing: false,
        list_scroll: 0.0,
        types_scroll: 0.0,
        desc_scroll: 0.0,
        layouts_scroll: 0.0,
        create_types: [false; 2],
        name: None,
        description: None,
        focus: 0,
    },
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// `GuiScaleHelper`.
#[derive(Clone, Copy, Debug)]
struct Scale {
    scale: f32,
    start_x: i32,
    start_y: i32,
}

impl Scale {
    fn compute(w: f32, h: f32) -> Self {
        let scale = (w / BG_W).min(h / BG_H);
        Self {
            scale,
            start_x: ((w - BG_W * scale) / 2.0) as i32,
            start_y: ((h - BG_H * scale) / 2.0) as i32,
        }
    }
    fn x(&self, v: f32) -> i32 {
        self.start_x + java_round(v * self.scale)
    }
    fn y(&self, v: f32) -> i32 {
        self.start_y + java_round(v * self.scale)
    }
    fn size(&self, v: f32) -> i32 {
        java_round(v * self.scale)
    }
}

/// `Math.round(float)`: half up.
fn java_round(v: f32) -> i32 {
    (v + 0.5).floor() as i32
}

/// How a widget looks and acts.
#[derive(Clone, Debug, PartialEq)]
enum Kind {
    /// `ButtonImaged` on a flat texture, text scrolled at `text_scale` or fitted (`dynamic`).
    Button { fill: u32, text: String, color: u32, dynamic: bool, max_scale: f32, selected: bool },
    /// `SliderWidget`: `entries` steps, at `index`; its text fitted when `dynamic`.
    Slider { text: String, color: u32, index: usize, entries: usize, dynamic: bool },
    /// A list row's part, cut off at the list's edge (`enableScissor`).
    Clipped(Box<Kind>, [i32; 4]),
    /// A list's scrollbar, not drawn (its `Thumb` is): a drag scrolls `rate` per pixel, to `max`.
    Bar { rate: f32, max: f32 },
    /// An atlas region of `general.png` (normal, hovered, inactive), outlined when hovered if `lit`.
    Icon { normal: [f32; 4], hovered: [f32; 4], inactive: Option<[f32; 4]>, lit: bool },
    /// A whole sprite of `horizon/visor/settings` (a page's background).
    Image(&'static str),
    /// An overlay's icon: a `namespace:path.png` resource, else the missing icon.
    OvIcon(String),
    /// The HUD as it would show, in small (`OptionsScreenRegion.drawFramebufferPreview`).
    HudPicture,
    /// A `ButtonImaged` with no texture: clickable, not drawn.
    Hotspot,
    /// A `TexturedSelectionList` entry: `ENTRY_TEXTURE`, outlined when hovered or selected.
    Entry { text: String, selected: bool, clip: [i32; 4], fill: u32 },
    /// A `CheckboxList` row: the entry texture, its text, the box on the right.
    Check { text: String, on: bool, clip: [i32; 4], keyboard: bool, fill: u32 },
    /// A list's or box's scroll thumb (`SCROLL_BAR`, `SCROLL_BAR_ACTIVE`).
    Thumb,
    /// `TextBoxEditable`: wrapped text at `scale` in a 4-padded box, scrolled `scroll` lines'
    /// pixels; `field` 2 is the create page's description (editable, with its caret).
    TextBox { text: String, scale: f32, scroll: f32, field: u8 },
    /// The create page's name (`EditBoxImaged` with no texture), red while too short.
    NameBox,
    /// `renderScalableText` with `center` false.
    LabelLeft { text: String, color: u32 },
    /// `PRESETS_BUTTON`'s three textures.
    PresetsTab { text: String, selected: bool },
    /// Text drawn as it is (`Row::Heading`, `Row::Text`).
    Label { text: String, color: u32 },
    /// A flat colour (`TexturesHelper.getColorGuiTexture`).
    Fill(u32),
    /// `ButtonImaged` on a sprite sheet: normal, hovered, selected (or hovered and selected),
    /// inactive (or hovered and selected) regions; `lit` outlines it hovered or selected; text
    /// fitted `pad` in from each side.
    Sheet { sheet: &'static str, tex: [[f32; 4]; 4], lit: bool, selected: bool, text: String, pad: i32 },
    /// `EditBoxImaged`: its texture, its text or hint, the caret while focused.
    Field { text: String, hint: String, fill: u32, focused: bool },
    /// `ColorSampleButton`: ARGB over a checker when see-through, outlined.
    Swatch(u32),
    /// `ColorPickerArea`: saturation across, value down, for a hue; the marker at (s, v).
    Picker { hue: f32, sat: f32, val: f32 },
    /// `ColorPickerStrip` (HUE, vertical) with its knob.
    HueStrip(f32),
    /// A controls page's `EditBoxImaged` (`bindings::draw_box`): 1 name, 2 key, 3 search.
    BindBox { field: u8, hint: String },
    /// `TextBoxEditable` with Visor's text colour and hint (the overlay panel's).
    OvBox { text: String, hint: String, scale: f32, scroll: f32, focused: bool },
}

/// What a widget does when used.
#[derive(Clone, Debug, PartialEq)]
enum Use {
    None,
    Close,
    Back,
    LoadDefaults,
    Overlays,
    Community,
    Category(usize),
    Open(Set),
    /// `vr_settings`' row, pressed or slid.
    Row(usize),
    /// `VRSettingsWorld`'s option.
    World(u8),
    PresetTab(Tab),
    /// `VRSettingsAddonsScreen`.
    Addons,
    /// A keyboard layout's checkbox.
    Layout(usize),
    /// A body type: the full body, or the hands alone.
    Body(bool),
    /// The overlay panel's.
    Ov(OvUse),
    PickBuiltIn(usize),
    PickCustom(String),
    PickType(usize),
    CreateType(usize),
    Apply,
    Folder,
    Remove,
    RemoveConfirm,
    RemoveCancel,
    Confirm,
    Focus(u8),
    /// A list's scrollbar.
    Bar,
    /// A controls page's widget.
    Bind(bindings::BUse),
}

#[derive(Clone, Debug, PartialEq)]
struct Widget {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    kind: Kind,
    active: bool,
    on: Use,
    tooltip: Option<String>,
}

/// `general.png` regions: x, y, w, h.
const CLOSE: [f32; 4] = [208.0, 52.0, 25.0, 25.0];
const BACK: [f32; 4] = [104.0, 0.0, 50.0, 50.0];
const BACK_HOVERED: [f32; 4] = [156.0, 0.0, 50.0, 50.0];
const BACK_INACTIVE: [f32; 4] = [208.0, 0.0, 50.0, 50.0];
const LOAD_DEFAULTS: [f32; 4] = [0.0, 52.0, 50.0, 50.0];
const LOAD_DEFAULTS_HOVERED: [f32; 4] = [52.0, 52.0, 50.0, 50.0];
const LOAD_DEFAULTS_INACTIVE: [f32; 4] = [104.0, 52.0, 50.0, 50.0];
const PRESETS_TAB: [f32; 4] = [0.0, 108.0, 208.0, 51.0];
const PRESETS_TAB_HOVERED: [f32; 4] = [0.0, 159.0, 208.0, 50.0];
const PRESETS_TAB_SELECTED: [f32; 4] = [0.0, 210.0, 208.0, 50.0];

fn tooltip_of(key: &str) -> Option<String> {
    let k = format!("{key}.tooltip");
    let t = lang::get(&k);
    (t != k).then_some(t)
}

fn on_off(on: bool) -> String {
    lang::get(if on { "options.on" } else { "options.off" })
}

fn label_text(l: &Label) -> String {
    match l {
        Label::Key(k) => lang::get(k),
        Label::Value(v) => v.clone(),
    }
}

/// A `ButtonImaged` with `OptionTextures.GRAY_TEXTURE` and the settings text scale.
fn gray(x: i32, y: i32, w: i32, h: i32, text: String, color: u32, ts: f32, on: Use, tooltip: Option<String>) -> Widget {
    Widget {
        x,
        y,
        w,
        h,
        kind: Kind::Button { fill: GRAY, text, color, dynamic: false, max_scale: ts, selected: false },
        active: color == WHITE,
        on,
        tooltip,
    }
}

/// `OptionBehaviourFactory`: a row as its widget.
fn row_widget(row: &Row, idx: usize, x: i32, y: i32, w: i32, h: i32, ts: f32, active: bool, on: Use) -> Option<Widget> {
    let color = if active { WHITE } else { INACTIVE_COLOR };
    let tooltip = |label: &str| tooltip_of(label);
    Some(match row {
        Row::Cycle { label, value } => {
            gray(x, y, w, h, format!("{}: {}", lang::get(label), label_text(value)), color, ts, on, tooltip(label))
        }
        Row::Toggle { label, on: value } => {
            gray(x, y, w, h, format!("{}: {}", lang::get(label), on_off(*value)), color, ts, on, tooltip(label))
        }
        Row::Slider { label, value, text, .. } => {
            let entries = slider_entries(idx);
            Widget {
                x,
                y,
                w,
                h,
                kind: Kind::Slider {
                    text: format!("{}: {}", lang::get(label), label_text(text)),
                    color,
                    index: ((value.clamp(0.0, 1.0) * (entries - 1) as f32).round() as usize).min(entries - 1),
                    entries,
                    dynamic: false,
                },
                active,
                on,
                tooltip: tooltip(label),
            }
        }
        Row::Button { label, active: a, .. } => {
            gray(x, y, w, h, lang::get(label), if *a && active { WHITE } else { INACTIVE_COLOR }, ts, on, tooltip(label))
        }
        Row::Key { label, key } => gray(x, y, w, h, format!("{}: {}", lang::get(label), lang::get(key)), color, ts, on, None),
        Row::Field { label, text, .. } => {
            let t = if text.is_empty() { lang::get(label) } else { text.clone() };
            gray(x, y, w, h, t, color, ts, Use::None, None)
        }
        Row::Heading(t) => Widget {
            x,
            y,
            w,
            h,
            kind: Kind::Label { text: lang::get(t), color: WHITE },
            active: false,
            on: Use::None,
            tooltip: None,
        },
        Row::Text { text, quiet, .. } => Widget {
            x,
            y,
            w,
            h,
            kind: Kind::Label { text: text.clone(), color: if *quiet { LIGHT_GRAY } else { WHITE } },
            active: false,
            on: Use::None,
            tooltip: None,
        },
        _ => return None,
    })
}

/// A slider row's step count (`discreteSlider`'s entries).
fn slider_entries(row: usize) -> usize {
    match row {
        27 | 28 => 51,
        29 => 21,
        30 => 551,
        34 => 20,
        37 => 91,
        48 => super::vr_height::entries(vs::vr_settings().height_imperial).len().max(2),
        51 => 9,
        52 => 6,
        54 => 24,
        56 | 64 => 151,
        74 => 10,
        vs::SETTINGS_TEXT_SCALE_ROW => 12,
        _ => 101,
    }
}

/// The screen's widgets this frame: `repopulateWidgets`' order (close, back, load defaults, the
/// three right buttons, the categories, then the set's).
fn widgets(w: f32, h: f32, world_locked: bool) -> (Scale, Vec<Widget>, i32) {
    let st = state();
    let sc = Scale::compute(w, h);
    let s = vs::vr_settings();
    let ts = s.settings_text_scale;
    let mut out = Vec::new();
    let icon = |x: f32, y: f32, size: f32, normal, hovered, inactive, active, on, tip: &str| Widget {
        x: sc.x(x),
        y: sc.y(y),
        w: sc.size(size),
        h: sc.size(size),
        kind: Kind::Icon { normal, hovered, inactive, lit: on == Use::Close },
        active,
        on,
        tooltip: Some(lang::get(tip)),
    };
    out.push(icon(240.0, 4.0, 10.0, CLOSE, CLOSE, None, true, Use::Close, "visor.button.close"));
    let can_back = st.set.previous().is_some() || (st.set == Set::Presets && st.presets.tab == Tab::Create);
    out.push(icon(38.0, 135.0, 16.0, BACK, BACK_HOVERED, Some(BACK_INACTIVE), can_back, Use::Back, "gui.back"));
    out.push(icon(
        202.0,
        135.0,
        16.0,
        LOAD_DEFAULTS,
        LOAD_DEFAULTS_HOVERED,
        Some(LOAD_DEFAULTS_INACTIVE),
        st.set.can_load_defaults(world_locked),
        Use::LoadDefaults,
        "visor.button.load_defaults",
    ));
    for (k, (key, on)) in [
        ("visor.options.main.overlay_settings", Use::Overlays),
        ("visor.options.main.addons", Use::Addons),
        ("visor.options.main.join_community", Use::Community),
    ]
    .into_iter()
    .enumerate()
    {
        let active = true;
        out.push(Widget {
            x: sc.x(202.0),
            y: sc.y(27.0 + 14.0 * k as f32),
            w: sc.size(50.0),
            h: sc.size(12.0),
            kind: Kind::Button {
                fill: BLACK,
                text: lang::get(key),
                color: if active { WHITE } else { INACTIVE_COLOR },
                dynamic: true,
                max_scale: 1.0,
                selected: false,
            },
            active,
            on,
            tooltip: None,
        });
    }
    // `layoutCategoryButtons`.
    let mut scrollable = 0;
    for (i, (set, key)) in CATEGORIES.iter().enumerate() {
        let selected = i == st.category;
        let (y, visible) = if *set == Set::Presets {
            (CATEGORY_LIST_TOP, true)
        } else {
            let rel = (scrollable - st.scroll) * CATEGORY_STEP;
            scrollable += 1;
            (CATEGORY_SCROLL_TOP + rel, rel >= 0 && rel + CATEGORY_BUTTON_HEIGHT <= CATEGORY_SCROLL_HEIGHT)
        };
        if !visible {
            continue;
        }
        let kind = if *set == Set::Presets {
            Kind::PresetsTab { text: lang::get(key), selected }
        } else {
            Kind::Button { fill: BLACK, text: lang::get(key), color: WHITE, dynamic: true, max_scale: 1.0, selected }
        };
        out.push(Widget {
            x: sc.x(4.0),
            y: sc.y(y as f32),
            w: sc.size(50.0),
            h: sc.size(12.0),
            kind,
            active: true,
            on: Use::Category(i),
            tooltip: None,
        });
    }
    let first_option = out.len();
    let (ox, oy, ow, oh) = (sc.x(56.0), sc.y(27.0), sc.size(144.0), sc.size(124.0));
    let rows = vs::visor_rows();
    let row_of = |i: usize| -> Option<&Row> {
        // The treadmill speed row is absent while the treadmill is off: `ROWS` after it shift.
        let k = if i > 74 && !s.treadmill_enabled { i - 1 } else { i };
        rows.get(k)
    };
    match st.set {
        Set::Presets => preset_widgets(&sc, &st.presets, ts, &mut out),
        Set::KeyboardLayouts => {
            // `VRSettingsKeyboardLayouts`: a checkbox list of every layout, a title, a note.
            let before = out.len();
            out.extend(list_bar((sc.x(57.0), sc.y(43.0), sc.size(142.0), sc.size(90.0)), list_max_scroll(vs::LAYOUT_LABELS.len(), sc.size(90.0)), true));
            let labels: Vec<(String, bool)> =
                vs::LAYOUT_LABELS.iter().enumerate().map(|(i, k)| (lang::get(k), s.keyboard_layouts & (1 << i) != 0)).collect();
            list_rows((sc.x(57.0), sc.y(43.0), sc.size(142.0), sc.size(90.0)), &labels, st.presets.layouts_scroll, true, &[], Use::Layout, &mut out);
            for w in &mut out[before..] {
                if let Kind::Check { keyboard, fill, .. } = &mut w.kind {
                    (*keyboard, *fill) = (true, GRAY);
                }
            }
            let label = |x, y, w, h, key: &str, color| Widget {
                x: sc.x(x),
                y: sc.y(y),
                w: sc.size(w),
                h: sc.size(h),
                kind: Kind::Label { text: lang::get(key), color },
                active: false,
                on: Use::None,
                tooltip: None,
            };
            out.push(label(84.0, 30.0, 86.0, 10.0, "visor.options.controls.keyboard_layouts.title", WHITE));
            out.push(label(60.0, 136.0, 126.0, 8.0, "visor.options.controls.keyboard_layouts.always_enabled", INACTIVE_COLOR));
        }
        Set::BodyHeight => body_height(&sc, &s, ts, &rows, &mut out),
        // `VRSettingsBodySelect`: the body types in two columns, under the title.
        Set::BodySelect => {
            let (x, y, w, h) = (sc.x(57.0), sc.y(43.0), sc.size(142.0), sc.size(90.0));
            let column = (w - LIST_BAR - LIST_PAD_LEFT * 2 - 4) / 2;
            for (i, (id, full)) in [("hands_only", false), ("full_body", true)].into_iter().enumerate() {
                out.push(Widget {
                    x: x + LIST_PAD_LEFT + i as i32 * (column + 4),
                    y: y + LIST_PAD_TOP,
                    w: column,
                    h: LIST_ITEM - LIST_PAD_TOP,
                    kind: Kind::Entry {
                        text: lang::get(&format!("visor.vr_body_type.{id}.name")),
                        selected: s.full_body == full,
                        clip: [x, y, x + w, y + h],
                        fill: GRAY,
                    },
                    active: true,
                    on: Use::Body(full),
                    tooltip: None,
                });
            }
            out.push(Widget {
                x: sc.x(90.0),
                y: sc.y(30.0),
                w: sc.size(74.0),
                h: sc.size(10.0),
                kind: Kind::Label { text: lang::get("visor.options.vr_body.select"), color: WHITE },
                active: false,
                on: Use::None,
                tooltip: None,
            });
        }
        set @ (Set::ActionSets | Set::Actions | Set::ActionBinding | Set::CrossBinding | Set::CreateAction | Set::SelectKey) => {
            bindings::widgets(&sc, set, ts, &mut out)
        }
        set => {
            // `OptionWidgetEntry`: 62 by 10, beside the middle, rows 4 apart.
            let (cw, ch) = (sc.size(62.0), sc.size(10.0));
            let world_editable = !world_locked;
            let server = super::visor_net::server_settings();
            for c in cells(set, &s) {
                let x = if c.col == 0 { ox + (ow / 2 - cw - 5) } else { ox + ow / 2 + 5 };
                let y = 7 + oy + (ch + 4) * i32::from(c.row);
                let widget = match c.entry {
                    Entry::Opt(i) => row_of(i).and_then(|r| row_widget(r, i, x, y, cw, ch, ts, true, Use::Row(i))),
                    Entry::Action(i, key) => Some(gray(x, y, cw, ch, lang::get(key), WHITE, ts, Use::Row(i), None)),
                    Entry::Sub(to, key) => Some(gray(x, y, cw, ch, lang::get(key), WHITE, ts, Use::Open(to), None)),
                    Entry::World(k) => {
                        let key = WORLD_KEYS[usize::from(k)];
                        let full = format!("visor.options.{key}");
                        let value = match k {
                            0 => on_off(server.two_handed),
                            1 => on_off(server.better_swinging),
                            2 => on_off(server.roomscale_shield),
                            3 => on_off(server.attacks_while_blocking),
                            4 => on_off(server.room_crawling),
                            5 => on_off(server.room_climbing),
                            6 => lang::get(supported("SupportedMovement", server.movement)),
                            _ => lang::get(supported("SupportedHeightMode", server.height_mode)),
                        };
                        let color = if world_editable { WHITE } else { INACTIVE_COLOR };
                        let mut w = gray(x, y, cw, ch, format!("{}: {value}", lang::get(&full)), color, ts, Use::World(k), tooltip_of(&full));
                        w.active = world_editable;
                        Some(w)
                    }
                };
                out.extend(widget);
            }
            if set == Set::World {
                // `VRSettingsWorld.onPostRender`'s note.
                let key = if world_editable { "visor.options.world.note.editable" } else { "visor.options.world.note.readonly" };
                out.push(Widget {
                    x: sc.x(56.0),
                    y: sc.y(32.0),
                    w: sc.size(144.0),
                    h: sc.size(7.0),
                    kind: Kind::Label { text: lang::get(key), color: if world_editable { WHITE } else { INACTIVE_COLOR } },
                    active: false,
                    on: Use::None,
                    tooltip: None,
                });
            }
        }
    }
    let _ = oh;
    (sc, out, first_option as i32)
}

fn supported(enum_name: &str, s: super::visor_net::Supported) -> &'static str {
    use super::visor_net::Supported;
    match (enum_name, s) {
        ("SupportedMovement", Supported::First) => "visor.options.enums.SupportedMovement.CONTROLLER",
        ("SupportedMovement", Supported::Second) => "visor.options.enums.SupportedMovement.TELEPORT",
        ("SupportedMovement", Supported::Both) => "visor.options.enums.SupportedMovement.BOTH",
        (_, Supported::First) => "visor.options.enums.SupportedHeightMode.MATCH_MODEL",
        (_, Supported::Second) => "visor.options.enums.SupportedHeightMode.REAL_SIZE",
        (_, Supported::Both) => "visor.options.enums.SupportedHeightMode.BOTH",
    }
}

/// `VRSettingsBodyHeight.initWidgets`.
fn body_height(sc: &Scale, s: &vs::VrSettings, ts: f32, rows: &[Row], out: &mut Vec<Widget>) {
    const PANEL_X: i32 = 58;
    const PANEL_W: i32 = 140;
    const ROW_H: f32 = 10.0;
    const CENTER: i32 = PANEL_X + PANEL_W / 2;
    const GAP: i32 = 2;
    let row_start = |widths: &[i32]| CENTER - (GAP * (widths.len() as i32 - 1) + widths.iter().sum::<i32>()) / 2;
    let mode_allowed = super::visor_net::server_settings().height_mode == super::visor_net::Supported::Both;
    let real = s.height_mode == vs::HeightMode::RealSize;
    let value = |i: usize| match rows.get(i) {
        Some(Row::Cycle { value, .. }) => label_text(value),
        Some(Row::Toggle { on, .. }) => on_off(*on),
        _ => String::new(),
    };
    let name = |i: usize| lang::get(match rows.get(i) {
        Some(Row::Cycle { label, .. } | Row::Toggle { label, .. } | Row::Slider { label, .. }) => label,
        _ => "",
    });
    // `styledButton`: fitted text up to the settings scale.
    let button = |x: i32, y: i32, w: i32, text: String, active: bool, on: Use, key: &str| Widget {
        x: sc.x(x as f32),
        y: sc.y(y as f32),
        w: sc.size(w as f32),
        h: sc.size(ROW_H),
        kind: Kind::Button {
            fill: GRAY,
            text,
            color: if active { WHITE } else { HEIGHT_INACTIVE },
            dynamic: true,
            max_scale: ts,
            selected: false,
        },
        active,
        on,
        tooltip: tooltip_of(key),
    };
    let start = PANEL_X + (PANEL_W - PANEL_W / 2) / 2;
    // Without `BOTH` the server's mode shows, fixed.
    let mode_text = if mode_allowed {
        format!("{}: {}", name(44), value(44))
    } else {
        let forced = match super::visor_net::server_settings().height_mode {
            super::visor_net::Supported::Second => "visor.options.enums.HeightMode.REAL_SIZE",
            _ => "visor.options.enums.HeightMode.MATCH_MODEL",
        };
        format!("{}: {}", name(44), lang::get(forced))
    };
    out.push(button(start, 32, PANEL_W / 2, mode_text, mode_allowed, Use::Row(44), "visor.options.vr_body.height.mode"));
    out.push(button(
        start,
        46,
        PANEL_W / 2,
        format!("{}: {}", name(45), value(45)),
        !real,
        Use::Row(45),
        "visor.options.vr_body.height.adjustment",
    ));
    let (slider_w, units_w) = (PANEL_W / 2, 18);
    let x2 = row_start(&[slider_w, units_w]);
    let entries = slider_entries(48);
    let index = match rows.get(48) {
        Some(Row::Slider { value, .. }) => ((value.clamp(0.0, 1.0) * (entries - 1) as f32).round() as usize).min(entries - 1),
        _ => 0,
    };
    let height_text = match rows.get(48) {
        Some(Row::Slider { text, .. }) => label_text(text),
        _ => String::new(),
    };
    out.push(Widget {
        x: sc.x(x2 as f32),
        y: sc.y(60.0),
        w: sc.size(slider_w as f32),
        h: sc.size(ROW_H),
        kind: Kind::Slider {
            text: format!("{}: {height_text}", name(48)),
            color: if s.height_auto { HEIGHT_INACTIVE } else { WHITE },
            index,
            entries,
            dynamic: false,
        },
        active: !s.height_auto,
        on: Use::Row(48),
        tooltip: tooltip_of("visor.options.vr_body.height.standing"),
    });
    out.push(button(x2 + slider_w + GAP, 60, units_w, value(46), true, Use::Row(46), "visor.options.vr_body.height.units"));
    let (auto_w, measure_w) = (60, 40);
    let x3 = row_start(&[auto_w, measure_w]);
    out.push(button(x3, 74, auto_w, format!("{}: {}", name(47), value(47)), true, Use::Row(47), "visor.options.vr_body.height.auto"));
    let measure = match super::vr_height::measure_seconds_left() {
        Some(left) => Text::translate("visor.messages.height_measure_countdown", &[Text::literal(&left.to_string())]).plain(),
        None => lang::get("visor.options.vr_body.height.measure.button"),
    };
    out.push(button(x3 + auto_w + GAP, 74, measure_w, measure, true, Use::Row(49), ""));
}

/// An atlas sub-region of `horizon/visor/settings/<name>`.
fn region(atlas: &HudAtlas, name: &str, [x, y, w, h]: [f32; 4]) -> Option<Rect> {
    let r = *atlas.sprites.get(&format!("horizon/visor/settings/{name}"))?;
    let (du, dv) = ((r.u1 - r.u0) / r.w as f32, (r.v1 - r.v0) / r.h as f32);
    Some(Rect {
        u0: r.u0 + x * du,
        v0: r.v0 + y * dv,
        u1: r.u0 + (x + w) * du,
        v1: r.v0 + (y + h) * dv,
        w: w as u32,
        h: h as u32,
    })
}

/// Text with no shadow at `scale`, its top left at `(x, y)`.
fn text_at(batch: &mut HudBatch, atlas: &HudAtlas, text: &str, x: f32, y: f32, scale: f32, color: u32) {
    let start = batch.vertices.len();
    batch.text(atlas, text, 0.0, 0.0, color, false);
    for v in &mut batch.vertices[start..] {
        v.pos = [x + v.pos[0] * scale, y + v.pos[1] * scale];
    }
}

/// `GuiHelper.renderScalableText`, centred.
fn scalable(batch: &mut HudBatch, atlas: &HudAtlas, text: &str, color: u32, (x, y, w, h): (i32, i32, i32, i32), max: f32) {
    if text.is_empty() {
        return;
    }
    let tw = HudBatch::text_width(atlas, text);
    let scale = max.min((w as f32 / tw).min(h as f32 / 9.0));
    let dx = x as f32 + (w as f32 - tw * scale) * 0.5;
    let dy = y as f32 + (h as f32 - 9.0 * scale) * 0.5;
    // The text is drawn at the rounded place inside a pose scaled about the exact one.
    text_at(batch, atlas, text, dx + (dx.round() - dx) * scale, dy + (dy.round() - dy) * scale, scale, color);
}

/// `GuiHelper.renderScrollableText`, centred: too wide, it slides to and fro in its box.
fn scrollable(batch: &mut HudBatch, atlas: &HudAtlas, text: &str, color: u32, (x, y, w, h): (i32, i32, i32, i32), scale: f32) {
    if text.is_empty() {
        return;
    }
    let tw = HudBatch::text_width(atlas, text);
    if scale == 1.0 && tw <= w as f32 {
        // Whole pixels, and nothing cut off.
        text_at(batch, atlas, text, (x + (w - tw as i32) / 2) as f32, (y + (h - 9) / 2) as f32, 1.0, color);
        return;
    }
    let (area_w, area_h) = (w as f32 / scale, h as f32 / scale);
    let ty = if scale == 1.0 { (y + (h - 9) / 2) as f32 } else { y as f32 + ((area_h - 9.0) / 2.0).round() * scale };
    let start = batch.vertices.len();
    if tw * scale <= w as f32 {
        let tx = x as f32 + ((area_w - tw) / 2.0).round() * scale;
        text_at(batch, atlas, text, tx, ty, scale, color);
    } else {
        let overflow = tw * scale - w as f32;
        let d = millis() as f64 / 1000.0;
        let e = (f64::from(overflow) * 0.5).max(3.0);
        let f = ((std::f64::consts::PI / 2.0) * ((std::f64::consts::PI * 2.0) * d / e).cos()).sin() / 2.0 + 0.5;
        let offset = (f * f64::from(overflow)) as f32;
        text_at(batch, atlas, text, x as f32 - offset, ty, scale, color);
    }
    batch.clip_since(start, x as f32, y as f32, (x + w) as f32, (y + h) as f32);
}

/// `Util.getMillis`.
fn millis() -> u64 {
    static ORIGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    ORIGIN.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

/// `AtumColor.lighten(0.25)`.
fn lighten(argb: u32) -> u32 {
    let [a, r, g, b] = argb.to_be_bytes();
    let l = |c: u8| (f32::from(c) + (255.0 - f32::from(c)) * 0.25).round() as u8;
    u32::from_be_bytes([a, l(r), l(g), l(b)])
}

/// `drawHighlight`: a 0.65-thick outline, its corners lighter.
fn highlight(batch: &mut HudBatch, atlas: &HudAtlas, (x, y, w, h): (i32, i32, i32, i32), base: u32, corner: u32) {
    let s = 0.65;
    let (x0, y0, x1, y1) = (x as f32, y as f32, (x + w) as f32, (y + h) as f32);
    let (b, c) = (abgr(base), abgr(corner));
    batch.fill(atlas, x0, y0, x1 - x0, s, b);
    batch.fill(atlas, x0, y1 - s, x1 - x0, s, b);
    let inner = (y1 - y0 - 2.0 * s).max(0.0);
    if inner > 0.0 {
        batch.fill(atlas, x0, y0 + s, s, inner, b);
        batch.fill(atlas, x1 - s, y0 + s, s, inner, b);
    }
    for (cx, cy) in [(x0, y0), (x1 - s, y0), (x0, y1 - s), (x1 - s, y1 - s)] {
        batch.fill(atlas, cx, cy, s, s, c);
    }
}

/// Draws `list` (each widget's look, hover and tooltip).
fn draw_list(batch: &mut HudBatch, atlas: &HudAtlas, cursor: (f32, f32), list: &[Widget], drag: Option<usize>) {
    let mut tip = None;
    for (i, w) in list.iter().enumerate() {
        let hovered = over(cursor, w);
        let bx = (w.x, w.y, w.w, w.h);
        match &w.kind {
            Kind::Icon { normal, hovered: hov, inactive, lit } => {
                let r = if !w.active { inactive.unwrap_or(*normal) } else if hovered { *hov } else { *normal };
                if let Some(r) = region(atlas, "general", r) {
                    batch.rect_uv(w.x as f32, w.y as f32, w.w as f32, w.h as f32, r, u32::MAX);
                }
                if *lit && hovered {
                    highlight(batch, atlas, bx, HOVERED_HIGHLIGHT, lighten(HOVERED_HIGHLIGHT));
                }
            }
            Kind::PresetsTab { text, selected } => {
                let r = if *selected { PRESETS_TAB_SELECTED } else if hovered { PRESETS_TAB_HOVERED } else { PRESETS_TAB };
                if let Some(r) = region(atlas, "general", r) {
                    batch.rect_uv(w.x as f32, w.y as f32, w.w as f32, w.h as f32, r, u32::MAX);
                }
                scalable(batch, atlas, text, WHITE, (w.x + 2, w.y + 2, w.w - 4, w.h - 4), 1.0);
            }
            Kind::Button { fill, text, color, dynamic, max_scale, selected } => {
                batch.fill(atlas, w.x as f32, w.y as f32, w.w as f32, w.h as f32, abgr(*fill));
                // `WidgetInfoButtonImaged.drawHighlight`.
                let (base, corner) = if !w.active {
                    (*selected).then_some((SELECTED_HIGHLIGHT, lighten(SELECTED_HIGHLIGHT))).unzip()
                } else if *selected {
                    if hovered { (Some(LIGHT_GRAY), Some(LIGHT_GRAY)) } else { (Some(SELECTED_HIGHLIGHT), Some(lighten(SELECTED_HIGHLIGHT))) }
                } else if hovered {
                    (Some(HOVERED_HIGHLIGHT), Some(lighten(HOVERED_HIGHLIGHT)))
                } else {
                    (None, None)
                };
                if let (Some(base), Some(corner)) = (base, corner) {
                    highlight(batch, atlas, bx, base, corner);
                }
                // `textPosOffset` (2, 2), `textSizeOffset` (-4, -4).
                let inner = (w.x + 2, w.y + 2, w.w - 4, w.h - 4);
                if *dynamic {
                    scalable(batch, atlas, text, *color, inner, *max_scale);
                } else {
                    scrollable(batch, atlas, text, *color, inner, *max_scale);
                }
            }
            Kind::Slider { text, color, index, entries, dynamic } => {
                batch.fill(atlas, w.x as f32, w.y as f32, w.w as f32, w.h as f32, abgr(GRAY));
                let knob = 6;
                let kx = knob_x(w, *index, *entries, knob);
                let knob_hover = w.active && ui::hovered(cursor, kx as f32, w.y as f32, knob as f32, w.h as f32);
                batch.fill(atlas, kx as f32, w.y as f32, knob as f32, w.h as f32, abgr(if w.active { LIGHT_GRAY } else { LIGHT_GRAY_2 }));
                if knob_hover || drag == Some(i) {
                    highlight(batch, atlas, (kx, w.y, knob, w.h), HOVERED_HIGHLIGHT, lighten(HOVERED_HIGHLIGHT));
                }
                if *dynamic {
                    scalable(batch, atlas, text, *color, bx, 1.0);
                } else {
                    scrollable(batch, atlas, text, *color, bx, vs::vr_settings().settings_text_scale);
                }
            }
            Kind::Label { text, color } => {
                // `renderScalableText` for the world note; page text wraps in its row.
                scalable(batch, atlas, text, *color, bx, 1.0);
            }
            Kind::LabelLeft { text, color } => {
                let tw = HudBatch::text_width(atlas, text);
                let scale = (w.w as f32 / tw).min(w.h as f32 / 9.0).min(1.0);
                text_at(batch, atlas, text, w.x as f32, w.y as f32, scale, *color);
            }
            Kind::Image(name) => {
                if let Some(r) = atlas.sprites.get(&format!("horizon/visor/settings/{name}")).copied() {
                    batch.rect_uv(w.x as f32, w.y as f32, w.w as f32, w.h as f32, r, u32::MAX);
                }
            }
            Kind::OvIcon(path) => {
                let start = batch.vertices.len();
                let (x, y, side) = (w.x as f32, w.y as f32, w.w as f32);
                if path.ends_with(".png") {
                    let name = if path.contains(':') { path.clone() } else { format!("minecraft:{path}") };
                    batch.picture(atlas, &name, x, y, side, side, u32::MAX);
                }
                // Visor's own pictures are not in a resource pack here.
                let name = if path == VISOR_ICON_PATH { "icon" } else { "overlays_missing_icon" };
                if batch.vertices.len() == start
                    && let Some(r) = atlas.sprites.get(&format!("horizon/visor/settings/{name}")).copied()
                {
                    batch.rect_uv(x, y, side, side, r, u32::MAX);
                }
            }
            Kind::HudPicture => {
                // Over a world in VR the panel shows the menu alone: the HUD was drawn for this.
                let moved = horizon_vr::gui_open() && horizon_vr::panel_clear_wanted();
                let at = [w.x, w.y, w.w, w.h].map(|v| v as f32);
                batch.hud_picture(at, super::vr_render::visor_chat_drawn(), moved);
            }
            Kind::Hotspot | Kind::Bar { .. } => {}
            Kind::Clipped(kind, clip) => {
                let start = batch.vertices.len();
                let part = Widget { kind: (**kind).clone(), tooltip: None, ..w.clone() };
                draw_list(batch, atlas, if hovered { cursor } else { (-1.0e4, -1.0e4) }, &[part], None);
                batch.clip_since(start, clip[0] as f32, clip[1] as f32, clip[2] as f32, clip[3] as f32);
            }
            Kind::Thumb => {
                let held = drag.and_then(|d| list.get(d)).is_some_and(|w| matches!(w.kind, Kind::Bar { .. }));
                // `SCROLL_BAR_ACTIVE`.
                batch.fill(atlas, w.x as f32, w.y as f32, w.w as f32, w.h as f32, abgr(if held { 0xFFBE_BEBE } else { SCROLL_BAR }));
            }
            Kind::Entry { text, selected, clip, fill } => {
                let start = batch.vertices.len();
                batch.fill(atlas, w.x as f32, w.y as f32, w.w as f32, w.h as f32, abgr(*fill));
                // `highlight(HOVERED, SELECTED)`: hovered and selected is SELECTED too.
                if *selected {
                    highlight(batch, atlas, bx, SELECTED_HIGHLIGHT, lighten(SELECTED_HIGHLIGHT));
                } else if hovered {
                    highlight(batch, atlas, bx, HOVERED_HIGHLIGHT, lighten(HOVERED_HIGHLIGHT));
                }
                scalable(batch, atlas, text, WHITE, (w.x + 4, w.y, w.w - 8, w.h), 1.0);
                batch.clip_since(start, clip[0] as f32, clip[1] as f32, clip[2] as f32, clip[3] as f32);
            }
            Kind::Check { text, on, clip, keyboard, fill } => {
                let start = batch.vertices.len();
                let cb = w.h;
                // `checkboxLeftSided`: the keyboard layouts list has the box first.
                let (icon_x, text_x, text_w) = if *keyboard {
                    let icon_x = w.x + 5;
                    let text_x = icon_x + cb + 5;
                    (icon_x, text_x, w.w - (text_x - w.x) - 5)
                } else {
                    let text_x = w.x + 5;
                    let icon_x = w.x + w.w - 5 - cb;
                    (icon_x, text_x, icon_x - text_x - 5)
                };
                let (sheet, tex) = if *keyboard {
                    // `SettingsTextures.CHECKBOX_BUTTON*` on `overlays/settings/general_1.png`.
                    ("overlays_general_1", match (*on, hovered) {
                        (true, true) => [88.0, 125.0, 12.0, 12.0],
                        (true, false) => [88.0, 112.0, 12.0, 12.0],
                        (false, true) => [75.0, 125.0, 12.0, 12.0],
                        (false, false) => [75.0, 112.0, 12.0, 12.0],
                    })
                } else {
                    ("general", match (*on, hovered) {
                        (true, true) => CHECKBOX_HOVERED_SELECTED,
                        (true, false) => CHECKBOX_SELECTED,
                        (false, true) => CHECKBOX_HOVERED,
                        (false, false) => CHECKBOX,
                    })
                };
                if let Some(r) = region(atlas, sheet, tex) {
                    batch.rect_uv(icon_x as f32, w.y as f32, cb as f32, cb as f32, r, u32::MAX);
                }
                batch.fill(atlas, text_x as f32, w.y as f32, text_w as f32, w.h as f32, abgr(*fill));
                let pad = (w.h - 9) / 2;
                scalable(batch, atlas, text, WHITE, (text_x + 4, w.y + pad, text_w - 8, w.h - pad), 1.0);
                batch.clip_since(start, clip[0] as f32, clip[1] as f32, clip[2] as f32, clip[3] as f32);
            }
            Kind::Swatch(argb) => {
                let (x, y, ww, hh) = (w.x, w.y, w.w, w.h);
                if argb >> 24 < 255 {
                    checker(batch, atlas, (x, y, ww, hh));
                }
                batch.fill(atlas, x as f32, y as f32, ww as f32, hh as f32, abgr(*argb));
                border(batch, atlas, (x, y, ww, hh), if hovered && w.active { 0xFFBB_BBBB } else { 0xFF00_0000 });
            }
            Kind::Picker { hue, sat, val } => {
                let (x, y, ww, hh) = (w.x, w.y, w.w, w.h);
                for c in 0..ww {
                    let s = if ww == 1 { 0.0 } else { c as f32 / (ww - 1) as f32 };
                    batch.fill_gradient(atlas, ((x + c) as f32, y as f32, 1.0, hh as f32), abgr(hsv_argb(*hue, s, 1.0, 255)), abgr(0xFF00_0000));
                }
                border(batch, atlas, (x, y, ww, hh), 0xFF00_0000);
                let (cx, cy) = (x + (sat * (ww - 1) as f32).round() as i32, y + ((1.0 - val) * (hh - 1) as f32).round() as i32);
                let l = (cx - 3).clamp(x, x + ww - 1);
                let t = (cy - 3).clamp(y, y + hh - 1);
                let r = (cx + 4).clamp(x + 1, x + ww);
                let b = (cy + 4).clamp(y + 1, y + hh);
                outline(batch, atlas, (l, t, r - l, b - t), 0xFF00_0000);
                if r - l > 2 && b - t > 2 {
                    outline(batch, atlas, (l + 1, t + 1, r - l - 2, b - t - 2), WHITE);
                }
            }
            Kind::HueStrip(progress) => {
                let (x, y, ww, hh) = (w.x, w.y, w.w, w.h);
                for seg in 0..6 {
                    let from = (hh as f32 * seg as f32 / 6.0).round() as i32;
                    let to = (hh as f32 * (seg + 1) as f32 / 6.0).round() as i32;
                    if to > from {
                        let (a, b) = (hsv_argb(seg as f32 / 6.0, 1.0, 1.0, 255), hsv_argb((seg + 1) as f32 / 6.0, 1.0, 1.0, 255));
                        batch.fill_gradient(atlas, (x as f32, (y + from) as f32, ww as f32, (to - from) as f32), abgr(a), abgr(b));
                    }
                }
                border(batch, atlas, (x, y, ww, hh), 0xFF00_0000);
                let ky = y + (progress * (hh - 1) as f32).round() as i32;
                batch.fill(atlas, (x - 1) as f32, (ky - 1) as f32, (ww + 2) as f32, 3.0, abgr(0xFF00_0000));
                batch.fill(atlas, x as f32, ky as f32, ww as f32, 1.0, abgr(WHITE));
            }
            Kind::Fill(color) => batch.fill(atlas, w.x as f32, w.y as f32, w.w as f32, w.h as f32, abgr(*color)),
            Kind::Sheet { sheet, tex, lit, selected, text, pad } => {
                let t = match (w.active, *selected, hovered) {
                    (false, _, _) | (true, true, true) => tex[3],
                    (true, true, false) => tex[2],
                    (true, false, true) => tex[1],
                    (true, false, false) => tex[0],
                };
                if let Some(r) = region(atlas, sheet, t) {
                    batch.rect_uv(w.x as f32, w.y as f32, w.w as f32, w.h as f32, r, u32::MAX);
                }
                if *lit && w.active && (hovered || *selected) {
                    highlight(batch, atlas, bx, HOVERED_HIGHLIGHT, lighten(HOVERED_HIGHLIGHT));
                }
                scalable(batch, atlas, text, OV_TEXT, (w.x + pad, w.y, w.w - pad * 2, w.h), 1.0);
            }
            Kind::Field { text, hint, fill, focused } => {
                batch.fill(atlas, w.x as f32, w.y as f32, w.w as f32, w.h as f32, abgr(*fill));
                let (tx, ty) = (w.x as f32 + 4.0, w.y as f32 + ((w.h - 8) / 2) as f32);
                let start = batch.vertices.len();
                if *focused {
                    let _ = Game::with_ov_box(|b| {
                        (b.x, b.y, b.width, b.height) = (tx, ty, (w.w - 8) as f32, 8.0);
                        b.focused = true;
                        b.text_color = abgr(OV_TEXT);
                        b.draw(batch, atlas, None);
                    });
                } else if text.is_empty() {
                    text_at(batch, atlas, hint, tx, ty, 1.0, HINT);
                } else {
                    text_at(batch, atlas, text, tx, ty, 1.0, OV_TEXT);
                }
                batch.clip_since(start, w.x as f32, w.y as f32, (w.x + w.w) as f32, (w.y + w.h) as f32);
            }
            Kind::BindBox { field, hint } => bindings::draw_box(batch, atlas, w, *field, hint),
            Kind::OvBox { text, hint, scale, scroll, focused } => {
                let caret = (*focused).then(|| Game::with_ov_box(|b| b.cursor)).flatten();
                if text.is_empty() && caret.is_none() {
                    let start = batch.vertices.len();
                    text_at(batch, atlas, hint, (w.x + BOX_PAD) as f32, (w.y + BOX_PAD) as f32, *scale, OV_TEXT);
                    batch.clip_since(start, w.x as f32, w.y as f32, (w.x + w.w) as f32, (w.y + w.h) as f32);
                } else {
                    draw_text_box_in(batch, atlas, w, text, *scale, *scroll, caret, OV_TEXT);
                }
            }
            Kind::TextBox { text, scale, scroll, field } => {
                let caret = (*field == 2)
                    .then(|| {
                        let st = state();
                        (st.presets.focus == 2).then(|| st.presets.description.as_ref().map_or(0, |b| b.cursor))
                    })
                    .flatten();
                draw_text_box(batch, atlas, w, text, *scale, *scroll, caret);
            }
            Kind::NameBox => {
                let mut st = state();
                let focused = st.presets.focus == 1;
                if let Some(b) = st.presets.name.as_mut() {
                    (b.x, b.y, b.width, b.height) = (w.x as f32, w.y as f32, w.w as f32, w.h as f32);
                    b.focused = focused;
                    // `updateConfirmState`: red while shorter than 3, once typed in.
                    let n = b.value.chars().count();
                    b.text_color = abgr(if n > 0 && n < 3 { 0xFFFF_0000 } else { WHITE });
                    b.draw(batch, atlas, None);
                }
            }
        }
        if hovered && w.tooltip.is_some() {
            tip = w.tooltip.clone();
        }
    }
    if let Some(t) = tip {
        let lines: Vec<Text> = wrap(atlas, &t, 170.0).into_iter().map(|l| Text::literal(&l)).collect();
        ui::tooltip(batch, atlas, &lines, cursor);
    }
}

/// The knob's left edge (`repositionKnob`).
fn knob_x(w: &Widget, index: usize, entries: usize, knob: i32) -> i32 {
    let t = index as f64 / (entries.max(2) - 1) as f64;
    w.x + (t * f64::from(w.w - knob)).round() as i32
}

/// `selectFromMouse`: the slider's position for a pointer at `mx`.
fn slide_t(w: &Widget, mx: f32, entries: usize, knob: i32) -> f32 {
    let start = w.x as f32 + knob as f32 * 0.5;
    let span = (w.x + w.w) as f32 - knob as f32 * 0.5 - start;
    if span <= 0.0 {
        return 0.0;
    }
    let steps = (entries.max(2) - 1) as f32;
    (((mx - start) / span).clamp(0.0, 1.0) * steps).round() / steps
}

fn over(cursor: (f32, f32), w: &Widget) -> bool {
    let inside = |c: &[i32; 4]| ui::hovered(cursor, c[0] as f32, c[1] as f32, (c[2] - c[0]) as f32, (c[3] - c[1]) as f32);
    let clipped = match &w.kind {
        Kind::Entry { clip, .. } | Kind::Check { clip, .. } | Kind::Clipped(_, clip) => inside(clip),
        _ => true,
    };
    clipped && ui::hovered(cursor, w.x as f32, w.y as f32, w.w as f32, w.h as f32)
}

/// `maxCategoryScroll`.
fn max_scroll() -> i32 {
    let scrollable = CATEGORIES.len() as i32 - 1;
    let mut scroll = 0;
    while scroll < scrollable - 1 && (scrollable - scroll - 1) * CATEGORY_STEP + CATEGORY_BUTTON_HEIGHT > CATEGORY_SCROLL_HEIGHT {
        scroll += 1;
    }
    scroll
}

impl Game<'_> {
    /// Opens `VRSettingsScreen` (the pause menu's VR Settings), on its last category.
    pub(crate) fn open_visor_settings(&mut self) {
        let mut st = state();
        st.drag = None;
        st.scroll = st.scroll.min(max_scroll());
        drop(st);
        self.set_screen(Screen::VisorSettings);
        self.capture(false);
    }

    fn visor_settings_widgets(&self) -> (Scale, Vec<Widget>) {
        let (w, h) = self.gui_size();
        let (sc, list, _) = widgets(w, h, self.visor_world_locked());
        (sc, list)
    }

    /// The World page is locked. Visor locks it in any world (`MC.level != null`); this screen
    /// opens only in one, so a player's own world stays editable here.
    fn visor_world_locked(&self) -> bool {
        self.integrated.is_none()
    }

    pub(super) fn draw_visor_settings(&mut self, batch: &mut HudBatch) {
        bindings::tick();
        self.draw_screen_phase(batch, horizon_client::screen_draw::RenderPhase::Background);
        if ADDONS.load(std::sync::atomic::Ordering::Relaxed) {
            self.draw_visor_addons(batch);
            self.draw_screen_phase(batch, horizon_client::screen_draw::RenderPhase::Foreground);
            return;
        }
        horizon_client::widgets::begin_screen(|| {
            horizon_client::widgets::ScreenInfo::new("visor_settings", lang::get("visor.options.main"))
        });
        let (sc, list, _) = widgets(batch.width, batch.height, self.visor_world_locked());
        let atlas = &self.gui.atlas;
        let cursor = self.cursor;
        if let Some(r) = atlas.sprites.get("horizon/visor/settings/background").copied() {
            batch.rect_uv(sc.start_x as f32, sc.start_y as f32, sc.size(BG_W) as f32, sc.size(BG_H) as f32, r, u32::MAX);
        }
        let scroll = state().scroll;
        let max = max_scroll();
        if max > 0 {
            // `renderCategoryScrollBar`.
            let x = sc.x(54.0);
            let x_end = (x + 1).max(sc.x(56.0));
            let y = sc.y(CATEGORY_SCROLL_TOP as f32);
            let height = sc.size(CATEGORY_SCROLL_HEIGHT as f32);
            batch.fill(atlas, x as f32, y as f32, (x_end - x) as f32, height as f32, abgr(0xFF00_0000));
            let thumb = sc.size(10.0).max(height / (max + 1));
            let thumb_y = y + (height - thumb) * scroll / max;
            let hot = cursor.0 >= sc.x(52.0) as f32
                && cursor.0 <= sc.x(56.0) as f32
                && cursor.1 >= y as f32
                && cursor.1 < (y + height) as f32;
            batch.fill(atlas, x as f32, thumb_y as f32, (x_end - x) as f32, thumb as f32, abgr(if hot { 0xFFBE_BEBE } else { 0xFF96_9696 }));
            // `renderCategoryScrollHints`.
            let arrow = |batch: &mut HudBatch, top: i32, up: bool, color: u32| {
                for row in 0..5 {
                    let inset = if up { 4 - row } else { row };
                    let (x0, y0) = (sc.x((25 + inset) as f32), sc.y((top + row) as f32));
                    let (x1, y1) = (sc.x((34 - inset) as f32), sc.y((top + row + 1) as f32));
                    batch.fill(atlas, x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32, abgr(color));
                }
            };
            let in_x = cursor.0 >= sc.x(4.0) as f32 && cursor.0 <= sc.x(54.0) as f32;
            if scroll > 0 {
                let hot = in_x && cursor.1 >= sc.y(39.0) as f32 && cursor.1 < sc.y(45.0) as f32;
                arrow(batch, 40, true, if hot { WHITE } else { 0xFF96_9696 });
            }
            if scroll < max {
                let hot = in_x && cursor.1 >= sc.y(127.0) as f32 && cursor.1 < sc.y(134.0) as f32;
                arrow(batch, 127, false, if hot { WHITE } else { 0xFF96_9696 });
            }
        }
        if let Some(r) = atlas.sprites.get("horizon/visor/settings/icon").copied() {
            batch.rect_uv(sc.x(4.0) as f32, sc.y(3.0) as f32, sc.size(12.0) as f32, sc.size(12.0) as f32, r, u32::MAX);
        }
        scalable(batch, atlas, &lang::get("visor.options.main"), WHITE, (sc.x(56.0), sc.y(3.0), sc.size(141.0), sc.size(12.0)), 1.0);
        // The overlay panel (in the world in Visor) sits over the screen and takes the pointer.
        let open = ov_flat();
        draw_list(batch, atlas, if open { (-1.0e4, -1.0e4) } else { cursor }, &list, state().drag);
        // `OptionsScreenPose.tick` and `removed`: the demo shows with the pose editor.
        let posed = ov().as_ref().filter(|st| !st.create && st.demo && st.group == Some(Group::Pose)).and_then(Ov::overlay);
        horizon_vr::show_demo(posed);
        if open {
            set_part(0);
            self.draw_visor_overlays(batch);
        }
        self.draw_screen_phase(batch, horizon_client::screen_draw::RenderPhase::Foreground);
    }

    pub(super) fn visor_settings_click(&mut self) -> Result<()> {
        if ADDONS.load(std::sync::atomic::Ordering::Relaxed) {
            let (w, h) = self.gui_size();
            let (x, y, bw, bh) = addons_back(w, h);
            if ui::hovered(self.cursor, x, y, bw, bh) {
                self.audio.play_button_click();
                ADDONS.store(false, std::sync::atomic::Ordering::Relaxed);
            }
            return Ok(());
        }
        if ov_flat() {
            self.visor_overlays_click();
            return Ok(());
        }
        let (sc, list) = self.visor_settings_widgets();
        let cursor = self.cursor;
        let hit = list.iter().enumerate().find(|(_, w)| w.active && w.on != Use::None && over(cursor, w));
        let Some((i, w)) = hit.map(|(i, w)| (i, w.clone())) else {
            state().presets.focus = 0;
            if let Some(b) = bindings::binds().as_mut() {
                b.focus = 0;
            }
            // `handleCategoryScrollClick`.
            let max = max_scroll();
            if max == 0 {
                return Ok(());
            }
            let scroll = state().scroll;
            let in_x = cursor.0 >= sc.x(4.0) as f32 && cursor.0 <= sc.x(54.0) as f32;
            if scroll > 0 && in_x && cursor.1 >= sc.y(39.0) as f32 && cursor.1 < sc.y(45.0) as f32 {
                self.visor_settings_scroll_by(-1);
                self.audio.play_button_click();
            } else if scroll < max && in_x && cursor.1 >= sc.y(127.0) as f32 && cursor.1 < sc.y(134.0) as f32 {
                self.visor_settings_scroll_by(1);
                self.audio.play_button_click();
            } else if cursor.0 >= sc.x(52.0) as f32
                && cursor.0 <= sc.x(56.0) as f32
                && cursor.1 >= sc.y(CATEGORY_SCROLL_TOP as f32) as f32
                && cursor.1 < sc.y((CATEGORY_SCROLL_TOP + CATEGORY_SCROLL_HEIGHT) as f32) as f32
            {
                let y = sc.y(CATEGORY_SCROLL_TOP as f32) as f32;
                let height = sc.size(CATEGORY_SCROLL_HEIGHT as f32) as f32;
                let target = (((cursor.1 - y) * (max + 1) as f32 / height) as i32).clamp(0, max);
                self.visor_settings_scroll_by(target - scroll);
            }
            return Ok(());
        };
        if let Kind::Bar { .. } = w.kind {
            let mut st = state();
            (st.drag, st.bar_y) = (Some(i), cursor.1);
            return Ok(());
        }
        if let Kind::Slider { entries, .. } = w.kind {
            // `AbstractSliderButton`: a click moves the knob there, and holding drags it.
            state().drag = Some(i);
            self.visor_settings_slide(&w, entries);
            return Ok(());
        }
        self.audio.play_button_click();
        self.visor_settings_use(w.on)
    }

    fn visor_settings_slide(&mut self, w: &Widget, entries: usize) {
        let t = slide_t(w, self.cursor.0, entries, 6);
        match w.on {
            Use::Row(row) => vs::visor_act(row, Act::Slide(t)),
            Use::Bind(bindings::BUse::ModSlider) => bindings::slide(t),
            _ => {}
        }
    }

    /// The pointer moved: a held slider follows it.
    pub(super) fn visor_settings_drag(&mut self) {
        if ov_flat() {
            self.visor_overlays_drag();
            return;
        }
        let Some(i) = state().drag else { return };
        let (_, list) = self.visor_settings_widgets();
        if let Some(Kind::Bar { rate, max }) = list.get(i).map(|w| &w.kind) {
            let y = self.cursor.1;
            let mut st = state();
            let by = (y - st.bar_y) * rate;
            st.bar_y = y;
            if st.set == Set::KeyboardLayouts {
                st.presets.layouts_scroll = (st.presets.layouts_scroll + by).clamp(0.0, *max);
            } else {
                let set = st.set;
                drop(st);
                bindings::scroll_by(set, by, *max);
            }
            return;
        }
        if let Some(w) = list.get(i).cloned()
            && let Kind::Slider { entries, .. } = w.kind
        {
            self.visor_settings_slide(&w, entries);
        }
    }

    pub(super) fn visor_settings_release(&mut self) {
        if ov_flat() {
            self.visor_overlays_release();
        }
        state().drag = None;
    }

    /// `onMouseScrolled`: over the category list it scrolls the list.
    pub(super) fn visor_settings_scroll(&mut self, delta: f32) {
        if ov_flat() {
            self.visor_overlays_scroll(delta);
            return;
        }
        let (sc, _) = self.visor_settings_widgets();
        let c = self.cursor;
        let over_list = c.0 >= sc.x(4.0) as f32
            && c.0 <= sc.x(56.0) as f32
            && c.1 >= sc.y(CATEGORY_LIST_TOP as f32) as f32
            && c.1 <= sc.y((CATEGORY_SCROLL_TOP + CATEGORY_SCROLL_HEIGHT) as f32) as f32;
        if over_list && max_scroll() > 0 && delta != 0.0 {
            self.visor_settings_scroll_by(if delta < 0.0 { 1 } else { -1 });
        } else if state().set == Set::Presets && delta != 0.0 {
            self.visor_preset_scroll(delta);
        } else if matches!(state().set, Set::ActionSets | Set::Actions | Set::ActionBinding | Set::CrossBinding | Set::SelectKey) && delta != 0.0 {
            let set = state().set;
            bindings::scroll(set, &sc, delta, c);
        } else if state().set == Set::KeyboardLayouts && delta != 0.0 {
            let max = list_max_scroll(vs::LAYOUT_LABELS.len(), sc.size(90.0));
            let mut st = state();
            st.presets.layouts_scroll = (st.presets.layouts_scroll - delta * LIST_ITEM as f32 / 2.0).clamp(0.0, max);
        }
    }

    fn visor_settings_scroll_by(&mut self, delta: i32) {
        let mut st = state();
        st.scroll = (st.scroll + delta).clamp(0, max_scroll());
    }

    /// Escape and the close button: `saveOptions`, back to the screen it came from.
    pub(crate) fn close_visor_settings(&mut self) {
        // `VRSettingsAddonsScreen.onKeyPressed`: Escape goes back to the settings.
        if ADDONS.swap(false, std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        if ov_flat() {
            self.close_visor_overlays();
            return;
        }
        vs::close_subs();
        state().drag = None;
        self.open_visor_pause();
    }

    fn visor_settings_open_set(&mut self, set: Set) {
        vs::close_subs();
        bindings::leave();
        match set {
            // `openCategory`: a new `VRSettingsPresets`, on its built-in list.
            Set::Presets => {
                let mut st = state();
                st.presets.tab = Tab::Custom;
                drop(st);
                self.visor_preset_use(&Use::PresetTab(Tab::BuiltIn));
            }
            Set::KeyboardLayouts => state().presets.layouts_scroll = 0.0,
            _ => {}
        }
        state().set = set;
    }

    fn visor_settings_use(&mut self, on: Use) -> Result<()> {
        let set = state().set;
        match on {
            Use::None | Use::Bar => {}
            // `VRLocalPlayer.setBodyType`, kept as `defaultVrBody`.
            Use::Body(full) => {
                vs::set_full_body(full);
                self.settings.save(&Self::options_path());
            }
            Use::Close => self.close_visor_settings(),
            Use::Back => {
                if set == Set::Presets && state().presets.tab == Tab::Create {
                    // `VRSettingsPresets.previousOptions`: the create page goes back to Custom.
                    self.visor_preset_use(&Use::PresetTab(Tab::Custom));
                } else if let Some(p) = set.previous() {
                    self.visor_settings_open_set(p);
                }
            }
            Use::LoadDefaults => self.visor_settings_load_defaults(set),
            Use::Overlays => self.open_visor_overlays(),
            Use::Community => super::packs::open_uri(&lang::get("visor.messages.discord_link")),
            Use::Category(i) => {
                state().category = i;
                self.visor_settings_open_set(CATEGORIES[i].0);
            }
            Use::Open(to) => self.visor_settings_open_set(to),
            Use::Row(row) => vs::visor_act(row, Act::Press),
            Use::World(k) => super::visor_net::press_world(Some(k)),
            Use::Layout(i) => vs::toggle_layout(i),
            Use::Addons => ADDONS.store(true, std::sync::atomic::Ordering::Relaxed),
            Use::Bind(b) => {
                if b == bindings::BUse::PickKeyButton {
                    let keys = &self.settings.keys;
                    bindings::set_key_names(
                        horizon_client::keybinds::all_mappings()
                            .map(|m| (m.0, horizon_client::keybinds::display_name(keys.get(m.0)).plain()))
                            .collect(),
                    );
                }
                if let Some(to) = bindings::act(b) {
                    self.visor_settings_open_set(to);
                }
            }
            other => self.visor_preset_use(&other),
        }
        Ok(())
    }

    /// `VROptionsSet.loadDefaults` and the overrides.
    fn visor_settings_load_defaults(&mut self, set: Set) {
        let s = vs::vr_settings();
        let rows: Vec<usize> = match set {
            Set::Actions => {
                let to = bindings::load_defaults();
                self.visor_settings_open_set(to);
                return;
            }
            Set::World => return super::visor_net::press_world(None),
            Set::Presets | Set::KeyboardLayouts => {
                if set == Set::KeyboardLayouts {
                    vs::reset_rows(&[vs::KEYBOARD_LAYOUTS_ROW]);
                }
                return;
            }
            _ => cells(set, &s)
                .into_iter()
                .filter_map(|c| match c.entry {
                    Entry::Opt(r) => Some(r),
                    _ => None,
                })
                .collect(),
        };
        vs::reset_rows(&rows);
        match set {
            // `VRSettingsRendering.loadDefaults`: FOV back to 70.
            Set::Rendering => self.settings.fov = 70.0,
            // `VRSettingsGui.loadDefaults`: the HUD shown.
            Set::Gui => self.set_hud_mode(mod_api::HudMode::AllVisible),
            _ => {}
        }
    }
}

/// `Tooltip.create`'s lines: split at `\n` and wrapped at `width`.
pub(super) fn wrap(atlas: &HudAtlas, text: &str, width: f32) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let candidate = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if !line.is_empty() && HudBatch::text_width(atlas, &candidate) > width {
                out.push(std::mem::take(&mut line));
                line = word.to_owned();
            } else {
                line = candidate;
            }
        }
        out.push(line);
    }
    out
}

#[test]
fn vr_overlay_options_fit_the_vr_screen() {
    // `VRGuiManagerImpl`'s GUI: 480 by 270.
    let (w, h) = (480.0, 270.0);
    assert_eq!(ov_menu(w, h, 0), (117, 7));
    for g in [Group::Visibility, Group::Pose] {
        let bg = g.background().unwrap();
        let (x, _) = ov_options_at(w, h, bg);
        assert!(x + bg.1 <= 480 && x == ov_menu(w, h, bg.1).0 + OPTIONS_DX);
    }
    assert_eq!(ov_menu(960.0, 540.0, 175).0, ov_menu(960.0, 540.0, 0).0);
}

#[test]
fn vr_visor_settings_matches_visor_layout() {
    // `initOptionTypes`: types after the entries, alternating LEFT/RIGHT.
    let g = cells(Set::Body, &vs::VrSettings::default());
    assert_eq!(g[2], at(0, 1, Entry::Opt(68)));
    assert_eq!(g[3], at(1, 1, Entry::Opt(69)));
    assert_eq!(g[4], at(0, 2, Entry::Opt(58)));
    // Seven categories below Presets need one step of scroll in 88.
    assert_eq!(max_scroll(), 1);
    // `GuiScaleHelper` at 480x270: scale min(1.875, 1.698).
    let sc = Scale::compute(480.0, 270.0);
    assert_eq!(sc.size(62.0), 105);
    assert_eq!(sc.start_y, 0);
    assert_eq!(slide_t(&Widget { x: 0, y: 0, w: 106, h: 10, kind: Kind::Label { text: String::new(), color: 0 }, active: true, on: Use::None, tooltip: None }, 3.0, 11, 6), 0.0);
}

// ---- `VRSettingsPresets` ----------------------------------------------------------------------

/// `general.png` regions of the presets page.
const ADD_BUTTON: [f32; 4] = [208.0, 80.0, 52.0, 25.0];
const PRESETS_FOLDER: [f32; 4] = [209.0, 108.0, 53.0, 25.0];
const CANCEL_REMOVAL: [f32; 4] = [209.0, 144.0, 51.0, 22.0];
const CHECKBOX: [f32; 4] = [216.0, 135.0, 6.0, 6.0];
const CHECKBOX_HOVERED: [f32; 4] = [230.0, 135.0, 6.0, 6.0];
const CHECKBOX_SELECTED: [f32; 4] = [209.0, 135.0, 6.0, 6.0];
const CHECKBOX_HOVERED_SELECTED: [f32; 4] = [223.0, 135.0, 6.0, 6.0];
/// `VRSettingsPresets.ENTRY_TEXTURE` and its own `BLACK_TEXTURE`.
const ENTRY: u32 = 0xFF2A_2A2A;
const PRESET_BLACK: u32 = 0xFF16_1616;
/// `SCROLL_BAR`, `SCROLL_BAR_ACTIVE`.
const SCROLL_BAR: u32 = 0xFF96_9696;
/// `VROverlaySettings.ID_TEXT_COLOR`: white blended 20% then 30% to black.
const ID_TEXT_COLOR: u32 = 0xFF8F_8F8F;
/// `TextBoxEditable.CURSOR_INSERT_COLOR`.
const CURSOR_INSERT: u32 = 0xFFD0_D0D0;
/// `VRPresetSettingsType`s a preset can save here: general settings, overlays.
const PRESET_TYPES: [&str; 2] = ["visor.options.presets.settings_type.general", "visor.options.presets.settings_type.overlays"];
/// `TexturedSelectionList` / `CheckboxList` defaults.
const LIST_ITEM: i32 = 15;
const LIST_PAD_TOP: i32 = 3;
const LIST_PAD_LEFT: i32 = 4;
const LIST_BAR: i32 = 4;
const BOX_PAD: i32 = 4;
const BOX_LINE: f32 = 11.0;

/// `AbstractSelectionList.maxScroll`.
fn list_max_scroll(rows: usize, h: i32) -> f32 {
    (rows as i32 * LIST_ITEM - (h - 4)).max(0) as f32
}

/// The rows of a `TexturedSelectionList` (or a `CheckboxList` when `checks` is set) at `rect`.
#[allow(clippy::too_many_arguments)]
fn list_rows(rect: (i32, i32, i32, i32), labels: &[(String, bool)], scroll: f32, checks: bool, tips: &[Option<String>], on: impl Fn(usize) -> Use, out: &mut Vec<Widget>) {
    list_rows_in(rect, labels, scroll, checks, tips, on, LIST_ITEM, ENTRY, out);
}

/// `list_rows` with its entry height (`setEntryHeight`) and entry texture.
#[allow(clippy::too_many_arguments)]
fn list_rows_in(rect: (i32, i32, i32, i32), labels: &[(String, bool)], scroll: f32, checks: bool, tips: &[Option<String>], on: impl Fn(usize) -> Use, item: i32, fill: u32, out: &mut Vec<Widget>) {
    let (x, y, w, h) = rect;
    let clip = [x, y, x + w, y + h];
    let row_w = w - LIST_BAR - LIST_PAD_LEFT * 2;
    let left = x + LIST_PAD_LEFT;
    let row_h = item - LIST_PAD_TOP;
    for (i, (text, sel)) in labels.iter().enumerate() {
        let top = y + LIST_PAD_TOP - scroll as i32 + i as i32 * item;
        if top + row_h < y || top > y + h {
            continue;
        }
        let kind = if checks {
            Kind::Check { text: text.clone(), on: *sel, clip, keyboard: false, fill }
        } else {
            Kind::Entry { text: text.clone(), selected: *sel, clip, fill }
        };
        out.push(Widget { x: left, y: top, w: row_w, h: row_h, kind, active: true, on: on(i), tooltip: tips.get(i).cloned().flatten() });
    }
    let max = (labels.len() as i32 * item - (h - 4)).max(0) as f32;
    if max > 0.0 {
        let (top, bottom) = (y + LIST_PAD_TOP, y + h - LIST_PAD_TOP);
        let view = bottom - top;
        let thumb = ((view as f32 * view as f32 / (view as f32 + max)) as i32).clamp(32.min(view - 8), (view - 8).max(1));
        let ty = top + (scroll * (view - thumb) as f32 / max) as i32;
        out.push(Widget { x: x + w - (LIST_BAR + 2), y: ty, w: LIST_BAR, h: thumb, kind: Kind::Thumb, active: false, on: Use::None, tooltip: None });
    }
}

/// A list's scrollbar to drag, if it scrolls: `AbstractSelectionList`'s rate, or
/// `WidgetSetList`'s. Before the list's rows, so its place in the page's widgets holds as they scroll.
fn list_bar((x, y, w, h): (i32, i32, i32, i32), max: f32, vanilla: bool) -> Option<Widget> {
    if max <= 0.0 {
        return None;
    }
    let rate = if vanilla {
        let h = h as f32;
        let thumb = ((h * h / (max + h)) as i32).clamp(32.min(h as i32 - 8), (h as i32 - 8).max(1)) as f32;
        (max / (h - thumb)).max(1.0)
    } else {
        max / (h - LIST_PAD_TOP * 2) as f32
    };
    Some(Widget { x: x + w - (LIST_BAR + 2), y, w: LIST_BAR + 2, h, kind: Kind::Bar { rate, max }, active: true, on: Use::Bar, tooltip: None })
}

/// `TextBoxEditable.calculateLines`: the lines and where each starts in the text (in chars).
fn box_lines(atlas: &HudAtlas, text: &str, width: f32) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut pos = 0;
    for (k, line) in text.split('\n').enumerate() {
        if k > 0 {
            pos += 1;
        }
        if line.is_empty() {
            out.push((pos, String::new()));
            continue;
        }
        // `\s+|\S+` tokens.
        let mut tokens: Vec<String> = Vec::new();
        for c in line.chars() {
            match tokens.last_mut() {
                Some(t) if t.chars().next().is_some_and(|f| f.is_whitespace() == c.is_whitespace()) => t.push(c),
                _ => tokens.push(c.to_string()),
            }
        }
        let mut t = 0;
        while t < tokens.len() {
            let start = pos;
            let mut buf = String::new();
            let mut lw = 0.0;
            while t < tokens.len() {
                let tw = HudBatch::text_width(atlas, &tokens[t]);
                if lw + tw <= width {
                    buf.push_str(&tokens[t]);
                    lw += tw;
                    pos += tokens[t].chars().count();
                    t += 1;
                } else {
                    if lw == 0.0 {
                        // `plainSubstrByWidth`: as much of the token as fits, at least a char.
                        let mut fit = String::new();
                        for c in tokens[t].chars() {
                            let mut next = fit.clone();
                            next.push(c);
                            if HudBatch::text_width(atlas, &next) > width && !fit.is_empty() {
                                break;
                            }
                            fit = next;
                        }
                        let n = fit.chars().count();
                        pos += n;
                        tokens[t] = tokens[t].chars().skip(n).collect();
                        if tokens[t].is_empty() {
                            t += 1;
                        }
                        buf.push_str(&fit);
                    }
                    break;
                }
            }
            out.push((start, buf));
        }
    }
    if out.is_empty() {
        out.push((0, String::new()));
    }
    out
}

fn custom_tip(id: &str) -> String {
    format!("{}: {id}\n{}: Visor", lang::get("visor.options.presets.id"), lang::get("visor.options.presets.addon"))
}

/// The presets page's widgets.
fn preset_widgets(sc: &Scale, p: &Presets, ts: f32, out: &mut Vec<Widget>) {
    let r = |x: f32, y: f32, w: f32, h: f32| (sc.x(x), sc.y(y), sc.size(w), sc.size(h));
    let widget = |(x, y, w, h): (i32, i32, i32, i32), kind: Kind, active: bool, on: Use, tooltip: Option<String>| Widget { x, y, w, h, kind, active, on, tooltip };
    let label = |rect, key: &str, color: u32| widget(rect, Kind::Label { text: lang::get(key), color }, false, Use::None, None);
    let bg = match p.tab {
        Tab::BuiltIn => "presets_built_in",
        Tab::Custom => "presets_custom",
        Tab::Create => "presets_create",
    };
    out.push(widget(r(56.0, 26.0, 144.0, 125.0), Kind::Image(bg), false, Use::None, None));
    out.push(widget(r(58.0, 27.0, 67.0, 11.0), Kind::Hotspot, true, Use::PresetTab(Tab::BuiltIn), None));
    out.push(widget(r(131.0, 27.0, 67.0, 11.0), Kind::Hotspot, true, Use::PresetTab(Tab::Custom), None));
    out.push(label(r(69.0, 29.0, 45.0, 7.0), "visor.options.presets.built_in", WHITE));
    out.push(label(r(142.0, 29.0, 45.0, 7.0), "visor.options.presets.custom", WHITE));
    let apply = |text: &str, active: bool, on: Use, tip: Option<String>| Widget {
        x: sc.x(94.0),
        y: sc.y(136.0),
        w: sc.size(64.0),
        h: sc.size(10.0),
        kind: Kind::Button { fill: if active { LIGHT_GRAY_2 } else { GRAY }, text: lang::get(text), color: WHITE, dynamic: false, max_scale: ts, selected: false },
        active,
        on,
        tooltip: tip,
    };
    let icon = |rect: (i32, i32, i32, i32), tex: [f32; 4], on: Use, tip: &str| {
        widget(rect, Kind::Icon { normal: tex, hovered: tex, inactive: None, lit: true }, true, on, (!tip.is_empty()).then(|| lang::get(tip)))
    };
    let unknown = || "????".to_owned();
    match p.tab {
        Tab::BuiltIn => {
            let labels: Vec<(String, bool)> = vs::PRESETS.iter().enumerate().map(|(i, (n, _))| (lang::get(n), p.built_in == Some(i))).collect();
            let ids = ["defaults", "defaults_hand_hud"];
            let tips: Vec<Option<String>> = ids.iter().map(|id| Some(custom_tip(id))).collect();
            list_rows(r(59.0, 44.0, 72.0, 88.0), &labels, p.list_scroll, false, &tips, Use::PickBuiltIn, out);
            let desc = p.built_in.map_or_else(unknown, |i| lang::get(vs::PRESETS[i].1));
            out.push(widget(r(137.0, 58.0, 58.0, 72.0), Kind::TextBox { text: desc, scale: 0.8, scroll: p.desc_scroll, field: 0 }, false, Use::None, None));
            let name = p.built_in.map_or_else(unknown, |i| lang::get(vs::PRESETS[i].0));
            out.push(widget(r(137.0, 48.0, 58.0, 7.0), Kind::Label { text: name, color: WHITE }, false, Use::None, None));
            out.push(apply("visor.options.presets.apply_preset", p.built_in.is_some(), Use::Apply, Some(lang::get("visor.options.presets.apply_preset.tooltip"))));
        }
        Tab::Custom => {
            let all = super::visor_presets::list();
            let picked = p.custom.as_ref().and_then(|id| all.iter().find(|c| &c.id == id));
            let labels: Vec<(String, bool)> = all.iter().map(|c| (c.name.clone(), Some(&c.id) == p.custom.as_ref())).collect();
            let tips: Vec<Option<String>> = all.iter().map(|c| Some(custom_tip(&c.id))).collect();
            let ids: Vec<String> = all.iter().map(|c| c.id.clone()).collect();
            list_rows(r(59.0, 44.0, 72.0, 88.0), &labels, p.list_scroll, false, &tips, |i| Use::PickCustom(ids[i].clone()), out);
            let types: Vec<(String, bool)> = picked
                .map(|c| {
                    [c.general, c.overlays]
                        .iter()
                        .zip(PRESET_TYPES)
                        .filter(|(on, _)| **on)
                        .enumerate()
                        .map(|(k, (_, key))| (lang::get(key), p.custom_type == Some(k)))
                        .collect()
                })
                .unwrap_or_default();
            list_rows(r(137.0, 87.0, 58.0, 36.0), &types, p.types_scroll, false, &[], Use::PickType, out);
            out.push(icon(r(65.0, 136.0, 21.0, 10.0), ADD_BUTTON, Use::PresetTab(Tab::Create), "visor.options.presets.create_preset.tooltip"));
            out.push(icon(r(166.0, 136.0, 21.0, 10.0), PRESETS_FOLDER, Use::Folder, "visor.options.presets.presets_folder.tooltip"));
            out.push(apply("visor.options.presets.apply_preset", picked.is_some(), Use::Apply, Some(lang::get("visor.options.presets.apply_preset.tooltip"))));
            if picked.is_some() {
                let black = |rect, key: &str, on| widget(rect, Kind::Button { fill: PRESET_BLACK, text: lang::get(key), color: WHITE, dynamic: true, max_scale: 1.0, selected: false }, true, on, None);
                if p.removing {
                    out.push(black(r(137.0, 125.0, 39.0, 6.0), "visor.options.presets.confirm_remove", Use::RemoveConfirm));
                    out.push(icon(r(181.0, 125.0, 14.0, 6.0), CANCEL_REMOVAL, Use::RemoveCancel, ""));
                } else {
                    out.push(black(r(137.0, 125.0, 58.0, 6.0), "visor.options.presets.remove", Use::Remove));
                }
            }
            let desc = picked.map_or_else(unknown, |c| c.description.clone());
            out.push(widget(r(137.0, 56.0, 58.0, 23.0), Kind::TextBox { text: desc, scale: 0.8, scroll: p.desc_scroll, field: 0 }, false, Use::None, None));
            let name = picked.map_or_else(unknown, |c| c.name.clone());
            out.push(widget(r(137.0, 47.0, 58.0, 7.0), Kind::Label { text: name, color: WHITE }, false, Use::None, None));
            if picked.is_some() {
                out.push(label(r(143.0, 81.0, 46.0, 5.0), "visor.options.presets.saved_settings", WHITE));
            }
        }
        Tab::Create => {
            let labels: Vec<(String, bool)> = PRESET_TYPES.iter().zip(p.create_types).map(|(k, on)| (lang::get(k), on)).collect();
            list_rows(r(134.0, 53.0, 58.0, 79.0), &labels, p.types_scroll, true, &[], Use::CreateType, out);
            let name = p.name.as_ref().map_or(String::new(), |e| e.value.clone());
            let ok = super::visor_presets::can_create(&name, p.create_types[0], p.create_types[1]);
            out.push(apply("visor.options.presets.confirm_creation", ok, Use::Confirm, None));
            out.push(widget(r(63.0, 53.0, 58.0, 7.0), Kind::NameBox, true, Use::Focus(1), None));
            let desc = p.description.as_ref().map_or(String::new(), |e| e.value.clone());
            out.push(widget(r(63.0, 75.0, 58.0, 39.0), Kind::TextBox { text: desc, scale: 0.8, scroll: p.desc_scroll, field: 2 }, true, Use::Focus(2), None));
            out.push(label(r(76.0, 47.0, 32.0, 5.0), "visor.options.presets.name", WHITE));
            if ok {
                let id = format!("{}: {}", lang::get("visor.options.presets.id"), new_preset_id(&name));
                out.push(widget(r(67.0, 62.0, 50.0, 5.0), Kind::LabelLeft { text: id, color: ID_TEXT_COLOR }, false, Use::None, None));
            }
            out.push(label(r(76.0, 69.0, 32.0, 5.0), "visor.options.presets.description", WHITE));
            out.push(label(r(143.0, 47.0, 40.0, 5.0), "visor.options.presets.specify_settings", WHITE));
        }
    }
}

/// `CreateWidgetSet.generateId`.
fn new_preset_id(name: &str) -> String {
    let taken: Vec<String> = super::visor_presets::list().into_iter().map(|c| c.id).collect();
    super::visor_presets::generate_id(name, None, |id| taken.iter().any(|t| t == id) || id == "defaults" || id == "defaults_hand_hud")
}

/// Draws a `TextBoxEditable`: wrapped lines, its scroll thumb, and the description's caret.
fn draw_text_box(batch: &mut HudBatch, atlas: &HudAtlas, w: &Widget, text: &str, scale: f32, scroll: f32, caret: Option<usize>) {
    draw_text_box_in(batch, atlas, w, text, scale, scroll, caret, WHITE);
}

/// `ColorsHelper.drawTransparencyChecker`: 4 px cells.
fn checker(batch: &mut HudBatch, atlas: &HudAtlas, (x, y, w, h): (i32, i32, i32, i32)) {
    for cy in (0..h).step_by(4) {
        for cx in (0..w).step_by(4) {
            let c = if (cx / 4 + cy / 4) % 2 == 0 { 0xFF9A_9A9A } else { 0xFF6A_6A6A };
            batch.fill(atlas, (x + cx) as f32, (y + cy) as f32, (4).min(w - cx) as f32, (4).min(h - cy) as f32, abgr(c));
        }
    }
}

/// `ColorsHelper.drawBorder`: one pixel outside the box.
fn border(batch: &mut HudBatch, atlas: &HudAtlas, (x, y, w, h): (i32, i32, i32, i32), c: u32) {
    outline(batch, atlas, (x - 1, y - 1, w + 2, h + 2), c);
}

/// One pixel inside the box.
fn outline(batch: &mut HudBatch, atlas: &HudAtlas, (x, y, w, h): (i32, i32, i32, i32), c: u32) {
    let c = abgr(c);
    let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
    batch.fill(atlas, x, y, w, 1.0, c);
    batch.fill(atlas, x, y + h - 1.0, w, 1.0, c);
    batch.fill(atlas, x, y, 1.0, h, c);
    batch.fill(atlas, x + w - 1.0, y, 1.0, h, c);
}

/// `ColorsHelper.hsvToArgb`.
fn hsv_argb(hue: f32, sat: f32, val: f32, alpha: u32) -> u32 {
    let h = hue.rem_euclid(1.0) * 6.0;
    let (s, v) = (sat.clamp(0.0, 1.0), val.clamp(0.0, 1.0));
    let sector = (h as i32) % 6;
    let off = h - h.trunc();
    let to = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u32;
    let (max, min, fall, rise) = (to(v), to(v * (1.0 - s)), to(v * (1.0 - off * s)), to(v * (1.0 - (1.0 - off) * s)));
    let (r, g, b) = match sector {
        0 => (max, rise, min),
        1 => (fall, max, min),
        2 => (min, max, rise),
        3 => (min, fall, max),
        4 => (rise, min, max),
        _ => (max, min, fall),
    };
    alpha << 24 | r << 16 | g << 8 | b
}

/// `ColorsHelper.rgbToHsv`.
fn rgb_hsv([r, g, b]: [u8; 3]) -> [f32; 3] {
    let (r, g, b) = (f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0);
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    let mut hue = 0.0;
    if d > 1.0e-5 {
        hue = if max == r {
            ((g - b) / d) / 6.0
        } else if max == g {
            (2.0 + (b - r) / d) / 6.0
        } else {
            (4.0 + (r - g) / d) / 6.0
        };
        if hue < 0.0 {
            hue += 1.0;
        }
    }
    [hue, if max <= 0.0 { 0.0 } else { d / max }, max]
}

/// `draw_text_box` in `color`.
#[allow(clippy::too_many_arguments)]
fn draw_text_box_in(batch: &mut HudBatch, atlas: &HudAtlas, w: &Widget, text: &str, scale: f32, scroll: f32, caret: Option<usize>, color: u32) {
    let (tx, ty) = (w.x + BOX_PAD, w.y + BOX_PAD);
    let (tmx, tmy) = (w.x + w.w - BOX_PAD - LIST_BAR, w.y + w.h - BOX_PAD);
    let width = (w.w - BOX_PAD * 2 - LIST_BAR) as f32 / scale;
    let lines = box_lines(atlas, text, width);
    let start = batch.vertices.len();
    let blink = millis() / 300 % 2 == 0;
    let at = |batch: &mut HudBatch, s: &str, lx: f32, ly: f32, color: u32| {
        text_at(batch, atlas, s, tx as f32 + lx * scale, ty as f32 + ly * scale, scale, color);
    };
    if text.is_empty() {
        if caret.is_some() && blink {
            at(batch, "_", 0.0, -scroll, color);
        }
    } else {
        let cursor_line = caret.map(|c| lines.iter().rposition(|(s, _)| *s <= c).unwrap_or(0));
        for (i, (s, line)) in lines.iter().enumerate() {
            let ly = i as f32 * BOX_LINE - scroll;
            at(batch, line, 0.0, ly, color);
            if let (Some(c), Some(cl)) = (caret, cursor_line)
                && cl == i
                && blink
            {
                let before: String = line.chars().take(c - s).collect();
                let cx = HudBatch::text_width(atlas, &before);
                if c - s >= line.chars().count() {
                    at(batch, "_", cx, ly, color);
                } else {
                    let (x0, y0) = (tx as f32 + cx * scale, ty as f32 + (ly + 2.0) * scale);
                    batch.fill(atlas, x0, y0, scale, 9.0 * scale, abgr(CURSOR_INSERT));
                }
            }
        }
    }
    batch.clip_since(start, tx as f32, ty as f32, tmx as f32, tmy as f32);
    // `renderScrollBar`.
    let content = lines.len() as f32 * BOX_LINE;
    let visible = (w.h - BOX_PAD * 2) as f32 / scale;
    let max = (content - visible).max(0.0);
    if max > 0.0 {
        let track = w.h - BOX_PAD * 2;
        let thumb = 16.max(track.min((visible / content * track as f32).round() as i32));
        let y = w.y + BOX_PAD + ((track - thumb) as f32 * (scroll / max)).round() as i32;
        batch.fill(atlas, (w.x + w.w - BOX_PAD - LIST_BAR) as f32, y as f32, LIST_BAR as f32, thumb as f32, abgr(SCROLL_BAR));
    }
}

fn box_max_scroll(atlas: &HudAtlas, w: &Widget, text: &str, scale: f32) -> f32 {
    let width = (w.w - BOX_PAD * 2 - LIST_BAR) as f32 / scale;
    let content = box_lines(atlas, text, width).len() as f32 * BOX_LINE;
    (content - (w.h - BOX_PAD * 2) as f32 / scale).max(0.0)
}

impl Game<'_> {
    /// The create page's name or description has the keyboard.
    pub(crate) fn visor_settings_typing(&self) -> bool {
        if ov().as_ref().is_some_and(|o| o.focus.is_some()) {
            return true;
        }
        let st = state();
        bindings::typing(st.set) || (st.set == Set::Presets && st.presets.tab == Tab::Create && st.presets.focus != 0)
    }

    fn with_preset_box<R>(f: impl FnOnce(&mut ui::EditBox) -> R) -> Option<R> {
        let mut st = state();
        let p = &mut st.presets;
        let b = match p.focus {
            1 => p.name.as_mut(),
            2 => p.description.as_mut(),
            _ => None,
        }?;
        Some(f(b))
    }

    /// Typed text into the focused box (`EditBox.charTyped`, `TextBoxEditable.charTyped`).
    pub(crate) fn visor_settings_type(&mut self, text: &str) {
        let clean: String = text.chars().filter(|c| !c.is_control()).collect();
        if clean.is_empty() {
            return;
        }
        // `setFilter`: digits in the size boxes, hex in the colour box.
        let clean: String = match ov().as_ref().and_then(|o| o.focus) {
            Some(OvField::Btn(0 | 1)) => clean.chars().filter(char::is_ascii_digit).collect(),
            Some(OvField::Btn(7)) => clean.chars().filter(|c| c.is_ascii_hexdigit() || *c == '#').collect(),
            _ => clean,
        };
        if Self::with_ov_box(|b| b.insert_text(&clean)).is_some() {
            self.visor_overlays_sync();
            return;
        }
        if bindings::typing(state().set) {
            bindings::with_box(|b| b.insert_text(&clean));
            return;
        }
        Self::with_preset_box(|b| b.insert_text(&clean));
    }

    /// A key in the focused box: the editing keys, Enter a new line in the description.
    pub(crate) fn visor_settings_key_code(&mut self, key: winit::keyboard::KeyCode) -> bool {
        let (ctrl, shift) = (self.has_control_down(), self.has_shift_down());
        let enter = key == winit::keyboard::KeyCode::Enter || key == winit::keyboard::KeyCode::NumpadEnter;
        let ov_multi = ov().as_ref().and_then(|o| o.focus).map(|f| matches!(f, OvField::Desc | OvField::IdDesc));
        if let Some(multi) = ov_multi {
            let used = if enter {
                if multi {
                    Self::with_ov_box(|b| b.insert_text("\n"));
                }
                true
            } else {
                Self::with_ov_box(|b| b.key(key, ctrl, shift)).unwrap_or(false)
            };
            self.visor_overlays_sync();
            return used;
        }
        if bindings::typing(state().set) {
            return enter || bindings::with_box(|b| b.key(key, ctrl, shift)).unwrap_or(false);
        }
        let multi = state().presets.focus == 2;
        if key == winit::keyboard::KeyCode::Enter || key == winit::keyboard::KeyCode::NumpadEnter {
            if multi {
                Self::with_preset_box(|b| b.insert_text("\n"));
            }
            return true;
        }
        Self::with_preset_box(|b| b.key(key, ctrl, shift)).unwrap_or(false)
    }

    pub(crate) fn visor_settings_shortcut(&mut self, shortcut: horizon_client::clipboard::EditShortcut) {
        if ov().as_ref().is_some_and(|o| o.focus.is_some()) {
            let mut g = ov();
            if let Some(b) = g.as_mut().and_then(|o| o.edit.as_mut()) {
                b.shortcut(shortcut, &mut self.clipboard);
            }
            drop(g);
            self.visor_overlays_sync();
            return;
        }
        if bindings::typing(state().set) {
            bindings::with_box(|b| b.shortcut(shortcut, &mut self.clipboard));
            return;
        }
        let mut st = state();
        let p = &mut st.presets;
        let b = match p.focus {
            1 => p.name.as_mut(),
            2 => p.description.as_mut(),
            _ => None,
        };
        if let Some(b) = b {
            b.shortcut(shortcut, &mut self.clipboard);
        }
    }

    fn visor_preset_use(&mut self, on: &Use) {
        let mut st = state();
        let p = &mut st.presets;
        if !matches!(on, Use::Focus(_)) {
            p.focus = 0;
        }
        match on {
            Use::PresetTab(tab) => {
                if *tab != p.tab {
                    p.tab = *tab;
                    p.built_in = None;
                    p.custom = None;
                    p.custom_type = None;
                    p.removing = false;
                    (p.list_scroll, p.types_scroll, p.desc_scroll) = (0.0, 0.0, 0.0);
                    if *tab == Tab::Create {
                        p.create_types = [false; 2];
                        let mut name = ui::EditBox::new(0.0, 0.0, 0.0, 0.0);
                        name.bordered = false;
                        name.max_length = 32;
                        let mut desc = ui::EditBox::new(0.0, 0.0, 0.0, 0.0);
                        desc.bordered = false;
                        desc.max_length = 200;
                        desc.multiline = true;
                        (p.name, p.description) = (Some(name), Some(desc));
                    }
                }
            }
            Use::PickBuiltIn(i) => {
                p.built_in = Some(*i);
                p.desc_scroll = 0.0;
            }
            Use::PickCustom(id) => {
                p.custom = Some(id.clone());
                p.custom_type = None;
                p.removing = false;
                p.desc_scroll = 0.0;
            }
            // `setSupportDeselection(true)`: a second click deselects.
            Use::PickType(i) => p.custom_type = if p.custom_type == Some(*i) { None } else { Some(*i) },
            Use::CreateType(i) => p.create_types[*i] = !p.create_types[*i],
            Use::Apply => match p.tab {
                Tab::BuiltIn => {
                    if let Some(i) = p.built_in {
                        vs::apply_preset(i);
                    }
                }
                _ => {
                    if let Some(id) = &p.custom {
                        super::visor_presets::apply(id);
                    }
                }
            },
            Use::Folder => super::visor_presets::open_folder(),
            Use::Remove => p.removing = true,
            Use::RemoveCancel => p.removing = false,
            Use::RemoveConfirm => {
                if let Some(id) = p.custom.take() {
                    super::visor_presets::remove(&id);
                }
                p.removing = false;
            }
            Use::Confirm => {
                let name = p.name.as_ref().map_or(String::new(), |e| e.value.clone());
                let desc = p.description.as_ref().map_or(String::new(), |e| e.value.clone());
                let [general, overlays] = p.create_types;
                if super::visor_presets::can_create(&name, general, overlays) {
                    match super::visor_presets::create(&name, &desc, general, overlays) {
                        Ok(id) => {
                            p.tab = Tab::Custom;
                            p.custom = Some(id);
                            (p.list_scroll, p.types_scroll, p.desc_scroll) = (0.0, 0.0, 0.0);
                        }
                        Err(e) => log::warn!("Horizon VR: could not create preset: {e}"),
                    }
                }
            }
            Use::Focus(k) => {
                p.focus = *k;
                let b = if *k == 1 { p.name.as_mut() } else { p.description.as_mut() };
                if let Some(b) = b {
                    b.move_cursor_to_end(false);
                    b.reset_blink();
                }
            }
            _ => {}
        }
    }

    /// The wheel over a list or the description box scrolls it.
    fn visor_preset_scroll(&mut self, delta: f32) {
        let (_, list) = self.visor_settings_widgets();
        let c = self.cursor;
        let atlas = &self.gui.atlas;
        let mut st = state();
        let p = &mut st.presets;
        for w in &list {
            match &w.kind {
                Kind::TextBox { text, scale, .. } if over(c, w) => {
                    let max = box_max_scroll(atlas, w, text, *scale);
                    p.desc_scroll = (p.desc_scroll - delta * BOX_LINE).clamp(0.0, max);
                    return;
                }
                Kind::Entry { clip, .. } | Kind::Check { clip, .. } if ui::hovered(c, clip[0] as f32, clip[1] as f32, (clip[2] - clip[0]) as f32, (clip[3] - clip[1]) as f32) => {
                    let h = clip[3] - clip[1];
                    let types_list = matches!(w.on, Use::PickType(_) | Use::CreateType(_));
                    let total = match &w.on {
                        Use::PickBuiltIn(_) => vs::PRESETS.len(),
                        Use::PickCustom(_) => super::visor_presets::list().len(),
                        Use::PickType(_) => super::visor_presets::list()
                            .into_iter()
                            .find(|c| Some(&c.id) == p.custom.as_ref())
                            .map_or(0, |c| usize::from(c.general) + usize::from(c.overlays)),
                        _ => PRESET_TYPES.len(),
                    };
                    let max = list_max_scroll(total, h);
                    let s = if types_list { &mut p.types_scroll } else { &mut p.list_scroll };
                    *s = (*s - delta * LIST_ITEM as f32 / 2.0).clamp(0.0, max);
                    return;
                }
                _ => {}
            }
        }
    }
}

// ---- `VRSettingsAddonsScreen` ----------------------------------------------------------------

/// The addons screen is open over the settings.
static ADDONS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The Back button: 200 by 20, 27 above the bottom.
fn addons_back(w: f32, h: f32) -> (f32, f32, f32, f32) {
    ((w / 2.0).floor() - 100.0, h - 27.0, 200.0, 20.0)
}

impl Game<'_> {
    /// `VRSettingsAddonsScreen`: the title, the list (half-black, from 32 to 32 above the bottom:
    /// each addon with its own settings screen is a button, two to a row; Horizon has none), and
    /// Back.
    fn draw_visor_addons(&mut self, batch: &mut HudBatch) {
        let (w, h) = (batch.width, batch.height);
        let atlas = &self.gui.atlas;
        batch.fill(atlas, 0.0, 32.0, w, (h - 64.0).max(0.0), abgr(0x8000_0000));
        let title = lang::get("visor.options.main.addons");
        let tw = HudBatch::text_width(atlas, &title);
        batch.text(atlas, &title, (w / 2.0).floor() - (tw / 2.0).floor(), 15.0, WHITE, true);
        let (x, y, bw, bh) = addons_back(w, h);
        let hover = ui::hovered(self.cursor, x, y, bw, bh);
        ui::button(batch, atlas, x, y, bw, bh, &Text::translate("gui.back", &[]), true, hover);
    }
}

// ---- `VROverlaySettings`, `VROverlayOptionsMenu` --------------------------------------------

use horizon_vr::overlay_options::{self as overlays, Overlay};

/// `VROverlaySettings.TEXT_COLOR` (white blended 20% to black).
const OV_TEXT: u32 = 0xFFCC_CCCC;
/// `EditBox`'s hint colour.
const HINT: u32 = 0xFF80_8080;
/// `AtumColor.LIGHT_GRAY`.
const POSE_AXIS: u32 = 0xFFC0_C0C0;
/// `PoseEditorWidgetSet.BACKGROUND`.
const POSE_BG: u32 = 0xFF4B_4B4B;
const VISOR_ICON_PATH: &str = "visor:icon.png";
const MISSING_ICON_PATH: &str = "visor:textures/gui/overlays/missing_icon.png";
const SHEET_1: &str = "overlays_general_1";
const SHEET_2: &str = "overlays_general_2";

/// `SettingsTextures` regions of `general_1.png`.
mod tex1 {
    pub const LOAD: [f32; 4] = [0.0, 152.0, 34.0, 34.0];
    pub const LOAD_HOVERED: [f32; 4] = [35.0, 152.0, 34.0, 34.0];
    pub const CLOSE: [f32; 4] = [110.0, 112.0, 34.0, 34.0];
    pub const CLOSE_HOVERED: [f32; 4] = [145.0, 112.0, 34.0, 34.0];
    pub const DRAG: [f32; 4] = [75.0, 152.0, 34.0, 34.0];
    pub const DRAG_HOVERED: [f32; 4] = [110.0, 152.0, 34.0, 34.0];
    pub const DRAG_SELECTED: [f32; 4] = [145.0, 152.0, 34.0, 34.0];
    pub const TAB_LEFT: [f32; 4] = [64.0, 24.0, 115.0, 23.0];
    pub const TAB_RIGHT: [f32; 4] = [64.0, 0.0, 115.0, 23.0];
    pub const FILTER_BLACK: [[f32; 4]; 3] = [[132.0, 54.0, 15.0, 15.0], [148.0, 54.0, 15.0, 15.0], [164.0, 54.0, 15.0, 15.0]];
    pub const FILTER_GRAY: [[f32; 4]; 3] = [[132.0, 70.0, 15.0, 15.0], [148.0, 70.0, 15.0, 15.0], [164.0, 70.0, 15.0, 15.0]];
    /// Normal, hovered, selected, hovered and selected.
    pub const CHECKBOX: [[f32; 4]; 4] = [[75.0, 112.0, 12.0, 12.0], [75.0, 125.0, 12.0, 12.0], [88.0, 112.0, 12.0, 12.0], [88.0, 125.0, 12.0, 12.0]];
    pub const REMOVE: [f32; 4] = [0.0, 91.0, 15.0, 15.0];
    pub const REMOVE_HOVERED: [f32; 4] = [16.0, 91.0, 15.0, 15.0];
    pub const CANCEL: [f32; 4] = [0.0, 112.0, 34.0, 34.0];
    pub const CANCEL_HOVERED: [f32; 4] = [35.0, 112.0, 34.0, 34.0];
    /// Normal, hovered, inactive.
    pub const COPY: [[f32; 4]; 3] = [[0.0, 0.0, 17.0, 17.0], [18.0, 0.0, 17.0, 17.0], [36.0, 0.0, 17.0, 17.0]];
    pub const PASTE: [[f32; 4]; 3] = [[0.0, 18.0, 17.0, 17.0], [18.0, 18.0, 17.0, 17.0], [36.0, 18.0, 17.0, 17.0]];
    pub const LABEL_BUILT_IN: [f32; 4] = [88.0, 65.0, 10.0, 10.0];
    pub const LABEL_CUSTOM: [f32; 4] = [88.0, 54.0, 10.0, 10.0];
    pub const SAVE_WARNING: [f32; 4] = [0.0, 54.0, 83.0, 15.0];
    pub const CREATE_WARNING: [f32; 4] = [77.0, 91.0, 102.0, 15.0];
}

/// `OptionsPoseTextures` and `OptionTextures` arrows on `general_2.png`.
mod tex2 {
    pub const DEMO: [f32; 4] = [0.0, 0.0, 40.0, 40.0];
    pub const DEMO_ACTIVE: [f32; 4] = [0.0, 42.0, 40.0, 40.0];
    pub const EMULATE: [f32; 4] = [42.0, 0.0, 40.0, 40.0];
    pub const EMULATE_ACTIVE: [f32; 4] = [42.0, 42.0, 40.0, 40.0];
    pub const EMULATE_INACTIVE: [f32; 4] = [79.0, 86.0, 40.0, 40.0];
    pub const AIM: [f32; 4] = [84.0, 5.0, 35.0, 35.0];
    pub const AIM_ACTIVE: [f32; 4] = [84.0, 42.0, 35.0, 35.0];
    pub const DRAG: [f32; 4] = [0.0, 86.0, 24.0, 24.0];
    pub const DRAG_ACTIVE: [f32; 4] = [0.0, 112.0, 24.0, 24.0];
    pub const TELEPORT: [f32; 4] = [26.0, 86.0, 24.0, 24.0];
    pub const TELEPORT_INACTIVE: [f32; 4] = [26.0, 112.0, 24.0, 24.0];
    pub const APPLY: [f32; 4] = [52.0, 86.0, 24.0, 24.0];
    pub const APPLY_INACTIVE: [f32; 4] = [52.0, 112.0, 24.0, 24.0];
    pub const ARROW_LEFT: [f32; 4] = [0.0, 140.0, 13.0, 13.0];
    pub const ARROW_RIGHT: [f32; 4] = [15.0, 140.0, 13.0, 13.0];
    pub const ARROW_GRAY_LEFT: [f32; 4] = [30.0, 140.0, 13.0, 13.0];
    pub const ARROW_GRAY_RIGHT: [f32; 4] = [45.0, 140.0, 13.0, 13.0];
}

/// An overlay's option groups (`OverlayOptionGroup`), in `getOptions` order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Identity,
    Visibility,
    General,
    Misc,
    Pose,
    Region,
    Button,
}

impl Group {
    fn id(self) -> &'static str {
        match self {
            Self::Identity => "identity",
            Self::Visibility => "visibility",
            Self::General => "general",
            Self::Misc => "misc",
            Self::Pose => "pose",
            Self::Region => "screen_region",
            Self::Button => "button_template",
        }
    }

    fn name(self) -> String {
        lang::get(&format!("visor.overlay.options.{}", self.id()))
    }

    /// `supportsCopying`.
    fn copies(self) -> bool {
        !matches!(self, Self::Identity | Self::General)
    }

    /// `OptionsScreen.Background`: its sprite and size.
    fn background(self) -> Option<(&'static str, i32, i32)> {
        match self {
            Self::Identity | Self::Visibility | Self::Misc => Some(("overlays_bg_general_128x256", 128, 256)),
            Self::General | Self::Pose | Self::Region | Self::Button => Some(("overlays_bg_general_175x256", 175, 256)),
        }
    }
}

/// `getOptions` with `isModifiable`: Identity for custom ones, then the template's.
fn groups(o: Overlay) -> Vec<Group> {
    let x = overlays::get(o);
    let mut g = Vec::new();
    if matches!(o, Overlay::Piece(_)) {
        g.push(Group::Identity);
    }
    g.push(Group::Visibility);
    if x.hud_layer.is_some() {
        g.push(Group::General);
    }
    if x.update_options.is_some() {
        g.push(Group::Misc);
    }
    g.push(Group::Pose);
    if x.region.is_some() {
        g.push(Group::Region);
    }
    if overlays::button(o).is_some() {
        g.push(Group::Button);
    }
    g
}

/// An overlay's options as one value: what `save` wrote last, a copied group, defaults.
#[derive(Clone, Debug, PartialEq)]
struct Snap {
    o: overlays::OverlayOptions,
    button: Option<overlays::Button>,
    name: String,
    desc: String,
    icon: String,
}

fn snap(o: Overlay) -> Snap {
    let p = overlays::piece(o);
    Snap {
        o: overlays::get(o),
        button: overlays::button(o),
        name: p.as_ref().map(|p| p.name.clone()).unwrap_or_default(),
        desc: p.as_ref().map(|p| p.description.clone()).unwrap_or_default(),
        icon: p.map(|p| p.icon).unwrap_or_default(),
    }
}

/// A group's part of two snapshots is the same (`isChangesNotSaved` against the last save).
fn same(g: Group, a: &Snap, b: &Snap) -> bool {
    match g {
        Group::Identity => a.name == b.name && a.desc == b.desc && a.icon == b.icon,
        Group::Visibility => a.o.visible == b.o.visible,
        Group::General => a.o.hud_layer == b.o.hud_layer,
        Group::Misc => a.o.update_options == b.o.update_options,
        Group::Pose => a.o.pose == b.o.pose,
        Group::Region => a.o.region == b.o.region,
        Group::Button => a.button == b.button,
    }
}

/// `onLoad`: a group's part of `from` into the overlay.
fn put(o: Overlay, g: Group, from: &Snap) {
    match g {
        Group::Identity => overlays::change_identity(o, |n, d, i| {
            (*n, *d, *i) = (from.name.clone(), from.desc.clone(), from.icon.clone());
        }),
        Group::Button => {
            if let Some(b) = from.button.clone() {
                overlays::change_button(o, |x| *x = b);
            }
        }
        _ => overlays::change(o, |x| match g {
            Group::Visibility => x.visible = from.o.visible,
            Group::General => x.hud_layer = from.o.hud_layer,
            Group::Misc => x.update_options = from.o.update_options,
            Group::Pose => x.pose = from.o.pose,
            Group::Region => x.region = from.o.region,
            _ => {}
        }),
    }
}

/// `loadDefaults`' values (`VROverlayTemplate`'s identity defaults for custom ones).
fn default_snap(o: Overlay) -> Snap {
    let (opts, button) = overlays::defaults(o);
    Snap {
        o: opts,
        button,
        name: overlays::piece_id(o).unwrap_or_default(),
        desc: "No description".into(),
        icon: MISSING_ICON_PATH.into(),
    }
}

/// `getName`: a custom one's name (its id when blank), a built-in's translation.
fn ov_name(o: Overlay) -> String {
    match overlays::piece(o) {
        Some(p) if p.name.trim().is_empty() => p.id,
        Some(p) => p.name,
        None => lang::get(o.label()),
    }
}

fn ov_desc(o: Overlay) -> String {
    match overlays::piece(o) {
        Some(p) => p.description,
        None => lang::get(&o.label().replace(".name", ".description")),
    }
}

fn ov_id(o: Overlay) -> String {
    overlays::piece_id(o).unwrap_or_else(|| o.id().to_string())
}

/// `getIcon`: built-ins carry the core addon's icon; a custom one its own.
fn ov_icon(o: Overlay) -> String {
    overlays::piece(o).map_or_else(|| VISOR_ICON_PATH.into(), |p| p.icon)
}

fn icon(x: i32, y: i32, side: i32, path: String) -> Widget {
    Widget { x, y, w: side, h: side, kind: Kind::OvIcon(path), active: false, on: Use::None, tooltip: None }
}

/// The screen region editor is up, with its picture of the HUD.
pub(crate) fn hud_previewed(screen: Screen) -> bool {
    (screen == Screen::VisorSettings || horizon_vr::settings_float())
        && ov().as_ref().is_some_and(|st| !st.create && st.group == Some(Group::Region) && st.overlay().is_some())
}

/// `normalizeText`: lower case, trimmed (accents kept).
fn norm(s: &str) -> String {
    s.to_lowercase().trim().to_string()
}

/// A text field of the panel or its options menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OvField {
    Search,
    FilterSearch,
    Name,
    Desc,
    Icon,
    TemplateSearch,
    TemplateFilterSearch,
    IdName,
    IdDesc,
    IdIcon,
    /// A pose editor's value box (`ValueEditorFloat`), by row.
    Value(u8),
    /// A screen region box (`ValueEditorInt`): x, y, width, height.
    Region(u8),
    /// The button screen's: width, height, text, key, command, texture, hover texture, hex.
    Btn(u8),
}

/// What a panel widget does.
#[derive(Clone, Debug, PartialEq)]
enum OvUse {
    Close,
    /// `setDragged(true)`.
    Drag,
    Tab,
    FilterToggle,
    FilterTab(bool),
    FilterAll,
    MainFilter(usize),
    CoreFilter,
    Pick(Overlay),
    PickGroup(Group),
    Copy,
    Paste,
    Load,
    LoadDefaults,
    Save,
    Remove,
    RemoveConfirm,
    RemoveCancel,
    Focus(OvField),
    Template(&'static str),
    TemplateFilterToggle,
    TemplateFilterAll,
    TemplateCore,
    Create,
    Visible,
    MiscCycle,
    HudLayer,
    Demo,
    Emulate,
    Aim,
    ApplyOffset,
    Teleport,
    HandDrag,
    Anchor(bool),
    Editor(u8),
    Arrow { row: u8, right: bool },
    RegionArrow { row: u8, right: bool },
    /// The region preview: a knob, an edge or the inside grabbed.
    RegionPreview,
    BtnVisible,
    /// The action type (0) or customization type (1) slider.
    BtnSlider(u8),
    /// A colour sample: fill, text, hover.
    BtnColor(u8),
    /// "Configure overlays" or the VR action button.
    BtnConfigure,
    BtnBack,
    /// An overlay row: its id.
    BtnOverlay(String),
    /// `VR_ACTION_SETS`' set, `VR_ACTIONS`' action.
    BtnVrSet(String),
    BtnVrAction(String),
    BtnTransparent,
    BtnArea,
    BtnHue,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum OvDrag {
    /// A region arrow: its row, side, where the press was and the value then.
    RegionArrow { row: u8, right: bool, start_x: f32, start: i32 },
    /// A held button screen slider, colour area or hue strip.
    BtnSlider(u8),
    BtnArea,
    BtnHue,
    /// `OptionsScreenRegion.activeHandle`: the handle, where the press was, the region then.
    Handle { handle: Handle, start: (f32, f32), region: [i32; 4] },
    /// A pose anchor slider (position or rotation).
    Anchor(bool),
    /// `ValueDragWidget`: its row, side, where the press was and the value then.
    Arrow { row: u8, right: bool, start_x: f32, start: f32 },
}

struct Ov {
    create: bool,
    search: String,
    filter: bool,
    filter_addons: bool,
    filter_search: String,
    /// `custom_only`, `built_in_only`, `has_options`, `no_options`.
    main: [bool; 4],
    core: bool,
    scroll: f32,
    selected: Option<Overlay>,
    group: Option<Group>,
    groups_scroll: f32,
    desc_scroll: f32,
    confirm_remove: bool,
    copied: Option<(Group, Snap)>,
    saved: Option<Snap>,
    editor: u8,
    rot_shown: [f32; 3],
    /// `demoDisplayed`; the rest of the demo is `horizon_vr::show_demo`'s.
    demo: bool,
    name: String,
    desc: String,
    icon: String,
    template: Option<&'static str>,
    t_scroll: f32,
    t_search: String,
    t_filter: bool,
    t_core: bool,
    t_filter_search: String,
    focus: Option<OvField>,
    edit: Option<ui::EditBox>,
    drag: Option<OvDrag>,
    /// `OptionsScreenButtonTemplate.page` and `colorTarget` (fill, text, hover).
    btn_page: BtnPage,
    btn_target: u8,
    /// `ColorPickerWidgetSet`'s hue, saturation, value, and alpha 0.
    btn_hsv: [f32; 3],
    btn_clear: bool,
    btn_scroll: f32,
    /// `browsedActionSetId`.
    btn_set: String,
}

/// `OptionsScreenButtonTemplate.Page`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BtnPage {
    Main,
    Color,
    Overlays,
    VrActionSets,
    VrActions,
}

impl Ov {
    fn new() -> Self {
        Self {
            create: false,
            search: String::new(),
            filter: false,
            filter_addons: false,
            filter_search: String::new(),
            main: [false, false, true, false],
            core: true,
            scroll: 0.0,
            selected: None,
            group: None,
            groups_scroll: 0.0,
            desc_scroll: 0.0,
            confirm_remove: false,
            copied: None,
            saved: None,
            editor: 0,
            rot_shown: [0.0; 3],
            demo: true,
            name: String::new(),
            desc: String::new(),
            icon: String::new(),
            template: None,
            t_scroll: 0.0,
            t_search: String::new(),
            t_filter: false,
            t_core: true,
            t_filter_search: String::new(),
            focus: None,
            edit: None,
            drag: None,
            btn_page: BtnPage::Main,
            btn_target: 0,
            btn_hsv: [0.0; 3],
            btn_clear: false,
            btn_scroll: 0.0,
            btn_set: String::new(),
        }
    }

    /// The selected overlay, while it still exists.
    fn overlay(&self) -> Option<Overlay> {
        self.selected.filter(|o| overlays::all().contains(o))
    }

    /// The open options menu's width, 0 with none.
    fn options_width(&self) -> i32 {
        let open = self.group.filter(|_| !self.create && self.overlay().is_some());
        open.and_then(Group::background).map_or(0, |bg| bg.1)
    }

    /// `changesNotSaved` of a group.
    fn unsaved(&self, o: Overlay, g: Group) -> bool {
        self.saved.as_ref().is_some_and(|s| !same(g, s, &snap(o)))
    }

    /// `OverlaysWidgetSet`'s list: sorted by name, searched, filtered.
    fn listed(&self) -> Vec<Overlay> {
        let mut all = overlays::all();
        all.sort_by_key(|&o| ov_name(o));
        let q = norm(&self.search);
        all.into_iter()
            .filter(|&o| q.is_empty() || norm(&ov_name(o)).contains(&q))
            .filter(|&o| {
                let custom = matches!(o, Overlay::Piece(_));
                let has = !groups(o).is_empty();
                let tests = [custom, !custom, has, !has];
                // Main is `ALL` (every ticked filter), addons `AT_LEAST_ONE` (the core addon owns all).
                tests.iter().zip(self.main).all(|(&t, on)| !on || t) && self.core
            })
            .collect()
    }

    /// The text a field shows.
    fn value(&self, f: OvField) -> String {
        if self.focus == Some(f)
            && let Some(b) = &self.edit
        {
            return b.value.clone();
        }
        match f {
            OvField::Search => self.search.clone(),
            OvField::FilterSearch => self.filter_search.clone(),
            OvField::Name => self.name.clone(),
            OvField::Desc => self.desc.clone(),
            OvField::Icon => self.icon.clone(),
            OvField::TemplateSearch => self.t_search.clone(),
            OvField::TemplateFilterSearch => self.t_filter_search.clone(),
            OvField::IdName | OvField::IdDesc | OvField::IdIcon => {
                let p = self.overlay().and_then(overlays::piece);
                p.map(|p| match f {
                    OvField::IdName => p.name,
                    OvField::IdDesc => p.description,
                    _ => p.icon,
                })
                .unwrap_or_default()
            }
            OvField::Value(row) => self.overlay().map(|o| fmt_float(self.editor_value(o, row))).unwrap_or_default(),
            OvField::Region(row) => self.overlay().map(|o| region_now(o, screen())[row as usize % 4].to_string()).unwrap_or_default(),
            OvField::Btn(7) => {
                let c = hsv_argb(self.btn_hsv[0], self.btn_hsv[1], self.btn_hsv[2], 255);
                overlays::color_text([(c >> 16) as u8, (c >> 8) as u8, c as u8])
            }
            OvField::Btn(k) => self
                .overlay()
                .and_then(overlays::button)
                .map(|b| match k {
                    0 => b.width.to_string(),
                    1 => b.height.to_string(),
                    2 => b.text,
                    3 => b.key,
                    4 => b.command,
                    5 => b.texture,
                    _ => b.hover_texture,
                })
                .unwrap_or_default(),
        }
    }

    /// The pose editor's value in `row`: offset, shown rotation, or scale.
    fn editor_value(&self, o: Overlay, row: u8) -> f32 {
        let p = overlays::get(o).pose;
        match self.editor {
            0 => p.offset.to_array()[row as usize % 3],
            1 => self.rot_shown[row as usize % 3],
            _ => p.scale,
        }
    }
}

/// `ValueEditorFloat.formatFloat`: six places, trailing zeros dropped.
fn fmt_float(v: f32) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0');
    s.trim_end_matches('.').to_string()
}

static OVERLAYS: Mutex<Option<Ov>> = Mutex::new(None);

fn ov() -> std::sync::MutexGuard<'static, Option<Ov>> {
    OVERLAYS.lock().unwrap_or_else(|e| e.into_inner())
}

fn ov_open() -> bool {
    ov().is_some()
}

/// Floating in the room (`VROverlaySettings`), which of its two screens is at hand: 1 the
/// settings, 2 their options menu; 0 on the flat screen, both in one.
static PART: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

fn part() -> u8 {
    PART.load(std::sync::atomic::Ordering::Relaxed)
}

fn set_part(p: u8) {
    PART.store(p, std::sync::atomic::Ordering::Relaxed);
}

/// The settings are up on the flat screen (VR off, or the simulator), not floating.
fn ov_flat() -> bool {
    ov_open() && !horizon_vr::settings_float()
}

/// A text box of the floating settings has the keyboard.
pub(crate) fn ov_float_typing() -> bool {
    horizon_vr::settings_float() && ov().as_ref().is_some_and(|o| o.focus.is_some())
}

/// The panel's top left (`menuBoundsX`, `menuBoundsY`), moved left where the options menu beside
/// it, `options` wide (0: none open), would leave the screen.
fn ov_menu(w: f32, h: f32, options: i32) -> (i32, i32) {
    let mid = (w as i32 - 256 + 10) / 2;
    let x = if options > 0 && part() == 0 { mid.min(w as i32 - options - OPTIONS_DX).max(0) } else { mid };
    (x, (h as i32 - 256) / 2)
}

/// From the panel's left to the options menu's.
const OPTIONS_DX: i32 = 270;

/// The options menu's background: beside the panel (Visor hangs it under the panel, tilted, in
/// the world).
fn ov_options_at(w: f32, h: f32, (_, bw, bh): (&str, i32, i32)) -> (i32, i32) {
    // `OptionsScreen.init`: the middle of its own screen.
    let x = if part() == 0 { ov_menu(w, h, bw).0 + OPTIONS_DX } else { (w as i32 - bw) / 2 };
    (x, (h as i32 - bh) / 2)
}

fn pic(x: i32, y: i32, w: i32, h: i32, name: &'static str) -> Widget {
    Widget { x, y, w, h, kind: Kind::Image(name), active: false, on: Use::None, tooltip: None }
}

fn fill(x: i32, y: i32, w: i32, h: i32, color: u32) -> Widget {
    Widget { x, y, w, h, kind: Kind::Fill(color), active: false, on: Use::None, tooltip: None }
}

#[allow(clippy::too_many_arguments)]
fn label(x: i32, y: i32, w: i32, h: i32, text: String, color: u32, center: bool) -> Widget {
    let kind = if center { Kind::Label { text, color } } else { Kind::LabelLeft { text, color } };
    Widget { x, y, w, h, kind, active: false, on: Use::None, tooltip: None }
}

/// A `ButtonImaged` on an atlas sheet: normal, hovered, selected, inactive textures; `lit` for
/// `highlight(HOVERED, HOVERED)`.
#[allow(clippy::too_many_arguments)]
fn sheet(x: i32, y: i32, w: i32, h: i32, sheet: &'static str, tex: [[f32; 4]; 4], lit: bool, selected: bool, on: OvUse) -> Widget {
    Widget {
        x,
        y,
        w,
        h,
        kind: Kind::Sheet { sheet, tex, lit, selected, text: String::new(), pad: 0 },
        active: true,
        on: Use::Ov(on),
        tooltip: None,
    }
}

/// An inert picture off a sheet.
fn sheet_pic(x: i32, y: i32, w: i32, h: i32, name: &'static str, t: [f32; 4]) -> Widget {
    let mut p = sheet(x, y, w, h, name, one(t), false, false, OvUse::Close);
    (p.active, p.on) = (false, Use::None);
    p
}

/// One texture for every state.
fn one(t: [f32; 4]) -> [[f32; 4]; 4] {
    [t; 4]
}

#[allow(clippy::too_many_arguments)]
fn flat(x: i32, y: i32, w: i32, h: i32, fill: u32, text: String, color: u32, selected: bool, on: OvUse) -> Widget {
    Widget {
        x,
        y,
        w,
        h,
        kind: Kind::Button { fill, text, color, dynamic: false, max_scale: 1.0, selected },
        active: true,
        on: Use::Ov(on),
        tooltip: None,
    }
}

#[allow(clippy::too_many_arguments)]
fn field(x: i32, y: i32, w: i32, h: i32, f: OvField, st: &Ov, fill: u32, hint: &str) -> Widget {
    let hint = if hint.is_empty() { String::new() } else { lang::get(hint) };
    Widget {
        x,
        y,
        w,
        h,
        kind: Kind::Field { text: st.value(f), hint, fill, focused: st.focus == Some(f) },
        active: true,
        on: Use::Ov(OvUse::Focus(f)),
        tooltip: None,
    }
}

fn tip(mut w: Widget, key: &str) -> Widget {
    w.tooltip = Some(lang::get(key));
    w
}

/// `FilterListBinaryWidgetSet` / `FiltersListWidgetSet`: the "all" box, the search box and the
/// checkbox list.
#[allow(clippy::too_many_arguments)]
fn filter_list(out: &mut Vec<Widget>, st: &Ov, all: (i32, i32), search: (i32, i32), list: (i32, i32, i32, i32), labels: &[(String, bool)], search_field: OvField, all_use: OvUse, on: impl Fn(usize) -> OvUse) {
    let every = !labels.is_empty() && labels.iter().all(|l| l.1);
    out.push(sheet(all.0, all.1, 12, 14, SHEET_1, [tex1::CHECKBOX[0], tex1::CHECKBOX[1], tex1::CHECKBOX[2], tex1::CHECKBOX[3]], false, every, all_use));
    out.push(field(search.0, search.1, 86, 14, search_field, st, BLACK, "visor.overlay.options.overlays.find"));
    let q = norm(&st.value(search_field));
    let shown: Vec<(usize, (String, bool))> =
        labels.iter().cloned().enumerate().filter(|(_, (t, _))| q.is_empty() || norm(t).contains(&q)).collect();
    let rows: Vec<(String, bool)> = shown.iter().map(|(_, l)| l.clone()).collect();
    let before = out.len();
    list_rows_in(list, &rows, 0.0, true, &[], |i| Use::Ov(on(shown[i].0)), LIST_ITEM, BLACK, out);
    for w in &mut out[before..] {
        if let Kind::Check { keyboard, .. } = &mut w.kind {
            *keyboard = true;
        }
    }
}

const MAIN_FILTERS: [&str; 4] = ["custom_only", "built_in_only", "has_options", "no_options"];

/// The core addon (`CoreAddonClient.getAddonName`).
const CORE: &str = "Core";

/// `VROverlayTemplateRegistry`.
const TEMPLATES: [&str; 3] = ["button", "chat", "hud"];

/// The panel, its filter list, the selected overlay's setup and the open options menu.
fn ov_widgets(w: f32, h: f32, st: &Ov) -> Vec<Widget> {
    *SCREEN.lock().unwrap_or_else(|e| e.into_inner()) = (w as i32, h as i32);
    let (mx, my) = ov_menu(w, h, st.options_width());
    let mut out = Vec::new();
    out.push(pic(mx, my, 256, 256, if st.create { "overlays_bg_main_2" } else { "overlays_bg_main_1" }));
    let extended = st.create && st.t_filter;
    out.push(pic(mx + 230, my + 6, if extended { 128 } else { 27 }, 245, if extended { "overlays_bg_main_extra_2" } else { "overlays_bg_main_extra_1" }));
    let (title, other) = ("visor.overlay.options.overlays", "visor.overlay.options.overlays.create_overlay");
    out.push(label(mx + if st.create { 115 } else { 0 }, my + 6, 115, 23, lang::get(if st.create { other } else { title }), OV_TEXT, true));
    let mut tab = sheet(mx + if st.create { 0 } else { 115 }, my + 6, 115, 23, SHEET_1, one(if st.create { tex1::TAB_LEFT } else { tex1::TAB_RIGHT }), false, false, OvUse::Tab);
    if let Kind::Sheet { text, .. } = &mut tab.kind {
        *text = lang::get(if st.create { title } else { other });
    }
    out.push(tab);
    out.push(sheet(mx + 235, my + 12, 19, 19, SHEET_1, [tex1::CLOSE, tex1::CLOSE_HOVERED, tex1::CLOSE, tex1::CLOSE], false, false, OvUse::Close));
    // `setDragged` moves the panel in the world; a flat screen has nowhere to move it.
    if part() == 0 {
        out.push(sheet_pic(mx + 235, my + 35, 19, 19, SHEET_1, tex1::DRAG));
    } else {
        let held = horizon_vr::settings_carried().is_some();
        out.push(sheet(mx + 235, my + 35, 19, 19, SHEET_1, [tex1::DRAG, tex1::DRAG_HOVERED, tex1::DRAG_SELECTED, tex1::DRAG], false, held, OvUse::Drag));
    }
    if st.create {
        create_widgets(&mut out, st, mx, my);
    } else {
        overlays_widgets(&mut out, st, mx, my);
    }
    if part() == 2 {
        out.clear();
    }
    if part() != 1
        && let Some(o) = st.overlay()
        && !st.create
        && let Some(g) = st.group
        && let Some(at @ (bg, bw, bh)) = g.background()
    {
        let (ox, oy) = ov_options_at(w, h, at);
        out.push(pic(ox, oy, bw, bh, bg));
        options_widgets(&mut out, st, o, g, (ox, oy, bw));
    }
    out
}

/// `OverlaysWidgetSet` and `SetupOverlayWidgetSet`.
fn overlays_widgets(out: &mut Vec<Widget>, st: &Ov, mx: i32, my: i32) {
    let fb = tex1::FILTER_BLACK;
    out.push(sheet(mx + 5, my + 34, 17, 17, SHEET_1, [fb[0], fb[1], fb[2], fb[2]], false, st.filter, OvUse::FilterToggle));
    out.push(field(mx + 25, my + 35, 92, 15, OvField::Search, st, BLACK, "visor.overlay.options.overlays.find"));
    let listed = st.listed();
    let labels: Vec<(String, bool)> = listed.iter().map(|&o| (ov_name(o), st.selected == Some(o))).collect();
    list_rows_in((mx + 6, my + 54, 111, 191), &labels, st.scroll, false, &[], |i| Use::Ov(OvUse::Pick(listed[i])), 21, GRAY, out);
    if st.filter {
        out.push(pic(mx - 117, my + 31, 114, 220, "overlays_bg_main_filters"));
        out.push(flat(mx - 114, my + 35, 52, 15, BLACK, lang::get("visor.overlay.options.overlays.filters.main"), OV_TEXT, !st.filter_addons, OvUse::FilterTab(false)));
        out.push(flat(mx - 58, my + 35, 52, 15, BLACK, lang::get("visor.overlay.options.overlays.filters.addons"), OV_TEXT, st.filter_addons, OvUse::FilterTab(true)));
        let labels: Vec<(String, bool)> = if st.filter_addons {
            vec![(CORE.to_string(), st.core)]
        } else {
            MAIN_FILTERS.iter().zip(st.main).map(|(id, on)| (lang::get(&format!("visor.overlay.options.overlays.filters.main.{id}")), on)).collect()
        };
        let addons = st.filter_addons;
        filter_list(out, st, (mx - 111, my + 62), (mx - 95, my + 62), (mx - 117, my + 76, 114, 167), &labels, OvField::FilterSearch, OvUse::FilterAll, move |i| {
            if addons { OvUse::CoreFilter } else { OvUse::MainFilter(i) }
        });
    }
    let Some(o) = st.overlay() else { return };
    let (sx, sy) = (mx + 122, my + 35);
    let custom = matches!(o, Overlay::Piece(_));
    let piece = overlays::piece(o);
    out.push(icon(sx + 5, sy + 3, 19, ov_icon(o)));
    out.push(label(sx + 33, sy + 4, 66, 6, ov_name(o), OV_TEXT, true));
    out.push(label(sx + 33, sy + 13, 66, 5, lang::get("visor.overlay.options.overlays.addon").replace("%s", CORE), OV_TEXT, false));
    out.push(label(sx + 33, sy + 19, 66, 5, lang::get("visor.overlay.options.overlays.id").replace("%s", &ov_id(o)), OV_TEXT, false));
    out.push(sheet_pic(sx + 5, sy + 25, 10, 10, SHEET_1, if custom { tex1::LABEL_CUSTOM } else { tex1::LABEL_BUILT_IN }));
    if let Some(p) = &piece {
        let template = lang::get(&format!("visor.overlay.template.{}.name", p.template()));
        out.push(fill(sx + 24, sy + 25, 75, 10, GRAY));
        out.push(label(sx + 26, sy + 27, 73, 8, lang::get("visor.overlay.options.overlays.template").replace("%s", &template), OV_TEXT, false));
    }
    out.push(fill(sx + 5, sy + 39, 92, 54, GRAY));
    out.push(Widget {
        x: sx + 5,
        y: sy + 39,
        w: 92,
        h: 54,
        kind: Kind::OvBox { text: ov_desc(o), hint: String::new(), scale: 0.6, scroll: st.desc_scroll, focused: false },
        active: false,
        on: Use::None,
        tooltip: None,
    });
    let gs = groups(o);
    if gs.is_empty() {
        out.push(fill(sx, sy + 99, 102, 111, BLACK));
        out.push(label(sx + 15, sy + 152, 72, 8, lang::get("visor.overlay.options.overlays.options_not_found"), OV_TEXT, true));
        return;
    }
    out.push(fill(sx, sy + 99, 102, 73, BLACK));
    out.push(label(sx + 9, sy + 102, 84, 8, lang::get("visor.overlay.options.overlays.select_options"), OV_TEXT, true));
    let unsaved_any = gs.iter().any(|&g| st.unsaved(o, g));
    if let Some(g) = st.group {
        let c = tex1::COPY;
        let mut copy = sheet(sx + 112, sy + 99, 17, 17, SHEET_1, [c[0], c[1], c[0], c[2]], false, false, OvUse::Copy);
        copy.active = g.copies() && !st.unsaved(o, g);
        out.push(if unsaved_any { tip(copy, "visor.overlay.options.overlays.copy.tooltip_not_saved") } else { tip(copy, "visor.overlay.options.overlays.copy_options.tooltip") });
    }
    if st.copied.is_some() {
        let p = tex1::PASTE;
        let mut paste = sheet(sx + 112, sy + 124, 17, 17, SHEET_1, [p[0], p[1], p[0], p[2]], false, false, OvUse::Paste);
        paste.active = st.group.is_some_and(|g| st.copied.as_ref().is_some_and(|c| c.0 == g) && g.copies() && !st.unsaved(o, g));
        out.push(if unsaved_any { tip(paste, "visor.overlay.options.overlays.paste.tooltip_not_saved") } else { tip(paste, "visor.overlay.options.overlays.paste_options.tooltip") });
    }
    out.push(tip(sheet(sx + 112, sy + 156, 17, 17, SHEET_1, [tex1::LOAD, tex1::LOAD_HOVERED, tex1::LOAD, tex1::LOAD], false, false, OvUse::Load), "visor.overlay.options.overlays.load.tooltip"));
    let labels: Vec<(String, bool)> = gs.iter().map(|&g| (g.name(), st.group == Some(g))).collect();
    list_rows_in((sx + 5, sy + 110, 93, 58), &labels, st.groups_scroll, false, &[], |i| Use::Ov(OvUse::PickGroup(gs[i])), LIST_ITEM, GRAY, out);
    out.push(flat(sx, sy + 176, 102, 15, BLACK, lang::get("visor.overlay.options.overlays.load_defaults"), OV_TEXT, false, OvUse::LoadDefaults));
    let save_text = lang::get("visor.overlay.options.overlays.save");
    let save_x = if custom { sx } else { sx + 9 };
    let save = if unsaved_any {
        let mut s = sheet(save_x, sy + 195, 83, 15, SHEET_1, one(tex1::SAVE_WARNING), true, false, OvUse::Save);
        if let Kind::Sheet { text, pad, .. } = &mut s.kind {
            (*text, *pad) = (save_text, 13);
        }
        tip(s, "visor.overlay.options.overlays.save.tooltip_not_saved")
    } else {
        flat(save_x, sy + 195, 83, 15, BLACK, save_text, OV_TEXT, false, OvUse::Save)
    };
    if custom && st.confirm_remove {
        out.push(flat(sx, sy + 195, 83, 15, BLACK, lang::get("visor.overlay.options.overlays.confirm_remove"), OV_TEXT, false, OvUse::RemoveConfirm));
        out.push(sheet(sx + 87, sy + 195, 15, 15, SHEET_1, [tex1::CANCEL, tex1::CANCEL_HOVERED, tex1::CANCEL, tex1::CANCEL], false, false, OvUse::RemoveCancel));
    } else {
        if custom {
            out.push(sheet(sx + 87, sy + 195, 15, 15, SHEET_1, [tex1::REMOVE, tex1::REMOVE_HOVERED, tex1::REMOVE, tex1::REMOVE], false, false, OvUse::Remove));
        }
        out.push(save);
    }
}

/// `SetupIdentityWidgetSet` at `(x, y)`: name, (id preview), description, icon.
fn identity_widgets(out: &mut Vec<Widget>, st: &Ov, (x, y): (i32, i32), preview: Option<String>, fields: [OvField; 3]) {
    let with_id = preview.is_some();
    out.push(tip(field(x + 14, y + 43, 92, 13, fields[0], st, GRAY, "visor.overlay.options.overlays.create_overlay.type_name"), "visor.overlay.options.overlays.create_overlay.type_name.tooltip"));
    if let Some(id) = preview {
        out.push(label(x + 18, y + 58, 84, 5, lang::get("visor.overlay.options.overlays.id").replace("%s", &id), ID_TEXT_COLOR, false));
    }
    let (dy, dh) = if with_id { (68, 75) } else { (66, 54) };
    out.push(fill(x + 14, y + dy, 92, dh, GRAY));
    out.push(Widget {
        x: x + 14,
        y: y + dy,
        w: 92,
        h: dh,
        kind: Kind::OvBox {
            text: st.value(fields[1]),
            hint: lang::get("visor.overlay.options.overlays.create_overlay.type_description"),
            scale: 0.6,
            scroll: 0.0,
            focused: st.focus == Some(fields[1]),
        },
        active: true,
        on: Use::Ov(OvUse::Focus(fields[1])),
        tooltip: Some(lang::get("visor.overlay.options.overlays.create_overlay.type_description.tooltip")),
    });
    // `SetupIconWidgetSet`.
    let (ix, iy) = (x + 6, y + if with_id { 151 } else { 128 });
    out.push(label(ix + 10, iy + 5, 88, 8, lang::get("visor.overlay.options.overlays.create_overlay.load_icon"), OV_TEXT, true));
    let path = st.value(fields[2]);
    out.push(icon(ix + 19, iy + 18, 40, path.clone()));
    out.push(icon(ix + 70, iy + 28, 19, path));
    out.push(tip(field(ix + 4, iy + 71, 100, 13, fields[2], st, GRAY, "visor.overlay.options.overlays.create_overlay.type_icon_path"), "visor.overlay.options.overlays.create_overlay.type_icon_path.tooltip"));
}

/// `CreateOverlayWidgetSet.isReadyToCreate`: what is missing, or None.
fn create_missing(st: &Ov) -> Option<&'static str> {
    if st.name.trim().is_empty() {
        Some("visor.overlay.options.overlays.create_overlay.create.tooltip.name")
    } else if st.template.is_none() {
        Some("visor.overlay.options.overlays.create_overlay.create.tooltip.template")
    } else {
        None
    }
}

/// `CreateOverlayWidgetSet`.
fn create_widgets(out: &mut Vec<Widget>, st: &Ov, mx: i32, my: i32) {
    let preview = st.template.map_or("-".to_string(), |t| super::visor_presets::generate_id(&st.name, Some(t), overlays::id_taken));
    identity_widgets(out, st, (mx, my), Some(preview), [OvField::Name, OvField::Desc, OvField::Icon]);
    out.push(label(mx + 129, my + 38, 88, 8, lang::get("visor.overlay.options.overlays.create_overlay.select_template"), OV_TEXT, true));
    out.push(field(mx + 125, my + 50, 77, 15, OvField::TemplateSearch, st, GRAY, "visor.overlay.options.overlays.find"));
    let fg = tex1::FILTER_GRAY;
    out.push(sheet(mx + 206, my + 50, 15, 15, SHEET_1, [fg[0], fg[1], fg[2], fg[2]], false, st.t_filter, OvUse::TemplateFilterToggle));
    let q = norm(&st.value(OvField::TemplateSearch));
    let name_of = |id: &str| lang::get(&format!("visor.overlay.template.{id}.name"));
    let shown: Vec<&'static str> = TEMPLATES.iter().copied().filter(|id| st.t_core && (q.is_empty() || norm(&name_of(id)).contains(&q))).collect();
    let labels: Vec<(String, bool)> = shown.iter().map(|&id| (name_of(id), st.template == Some(id))).collect();
    let tips: Vec<Option<String>> = shown
        .iter()
        .map(|id| {
            let t = lang::get("visor.overlay.options.overlays.create_overlay.template_tooltip");
            Some(t.replacen("%s", CORE, 1).replacen("%s", &lang::get(&format!("visor.overlay.template.{id}.description")), 1))
        })
        .collect();
    list_rows_in((mx + 125, my + 68, 96, 154), &labels, st.t_scroll, false, &tips, |i| Use::Ov(OvUse::Template(shown[i])), LIST_ITEM, GRAY, out);
    let missing = create_missing(st);
    let create_text = lang::get("visor.overlay.options.overlays.create_overlay.create");
    let mut create = match missing {
        None => flat(mx + 122, my + 230, 102, 15, BLACK, create_text, OV_TEXT, false, OvUse::Create),
        Some(_) => {
            let mut s = sheet(mx + 122, my + 230, 102, 15, SHEET_1, one(tex1::CREATE_WARNING), false, false, OvUse::Create);
            if let Kind::Sheet { text, .. } = &mut s.kind {
                *text = create_text;
            }
            s.active = false;
            s
        }
    };
    create.tooltip = Some(lang::get(missing.unwrap_or("visor.overlay.options.overlays.create_overlay.create.tooltip")));
    out.push(create);
    if st.t_filter {
        let (fx, fy) = (mx + 234, my + 57);
        out.push(pic(fx, fy, 114, 188, "overlays_bg_main_filters"));
        out.push(label(fx + 8, fy + 6, 98, 11, lang::get("visor.overlay.options.overlays.filters.addons"), OV_TEXT, true));
        filter_list(out, st, (fx + 6, fy + 33), (fx + 22, fy + 33), (fx + 7, fy + 51, 103, 133), &[(CORE.to_string(), st.t_core)], OvField::TemplateFilterSearch, OvUse::TemplateFilterAll, |_| OvUse::TemplateCore);
    }
}

/// The anchor's enum name (`PoseAnchor.toString`).
fn anchor_name(a: overlays::PoseAnchor) -> String {
    a.label().rsplit('.').next().unwrap_or_default().to_string()
}

/// The option group's `OptionsScreen` in its background at `(x, y)`, `w` wide.
fn options_widgets(out: &mut Vec<Widget>, st: &Ov, o: Overlay, g: Group, (x, y, w): (i32, i32, i32)) {
    let opts = overlays::get(o);
    match g {
        Group::Visibility => {
            let t = if opts.visible { tex2::AIM_ACTIVE } else { tex2::AIM };
            out.push(tip(sheet(x + (w - 35) / 2, y + 35, 35, 35, SHEET_2, one(t), true, false, OvUse::Visible), "visor.overlay.options.visibility.tooltip"));
        }
        Group::Misc => {
            let v = match opts.update_options.unwrap_or("OFF") {
                "TICK" => lang::get("visor.button.tick"),
                "FRAME" => lang::get("visor.button.frame"),
                _ => lang::get("options.off"),
            };
            // `(width / 2 - 83 / 2, 30)` in the menu's own screen, which centres the background.
            let mut b = flat(x + w / 2 - 83 / 2, 30, 83, 15, GRAY, lang::get("visor.overlay.options.misc.update_options").replace("%s", &v), OV_TEXT, false, OvUse::MiscCycle);
            if let Kind::Button { dynamic, .. } = &mut b.kind {
                *dynamic = true;
            }
            out.push(tip(b, "visor.overlay.options.misc.update_options.tooltip"));
        }
        // `OptionsScreenGeneral`: a two-column `WidgetsList` of the properties (the HUD layer).
        Group::General => {
            let on = opts.hud_layer.unwrap_or(true);
            let text = format!("{}: {}", lang::get("visor.overlay.property.hud_layer"), lang::get(if on { "options.on" } else { "options.off" }));
            let mut b = flat(x + 10, y + 15, (w - 20 - 4) / 2, 15, GRAY, text, OV_TEXT, false, OvUse::HudLayer);
            if let Kind::Button { selected, .. } = &mut b.kind {
                *selected = false;
            }
            out.push(b);
        }
        Group::Identity => identity_widgets(out, st, (x, y - 20), None, [OvField::IdName, OvField::IdDesc, OvField::IdIcon]),
        Group::Pose => pose_widgets(out, st, o, (x, y)),
        Group::Region => region_widgets(out, st, o, (x, y)),
        Group::Button => button_widgets(out, st, o, (x, y)),
    }
}

/// `OptionsScreenButtonTemplate.colorOf` as ARGB.
fn btn_color_of(b: &overlays::Button, target: u8) -> u32 {
    let rgb = |[r, g, bl]: [u8; 3]| u32::from(r) << 16 | u32::from(g) << 8 | u32::from(bl);
    match target {
        1 => 0xFF00_0000 | rgb(b.text_color),
        2 => b.hover_color.map_or(rgb(b.color), |h| 0xFF00_0000 | rgb(h)),
        _ => rgb(b.color) | if b.transparent { 0 } else { 0xFF00_0000 },
    }
}

/// `OptionsScreenButtonTemplate.initMainPage` and the other pages, in the 175x256 background.
fn button_widgets(out: &mut Vec<Widget>, st: &Ov, o: Overlay, (x, y): (i32, i32)) {
    use overlays::ButtonAction;
    const LANG: &str = "visor.overlay.options.button_template.";
    let Some(b) = overlays::button(o) else { return };
    let (sx, full) = (x + 10, 175 - 20);
    let half = (full - 6) / 2;
    let rx = sx + half + 6;
    let fh = 18;
    let l = |k: &str| lang::get(&format!("{LANG}{k}"));
    let text = |x: i32, y: i32, t: String, c: u32| label(x, y, 175, 9, t, c, false);
    let back = |y: i32| flat(sx, y, full, fh, GRAY, lang::get("visor.button.back"), WHITE, false, OvUse::BtnBack);
    match st.btn_page {
        BtnPage::Main => {
            let mut ly = y + 13;
            out.push(text(sx, ly, l("width"), WHITE));
            out.push(text(rx, ly, l("height"), WHITE));
            ly += 32;
            out.push(text(sx, ly, l("text"), WHITE));
            out.push(text(rx, ly, l("text_color"), WHITE));
            ly += 64;
            match b.action {
                ButtonAction::Key => {
                    out.push(label(sx, ly, full, 9, l("key"), WHITE, true));
                }
                ButtonAction::Command => out.push(text(sx, ly, l("command"), WHITE)),
                _ => {}
            }
            ly += 64;
            if b.texture_mode {
                out.push(text(sx, ly, l("texture"), WHITE));
                out.push(text(sx, ly + 32, l("hover_texture"), WHITE));
            } else {
                out.push(text(sx, ly, l("fill_color"), WHITE));
                out.push(text(rx, ly, l("hover_color"), WHITE));
            }
            let mut fy = y + 22;
            out.push(field(sx, fy, half, fh, OvField::Btn(0), st, GRAY, &format!("{LANG}width")));
            out.push(field(rx, fy, half, fh, OvField::Btn(1), st, GRAY, &format!("{LANG}height")));
            fy += 32;
            out.push(field(sx, fy, half, fh, OvField::Btn(2), st, GRAY, &format!("{LANG}text")));
            out.push(swatch(rx, fy, half, fh, btn_color_of(&b, 1), OvUse::BtnColor(1)));
            fy += 32;
            let vis = l("visible").replace("%s", &l(if b.world_only { "visible.world" } else { "visible.always" }));
            out.push(flat(sx, fy, half, fh, GRAY, vis, WHITE, false, OvUse::BtnVisible));
            let (ai, ak) = match b.action {
                ButtonAction::Key => (0, "key"),
                ButtonAction::Command => (1, "command"),
                ButtonAction::OverlayVisibility => (2, "overlay_visibility"),
                ButtonAction::VrAction => (3, "vr_action"),
            };
            out.push(slider(rx, fy, half, fh, l("action").replace("%s", &l(&format!("action.{ak}"))), ai, 4, OvUse::BtnSlider(0)));
            fy += 32;
            match b.action {
                ButtonAction::Key => out.push(field(sx + (full - half) / 2, fy, half, fh, OvField::Btn(3), st, GRAY, &format!("{LANG}key"))),
                ButtonAction::Command => out.push(field(sx, fy, full, fh, OvField::Btn(4), st, GRAY, &format!("{LANG}command"))),
                ButtonAction::OverlayVisibility => {
                    out.push(flat(sx, fy, full, fh, GRAY, l("configure_overlays"), WHITE, false, OvUse::BtnConfigure));
                }
                ButtonAction::VrAction => {
                    // `vrActionText`.
                    let t = if b.vr_action_set.is_empty() || b.vr_action.is_empty() {
                        l("vr_action.select")
                    } else {
                        match horizon_vr::visor_input::set_view(&b.vr_action_set)
                            .and_then(|set| set.actions.iter().find(|a| a.id == b.vr_action).map(|a| (set.name_key.clone(), a.name_key.clone())))
                        {
                            Some((set, a)) => format!("{}: {}", lang::get(&set), lang::get(&a)),
                            None => l("vr_action.unknown"),
                        }
                    };
                    out.push(tip(flat(sx, fy, full, fh, GRAY, t, WHITE, false, OvUse::BtnConfigure), &format!("{LANG}vr_action.tooltip")));
                }
            }
            let my = fy + 32;
            let mode = if b.texture_mode { "TEXTURE" } else { "COLOR" };
            out.push(slider(sx + (full - 60) / 2, my, 60, 20, l("mode").replace("%s", mode), usize::from(b.texture_mode), 2, OvUse::BtnSlider(1)));
            let cy = my + 32;
            if b.texture_mode {
                out.push(field(sx, cy, full, fh, OvField::Btn(5), st, GRAY, &format!("{LANG}texture")));
                out.push(field(sx, cy + 32, full, fh, OvField::Btn(6), st, GRAY, &format!("{LANG}hover_texture")));
            } else {
                out.push(swatch(sx, cy, half, fh, btn_color_of(&b, 0), OvUse::BtnColor(0)));
                out.push(swatch(rx, cy, half, fh, btn_color_of(&b, 2), OvUse::BtnColor(2)));
            }
        }
        BtnPage::Color => {
            let title = ["color", "text_color", "hover_color"][usize::from(st.btn_target.min(2))];
            out.push(text(sx, y + 15, l(title), WHITE));
            let py = y + 26;
            let aw = full - 10 - 4;
            let [hue, sat, val] = st.btn_hsv;
            out.push(Widget { x: sx, y: py, w: aw, h: 78, kind: Kind::Picker { hue, sat, val }, active: true, on: Use::Ov(OvUse::BtnArea), tooltip: None });
            out.push(Widget { x: sx + aw + 4, y: py, w: 10, h: 78, kind: Kind::HueStrip(hue), active: true, on: Use::Ov(OvUse::BtnHue), tooltip: None });
            let clear_ok = st.btn_target != 1;
            let ty = py + 78 + 4;
            let fy = if clear_ok { ty + 16 + 4 } else { ty };
            if clear_ok {
                let on = lang::get(if st.btn_clear { "visor.widgets.color_picker.transparent.on" } else { "visor.widgets.color_picker.transparent.off" });
                out.push(flat(sx, ty, full, 16, GRAY, lang::get("visor.widgets.color_picker.transparent").replace("%s", &on), WHITE, false, OvUse::BtnTransparent));
            }
            let mut sample = swatch(sx, fy, 16, 16, hsv_argb(hue, sat, val, if st.btn_clear { 0 } else { 255 }), OvUse::BtnBack);
            (sample.active, sample.on) = (false, Use::None);
            out.push(sample);
            out.push(field(sx + 20, fy, full - 20, 16, OvField::Btn(7), st, GRAY, "visor.widgets.color_picker.hex"));
            out.push(back(fy + 16 + 4 + 6 + 2));
        }
        BtnPage::Overlays | BtnPage::VrActionSets | BtnPage::VrActions => {
            let page = st.btn_page;
            let (title, empty) = match page {
                BtnPage::Overlays => (l("overlays.title"), "overlays.empty"),
                BtnPage::VrActionSets => (l("vr_action_sets.title"), "vr_action_sets.empty"),
                _ => (
                    horizon_vr::visor_input::set_view(&st.btn_set).map_or_else(|| l("vr_actions.title"), |s| lang::get(&s.name_key)),
                    "vr_actions.empty",
                ),
            };
            out.push(text(sx, y + 15, title, WHITE));
            let ly = y + 28;
            let by = y + 256 - 12 - fh;
            let lh = fh.max(by - ly - 8);
            let (rows, tips) = match page {
                BtnPage::Overlays => (btn_overlay_rows(o, &b), Vec::new()),
                BtnPage::VrActionSets => vr_set_rows(),
                _ => (vr_action_rows(&st.btn_set), Vec::new()),
            };
            if rows.is_empty() {
                out.push(text(sx, y + 128, l(empty), 0xFFAA_AAAA));
            } else {
                let labels: Vec<(String, bool)> = rows.iter().map(|r| (r.1.clone(), false)).collect();
                let ids: Vec<String> = rows.into_iter().map(|r| r.0).collect();
                let on = |i: usize| {
                    Use::Ov(match page {
                        BtnPage::Overlays => OvUse::BtnOverlay(ids[i].clone()),
                        BtnPage::VrActionSets => OvUse::BtnVrSet(ids[i].clone()),
                        _ => OvUse::BtnVrAction(ids[i].clone()),
                    })
                };
                list_rows_in((sx, ly, full, lh), &labels, st.btn_scroll, false, &tips, on, LIST_ITEM, GRAY, out);
            }
            out.push(back(by));
        }
    }
}

/// `OverlayOptionsButtonTemplate.getSelectableActions`: a set's button actions, not the mouse ones.
fn vr_selectable(set: &horizon_vr::visor_input::SetView) -> Vec<(String, String)> {
    set.actions.iter().filter(|a| !a.vec2 && !a.mouse).map(|a| (a.id.clone(), lang::get(&a.name_key))).collect()
}

/// `buildVrActionSetRows`, with each set's tooltip.
fn vr_set_rows() -> (Vec<(String, String)>, Vec<Option<String>>) {
    horizon_vr::visor_input::sets()
        .into_iter()
        .filter(|s| !vr_selectable(s).is_empty())
        .map(|s| {
            let tip = lang::get(&s.tooltip_key);
            ((s.id.clone(), lang::get(&s.name_key)), (tip != s.tooltip_key).then_some(tip))
        })
        .unzip()
}

/// `buildVrActionRows`.
fn vr_action_rows(set: &str) -> Vec<(String, String)> {
    horizon_vr::visor_input::set_view(set).map(|s| vr_selectable(&s)).unwrap_or_default()
}

/// `buildOverlayRows`: other overlays with a visibility option, by name, as id and
/// "name — state".
fn btn_overlay_rows(o: Overlay, b: &overlays::Button) -> Vec<(String, String)> {
    use overlays::VisibilityAction;
    let mut rows: Vec<(String, String)> = overlays::all()
        .into_iter()
        .filter(|&x| x != o && groups(x).contains(&Group::Visibility))
        .map(|x| {
            let id = overlays::piece_id(x).unwrap_or_else(|| x.id().to_string());
            let name = overlays::name(x).unwrap_or_else(|| lang::get(x.label()));
            let state = match b.overlay_actions.iter().find(|(i, _)| *i == id).map(|a| a.1) {
                None => "none",
                Some(VisibilityAction::Toggle) => "toggle",
                Some(VisibilityAction::Show) => "show",
                Some(VisibilityAction::Hide) => "hide",
            };
            let state = lang::get(&format!("visor.overlay.options.button_template.overlays.state.{state}"));
            (id, format!("{name} \u{2014} {state}"))
        })
        .collect();
    rows.sort_by(|a, b| a.1.cmp(&b.1));
    rows
}

fn swatch(x: i32, y: i32, w: i32, h: i32, argb: u32, on: OvUse) -> Widget {
    Widget { x, y, w, h, kind: Kind::Swatch(argb), active: true, on: Use::Ov(on), tooltip: None }
}

/// `SliderWidget` over `entries` values.
#[allow(clippy::too_many_arguments)]
fn slider(x: i32, y: i32, w: i32, h: i32, text: String, index: usize, entries: usize, on: OvUse) -> Widget {
    Widget { x, y, w, h, kind: Kind::Slider { text, color: WHITE, index, entries, dynamic: true }, active: true, on: Use::Ov(on), tooltip: None }
}

/// `OptionsScreenRegion`'s layout constants.
const REGION_FIELD_H: i32 = 15;
const REGION_KNOB: i32 = 8;
const REGION_SLOP: i32 = 4;

/// The HUD's screen in GUI pixels (`getGuiWidth`, `getGuiHeight`) as the region was last drawn.
static SCREEN: Mutex<(i32, i32)> = Mutex::new((1, 1));

fn screen() -> (i32, i32) {
    *SCREEN.lock().unwrap_or_else(|e| e.into_inner())
}

/// The region as x, y, width, height; unset (a zero side) is the whole screen.
fn region_now(o: Overlay, (sw, sh): (i32, i32)) -> [i32; 4] {
    match overlays::get(o).region {
        Some(r) if r[2] > 0 && r[3] > 0 => r,
        _ => [0, 0, sw, sh],
    }
}

/// `setRegionProperties` with the editors' clamps, and the pose scale following the width
/// (`tick`: scale times the root of the width's change).
fn set_region(o: Overlay, [x, y, w, h]: [i32; 4]) {
    let (sw, sh) = screen();
    let old = region_now(o, (sw, sh));
    let nx = x.clamp(0, sw);
    let ny = y.clamp(0, sh);
    let nw = w.min(sw - nx).max(1);
    let nh = h.min(sh - ny).max(1);
    overlays::change(o, |r| {
        r.region = Some([nx, ny, nw, nh]);
        if nw != old[2] && old[2] > 0 {
            r.pose.scale *= (nw as f32 / old[2] as f32).sqrt();
        }
    });
}

/// The preview box (x, y, w, h) and its scale (`computePreviewArea`), for a background at `(x, y)`.
fn region_preview((x, y): (i32, i32), (sw, sh): (i32, i32)) -> (i32, i32, i32, i32, f64) {
    // Below the height editor: 20, then fields 15 high with gaps of 10, 20, 10.
    let start = y + 20 + REGION_FIELD_H * 4 + 10 + 20 + 10;
    let (left, right) = (x + 8, x + 175 - 8);
    let top = (y + 8).max(start + 8);
    let bottom = y + 256 - 8;
    let (aw, ah) = ((right - left).max(1), (bottom - top).max(1));
    let (fw, fh) = (sw.max(1), sh.max(1));
    let scale = (f64::from(aw) / f64::from(fw)).min(f64::from(ah) / f64::from(fh));
    let dw = ((f64::from(fw) * scale).floor() as i32).max(1);
    let dh = ((f64::from(fh) * scale).floor() as i32).max(1);
    (left + (aw - dw) / 2, top + (ah - dh) / 2, dw, dh, scale)
}

/// `OptionsScreenRegion.DragHandle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Handle {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Top,
    Bottom,
    Left,
    Right,
    Move,
}

/// The region drawn in the preview: x, y, w, h (`drawInteractiveRegionOverlay`, unclamped).
fn region_rect(r: [i32; 4], (px, py, _, _, scale): (i32, i32, i32, i32, f64)) -> (i32, i32, i32, i32) {
    let rx = px + (f64::from(r[0]) * scale).round() as i32;
    let ry = py + (f64::from(r[1]) * scale).round() as i32;
    let rw = ((f64::from(r[2]) * scale).round() as i32).max(1);
    let rh = ((f64::from(r[3]) * scale).round() as i32).max(1);
    (rx, ry, rw, rh)
}

/// `handleAt`.
fn handle_at((mx, my): (i32, i32), (rx, ry, rw, rh): (i32, i32, i32, i32)) -> Option<Handle> {
    let half = REGION_KNOB / 2;
    let knob = |cx: i32, cy: i32| mx >= cx - half && mx <= cx - half + REGION_KNOB && my >= cy - half && my <= cy - half + REGION_KNOB;
    let hedge = |x1: i32, x2: i32, y: i32| mx >= x1 - REGION_SLOP && mx <= x2 + REGION_SLOP && (my - y).abs() <= REGION_SLOP;
    let vedge = |y1: i32, y2: i32, x: i32| my >= y1 - REGION_SLOP && my <= y2 + REGION_SLOP && (mx - x).abs() <= REGION_SLOP;
    if knob(rx, ry) {
        Some(Handle::TopLeft)
    } else if knob(rx + rw, ry) {
        Some(Handle::TopRight)
    } else if knob(rx, ry + rh) {
        Some(Handle::BottomLeft)
    } else if knob(rx + rw, ry + rh) {
        Some(Handle::BottomRight)
    } else if hedge(rx, rx + rw, ry) {
        Some(Handle::Top)
    } else if hedge(rx, rx + rw, ry + rh) {
        Some(Handle::Bottom)
    } else if vedge(ry, ry + rh, rx) {
        Some(Handle::Left)
    } else if vedge(ry, ry + rh, rx + rw) {
        Some(Handle::Right)
    } else if rw - 2 * REGION_SLOP >= REGION_KNOB
        && rh - 2 * REGION_SLOP >= REGION_KNOB
        && mx > rx + REGION_SLOP
        && mx < rx + rw - REGION_SLOP
        && my > ry + REGION_SLOP
        && my < ry + rh - REGION_SLOP
    {
        Some(Handle::Move)
    } else {
        None
    }
}

/// `onMouseDragged`: the region a handle dragged by `(dx, dy)` screen pixels makes.
fn dragged(handle: Handle, [x, y, w, h]: [i32; 4], (dx, dy): (i32, i32), (sw, sh): (i32, i32)) -> [i32; 4] {
    match handle {
        Handle::TopLeft => [x + dx, y + dy, w - dx, h - dy],
        Handle::TopRight => [x, y + dy, w + dx, h - dy],
        Handle::BottomLeft => [x + dx, y, w - dx, h + dy],
        Handle::BottomRight => [x, y, w + dx, h + dy],
        Handle::Top => [x, y + dy, w, h - dy],
        Handle::Bottom => [x, y, w, h + dy],
        Handle::Left => [x + dx, y, w - dx, h],
        Handle::Right => [x, y, w + dx, h],
        Handle::Move => [(x + dx).min(sw - w).max(0), (y + dy).min(sh - h).max(0), w, h],
    }
}

/// `OptionsScreenRegion`: four integer editors over a preview of the screen with the region.
fn region_widgets(out: &mut Vec<Widget>, st: &Ov, o: Overlay, (x, y): (i32, i32)) {
    let sc = screen();
    let fw = (175 - 30) / 2;
    let fx = x + (175 - fw) / 2;
    let ys = [y + 20, y + 45, y + 80, y + 105];
    let tips = ["x", "y", "width", "height"];
    for (row, (&fy, (letter, key))) in ys.iter().zip(["x", "y", "w", "h"].into_iter().zip(tips)).enumerate() {
        out.push(label(fx, fy - 8, fw, 8, letter.into(), POSE_AXIS, true));
        let row = row as u8;
        for (right, ax, t) in [(false, fx, tex2::ARROW_GRAY_LEFT), (true, fx + fw - REGION_FIELD_H, tex2::ARROW_GRAY_RIGHT)] {
            let dragging = matches!(st.drag, Some(OvDrag::RegionArrow { row: r, right: s, .. }) if r == row && s == right);
            out.push(sheet(ax, fy, REGION_FIELD_H, REGION_FIELD_H, SHEET_2, one(t), true, dragging, OvUse::RegionArrow { row, right }));
        }
        let gap = 2;
        let f = field(fx + REGION_FIELD_H + gap, fy, fw - (REGION_FIELD_H + gap) * 2, REGION_FIELD_H, OvField::Region(row), st, GRAY, "");
        out.push(tip(f, &format!("visor.overlay.options.screen_region.{key}")));
    }
    let pv = region_preview((x, y), sc);
    let (px, py, pw, ph, _) = pv;
    out.push(Widget { x: px, y: py, w: pw, h: ph, kind: Kind::HudPicture, active: false, on: Use::None, tooltip: None });
    let (mut rx, mut ry, mut rw, mut rh) = region_rect(region_now(o, sc), pv);
    rx = rx.max(px);
    ry = ry.max(py);
    rw = rw.min(px + pw - rx);
    rh = rh.min(py + ph - ry);
    let dark = 0x8000_0000;
    out.push(fill(px, py, pw, ry - py, dark));
    out.push(fill(px, ry + rh, pw, py + ph - (ry + rh), dark));
    out.push(fill(px, ry, rx - px, rh, dark));
    out.push(fill(rx + rw, ry, px + pw - (rx + rw), rh, dark));
    for (bx, by, bw, bh) in [(rx, ry, rw, 1), (rx, ry + rh - 1, rw, 1), (rx, ry, 1, rh), (rx + rw - 1, ry, 1, rh)] {
        out.push(fill(bx, by, bw, bh, WHITE));
    }
    let half = REGION_KNOB / 2;
    for (cx, cy) in [(rx, ry), (rx + rw, ry), (rx, ry + rh), (rx + rw, ry + rh)] {
        let (x1, y1) = (cx - half, cy - half);
        out.push(fill(x1 - 1, y1 - 1, REGION_KNOB + 2, REGION_KNOB + 2, 0xFF00_0000));
        out.push(fill(x1, y1, REGION_KNOB, REGION_KNOB, WHITE));
    }
    out.push(Widget { x: px, y: py, w: pw + 1, h: ph + 1, kind: Kind::Hotspot, active: true, on: Use::Ov(OvUse::RegionPreview), tooltip: None });
}

/// `OptionsScreenPose` and its `PoseEditorWidgetSet`.
fn pose_widgets(out: &mut Vec<Widget>, st: &Ov, o: Overlay, (x, y): (i32, i32)) {
    let p = overlays::get(o).pose;
    let carried = horizon_vr::overlay_carried() == Some(o);
    out.push(tip(sheet(x + 14, y + 14, 40, 40, SHEET_2, one(if st.demo { tex2::DEMO_ACTIVE } else { tex2::DEMO }), true, false, OvUse::Demo), "visor.overlay.options.pose.demo.tooltip"));
    let emulating = horizon_vr::demo_emulating();
    let e = if emulating { tex2::EMULATE_ACTIVE } else { tex2::EMULATE };
    let mut emulate = sheet(x + 121, y + 14, 40, 40, SHEET_2, [e, e, e, tex2::EMULATE_INACTIVE], true, false, OvUse::Emulate);
    emulate.active = st.demo;
    out.push(tip(emulate, "visor.overlay.options.pose.emulation.tooltip"));
    out.push(tip(sheet(x + 70, y + 27, 35, 35, SHEET_2, one(if p.aimed { tex2::AIM_ACTIVE } else { tex2::AIM }), true, false, OvUse::Aim), "visor.overlay.options.pose.aimed.tooltip"));
    let mut apply = sheet(x + 14, y + 218, 24, 24, SHEET_2, [tex2::APPLY, tex2::APPLY, tex2::APPLY, tex2::APPLY_INACTIVE], true, false, OvUse::ApplyOffset);
    apply.active = !emulating;
    out.push(tip(apply, "visor.overlay.options.pose.apply_offset.tooltip"));
    let mut teleport = sheet(x + 75, y + 218, 24, 24, SHEET_2, [tex2::TELEPORT, tex2::TELEPORT, tex2::TELEPORT, tex2::TELEPORT_INACTIVE], true, false, OvUse::Teleport);
    teleport.active = !emulating;
    out.push(tip(teleport, "visor.overlay.options.pose.teleport.tooltip"));
    out.push(tip(sheet(x + 137, y + 218, 24, 24, SHEET_2, one(if carried { tex2::DRAG_ACTIVE } else { tex2::DRAG }), true, false, OvUse::HandDrag), "visor.overlay.options.pose.drag.tooltip"));
    for (pos, sx, anchor) in [(true, 14, p.position_anchor), (false, 99, p.rotation_anchor)] {
        let key = if pos { "visor.overlay.options.pose.position_anchor" } else { "visor.overlay.options.pose.rotation_anchor" };
        let index = overlays::PoseAnchor::ALL.iter().position(|&a| a == anchor).unwrap_or(0);
        out.push(Widget {
            x: x + sx,
            y: y + 79,
            w: 60,
            h: 15,
            kind: Kind::Slider { text: lang::get(key).replace("%s", &anchor_name(anchor)), color: WHITE, index, entries: overlays::PoseAnchor::ALL.len(), dynamic: true },
            active: true,
            on: Use::Ov(OvUse::Anchor(pos)),
            tooltip: Some(lang::get(&format!("{key}.tooltip"))),
        });
    }
    let (ex, ey) = (x + 14, y + 106);
    out.push(fill(ex, ey, 147, 101, POSE_BG));
    for (i, (dx, key)) in [(3, "visor.overlay.options.pose.position"), (53, "visor.overlay.options.pose.rotation"), (104, "visor.overlay.options.pose.scale")].into_iter().enumerate() {
        let mut b = flat(ex + dx, ey + 3, 40, 13, BLACK, lang::get(key), WHITE, st.editor == i as u8, OvUse::Editor(i as u8));
        if let Kind::Button { dynamic, .. } = &mut b.kind {
            *dynamic = true;
        }
        out.push(b);
    }
    let rows: &[(u8, i32)] = if st.editor == 2 { &[(0, 55)] } else { &[(0, 31), (1, 55), (2, 79)] };
    if st.editor != 2 {
        for (axis, dy) in [("X", 23), ("Y", 47), ("Z", 71)] {
            out.push(label(ex + 24, ey + dy, 93, 8, axis.into(), POSE_AXIS, true));
        }
    }
    for &(row, dy) in rows {
        let (vx, vy) = (ex + 24, ey + dy);
        for (right, ax, t) in [(false, vx, tex2::ARROW_LEFT), (true, vx + 93 - 13, tex2::ARROW_RIGHT)] {
            let dragging = matches!(st.drag, Some(OvDrag::Arrow { row: r, right: s, .. }) if r == row && s == right);
            out.push(sheet(ax, vy, 13, 13, SHEET_2, one(t), true, dragging, OvUse::Arrow { row, right }));
        }
        out.push(field(vx + 13 + 4, vy, 93 - (13 + 4) * 2, 13, OvField::Value(row), st, BLACK, ""));
    }
}

impl Game<'_> {
    /// `VRSettingsScreen`'s overlay settings button: `VROverlaySettings.setEnabled(true)`.
    fn open_visor_overlays(&mut self) {
        if ov_open() {
            return;
        }
        *ov() = Some(Ov::new());
        set_part(0);
        horizon_vr::open_settings();
    }

    /// `setEnabled(false)` (`onDisable`): the options menu closes, the tab goes back to Overlays.
    fn close_visor_overlays(&mut self) {
        horizon_vr::show_demo(None);
        *ov() = None;
        horizon_vr::close_settings();
        set_part(0);
        super::vr_hotbar::show_canvas(horizon_vr::SETTINGS_CANVAS, None);
        super::vr_hotbar::show_canvas(horizon_vr::OPTIONS_CANVAS, None);
    }

    /// The floating settings this frame: where they are, and the cursor hand's trigger and right
    /// stick on them. Whether they took the trigger.
    pub(crate) fn visor_overlays_float(&mut self, trigger: bool, notches: i32) -> bool {
        if !horizon_vr::settings_float() {
            return false;
        }
        let (w, h) = (480.0, 270.0);
        set_part(1);
        let (mx, my) = ov_menu(w, h, 0);
        let (extended, filter, options, posed) = ov().as_ref().map_or((false, false, None, None), |st| {
            let options = st.group.filter(|_| !st.create && st.overlay().is_some()).and_then(Group::background);
            let posed = st.overlay().filter(|_| !st.create && st.demo && st.group == Some(Group::Pose));
            (st.create && st.t_filter, !st.create && st.filter, options, posed)
        });
        // `OptionsScreenPose.tick` and `removed`: the demo shows with the pose editor.
        horizon_vr::show_demo(posed);
        // `updateCursorEdges`, and the filter list's `setCursorBoundsOffset..`.
        let menu = [mx, my, 266 + if extended { 100 } else { 0 }, 256];
        let reach = if filter { [0, 0, menu[2] + mx, menu[3] + my] } else { menu };
        let floats = |b: [i32; 4]| b.map(|v| v as f32);
        set_part(2);
        let under = options.map(|bg| {
            let (x, y) = ov_options_at(w, h, bg);
            floats([x, y, bg.1, bg.2])
        });
        set_part(0);
        if !horizon_vr::settings_frame([Some(floats(reach)), under], floats(menu)) {
            self.close_visor_overlays();
            return false;
        }
        static HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let was = HELD.swap(trigger, std::sync::atomic::Ordering::Relaxed);
        let c = horizon_vr::cursor_hand();
        let on = match horizon_vr::cursor_focus(c) {
            Some((horizon_vr::Focus::Settings(k), _)) => horizon_vr::settings_hit(c).filter(|h| h.0 == k),
            _ => None,
        };
        // `onMouseReleased` (or the cursor leaving): what was held is let go.
        if was && !trigger {
            horizon_vr::carry_settings(None);
            self.visor_overlays_release();
        }
        if horizon_vr::settings_carried().is_some() {
            return true;
        }
        let Some((k, [x, y], _)) = on else { return false };
        let pointer = std::mem::replace(&mut self.cursor, (x, y));
        set_part(k as u8 + 1);
        if trigger && !was {
            self.visor_overlays_click();
        } else if trigger {
            self.visor_overlays_drag();
        }
        if notches != 0 {
            self.visor_overlays_scroll(notches as f32);
        }
        set_part(0);
        self.cursor = pointer;
        true
    }

    /// The floating settings' two screens; `hud` is this frame's, for the region editor's picture.
    pub(crate) fn draw_visor_floats(&self, hud: &mut HudBatch) {
        if !horizon_vr::settings_float() {
            return;
        }
        let c = horizon_vr::cursor_hand();
        let on = match horizon_vr::cursor_focus(c) {
            Some((horizon_vr::Focus::Settings(_), _)) => horizon_vr::settings_hit(c),
            _ => None,
        };
        let region = hud_previewed(self.screen);
        let end = if region {
            if hud.blur_at == 0 { hud.vertices.len() as u32 } else { hud.blur_at }
        } else {
            0
        };
        for (k, canvas) in [horizon_vr::SETTINGS_CANVAS, horizon_vr::OPTIONS_CANVAS].into_iter().enumerate() {
            let at = horizon_vr::settings_places()[k];
            let mut batch = HudBatch::scratch(horizon_vr::WHEEL_PX);
            let copy = if k == 1 { end } else { 0 };
            if copy > 0 {
                // `hud_picture` draws from its own batch: the HUD goes in first, then out of sight.
                batch.pictures = hud.pictures.clone();
                batch.vertices.extend_from_slice(&hud.vertices[..copy as usize]);
                batch.blends = hud.blends.iter().filter(|(r, _)| r.end <= copy).cloned().collect();
                (batch.blur_at, batch.glint_alpha, batch.glint_colour) = (copy, hud.glint_alpha, hud.glint_colour);
            }
            set_part(k as u8 + 1);
            let list = ov().as_ref().map(|st| ov_widgets(batch.width, batch.height, st)).unwrap_or_default();
            set_part(0);
            let drag = ov().as_ref().and_then(|st| match st.drag {
                Some(OvDrag::Anchor(pos)) => list.iter().position(|w| w.on == Use::Ov(OvUse::Anchor(pos))),
                _ => None,
            });
            let cursor = on.filter(|h| h.0 == k).map_or((-1.0e4, -1.0e4), |h| (h.1[0], h.1[1]));
            draw_list(&mut batch, &self.gui.atlas, cursor, &list, drag);
            for v in &mut batch.vertices[..copy as usize] {
                v.pos = [0.0; 2];
            }
            super::vr_hotbar::show_canvas(canvas, at.map(|at| (batch, at)));
        }
        // Over a world the panel shows the menu alone: the HUD was drawn for the picture.
        if region && horizon_vr::gui_open() && horizon_vr::panel_clear_wanted() {
            let chat = super::vr_render::visor_chat_drawn();
            for (i, v) in hud.vertices[..end as usize].iter_mut().enumerate() {
                if !chat.contains(&(i as u32)) {
                    v.pos = [0.0; 2];
                }
            }
        }
    }

    /// `SetupIconWidgetSet.tryLoadPreIcon`: a `.png` that some resource pack (or Visor) has.
    fn ov_icon_loads(&self, path: &str) -> bool {
        let (namespace, file) = path.split_once(':').unwrap_or(("minecraft", path));
        path.ends_with(".png")
            && ([VISOR_ICON_PATH, MISSING_ICON_PATH].contains(&path)
                || self.pack.source.read(&format!("assets/{namespace}/{file}")).is_ok())
    }

    fn draw_visor_overlays(&mut self, batch: &mut HudBatch) {
        let list = match ov().as_ref() {
            Some(st) => ov_widgets(batch.width, batch.height, st),
            None => return,
        };
        let drag = ov().as_ref().and_then(|st| match st.drag {
            Some(OvDrag::Anchor(pos)) => list.iter().position(|w| w.on == Use::Ov(OvUse::Anchor(pos))),
            _ => None,
        });
        draw_list(batch, &self.gui.atlas, self.cursor, &list, drag);
    }

    fn visor_overlays_widgets(&self) -> Vec<Widget> {
        let (w, h) = self.gui_size();
        ov().as_ref().map(|st| ov_widgets(w, h, st)).unwrap_or_default()
    }

    fn visor_overlays_click(&mut self) {
        let list = self.visor_overlays_widgets();
        let cursor = self.cursor;
        let hit = list.iter().find(|w| w.active && w.on != Use::None && over(cursor, w)).cloned();
        let Some(w) = hit else {
            if let Some(st) = ov().as_mut() {
                (st.focus, st.edit) = (None, None);
            }
            return;
        };
        let Use::Ov(on) = w.on.clone() else { return };
        self.audio.play_button_click();
        if !matches!(on, OvUse::Focus(_))
            && let Some(st) = ov().as_mut()
        {
            (st.focus, st.edit) = (None, None);
        }
        match on {
            OvUse::Anchor(pos) => {
                if let Some(st) = ov().as_mut() {
                    st.drag = Some(OvDrag::Anchor(pos));
                }
                self.visor_overlays_slide(&w, pos);
            }
            OvUse::Arrow { row, right } => {
                let mut g = ov();
                if let Some(st) = g.as_mut()
                    && let Some(o) = st.overlay()
                {
                    st.drag = Some(OvDrag::Arrow { row, right, start_x: cursor.0, start: st.editor_value(o, row) });
                }
            }
            OvUse::BtnSlider(k) => {
                if let Some(st) = ov().as_mut() {
                    st.drag = Some(OvDrag::BtnSlider(k));
                }
                self.visor_overlays_btn_drag(OvDrag::BtnSlider(k));
            }
            OvUse::BtnArea | OvUse::BtnHue => {
                let d = if on == OvUse::BtnArea { OvDrag::BtnArea } else { OvDrag::BtnHue };
                if let Some(st) = ov().as_mut() {
                    st.drag = Some(d);
                }
                self.visor_overlays_btn_drag(d);
            }
            OvUse::RegionArrow { row, right } => {
                let mut g = ov();
                if let Some(st) = g.as_mut()
                    && let Some(o) = st.overlay()
                {
                    let start = region_now(o, screen())[row as usize % 4];
                    st.drag = Some(OvDrag::RegionArrow { row, right, start_x: cursor.0, start });
                }
            }
            // `onMouseClicked` in the preview: a handle under the pointer is held.
            OvUse::RegionPreview => {
                let mut g = ov();
                if let Some(st) = g.as_mut()
                    && let Some(o) = st.overlay()
                    && let Some(bg) = Group::Region.background()
                {
                    let (w, h) = self.gui_size();
                    let at = ov_options_at(w, h, bg);
                    let region = region_now(o, screen());
                    let rect = region_rect(region, region_preview(at, screen()));
                    if let Some(handle) = handle_at((cursor.0 as i32, cursor.1 as i32), rect) {
                        st.drag = Some(OvDrag::Handle { handle, start: cursor, region });
                    }
                }
            }
            on => self.visor_overlays_use(on),
        }
    }

    /// A held button screen slider, colour area or hue strip follows the pointer.
    fn visor_overlays_btn_drag(&mut self, d: OvDrag) {
        use overlays::ButtonAction;
        let on = match d {
            OvDrag::BtnSlider(k) => OvUse::BtnSlider(k),
            OvDrag::BtnArea => OvUse::BtnArea,
            _ => OvUse::BtnHue,
        };
        let list = self.visor_overlays_widgets();
        let Some(w) = list.iter().find(|w| w.on == Use::Ov(on.clone())).cloned() else { return };
        let Some(o) = ov().as_ref().and_then(Ov::overlay) else { return };
        let c = self.cursor;
        match d {
            OvDrag::BtnSlider(k) => {
                let n = if k == 0 { 4 } else { 2 };
                let i = ((slide_t(&w, c.0, n, 6) * (n - 1) as f32).round() as usize).min(n - 1);
                overlays::change_button(o, |b| {
                    if k == 0 {
                        b.action = [ButtonAction::Key, ButtonAction::Command, ButtonAction::OverlayVisibility, ButtonAction::VrAction][i];
                    } else {
                        b.texture_mode = i == 1;
                    }
                });
            }
            OvDrag::BtnArea => {
                if w.w > 1 && w.h > 1 {
                    let s = ((c.0 - w.x as f32) / (w.w - 1) as f32).clamp(0.0, 1.0);
                    let v = (1.0 - (c.1 - w.y as f32) / (w.h - 1) as f32).clamp(0.0, 1.0);
                    self.visor_overlays_btn_hsv(|hsv| (hsv[1], hsv[2]) = (s, v));
                }
            }
            _ => {
                if w.h > 1 {
                    let t = ((c.1 - w.y as f32) / (w.h - 1) as f32).clamp(0.0, 1.0);
                    self.visor_overlays_btn_hsv(|hsv| hsv[0] = t);
                }
            }
        }
    }

    /// `ColorPickerWidgetSet.onStateChanged`: the picker's colour to the target
    /// (`applyTargetColor`); a see-through hover is no hover colour.
    fn visor_overlays_btn_hsv(&mut self, f: impl FnOnce(&mut [f32; 3])) {
        let mut g = ov();
        let Some(st) = g.as_mut() else { return };
        let Some(o) = st.overlay() else { return };
        f(&mut st.btn_hsv);
        let c = hsv_argb(st.btn_hsv[0], st.btn_hsv[1], st.btn_hsv[2], 255);
        let rgb = [(c >> 16) as u8, (c >> 8) as u8, c as u8];
        let (target, clear) = (st.btn_target, st.btn_clear);
        drop(g);
        overlays::change_button(o, |b| match target {
            1 => b.text_color = rgb,
            2 => b.hover_color = (!clear).then_some(rgb),
            _ => (b.color, b.transparent) = (rgb, clear),
        });
    }

    fn visor_overlays_slide(&mut self, w: &Widget, pos: bool) {
        let n = overlays::PoseAnchor::ALL.len();
        let t = slide_t(w, self.cursor.0, n, 6);
        let a = overlays::PoseAnchor::ALL[((t * (n - 1) as f32).round() as usize).min(n - 1)];
        let Some(o) = ov().as_ref().and_then(Ov::overlay) else { return };
        overlays::change(o, |x| if pos { x.pose.position_anchor = a } else { x.pose.rotation_anchor = a });
    }

    /// The pointer moved with a button held: an anchor slider or a value arrow follows it.
    fn visor_overlays_drag(&mut self) {
        let Some(drag) = ov().as_ref().and_then(|st| st.drag) else { return };
        match drag {
            OvDrag::BtnSlider(_) | OvDrag::BtnArea | OvDrag::BtnHue => self.visor_overlays_btn_drag(drag),
            OvDrag::Anchor(pos) => {
                let list = self.visor_overlays_widgets();
                if let Some(w) = list.iter().find(|w| w.on == Use::Ov(OvUse::Anchor(pos))).cloned() {
                    self.visor_overlays_slide(&w, pos);
                }
            }
            // `ValueDragWidget.onDrag`: 0.002 a pixel, only its own way.
            OvDrag::Arrow { row, right, start_x, start } => {
                let v = start + (self.cursor.0 - start_x) * 0.002;
                let v = if right { v.max(start) } else { v.min(start) };
                self.visor_overlays_set_value(row, v);
            }
            OvDrag::RegionArrow { row, right, start_x, start } => {
                let v = start + (self.cursor.0 - start_x) as i32;
                let v = if right { v.max(start) } else { v.min(start) };
                self.visor_overlays_set_region(row, v);
            }
            OvDrag::Handle { handle, start, region } => {
                let Some(o) = ov().as_ref().and_then(Ov::overlay) else { return };
                let (w, h) = self.gui_size();
                let Some(bg) = Group::Region.background() else { return };
                let scale = region_preview(ov_options_at(w, h, bg), screen()).4.max(0.00001);
                let dx = (f64::from(self.cursor.0 - start.0) / scale).round() as i32;
                let dy = (f64::from(self.cursor.1 - start.1) / scale).round() as i32;
                set_region(o, dragged(handle, region, (dx, dy), screen()));
            }
        }
    }

    fn visor_overlays_release(&mut self) {
        if let Some(st) = ov().as_mut() {
            st.drag = None;
        }
    }

    /// `ValueEditorFloat.setValue`'s responder: offset, a local rotation by the change, scale.
    fn visor_overlays_set_value(&mut self, row: u8, v: f32) {
        if !v.is_finite() {
            return;
        }
        let mut g = ov();
        let Some(st) = g.as_mut() else { return };
        let Some(o) = st.overlay() else { return };
        match st.editor {
            0 => overlays::change(o, |x| match row {
                0 => x.pose.offset.x = v,
                1 => x.pose.offset.y = v,
                _ => x.pose.offset.z = v,
            }),
            1 => {
                let r = row as usize % 3;
                let delta = v - st.rot_shown[r];
                st.rot_shown[r] = v;
                if delta != 0.0 {
                    let q = match r {
                        0 => glam::Quat::from_rotation_x(delta),
                        1 => glam::Quat::from_rotation_y(delta),
                        _ => glam::Quat::from_rotation_z(delta),
                    };
                    overlays::change(o, |x| x.pose.rotation = (x.pose.rotation * q).normalize());
                }
            }
            _ => overlays::change(o, |x| x.pose.scale = v),
        }
    }

    /// A region editor's responder: x and y keep the size inside the screen; width and height at
    /// least 1.
    fn visor_overlays_set_region(&mut self, row: u8, v: i32) {
        let Some(o) = ov().as_ref().and_then(Ov::overlay) else { return };
        let (sw, sh) = screen();
        let mut r = region_now(o, (sw, sh));
        match row {
            0 => r[0] = v.clamp(0, sw),
            1 => r[1] = v.clamp(0, sh),
            2 => r[2] = v.clamp(0, sw),
            _ => r[3] = v.clamp(0, sh),
        }
        set_region(o, r);
    }

    fn visor_overlays_scroll(&mut self, delta: f32) {
        let (w, h) = self.gui_size();
        let (mx, my) = ov_menu(w, h, ov().as_ref().map_or(0, Ov::options_width));
        let c = self.cursor;
        let inside = |x: i32, y: i32, ww: i32, hh: i32| ui::hovered(c, x as f32, y as f32, ww as f32, hh as f32);
        let mut g = ov();
        let Some(st) = g.as_mut() else { return };
        let (main, options) = (part() != 2, part() != 1);
        let step = |s: &mut f32, rows: usize, item: i32, h: i32| {
            let max = (rows as i32 * item - (h - 4)).max(0) as f32;
            *s = (*s - delta * item as f32 / 2.0).clamp(0.0, max);
        };
        if main && !st.create && inside(mx + 6, my + 54, 111, 191) {
            let n = st.listed().len();
            step(&mut st.scroll, n, 21, 191);
        } else if main
            && !st.create
            && let Some(o) = st.overlay()
            && inside(mx + 127, my + 145, 93, 58)
        {
            step(&mut st.groups_scroll, groups(o).len(), LIST_ITEM, 58);
        } else if main && st.create && inside(mx + 125, my + 68, 96, 154) {
            step(&mut st.t_scroll, TEMPLATES.len(), LIST_ITEM, 154);
        } else if options
            && st.group == Some(Group::Button)
            && matches!(st.btn_page, BtnPage::Overlays | BtnPage::VrActionSets | BtnPage::VrActions)
            && let Some(o) = st.overlay()
            && let Some(b) = overlays::button(o)
            && let Some(bg) = Group::Button.background()
        {
            let (bx, by) = ov_options_at(w, h, bg);
            let n = match st.btn_page {
                BtnPage::Overlays => btn_overlay_rows(o, &b).len(),
                BtnPage::VrActionSets => vr_set_rows().0.len(),
                _ => vr_action_rows(&st.btn_set).len(),
            };
            if inside(bx + 10, by + 28, 155, 190) {
                step(&mut st.btn_scroll, n, LIST_ITEM, 190);
            }
        }
    }

    fn visor_overlays_use(&mut self, on: OvUse) {
        if on == OvUse::Close {
            self.close_visor_overlays();
            return;
        }
        if on == OvUse::Drag {
            horizon_vr::carry_settings(Some(horizon_vr::cursor_hand()));
            return;
        }
        let mut g = ov();
        let Some(st) = g.as_mut() else { return };
        let o = st.overlay();
        match on {
            OvUse::Drag => {}
            // `SettingsTab.changeTab` then `init`: every widget set built anew.
            OvUse::Tab => {
                let create = !st.create;
                *st = Ov::new();
                st.create = create;
            }
            OvUse::FilterToggle => st.filter = !st.filter,
            OvUse::FilterTab(addons) => st.filter_addons = addons,
            OvUse::FilterAll => {
                if st.filter_addons {
                    st.core = !st.core;
                } else {
                    let every = st.main.iter().all(|&m| m);
                    st.main = [!every; 4];
                }
                st.scroll = 0.0;
            }
            OvUse::MainFilter(i) => {
                st.main[i] = !st.main[i];
                st.scroll = 0.0;
            }
            OvUse::CoreFilter => {
                st.core = !st.core;
                st.scroll = 0.0;
            }
            // `createOverlaySetup`: the options menu shuts; this overlay's state is the saved one.
            OvUse::Pick(x) => {
                if st.selected != Some(x) {
                    horizon_vr::show_demo(None);
                    st.selected = Some(x);
                    st.group = None;
                    (st.groups_scroll, st.desc_scroll) = (0.0, 0.0);
                    st.confirm_remove = false;
                    st.saved = Some(snap(x));
                }
            }
            // `setSupportDeselection`: the selected one again closes the menu.
            OvUse::BtnVisible => {
                if let Some(o) = o {
                    overlays::change_button(o, |b| b.world_only = !b.world_only);
                }
            }
            // `openColorPage`: the picker starts at the target's colour.
            OvUse::BtnColor(t) => {
                if let Some(b) = o.and_then(overlays::button) {
                    let c = btn_color_of(&b, t);
                    st.btn_hsv = rgb_hsv([(c >> 16) as u8, (c >> 8) as u8, c as u8]);
                    st.btn_clear = t != 1 && c >> 24 == 0;
                    (st.btn_target, st.btn_page) = (t, BtnPage::Color);
                }
            }
            OvUse::BtnConfigure => {
                let vr = o.and_then(overlays::button).is_some_and(|b| b.action == overlays::ButtonAction::VrAction);
                (st.btn_page, st.btn_scroll) = (if vr { BtnPage::VrActionSets } else { BtnPage::Overlays }, 0.0);
            }
            // `backButton`: the actions page back to the sets.
            OvUse::BtnBack => {
                let to = if st.btn_page == BtnPage::VrActions { BtnPage::VrActionSets } else { BtnPage::Main };
                (st.btn_page, st.btn_scroll) = (to, 0.0);
            }
            OvUse::BtnVrSet(id) => (st.btn_set, st.btn_page, st.btn_scroll) = (id, BtnPage::VrActions, 0.0),
            OvUse::BtnVrAction(id) => {
                if let Some(o) = o {
                    let set = st.btn_set.clone();
                    overlays::change_button(o, |b| (b.vr_action_set, b.vr_action) = (set, id));
                }
                (st.btn_page, st.btn_scroll) = (BtnPage::Main, 0.0);
            }
            // `cycleOverlayState`: none, toggle, show, hide, none.
            OvUse::BtnOverlay(id) => {
                if let Some(o) = o {
                    use overlays::VisibilityAction as V;
                    overlays::change_button(o, |b| {
                        let at = b.overlay_actions.iter().position(|(i, _)| *i == id);
                        match at.map(|i| b.overlay_actions[i].1) {
                            None => b.overlay_actions.push((id, V::Toggle)),
                            Some(V::Toggle) => b.overlay_actions[at.unwrap_or(0)].1 = V::Show,
                            Some(V::Show) => b.overlay_actions[at.unwrap_or(0)].1 = V::Hide,
                            Some(V::Hide) => {
                                b.overlay_actions.remove(at.unwrap_or(0));
                            }
                        }
                    });
                }
            }
            OvUse::BtnTransparent => {
                st.btn_clear = !st.btn_clear;
                drop(g);
                self.visor_overlays_btn_hsv(|_| {});
                return;
            }
            OvUse::PickGroup(x) => {
                horizon_vr::show_demo(None);
                st.group = if st.group == Some(x) { None } else { Some(x) };
                (st.btn_page, st.btn_scroll) = (BtnPage::Main, 0.0);
                st.editor = 0;
                st.rot_shown = [0.0; 3];
                st.demo = true;
                horizon_vr::set_demo_emulating(true);
            }
            OvUse::Copy => {
                if let (Some(o), Some(gr)) = (o, st.group) {
                    st.copied = Some((gr, snap(o)));
                }
            }
            OvUse::Paste => {
                if let (Some(o), Some(gr), Some((cg, from))) = (o, st.group, st.copied.clone())
                    && cg == gr
                {
                    put(o, gr, &from);
                    st.copied = None;
                }
            }
            // `reloadOptions`: back to what was last saved.
            OvUse::Load => {
                if let (Some(o), Some(saved)) = (o, st.saved.clone()) {
                    for gr in groups(o) {
                        put(o, gr, &saved);
                    }
                    st.rot_shown = [0.0; 3];
                }
            }
            OvUse::LoadDefaults => {
                if let Some(o) = o {
                    let d = default_snap(o);
                    match st.group {
                        Some(gr) => put(o, gr, &d),
                        None => groups(o).into_iter().for_each(|gr| put(o, gr, &d)),
                    }
                    st.rot_shown = [0.0; 3];
                }
            }
            OvUse::Save => {
                if let Some(o) = o {
                    st.saved = Some(snap(o));
                }
            }
            OvUse::Remove => st.confirm_remove = true,
            OvUse::RemoveCancel => st.confirm_remove = false,
            // `removeOverlay`: then `initWidgets` (the list keeps its filters, nothing selected).
            OvUse::RemoveConfirm => {
                if let Some(o) = o {
                    horizon_vr::show_demo(None);
                    overlays::remove_piece(o);
                }
                st.confirm_remove = false;
                st.selected = None;
                st.group = None;
                st.saved = None;
                st.copied = None;
            }
            OvUse::Focus(f) => {
                if st.focus != Some(f) {
                    let text = st.value(f);
                    let mut b = ui::EditBox::new(0.0, 0.0, 0.0, 0.0);
                    b.bordered = false;
                    b.max_length = match f {
                        OvField::Icon | OvField::IdIcon => 80,
                        OvField::Desc | OvField::IdDesc => 400,
                        OvField::Value(_) => 16,
                        OvField::Region(_) => 6,
                        OvField::Btn(0 | 1) => 6,
                        OvField::Btn(2) => 64,
                        OvField::Btn(3) => 32,
                        OvField::Btn(7) => 7,
                        OvField::Btn(_) => 256,
                        _ => 64,
                    };
                    b.multiline = matches!(f, OvField::Desc | OvField::IdDesc);
                    b.insert_text(&text);
                    b.move_cursor_to_end(false);
                    (st.focus, st.edit) = (Some(f), Some(b));
                }
            }
            OvUse::Template(t) => st.template = Some(t),
            OvUse::TemplateFilterToggle => st.t_filter = !st.t_filter,
            OvUse::TemplateFilterAll | OvUse::TemplateCore => st.t_core = !st.t_core,
            // `create`: registered, named, then shown selected on the Overlays tab.
            OvUse::Create => {
                if let Some(template) = st.template
                    && create_missing(st).is_none()
                {
                    let name = st.name.clone();
                    let id = super::visor_presets::generate_id(&name, Some(template), overlays::id_taken);
                    if let Some(made) = overlays::add_piece(&id, &name, template) {
                        let desc = if st.desc.trim().is_empty() { "No description".to_string() } else { st.desc.clone() };
                        let icon = if self.ov_icon_loads(&st.icon) { st.icon.clone() } else { MISSING_ICON_PATH.to_string() };
                        overlays::change_identity(made, |n, d, i| (*n, *d, *i) = (name.clone(), desc, icon));
                        // `setOverlaysTab`: Has options ticked, every addon, it selected and in view.
                        *st = Ov::new();
                        st.selected = Some(made);
                        st.saved = Some(snap(made));
                        let listed = st.listed();
                        if let Some(i) = listed.iter().position(|&x| x == made) {
                            let max = (listed.len() as i32 * 21 - 187).max(0) as f32;
                            st.scroll = (i as f32 * 21.0).min(max);
                        }
                    }
                }
            }
            OvUse::Visible => {
                if let Some(o) = o {
                    overlays::change(o, |x| x.visible = !x.visible);
                }
            }
            OvUse::MiscCycle => {
                if let Some(o) = o {
                    overlays::change(o, |x| {
                        x.update_options = Some(match x.update_options.unwrap_or("OFF") {
                            "OFF" => "TICK",
                            "TICK" => "FRAME",
                            _ => "OFF",
                        });
                    });
                }
            }
            OvUse::HudLayer => {
                if let Some(o) = o {
                    overlays::change(o, |x| x.hud_layer = Some(!x.hud_layer.unwrap_or(true)));
                }
            }
            OvUse::Demo => {
                st.demo = !st.demo;
                if !st.demo {
                    horizon_vr::set_demo_emulating(false);
                    horizon_vr::show_demo(None);
                }
            }
            OvUse::Emulate => horizon_vr::set_demo_emulating(!horizon_vr::demo_emulating()),
            OvUse::Aim => {
                if let Some(o) = o {
                    overlays::change(o, |x| x.pose.aimed = !x.pose.aimed);
                }
            }
            OvUse::ApplyOffset => {
                if st.demo && !horizon_vr::demo_emulating() {
                    horizon_vr::demo_apply();
                }
            }
            OvUse::Teleport => {
                if !horizon_vr::demo_emulating() {
                    horizon_vr::demo_to_view();
                }
            }
            OvUse::HandDrag => {
                if let Some(o) = o
                    && st.demo
                {
                    match horizon_vr::overlay_carried() {
                        Some(_) => horizon_vr::stop_carry(),
                        None => horizon_vr::start_carry(o),
                    }
                }
            }
            OvUse::Editor(e) => st.editor = e,
            OvUse::Close
            | OvUse::Anchor(_)
            | OvUse::Arrow { .. }
            | OvUse::RegionArrow { .. }
            | OvUse::RegionPreview
            | OvUse::BtnSlider(_)
            | OvUse::BtnArea
            | OvUse::BtnHue => {}
        }
    }

    /// Writes the focused box's text back to its field and runs its responder.
    fn visor_overlays_sync(&mut self) {
        let mut g = ov();
        let Some(st) = g.as_mut() else { return };
        let (Some(f), Some(b)) = (st.focus, st.edit.as_ref()) else { return };
        let v = b.value.clone();
        let o = st.overlay();
        match f {
            OvField::Search => {
                st.search = v;
                st.scroll = 0.0;
            }
            OvField::FilterSearch => st.filter_search = v,
            OvField::Name => st.name = v,
            OvField::Desc => st.desc = v,
            OvField::Icon => st.icon = v,
            OvField::TemplateSearch => {
                st.t_search = v;
                st.t_scroll = 0.0;
            }
            OvField::TemplateFilterSearch => st.t_filter_search = v,
            OvField::IdName | OvField::IdDesc | OvField::IdIcon => {
                if let Some(o) = o {
                    overlays::change_identity(o, |n, d, i| match f {
                        OvField::IdName => *n = v,
                        OvField::IdDesc => *d = v,
                        // `SetupIconWidgetSet`: only a loadable `.png` path is kept.
                        _ if self.ov_icon_loads(&v) => *i = v,
                        _ => {}
                    });
                }
            }
            OvField::Value(row) => {
                if let Ok(x) = v.parse::<f32>() {
                    drop(g);
                    self.visor_overlays_set_value(row, x);
                }
            }
            OvField::Region(row) => {
                if let Ok(x) = v.parse::<i32>() {
                    drop(g);
                    self.visor_overlays_set_region(row, x);
                }
            }
            // `onHexTyped`: 3 or 6 hex digits after an optional '#'.
            OvField::Btn(7) => {
                let hex = v.trim().trim_start_matches('#');
                let full: String = if hex.len() == 3 { hex.chars().flat_map(|c| [c, c]).collect() } else { hex.to_string() };
                if full.len() == 6
                    && let Ok(n) = u32::from_str_radix(&full, 16)
                {
                    let hsv = rgb_hsv([(n >> 16) as u8, (n >> 8) as u8, n as u8]);
                    drop(g);
                    self.visor_overlays_btn_hsv(|x| *x = hsv);
                }
            }
            OvField::Btn(k) => {
                if let Some(o) = o {
                    let n = v.parse::<i32>().ok();
                    overlays::change_button(o, |b| match k {
                        0 => b.width = n.map_or(b.width, |n| n.clamp(10, overlays::BUTTON_PX)),
                        1 => b.height = n.map_or(b.height, |n| n.clamp(10, overlays::BUTTON_PX)),
                        2 => b.text = v,
                        3 => b.key = v,
                        4 => b.command = v,
                        5 => b.texture = v,
                        _ => b.hover_texture = v,
                    });
                }
            }
        }
    }

    fn with_ov_box<R>(f: impl FnOnce(&mut ui::EditBox) -> R) -> Option<R> {
        let mut g = ov();
        let b = g.as_mut()?.edit.as_mut()?;
        Some(f(b))
    }
}
