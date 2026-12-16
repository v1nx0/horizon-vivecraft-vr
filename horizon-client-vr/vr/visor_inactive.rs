//! Visor's `VRInactiveScreen` (VisorModStudio/Visor, MPL-2.0): with VR running in Visor Mode
//! and the headset showing nothing of ours for 2 seconds (taken off), the window says so, with
//! an Exit VR mode button. It closes back to the screen it covered once the headset shows again.

use super::{Game, Screen};
use horizon_client::{Result, hud::HudBatch, text::Text, ui};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const ICON_W: f32 = 64.0;
const ICON_H: f32 = 36.0;
const BUTTON_W: f32 = 200.0;
const BUTTON_H: f32 = 20.0;
const GAP: f32 = 12.0;
/// `INACTIVE_SCREEN_DELAY_TICKS`: 40 ticks.
const DELAY: Duration = Duration::from_secs(2);

/// Since when the headset has been hidden, and the screen the inactive screen covered.
static STATE: Mutex<(Option<Instant>, Option<Screen>)> = Mutex::new((None, None));

/// `VRInactiveScreen.init`: the icon's top, the title's top and the button's position.
fn layout(w: f32, h: f32, title_h: f32) -> (f32, f32, (f32, f32)) {
    let icon_y = ((h - ICON_H - GAP - title_h - GAP - BUTTON_H) / 2.0).floor();
    let title_y = icon_y + ICON_H + GAP;
    (icon_y, title_y, (((w - BUTTON_W) / 2.0).floor(), title_y + title_h + GAP))
}

impl Game<'_> {
    /// `VisorState.updateInactiveScreen`, each frame.
    pub(crate) fn visor_inactive_frame(&mut self) {
        self.visor_fullscreen_warning();
        if horizon_vr::take_broke() {
            super::visor_title::show_error();
            if self.player.is_some() && let Err(e) = self.close_world() {
                log::error!("Horizon VR: leaving the world: {e}");
            }
        }
        let hidden = super::vr_settings::vr_settings().visor && horizon_vr::session_hidden();
        let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
        if !hidden {
            st.0 = None;
            if self.screen == Screen::VisorInactive {
                let back = st.1.take().unwrap_or(Screen::Playing);
                drop(st);
                self.set_screen(back);
            }
            return;
        }
        let since = *st.0.get_or_insert_with(Instant::now);
        if since.elapsed() < DELAY || self.screen == Screen::VisorInactive {
            return;
        }
        st.1 = Some(self.screen);
        drop(st);
        self.set_screen(Screen::VisorInactive);
        self.capture(false);
    }

    pub(super) fn draw_visor_inactive(&mut self, batch: &mut HudBatch) {
        let title = Text::translate("visor.screen.vr_inactive.title", &[]);
        horizon_client::widgets::begin_screen(|| {
            horizon_client::widgets::ScreenInfo::new("visor_inactive", title.plain())
        });
        let atlas = &self.gui.atlas;
        let (w, h) = (batch.width, batch.height);
        batch.fill(atlas, 0.0, 0.0, w, h, 0xFF00_0000);
        let lines = super::visor_settings::wrap(atlas, &title.plain(), w - 40.0);
        let (icon_y, title_y, (bx, by)) = layout(w, h, lines.len() as f32 * 9.0);
        batch.sprite_scaled(atlas, "horizon/visor/icon_headset", ((w - ICON_W) / 2.0).floor(), icon_y, ICON_W, ICON_H, u32::MAX);
        for (i, line) in lines.iter().enumerate() {
            let tw = HudBatch::text_width(atlas, line);
            batch.text(atlas, line, ((w - tw) / 2.0).floor(), title_y + i as f32 * 9.0, u32::MAX, false);
        }
        let label = Text::translate("visor.screen.vr_inactive.button.exit_vr", &[]);
        let hover = ui::hovered(self.cursor, bx, by, BUTTON_W, BUTTON_H);
        ui::button(batch, atlas, bx, by, BUTTON_W, BUTTON_H, &label, true, hover);
    }

    pub(super) fn visor_inactive_click(&mut self) -> Result<()> {
        let (w, h) = self.gui_size();
        let title = Text::translate("visor.screen.vr_inactive.title", &[]).plain();
        let lines = super::visor_settings::wrap(&self.gui.atlas, &title, w - 40.0).len();
        let (_, _, (bx, by)) = layout(w, h, lines as f32 * 9.0);
        if !ui::hovered(self.cursor, bx, by, BUTTON_W, BUTTON_H) {
            return Ok(());
        }
        self.audio.play_button_click();
        // `exitVR`: leave the world ("VR disabled"), else back to the covered screen; VR off.
        let back = STATE.lock().unwrap_or_else(|e| e.into_inner()).1.take();
        super::vr_settings::set_play_mode(0);
        horizon_vr::stop();
        self.settings.save(&Self::options_path());
        if self.player.is_some() {
            self.close_world()?;
        } else {
            self.set_screen(back.unwrap_or(Screen::Playing));
        }
        Ok(())
    }
}

#[test]
fn vr_visor_inactive_layout_centres_the_column() {
    // 480x270: (270 - 36 - 12 - 9 - 12 - 20) / 2 = 90.
    let (icon, title, button) = layout(480.0, 270.0, 9.0);
    assert_eq!((icon, title, button), (90.0, 138.0, (140.0, 159.0)));
}
