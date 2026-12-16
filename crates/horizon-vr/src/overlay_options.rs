//! Visor's overlay options (VisorModStudio/Visor, MPL-2.0): `OverlayOptionsVisibility`,
//! `OverlayOptionsPose` (`PoseAnchor`, `VROverlayHelper.applyPose`), `OverlayOptionsScreenRegion`
//! and `OverlayOptionsMisc` for the built-in HUD, chat and movement state overlays, kept per
//! overlay as Visor's YAML (`config/visor/overlays/built_in/visor/<id>.yml`, one upper-case
//! section per option group). Poses are worked out in the room, where the world scale already
//! applies, so offsets are not multiplied by it here.
use glam::{Quat, Vec3};
use std::path::PathBuf;
use std::sync::Mutex;

/// `PoseAnchor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PoseAnchor {
    None,
    Hmd,
    MainHand,
    Offhand,
}

impl PoseAnchor {
    pub const ALL: [PoseAnchor; 4] = [Self::None, Self::Hmd, Self::MainHand, Self::Offhand];
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "NONE",
            Self::Hmd => "HMD",
            Self::MainHand => "MAIN_HAND",
            Self::Offhand => "OFFHAND",
        }
    }
    fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.name().eq_ignore_ascii_case(s))
    }
    /// `visor.options.enums.PoseAnchor.*`.
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "visor.options.enums.PoseAnchor.NONE",
            Self::Hmd => "visor.options.enums.PoseAnchor.HMD",
            Self::MainHand => "visor.options.enums.PoseAnchor.MAIN_HAND",
            Self::Offhand => "visor.options.enums.PoseAnchor.OFFHAND",
        }
    }
    pub fn next(self, back: bool) -> Self {
        let i = Self::ALL.iter().position(|&a| a == self).unwrap_or(0);
        Self::ALL[(i + if back { 3 } else { 1 }) % 4]
    }
}

/// `OverlayOptionsPose`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoseOptions {
    pub tick: bool,
    pub aimed: bool,
    pub position_anchor: PoseAnchor,
    pub rotation_anchor: PoseAnchor,
    pub offset: Vec3,
    pub rotation: Quat,
    pub scale: f32,
}

/// One built-in overlay's options.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayOptions {
    pub visible: bool,
    pub pose: PoseOptions,
    /// `OverlayOptionsScreenRegion` (the HUD): x, y, width, height in GUI pixels; a zero width
    /// or height means the whole screen.
    pub region: Option<[i32; 4]>,
    /// `OverlayOptionsMisc.update_options` (the chat): OFF, TICK or FRAME.
    pub update_options: Option<&'static str>,
    /// `OverlayOptionsGeneral`'s `is_hud_layer` (the HUD template): drawn over everything, not
    /// among the world's depth.
    pub hud_layer: Option<bool>,
}

/// Visor's built-in overlays with option groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlay {
    Hud,
    Chat,
    MovementState,
    /// A custom overlay from the `hud` template (`VROverlayHUD`): a piece of the HUD, as the
    /// "Hand HUD" preset makes. Its index among the pieces.
    Piece(u8),
}

/// A custom overlay: its id (file name), `IDENTITY.name` and options; a `hud`-template one
/// (`VROverlayHUD`), a `chat` one (`VROverlayChat`), or a `button` one (`VROverlayButton`) with
/// its `BUTTON_TEMPLATE`.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub id: String,
    pub name: String,
    pub options: OverlayOptions,
    pub button: Option<Button>,
    /// `IDENTITY.description` and `IDENTITY.icon` (`namespace:path.png`), empty when unset.
    pub description: String,
    pub icon: String,
}

impl Piece {
    /// The template it was made from: only a HUD one has a screen region.
    pub fn template(&self) -> &'static str {
        match (&self.button, self.options.region) {
            (Some(_), _) => "button",
            (None, Some(_)) => "hud",
            (None, None) => "chat",
        }
    }
}

/// A template's `createTemplateOptions` defaults.
fn template_options(template: &str) -> Option<OverlayOptions> {
    Some(match template {
        "button" => button_defaults(),
        "chat" => Overlay::Chat.defaults(),
        "hud" => Overlay::Hud.defaults(),
        _ => return None,
    })
}

/// `OverlayOptionsButtonTemplate.ActionType`: what a press does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonAction {
    Key,
    Command,
    OverlayVisibility,
    /// `VR_ACTION`: holds one of Visor's button actions down (`visor_input::force_press`).
    VrAction,
}

impl ButtonAction {
    pub const ALL: [ButtonAction; 4] = [Self::Key, Self::Command, Self::OverlayVisibility, Self::VrAction];
    pub fn name(self) -> &'static str {
        match self {
            Self::Key => "KEY",
            Self::Command => "COMMAND",
            Self::OverlayVisibility => "OVERLAY_VISIBILITY",
            Self::VrAction => "VR_ACTION",
        }
    }
    fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.name().eq_ignore_ascii_case(s.trim()))
    }
}

/// `OverlayOptionsButtonTemplate.VisibilityAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisibilityAction {
    Show,
    Hide,
    Toggle,
}

impl VisibilityAction {
    pub const ALL: [VisibilityAction; 3] = [Self::Show, Self::Hide, Self::Toggle];
    pub fn name(self) -> &'static str {
        match self {
            Self::Show => "SHOW",
            Self::Hide => "HIDE",
            Self::Toggle => "TOGGLE",
        }
    }
    fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.name().eq_ignore_ascii_case(s.trim()))
    }
}

/// `OverlayOptionsButtonTemplate` (`BUTTON_TEMPLATE`): the button in the middle of the 200x200
/// overlay, its look and what pressing it does.
#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    /// At least 10 each.
    pub width: i32,
    pub height: i32,
    pub text: String,
    pub key: String,
    /// COLOR (fill colours) or TEXTURE (pictures).
    pub texture_mode: bool,
    /// Opaque RGB.
    pub color: [u8; 3],
    pub text_color: [u8; 3],
    pub hover_color: Option<[u8; 3]>,
    pub transparent: bool,
    /// `namespace:path.png`, empty when none.
    pub texture: String,
    pub hover_texture: String,
    pub world_only: bool,
    pub action: ButtonAction,
    pub command: String,
    /// Overlay id and what a press does to it, in order.
    pub overlay_actions: Vec<(String, VisibilityAction)>,
    pub vr_action_set: String,
    pub vr_action: String,
}

/// `VisorAddon.MISSING_ICON`'s path.
pub const MISSING_ICON: &str = "visor:textures/gui/missing.png";

impl Button {
    /// `VROverlayButton.createTemplateOptions`' defaults.
    pub fn template() -> Self {
        Button {
            width: 200,
            height: 200,
            text: "Key".into(),
            key: "e".into(),
            texture_mode: false,
            color: [0x55, 0x55, 0x55],
            text_color: [0xFF, 0xFF, 0xFF],
            hover_color: None,
            transparent: false,
            texture: MISSING_ICON.into(),
            hover_texture: String::new(),
            world_only: false,
            action: ButtonAction::Key,
            command: String::new(),
            overlay_actions: Vec::new(),
            vr_action_set: String::new(),
            vr_action: String::new(),
        }
    }

    /// The fill this frame (`getFillColor` / `getHoverFillColor`): None draws no fill.
    pub fn fill(&self, hovered: bool) -> Option<[u8; 3]> {
        if self.texture_mode {
            return None;
        }
        match self.hover_color.filter(|_| hovered) {
            Some(c) => Some(c),
            None => (!self.transparent).then_some(self.color),
        }
    }

    /// The picture this frame (`getTexture` / `getHoverTexture`), in TEXTURE mode.
    pub fn picture(&self, hovered: bool) -> Option<&str> {
        if !self.texture_mode {
            return None;
        }
        if hovered && self.hover_texture.ends_with(".png") {
            return Some(&self.hover_texture);
        }
        Some(if self.texture.ends_with(".png") { &self.texture } else { MISSING_ICON })
    }

    /// The button's rectangle in the 200x200 overlay (`getCursorBounds*`).
    pub fn bounds(&self) -> [i32; 4] {
        let (w, h) = (self.width.max(10), self.height.max(10));
        [(BUTTON_PX - w) / 2, (BUTTON_PX - h) / 2, w, h]
    }
}

/// `VROverlayButton.getRequestedWidth/Height`.
pub const BUTTON_PX: i32 = 200;

/// `AtumColor`'s text: `#rrggbb`, `#rrggbbaa`, `0x..`, or `r,g,b[,a]`; with its alpha.
pub fn parse_color(s: &str) -> Option<[u8; 4]> {
    let s = s.trim();
    if s.contains(',') {
        let v: Vec<u8> = s.split(',').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
        return match v[..] {
            [r, g, b] => Some([r, g, b, 255]),
            [r, g, b, a] => Some([r, g, b, a]),
            _ => None,
        };
    }
    let hex = s.trim_start_matches('#').trim_start_matches("0x");
    let n = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some([(n >> 16) as u8, (n >> 8) as u8, n as u8, 255]),
        8 => Some([(n >> 24) as u8, (n >> 16) as u8, (n >> 8) as u8, n as u8]),
        _ => None,
    }
}

pub fn color_text([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// A YAML scalar in single quotes.
fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// `onLoad` of `BUTTON_TEMPLATE` (a missing key: Visor's fallback).
fn parse_button(keys: &[(String, String)]) -> Button {
    let get = |k: &str| {
        keys.iter().find(|(key, _)| key.strip_prefix("BUTTON_TEMPLATE.") == Some(k)).map(|(_, v)| v.clone())
    };
    let int = |k: &str, d: i32| get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
    let color = get("color").as_deref().and_then(parse_color).unwrap_or([0x80, 0x80, 0x80, 255]);
    let rgb = |c: [u8; 4]| [c[0], c[1], c[2]];
    Button {
        width: int("width", 60).max(10),
        height: int("height", 60).max(10),
        text: get("text").unwrap_or_else(|| "E".into()),
        key: get("key").unwrap_or_else(|| "e".into()).trim().to_string(),
        texture_mode: get("customizationType").is_some_and(|v| v.eq_ignore_ascii_case("TEXTURE")),
        color: rgb(color),
        text_color: get("textColor").as_deref().and_then(parse_color).map_or([255; 3], rgb),
        hover_color: get("hoverColor").as_deref().and_then(parse_color).filter(|c| c[3] != 0).map(rgb),
        transparent: get("transparentBackground").is_some_and(|v| v.eq_ignore_ascii_case("true")) || color[3] == 0,
        texture: get("texturePath").map_or_else(|| MISSING_ICON.to_string(), |p| if p.ends_with(".png") { p } else { MISSING_ICON.into() }),
        hover_texture: get("hoverTexturePath").filter(|p| p.ends_with(".png")).unwrap_or_default(),
        world_only: get("world_only").is_some_and(|v| v.eq_ignore_ascii_case("true")),
        action: get("actionType").as_deref().and_then(ButtonAction::parse).unwrap_or(ButtonAction::Key),
        command: get("command").unwrap_or_default(),
        overlay_actions: get("overlayVisibility")
            .unwrap_or_default()
            .split(';')
            .filter_map(|t| {
                let (id, a) = t.split_once(':')?;
                let id = id.trim().to_lowercase();
                (!id.is_empty()).then_some((id, VisibilityAction::parse(a)?))
            })
            .fold(Vec::new(), |mut v: Vec<(String, VisibilityAction)>, (id, a)| {
                match v.iter_mut().find(|(i, _)| *i == id) {
                    Some(e) => e.1 = a,
                    None => v.push((id, a)),
                }
                v
            }),
        vr_action_set: get("vrActionSet").unwrap_or_default().trim().to_lowercase(),
        vr_action: get("vrAction").unwrap_or_default().trim().to_lowercase(),
    }
}

/// `onSave` of `BUTTON_TEMPLATE`.
fn button_yaml(b: &Button) -> String {
    let actions: Vec<String> = b.overlay_actions.iter().map(|(id, a)| format!("{id}:{}", a.name())).collect();
    format!(
        "BUTTON_TEMPLATE:\n  width: {}\n  height: {}\n  key: {}\n  customizationType: {}\n  color: {}\n  textColor: {}\n  transparentBackground: {}\n  text: {}\n  texturePath: {}\n  world_only: {}\n  actionType: {}\n  command: {}\n  overlayVisibility: {}\n  vrActionSet: {}\n  vrAction: {}\n  hoverColor: {}\n  hoverTexturePath: {}\n",
        b.width,
        b.height,
        quoted(&b.key),
        if b.texture_mode { "TEXTURE" } else { "COLOR" },
        quoted(&color_text(b.color)),
        quoted(&color_text(b.text_color)),
        b.transparent,
        quoted(&b.text),
        quoted(&b.texture),
        b.world_only,
        b.action.name(),
        quoted(&b.command),
        quoted(&actions.join(";")),
        quoted(&b.vr_action_set),
        quoted(&b.vr_action),
        quoted(&b.hover_color.map(color_text).unwrap_or_default()),
        quoted(&b.hover_texture),
    )
}

/// `VROverlayButton.createTemplateOptions`' visibility and pose.
pub fn button_defaults() -> OverlayOptions {
    OverlayOptions {
        visible: true,
        pose: PoseOptions {
            tick: true,
            aimed: false,
            position_anchor: PoseAnchor::Hmd,
            rotation_anchor: PoseAnchor::Hmd,
            offset: Vec3::new(0.0, 0.0, -0.7),
            rotation: Quat::IDENTITY,
            scale: 0.15,
        },
        region: None,
        update_options: None,
        hud_layer: None,
    }
}

impl Overlay {
    /// The built-in overlays; [`all`] adds the HUD pieces.
    pub const ALL: [Overlay; 3] = [Self::Hud, Self::Chat, Self::MovementState];
    pub fn id(self) -> &'static str {
        match self {
            Self::Hud | Self::Piece(_) => "hud",
            Self::Chat => "chat",
            Self::MovementState => "movement_state",
        }
    }
    /// `visor.overlay.<id>.name`; a piece is named by [`name`].
    pub fn label(self) -> &'static str {
        match self {
            Self::Hud | Self::Piece(_) => "visor.overlay.hud.name",
            Self::Chat => "visor.overlay.chat.name",
            Self::MovementState => "visor.overlay.movement_state.name",
        }
    }
    /// The overlay's `createTemplateOptions` / `createOptions` defaults.
    pub fn defaults(self) -> OverlayOptions {
        let euler0 = Quat::IDENTITY;
        let pose = |anchor, offset, rotation, scale| PoseOptions {
            tick: true,
            aimed: false,
            position_anchor: anchor,
            rotation_anchor: anchor,
            offset,
            rotation,
            scale,
        };
        match self {
            Self::Hud | Self::Piece(_) => OverlayOptions {
                visible: true,
                pose: pose(PoseAnchor::Hmd, Vec3::new(0.0, -0.1, -1.2), euler0, 1.0),
                region: Some([0, 0, 0, 0]),
                update_options: None,
                hud_layer: Some(true),
            },
            Self::Chat => OverlayOptions {
                visible: true,
                pose: pose(PoseAnchor::Hmd, Vec3::new(0.392, 0.214, -1.706), euler0, 1.2),
                region: None,
                update_options: Some("TICK"),
                hud_layer: None,
            },
            Self::MovementState => OverlayOptions {
                visible: true,
                pose: pose(
                    PoseAnchor::Offhand,
                    MOVEMENT_STATE_OFFSET,
                    rotation_zyx(MOVEMENT_STATE_EULER),
                    0.05,
                ),
                region: None,
                update_options: None,
                hud_layer: None,
            },
        }
    }
}

/// `VROverlayMovementState`'s default offset and euler turn (x, y, z radians).
pub const MOVEMENT_STATE_OFFSET: Vec3 = Vec3::new(0.06, -0.0178, 0.2628);
pub const MOVEMENT_STATE_EULER: Vec3 = Vec3::new(0.0, std::f32::consts::FRAC_PI_2, 0.0);

/// JOML `rotationZYX(z, y, x)`: x first, then y, then z.
pub fn rotation_zyx(euler: Vec3) -> Quat {
    Quat::from_rotation_z(euler.z) * Quat::from_rotation_y(euler.y) * Quat::from_rotation_x(euler.x)
}

struct State {
    dir: Option<PathBuf>,
    options: [OverlayOptions; 3],
    pieces: Vec<Piece>,
}

static STATE: Mutex<State> = Mutex::new(State {
    dir: None,
    pieces: Vec::new(),
    options: [
        OverlayOptions {
            visible: true,
            pose: PoseOptions {
                tick: true,
                aimed: false,
                position_anchor: PoseAnchor::Hmd,
                rotation_anchor: PoseAnchor::Hmd,
                offset: Vec3::new(0.0, -0.1, -1.2),
                rotation: Quat::IDENTITY,
                scale: 1.0,
            },
            region: Some([0, 0, 0, 0]),
            update_options: None,
            hud_layer: Some(true),
        },
        OverlayOptions {
            visible: true,
            pose: PoseOptions {
                tick: true,
                aimed: false,
                position_anchor: PoseAnchor::Hmd,
                rotation_anchor: PoseAnchor::Hmd,
                offset: Vec3::new(0.392, 0.214, -1.706),
                rotation: Quat::IDENTITY,
                scale: 1.2,
            },
            region: None,
            update_options: Some("TICK"),
            hud_layer: None,
        },
        OverlayOptions {
            visible: true,
            pose: PoseOptions {
                tick: true,
                aimed: false,
                position_anchor: PoseAnchor::Offhand,
                rotation_anchor: PoseAnchor::Offhand,
                offset: MOVEMENT_STATE_OFFSET,
                // rotation_zyx(MOVEMENT_STATE_EULER): a quarter turn about y.
                rotation: Quat::from_xyzw(0.0, std::f32::consts::FRAC_1_SQRT_2, 0.0, std::f32::consts::FRAC_1_SQRT_2),
                scale: 0.05,
            },
            region: None,
            update_options: None,
            hud_layer: None,
        },
    ],
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn slot(s: &mut State, o: Overlay) -> Option<&mut OverlayOptions> {
    match o {
        Overlay::Piece(i) => s.pieces.get_mut(i as usize).map(|p| &mut p.options),
        _ => Some(&mut s.options[Overlay::ALL.iter().position(|&x| x == o).unwrap_or(0)]),
    }
}

/// The options as they stand (a piece that is gone: hidden).
pub fn get(o: Overlay) -> OverlayOptions {
    slot(&mut state(), o).copied().unwrap_or(OverlayOptions { visible: false, ..o.defaults() })
}

/// The built-in overlays, then the HUD pieces.
pub fn all() -> Vec<Overlay> {
    let n = state().pieces.len().min(u8::MAX as usize);
    Overlay::ALL.into_iter().chain((0..n).map(|i| Overlay::Piece(i as u8))).collect()
}

/// A piece's id (its file name).
pub fn piece_id(o: Overlay) -> Option<String> {
    let Overlay::Piece(i) = o else { return None };
    state().pieces.get(i as usize).map(|p| p.id.clone())
}

/// A custom overlay as it stands.
pub fn piece(o: Overlay) -> Option<Piece> {
    let Overlay::Piece(i) = o else { return None };
    state().pieces.get(i as usize).cloned()
}

/// Changes a custom overlay's identity (`OptionsScreenIdentity`: name, description, icon) and
/// saves its file.
pub fn change_identity(o: Overlay, f: impl FnOnce(&mut String, &mut String, &mut String)) {
    let Overlay::Piece(i) = o else { return };
    let mut s = state();
    let Some(p) = s.pieces.get_mut(i as usize) else { return };
    let Piece { name, description, icon, .. } = p;
    f(name, description, icon);
    save_overlay(&s, o);
}

/// A piece's `IDENTITY.name`.
pub fn name(o: Overlay) -> Option<String> {
    let Overlay::Piece(i) = o else { return None };
    state().pieces.get(i as usize).map(|p| p.name.clone())
}

/// An overlay's defaults: a piece has its template's.
fn defaults_in(s: &State, o: Overlay) -> OverlayOptions {
    let template = match o {
        Overlay::Piece(i) => s.pieces.get(i as usize).map(Piece::template),
        _ => None,
    };
    template.and_then(template_options).unwrap_or_else(|| o.defaults())
}

/// An overlay's defaults (`loadDefaults`): its options, and a button's `BUTTON_TEMPLATE`.
pub fn defaults(o: Overlay) -> (OverlayOptions, Option<Button>) {
    let s = state();
    let button = match o {
        Overlay::Piece(i) => s.pieces.get(i as usize).and_then(|p| p.button.as_ref()).map(|_| Button::template()),
        _ => None,
    };
    (defaults_in(&s, o), button)
}

/// Changes an overlay's options and saves its file (`OverlayOptionGroup.save`).
pub fn change(o: Overlay, f: impl FnOnce(&mut OverlayOptions)) {
    let mut s = state();
    let defaults = defaults_in(&s, o);
    let Some(x) = slot(&mut s, o) else { return };
    f(x);
    if !x.pose.scale.is_finite() || x.pose.scale <= 0.0 {
        x.pose.scale = defaults.pose.scale;
    }
    x.pose.rotation = x.pose.rotation.normalize();
    save_overlay(&s, o);
}

/// `loadDefaults` + `save`; a button's `BUTTON_TEMPLATE` too.
pub fn reset(o: Overlay) {
    let defaults = defaults_in(&state(), o);
    change(o, |x| *x = defaults);
    change_button(o, |b| *b = Button::template());
}

/// A button piece's `BUTTON_TEMPLATE`.
pub fn button(o: Overlay) -> Option<Button> {
    let Overlay::Piece(i) = o else { return None };
    state().pieces.get(i as usize)?.button.clone()
}

/// Changes a button piece's `BUTTON_TEMPLATE` and saves its file.
pub fn change_button(o: Overlay, f: impl FnOnce(&mut Button)) {
    let Overlay::Piece(i) = o else { return };
    let mut s = state();
    let Some(b) = s.pieces.get_mut(i as usize).and_then(|p| p.button.as_mut()) else { return };
    f(b);
    b.width = b.width.max(10);
    b.height = b.height.max(10);
    save_overlay(&s, o);
}

/// Whether an overlay id is taken (a built-in's or a custom one's).
pub fn id_taken(id: &str) -> bool {
    Overlay::ALL.iter().any(|o| o.id() == id) || state().pieces.iter().any(|p| p.id == id)
}

/// `CreateOverlayWidgetSet.create`: a new custom overlay `id` named `name` from the `button`,
/// `chat` or `hud` template with its defaults, saved; it goes after the others.
pub fn add_piece(id: &str, name: &str, template: &str) -> Option<Overlay> {
    let mut s = state();
    if s.pieces.len() >= u8::MAX as usize || s.pieces.iter().any(|p| p.id == id) {
        return None;
    }
    let options = template_options(template)?;
    let button = (template == "button").then(Button::template);
    s.pieces.push(Piece { id: id.into(), name: name.into(), options, button, description: String::new(), icon: String::new() });
    let o = Overlay::Piece((s.pieces.len() - 1) as u8);
    save_overlay(&s, o);
    Some(o)
}

/// `OverlayManager.removeOverlay` for a custom overlay: it and its file go.
pub fn remove_piece(o: Overlay) {
    let Overlay::Piece(i) = o else { return };
    let mut s = state();
    if (i as usize) >= s.pieces.len() {
        return;
    }
    let p = s.pieces.remove(i as usize);
    if let Some(dir) = s.dir.as_deref() {
        let _ = std::fs::remove_file(custom_dir(dir).join(format!("{}.yml", p.id)));
    }
}

/// `OverlayOptionsVisibility.setVisibleRuntime`: an overlay (by id) shown or hidden, unsaved.
pub fn set_visible_runtime(id: &str, action: VisibilityAction) {
    let mut s = state();
    let x = match Overlay::ALL.iter().position(|o| o.id() == id) {
        Some(i) => &mut s.options[i],
        None => match s.pieces.iter_mut().find(|p| p.id == id) {
            Some(p) => &mut p.options,
            None => return,
        },
    };
    x.visible = match action {
        VisibilityAction::Show => true,
        VisibilityAction::Hide => false,
        VisibilityAction::Toggle => !x.visible,
    };
}

/// The overlay files' folder: each is read, a missing one written with its defaults (`init`).
pub fn set_dir(dir: PathBuf) {
    let mut s = state();
    s.options = Overlay::ALL.map(Overlay::defaults);
    s.dir = Some(dir.clone());
    for (i, o) in Overlay::ALL.into_iter().enumerate() {
        match std::fs::read_to_string(dir.join(format!("{}.yml", o.id()))) {
            Ok(text) => s.options[i] = parse(o, &text),
            Err(_) => save_overlay(&s, o),
        }
    }
    s.pieces = load_pieces(&custom_dir(&dir));
}

/// `OverlayConfigsManager`'s custom catalog: `overlays/custom/core` beside `built_in/visor`.
fn custom_dir(dir: &std::path::Path) -> PathBuf {
    dir.parent().and_then(|p| p.parent()).unwrap_or(dir).join("custom").join("core")
}

/// The custom catalog's files, by file name.
fn load_pieces(dir: &std::path::Path) -> Vec<Piece> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> =
        entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "yml")).collect();
    files.sort();
    files
        .into_iter()
        .filter_map(|path| {
            let text = std::fs::read_to_string(&path).ok()?;
            let keys = flatten(&text);
            let id = path.file_stem()?.to_string_lossy().into_owned();
            piece_from(id, &keys)
        })
        .take(u8::MAX as usize)
        .collect()
}

/// Writes an overlay's file: a built-in one in its folder, a piece in the custom catalog.
fn save_overlay(s: &State, o: Overlay) {
    let Some(dir) = s.dir.as_deref() else { return };
    let (dir, id, text) = match o {
        Overlay::Piece(i) => {
            let Some(p) = s.pieces.get(i as usize) else { return };
            (custom_dir(dir), p.id.clone(), piece_yaml(p))
        }
        _ => (dir.to_path_buf(), o.id().to_string(), to_yaml(&s.options[Overlay::ALL.iter().position(|&x| x == o).unwrap_or(0)])),
    };
    if let Err(e) = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join(format!("{id}.yml")), text)) {
        log::warn!("Horizon VR: could not save overlay {id}: {e}");
    }
}

/// A custom overlay from its file's keys; None for a template Visor does not have.
fn piece_from(id: String, keys: &[(String, String)]) -> Option<Piece> {
    let get = |k: &str| keys.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
    let template = get("template")?;
    let base = template_options(&template)?;
    let button = (template == "button").then(|| parse_button(keys));
    Some(Piece {
        name: get("IDENTITY.name").filter(|n| !n.is_empty()).unwrap_or_else(|| id.clone()),
        id,
        options: parse_keys(base, keys),
        button,
        description: get("IDENTITY.description").unwrap_or_default(),
        icon: get("IDENTITY.icon").unwrap_or_default(),
    })
}

fn piece_yaml(p: &Piece) -> String {
    let mut out = format!("template: {}\nIDENTITY:\n  name: {}\n", p.template(), quoted(&p.name));
    for (key, v) in [("description", &p.description), ("icon", &p.icon)] {
        if !v.is_empty() {
            out += &format!("  {key}: {}\n", quoted(v));
        }
    }
    out += &to_yaml(&p.options);
    if let Some(b) = &p.button {
        out += &button_yaml(b);
    }
    out
}

/// Replaces the HUD pieces and their files (a preset's custom overlays: the old ones go).
pub fn set_pieces(pieces: Vec<Piece>) {
    let mut s = state();
    if let Some(dir) = s.dir.as_deref() {
        let custom = custom_dir(dir);
        for p in &s.pieces {
            let _ = std::fs::remove_file(custom.join(format!("{}.yml", p.id)));
        }
    }
    s.pieces = pieces;
    for i in 0..s.pieces.len().min(u8::MAX as usize) {
        save_overlay(&s, Overlay::Piece(i as u8));
    }
}

/// Removes the saved resize scales (`OverlayOptionsResizing.loadDefaults`).
pub fn clear_resizing(ids: &[&str]) {
    let Some(dir) = state().dir.clone() else { return };
    for id in ids {
        let _ = std::fs::remove_file(dir.join(format!("{id}.yml")));
    }
}

/// `VRSettingsPresetDefaults`' overlays: every built-in back to its defaults, the custom ones gone.
pub fn apply_defaults() {
    for o in Overlay::ALL {
        reset(o);
    }
    set_pieces(Vec::new());
    clear_resizing(&["keyboard", "game_screen"]);
}

/// `VRSettingsPresetHandHud` (`defaults_hand_hud.yml`): the custom `hud` overlay goes (hidden
/// here, as the HUD is built in), the HUD shows in four pieces on the hands, and the chat and
/// movement state take the preset's (default) poses.
pub fn apply_hand_hud() {
    reset(Overlay::Chat);
    reset(Overlay::MovementState);
    change(Overlay::Hud, |x| x.visible = false);
    set_pieces(HAND_HUD.iter().map(|&(id, name, anchor, offset, q, scale, region)| Piece {
        id: id.to_string(),
        name: name.to_string(),
        options: OverlayOptions {
            visible: true,
            pose: PoseOptions {
                tick: true,
                aimed: false,
                position_anchor: anchor,
                rotation_anchor: anchor,
                offset: Vec3::from_array(offset),
                rotation: Quat::from_array(q).normalize(),
                scale,
            },
            region: Some(region),
            update_options: None,
            hud_layer: Some(false),
        },
        button: None,
        description: String::new(),
        icon: String::new(),
    }).collect());
}

fn indent(text: &str, by: usize) -> String {
    text.lines().map(|l| format!("{:by$}{l}\n", "")).collect()
}

/// `VRPresetSettingsType.OVERLAYS`' serializer: an `overlays:` section with every built-in
/// overlay's file (`built_in.<id>`, the saved resize scales too) and every custom one
/// (`custom.<id>`, with `presets_save_addon_id: core`).
pub fn preset_section() -> String {
    let s = state();
    let mut out = String::from("overlays:\n  built_in:\n");
    for (i, o) in Overlay::ALL.into_iter().enumerate() {
        out += &format!("    {}:\n{}", o.id(), indent(&to_yaml(&s.options[i]), 6));
    }
    if let Some(dir) = s.dir.as_deref() {
        for id in ["keyboard", "game_screen"] {
            if let Some(scale) = std::fs::read_to_string(dir.join(format!("{id}.yml"))).ok().as_deref().and_then(parse_resizing) {
                out += &format!("    {id}:\n      RESIZING:\n        resizing_scale: {scale}\n");
            }
        }
    }
    out += "  custom:\n";
    for p in &s.pieces {
        out += &format!("    {}:\n{}      presets_save_addon_id: core\n", p.id, indent(&piece_yaml(p), 6));
    }
    out
}

/// `VRPresetSettingsType.OVERLAYS`' loader on a preset file's text: each built-in overlay given
/// takes the groups given (`applyData` + `save`), resize scales too; the custom overlays all go
/// and the preset's come in their place. Returns the keyboard's and the
/// menu panel's resize scales it set, for the caller to apply.
pub fn apply_preset_section(text: &str) -> [Option<f32>; 2] {
    let keys = flatten(text);
    let under = |prefix: &str| -> Vec<(String, String)> {
        keys.iter().filter_map(|(k, v)| Some((k.strip_prefix(prefix)?.to_string(), v.clone()))).collect()
    };
    if !keys.iter().any(|(k, _)| k.starts_with("overlays.")) {
        return [None, None];
    }
    for o in Overlay::ALL {
        let own = under(&format!("overlays.built_in.{}.", o.id()));
        if !own.is_empty() {
            let base = get(o);
            change(o, |x| *x = parse_keys(base, &own));
        }
    }
    let scales = ["keyboard", "game_screen"].map(|id| {
        let own = under(&format!("overlays.built_in.{id}."));
        let (_, v) = own.iter().find(|(k, _)| k == "RESIZING.resizing_scale")?;
        let scale: f32 = v.parse().ok().filter(|v: &f32| v.is_finite() && *v > 0.0)?;
        save_resizing_scale(id, scale);
        Some(scale)
    });
    let mut ids: Vec<String> = keys
        .iter()
        .filter_map(|(k, _)| k.strip_prefix("overlays.custom.")?.split('.').next().map(str::to_string))
        .collect();
    ids.dedup();
    let pieces = ids
        .into_iter()
        .filter_map(|id| {
            let own = under(&format!("overlays.custom.{id}."));
            piece_from(id, &own)
        })
        .take(u8::MAX as usize)
        .collect();
    set_pieces(pieces);
    scales
}

/// `defaults_hand_hud.yml`'s HUD pieces: id, name, anchor (position and rotation), offset,
/// quaternion (x, y, z, w), scale, screen region (1920 x 1080 GUI px).
type HandHudPiece = (&'static str, &'static str, PoseAnchor, [f32; 3], [f32; 4], f32, [i32; 4]);
const HAND_HUD: [HandHudPiece; 4] = [
    ("hud_bottom_left", "HUD bottom left", PoseAnchor::MainHand, [-0.065937, 0.0, 0.091181],
        [-0.004446137, -0.7075151, -0.0030576088, 0.7066776], 0.105189, [0, 702, 592, 378]),
    ("hud_bottom_right", "HUD bottom right", PoseAnchor::MainHand, [-0.062125, 0.0, 0.250377],
        [-0.0039494867, -0.7002336, 0.0057066763, 0.7138801], 0.09464324, [1330, 700, 590, 380]),
    ("hud_health", "HUD health", PoseAnchor::Offhand, [0.06, 0.0, 0.124201],
        [0.0050079436, 0.70487696, -0.0038578296, 0.7093015], 0.16178, [592, 702, 735, 378]),
    ("hud_up", "HUD up", PoseAnchor::Offhand, [-0.002988, 0.0646, 0.15578],
        [-0.49044427, 0.49669525, 0.511067, 0.50156635], 0.235427, [0, 0, 1920, 702]),
];

/// `OverlayOptionsResizing.onLoad`: the scale a pinch resize left an overlay at
/// (`RESIZING.resizing_scale` in `<id>.yml`); None if never resized or no folder yet.
pub fn resizing_scale(id: &str) -> Option<f32> {
    let dir = state().dir.clone()?;
    let text = std::fs::read_to_string(dir.join(format!("{id}.yml"))).ok()?;
    parse_resizing(&text)
}

fn parse_resizing(text: &str) -> Option<f32> {
    let (_, v) = flatten(text).into_iter().find(|(k, _)| k == "RESIZING.resizing_scale")?;
    let v: f32 = v.parse().ok()?;
    (v.is_finite() && v > 0.0).then(|| v.clamp(0.0001, 1000.0))
}

/// `stopResizing`: saves the scale (`setResizingScale` + `save`).
pub fn save_resizing_scale(id: &str, scale: f32) {
    if !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let Some(dir) = state().dir.clone() else {
        return;
    };
    let text = format!("RESIZING:\n  resizing_scale: {scale}\n");
    if let Err(e) = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join(format!("{id}.yml")), text)) {
        log::warn!("Horizon VR: could not save overlay {id}: {e}");
    }
}

/// The overlay's YAML, Visor's keys (dotted keys nest).
pub fn to_yaml(o: &OverlayOptions) -> String {
    let p = &o.pose;
    let mut out = format!("VISIBILITY:\n  visible: {}\n", o.visible);
    out += &format!(
        "POSE:\n  tick: {}\n  position:\n    type: {}\n    offset:\n      x: {}\n      y: {}\n      z: {}\n  rotation:\n    type: {}\n    aim: {}\n    quaternion:\n      x: {}\n      y: {}\n      z: {}\n      w: {}\n  scale: {}\n",
        p.tick,
        p.position_anchor.name(),
        p.offset.x,
        p.offset.y,
        p.offset.z,
        p.rotation_anchor.name(),
        p.aimed,
        p.rotation.x,
        p.rotation.y,
        p.rotation.z,
        p.rotation.w,
        p.scale
    );
    if let Some([x, y, w, h]) = o.region {
        out += &format!("SCREEN_REGION:\n  region_x: {x}\n  region_y: {y}\n  region_width: {w}\n  region_height: {h}\n");
    }
    if let Some(u) = o.update_options {
        out += &format!("MISC:\n  update_options: {u}\n");
    }
    if let Some(h) = o.hud_layer {
        out += &format!("GENERAL:\n  is_hud_layer: {h}\n");
    }
    out
}

/// [`flatten`] for preset files read by the client.
pub fn yaml_keys(text: &str) -> Vec<(String, String)> {
    flatten(text)
}

/// Nested YAML maps as dotted keys (`POSE.position.offset.x`), values unquoted.
fn flatten(text: &str) -> Vec<(String, String)> {
    let mut path: Vec<(usize, String)> = Vec::new();
    let mut out = Vec::new();
    for line in text.lines() {
        let content = line.trim_end();
        if content.trim().is_empty() || content.trim_start().starts_with('#') {
            continue;
        }
        let indent = content.len() - content.trim_start().len();
        let Some((key, value)) = content.trim_start().split_once(':') else { continue };
        while path.last().is_some_and(|(i, _)| *i >= indent) {
            path.pop();
        }
        let key = key.trim().trim_matches(['"', '\'']).to_string();
        let value = value.trim();
        let full = path.iter().map(|(_, k)| k.as_str()).chain([key.as_str()]).collect::<Vec<_>>().join(".");
        if value.is_empty() {
            path.push((indent, key));
        } else {
            out.push((full, unquote(value)));
        }
    }
    out
}

/// A YAML scalar without its quotes: `''` in single ones is a quote, `\` in double ones escapes.
fn unquote(value: &str) -> String {
    let inside = |q: char| value.strip_prefix(q).and_then(|v| v.strip_suffix(q));
    if let Some(v) = inside('\'') {
        return v.replace("''", "'");
    }
    let Some(v) = inside('"') else { return value.to_string() };
    let mut chars = v.chars();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' => match chars.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some(c) => c,
                None => break,
            },
            c => c,
        });
    }
    out
}

#[test]
fn vr_visor_yaml_scalars_keep_their_own_quotes() {
    let got = yaml_keys("a: 'the dogs'''\nb: \"say \\\"hi\\\"\"\nc: ''\nd: 1.5\ne:\n  f: x\n");
    let got: Vec<_> = got.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    assert_eq!(got, [("a", "the dogs'"), ("b", "say \"hi\""), ("c", ""), ("d", "1.5"), ("e.f", "x")]);
}

/// `onLoad` of each group over the overlay's defaults; a missing key keeps Visor's fallback.
pub fn parse(o: Overlay, text: &str) -> OverlayOptions {
    parse_keys(o.defaults(), &flatten(text))
}

/// `onLoad` of each group present in `keys` over `opts` (`Config.applyData`: a group given
/// replaces that group, the rest stay).
fn parse_keys(mut opts: OverlayOptions, keys: &[(String, String)]) -> OverlayOptions {
    let get = |k: &str| keys.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str());
    let float = |k: &str, d: f32| get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
    let flag = |k: &str| get(k).is_some_and(|v| v.eq_ignore_ascii_case("true"));
    if keys.iter().any(|(k, _)| k.starts_with("VISIBILITY.")) {
        opts.visible = get("VISIBILITY.visible").is_none_or(|v| v.eq_ignore_ascii_case("true"));
    }
    if keys.iter().any(|(k, _)| k.starts_with("POSE.")) {
        let p = &mut opts.pose;
        p.tick = flag("POSE.tick");
        p.aimed = flag("POSE.rotation.aim");
        p.position_anchor = get("POSE.position.type").and_then(PoseAnchor::parse).unwrap_or(PoseAnchor::Hmd);
        p.rotation_anchor = get("POSE.rotation.type").and_then(PoseAnchor::parse).unwrap_or(PoseAnchor::Hmd);
        p.offset = Vec3::new(
            float("POSE.position.offset.x", 0.0),
            float("POSE.position.offset.y", 0.0),
            float("POSE.position.offset.z", 0.0),
        );
        if get("POSE.rotation.quaternion.w").is_some() {
            let q = Quat::from_xyzw(
                float("POSE.rotation.quaternion.x", 0.0),
                float("POSE.rotation.quaternion.y", 0.0),
                float("POSE.rotation.quaternion.z", 0.0),
                float("POSE.rotation.quaternion.w", 1.0),
            );
            if q.length_squared() > 0.0 && q.is_finite() {
                p.rotation = q.normalize();
            }
        }
        let scale = float("POSE.scale", 1.0);
        p.scale = if scale <= 0.0 || !scale.is_finite() { 1.0 } else { scale };
    }
    if opts.region.is_some() && keys.iter().any(|(k, _)| k.starts_with("SCREEN_REGION.")) {
        let int = |k: &str| get(k).and_then(|v| v.parse().ok()).unwrap_or(0);
        opts.region = Some([
            int("SCREEN_REGION.region_x"),
            int("SCREEN_REGION.region_y"),
            int("SCREEN_REGION.region_width"),
            int("SCREEN_REGION.region_height"),
        ]);
    }
    // `PropertyBool.onLoad`: a missing value keeps its default (true).
    if opts.hud_layer.is_some() && keys.iter().any(|(k, _)| k.starts_with("GENERAL.")) {
        opts.hud_layer = Some(get("GENERAL.is_hud_layer").is_none_or(|v| v.eq_ignore_ascii_case("true")));
    }
    if opts.update_options.is_some() {
        opts.update_options = match get("MISC.update_options") {
            Some(v) if v.eq_ignore_ascii_case("TICK") => Some("TICK"),
            Some(v) if v.eq_ignore_ascii_case("FRAME") => Some("FRAME"),
            Some(_) => Some("OFF"),
            None => opts.update_options,
        };
    }
    opts
}

/// A region as shown for editing: zero width or height is the whole GUI (`loadDefaults`).
pub fn region_shown(region: [i32; 4]) -> [i32; 4] {
    if region[2] <= 0 || region[3] <= 0 { [0, 0, GUI_PX[0], GUI_PX[1]] } else { region }
}

/// `OverlayOptionsScreenRegion.setRegionX/Y/Width/Height` (`axis` 0..4) on the GUI's 1920x1080:
/// x and y inside it, width and height at least 1 and inside it from there.
pub fn region_set(region: [i32; 4], axis: usize, value: i32) -> [i32; 4] {
    let [mut x, mut y, mut w, mut h] = region_shown(region);
    let [sw, sh] = GUI_PX;
    match axis {
        0 => {
            x = value.clamp(0, sw);
            w = w.clamp(1, (sw - x).max(1));
        }
        1 => {
            y = value.clamp(0, sh);
            h = h.clamp(1, (sh - y).max(1));
        }
        2 => w = value.clamp(1, (sw - x).max(1)),
        _ => h = value.clamp(1, (sh - y).max(1)),
    }
    [x, y, w, h]
}

/// `VROverlayHelper.applyPose` in the room: the anchor's pose (headset, a hand's grip else aim,
/// or none), the offset turned with it, the turn after the anchor's (or aimed from the anchor
/// at the overlay, `anchorRotationAim`). None while an anchor hand is not tracked.
pub fn place(pose: &PoseOptions, hmd: (Vec3, Quat), hands: [Option<(Vec3, Quat)>; 2]) -> Option<(Vec3, Quat)> {
    let anchor = |a: PoseAnchor| -> Option<Option<(Vec3, Quat)>> {
        match a {
            PoseAnchor::None => Some(None),
            PoseAnchor::Hmd => Some(Some(hmd)),
            PoseAnchor::MainHand => hands[0].map(Some),
            PoseAnchor::Offhand => hands[1].map(Some),
        }
    };
    let pos = match anchor(pose.position_anchor)? {
        None => pose.offset,
        Some((at, turn)) => at + turn * pose.offset,
    };
    let rot = match anchor(pose.rotation_anchor)? {
        None => pose.rotation,
        Some((at, turn)) if pose.aimed => {
            let to = pos - at;
            let len = to.length();
            if len < 1.0e-6 {
                turn * pose.rotation
            } else {
                let pitch = (to.y / len).clamp(-1.0, 1.0).asin();
                let yaw = std::f32::consts::PI + to.x.atan2(to.z);
                Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch) * pose.rotation
            }
        }
        Some((_, turn)) => turn * pose.rotation,
    };
    Some((pos, rot))
}

/// `stopDragging`: the offsets that keep an overlay where it was let go, from its anchors.
pub fn offsets_at(pose: &PoseOptions, at: (Vec3, Quat), hmd: (Vec3, Quat), hands: [Option<(Vec3, Quat)>; 2]) -> Option<(Vec3, Quat)> {
    let anchor = |a: PoseAnchor| -> Option<(Vec3, Quat)> {
        match a {
            PoseAnchor::None => Some((Vec3::ZERO, Quat::IDENTITY)),
            PoseAnchor::Hmd => Some(hmd),
            PoseAnchor::MainHand => hands[0],
            PoseAnchor::Offhand => hands[1],
        }
    };
    let (p, pt) = anchor(pose.position_anchor)?;
    let offset = pt.inverse() * (at.0 - p);
    let rotation = if pose.aimed {
        pose.rotation
    } else {
        let (_, rt) = anchor(pose.rotation_anchor)?;
        (rt.inverse() * at.1).normalize()
    };
    Some((offset, rotation))
}

/// `VROverlayHUD.updateRegionTargetFromSource`: the part of a `size` picture the HUD quad
/// shows, `[x, y, w, h]` from the top left, clamped as Visor does. A zero width or height is the
/// whole picture (Visor's default, written once the GUI size is known).
pub fn crop(region: Option<[i32; 4]>, size: [u32; 2]) -> [i32; 4] {
    let (gw, gh) = (GUI_PX[0], GUI_PX[1]);
    let [x, y, w, h] = match region {
        Some([x, y, w, h]) if w > 0 && h > 0 => {
            let rx = x.clamp(0, gw);
            let ry = y.clamp(0, gh);
            [rx, ry, w.min(gw - rx).max(1), h.min(gh - ry).max(1)]
        }
        _ => return [0, 0, size[0] as i32, size[1] as i32],
    };
    // Visor's GUI target is 1920 x 1080; Horizon's picture is too, but with HDR output.
    let (sx, sy) = (size[0] as f32 / gw as f32, size[1] as f32 / gh as f32);
    let px = |v: i32, s: f32| (v as f32 * s).round() as i32;
    let (cx, cy) = (px(x, sx).min(size[0] as i32 - 1).max(0), px(y, sy).min(size[1] as i32 - 1).max(0));
    [cx, cy, px(w, sx).clamp(1, size[0] as i32 - cx), px(h, sy).clamp(1, size[1] as i32 - cy)]
}

/// `VRGuiManagerImpl`'s GUI framebuffer, the space SCREEN_REGION is in.
pub const GUI_PX: [i32; 2] = [1920, 1080];

/// `VROverlayDemo.movingPosOffset`: where a carried overlay sits from the carrying hand.
pub const MOVE_OFFSET: Vec3 = Vec3::new(0.0, 0.0, -0.3);
/// `teleportToHMD`'s offset from the head.
pub const VIEW_OFFSET: Vec3 = Vec3::new(0.0, -0.5, -0.6);

/// `startMovingByAnchor`: the hand that carries it, the one its position is not anchored to.
pub fn move_anchor(pose: &PoseOptions) -> PoseAnchor {
    if pose.position_anchor == PoseAnchor::MainHand { PoseAnchor::Offhand } else { PoseAnchor::MainHand }
}

/// The pose of an overlay carried by `hand` (`setForcedAnchor`).
pub fn carried(pose: &PoseOptions, hand: PoseAnchor) -> PoseOptions {
    PoseOptions {
        aimed: false,
        position_anchor: hand,
        rotation_anchor: hand,
        offset: MOVE_OFFSET,
        rotation: Quat::IDENTITY,
        ..*pose
    }
}

/// `teleportToHMD`: in front of and below the head, aimed at it.
pub fn in_view(pose: &PoseOptions) -> PoseOptions {
    PoseOptions {
        aimed: true,
        position_anchor: PoseAnchor::Hmd,
        rotation_anchor: PoseAnchor::Hmd,
        offset: VIEW_OFFSET,
        rotation: Quat::IDENTITY,
        ..*pose
    }
}

/// `applyNewOffset`: the options' offsets that put the overlay at `at` (an aimed one gets no
/// extra rotation). None while an anchor is not tracked.
pub fn apply_at(pose: &PoseOptions, at: (Vec3, Quat), hmd: (Vec3, Quat), hands: [Option<(Vec3, Quat)>; 2]) -> Option<PoseOptions> {
    let (offset, rotation) = offsets_at(pose, at, hmd, hands)?;
    Some(PoseOptions { offset, rotation: if pose.aimed { Quat::IDENTITY } else { rotation }, ..*pose })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vr_overlay_presets_hand_hud_then_defaults() {
        let _files = FILES.lock().unwrap_or_else(|e| e.into_inner());
        let root = std::env::temp_dir().join(format!("horizon-vr-presets-{}", std::process::id()));
        let dir = root.join("built_in").join("visor");
        set_dir(dir.clone());
        apply_hand_hud();
        // Reloaded from the files: the HUD hidden, four pieces on the hands.
        set_dir(dir.clone());
        assert!(!get(Overlay::Hud).visible);
        assert_eq!(all().len(), 7);
        assert_eq!(name(Overlay::Piece(2)).as_deref(), Some("HUD health"));
        let health = get(Overlay::Piece(2));
        assert_eq!(health.region, Some([592, 702, 735, 378]));
        assert_eq!(health.pose.position_anchor, PoseAnchor::Offhand);
        apply_defaults();
        set_dir(dir);
        assert!(get(Overlay::Hud).visible);
        assert_eq!(all().len(), 3);
        let _ = std::fs::remove_dir_all(root);
    }

    /// The preset tests share the overlay state and files.
    static FILES: Mutex<()> = Mutex::new(());

    #[test]
    fn vr_overlay_preset_section_round_trips() {
        let _files = FILES.lock().unwrap_or_else(|e| e.into_inner());
        let root = std::env::temp_dir().join(format!("horizon-vr-preset-section-{}", std::process::id()));
        let dir = root.join("built_in").join("visor");
        set_dir(dir.clone());
        apply_hand_hud();
        change(Overlay::Chat, |x| x.pose.scale = 0.7);
        let saved = preset_section();
        apply_defaults();
        assert_eq!(all().len(), 3);
        apply_preset_section(&format!("name: x
{saved}"));
        assert_eq!(all().len(), 7);
        assert!(!get(Overlay::Hud).visible);
        assert!((get(Overlay::Chat).pose.scale - 0.7).abs() < 1e-6);
        assert_eq!(get(Overlay::Piece(3)).region, Some([0, 0, 1920, 702]));
        // A preset without an overlays section changes nothing.
        assert_eq!(apply_preset_section("general:
  vr.seated: true
"), [None, None]);
        assert_eq!(all().len(), 7);
        apply_defaults();
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn vr_overlay_button_template_round_trips() {
        let mut b = Button::template();
        b.text = "It's: a key".into();
        b.hover_color = Some([1, 2, 3]);
        b.action = ButtonAction::OverlayVisibility;
        b.overlay_actions = vec![("chat".into(), VisibilityAction::Toggle), ("hud".into(), VisibilityAction::Hide)];
        b.texture = "minecraft:textures/item/apple.png".into();
        let p = Piece {
            id: "b".into(),
            name: "My: button".into(),
            options: button_defaults(),
            button: Some(b),
            description: "Jumps".into(),
            icon: "visor:icon.png".into(),
        };
        let back = piece_from("b".into(), &flatten(&piece_yaml(&p))).unwrap();
        assert_eq!(back, p);
        // The chat template: its options group and poses, no region; an unknown one is dropped.
        let chat = Piece { button: None, options: Overlay::Chat.defaults(), ..p };
        assert_eq!(chat.template(), "chat");
        assert_eq!(piece_from("b".into(), &flatten(&piece_yaml(&chat))), Some(chat));
        assert_eq!(piece_from("b".into(), &flatten("template: other\n")), None);
        // Visor's fallbacks, a transparent colour, and the button in the middle of 200x200.
        let b = parse_button(&flatten("BUTTON_TEMPLATE:\n  color: '#11223300'\n  width: 3\n  overlayVisibility: 'chat:SHOW;x:BAD'\n"));
        assert_eq!((b.width, b.text.as_str(), b.transparent, b.color), (10, "E", true, [0x11, 0x22, 0x33]));
        assert_eq!(b.overlay_actions, vec![("chat".to_string(), VisibilityAction::Show)]);
        assert_eq!((b.bounds(), b.fill(false), b.fill(true)), ([95, 70, 10, 60], None, None));
        assert_eq!(parse_color("10, 20, 30"), Some([10, 20, 30, 255]));
        // General's HUD layer: the HUD template only, true unless saved false.
        assert_eq!(parse(Overlay::Hud, "GENERAL:\n  is_hud_layer: false\n").hud_layer, Some(false));
        assert_eq!(parse(Overlay::Hud, "VISIBILITY:\n  visible: true\n").hud_layer, Some(true));
        assert_eq!(parse(Overlay::Chat, "GENERAL:\n  is_hud_layer: false\n").hud_layer, None);
        // The region editor's clamps.
        assert_eq!(region_set([0, 0, 0, 0], 0, 1900), [1900, 0, 20, 1080]);
        assert_eq!(region_set([100, 0, 500, 50], 2, 5000), [100, 0, 1820, 50]);
        assert_eq!(region_set([100, 1000, 500, 50], 3, 0), [100, 1000, 500, 1]);
    }

    #[test]
    fn vr_overlay_resizing_scale_parses() {
        assert_eq!(parse_resizing("RESIZING:
  resizing_scale: 0.75
"), Some(0.75));
        assert_eq!(parse_resizing("RESIZING: {}
"), None);
        assert_eq!(parse_resizing("RESIZING:
  resizing_scale: -1
"), None);
    }

    #[test]
    fn vr_overlay_hud_region_crops_like_visor() {
        assert_eq!(crop(Some([0, 0, 0, 0]), [1920, 1080]), [0, 0, 1920, 1080]);
        assert_eq!(crop(Some([592, 702, 735, 378]), [1920, 1080]), [592, 702, 735, 378]);
        assert_eq!(crop(Some([1800, 1000, 735, 378]), [1920, 1080]), [1800, 1000, 120, 80]);
        assert_eq!(crop(Some([5000, -3, 10, 10]), [1920, 1080]), [1919, 0, 1, 10]);
        // A half-size window: the same part of the screen.
        assert_eq!(crop(Some([592, 702, 735, 378]), [960, 540]), [296, 351, 368, 189]);
    }

    #[test]
    fn vr_overlay_carry_then_apply_stays_put() {
        let hmd = (Vec3::new(0.0, 1.6, 0.0), Quat::from_rotation_y(0.4));
        let hands = [Some((Vec3::new(0.3, 1.0, -0.2), Quat::from_rotation_x(-0.7))), Some((Vec3::new(-0.3, 1.0, -0.2), Quat::IDENTITY))];
        let pose = Overlay::Chat.defaults().pose;
        let hand = move_anchor(&pose);
        let at = place(&carried(&pose, hand), hmd, hands).unwrap();
        let new = apply_at(&pose, at, hmd, hands).unwrap();
        let back = place(&new, hmd, hands).unwrap();
        assert!(back.0.distance(at.0) < 1.0e-4);
        if !pose.aimed {
            assert!(back.1.angle_between(at.1) < 1.0e-3);
        }
    }

    #[test]
    fn vr_overlay_options_yaml_round_trips() {
        for o in Overlay::ALL {
            let mut opts = o.defaults();
            opts.visible = false;
            opts.pose.offset = Vec3::new(0.25, -0.5, -1.0);
            opts.pose.rotation = rotation_zyx(Vec3::new(0.1, 0.2, 0.3));
            opts.pose.aimed = true;
            opts.pose.position_anchor = PoseAnchor::MainHand;
            let back = parse(o, &to_yaml(&opts));
            assert_eq!(back.visible, false);
            assert_eq!(back.pose.position_anchor, PoseAnchor::MainHand);
            assert!(back.pose.aimed);
            assert!((back.pose.offset - opts.pose.offset).length() < 1e-6);
            assert!(back.pose.rotation.dot(opts.pose.rotation).abs() > 0.99999);
        }
        let fresh = Overlay::ALL.map(Overlay::defaults);
        let s = STATE.lock().unwrap_or_else(|e| e.into_inner());
        if s.dir.is_none() {
            for (a, b) in s.options.iter().zip(fresh) {
                assert!(a.pose.rotation.dot(b.pose.rotation).abs() > 0.99999 && a.pose.offset == b.pose.offset);
            }
        }
    }

    #[test]
    fn vr_overlay_drag_offsets_place_it_back() {
        let pose = Overlay::Hud.defaults().pose;
        let hmd = (Vec3::new(0.1, 1.6, 0.2), Quat::from_rotation_y(0.7));
        let at = (Vec3::new(0.5, 1.2, -0.9), Quat::from_rotation_x(0.3));
        let (offset, rotation) = offsets_at(&pose, at, hmd, [None; 2]).unwrap();
        let moved = PoseOptions { offset, rotation, ..pose };
        let (pos, rot) = place(&moved, hmd, [None; 2]).unwrap();
        assert!((pos - at.0).length() < 1e-5 && rot.dot(at.1).abs() > 0.99999);
    }
}
