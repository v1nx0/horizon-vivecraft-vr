//! What Visor (VisorModStudio/Visor, MPL-2.0) puts on and over the title screen: `TitleScreenMixin`
//! (the VR mode list, the failed start's notice), `KeybindingsMixin`'s Ctrl+F7 and
//! `VRErrorReportScreen`; and, in the headset, `VROverlayFullscreenWarning`.

use super::{Game, vr_settings};
use horizon_client::{hud::HudBatch, hud::HudAtlas, text::Text, ui};
use std::sync::Mutex;
use std::time::Instant;

const ITEM: f32 = 12.0;
const LIST: [f32; 2] = [76.0, 20.0];

#[derive(Default)]
struct State {
    /// `DropDownListWidget.expanded`.
    open: bool,
    /// The item whose long text scrolls, and since when.
    scrolling: Option<(usize, Instant)>,
    /// `VRErrorReportScreen` is up.
    error: bool,
}

static STATE: Mutex<State> = Mutex::new(State { open: false, scrolling: None, error: false });

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// `VRErrorReportScreen.catchError`: it comes up on the title screen.
pub(crate) fn show_error() {
    state().error = true;
}

/// The VR mode list's corner: right of the menu's second row.
fn list_at(w: f32, h: f32) -> (f32, f32) {
    ((w / 2.0).floor() + 104.0, (h / 4.0).floor() + 72.0)
}

/// `VRErrorReportScreen.init`: the three buttons' left edges and their top.
fn error_buttons(w: f32, h: f32) -> ([f32; 3], f32) {
    let x = ((w - 320.0) / 2.0).trunc();
    ([x, x + 110.0, x + 220.0], h - 32.0)
}

/// How far a long item has scrolled: a second's rest at each end, 50 ms a pixel.
fn scrolled(ms: u128, extra: f32) -> f32 {
    let run = (extra * 50.0) as u128;
    let t = ms % (2000 + run);
    ((t.saturating_sub(1000)).min(run) / 50) as f32
}

fn mode_label(mode: usize) -> Text {
    let name = Text::translate(&format!("visor.options.enums.VRPlayMode.{}", vr_settings::PLAY_MODES[mode]), &[]);
    Text::translate("visor.options.common.vr_play_mode", &[name])
}

/// The longest start of `text` at most `width` wide (`plainSubstrByWidth`).
fn cut<'a>(atlas: &HudAtlas, text: &'a str, width: f32) -> &'a str {
    let mut end = 0;
    for (i, c) in text.char_indices() {
        if HudBatch::text_width(atlas, &text[..i + c.len_utf8()]) > width {
            break;
        }
        end = i + c.len_utf8();
    }
    &text[..end]
}

impl Game<'_> {
    /// Visor's additions show: its mode, launched for VR, on the main title screen.
    fn visor_title_shown(&self) -> bool {
        vr_settings::vr_settings().visor
            && (horizon_vr::requested() || horizon_vr::sim_mode())
            && self.title.as_ref().is_some_and(|t| matches!(t.mode, horizon_client::title::Mode::Main))
    }

    fn visor_set_play_mode(&mut self, mode: u8) {
        vr_settings::set_play_mode(mode);
        self.settings.save(&Self::options_path());
    }

    /// `VRErrorReportScreen`, in the title screen's place; whether it drew.
    pub(crate) fn draw_visor_error(&mut self, batch: &mut HudBatch) -> bool {
        if !state().error {
            return false;
        }
        let atlas = &self.gui.atlas;
        let (w, h) = (batch.width, batch.height);
        batch.fill(atlas, 0.0, 0.0, w, h, 0xFF00_0000);
        let mut centred = |text: &str, y: f32, color: u32| {
            let x = ((w - HudBatch::text_width(atlas, text)) / 2.0).trunc();
            batch.text(atlas, text, x, y, color, color != u32::MAX);
        };
        // The colour is ABGR: 0xFF5555.
        let title = Text::translate("visor.messages.error.generic", &[]).plain();
        centred(&title, 15.0, 0xFF55_55FF);
        let summary = Text::translate("visor.messages.error.summary", &[]).plain();
        for (i, line) in super::visor_settings::wrap(atlas, &summary, w - 40.0).iter().enumerate() {
            centred(line, 40.0 + i as f32 * 9.0, u32::MAX);
        }
        let (xs, y) = error_buttons(w, h);
        for (x, key) in xs.into_iter().zip(["gui.back", "visor.button.open_logs", "visor.button.discord"]) {
            let hover = ui::hovered(self.cursor, x, y, 100.0, 20.0);
            ui::button(batch, atlas, x, y, 100.0, 20.0, &Text::translate(key, &[]), true, hover);
        }
        true
    }

    /// `TitleScreenMixin`: over the title screen's own drawing.
    pub(crate) fn draw_visor_title(&mut self, batch: &mut HudBatch) {
        if !self.visor_title_shown() {
            state().open = false;
            return;
        }
        let atlas = &self.gui.atlas;
        let (w, h) = (batch.width, batch.height);
        let (x, y) = list_at(w, h);
        let mode = usize::from(horizon_vr::play_mode()).min(2);
        let hover = ui::hovered(self.cursor, x, y, LIST[0], LIST[1]);
        ui::button(batch, atlas, x, y, LIST[0], LIST[1], &mode_label(mode), true, hover);
        let mut st = state();
        if st.open {
            let top = y + LIST[1];
            batch.fill(atlas, x, top, LIST[0], 3.0 * ITEM, 0xFF00_0000);
            for i in 0..3 {
                let at = top + i as f32 * ITEM;
                let over = ui::hovered(self.cursor, x, at, LIST[0], ITEM);
                // ABGR: 0x803399FF, 0xC0333333.
                if i == mode {
                    batch.fill(atlas, x, at, LIST[0], ITEM, 0x80FF_9933);
                } else if over {
                    batch.fill(atlas, x, at, LIST[0], ITEM, 0xC033_3333);
                }
                let color = if i == mode { u32::MAX } else { 0xFFCC_CCCC };
                let text = mode_label(i).plain();
                let (width, room) = (HudBatch::text_width(atlas, &text), LIST[0] - 4.0);
                if width <= room {
                    batch.text(atlas, &text, x + ((LIST[0] - width) / 2.0).trunc(), at + 2.0, color, true);
                } else if over {
                    if st.scrolling.is_none_or(|s| s.0 != i) {
                        st.scrolling = Some((i, Instant::now()));
                    }
                    let ms = st.scrolling.map_or(0, |s| s.1.elapsed().as_millis());
                    let off = scrolled(ms, width - room);
                    let start = batch.vertices.len();
                    batch.text(atlas, &text, x + 2.0 - off, at + 2.0, color, true);
                    batch.clip_since(start, x + 2.0, at, x + 2.0 + room, at + ITEM);
                } else {
                    if st.scrolling.is_some_and(|s| s.0 == i) {
                        st.scrolling = None;
                    }
                    batch.text(atlas, cut(atlas, &text, room), x + 2.0, at + 2.0, color, true);
                }
            }
        } else if hover {
            let tip = Text::translate("visor.options.common.vr_play_mode.tooltip", &[]).plain();
            let lines: Vec<Text> =
                super::visor_settings::wrap(atlas, &tip, 170.0).iter().map(|l| Text::literal(l)).collect();
            ui::tooltip(batch, atlas, &lines, self.cursor);
        }
        drop(st);
        if horizon_vr::init_failed() {
            let text = Text::translate("visor.messages.vr_init_failed", &[]).plain();
            let width = HudBatch::text_width(atlas, &text);
            let (bw, bh) = (width + 12.0, 13.0);
            let bx = ((w - bw) / 2.0).trunc();
            // ABGR: 0xFF5DD9FF round 0xE6050B14.
            batch.fill(atlas, bx - 1.0, 1.0, bw + 2.0, bh + 2.0, 0xFFFF_D95D);
            batch.fill(atlas, bx, 2.0, bw, bh, 0xE614_0B05);
            batch.text(atlas, &text, ((w - width) / 2.0).trunc(), 4.0, u32::MAX, true);
        }
    }

    /// A left click on the title screen; whether Visor's parts took it.
    pub(crate) fn visor_title_click(&mut self) -> bool {
        let (w, h) = self.gui_size();
        if state().error {
            let (xs, y) = error_buttons(w, h);
            let Some(k) = xs.iter().position(|x| ui::hovered(self.cursor, *x, y, 100.0, 20.0)) else {
                return true;
            };
            self.audio.play_button_click();
            match k {
                0 => state().error = false,
                1 => {
                    let logs = horizon_client::logging::player_dir().join("logs");
                    if let Err(e) = horizon_client::desktop::open_path(&logs) {
                        log::warn!("Horizon VR: couldn't open {}: {e}", logs.display());
                    }
                }
                _ => {
                    let url = Text::translate("visor.messages.discord_link", &[]).plain();
                    if let Err(e) = horizon_client::desktop::open_uri(&url) {
                        log::warn!("Horizon VR: couldn't open {url}: {e}");
                    }
                }
            }
            return true;
        }
        if !self.visor_title_shown() {
            return false;
        }
        let (x, y) = list_at(w, h);
        let was = std::mem::take(&mut state().open);
        if ui::hovered(self.cursor, x, y, LIST[0], LIST[1]) {
            self.audio.play_button_click();
            state().open = !was;
            return true;
        }
        if was && let Some(i) = (0..3).find(|i| ui::hovered(self.cursor, x, y + LIST[1] + *i as f32 * ITEM, LIST[0], ITEM)) {
            self.audio.play_button_click();
            self.visor_set_play_mode(i as u8);
            return true;
        }
        false
    }

    /// A key on the title screen: Ctrl+F7 goes to the next mode, Escape closes the error screen.
    pub(crate) fn visor_title_key(&mut self, key: winit::keyboard::KeyCode) -> bool {
        use winit::keyboard::KeyCode;
        if state().error {
            if key == KeyCode::Escape {
                state().error = false;
            }
            return true;
        }
        if key != KeyCode::F7 || !self.has_control_down() || !self.visor_title_shown() {
            return false;
        }
        // `VRPlayMode.next`: enabled, world only, disabled.
        self.visor_set_play_mode((horizon_vr::play_mode() + 1) % 3);
        true
    }

    /// `VROverlayFullscreenWarning`: a meter ahead of the head while the window is fullscreen.
    pub(super) fn visor_fullscreen_warning(&mut self) {
        let canvas = horizon_vr::WARNING_CANVAS;
        let fullscreen = vr_settings::vr_settings().visor
            && self.window.as_ref().is_some_and(|w| w.fullscreen().is_some());
        horizon_vr::set_desaturation(fullscreen);
        let Some(poses) = horizon_vr::poses().filter(|_| fullscreen) else {
            super::vr_hotbar::show_canvas(canvas, None);
            return;
        };
        let atlas = &self.gui.atlas;
        let mut batch = HudBatch::scratch(horizon_vr::WHEEL_PX);
        // The text can be wider than 480, the overlay screen's GUI at scale 4: the canvas holds
        // twice as much, at twice the size.
        (batch.scale, batch.width, batch.height) = (2.0, 960.0, 540.0);
        let title = Text::translate("visor.overlay.fullscreen_warning.title", &[]).plain();
        let text = Text::translate("visor.overlay.fullscreen_warning.text", &[]).plain();
        let lines = super::visor_settings::wrap(atlas, &text, 480.0);
        let widest = lines.iter().chain([&title]).map(|l| HudBatch::text_width(atlas, l)).fold(0.0, f32::max).ceil();
        let h = 16.0 + 9.0 * (lines.len() + 1) as f32 + 2.0 * lines.len() as f32;
        let w = h + widest + 8.0;
        let (x, y) = (((960.0 - w) / 2.0).floor(), ((540.0 - h) / 2.0).floor());
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() % 1100) as f32;
        let pulse = ((ms / 1100.0 * std::f32::consts::TAU).sin() + 1.0) * 0.5;
        // ABGR: 0xF0121417, then 0xFFC24A at up to 0x4D.
        batch.fill(atlas, x, y, w, h, 0xF017_1412);
        batch.fill(atlas, x, y, w, h, ((pulse * 77.0) as u32) << 24 | 0x4A_C2FF);
        let icon = h - 8.0;
        let alpha = ((0.45 + 0.55 * pulse) * 255.0) as u32;
        batch.sprite_scaled(atlas, "horizon/visor/settings/warning", x + 4.0, y + 4.0, icon, icon, alpha << 24 | 0xFF_FFFF);
        let tx = x + 8.0 + icon;
        let block = 9.0 + lines.len() as f32 * 11.0;
        let mut ty = y + ((h - block) / 2.0).trunc();
        batch.text(atlas, &title, tx, ty, 0xFFD8_E9F2, false);
        for line in &lines {
            ty += 11.0;
            batch.text(atlas, line, tx, ty, 0xFF9F_AEB6, false);
        }
        use horizon_vr::overlay_options::{PoseAnchor, PoseOptions, place};
        let pose = PoseOptions {
            tick: true,
            aimed: true,
            position_anchor: PoseAnchor::Hmd,
            rotation_anchor: PoseAnchor::Hmd,
            offset: glam::Vec3::new(0.0, 0.0, -1.0),
            rotation: glam::Quat::IDENTITY,
            scale: 0.5,
        };
        let at = place(&pose, (poses.hmd.translation(), poses.hmd.rotation()), [None; 2]);
        // `scale * width / 480`, over a canvas 960 wide.
        let size = horizon_vr::overlay_drag::QUAD_SCALE * pose.scale * 2.0;
        let shown = at.map(|(centre, turn)| (batch, horizon_vr::Wheel { centre, turn, size: [size, size * 9.0 / 16.0] }));
        super::vr_hotbar::show_canvas(canvas, shown);
    }
}

#[test]
fn vr_visor_title_lays_out_like_the_mixin() {
    // 427x240: 213 + 100 + 4, 60 + 48 + 24.
    assert_eq!(list_at(427.0, 240.0), (317.0, 132.0));
    assert_eq!(error_buttons(427.0, 240.0), ([53.0, 163.0, 273.0], 208.0));
    // 10 px too long: rests, 50 ms a pixel, rests.
    assert_eq!([0, 999, 1100, 1500, 2499, 2500].map(|t| scrolled(t, 10.0)), [0.0, 0.0, 2.0, 10.0, 10.0, 0.0]);
}
