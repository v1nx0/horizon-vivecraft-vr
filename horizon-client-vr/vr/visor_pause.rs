//! Visor's `VRPauseMenuScreen` (VisorModStudio/Visor, MPL-2.0): the controller's menu button opens
//! it in a world, in Visor Mode with VR running. Three tabs (Main, Commands for a game master,
//! Tools) over a 204 px column, and Disconnect / Return to Menu at the bottom.

use super::{Game, Screen};
use horizon_client::{Result, debug_keys::DebugAction, hud::HudBatch, text::Text, ui};
use std::sync::atomic::{AtomicU8, Ordering};

const COLUMN_W: f32 = 204.0;
const BTN_H: f32 = 20.0;
const GAP: f32 = 4.0;
const BTN_HALF: f32 = (COLUMN_W - 4.0) / 2.0;
const TAB_W: f32 = 65.0; // (COLUMN_W - 8) / 3, int
const BTN_QUARTER: f32 = 48.0; // (COLUMN_W - 3 * GAP) / 4
const BTN_THIRD: f32 = 65.0; // (COLUMN_W - 2 * GAP) / 3, int
const LABEL_H: f32 = 11.0;
const SECTION_GAP: f32 = 6.0;
const ACCENT: u32 = 0xFF6A_E3EA;
const DIVIDER: u32 = 0xFF55_5555;
/// `batch.fill` takes the batch's packed RGBA; text takes ARGB.
fn fill_color(argb: u32) -> u32 {
    horizon_client::hud_layout::abgr(argb)
}

/// The tab shown: 0 Main, 1 Commands, 2 Tools (kept while the screen closes, as Visor's field is
/// per screen object; a reopened screen starts on Main).
static TAB: AtomicU8 = AtomicU8::new(0);

const TABS: [&str; 3] = [
    "visor.screen.pause_menu.tab.main",
    "visor.screen.pause_menu.tab.commands",
    "visor.screen.pause_menu.tab.tools",
];

/// One button: x, y, width, its label (a key, or `None` for the height row's live label), the
/// action, and whether it can be pressed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Btn {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub key: Option<&'static str>,
    pub id: u8,
    pub active: bool,
}

/// The screen's layout: its buttons, the section headers (Commands), and where the title sits.
#[derive(Debug)]
pub(super) struct Layout {
    pub buttons: Vec<Btn>,
    pub sections: Vec<(f32, f32, &'static str)>,
    pub top: f32,
}

/// `VRPauseMenuScreen.totalColumnHeight`.
fn column_height(tab: u8) -> f32 {
    let content = match tab {
        1 => 3.0 * LABEL_H + 4.0 * (BTN_H + GAP) + 2.0 * SECTION_GAP,
        2 => 2.0 * (BTN_H + GAP),
        _ => 3.0 * (BTN_H + GAP),
    };
    9.0 + 16.0 + BTN_H + 6.0 + content + 6.0 + BTN_H
}

/// `VRPauseMenuScreen.init`: the tab buttons (ids 0-2; Commands only for a game master), the
/// tab's buttons, then the leave button (id 50, `menu.disconnect` on a server).
pub(super) fn layout(w: f32, h: f32, tab: u8, gamemaster: bool, remote: bool) -> Layout {
    let tab = if tab == 1 && !gamemaster { 0 } else { tab };
    let cx = (w / 2.0).floor();
    let top = (h / 2.0).floor() - (column_height(tab) / 2.0).floor();
    let left = cx - COLUMN_W / 2.0;
    let right = left + BTN_HALF + GAP;
    let mut buttons = Vec::new();
    let mut sections = Vec::new();
    let mut b = |x: f32, y: f32, w: f32, key: Option<&'static str>, id: u8, active: bool| {
        buttons.push(Btn { x, y, w, key, id, active })
    };
    let mut y = top + 9.0 + 16.0;
    for (i, key) in TABS.iter().enumerate() {
        if i == 1 && !gamemaster {
            continue;
        }
        b(left + i as f32 * (TAB_W + 4.0), y, TAB_W, Some(key), i as u8, usize::from(tab) != i);
    }
    y += BTN_H + GAP + 2.0;
    let k = |s: &'static str| Some(s);
    match tab {
        1 => {
            sections.push((left, y, "visor.screen.pause_menu.section.game_mode"));
            y += LABEL_H;
            b(left, y, BTN_HALF, k("visor.screen.pause_menu.button.survival"), 20, true);
            b(right, y, BTN_HALF, k("visor.screen.pause_menu.button.creative"), 21, true);
            y += BTN_H + GAP;
            b(left, y, BTN_HALF, k("visor.screen.pause_menu.button.spectator"), 22, true);
            b(right, y, BTN_HALF, k("visor.screen.pause_menu.button.adventure"), 23, true);
            y += BTN_H + GAP + SECTION_GAP;
            sections.push((left, y, "visor.screen.pause_menu.section.time"));
            y += LABEL_H;
            for (i, key) in ["dawn", "noon", "dusk", "night"].iter().enumerate() {
                let key: &'static str = match *key {
                    "dawn" => "visor.screen.pause_menu.button.dawn",
                    "noon" => "visor.screen.pause_menu.button.noon",
                    "dusk" => "visor.screen.pause_menu.button.dusk",
                    _ => "visor.screen.pause_menu.button.night",
                };
                b(left + i as f32 * (BTN_QUARTER + GAP), y, BTN_QUARTER, Some(key), 24 + i as u8, true);
            }
            y += BTN_H + GAP + SECTION_GAP;
            sections.push((left, y, "visor.screen.pause_menu.section.weather"));
            y += LABEL_H;
            for (i, key) in [
                "visor.screen.pause_menu.button.clear",
                "visor.screen.pause_menu.button.rain",
                "visor.screen.pause_menu.button.thunder",
            ]
            .into_iter()
            .enumerate()
            {
                b(left + i as f32 * (BTN_THIRD + GAP), y, BTN_THIRD, Some(key), 28 + i as u8, true);
            }
            y += BTN_H + GAP;
        }
        2 => {
            b(left, y, BTN_HALF, k("visor.screen.pause_menu.button.hitboxes"), 40, true);
            b(right, y, BTN_HALF, k("visor.screen.pause_menu.button.chunk_borders"), 41, true);
            y += BTN_H + GAP;
            b(left, y, BTN_HALF, k("visor.screen.pause_menu.button.reload_chunks"), 42, true);
            b(right, y, BTN_HALF, k("visor.screen.pause_menu.button.clear_chat"), 43, true);
            y += BTN_H + GAP;
        }
        _ => {
            b(left, y, BTN_HALF, k("visor.screen.pause_menu.button.inventory"), 10, true);
            b(right, y, BTN_HALF, None, 11, true);
            y += BTN_H + GAP;
            b(left, y, BTN_HALF, k("visor.screen.pause_menu.button.keyboard"), 12, true);
            b(right, y, BTN_HALF, k("visor.screen.pause_menu.button.chat"), 13, true);
            y += BTN_H + GAP;
            b(left, y, BTN_HALF, k("visor.screen.pause_menu.button.pause_menu"), 14, true);
            b(right, y, BTN_HALF, k("visor.screen.pause_menu.button.vr_settings"), 15, true);
            y += BTN_H + GAP;
        }
    }
    y += 4.0;
    b(left, y, COLUMN_W, k(if remote { "menu.disconnect" } else { "menu.returnToMenu" }), 50, true);
    Layout { buttons, sections, top }
}

/// The menu button opens this screen: Visor Mode, VR running, in a world.
pub(crate) fn visor_pause_wanted() -> bool {
    (horizon_vr::pad().is_some() || horizon_vr::sim_mode()) && super::vr_settings::vr_settings().visor
}

impl Game<'_> {
    fn visor_pause_layout(&self, w: f32, h: f32) -> Layout {
        layout(w, h, TAB.load(Ordering::Relaxed), self.gamemaster(), self.remote.is_some())
    }

    /// `ActionMenu.onPress` with no screen open, in a world.
    pub(crate) fn open_visor_pause(&mut self) {
        TAB.store(0, Ordering::Relaxed);
        // `TaskHotBar.setResetData(true)`: the hotbar wheels reset as any screen opens, as its `onClear` does.
        self.pause_focus = None;
        self.set_screen(Screen::VisorPause);
        self.capture(false);
    }

    /// `measureHeightLabel`: the countdown while measuring.
    fn visor_height_label(&self) -> Text {
        match super::vr_height::measure_seconds_left() {
            Some(s) => Text::translate("visor.messages.height_measure_countdown", &[Text::literal(&s.to_string())]),
            None => Text::translate("visor.screen.pause_menu.button.measure_height", &[]),
        }
    }

    pub(super) fn draw_visor_pause(&mut self, batch: &mut HudBatch) {
        self.draw_screen_phase(batch, horizon_client::screen_draw::RenderPhase::Background);
        let title = Text::translate("visor.screen.pause_menu.title", &[]);
        horizon_client::widgets::begin_screen(|| {
            horizon_client::widgets::ScreenInfo::new("visor_pause", title.plain())
        });
        let (w, h) = (batch.width, batch.height);
        let l = self.visor_pause_layout(w, h);
        let atlas = &self.gui.atlas;
        let cx = (w / 2.0).floor();
        let tw = HudBatch::text_width(atlas, &title.plain());
        batch.text(atlas, &title.plain(), cx - (tw / 2.0).floor(), l.top, u32::MAX, true);
        batch.fill(atlas, cx - COLUMN_W / 2.0, l.top + 19.0, COLUMN_W, 1.0, fill_color(DIVIDER));
        let tab = l.buttons.iter().find(|b| b.id < 3 && !b.active).map_or(0.0, |b| b.x);
        batch.fill(atlas, tab, l.top + 23.0, TAB_W, 1.0, fill_color(ACCENT));
        for &(x, y, key) in &l.sections {
            let label = self.translate_with_fallback(key, key);
            let lw = HudBatch::text_width(atlas, &label);
            batch.fill(atlas, x, y + 4.0, 18.0, 1.0, fill_color(DIVIDER));
            batch.fill(atlas, x + 22.0 + lw, y + 4.0, COLUMN_W - 22.0 - lw, 1.0, fill_color(DIVIDER));
            batch.text(atlas, &label, x + 20.0, y, ACCENT, false);
        }
        let height = self.visor_height_label();
        for b in &l.buttons {
            let label = b.key.map_or_else(|| height.clone(), |k| Text::translate(k, &[]));
            let hover = b.active && ui::hovered(self.cursor, b.x, b.y, b.w, BTN_H);
            ui::button(batch, atlas, b.x, b.y, b.w, BTN_H, &label, b.active, hover);
        }
        self.draw_screen_phase(batch, horizon_client::screen_draw::RenderPhase::Foreground);
    }

    pub(super) fn visor_pause_click(&mut self) -> Result<()> {
        let (w, h) = self.gui_size();
        let l = self.visor_pause_layout(w, h);
        let Some(b) = l.buttons.iter().find(|b| b.active && ui::hovered(self.cursor, b.x, b.y, b.w, BTN_H)).copied() else {
            return Ok(());
        };
        self.audio.play_button_click();
        self.visor_pause_action(b.id)
    }

    fn visor_pause_command(&mut self, command: &str) {
        self.handle_chat_input(&format!("/{command}"));
    }

    fn visor_pause_action(&mut self, id: u8) -> Result<()> {
        match id {
            0..=2 => TAB.store(id, Ordering::Relaxed),
            10 => {
                self.set_screen(Screen::Playing);
                self.open_inventory();
            }
            11 => super::vr_height::start_measure(),
            12 => {
                super::vr_keyboard::show();
                // `resetPose`: the keyboard shows afresh in front of the head.
                horizon_vr::set_keyboard_canvas(None);
            }
            13 => {
                self.set_screen(Screen::Playing);
                self.begin_chat_screen("", false);
            }
            14 => {
                self.pause_focus = None;
                self.set_screen(Screen::Paused);
                self.pause_menu = true;
            }
            15 => self.open_visor_settings(),
            20 => self.visor_pause_command("gamemode survival"),
            21 => self.visor_pause_command("gamemode creative"),
            22 => self.visor_pause_command("gamemode spectator"),
            23 => self.visor_pause_command("gamemode adventure"),
            24..=27 => self.visor_pause_command(&format!("time set {}", u32::from(id - 24) * 6000)),
            28 => self.visor_pause_command("weather clear"),
            29 => self.visor_pause_command("weather rain"),
            30 => self.visor_pause_command("weather thunder"),
            40 => _ = self.run_debug_action(DebugAction::ShowHitboxes, false),
            41 => _ = self.run_debug_action(DebugAction::ShowChunkBorders, false),
            42 => _ = self.run_debug_action(DebugAction::ReloadChunks, false),
            43 => _ = self.run_debug_action(DebugAction::ClearChat, false),
            50 => self.close_world()?,
            _ => {}
        }
        Ok(())
    }
}

#[test]
fn vr_visor_pause_layout_matches_visor() {
    // 480x270 GUI: Main is 9+16+20+6+72+6+20 = 149 tall, from 135 - 74 = 61.
    let l = layout(480.0, 270.0, 0, false, false);
    assert_eq!(l.top, 61.0);
    let ids: Vec<u8> = l.buttons.iter().map(|b| b.id).collect();
    assert_eq!(ids, [0, 2, 10, 11, 12, 13, 14, 15, 50]);
    assert_eq!((l.buttons[0].x, l.buttons[0].y), (138.0, 86.0));
    // Tools sits at index 2 even with Commands hidden.
    assert_eq!(l.buttons[1].x, 138.0 + 2.0 * 69.0);
    assert!(!l.buttons[0].active && l.buttons[1].active);
    assert_eq!(l.buttons.last().unwrap().y, 86.0 + 26.0 + 72.0 + 4.0);
    // Commands without permission falls back to Main; with it, three sections and 11 buttons.
    assert_eq!(layout(480.0, 270.0, 1, false, true).buttons.len(), 9);
    let c = layout(480.0, 270.0, 1, true, true);
    assert_eq!(c.sections.len(), 3);
    assert_eq!(c.buttons.iter().filter(|b| (20..=30).contains(&b.id)).count(), 11);
    assert_eq!(c.buttons.last().unwrap().key, Some("menu.disconnect"));
}
