//! Visor's player height (VisorModStudio/Visor, MPL-2.0): `PlayerHeightTracker`,
//! `HeightEstimator` and `VRClientSettings.getHeightFactor` / `getCameraOffset`. The full height
//! is measured (or estimated from how high the headset sits while standing still and level),
//! eased toward a tick at a time, and then either scales the world or lifts the camera so the
//! player's eyes sit where a 1.52 m player's would.
use super::vr_settings::{HeightAdjustment, HeightMode, vr_settings};
use std::sync::Mutex;

/// `VRPlayer.DEFAULT_FULL_HEIGHT`.
pub(crate) const DEFAULT_FULL_HEIGHT: f32 = 1.52;
/// `VRClientSettings.MIN_HEIGHT`.
pub(crate) const MIN_HEIGHT: f32 = DEFAULT_FULL_HEIGHT / 4.0;
const MAX: f32 = 2.6;
const BIN: f32 = 0.01;
const BINS: usize = ((MAX - MIN_HEIGHT) / BIN) as usize + 1;
const DECAY: f32 = 0.99988;
const LEVEL_LIMIT: f32 = 0.42;
const DEAD_ZONE: f32 = 0.02;
const STEP_PER_TICK: f32 = 0.01;
const MEASURE_TICKS: i32 = 60;

struct Tracker {
    bins: [f32; BINS],
    mass: f32,
    applied: f32,
    started: bool,
    measure_left: i32,
    /// `getPivotHistory` of the last second (20 ticks), newest last, for averages.
    history: Vec<glam::Vec3>,
    /// `hintShown`: the auto-measure hint was said this session.
    hint_shown: bool,
}

static TRACKER: Mutex<Tracker> = Mutex::new(Tracker {
    bins: [0.0; BINS],
    mass: 0.0,
    applied: DEFAULT_FULL_HEIGHT,
    started: false,
    measure_left: -1,
    history: Vec::new(),
    hint_shown: false,
});

fn lock() -> std::sync::MutexGuard<'static, Tracker> {
    TRACKER.lock().unwrap_or_else(|e| e.into_inner())
}

/// `getFullHeight`: the measured full height, else the default.
pub(crate) fn full_height() -> f32 {
    let h = vr_settings().full_height;
    if h > 0.0 { h } else { DEFAULT_FULL_HEIGHT }
}

fn mode_adjusts(adjustment: HeightAdjustment) -> bool {
    let s = vr_settings();
    s.visor && s.height_mode == HeightMode::MatchModel && s.height_adjustment == adjustment
}

/// `getHeightFactor`.
pub(crate) fn height_factor() -> f32 {
    if !mode_adjusts(HeightAdjustment::WorldScale) {
        return 1.0;
    }
    DEFAULT_FULL_HEIGHT / lock().applied
}

/// `getCameraOffset` (meters, before the world scale).
pub(crate) fn camera_offset() -> f32 {
    if !mode_adjusts(HeightAdjustment::CameraOffset) {
        return 0.0;
    }
    DEFAULT_FULL_HEIGHT - lock().applied
}

/// `VRLocalPlayerImpl.getModelScale` in Visor Mode: `getModelHeightRatio` times the world scale
/// (with `getHeightFactor`), 1 otherwise.
pub(crate) fn model_scale() -> f32 {
    let s = vr_settings();
    if !s.visor {
        return 1.0;
    }
    let measured = full_height();
    let ratio = if s.height_mode == HeightMode::RealSize || s.height_adjustment != HeightAdjustment::CameraOffset {
        measured / DEFAULT_FULL_HEIGHT
    } else {
        (DEFAULT_FULL_HEIGHT - lock().applied + measured) / DEFAULT_FULL_HEIGHT
    };
    ratio * s.world_scale * height_factor()
}

/// `smooth` snaps on the main menu: the next tick in a new world takes the height at once.
pub(crate) fn snap() {
    lock().started = false;
}

/// The standing-height row's measure: 3 seconds, then the head's average height is stored.
pub(crate) fn start_measure() {
    lock().measure_left = MEASURE_TICKS;
}

/// `getMeasureSecondsLeft` while `isMeasuring`.
pub(crate) fn measure_seconds_left() -> Option<i32> {
    let left = lock().measure_left;
    (left >= 0).then_some(left / 20 + 1)
}

/// The head's pivot in the room: 10 cm below and behind the eyes.
pub(crate) fn head_pivot(hmd: &horizon_vr::Pose) -> glam::Vec3 {
    hmd.rotation() * glam::Vec3::new(0.0, -0.1, 0.1) + hmd.translation()
}

/// `PlayerHeightTracker.tick`. `safe`: a screen is open (an estimate may lower the height).
/// Gives the chat lines to say (`finishMeasure`, `notifyPlayer`): a key and its argument.
pub(crate) fn tick(poses: &horizon_vr::Poses, safe: bool) -> Vec<(&'static str, Option<String>)> {
    let s = vr_settings();
    let mut say = Vec::new();
    if !s.visor {
        return say;
    }
    let hmd = poses.hmd;
    let mut t = lock();
    t.history.push(head_pivot(&hmd));
    if t.history.len() > 20 {
        t.history.remove(0);
    }
    let avg = |t: &Tracker, n: usize| {
        let n = n.min(t.history.len()).max(1);
        t.history.iter().rev().take(n).map(|h| h.y).sum::<f32>() / n as f32
    };
    let mut store = None;
    if t.measure_left >= 0 {
        if t.measure_left == 0 {
            let h = avg(&t, 20);
            if h >= MIN_HEIGHT {
                store = Some(h);
                t.bins = [0.0; BINS];
                t.mass = 0.0;
                say.push(("visor.messages.height_measured", Some(format(h, s.height_imperial))));
            } else {
                say.push(("visor.messages.height_calibration_failed", None));
            }
        }
        t.measure_left -= 1;
    }
    if s.height_auto {
        // HeightEstimator.sample: still (0.2 m/s over half a second) and looking level.
        let half: Vec<glam::Vec3> = t.history.iter().rev().take(10).copied().collect();
        let speed = if half.len() > 1 {
            half.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>() / ((half.len() - 1) as f32 * 0.05)
        } else {
            0.0
        };
        let look_y = hmd.direction().y;
        let y = avg(&t, 10);
        if speed <= 0.2 && look_y.abs() <= LEVEL_LIMIT && (MIN_HEIGHT..=MAX).contains(&y) {
            for b in t.bins.iter_mut() {
                *b *= DECAY;
            }
            t.mass = t.mass * DECAY + 1.0;
            let i = (((y - MIN_HEIGHT) / BIN) as usize).min(BINS - 1);
            t.bins[i] += 1.0;
        }
        // estimate: the 90th percentile once 60 samples are in.
        if t.mass >= 60.0 {
            let target = t.mass * 0.9;
            let mut acc = 0.0;
            if let Some(i) = t.bins.iter().position(|b| {
                acc += b;
                acc >= target
            }) {
                let estimate = MIN_HEIGHT + i as f32 * BIN;
                let stored = s.full_height;
                if stored <= 0.0 {
                    // announceAutoSet
                    store = Some(estimate);
                    say.push(("visor.messages.height_auto_set", Some(format(estimate, s.height_imperial))));
                } else if (estimate - stored).abs() / stored >= DEAD_ZONE && (estimate > stored || safe) {
                    store = Some(estimate);
                }
            }
        }
    }
    // smooth: ease toward the full height, snapping on the first tick.
    let target = store.unwrap_or_else(full_height);
    t.applied = if t.started {
        t.applied + (target - t.applied).clamp(-STEP_PER_TICK, STEP_PER_TICK)
    } else {
        target
    };
    t.started = true;
    if say.is_empty() && !t.hint_shown && s.height_auto && s.full_height <= 0.0 && store.is_none() {
        t.hint_shown = true;
        say.push(("visor.messages.height_auto_hint", None));
    }
    drop(t);
    if let Some(h) = store {
        super::vr_settings::set_full_height(h);
    }
    say
}

/// `HeightFormat.PIVOT_TO_TOP`: the head pivot sits this far under the top of the head.
const PIVOT_TO_TOP: f32 = 0.21;

/// `HeightFormat.format`: the head pivot's height as the person's height, in cm or ft and in.
pub(crate) fn format(pivot: f32, imperial: bool) -> String {
    if imperial {
        let inches = ((pivot + PIVOT_TO_TOP) / 0.0254).round() as i32;
        return format!("{} ft {} in", inches / 12, inches % 12);
    }
    format!("{} cm", ((pivot + PIVOT_TO_TOP) * 100.0).round() as i32)
}

/// `HeightFormat.heightEntries(120, 220)`: the "Your Height" choices as head pivot heights.
pub(crate) fn entries(imperial: bool) -> Vec<f32> {
    if imperial {
        let (lo, hi) = ((1.2f32 / 0.0254).ceil() as i32, (2.2f32 / 0.0254).floor() as i32);
        (lo..=hi).map(|i| i as f32 * 0.0254 - PIVOT_TO_TOP).collect()
    } else {
        (120..=220).map(|cm| cm as f32 / 100.0 - PIVOT_TO_TOP).collect()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn vr_visor_height_is_the_pivots() {
        let hmd = horizon_vr::Pose { position: [0.0, 1.62, 0.0], orientation: [0.0, 0.0, 0.0, 1.0] };
        assert!((super::head_pivot(&hmd).y - super::DEFAULT_FULL_HEIGHT).abs() < 1e-6);
    }

    #[test]
    fn imperial_format() {
        assert_eq!(super::format(1.59, false), "180 cm");
        assert_eq!(super::format(1.59, true), "5 ft 11 in");
        assert_eq!(super::entries(false).len(), 101);
    }
}
