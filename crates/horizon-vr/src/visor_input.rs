//! Visor's controller bindings: `VRInputManagerImpl`, its action sets (`GameActionSet`,
//! `MenuActionSet`), `VRActionButton` / `VRActionVec2` and their bindings (`ActionBinding`, key
//! modifiers, left- and right-handed layouts, custom key actions), saved as Visor saves them in
//! `config/visor/controls/<set>.json`; over AtumVR's controller profiles (`VRInteractionProfileType`
//! and each profile's raw inputs, read through the `gameplay` OpenXR action set).
//!
//! In Visor Mode the controllers reach the game through these actions: [`crate::pad`] is made from
//! the active set's actions (`pad_from_actions`) and the key actions come out as [`take_events`].

use serde_json::{Map, Value};
use std::path::PathBuf;
use std::sync::Mutex;

/// How an AtumVR input reads: a button, a value pressed past a threshold (and let go under the
/// second), or a 2D axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Bool,
    Float(f32, f32),
    Vec2,
}

/// One of a profile's inputs: its AtumVR id and the OpenXR path it binds.
pub struct Input {
    pub id: &'static str,
    pub path: &'static str,
    pub kind: Kind,
}

impl Input {
    /// `VRActionIdentifier.isControllerLeft`.
    pub fn left(&self) -> bool {
        self.path.starts_with("/user/hand/left/")
    }
}

/// A `VRInteractionProfileType` of kind CONTROLLER.
pub struct Profile {
    pub name: &'static str,
    pub path: &'static str,
    pub inputs: &'static [Input],
}

include!("visor_profiles.rs");

/// `ActionBinding.ID_EMPTY`.
pub const EMPTY: &str = "null";

/// `VRInteractionProfileType.valuesController()` index of a profile name.
pub fn profile_index(name: &str) -> Option<usize> {
    PROFILES.iter().position(|p| p.name == name)
}

/// The profiles the running OpenXR can have; none while VR isn't running.
static SUPPORTED: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// `XRInputHandler.getSupportedProfileTypes`, in its order: four always, the rest by extension.
pub(crate) fn set_supported(hp: bool, cosmos: bool, steam_frame: bool) {
    let all = [
        ("OCULUS_TOUCH", true),
        ("VALVE_INDEX", true),
        ("WINDOWS_MOTION", true),
        ("VIVE", true),
        ("HP_MIXED_REALITY", hp),
        ("VIVE_COSMOS", cosmos),
        ("STEAM_FRAME", steam_frame),
    ];
    *SUPPORTED.lock().unwrap_or_else(|e| e.into_inner()) =
        all.into_iter().filter(|(_, on)| *on).filter_map(|(n, _)| profile_index(n)).collect();
}

/// `VRSettingsActions.nextProfilePressed`: the profile after `profile` (every controller
/// profile while VR isn't running).
pub fn next_profile(profile: usize) -> usize {
    let mut list = SUPPORTED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if list.is_empty() {
        list = (0..PROFILES.len()).collect();
    }
    let next = list.iter().position(|p| *p == profile).map_or(0, |i| i + 1);
    list[next % list.len()]
}

/// `VRActionButton.getSupportedBindingIds`: none, then the profile's buttons (no triggers while
/// its key modifiers are on).
pub fn button_ids(profile: usize, key_modifiers: bool) -> Vec<&'static str> {
    let mut ids = vec![EMPTY];
    ids.extend(
        PROFILES[profile]
            .inputs
            .iter()
            .filter(|i| i.kind != Kind::Vec2)
            .map(|i| i.id)
            .filter(|id| !(key_modifiers && id.contains("trigger"))),
    );
    ids
}

/// `VRActionVec2.getSupportedBindingIds`.
pub fn vec2_ids(profile: usize) -> Vec<&'static str> {
    let mut ids = vec![EMPTY];
    ids.extend(PROFILES[profile].inputs.iter().filter(|i| i.kind == Kind::Vec2).map(|i| i.id));
    ids
}

/// `ActionKeyModifierType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Modifier {
    #[default]
    Off,
    LeftTrigger,
    RightTrigger,
}

impl Modifier {
    pub const ALL: [Modifier; 3] = [Modifier::Off, Modifier::LeftTrigger, Modifier::RightTrigger];

    pub fn name(self) -> &'static str {
        match self {
            Modifier::Off => "OFF",
            Modifier::LeftTrigger => "LEFT_TRIGGER",
            Modifier::RightTrigger => "RIGHT_TRIGGER",
        }
    }

    fn parse(s: &str) -> Modifier {
        Modifier::ALL.into_iter().find(|m| m.name() == s).unwrap_or_default()
    }

    /// `getDisplayName`'s lang key.
    pub fn lang_key(self) -> String {
        format!("visor.action.options.enum.ActionKeyModifierType.{}", self.name())
    }
}

/// `ActionBinding`: the right- and left-handed layouts' input and key modifier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub right_mod: Modifier,
    pub right: String,
    pub left_mod: Modifier,
    pub left: String,
}

impl Binding {
    pub fn empty() -> Self {
        Self::of(EMPTY, EMPTY)
    }

    fn of(right: &str, left: &str) -> Self {
        Self { right_mod: Modifier::Off, right: right.into(), left_mod: Modifier::Off, left: left.into() }
    }

    pub fn id(&self, left_handed: bool) -> &str {
        if left_handed { &self.left } else { &self.right }
    }

    pub fn modifier(&self, left_handed: bool) -> Modifier {
        if left_handed { self.left_mod } else { self.right_mod }
    }

    pub fn set_id(&mut self, id: &str, left_handed: bool) {
        if left_handed { self.left = id.into() } else { self.right = id.into() }
    }

    pub fn set_modifier(&mut self, m: Modifier, left_handed: bool) {
        if left_handed { self.left_mod = m } else { self.right_mod = m }
    }
}

/// `ActionBinding.getActionDisplayName`, as lang keys joined by a space (the touch and force
/// variants name their button, then "Touch" / "Force").
pub fn display_keys(id: &str) -> Vec<String> {
    if id == EMPTY {
        return vec!["visor.action.bindings.null".into()];
    }
    for (part, word) in [(".touch", "touch"), (".force", "force")] {
        if id.contains(part) {
            return vec![
                format!("visor.action.bindings.{}", id.replace(part, "")),
                format!("visor.action.bindings.{word}"),
            ];
        }
    }
    vec![format!("visor.action.bindings.{id}")]
}

/// `HandType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    Main,
    Offhand,
}

/// What an action does when pressed (the action classes of `VRActions` and `GameActionSet`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Does {
    MouseLeft(Hand),
    MouseRight(Hand),
    MouseMiddle(Hand),
    Scroll(Hand),
    Shift,
    Menu,
    Screenshot,
    Movement,
    Rotate,
    /// `GameActionJump` (`key.jump`, through the pad's jump here).
    Jump,
    Sprint,
    Hotbar(Hand),
    /// `VRActionKey` on a Minecraft key mapping (`InputHelper.updateKeyMapping`).
    McKey(String),
    /// `VRActionKey` on a character's key (`InputHelper.pressChar`).
    Char(char),
}

/// A `VRAction` of a set: its id, kind, defaults and current bindings, and its state.
pub struct Action {
    pub id: String,
    pub does: Does,
    /// `VRActionKeyCustom`'s name (a lang key or the name typed).
    pub custom_name: Option<String>,
    defaults: [Option<(&'static str, &'static str)>; 7],
    pub bindings: [Binding; 7],
    st: State,
}

/// `VRActionButton`'s fields, or `VRActionVec2`'s.
#[derive(Clone, Copy, Default)]
struct State {
    active: bool,
    changed: bool,
    pressed: bool,
    press_delayed: bool,
    release_delayed: bool,
    forced: bool,
    vec2: [f32; 2],
}

impl Action {
    fn new(id: &str, does: Does, defaults: [Option<(&'static str, &'static str)>; 7]) -> Self {
        let bindings = defaults.map(|d| d.map_or_else(Binding::empty, |(r, l)| Binding::of(r, l)));
        Self { id: id.into(), does, custom_name: None, defaults, bindings, st: State::default() }
    }

    pub fn is_vec2(&self) -> bool {
        matches!(self.does, Does::Movement | Does::Rotate | Does::Scroll(_))
    }

    /// `isCommon`: the mouse, shift, menu and screenshot actions.
    pub fn is_common(&self) -> bool {
        matches!(
            self.does,
            Does::MouseLeft(_) | Does::MouseRight(_) | Does::MouseMiddle(_) | Does::Scroll(_) | Does::Shift | Does::Menu | Does::Screenshot
        )
    }

    /// `isRequired`: the main hand's left click.
    pub fn is_required(&self) -> bool {
        self.does == Does::MouseLeft(Hand::Main)
    }

    /// `OverlayOptionsButtonTemplate.isMouseAction`: a button overlay can't press these.
    pub fn is_mouse(&self) -> bool {
        matches!(self.does, Does::MouseLeft(_) | Does::MouseRight(_) | Does::MouseMiddle(_) | Does::Scroll(_))
    }

    pub fn default_binding(&self, profile: usize) -> Binding {
        self.defaults[profile].map_or_else(Binding::empty, |(r, l)| Binding::of(r, l))
    }

    /// `getName`'s lang key (or a custom action's own name).
    pub fn name_key(&self) -> String {
        if let Some(name) = &self.custom_name {
            return name.clone();
        }
        match &self.does {
            Does::McKey(key) => key.clone(),
            _ => format!("visor.action.{}", self.id),
        }
    }

    /// Whether the action is down now (`pressed`), for the pad.
    fn down(&self) -> bool {
        self.st.pressed
    }

    fn supported(&self, profile: usize, key_mods: bool) -> Vec<&'static str> {
        if self.is_vec2() { vec2_ids(profile) } else { button_ids(profile, key_mods) }
    }

    /// `VRActionButton.preTick` / `VRActionVec2.preTick`; a press or release that happens is
    /// returned (true pressed).
    fn pre_tick(&mut self) -> Option<bool> {
        let vec2 = self.is_vec2();
        let st = &mut self.st;
        if vec2 {
            st.changed = false;
            return None;
        }
        if st.press_delayed && !st.pressed {
            st.pressed = true;
            st.press_delayed = false;
            st.changed = true;
            return Some(true);
        }
        if st.release_delayed && st.pressed {
            st.forced = false;
            st.pressed = false;
            st.release_delayed = false;
            st.changed = true;
            return Some(false);
        }
        st.changed = false;
        None
    }

    /// `VRActionButton.updateState` / `VRActionVec2.updateState`.
    fn update(&mut self, raw: &Raw, key_mods: bool, left_handed: bool) -> Option<bool> {
        let binding = &self.bindings[raw.profile];
        let modifier = binding.modifier(left_handed);
        let id = binding.id(left_handed).to_string();
        let gated = key_mods && {
            let l = raw.button("button.trigger.left").is_some_and(|b| b.pressed);
            let r = raw.button("button.trigger.right").is_some_and(|b| b.pressed);
            (l && r)
                || (!l && modifier == Modifier::LeftTrigger)
                || (!r && modifier == Modifier::RightTrigger)
                || ((l || r) && modifier == Modifier::Off)
        };
        let vec2 = self.is_vec2();
        let st = &mut self.st;
        if vec2 {
            if gated {
                return None;
            }
            let Some(data) = raw.vec2(&id) else {
                if st.active {
                    return self.clear();
                }
                return None;
            };
            st.active = data.active;
            if !st.active || !data.changed {
                return None;
            }
            st.changed = true;
            st.vec2 = data.value;
            return None;
        }
        if st.forced {
            return None;
        }
        if gated {
            if st.pressed && !raw.button(&id).is_some_and(|b| b.pressed) {
                st.release_delayed = true;
                st.press_delayed = false;
            }
            return None;
        }
        let Some(data) = raw.button(&id) else {
            if st.active {
                return self.clear();
            }
            return None;
        };
        st.active = data.active;
        if !st.active {
            if st.pressed {
                st.release_delayed = true;
                st.press_delayed = false;
            }
            return None;
        }
        if st.pressed && !data.pressed {
            st.release_delayed = true;
            st.press_delayed = false;
            return None;
        }
        if !data.changed {
            return None;
        }
        if data.pressed {
            if st.pressed {
                st.release_delayed = true;
            }
            st.press_delayed = true;
        }
        None
    }

    /// `clear`: a held button is let go (returned), all state dropped.
    fn clear(&mut self) -> Option<bool> {
        let released = !self.is_vec2() && self.st.pressed;
        self.st = State::default();
        released.then_some(false)
    }

    /// `forcePress` (a button overlay's `VR_ACTION`).
    fn force_press(&mut self) {
        self.st.forced = true;
        self.st.press_delayed = true;
        self.st.release_delayed = false;
    }

    /// `forceRelease`.
    fn force_release(&mut self) {
        self.st.press_delayed = false;
        if self.st.pressed {
            self.st.release_delayed = true;
        } else {
            self.st.release_delayed = false;
            self.st.forced = false;
        }
    }
}

/// The same default (right-handed, left-handed) input for every profile but the ones given.
type Defaults = [Option<(&'static str, &'static str)>; 7];

/// `[VALVE_INDEX, OCULUS_TOUCH, VIVE, VIVE_COSMOS, HP_MIXED_REALITY, WINDOWS_MOTION, STEAM_FRAME]`.
const fn d(v: [(&'static str, &'static str); 7]) -> Defaults {
    [Some(v[0]), Some(v[1]), Some(v[2]), Some(v[3]), Some(v[4]), Some(v[5]), Some(v[6])]
}

const NONE: Defaults = [None; 7];

fn mouse_left(hand: Hand) -> Defaults {
    let (r, l) = ("button.trigger.right", "button.trigger.left");
    let p = if hand == Hand::Main { (r, l) } else { (l, r) };
    d([p; 7])
}

fn mouse_right(hand: Hand) -> Defaults {
    let main = d([
        ("button.b.right", "button.b.left"),
        ("button.a", "button.x"),
        ("button.grip.right", "button.grip.left"),
        ("button.a", "button.x"),
        ("button.a", "button.x"),
        ("button.grip.right", "button.grip.left"),
        ("button.a", "button.dpad.down"),
    ]);
    if hand == Hand::Main { main } else { main.map(|p| p.map(|(r, l)| (l, r))) }
}

fn mouse_middle(hand: Hand) -> Defaults {
    let main: Defaults = [
        Some(("button.grip.force.right", "button.grip.force.left")),
        Some((EMPTY, EMPTY)),
        Some((EMPTY, EMPTY)),
        Some(("button.shoulder.right", "button.shoulder.left")),
        Some(("button.menu.right", "button.menu.left")),
        Some((EMPTY, EMPTY)),
        Some(("button.shoulder.right", "button.shoulder.left")),
    ];
    if hand == Hand::Main { main } else { main.map(|p| p.map(|(r, l)| (l, r))) }
}

/// `mouse_scroll_*` and `rotate` (the right stick), `movement` (the left).
fn stick(right: bool) -> Defaults {
    let (r, l) = ("vec2.thumbstick.right", "vec2.thumbstick.left");
    let (vr, vl) = ("vec2.trackpad.right", "vec2.trackpad.left");
    let p = |a: &'static str, b: &'static str| if right { (a, b) } else { (b, a) };
    d([p(r, l), p(r, l), p(vr, vl), p(r, l), p(r, l), p(r, l), p(r, l)])
}

fn shift() -> Defaults {
    let (r, l) = ("button.thumbstick.right", "button.thumbstick.left");
    d([(r, l), (r, l), ("button.trackpad.left", "button.trackpad.right"), (r, l), (r, l), (r, l), (r, l)])
}

fn menu() -> Defaults {
    d([
        ("button.a.left", "button.a.right"),
        ("button.y", "button.b"),
        ("button.menu.left", "button.menu.right"),
        ("button.y", "button.b"),
        ("button.y", "button.b"),
        ("button.menu.left", "button.menu.right"),
        ("button.view", "button.menu"),
    ])
}

fn jump() -> Defaults {
    d([
        ("button.a.right", "button.a.left"),
        ("button.b", "button.y"),
        ("button.trackpad.right", "button.trackpad.left"),
        ("button.b", "button.y"),
        ("button.b", "button.y"),
        ("button.menu.right", "button.menu.left"),
        ("button.b", "button.dpad.up"),
    ])
}

fn hotbar(hand: Hand) -> Defaults {
    if hand == Hand::Main {
        return d([
            ("button.trackpad.force.right", "button.trackpad.force.left"),
            ("button.grip.right", "button.grip.left"),
            ("button.menu.right", "button.menu.left"),
            ("button.grip.right", "button.grip.left"),
            ("button.grip.right", "button.grip.left"),
            ("button.trackpad.right", "button.trackpad.left"),
            ("button.grip.right", "button.grip.left"),
        ]);
    }
    d([
        ("button.trackpad.force.left", "button.trackpad.force.right"),
        ("button.grip.left", "button.grip.right"),
        (EMPTY, EMPTY),
        ("button.grip.left", "button.grip.right"),
        ("button.grip.left", "button.grip.right"),
        ("button.trackpad.left", "button.trackpad.right"),
        ("button.grip.left", "button.grip.right"),
    ])
}

/// `VRActions.createMouse*` … `createScreenshot`, the eleven actions both sets start with.
fn common_actions() -> Vec<Action> {
    let mut v = Vec::new();
    v.push(Action::new("mouse_left_main", Does::MouseLeft(Hand::Main), mouse_left(Hand::Main)));
    v.push(Action::new("mouse_right_main", Does::MouseRight(Hand::Main), mouse_right(Hand::Main)));
    v.push(Action::new("mouse_middle_main", Does::MouseMiddle(Hand::Main), mouse_middle(Hand::Main)));
    v.push(Action::new("mouse_scroll_main", Does::Scroll(Hand::Main), stick(true)));
    v.push(Action::new("mouse_left_offhand", Does::MouseLeft(Hand::Offhand), mouse_left(Hand::Offhand)));
    v.push(Action::new("mouse_right_offhand", Does::MouseRight(Hand::Offhand), mouse_right(Hand::Offhand)));
    v.push(Action::new("mouse_middle_offhand", Does::MouseMiddle(Hand::Offhand), mouse_middle(Hand::Offhand)));
    v.push(Action::new("mouse_scroll_offhand", Does::Scroll(Hand::Offhand), stick(false)));
    v.push(Action::new("shift", Does::Shift, shift()));
    v.push(Action::new("menu", Does::Menu, menu()));
    v.push(Action::new("screenshot", Does::Screenshot, NONE));
    v
}

/// A `VRActionSet`.
pub struct Set {
    pub id: &'static str,
    pub actions: Vec<Action>,
    pub key_mods: [bool; 7],
    config: Value,
}

impl Set {
    fn game() -> Self {
        let mut actions = common_actions();
        actions.push(Action::new("movement", Does::Movement, stick(false)));
        actions.push(Action::new("rotate", Does::Rotate, stick(true)));
        actions.push(Action::new("jump", Does::Jump, jump()));
        actions.push(Action::new("sprint", Does::Sprint, NONE));
        actions.push(Action::new("hotbar_main", Does::Hotbar(Hand::Main), hotbar(Hand::Main)));
        actions.push(Action::new("hotbar_offhand", Does::Hotbar(Hand::Offhand), hotbar(Hand::Offhand)));
        actions.push(Action::new("open_inventory", Does::McKey("key.inventory".into()), NONE));
        Self { id: "game", actions, key_mods: [false; 7], config: Value::Object(Map::new()) }
    }

    fn menu() -> Self {
        Self { id: "menu", actions: common_actions(), key_mods: [false; 7], config: Value::Object(Map::new()) }
    }

    pub fn action(&self, id: &str) -> Option<&Action> {
        self.actions.iter().find(|a| a.id == id)
    }

    fn action_mut(&mut self, id: &str) -> Option<&mut Action> {
        self.actions.iter_mut().find(|a| a.id == id)
    }

    /// `getName`'s lang key.
    pub fn name_key(&self) -> String {
        format!("visor.action_sets.{}", self.id)
    }

    pub fn tooltip_key(&self) -> String {
        format!("visor.action_sets.{}.tooltip", self.id)
    }

    /// `canActivate`: the game set with no screen and a player, the menu set with a screen.
    fn can_activate(&self, screen: bool, player: bool) -> bool {
        match self.id {
            "game" => !screen && player,
            _ => screen,
        }
    }

    fn file(&self) -> Option<PathBuf> {
        DIR.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|d| d.join(format!("{}.json", self.id)))
    }

    /// `load`: the file's custom actions, key modifiers and bindings, saved back when anything
    /// was missing or not supported.
    fn load(&mut self) {
        self.config = self
            .file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| Value::Object(Map::new()));
        self.actions.retain(|a| a.custom_name.is_none());
        let mut save = self.load_custom_actions();
        for (k, p) in PROFILES.iter().enumerate() {
            match get(&self.config, &format!("bindings.{}.key_modifiers_active", p.name)).and_then(Value::as_bool) {
                Some(on) => self.key_mods[k] = on,
                None => {
                    self.key_mods[k] = false;
                    save = true;
                }
            }
        }
        for i in 0..self.actions.len() {
            save |= self.load_binding(i);
        }
        if save {
            self.save();
        }
    }

    fn load_custom_actions(&mut self) -> bool {
        let mut save = false;
        let customs: Vec<(String, Value)> = get(&self.config, "custom_actions")
            .and_then(Value::as_object)
            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();
        for (key, v) in customs {
            if self.action(&key).is_some() {
                // Built-in actions come first.
                save = true;
                continue;
            }
            let name = v.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
            let does = match v.get("mc_key").and_then(Value::as_str) {
                Some(mc) => Does::McKey(mc.into()),
                None => match v.get("key").and_then(Value::as_str).and_then(|s| s.chars().next()) {
                    Some(c) => Does::Char(c),
                    None => continue,
                },
            };
            let mut a = Action::new(&key, does, NONE);
            a.custom_name = Some(name);
            self.actions.push(a);
        }
        if save {
            self.save_custom_actions();
        }
        save
    }

    /// `loadBinding`: each profile's two layouts, the default for one not saved, none for one
    /// the profile doesn't have.
    fn load_binding(&mut self, i: usize) -> bool {
        let mut save = false;
        let key_mods = self.key_mods;
        let a = &self.actions[i];
        let mut out = a.bindings.clone();
        for (k, p) in PROFILES.iter().enumerate() {
            let def = a.default_binding(k);
            let supported = a.supported(k, key_mods[k]);
            let base = format!("bindings.{{}}.{}.actions.{}", p.name, a.id);
            let mut b = Binding::empty();
            for left in [true, false] {
                let side = base.replace("{}", if left { "left_handed" } else { "right_handed" });
                match get(&self.config, &format!("{side}.path")).and_then(Value::as_str) {
                    Some(path) => {
                        let id = if supported.contains(&path) {
                            path.to_string()
                        } else {
                            save = true;
                            EMPTY.to_string()
                        };
                        b.set_id(&id, left);
                        if key_mods[k] {
                            let m = get(&self.config, &format!("{side}.key_modifier")).and_then(Value::as_str).unwrap_or("OFF");
                            b.set_modifier(Modifier::parse(m), left);
                        }
                    }
                    None => {
                        b.set_id(def.id(left), left);
                        if key_mods[k] {
                            b.set_modifier(def.modifier(left), left);
                        }
                        save = true;
                    }
                }
            }
            out[k] = b;
        }
        self.actions[i].bindings = out;
        save
    }

    /// `save`.
    pub fn save(&mut self) {
        self.save_custom_actions_in_config();
        for (k, p) in PROFILES.iter().enumerate() {
            set(&mut self.config, &format!("bindings.{}.key_modifiers_active", p.name), Value::Bool(self.key_mods[k]));
        }
        for a in &self.actions {
            for (k, p) in PROFILES.iter().enumerate() {
                let b = &a.bindings[k];
                for left in [true, false] {
                    let side = if left { "left_handed" } else { "right_handed" };
                    let base = format!("bindings.{side}.{}.actions.{}", p.name, a.id);
                    set(&mut self.config, &format!("{base}.path"), Value::String(b.id(left).into()));
                    set(&mut self.config, &format!("{base}.key_modifier"), Value::String(b.modifier(left).name().into()));
                }
            }
        }
        self.write();
    }

    fn save_custom_actions_in_config(&mut self) {
        let customs: Vec<(String, Does, String)> = self
            .actions
            .iter()
            .filter_map(|a| a.custom_name.clone().map(|n| (a.id.clone(), a.does.clone(), n)))
            .collect();
        for (id, does, name) in customs {
            match does {
                Does::McKey(k) => set(&mut self.config, &format!("custom_actions.{id}.mc_key"), Value::String(k)),
                Does::Char(c) => set(&mut self.config, &format!("custom_actions.{id}.key"), Value::String(c.to_string())),
                _ => {}
            }
            set(&mut self.config, &format!("custom_actions.{id}.name"), Value::String(name));
        }
    }

    fn save_custom_actions(&mut self) {
        self.save_custom_actions_in_config();
        self.write();
    }

    fn write(&self) {
        let Some(file) = self.file() else {
            return;
        };
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match serde_json::to_string_pretty(&self.config) {
            Ok(text) => {
                if let Err(e) = std::fs::write(&file, text) {
                    log::warn!("Horizon VR: saving {}: {e}", file.display());
                }
            }
            Err(e) => log::warn!("Horizon VR: saving {}: {e}", file.display()),
        }
    }

    /// `loadDefaults()`: the file deleted and loaded afresh.
    fn load_defaults(&mut self) {
        if let Some(f) = self.file() {
            let _ = std::fs::remove_file(f);
        }
        for a in &mut self.actions {
            a.bindings = std::array::from_fn(|k| a.default_binding(k));
        }
        self.load();
    }
}

/// `config.getSubsection(...)`-style dotted lookups in the JSON tree.
fn get<'a>(v: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(v, |v, k| v.get(k))
}

fn set(v: &mut Value, path: &str, value: Value) {
    let mut parts: Vec<&str> = path.split('.').collect();
    let last = parts.pop().expect("a key");
    let mut cur = v;
    for k in parts {
        if !cur.get(k).is_some_and(Value::is_object) {
            cur[k] = Value::Object(Map::new());
        }
        cur = cur.get_mut(k).expect("made above");
    }
    if value.is_null() {
        if let Some(m) = cur.as_object_mut() {
            m.remove(last);
        }
    } else {
        cur[last] = value;
    }
}

/// A raw button's reading this frame (`VRActionDataButton`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Button {
    pub active: bool,
    pub pressed: bool,
    pub changed: bool,
}

/// A raw axis's reading (`VRActionDataVec2`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub active: bool,
    pub value: [f32; 2],
    pub changed: bool,
}

/// The current profile's raw inputs this frame, in the profile's input order.
#[derive(Clone, Debug, Default)]
pub struct Raw {
    pub profile: usize,
    pub buttons: Vec<Option<Button>>,
    pub vec2s: Vec<Option<Vec2>>,
}

impl Raw {
    fn index(&self, id: &str) -> Option<usize> {
        PROFILES[self.profile].inputs.iter().position(|i| i.id == id)
    }

    pub fn button(&self, id: &str) -> Option<Button> {
        self.buttons.get(self.index(id)?).copied().flatten()
    }

    pub fn vec2(&self, id: &str) -> Option<Vec2> {
        self.vec2s.get(self.index(id)?).copied().flatten()
    }
}

/// What a key action asks of the game (`InputHelper.pressChar` / `updateKeyMapping`, and the
/// screenshot).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A key mapping (`key.jump`, `key.inventory`, …) down or up; a press also clicks it.
    Mapping { key: String, down: bool },
    /// A character's key down or up.
    Char { key: char, down: bool },
    /// The middle mouse button (`ActionMiddleMouse`): pick block, or a click in a screen.
    Middle { down: bool, offhand: bool },
    Screenshot,
}

/// `VRInputManagerImpl`: the sets, the active one, the key actions' events, a listening capture.
struct Manager {
    sets: Vec<Set>,
    active: Option<usize>,
    profile: Option<usize>,
    events: Vec<Event>,
    /// `getActionListener`: while set, the actions are paused and the next raw button pressed
    /// is taken (`Capture Input`).
    capture: Option<Option<String>>,
    /// `setPausedActionsTicks`.
    paused: Option<std::time::Instant>,
    loaded: bool,
}

static MANAGER: Mutex<Option<Manager>> = Mutex::new(None);
static DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Manager) -> R) -> R {
    let mut m = MANAGER.lock().unwrap_or_else(|e| e.into_inner());
    let m = m.get_or_insert_with(|| Manager {
        sets: vec![Set::game(), Set::menu()],
        active: None,
        profile: None,
        events: Vec::new(),
        capture: None,
        paused: None,
        loaded: false,
    });
    if !m.loaded {
        m.loaded = true;
        for s in &mut m.sets {
            s.load();
        }
    }
    f(m)
}

/// The controls folder (`config/visor/controls`): the sets load their files from it.
pub fn set_dir(dir: PathBuf) {
    *DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir);
    with(|m| {
        for s in &mut m.sets {
            s.load();
        }
    });
}

/// The pressed state the pad is made from, for the active set.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Acts {
    pub game: bool,
    pub mouse_left: [bool; 2],
    pub mouse_right: [bool; 2],
    pub scroll: [[f32; 2]; 2],
    pub shift: bool,
    pub menu: bool,
    pub movement: [f32; 2],
    pub rotate: [f32; 2],
    pub jump: bool,
    pub sprint: bool,
    pub hotbar: [bool; 2],
}

/// One frame (`VRInputManagerImpl.preTick` then `update`): the active set for the game's state,
/// its actions from the raw inputs.
pub(crate) fn step(raw: Option<&Raw>, screen: bool, player: bool, left_handed: bool) -> Acts {
    with(|m| {
        m.profile = raw.map(|r| r.profile);
        let active = m.sets.iter().position(|s| s.can_activate(screen, player));
        if m.active.is_some() && m.active != active {
            let old = m.active.expect("checked");
            let released: Vec<_> = m.sets[old]
                .actions
                .iter_mut()
                .filter_map(|a| a.clear().map(|d| (a.does.clone(), d)))
                .collect();
            for (does, down) in released {
                push_event(&mut m.events, &does, down);
            }
        }
        m.active = active;
        let paused = m.capture.is_some() || m.paused.is_some_and(|t| std::time::Instant::now() < t);
        if let (Some(cap), Some(raw)) = (m.capture.as_mut(), raw)
            && cap.is_none()
        {
            *cap = PROFILES[raw.profile]
                .inputs
                .iter()
                .zip(&raw.buttons)
                .find(|(_, b)| b.is_some_and(|b| b.pressed && b.changed))
                .map(|(i, _)| i.id.to_string());
        }
        let Some(k) = active else {
            return Acts::default();
        };
        let Manager { sets, events, .. } = m;
        let set = &mut sets[k];
        if !paused {
            let key_mods = raw.map(|r| set.key_mods[r.profile]).unwrap_or(false);
            for a in &mut set.actions {
                if let Some(raw) = raw
                    && let Some(down) = a.update(raw, key_mods, left_handed)
                {
                    push_event(events, &a.does, down);
                }
                // `VRActionButton`'s press applies on the tick after the update (one frame here).
                if let Some(down) = a.pre_tick() {
                    push_event(events, &a.does, down);
                }
            }
        }
        let on = |does: Does| set.actions.iter().any(|a| a.does == does && a.down());
        let axis = |does: Does| set.actions.iter().find(|a| a.does == does && a.st.active).map_or([0.0; 2], |a| a.st.vec2);
        Acts {
            game: set.id == "game",
            mouse_left: [on(Does::MouseLeft(Hand::Main)), on(Does::MouseLeft(Hand::Offhand))],
            mouse_right: [on(Does::MouseRight(Hand::Main)), on(Does::MouseRight(Hand::Offhand))],
            scroll: [axis(Does::Scroll(Hand::Main)), axis(Does::Scroll(Hand::Offhand))],
            shift: on(Does::Shift),
            menu: on(Does::Menu),
            movement: axis(Does::Movement),
            rotate: axis(Does::Rotate),
            jump: on(Does::Jump),
            sprint: on(Does::Sprint),
            hotbar: [on(Does::Hotbar(Hand::Main)), on(Does::Hotbar(Hand::Offhand))],
        }
    })
}

/// The key actions' presses and releases as the game hears them; the rest reach it through the pad.
fn push_event(events: &mut Vec<Event>, does: &Does, down: bool) {
    match does {
        Does::McKey(key) => events.push(Event::Mapping { key: key.clone(), down }),
        Does::MouseMiddle(hand) => events.push(Event::Middle { down, offhand: *hand == Hand::Offhand }),
        Does::Char(c) => events.push(Event::Char { key: *c, down }),
        Does::Screenshot if down => events.push(Event::Screenshot),
        _ => {}
    }
}

/// The key actions' events since the last call.
pub fn take_events() -> Vec<Event> {
    with(|m| std::mem::take(&mut m.events))
}

/// A snapshot of a set for the settings screens.
#[derive(Clone, Debug)]
pub struct SetView {
    pub id: String,
    pub name_key: String,
    pub tooltip_key: String,
    pub key_mods: [bool; 7],
    pub actions: Vec<ActionView>,
}

#[derive(Clone, Debug)]
pub struct ActionView {
    pub id: String,
    pub name_key: String,
    pub custom: bool,
    pub vec2: bool,
    pub required: bool,
    pub common: bool,
    pub mouse: bool,
    pub bindings: [Binding; 7],
    pub defaults: [Binding; 7],
}

impl ActionView {
    /// `getSupportedBindingIds` for a profile with its key modifiers on or off.
    pub fn supported(&self, profile: usize, key_mods: bool) -> Vec<&'static str> {
        if self.vec2 { vec2_ids(profile) } else { button_ids(profile, key_mods) }
    }
}

fn view(s: &Set) -> SetView {
    SetView {
        id: s.id.into(),
        name_key: s.name_key(),
        tooltip_key: s.tooltip_key(),
        key_mods: s.key_mods,
        actions: s
            .actions
            .iter()
            .map(|a| ActionView {
                id: a.id.clone(),
                name_key: a.name_key(),
                custom: a.custom_name.is_some(),
                vec2: a.is_vec2(),
                required: a.is_required(),
                common: a.is_common(),
                mouse: a.is_mouse(),
                bindings: a.bindings.clone(),
                defaults: std::array::from_fn(|k| a.default_binding(k)),
            })
            .collect(),
    }
}

/// The registry's sets, sorted (`getSortedComponents`).
pub fn sets() -> Vec<SetView> {
    with(|m| m.sets.iter().map(view).collect())
}

pub fn set_view(id: &str) -> Option<SetView> {
    with(|m| m.sets.iter().find(|s| s.id == id).map(view))
}

/// `ClientContext.inputManager.getActiveProfile()`: the controllers' profile while VR runs.
pub fn active_profile() -> Option<usize> {
    with(|m| m.profile)
}

/// `VRSettingsActions.applyChangesPressed`: every profile's bindings and key modifiers into
/// the set, saved.
pub fn apply(set_id: &str, bindings: &[(String, [Binding; 7])], key_mods: [bool; 7]) {
    with(|m| {
        let Some(set) = m.sets.iter_mut().find(|s| s.id == set_id) else {
            return;
        };
        set.key_mods = key_mods;
        for (id, b) in bindings {
            if let Some(a) = set.action_mut(id) {
                a.bindings = b.clone();
            }
        }
        set.save();
    });
}

/// `VRSettingsConfirmCrossBinding.applyToDestination`: bindings for chosen profiles of one action
/// in another set (other actions there holding the same input and modifier let it go), saved.
pub fn apply_cross(set_id: &str, action: &str, changes: &[(usize, bool, bool, Binding)]) {
    with(|m| {
        let Some(set) = m.sets.iter_mut().find(|s| s.id == set_id) else {
            return;
        };
        let Some(i) = set.actions.iter().position(|a| a.id == action) else {
            return;
        };
        for (profile, right, left, new) in changes {
            let supported = set.actions[i].supported(*profile, set.key_mods[*profile]);
            let mut updated = set.actions[i].bindings[*profile].clone();
            for (changed, lh) in [(*right, false), (*left, true)] {
                let (id, modifier) = (new.id(lh).to_string(), new.modifier(lh));
                if !changed || !(id == EMPTY || supported.contains(&id.as_str())) {
                    continue;
                }
                // `avoidCollisionInSet`.
                if id != EMPTY && !id.starts_with("vec2") {
                    for (k, a) in set.actions.iter_mut().enumerate() {
                        let b = &mut a.bindings[*profile];
                        if k != i && b.id(lh) == id && b.modifier(lh) == modifier {
                            b.set_id(EMPTY, lh);
                            b.set_modifier(Modifier::Off, lh);
                        }
                    }
                }
                updated.set_id(&id, lh);
                updated.set_modifier(modifier, lh);
            }
            set.actions[i].bindings[*profile] = updated;
        }
        set.save();
    });
}

/// `getDefaultKeyModifiersActive`: off for every profile.
pub const DEFAULT_KEY_MODS: [bool; 7] = [false; 7];

/// `loadDefaults()` on a set.
pub fn load_defaults(set_id: &str) {
    with(|m| {
        if let Some(set) = m.sets.iter_mut().find(|s| s.id == set_id) {
            set.load_defaults();
        }
    });
}

/// `addCustomAction`: a key action on a character's key or a Minecraft key mapping.
pub fn add_custom_action(set_id: &str, id: &str, name: &str, key: Result<char, String>) {
    with(|m| {
        let Some(set) = m.sets.iter_mut().find(|s| s.id == set_id) else {
            return;
        };
        if set.action(id).is_some() {
            return;
        }
        let does = match key {
            Ok(c) => Does::Char(c),
            Err(mc) => Does::McKey(mc),
        };
        let mut a = Action::new(id, does, NONE);
        a.custom_name = Some(name.into());
        set.actions.push(a);
        let i = set.actions.len() - 1;
        if set.load_binding(i) {
            set.save();
        }
    });
}

/// `removeCustomAction`.
pub fn remove_custom_action(set_id: &str, id: &str) {
    with(|m| {
        let Some(s) = m.sets.iter_mut().find(|s| s.id == set_id) else {
            return;
        };
        s.actions.retain(|a| a.id != id || a.custom_name.is_none());
        set(&mut s.config, &format!("custom_actions.{id}"), Value::Null);
        for p in PROFILES {
            for side in ["left_handed", "right_handed"] {
                set(&mut s.config, &format!("bindings.{side}.{}.actions.{id}", p.name), Value::Null);
            }
        }
        s.write();
    });
}

/// `VROverlayButton.vrActionPressed`: `forcePress` on a set's button action (not a mouse one).
pub fn force_press(set_id: &str, action: &str) -> bool {
    with(|m| {
        m.sets
            .iter_mut()
            .find(|s| s.id == set_id)
            .and_then(|s| s.action_mut(action))
            .filter(|a| !a.is_vec2() && !a.is_mouse())
            .map(Action::force_press)
            .is_some()
    })
}

/// `vrActionReleased`: `forceRelease` once the press has happened; false while it has not, and its
/// set is active to do it.
pub fn force_release(set_id: &str, action: &str) -> bool {
    with(|m| {
        let active = m.active.is_some_and(|k| m.sets[k].id == set_id);
        let Some(a) = m.sets.iter_mut().find(|s| s.id == set_id).and_then(|s| s.action_mut(action)) else {
            return true;
        };
        if a.st.pressed {
            a.force_release();
        } else if active {
            return false;
        }
        true
    })
}

/// Whether a set is the active one (`getActiveSet`).
pub fn set_active(set_id: &str) -> bool {
    with(|m| m.active.is_some_and(|k| m.sets[k].id == set_id))
}

/// `Capture Input`: start listening for the next button pressed (the actions pause meanwhile).
pub fn capture_start() {
    with(|m| m.capture = Some(None));
}

/// The button pressed since [`capture_start`], which ends the capture.
pub fn capture_take() -> Option<String> {
    with(|m| match m.capture.as_mut() {
        Some(Some(_)) => m.capture.take().flatten(),
        _ => None,
    })
}

/// The capture took a button: the actions stay paused two ticks more.
pub fn capture_done() {
    with(|m| (m.capture, m.paused) = (None, Some(std::time::Instant::now() + std::time::Duration::from_millis(100))));
}

pub fn capture_stop() {
    with(|m| m.capture = None);
}

pub fn capturing() -> bool {
    with(|m| m.capture.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw_with(profile: usize, pressed: &[&str]) -> Raw {
        let inputs = PROFILES[profile].inputs;
        Raw {
            profile,
            buttons: inputs
                .iter()
                .map(|i| (i.kind != Kind::Vec2).then(|| Button { active: true, pressed: pressed.contains(&i.id), changed: pressed.contains(&i.id) }))
                .collect(),
            vec2s: inputs.iter().map(|i| (i.kind == Kind::Vec2).then(Vec2::default)).collect(),
        }
    }

    #[test]
    fn vr_visor_bindings_default_touch_and_key_modifiers() {
        let touch = profile_index("OCULUS_TOUCH").unwrap();
        let mut game = Set::game();
        let jump = game.actions.iter().position(|a| a.id == "jump").unwrap();
        // B jumps right-handed, Y left-handed.
        assert_eq!(game.actions[jump].bindings[touch].id(false), "button.b");
        assert_eq!(game.actions[jump].bindings[touch].id(true), "button.y");
        let raw = raw_with(touch, &["button.b"]);
        assert_eq!(game.actions[jump].update(&raw, false, false), None);
        assert_eq!(game.actions[jump].pre_tick(), Some(true));
        assert!(game.actions[jump].down());
        // With key modifiers on, a held trigger blocks an OFF binding.
        game.actions[jump].clear();
        let raw = raw_with(touch, &["button.b", "button.trigger.right"]);
        game.actions[jump].update(&raw, true, false);
        assert_eq!(game.actions[jump].pre_tick(), None);
        assert!(!button_ids(touch, true).iter().any(|i| i.contains("trigger")));
    }

    #[test]
    fn vr_visor_bindings_profiles_cycle_as_atumvr_lists_them() {
        let at = |n| profile_index(n).unwrap();
        assert_eq!(next_profile(at("VALVE_INDEX")), at("OCULUS_TOUCH"));
        set_supported(false, false, true);
        assert_eq!(next_profile(at("OCULUS_TOUCH")), at("VALVE_INDEX"));
        assert_eq!(next_profile(at("VIVE")), at("STEAM_FRAME"));
        assert_eq!(next_profile(at("STEAM_FRAME")), at("OCULUS_TOUCH"));
        SUPPORTED.lock().unwrap().clear();
    }

    #[test]
    fn vr_visor_bindings_json_round_trip() {
        let mut v = Value::Object(Map::new());
        set(&mut v, "bindings.left_handed.OCULUS_TOUCH.actions.jump.path", Value::String("button.y".into()));
        assert_eq!(get(&v, "bindings.left_handed.OCULUS_TOUCH.actions.jump.path").and_then(Value::as_str), Some("button.y"));
        set(&mut v, "bindings.left_handed.OCULUS_TOUCH.actions.jump", Value::Null);
        assert!(get(&v, "bindings.left_handed.OCULUS_TOUCH.actions.jump").is_none());
    }
}
