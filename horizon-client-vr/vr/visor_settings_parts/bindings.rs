//! Visor's controls pages: `VRSettingsActionSets`, `VRSettingsActions`, `VRSettingsActionBinding`,
//! `VRSettingsConfirmCrossBinding`, `VRSettingsCreateCustomAction` and
//! `VRSettingsSelectKeyMapping`, over `horizon_vr::visor_input`'s action sets.

use super::{
    ADD_BUTTON, CHECKBOX, CHECKBOX_HOVERED, CHECKBOX_HOVERED_SELECTED, CHECKBOX_SELECTED, GRAY, HINT, ID_TEXT_COLOR, INACTIVE_COLOR, Kind,
    LIGHT_GRAY_2, LIST_BAR, LIST_ITEM, LIST_PAD_LEFT, LIST_PAD_TOP, OV_TEXT, Scale, Set, Use, WHITE, Widget, list_bar, list_rows_in, over, text_at, vs,
};
use horizon_client::hud::{HudAtlas, HudBatch};
use horizon_client::hud_layout::abgr;
use horizon_client::{lang, ui};
use std::sync::Mutex;
use horizon_vr::visor_input::{self as vi, Binding, Modifier};
use std::time::{Duration, Instant};

/// `VRSettingsScreen`'s `general.png` regions.
const KEY_MODIFIER_ON: [f32; 4] = [0.0, 0.0, 50.0, 49.0];
const KEY_MODIFIER_OFF: [f32; 4] = [52.0, 0.0, 50.0, 49.0];
const REMOVE_CUSTOM_ACTION: [f32; 4] = [156.0, 52.0, 50.0, 55.0];
const SWITCH_LEFT: [f32; 4] = [235.0, 65.0, 25.0, 12.0];
const SWITCH_RIGHT: [f32; 4] = [235.0, 52.0, 25.0, 12.0];
const CHECK_OFF: [f32; 4] = [262.0, 52.0, 12.0, 12.0];
const CHECK_ON: [f32; 4] = [262.0, 65.0, 12.0, 12.0];
/// `AtumColor.YELLOW`, `DARK_GRAY`, `RED`.
const YELLOW: u32 = 0xFFFF_FF00;
const DARK_GRAY: u32 = 0xFF3F_3F3F;
const RED: u32 = 0xFFFF_0000;
/// The binding list's first empty entry (`ID_EMPTY + "_1"`): two, so the hands keep their columns.
const EMPTY_1: &str = "null_1";
/// `VRActionEntry.NAME_COLOR`, `SEPARATOR_TEXTURE`.
const NAME_COLOR: u32 = 0xFFB4_B4B4;
const SEPARATOR: u32 = 0xFF74_7474;
/// `VRSettingsConfirmCrossBinding`'s colours.
const HEADER_COLOR: u32 = 0xFFEB_EBE6;
const COUNTER_COLOR: u32 = 0xFF82_827D;
const ACTION_COLOR: u32 = 0xFFFF_C850;
const SUMMARY_COLOR: u32 = 0xFFAF_AFAA;
const BUTTON_TEXT_COLOR: u32 = 0xFFBE_BEB9;
/// `VRSettingsActions`: `WidgetSetList` entries 20 high (GUI pixels), 2 apart.
const ENTRY_H: i32 = 20;
const ENTRY_GAP: i32 = 2;
const NAME_MAX_LENGTH: usize = 30;

/// What a controls widget does.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum BUse {
    OpenSet(String),
    EditAction(usize),
    RemoveCustom(usize),
    Profile,
    KeyMods,
    Hand,
    Apply,
    Add,
    PickId(String),
    Capture,
    Touch,
    Force,
    ModSlider,
    Confirm,
    CrossCheck(usize),
    CrossAll,
    CrossApply,
    CrossSkip,
    CrossCancel,
    McType(bool),
    PickKeyButton,
    Create,
    PickKey(String),
    Focus(u8),
}

/// `CommonChange`: an action's changed profiles, and the other sets that have it.
struct Change {
    action: String,
    name_key: String,
    profiles: Vec<(usize, bool, bool, Binding)>,
    dests: Vec<(String, String)>,
}

pub(super) struct Binds {
    sets_scroll: f32,
    // `VRSettingsActions`.
    set: vi::SetView,
    staged: Vec<[Binding; 7]>,
    key_mods: [bool; 7],
    active_profile: Option<usize>,
    profile: usize,
    left: bool,
    scroll: f32,
    // `VRSettingsActionBinding`.
    action: usize,
    init_id: String,
    sel_id: String,
    /// `TexturedSelectionList.selectedEntry`: the entry picked, the first or second empty one.
    sel_entry: String,
    sel_mod: Modifier,
    touch: bool,
    force: bool,
    capture: Option<Instant>,
    bind_scroll: f32,
    // `VRSettingsConfirmCrossBinding`.
    queue: Vec<Change>,
    idx: usize,
    decisions: Vec<Vec<String>>,
    checked: Vec<bool>,
    cross_scroll: f32,
    // `VRSettingsCreateCustomAction`, `VRSettingsSelectKeyMapping`.
    mc: bool,
    name: ui::EditBox,
    key: ui::EditBox,
    mc_key: Option<String>,
    suggested: Option<String>,
    search: ui::EditBox,
    key_scroll: f32,
    /// Each mapping's key now (`getTranslatedKeyMessage`).
    key_names: Vec<(&'static str, String)>,
    pub(super) focus: u8,
}

pub(super) static BINDS: Mutex<Option<Binds>> = Mutex::new(None);

fn edit(max: usize) -> ui::EditBox {
    let mut b = ui::EditBox::new(0.0, 0.0, 0.0, 0.0);
    b.bordered = false;
    b.max_length = max;
    b
}

pub(super) fn binds() -> std::sync::MutexGuard<'static, Option<Binds>> {
    BINDS.lock().unwrap_or_else(|e| e.into_inner())
}

fn empty_view() -> vi::SetView {
    vi::SetView { id: String::new(), name_key: String::new(), tooltip_key: String::new(), key_mods: [false; 7], actions: Vec::new() }
}

fn new_binds() -> Binds {
    Binds {
        sets_scroll: 0.0,
        set: empty_view(),
        staged: Vec::new(),
        key_mods: [false; 7],
        active_profile: None,
        profile: 0,
        left: false,
        scroll: 0.0,
        action: 0,
        init_id: String::new(),
        sel_id: String::new(),
        sel_entry: String::new(),
        sel_mod: Modifier::Off,
        touch: false,
        force: false,
        capture: None,
        bind_scroll: 0.0,
        queue: Vec::new(),
        idx: 0,
        decisions: Vec::new(),
        checked: Vec::new(),
        cross_scroll: 0.0,
        mc: false,
        name: edit(NAME_MAX_LENGTH),
        key: edit(1),
        mc_key: None,
        suggested: None,
        search: edit(64),
        key_scroll: 0.0,
        key_names: Vec::new(),
        focus: 0,
    }
}

fn with<R>(f: impl FnOnce(&mut Binds) -> R) -> R {
    f(binds().get_or_insert_with(new_binds))
}

/// `ActionBinding.getActionDisplayName`.
fn id_name(id: &str) -> String {
    vi::display_keys(id).iter().map(|k| lang::get(k)).collect::<Vec<_>>().join(" ")
}

fn modifier_name(m: Modifier) -> String {
    lang::get(&m.lang_key())
}

/// `VRSettingsActions.resetNewBindings`, for a set's page.
pub(super) fn open_actions(set_id: &str) {
    let Some(set) = vi::set_view(set_id) else {
        return;
    };
    with(|b| {
        b.active_profile = vi::active_profile();
        b.profile = b.active_profile.unwrap_or_else(|| vi::profile_index("OCULUS_TOUCH").unwrap_or(0));
        b.left = vs::vr_settings().reverse_hands;
        b.key_mods = set.key_mods;
        b.staged = set.actions.iter().map(|a| a.bindings.clone()).collect();
        b.set = set;
        b.scroll = 0.0;
    });
}

impl Binds {
    /// `getNewBinds` on the page's profile and hand: (id, modifier) of action `i`.
    fn now(&self, i: usize) -> (&str, Modifier) {
        let b = &self.staged[i][self.profile];
        (b.id(self.left), b.modifier(self.left))
    }

    fn key_mods_on(&self) -> bool {
        self.key_mods[self.profile]
    }

    /// `VRSettingsActions.changeBinding`.
    fn change_binding(&mut self, i: usize, m: Modifier, id: &str) {
        let (p, left) = (self.profile, self.left);
        let (old_id, old_mod) = self.now(i);
        if old_id == id && old_mod == m {
            return;
        }
        self.staged[i][p].set_id(id, left);
        self.staged[i][p].set_modifier(m, left);
        if id == vi::EMPTY || id.starts_with("vec2") {
            return;
        }
        for k in 0..self.staged.len() {
            if k == i {
                continue;
            }
            let b = &mut self.staged[k][p];
            if b.id(left) == id && b.modifier(left) == m {
                b.set_id(vi::EMPTY, left);
                b.set_modifier(Modifier::Off, left);
            }
        }
    }

    /// `initWidgets`' `modified` and `canApplyChanges`, and each entry's binding text: every
    /// profile's staged change on this hand writes its action's entry, so the last one shows.
    fn entries(&self) -> (bool, bool, Vec<String>) {
        let name = |id: &str, m: Modifier| {
            if m == Modifier::Off || id == vi::EMPTY { id_name(id) } else { format!("{} + {}", modifier_name(m), id_name(id)) }
        };
        let mut modified = self.key_mods != self.set.key_mods;
        let mut can_apply = true;
        let mut out: Vec<String> = (0..self.staged.len())
            .map(|i| {
                let (id, m) = self.now(i);
                name(id, m)
            })
            .collect();
        for p in 0..7 {
            for (i, a) in self.set.actions.iter().enumerate() {
                let (new, old) = (&self.staged[i][p], &a.bindings[p]);
                if new == old {
                    continue;
                }
                modified = true;
                let (id, m, old_id) = (new.id(self.left), new.modifier(self.left), old.id(self.left));
                if id == old_id && m == old.modifier(self.left) {
                    continue;
                }
                let code = if id == vi::EMPTY && a.required {
                    can_apply = false;
                    "§c"
                } else if id == vi::EMPTY && id == old_id {
                    ""
                } else {
                    "§6"
                };
                out[i] = format!("{code}{}", name(id, m));
            }
        }
        (modified, can_apply, out)
    }

    /// `collectCommonChanges`.
    fn common_changes(&self) -> Vec<Change> {
        let others: Vec<vi::SetView> = vi::sets().into_iter().filter(|s| s.id != self.set.id).collect();
        let mut out = Vec::new();
        for (i, a) in self.set.actions.iter().enumerate() {
            if !a.common {
                continue;
            }
            let mut profiles = Vec::new();
            for p in 0..7 {
                let (new, old) = (&self.staged[i][p], &a.bindings[p]);
                let right = new.right != old.right || new.right_mod != old.right_mod;
                let left = new.left != old.left || new.left_mod != old.left_mod;
                if right || left {
                    profiles.push((p, right, left, new.clone()));
                }
            }
            if profiles.is_empty() {
                continue;
            }
            let dests: Vec<(String, String)> = others
                .iter()
                .filter(|s| s.actions.iter().any(|d| d.id == a.id && d.common))
                .map(|s| (s.id.clone(), s.name_key.clone()))
                .collect();
            if !dests.is_empty() {
                out.push(Change { action: a.id.clone(), name_key: a.name_key.clone(), profiles, dests });
            }
        }
        out
    }

    /// `commitStagedChanges`.
    fn commit(&mut self) {
        let list: Vec<(String, [Binding; 7])> =
            self.set.actions.iter().zip(&self.staged).map(|(a, b)| (a.id.clone(), b.clone())).collect();
        vi::apply(&self.set.id, &list, self.key_mods);
        if let Some(set) = vi::set_view(&self.set.id) {
            self.staged = set.actions.iter().map(|a| a.bindings.clone()).collect();
            self.key_mods = set.key_mods;
            self.set = set;
        }
    }

    /// `VRSettingsActionBinding.updateBindingsList`.
    fn available(&self) -> Vec<&'static str> {
        let a = &self.set.actions[self.action];
        a.supported(self.profile, self.key_mods_on())
            .into_iter()
            .filter(|id| (self.touch || !id.contains(".touch")) && (self.force || !id.contains(".force")))
            .collect()
    }

    /// `VRSettingsActionBinding.reinit`: a new list, from the top, on the chosen id.
    fn reinit_binding(&mut self) {
        self.bind_scroll = 0.0;
        self.sel_entry = self.sel_id.clone();
    }

    /// `isBindingOccupied`.
    fn occupied(&self, id: &str) -> bool {
        if id == vi::EMPTY || id.starts_with("vec2") {
            return false;
        }
        (0..self.staged.len()).any(|k| k != self.action && self.now(k) == (id, self.sel_mod))
    }

    /// `generateId` with the `custom` prefix.
    fn custom_id(&self) -> String {
        super::super::visor_presets::generate_prefixed_id(&self.name.value, "custom", |id| self.set.actions.iter().any(|a| a.id == id))
    }

    /// `checkCreateRequirements`.
    fn can_create(&self) -> bool {
        self.name.value.chars().count() >= 3 && if self.mc { self.mc_key.is_some() } else { !self.key.value.is_empty() }
    }
}

/// `VRSettingsSelectKeyMapping`: the mappings a key action can press (`canChangeStateForKey`), in
/// `KeyMapping.compareTo`'s order: by category, then by name.
fn key_mappings(search: &str) -> Vec<(&'static str, &'static str)> {
    use horizon_client::keybinds::{CATEGORIES, all_mappings};
    let plain = |t: &str| super::super::visor_presets::strip_accents(t).to_lowercase();
    let search = plain(search);
    let search = search.trim();
    let mut out: Vec<_> = all_mappings()
        .filter(|(name, _, cat)| super::super::native_mapping_presses::visor_can_press(name, cat))
        .map(|(name, _, cat)| (*name, *cat, lang::get(name)))
        .filter(|(_, _, label)| plain(label).contains(search))
        .collect();
    out.sort_by_cached_key(|(_, cat, label)| (CATEGORIES.iter().position(|c| c == cat), label.clone()));
    out.into_iter().map(|(name, cat, _)| (name, cat)).collect()
}

fn mk(sc: &Scale, x: f32, y: f32, w: f32, h: f32, kind: Kind, active: bool, on: Use, tooltip: Option<String>) -> Widget {
    Widget { x: sc.x(x), y: sc.y(y), w: sc.size(w), h: sc.size(h), kind, active, on, tooltip }
}

fn label(sc: &Scale, x: f32, y: f32, w: f32, h: f32, text: String, color: u32) -> Widget {
    mk(sc, x, y, w, h, Kind::Label { text, color }, false, Use::None, None)
}

fn button(sc: &Scale, rect: [f32; 4], fill: u32, text: String, color: u32, dynamic: bool, ts: f32, selected: bool, active: bool, on: BUse, tip: Option<String>) -> Widget {
    let [x, y, w, h] = rect;
    mk(sc, x, y, w, h, Kind::Button { fill, text, color, dynamic, max_scale: ts, selected }, active, Use::Bind(on), tip)
}

fn icon(sc: &Scale, rect: [f32; 4], tex: [f32; 4], lit: bool, active: bool, on: BUse, tip: Option<&str>) -> Widget {
    let [x, y, w, h] = rect;
    mk(sc, x, y, w, h, Kind::Icon { normal: tex, hovered: tex, inactive: None, lit }, active, Use::Bind(on), tip.map(lang::get))
}

/// The scrollbar's thumb for a list scrolled `scroll` of `max`.
fn thumb((x, y, w, h): (i32, i32, i32, i32), scroll: f32, max: f32, out: &mut Vec<Widget>) {
    if max <= 0.0 {
        return;
    }
    let top = y + LIST_PAD_TOP;
    let view = h - LIST_PAD_TOP * 2;
    let thumb = ((view as f32 * view as f32 / (view as f32 + max)) as i32).clamp(32.min(view - 8), (view - 8).max(1));
    let ty = top + (scroll * (view - thumb) as f32 / max) as i32;
    out.push(Widget { x: x + w - (LIST_BAR + 2), y: ty, w: LIST_BAR, h: thumb, kind: Kind::Thumb, active: false, on: Use::None, tooltip: None });
}

/// A `TexturedSelectionList` of `cols` columns (gap 4) at `rect` (scaled): (text, selected, use,
/// tooltip) entries.
fn grid_list(rect: (i32, i32, i32, i32), cols: i32, entries: Vec<(String, bool, BUse, Option<String>)>, scroll: f32, out: &mut Vec<Widget>) {
    let (x, y, w, h) = rect;
    let max = grid_max(entries.len(), cols as usize, h);
    out.extend(list_bar(rect, max, true));
    let area = w - LIST_BAR - LIST_PAD_LEFT * 2;
    let col_w = (area - (cols - 1) * 4) / cols;
    let row_h = LIST_ITEM - LIST_PAD_TOP;
    for (i, (text, selected, on, tooltip)) in entries.into_iter().enumerate() {
        let (r, c) = (i as i32 / cols, i as i32 % cols);
        let top = y + LIST_PAD_TOP - scroll as i32 + r * LIST_ITEM;
        if top + row_h < y || top > y + h {
            continue;
        }
        out.push(Widget {
            x: x + LIST_PAD_LEFT + c * (col_w + 4),
            y: top,
            w: col_w,
            h: row_h,
            kind: Kind::Entry { text, selected, clip: [x, y, x + w, y + h], fill: GRAY },
            active: true,
            on: Use::Bind(on),
            tooltip,
        });
    }
    thumb(rect, scroll, max, out);
}

fn grid_max(rows: usize, cols: usize, h: i32) -> f32 {
    ((rows.div_ceil(cols)) as i32 * LIST_ITEM - (h - 4)).max(0) as f32
}

/// `WidgetSetList.getMaxScroll`.
fn actions_max(rows: usize, h: i32) -> f32 {
    (rows as i32 * (ENTRY_H + ENTRY_GAP) - ENTRY_GAP + LIST_PAD_TOP * 2 - h).max(0) as f32
}

/// The page's widgets.
pub(super) fn widgets(sc: &Scale, set: Set, ts: f32, out: &mut Vec<Widget>) {
    let g = binds();
    let empty = new_binds();
    let b = g.as_ref().unwrap_or(&empty);
    let list = (sc.x(57.0), sc.y(43.0), sc.size(142.0), sc.size(90.0));
    match set {
        Set::ActionSets => {
            let entries = vi::sets()
                .into_iter()
                .map(|s| {
                    let tip = tooltip_text(&s.tooltip_key);
                    (lang::get(&s.name_key), false, BUse::OpenSet(s.id), tip)
                })
                .collect();
            grid_list(list, 2, entries, b.sets_scroll, out);
            out.push(label(sc, 90.0, 30.0, 74.0, 10.0, lang::get("visor.options.controls.action_sets"), WHITE));
        }
        Set::Actions => actions_page(sc, b, ts, list, out),
        Set::ActionBinding => binding_page(sc, b, ts, list, out),
        Set::CrossBinding => cross_page(sc, b, ts, out),
        Set::CreateAction => create_page(sc, b, ts, out),
        Set::SelectKey => {
            let entries = key_mappings(&b.search.value)
                .into_iter()
                .map(|(name, cat)| {
                    let tip = lang::get("visor.action.options.select_keybind.entry.tooltip")
                        .replacen("%s", &lang::get(name), 1)
                        .replacen("%s", &lang::get(&format!("key.category.minecraft.{cat}")), 1)
                        .replacen("%s", b.key_names.iter().find(|(k, _)| *k == name).map_or("", |(_, t)| t), 1);
                    (lang::get(name), false, BUse::PickKey(name.to_string()), Some(tip))
                })
                .collect();
            grid_list((sc.x(60.0), sc.y(57.0), sc.size(136.0), sc.size(74.0)), 1, entries, b.key_scroll, out);
            out.push(mk(sc, 60.0, 44.0, 136.0, 10.0, Kind::BindBox { field: 3, hint: lang::get("visor.overlay.options.overlays.find") }, true, Use::Bind(BUse::Focus(3)), None));
            out.push(label(sc, 60.0, 31.0, 136.0, 7.0, lang::get("visor.action.options.select_keybind"), WHITE));
        }
        _ => {}
    }
}

fn tooltip_text(key: &str) -> Option<String> {
    let t = lang::get(key);
    (t != key).then_some(t)
}

fn actions_page(sc: &Scale, b: &Binds, ts: f32, list: (i32, i32, i32, i32), out: &mut Vec<Widget>) {
    let (modified, can_apply, entries) = b.entries();
    // `WidgetSetList`: one column of `VRActionEntry`s.
    let (x, y, w, h) = list;
    let clip = [x, y, x + w, y + h];
    let max = actions_max(entries.len(), h);
    out.extend(list_bar(list, max, false));
    let row_w = w - LIST_BAR - LIST_PAD_LEFT * 2;
    let left = x + LIST_PAD_LEFT;
    let inner = ENTRY_H - ENTRY_GAP - 1;
    for (i, (text, a)) in entries.into_iter().zip(&b.set.actions).enumerate() {
        let top = y + LIST_PAD_TOP - b.scroll as i32 + i as i32 * (ENTRY_H + ENTRY_GAP);
        if top + ENTRY_H < y || top > y + h {
            continue;
        }
        let mut part = |x, y, w, h, kind, on: Option<BUse>| {
            let kind = Kind::Clipped(Box::new(kind), clip);
            out.push(Widget { x, y, w, h, kind, active: on.is_some(), on: on.map_or(Use::None, Use::Bind), tooltip: None });
        };
        // `onPreRender`: the separator, then the action's name.
        part(left, top + ENTRY_H - 1, row_w, 1, Kind::Fill(SEPARATOR), None);
        part(left, top, row_w / 2 - 2, inner, Kind::Label { text: lang::get(&a.name_key), color: NAME_COLOR }, None);
        let bx = left + row_w / 2 + 2;
        let bw = row_w / 2 - 2 - if a.custom { 17 } else { 0 };
        let button = Kind::Button { fill: GRAY, text, color: WHITE, dynamic: false, max_scale: ts, selected: false };
        part(bx, top, bw, inner, button, Some(BUse::EditAction(i)));
        if a.custom {
            let icon = Kind::Icon { normal: REMOVE_CUSTOM_ACTION, hovered: REMOVE_CUSTOM_ACTION, inactive: None, lit: true };
            part(bx + bw + 2, top, 15, inner, icon, Some(BUse::RemoveCustom(i)));
        }
    }
    thumb(list, b.scroll, max, out);
    let name = vi::PROFILES[b.profile].name;
    // `§a`: the controllers' own.
    let code = if b.active_profile == Some(b.profile) { 'a' } else { 'f' };
    out.push(button(sc, [119.0, 31.0, 64.0, 8.0], GRAY, format!("{}: §{code}{name}", lang::get("visor.action.options.interaction_profile")), WHITE, false, ts, false, true, BUse::Profile, None));
    out.push(icon(sc, [186.0, 29.0, 12.0, 12.0], if b.key_mods_on() { KEY_MODIFIER_ON } else { KEY_MODIFIER_OFF }, false, true, BUse::KeyMods, Some("visor.action.options.key_modifier_tooltip")));
    out.push(icon(sc, [65.0, 136.0, 21.0, 10.0], ADD_BUTTON, true, true, BUse::Add, Some("visor.action.options.add_custom_action_tooltip")));
    let apply = can_apply && modified;
    out.push(button(sc, [96.0, 136.0, 64.0, 10.0], if apply { LIGHT_GRAY_2 } else { GRAY }, lang::get("visor.button.apply_changes"), if apply { YELLOW } else { INACTIVE_COLOR }, false, ts, false, apply, BUse::Apply, None));
    out.push(icon(sc, [170.0, 136.0, 21.0, 10.0], if b.left { SWITCH_LEFT } else { SWITCH_RIGHT }, false, true, BUse::Hand, Some("visor.action.options.hand.tooltip")));
    out.push(label(sc, 58.0, 29.0, 58.0, 11.0, lang::get(&b.set.name_key), WHITE));
    out.push(label(sc, 171.0, 137.0, 9.0, 8.0, lang::get("visor.action.options.hand.left_handed"), if b.left { WHITE } else { DARK_GRAY }));
    out.push(label(sc, 181.0, 137.0, 9.0, 8.0, lang::get("visor.action.options.hand.right_handed"), if b.left { DARK_GRAY } else { WHITE }));
}

fn binding_page(sc: &Scale, b: &Binds, ts: f32, list: (i32, i32, i32, i32), out: &mut Vec<Widget>) {
    let Some(a) = b.set.actions.get(b.action) else {
        return;
    };
    let supported = a.supported(b.profile, b.key_mods_on());
    let has_touch = supported.iter().any(|id| id.contains(".touch"));
    let has_force = supported.iter().any(|id| id.contains(".force"));
    let mut entries = vec![(format!("§2{}", id_name(vi::EMPTY)), b.sel_entry == EMPTY_1, BUse::PickId(EMPTY_1.into()), None)];
    for id in b.available() {
        let code = if b.occupied(id) { '6' } else { '2' };
        entries.push((format!("§{code}{}", id_name(id)), b.sel_entry == id, BUse::PickId(id.into()), None));
    }
    grid_list(list, 2, entries, b.bind_scroll, out);
    let vr = vi::active_profile().is_some();
    let capture_text = lang::get(if b.capture.is_some() { "visor.action.options.bindings.capture_input.listening" } else { "visor.action.options.bindings.capture_input" });
    out.push(button(sc, [148.0, 31.0, 44.0, 8.0], if vr { LIGHT_GRAY_2 } else { GRAY }, capture_text, if vr { WHITE } else { INACTIVE_COLOR }, false, ts, false, vr, BUse::Capture, Some(lang::get("visor.action.options.bindings.capture_input.tooltip"))));
    out.push(icon(sc, [60.0, 135.0, 10.0, 10.0], if b.touch && has_touch { CHECK_ON } else { CHECK_OFF }, true, has_touch, BUse::Touch, Some("visor.action.options.bindings.touch_filter.tooltip")));
    out.push(icon(sc, [77.0, 135.0, 10.0, 10.0], if b.force && has_force { CHECK_ON } else { CHECK_OFF }, true, has_force, BUse::Force, Some("visor.action.options.bindings.force_filter.tooltip")));
    let mods = b.key_mods_on();
    let index = Modifier::ALL.iter().position(|m| mods && *m == b.sel_mod).unwrap_or(0);
    // With no text set the slider shows its value's own name.
    let mod_text = if mods { modifier_name(b.sel_mod) } else { Modifier::Off.name().into() };
    out.push(mk(
        sc,
        166.0,
        135.0,
        26.0,
        10.0,
        Kind::Slider { text: mod_text, color: if mods { WHITE } else { INACTIVE_COLOR }, index, entries: 3, dynamic: true },
        mods,
        Use::Bind(BUse::ModSlider),
        Some(lang::get("visor.action.options.bindings.key_modifier_tooltip")),
    ));
    // `updateConfirmColor` runs only when the list holds the id.
    let changed = b.init_id != b.sel_id && b.available().contains(&b.sel_id.as_str());
    out.push(button(sc, [94.0, 136.0, 64.0, 10.0], LIGHT_GRAY_2, lang::get("visor.button.confirm"), if changed { YELLOW } else { WHITE }, false, ts, false, true, BUse::Confirm, None));
    out.push(label(sc, 58.0, 29.0, 58.0, 11.0, lang::get(&a.name_key), WHITE));
    // Visor sizes these three with `scaledY`, its screen offset included.
    let note = |x: f32, w: f32, key: &str, on: bool| Widget {
        w: sc.y(w),
        h: sc.y(5.0),
        ..label(sc, x, 146.0, 0.0, 0.0, lang::get(&format!("visor.action.options.bindings.{key}")), if on { WHITE } else { INACTIVE_COLOR })
    };
    out.push(note(59.0, 11.0, "touch_filter", has_touch));
    out.push(note(76.0, 11.0, "force_filter", has_force));
    out.push(note(165.0, 27.0, "key_modifier", mods));
}

/// `summarizeBinding`.
fn summary(c: &Change) -> String {
    let hand = |id: &str, m: Modifier| {
        if m == Modifier::Off || id == vi::EMPTY { id_name(id) } else { format!("{}+{}", modifier_name(m), id_name(id)) }
    };
    c.profiles
        .iter()
        .map(|(p, right, left, nb)| {
            let mut s = format!("{} ", vi::PROFILES[*p].name);
            if *right {
                s += &format!("R:{}", hand(&nb.right, nb.right_mod));
            }
            if *left {
                if *right {
                    s.push(' ');
                }
                s += &format!("L:{}", hand(&nb.left, nb.left_mod));
            }
            s
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn cross_page(sc: &Scale, b: &Binds, ts: f32, out: &mut Vec<Widget>) {
    let Some(c) = b.queue.get(b.idx) else {
        return;
    };
    out.push(mk(sc, 88.0, 60.0, 80.0, 62.0, Kind::Fill(GRAY), false, Use::None, None));
    let rect = (sc.x(93.0), sc.y(77.0), sc.size(70.0), sc.size(43.0));
    out.extend(list_bar(rect, cross_max(c.dests.len(), sc), true));
    let before = out.len();
    let labels: Vec<(String, bool)> = c.dests.iter().zip(&b.checked).map(|((_, n), on)| (lang::get(n), *on)).collect();
    list_rows_in(rect, &labels, b.cross_scroll, true, &[], |i| Use::Bind(BUse::CrossCheck(i)), sc.size(11.0), GRAY, out);
    for w in &mut out[before..] {
        if let Kind::Check { fill, .. } = &mut w.kind {
            *fill = GRAY;
        }
    }
    let all = !b.checked.is_empty() && b.checked.iter().all(|c| *c);
    out.push(mk(
        sc,
        92.0,
        64.0,
        11.0,
        11.0,
        Kind::Icon { normal: if all { CHECKBOX_SELECTED } else { CHECKBOX }, hovered: if all { CHECKBOX_HOVERED_SELECTED } else { CHECKBOX_HOVERED }, inactive: None, lit: false },
        true,
        Use::Bind(BUse::CrossAll),
        None,
    ));
    out.push(button(sc, [58.0, 124.0, 44.0, 11.0], GRAY, lang::get("visor.action.options.bindings.cross.apply"), YELLOW, false, ts, false, true, BUse::CrossApply, None));
    out.push(button(sc, [106.0, 124.0, 44.0, 11.0], GRAY, lang::get("visor.action.options.bindings.cross.skip"), BUTTON_TEXT_COLOR, false, ts, false, true, BUse::CrossSkip, None));
    out.push(button(sc, [154.0, 124.0, 44.0, 11.0], GRAY, lang::get("visor.button.cancel"), BUTTON_TEXT_COLOR, false, ts, false, true, BUse::CrossCancel, None));
    out.push(label(sc, 58.0, 29.0, 142.0, 10.0, lang::get("visor.action.options.bindings.cross.title"), HEADER_COLOR));
    if b.queue.len() > 1 {
        let counter = lang::get("visor.action.options.bindings.cross.counter")
            .replacen("%s", &(b.idx + 1).to_string(), 1)
            .replacen("%s", &b.queue.len().to_string(), 1);
        out.push(label(sc, 176.0, 29.0, 22.0, 10.0, counter, COUNTER_COLOR));
    }
    out.push(label(sc, 58.0, 42.0, 142.0, 9.0, lang::get(&c.name_key), ACTION_COLOR));
    out.push(label(sc, 58.0, 53.0, 142.0, 6.0, summary(c), SUMMARY_COLOR));
    out.push(label(sc, 106.0, 64.0, 10.0, 11.0, lang::get("visor.action.options.bindings.cross.all"), WHITE));
}

fn create_page(sc: &Scale, b: &Binds, ts: f32, out: &mut Vec<Widget>) {
    const OY: f32 = 15.0;
    for (mc, x, key) in [(false, 60.0, "visor.action.options.add_custom_action.type.keyboard"), (true, 130.0, "visor.action.options.add_custom_action.type.minecraft")] {
        out.push(button(sc, [x, 29.0 + OY, 66.0, 10.0], GRAY, lang::get(key), WHITE, true, 1.0, b.mc == mc, true, BUse::McType(mc), Some(lang::get(&format!("{key}.tooltip")))));
    }
    out.push(mk(sc, 92.0, 46.0 + OY, 72.0, 10.0, Kind::BindBox { field: 1, hint: lang::get("visor.action.options.add_custom_action.type_name") }, true, Use::Bind(BUse::Focus(1)), Some(lang::get("visor.action.options.add_custom_action.type_name.tooltip"))));
    if b.mc {
        let text = b.mc_key.as_deref().map_or_else(|| lang::get("visor.action.options.add_custom_action.select_keybind"), lang::get);
        out.push(button(sc, [78.0, 67.0 + OY, 100.0, 10.0], GRAY, text, WHITE, true, 1.0, false, true, BUse::PickKeyButton, None));
    } else {
        out.push(mk(sc, 110.0, 67.0 + OY, 36.0, 10.0, Kind::BindBox { field: 2, hint: lang::get("visor.action.options.add_custom_action.type_key") }, true, Use::Bind(BUse::Focus(2)), Some(lang::get("visor.action.options.add_custom_action.type_key.tooltip"))));
    }
    let can = b.can_create();
    out.push(button(sc, [96.0, 136.0, 64.0, 10.0], if can { LIGHT_GRAY_2 } else { GRAY }, lang::get("visor.action.options.add_custom_action.create"), if can { WHITE } else { INACTIVE_COLOR }, false, ts, false, can, BUse::Create, None));
    out.push(label(sc, 60.0, 31.0, 136.0, 7.0, lang::get("visor.action.options.add_custom_action"), WHITE));
    if can {
        let text = lang::get("visor.action.options.add_custom_action.id").replacen("%s", &b.custom_id(), 1);
        out.push(mk(sc, 96.0, 58.0 + OY, 64.0, 5.0, Kind::LabelLeft { text, color: ID_TEXT_COLOR }, false, Use::None, None));
    }
}

/// `Kind::BindBox`'s drawing: the field's texture, its box or hint.
pub(super) fn draw_box(batch: &mut HudBatch, atlas: &HudAtlas, w: &Widget, field: u8, hint: &str) {
    batch.fill(atlas, w.x as f32, w.y as f32, w.w as f32, w.h as f32, abgr(GRAY));
    let mut g = binds();
    let Some(b) = g.as_mut() else {
        return;
    };
    let focused = b.focus == field;
    let red = field == 1 && {
        let n = b.name.value.chars().count();
        n > 0 && n < 3
    };
    let e = match field {
        1 => &mut b.name,
        2 => &mut b.key,
        _ => &mut b.search,
    };
    let (tx, ty) = (w.x as f32 + 4.0, w.y as f32 + ((w.h - 8) / 2) as f32);
    let start = batch.vertices.len();
    if e.value.is_empty() && !focused {
        text_at(batch, atlas, hint, tx, ty, 1.0, HINT);
    } else {
        (e.x, e.y, e.width, e.height) = (tx, ty, (w.w - 8) as f32, 8.0);
        e.focused = focused;
        e.text_color = abgr(if red { RED } else { OV_TEXT });
        e.draw(batch, atlas, None);
    }
    batch.clip_since(start, w.x as f32, w.y as f32, (w.x + w.w) as f32, (w.y + w.h) as f32);
}

/// The focused box, for typing.
pub(super) fn with_box<R>(f: impl FnOnce(&mut ui::EditBox) -> R) -> Option<R> {
    let mut g = binds();
    let b = g.as_mut()?;
    let e = match b.focus {
        1 => &mut b.name,
        2 => &mut b.key,
        3 => &mut b.search,
        _ => return None,
    };
    let r = f(e);
    // `VRSettingsSelectKeyMapping`'s search refilters from the top.
    if b.focus == 3 {
        b.key_scroll = 0.0;
    }
    Some(r)
}

pub(super) fn typing(set: Set) -> bool {
    matches!(set, Set::CreateAction | Set::SelectKey) && binds().as_ref().is_some_and(|b| b.focus != 0)
}

fn cross_max(rows: usize, sc: &Scale) -> f32 {
    (rows as i32 * sc.size(11.0) - (sc.size(43.0) - 4)).max(0) as f32
}

/// The wheel: half an entry a notch; the actions' `WidgetSetList` a whole one, only over it.
pub(super) fn scroll(set: Set, sc: &Scale, delta: f32, cursor: (f32, f32)) {
    let half = delta * LIST_ITEM as f32 / 2.0;
    let (by, max) = with(|b| match set {
        Set::ActionSets => (half, grid_max(vi::sets().len(), 2, sc.size(90.0))),
        Set::Actions => {
            let on_list = over(cursor, &mk(sc, 57.0, 43.0, 142.0, 90.0, Kind::Hotspot, true, Use::None, None));
            (if on_list { delta * (ENTRY_H + ENTRY_GAP) as f32 } else { 0.0 }, actions_max(b.set.actions.len(), sc.size(90.0)))
        }
        Set::ActionBinding => (half, grid_max(b.available().len() + 1, 2, sc.size(90.0))),
        Set::CrossBinding => (delta * sc.size(11.0) as f32 / 2.0, cross_max(b.queue.get(b.idx).map_or(0, |c| c.dests.len()), sc)),
        _ => (half, grid_max(key_mappings(&b.search.value).len(), 1, sc.size(74.0))),
    });
    scroll_by(set, -by, max);
}

/// The page's list moved by `by`, up to `max`.
pub(super) fn scroll_by(set: Set, by: f32, max: f32) {
    with(|b| {
        let at = match set {
            Set::ActionSets => &mut b.sets_scroll,
            Set::Actions => &mut b.scroll,
            Set::ActionBinding => &mut b.bind_scroll,
            Set::CrossBinding => &mut b.cross_scroll,
            Set::SelectKey => &mut b.key_scroll,
            _ => return,
        };
        *at = (*at + by).clamp(0.0, max);
    });
}

pub(super) fn set_key_names(names: Vec<(&'static str, String)>) {
    with(|b| b.key_names = names);
}

/// The key modifier slider moved to `t` (0..1).
pub(super) fn slide(t: f32) {
    with(|b| {
        let i = ((t * 2.0).round() as usize).min(2);
        if b.sel_mod != Modifier::ALL[i] {
            b.sel_mod = Modifier::ALL[i];
            b.reinit_binding();
        }
    });
}

/// `onTick`: a capture's input, 500 ms after it started, if the action can take it.
pub(super) fn tick() {
    with(|b| {
        let Some(start) = b.capture else {
            return;
        };
        let Some(id) = vi::capture_take() else {
            return;
        };
        if start.elapsed() < Duration::from_millis(500) || !b.available().contains(&id.as_str()) {
            vi::capture_start();
            return;
        }
        b.sel_id = id;
        b.capture = None;
        b.reinit_binding();
        vi::capture_done();
    });
}

/// `VRSettingsActions.loadDefaults`: this profile's default bindings, every profile's key
/// modifiers, then Apply. Returns the page to show.
pub(super) fn load_defaults() -> Set {
    with(|b| {
        let p = b.profile;
        for (i, a) in b.set.actions.iter().enumerate() {
            b.staged[i][p] = a.defaults[p].clone();
        }
        b.key_mods = vi::DEFAULT_KEY_MODS;
    });
    apply_pressed()
}

/// `applyChangesPressed`: the cross-binding question first when common actions changed.
fn apply_pressed() -> Set {
    with(|b| {
        let queue = b.common_changes();
        if queue.is_empty() {
            b.commit();
            return Set::Actions;
        }
        b.decisions = vec![Vec::new(); queue.len()];
        b.checked = vec![true; queue[0].dests.len()];
        b.queue = queue;
        b.idx = 0;
        b.cross_scroll = 0.0;
        Set::CrossBinding
    })
}

/// A widget used; returns the page to switch to.
pub(super) fn act(on: BUse) -> Option<Set> {
    match on {
        BUse::OpenSet(id) => {
            open_actions(&id);
            return Some(Set::Actions);
        }
        BUse::Apply => return Some(apply_pressed()),
        _ => {}
    }
    with(|b| {
        match on {
            BUse::EditAction(i) => {
                // `VRSettingsActionBinding`'s constructor.
                b.action = i;
                let (id, m) = b.now(i);
                let id = id.to_string();
                (b.init_id, b.sel_id, b.sel_mod) = (id.clone(), id.clone(), m);
                b.touch = id.contains(".touch");
                b.force = id.contains(".force");
                b.capture = None;
                b.reinit_binding();
                return Some(Set::ActionBinding);
            }
            BUse::RemoveCustom(i) => {
                let id = b.set.actions[i].id.clone();
                vi::remove_custom_action(&b.set.id, &id);
                b.set.actions.remove(i);
                b.staged.remove(i);
                b.scroll = 0.0;
            }
            // Each `reinit` makes the list anew, from the top.
            BUse::Profile => (b.profile, b.scroll) = (vi::next_profile(b.profile), 0.0),
            BUse::Hand => (b.left, b.scroll) = (!b.left, 0.0),
            BUse::KeyMods => {
                b.scroll = 0.0;
                // `switchKeyModifierPressed`.
                let p = b.profile;
                let flag = !b.key_mods[p];
                b.key_mods[p] = flag;
                for (a, staged) in b.set.actions.iter().zip(b.staged.iter_mut()) {
                    let supported = a.supported(p, flag);
                    let bd = &mut staged[p];
                    for lh in [true, false] {
                        if (!flag && bd.modifier(lh) != Modifier::Off) || !supported.contains(&bd.id(lh)) {
                            bd.set_modifier(Modifier::Off, lh);
                            bd.set_id(vi::EMPTY, lh);
                        }
                    }
                }
            }
            BUse::Add => {
                (b.mc, b.mc_key, b.suggested, b.focus) = (false, None, None, 0);
                b.name = edit(NAME_MAX_LENGTH);
                b.key = edit(1);
                return Some(Set::CreateAction);
            }
            BUse::PickId(id) => {
                if b.capture.is_none() {
                    b.sel_id = if id == EMPTY_1 { vi::EMPTY.into() } else { id.clone() };
                }
                b.sel_entry = id;
            }
            BUse::Capture => {
                if vi::active_profile().is_some() {
                    b.capture = Some(Instant::now());
                    vi::capture_start();
                }
            }
            BUse::Touch | BUse::Force => {
                if b.capture.is_none() {
                    if on == BUse::Touch { b.touch = !b.touch } else { b.force = !b.force }
                    b.reinit_binding();
                }
            }
            BUse::ModSlider => {}
            BUse::Confirm => {
                vi::capture_stop();
                b.capture = None;
                let (i, m, id) = (b.action, b.sel_mod, b.sel_id.clone());
                b.change_binding(i, m, &id);
                return Some(Set::Actions);
            }
            BUse::CrossCheck(i) => {
                if let Some(c) = b.checked.get_mut(i) {
                    *c = !*c;
                }
            }
            BUse::CrossAll => {
                let next = !b.checked.iter().all(|c| *c);
                b.checked.iter_mut().for_each(|c| *c = next);
            }
            BUse::CrossApply | BUse::CrossSkip => {
                let chosen = if on == BUse::CrossApply {
                    b.queue[b.idx].dests.iter().zip(&b.checked).filter(|(_, on)| **on).map(|((id, _), _)| id.clone()).collect()
                } else {
                    Vec::new()
                };
                b.decisions[b.idx] = chosen;
                b.idx += 1;
                if b.idx < b.queue.len() {
                    b.checked = vec![true; b.queue[b.idx].dests.len()];
                    b.cross_scroll = 0.0;
                    return None;
                }
                // `finish`.
                for (c, dests) in b.queue.iter().zip(&b.decisions) {
                    for (set, _) in c.dests.iter().filter(|(id, _)| dests.contains(id)) {
                        vi::apply_cross(set, &c.action, &c.profiles);
                    }
                }
                b.commit();
                return Some(Set::Actions);
            }
            BUse::CrossCancel => return Some(Set::Actions),
            BUse::McType(mc) => b.mc = mc,
            BUse::PickKeyButton => {
                b.search = edit(64);
                b.key_scroll = 0.0;
                b.focus = 0;
                return Some(Set::SelectKey);
            }
            BUse::PickKey(key) => {
                // `selectKeyMapping`: the name follows the mapping until typed over.
                let label: String = lang::get(&key).chars().take(NAME_MAX_LENGTH).collect();
                if b.name.value.is_empty() || Some(&b.name.value) == b.suggested.as_ref() {
                    b.name.value = label.clone();
                    b.name.move_cursor_to_end(false);
                }
                b.suggested = Some(label);
                b.mc_key = Some(key);
                b.focus = 0;
                return Some(Set::CreateAction);
            }
            BUse::Create => {
                if !b.can_create() {
                    return None;
                }
                let id = b.custom_id();
                let (name, key) = if b.mc {
                    let mc = b.mc_key.clone().unwrap_or_default();
                    let name = if Some(&b.name.value) == b.suggested.as_ref() { mc.clone() } else { b.name.value.clone() };
                    (name, Err(mc))
                } else {
                    (b.name.value.clone(), Ok(b.key.value.chars().next().unwrap_or(' ')))
                };
                vi::add_custom_action(&b.set.id, &id, &name, key);
                // `addedCustomAction`: staged with no binding on any profile.
                if let Some(view) = vi::set_view(&b.set.id).and_then(|s| s.actions.into_iter().find(|a| a.id == id)) {
                    b.set.actions.push(view);
                    b.staged.push(std::array::from_fn(|_| Binding::empty()));
                }
                b.focus = 0;
                return Some(Set::Actions);
            }
            BUse::Focus(k) => {
                b.focus = k;
                let e = match k {
                    1 => &mut b.name,
                    2 => &mut b.key,
                    _ => &mut b.search,
                };
                e.move_cursor_to_end(false);
                e.reset_blink();
            }
            BUse::OpenSet(_) | BUse::Apply => {}
        }
        None
    })
}

/// Leaving a page: a capture in progress stops (`setActionListener(null)`).
pub(super) fn leave() {
    vi::capture_stop();
    if let Some(b) = binds().as_mut() {
        b.capture = None;
        b.focus = 0;
        // The next page's `initWidgets` makes its list anew.
        (b.sets_scroll, b.scroll, b.bind_scroll) = (0.0, 0.0, 0.0);
    }
}

#[test]
fn vr_visor_bindings_change_binding_clears_the_other_holder() {
    let mut b = new_binds();
    b.set = vi::set_view("game").unwrap_or_else(empty_view);
    if b.set.actions.is_empty() {
        return;
    }
    b.staged = b.set.actions.iter().map(|a| a.bindings.clone()).collect();
    b.profile = vi::profile_index("OCULUS_TOUCH").unwrap();
    let jump = b.set.actions.iter().position(|a| a.id == "jump").unwrap();
    let menu = b.set.actions.iter().position(|a| a.id == "menu").unwrap();
    let menu_id = b.now(menu).0.to_string();
    b.change_binding(jump, Modifier::Off, &menu_id);
    assert_eq!(b.now(jump).0, menu_id);
    assert_eq!(b.now(menu).0, vi::EMPTY);
}

#[test]
fn vr_visor_bindings_rows_show_every_profiles_change() {
    let mut b = new_binds();
    b.set = vi::set_view("game").expect("the game set");
    b.staged = b.set.actions.iter().map(|a| a.bindings.clone()).collect();
    let (touch, index) = (vi::profile_index("OCULUS_TOUCH").unwrap(), vi::profile_index("VALVE_INDEX").unwrap());
    let left = b.set.actions.iter().position(|a| a.id == "mouse_left_main").unwrap();
    assert!(matches!(b.entries(), (false, true, _)));
    // The required click emptied on another profile shows here, and can't be applied.
    b.profile = index;
    b.change_binding(left, Modifier::Off, vi::EMPTY);
    b.profile = touch;
    let (modified, can_apply, rows) = b.entries();
    assert!(modified && !can_apply && rows[left].starts_with("§c"));
    // A later profile's change takes the row over; the empty one still blocks Apply.
    let wmr = vi::profile_index("WINDOWS_MOTION").unwrap();
    b.staged[left][wmr].set_id("button.menu.right", false);
    let (_, can_apply, rows) = b.entries();
    assert!(!can_apply && rows[left].starts_with("§6"));
    // Two empty entries come first, so left and right inputs stay in their columns.
    b.action = left;
    assert_eq!(b.available()[0], vi::EMPTY);
}

#[test]
fn vr_visor_bindings_key_picker_sorts_like_key_mapping() {
    let keys = key_mappings("");
    let cats: Vec<_> = keys.iter().map(|(_, c)| horizon_client::keybinds::CATEGORIES.iter().position(|k| k == c)).collect();
    assert!(cats.is_sorted());
    assert!(keys.iter().any(|k| k.0 == "key.chat") && !keys.iter().any(|k| k.0 == "key.fullscreen"));
}
