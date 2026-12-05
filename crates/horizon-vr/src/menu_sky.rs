// Copyright (C) 2025-2026 Phoenix-Ra and Visor contributors
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Room-space port of Visor's VRMenuSky and VRMenuSkyCanvas.

use crate::menu_scene::{Batch, Blend, Tex, Vert};
use glam::Vec3;
use std::collections::VecDeque;
use std::f32::consts::TAU;

const DAY_ZENITH: Rgb = [74, 116, 176];
const DAY_HORIZON: Rgb = [190, 210, 230];
const DAY_CLOUD: Rgb = [245, 248, 255];
const DUSK: Rgb = [240, 140, 70];
const WARM_CLOUD: Rgb = [255, 200, 150];
const HALO: Rgb = [30, 200, 245];
const CORE: Rgb = [200, 250, 255];
const WHITE: Rgb = [255; 3];
const USER_RADIUS: f32 = 93.0;
const MIN_Y: f32 = -0.05;
const ERASE_COS: f32 = 0.998;
const UV: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
type Rgb = [u8; 3];

const GLYPHS: [[&str; 7]; 5] = [
    [
        "10001", "10001", "10001", "10001", "01010", "01010", "00100",
    ],
    [
        "11111", "00100", "00100", "00100", "00100", "00100", "11111",
    ],
    [
        "01110", "10001", "10000", "01110", "00001", "10001", "01110",
    ],
    [
        "01110", "10001", "10001", "10001", "10001", "10001", "01110",
    ],
    [
        "11110", "10001", "10001", "11110", "10100", "10010", "10001",
    ],
];
// shortcut: the bundled icon's sampled 21x10 alpha grid with corner elbows removed,
// resample the resource at load time when resource packs can replace this icon.
const ICON: [&str; 10] = [
    "000000111111111000000",
    "000011111111111110000",
    "000100000000000001000",
    "001000000000000000100",
    "110000000000000000011",
    "110000000000000000011",
    "110000000000000000011",
    "001000000111000000100",
    "000100001000100001000",
    "000011110000011110000",
];
const UFO: [&str; 5] = [
    "....111....",
    "...11111...",
    ".111111111.",
    "11111111111",
    ".2..333..4.",
];

/// All hand arrays are ordered main, offhand.
pub struct SkyInput {
    /// Monotonic milliseconds, Visor's Util.getMillis().
    pub now_ms: u64,
    /// Local wall-clock seconds since midnight, Visor's LocalTime.now().
    pub local_seconds: u32,
    /// Unix milliseconds, Visor's System.currentTimeMillis().
    pub unix_ms: i64,
    /// Render hand aim in sky room space. Use None when untracked or GUI-focused.
    pub hands: [Option<(Vec3, Vec3)>; 2],
    /// Pressed state of Visor's ActionLeftMouse per hand. Main paints, offhand erases.
    pub triggers: [bool; 2],
    /// Hand pose's local +Y in room axes, preserving controller roll in previews.
    pub hand_up: [Vec3; 2],
    /// World scale applied by RenderPoseHelper.applyHandPose, normally 1 in the menu.
    pub hand_scale: f32,
    /// Visor's INPUT_MOUSE feature and canvas scene activation gate.
    pub canvas_active: bool,
}

pub struct MenuSky {
    now_ms: u64,
    local_hour: f32,
    phase: f32,
    last_sky_update: i128,
    sun: Vec3,
    azimuth: Vec3,
    day: f32,
    twilight: f32,
    zenith: Rgb,
    horizon_base: Rgb,
    horizon: Rgb,
    cloud: Rgb,
    cloud_faces: [Rgb; 5],
    stars: Vec<([Vec3; 4], f32)>,
    sign: [Vec<(Vec3, f32)>; 2],
    clouds: Vec<CloudVariant>,
    user_dots: VecDeque<(Vec3, f32)>,
    user_dots_added: i32,
    last_dot: Option<Vec3>,
    last_haptic_ms: [u64; 2],
    haptic_clicks: [bool; 2],
}

impl MenuSky {
    pub fn new(now_ms: u64) -> Self {
        Self {
            now_ms,
            local_hour: 0.0,
            phase: 0.0,
            last_sky_update: -1,
            sun: Vec3::Y,
            azimuth: Vec3::X,
            day: 1.0,
            twilight: 0.0,
            zenith: DAY_ZENITH,
            horizon_base: DAY_HORIZON,
            horizon: DAY_HORIZON,
            cloud: DAY_CLOUD,
            cloud_faces: [[0; 3]; 5],
            stars: stars(),
            sign: sign(),
            clouds: cloud_variants(),
            user_dots: VecDeque::new(),
            user_dots_added: 0,
            last_dot: None,
            last_haptic_ms: [0; 2],
            haptic_clicks: [false; 2],
        }
    }

    /// Visor's renderFirst, before the floor. The renderer clears color and depth here.
    pub fn first(&mut self, input: &SkyInput) -> Vec<Batch> {
        self.update_canvas(input);
        // Visor prepares the colors and sun from the previous renderFirst's clock and phase.
        self.prepare_sky();
        self.now_ms = input.now_ms;
        let t = input.local_seconds;
        self.local_hour =
            (t / 3600) as f32 + (t / 60 % 60) as f32 / 60.0 + (t % 60) as f32 / 3600.0;
        self.phase = scene_phase(self.local_hour);

        let mut batches = vec![self.sky_box()];
        batches.extend(self.render_stars());
        let elevation = self.sun.y;
        let sun_tint = color_mix([255, 150, 70], WHITE, smooth(0.04, 0.30, elevation));
        let sun_alpha = smooth(-0.06, 0.04, elevation);
        if sun_alpha > 0.0 {
            let mut sun = background(Tex::Sun, Blend::Additive);
            sprite(
                &mut sun,
                self.sun * 92.0,
                basis(self.sun),
                13.0 * (1.0 + 0.45 * self.twilight),
                rgba(sun_tint, sun_alpha),
                UV,
            );
            batches.push(sun);
        }
        let moon_alpha = smooth(-0.06, 0.06, -elevation);
        if moon_alpha > 0.0 {
            let mut moon = background(Tex::Moon, Blend::Additive);
            sprite(
                &mut moon,
                -self.sun * 90.0,
                basis(-self.sun),
                10.0,
                rgba([205, 215, 255], moon_alpha),
                moon_uv(input.unix_ms),
            );
            batches.push(moon);
        }
        batches.push(self.render_sign());
        batches.extend(self.render_ufo());
        if !self.user_dots.is_empty() {
            batches.push(self.render_user_dots());
        }
        batches
    }

    /// Visor's renderLast, after the floor.
    pub fn last(&mut self, _input: &SkyInput) -> Vec<Batch> {
        vec![self.render_clouds()]
    }

    fn seconds(&self) -> f64 {
        self.now_ms as f64 / 1000.0
    }

    fn prepare_sky(&mut self) {
        let now = i128::from(self.now_ms);
        if now - self.last_sky_update < 200 {
            return;
        }
        self.last_sky_update = now;
        let theta = self.phase * TAU;
        let (sin, cos) = trig(theta);
        let tilt = 20.0_f64.to_radians();
        self.sun = Vec3::new(cos, tilt.cos() as f32 * sin, tilt.sin() as f32 * sin).normalize();
        let azimuth = Vec3::new(self.sun.x, 0.0, self.sun.z);
        if azimuth.length() > 1e-4 {
            self.azimuth = azimuth / azimuth.length();
        }
        self.day = smooth(-0.12, 0.18, self.sun.y);
        let twilight = 1.0 - (self.sun.y.abs() / 0.28).min(1.0);
        self.twilight = twilight * twilight * (3.0 - 2.0 * twilight);
        self.zenith = color_mix([8, 10, 28], DAY_ZENITH, self.day);
        self.horizon_base = color_mix([22, 26, 52], DAY_HORIZON, self.day);
        self.horizon = color_mix(self.horizon_base, DUSK, self.twilight);
        let cloud_base = color_mix([40, 46, 70], DAY_CLOUD, self.day);
        self.cloud = color_mix(cloud_base, WARM_CLOUD, self.twilight * 0.8);
        let lit = color_mix(cloud_base, WARM_CLOUD, self.twilight * 0.90);
        let shadow = color_mix(cloud_base, [72, 74, 116], self.twilight * 0.65);
        self.cloud_faces = [
            (0.35, 1.0),
            (-self.azimuth.x, 0.72),
            (self.azimuth.x, 0.72),
            (-self.azimuth.z, 0.85),
            (self.azimuth.z, 0.85),
        ]
        .map(|(facing, structural)| {
            let boost = self.twilight * facing.max(0.0) * 0.75;
            let shade = structural + (1.0 - structural) * boost;
            color_mix(shadow, lit, 0.5 + 0.5 * facing).map(|c| (f32::from(c) * shade) as u8)
        });
    }

    fn sky_box(&self) -> Batch {
        const CORNERS: [[f32; 3]; 8] = [
            [-100., -100., -100.],
            [100., -100., -100.],
            [100., -100., 100.],
            [-100., -100., 100.],
            [-100., 100., -100.],
            [100., 100., -100.],
            [100., 100., 100.],
            [-100., 100., 100.],
        ];
        let verts = CORNERS.map(|p| {
            let [x, y, z] = p;
            let rgb = if y > 0.0 {
                self.zenith
            } else {
                let inv = 1.0 / (x * x + z * z).sqrt();
                let weight = 0.5 + 0.5 * (x * inv * self.azimuth.x + z * inv * self.azimuth.z);
                color_mix(
                    self.horizon_base,
                    DUSK,
                    self.twilight * (0.25 + 0.75 * weight),
                )
            };
            vert(Vec3::from_array(p), [0.0; 2], rgba(rgb, 1.0))
        });
        let mut batch = background(Tex::White, Blend::Alpha);
        for face in [
            [0, 1, 5, 4],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
            [1, 2, 6, 5],
            [4, 5, 6, 7],
            [3, 2, 1, 0],
        ] {
            batch.quad(face.map(|i| verts[i]));
        }
        batch
    }

    fn render_stars(&self) -> Option<Batch> {
        let night = 1.0 - self.day;
        if night <= 0.05 {
            return None;
        }
        let mut batch = background(Tex::White, Blend::Additive);
        for &(quad, phase) in &self.stars {
            let twinkle =
                0.65 + 0.35 * (self.seconds() * 1.6_f32 as f64 + f64::from(phase)).sin() as f32;
            let color = rgba8(WHITE, 255.0 * night * twinkle * 0.9);
            batch.quad(quad.map(|p| vert(p, [0.0; 2], color)));
        }
        shooting_star(&mut batch, self.seconds(), night);
        Some(batch)
    }

    fn render_sign(&self) -> Batch {
        let mut batch = background(Tex::Glow, self.dot_blend());
        let sign_basis = basis(visor_dir());
        let gleam_pos = (self.seconds() * 2.5) as f32 % 37.0 - 4.0;
        for sign in &self.sign {
            for (i, &(center, col)) in sign.iter().enumerate() {
                let gleam = 1.0 + 0.55 * (1.0 - (col - gleam_pos).abs() / 4.0).max(0.0);
                let time = self.seconds() * 1.1_f32 as f64;
                let i = i as f32;
                let layers = if self.day >= 0.5 {
                    let pulse =
                        1.0 + 0.22 * 0.6 * (time * 0.7_f32 as f64 + (i * 1.3) as f64).sin() as f32;
                    let rgb = self.cloud.map(|c| (f32::from(c) * gleam) as u8);
                    [(1.35 * pulse, rgb, 200.0), (0.85 * pulse, rgb, 235.0)]
                } else {
                    let pulse = 1.0 + 0.22 * (time + (i * 1.7) as f64).sin() as f32;
                    [
                        (1.15 * pulse, HALO, 170.0 * gleam),
                        (0.60 * pulse, HALO, 255.0 * gleam),
                    ]
                };
                for (size, rgb, alpha) in layers {
                    sprite(&mut batch, center, sign_basis, size, rgba8(rgb, alpha), UV);
                }
            }
        }
        batch
    }

    fn render_ufo(&self) -> Option<Batch> {
        if self.local_hour >= 1.0 {
            return None;
        }
        let seconds = self.seconds();
        let cycle = (seconds / 35.0) as i32;
        let age = (seconds - f64::from(cycle) * 35.0) as f32;
        if age >= 15.0 {
            return None;
        }
        let mut azimuth = (f64::from(cycle) * 2.39996 % std::f64::consts::TAU) as f32;
        let (y, horizontal) = trig(0.175 + 0.075 * (f64::from(cycle) * 1.7).sin() as f32);
        let direction = |a| {
            let (sin, cos) = trig(a);
            Vec3::new(horizontal * cos, y, horizontal * sin)
        };
        let mut dir = direction(azimuth);
        if dir.dot(visor_dir()) > 0.93 {
            azimuth += 1.1;
            dir = direction(azimuth);
        }
        let axes = basis(dir);
        let fade = (age.min(15.0 - age) / 0.3).clamp(0.0, 1.0);
        let chase = (age * 2.0) as u8 % 3;
        let mut batch = background(Tex::Glow, Blend::Additive);
        for (row, line) in UFO.iter().enumerate() {
            for (col, cell) in line.bytes().enumerate() {
                let layers = match cell {
                    b'1' => [
                        (0.85, [52, 211, 153], 150.0),
                        (0.42, [190, 245, 220], 235.0),
                    ],
                    b'2'..=b'4' => {
                        let (halo, core) = if cell - b'2' == chase {
                            (160.0, 255.0)
                        } else {
                            (40.0, 70.0)
                        };
                        [
                            (0.85 * 0.8, [255, 226, 90], halo),
                            (0.42 * 0.9, [255, 226, 90], core),
                        ]
                    }
                    _ => continue,
                };
                let center = dir * 90.0
                    + axes.0 * ((5.0 - col as f32) * 0.9)
                    + axes.1 * ((2.0 - row as f32) * 0.9);
                for (size, rgb, alpha) in layers {
                    sprite(&mut batch, center, axes, size, rgba8(rgb, alpha * fade), UV);
                }
            }
        }
        Some(batch)
    }

    fn dot_blend(&self) -> Blend {
        if self.day >= 0.5 {
            Blend::Alpha
        } else {
            Blend::Additive
        }
    }

    fn render_user_dots(&self) -> Batch {
        let mut batch = background(Tex::Glow, self.dot_blend());
        let layers = if self.day >= 0.5 {
            [(1.35, self.cloud, 200.0), (0.85, self.cloud, 235.0)]
        } else {
            [(1.15, HALO, 165.0), (0.60, CORE, 255.0)]
        };
        for &(dir, _) in &self.user_dots {
            for (size, rgb, alpha) in layers {
                sprite(
                    &mut batch,
                    dir * USER_RADIUS,
                    basis(dir),
                    size,
                    rgba8(rgb, alpha),
                    UV,
                );
            }
        }
        batch
    }
}

fn scene_phase(time: f32) -> f32 {
    if (6.0..18.0).contains(&time) {
        0.5 * (time - 6.0) / 12.0
    } else {
        let night = if time < 6.0 { time + 24.0 } else { time };
        0.5 + 0.5 * (night - 18.0) / 12.0
    }
}

fn moon_uv(unix_ms: i64) -> [f32; 4] {
    let age = ((unix_ms - 947_182_440_000) as f64 / 86_400_000.0) % 29.530588853;
    let phase = (((age / 29.530588853 * 8.0 + 0.5).floor() as i64 + 4) & 7) as u8;
    let u = f32::from(phase % 4) / 4.0;
    let v = f32::from(phase / 4) / 2.0;
    [u, v, u + 0.25, v + 0.5]
}

fn smooth(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn trig(angle: f32) -> (f32, f32) {
    let angle = f64::from(angle);
    (angle.sin() as f32, angle.cos() as f32)
}

fn color_mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    // AtumColor.blend interpolates normalized channels and rounds back to bytes.
    std::array::from_fn(|i| {
        let from = f32::from(a[i]) / 255.0;
        let to = f32::from(b[i]) / 255.0;
        ((from + t * (to - from)) * 255.0).round() as u8
    })
}

fn rgba(rgb: Rgb, alpha: f32) -> [f32; 4] {
    let [r, g, b] = rgb.map(|c| f32::from(c) / 255.0);
    [r, g, b, alpha]
}

fn rgba8(rgb: Rgb, alpha: f32) -> [f32; 4] {
    rgba(rgb, f32::from(alpha as u8) / 255.0)
}

fn background(tex: Tex, blend: Blend) -> Batch {
    Batch::new(tex, blend, false, false)
}

fn vert(pos: Vec3, uv: [f32; 2], rgba: [f32; 4]) -> Vert {
    Vert {
        pos: pos.to_array(),
        uv,
        rgba,
    }
}

fn basis(dir: Vec3) -> (Vec3, Vec3) {
    let reference = if dir.y.abs() > 0.99 { Vec3::X } else { Vec3::Y };
    let right = reference.cross(dir).normalize();
    (right, dir.cross(right).normalize())
}

fn sprite(
    batch: &mut Batch,
    center: Vec3,
    (right, up): (Vec3, Vec3),
    size: f32,
    color: [f32; 4],
    [u0, v0, u1, v1]: [f32; 4],
) {
    batch.quad([
        vert(center - right * size - up * size, [u0, v0], color),
        vert(center + right * size - up * size, [u1, v0], color),
        vert(center + right * size + up * size, [u1, v1], color),
        vert(center - right * size + up * size, [u0, v1], color),
    ]);
}

fn visor_dir() -> Vec3 {
    Vec3::new(0.0, 0.5, -1.0).normalize()
}

// Visor hashes indices and salts. This revision has no Random or Math.random calls.
fn hash01(i: i32, j: i32, salt: i32) -> f32 {
    let mut h = (i as u64)
        .wrapping_mul(0x9E3779B97F4A7C15)
        .wrapping_add((j as u64).wrapping_mul(0xC2B2AE3D27D4EB4F))
        .wrapping_add((salt as u64).wrapping_mul(0x165667B19E3779F9));
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D049BB133111EB);
    h ^= h >> 31;
    (h >> 40) as f32 / 16_777_216.0
}

fn stars() -> Vec<([Vec3; 4], f32)> {
    let mut stars = Vec::new();
    for star in 0..500 {
        let (sin, cos) = trig(hash01(star, 0, 20) * TAU);
        let y = hash01(star, 0, 21) * 2.0 - 1.0;
        let horizontal = (1.0 - y * y).max(0.0).sqrt();
        let dir = Vec3::new(horizontal * cos, y, horizontal * sin);
        if y < MIN_Y || dir.dot(visor_dir()) >= 0.95 {
            continue;
        }
        let (right, up) = basis(dir);
        let size = 0.45 * 0.5 * (0.6 + hash01(star, 0, 22) * 1.1);
        let center = dir * 96.0;
        let corners = [(-size, -size), (size, -size), (size, size), (-size, size)]
            .map(|(x, y)| center + right * x + up * y);
        stars.push((corners, star as f32 * 1.37));
    }
    stars
}

fn shooting_star(batch: &mut Batch, seconds: f64, night: f32) {
    let window = (seconds / 20.0) as i32;
    if hash01(window, 0, 30) > 0.85 {
        return;
    }
    let offset = 1.0 + hash01(window, 0, 31) * (20.0 - 0.65 - 2.0);
    let age = (seconds - f64::from(window) * 20.0) as f32 - offset;
    if !(0.0..=0.65).contains(&age) {
        return;
    }
    let progress = age / 0.65;
    let alpha = (235.0 * night * (std::f64::consts::PI * f64::from(progress)).sin() as f32) as u8;
    if alpha == 0 {
        return;
    }
    let (sin, cos) = trig(hash01(window, 1, 32) * TAU);
    let y = 0.35 + 0.45 * hash01(window, 1, 33);
    let horizontal = (1.0 - y * y).sqrt();
    let spawn = Vec3::new(horizontal * cos, y, horizontal * sin);
    if spawn.dot(visor_dir()) > 0.9 {
        return;
    }
    let tangent = Vec3::new(-spawn.z, 0.0, spawn.x) * (1.0 / horizontal.max(1e-4));
    let (sin, cos) = trig(hash01(window, 2, 34) * TAU);
    let travel = tangent * cos + spawn.cross(tangent) * sin;
    let point = |angle| {
        let (sin, cos) = trig(angle);
        spawn * cos + travel * sin
    };
    let head_angle = progress * 0.38;
    let head = point(head_angle);
    let tail = point(head_angle - 0.11);
    let side = head.cross(travel);
    let side = side * (1.0 / side.length_squared().max(1e-6).sqrt());
    let head_color = rgba8([255, 252, 245], f32::from(alpha));
    let tail_color = rgba([255, 248, 230], 0.0);
    batch.quad([
        vert(tail * 95.0 - side * (0.22 * 0.15), [0.0; 2], tail_color),
        vert(tail * 95.0 + side * (0.22 * 0.15), [0.0; 2], tail_color),
        vert(head * 95.0 + side * 0.22, [0.0; 2], head_color),
        vert(head * 95.0 - side * 0.22, [0.0; 2], head_color),
    ]);
}

fn sign() -> [Vec<(Vec3, f32)>; 2] {
    let dir = visor_dir();
    let (right, up) = basis(dir);
    let point = |x, y| dir * 88.0 + right * x + up * y;
    let mut letters = Vec::new();
    for (glyph, rows) in GLYPHS.iter().enumerate() {
        for (row, line) in rows.iter().enumerate() {
            for (col, cell) in line.bytes().enumerate() {
                if cell == b'1' {
                    let col = (glyph * 6 + col) as f32;
                    letters.push((point((14.0 - col) * 1.6, (3.0 - row as f32) * 1.6), col));
                }
            }
        }
    }
    let mut icon = Vec::new();
    for (row, line) in ICON.iter().enumerate() {
        for (col, cell) in line.bytes().enumerate() {
            if cell == b'1' {
                let col = col as f32;
                let y = 6.0 * 1.6 + (9.0 - row as f32) * 1.6;
                icon.push((point((10.0 - col) * 1.6, y), 4.0 + col));
            }
        }
    }
    [letters, icon]
}

pub fn glow_sprite() -> (Vec<u8>, [u32; 2]) {
    let mut pixels = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64 {
        for x in 0..64 {
            let dx = (x as f32 - 31.5) / 32.0;
            let dy = (y as f32 - 31.5) / 32.0;
            let alpha = smooth(1.0, 0.0, (dx * dx + dy * dy).sqrt());
            pixels.extend([255, 255, 255, (alpha * alpha * 255.0) as u8]);
        }
    }
    (pixels, [64, 64])
}
const CLOUD_SHAPES: &[&[(i32, i32)]] = &[
    &[(0, 0), (1, 0), (0, 1), (1, 1)],
    &[(-1, 0), (0, 0), (1, 0), (-1, 1), (0, 1), (1, 1)],
    &[
        (-1, -1),
        (0, -1),
        (1, -1),
        (-1, 0),
        (0, 0),
        (1, 0),
        (-1, 1),
        (0, 1),
        (1, 1),
    ],
    &[
        (-1, 0),
        (0, 0),
        (1, 0),
        (2, 0),
        (-1, 1),
        (0, 1),
        (1, 1),
        (2, 1),
    ],
    &[
        (-1, -1),
        (0, -1),
        (1, -1),
        (2, -1),
        (-1, 0),
        (0, 0),
        (1, 0),
        (2, 0),
        (-1, 1),
        (0, 1),
        (1, 1),
        (2, 1),
    ],
    &[
        (0, 0),
        (1, 0),
        (2, 0),
        (3, 0),
        (0, 1),
        (1, 1),
        (2, 1),
        (3, 1),
        (0, 2),
        (1, 2),
        (2, 2),
        (3, 2),
        (0, 3),
        (1, 3),
        (2, 3),
        (3, 3),
    ],
    &[
        (-1, -1),
        (0, -1),
        (1, -1),
        (-1, 0),
        (0, 0),
        (1, 0),
        (2, 0),
        (-1, 1),
        (0, 1),
        (1, 1),
        (2, 1),
    ],
    &[(-1, 0), (0, 0), (1, 0), (-1, 1), (0, 1), (1, 1), (0, 2)],
    &[(-1, 0), (0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1)],
];

struct CloudVariant {
    tiles: Vec<(i32, i32, [bool; 5])>,
    offset: [f32; 2],
}

fn cloud_variants() -> Vec<CloudVariant> {
    let mut variants = Vec::new();
    for shape in CLOUD_SHAPES {
        let mut rotated = shape.to_vec();
        for _ in 0..4 {
            let (sum_x, sum_z) = rotated
                .iter()
                .fold((0, 0), |(sx, sz), &(x, z)| (sx + x, sz + z));
            let count = rotated.len() as f32;
            let tiles = rotated
                .iter()
                .map(|&(x, z)| {
                    let sides = [
                        true,
                        !rotated.contains(&(x - 1, z)),
                        !rotated.contains(&(x + 1, z)),
                        !rotated.contains(&(x, z - 1)),
                        !rotated.contains(&(x, z + 1)),
                    ];
                    (x, z, sides)
                })
                .collect();
            variants.push(CloudVariant {
                tiles,
                offset: [sum_x as f32 / count * 5.0, sum_z as f32 / count * 5.0],
            });
            for (x, z) in &mut rotated {
                (*x, *z) = (*z, -*x);
            }
        }
    }
    variants
}

impl MenuSky {
    fn render_clouds(&self) -> Batch {
        // renderLast: `enableCull`.
        let mut batch = Batch::new(Tex::White, Blend::Alpha, true, true);
        batch.cull = true;
        let drift_x = 0.30_f32 as f64 * self.seconds();
        let drift_z = 0.12_f32 as f64 * self.seconds();
        let bounds = |drift: f64| {
            ((drift - 100.0) / 25.0).floor() as i32 - 2..=((drift + 100.0) / 25.0).ceil() as i32 + 2
        };
        for cell_x in bounds(drift_x) {
            for cell_z in bounds(drift_z) {
                let hash = |salt| hash01(cell_x, cell_z, salt);
                if hash(0) > 0.80 {
                    continue;
                }
                let jitter = |salt| ((hash(salt) * 2.0 - 1.0) * 10.0) as f64;
                let cx = (f64::from(cell_x) * 25.0 + jitter(1) - drift_x) as f32;
                let cz = (f64::from(cell_z) * 25.0 + jitter(2) - drift_z) as f32;
                if (cx * cx + cz * cz).sqrt() > 124.0 {
                    continue;
                }
                let shape = (hash(10) * CLOUD_SHAPES.len() as f32) as usize;
                let rotation = (hash(11) * 4.0) as usize & 3;
                let variant = &self.clouds[shape * 4 + rotation];
                let cy = -14.0 + (hash(3) * 2.0 - 1.0) * 4.0;
                let (b, t) = (cy - 2.0, cy + 2.0);
                for &(tx, tz, exposed) in &variant.tiles {
                    let x = cx + tx as f32 * 5.0 - variant.offset[0];
                    let z = cz + tz as f32 * 5.0 - variant.offset[1];
                    let (l, r, n, f) = (x - 2.5, x + 2.5, z - 2.5, z + 2.5);
                    let faces = [
                        [[l, t, f], [r, t, f], [r, t, n], [l, t, n]],
                        [[l, b, n], [l, b, f], [l, t, f], [l, t, n]],
                        [[r, b, n], [r, t, n], [r, t, f], [r, b, f]],
                        [[l, b, n], [l, t, n], [r, t, n], [r, b, n]],
                        [[l, b, f], [r, b, f], [r, t, f], [l, t, f]],
                    ];
                    for (i, face) in faces.into_iter().enumerate() {
                        if exposed[i] {
                            batch.quad(face.map(|[x, y, z]| {
                                let dist = (x * x + z * z).sqrt();
                                let aerial = 0.50 * smooth(38.0, 100.0, dist);
                                let rgb = std::array::from_fn(|channel| {
                                    let from = f32::from(self.cloud_faces[i][channel]);
                                    (from + (f32::from(self.horizon[channel]) - from) * aerial)
                                        as u8
                                });
                                let alpha = 255.0 * (1.0 - smooth(60.0, 100.0, dist));
                                vert(Vec3::new(x, y, z), [0.0; 2], rgba8(rgb, alpha))
                            }));
                        }
                    }
                }
            }
        }
        batch
    }

    /// Samples the same actions as Visor's frame-start and press handlers.
    /// Call with the pressed state on an action event as well to capture brief taps.
    pub fn update_canvas(&mut self, input: &SkyInput) {
        let active_aim = |hand: usize| {
            if input.canvas_active && input.triggers[hand] {
                input.hands[hand].and_then(aim)
            } else {
                None
            }
        };
        if let Some((dir, _)) = active_aim(0) {
            let step_cos = f64::from(1.5_f32 / USER_RADIUS).cos() as f32;
            if self.last_dot.is_none_or(|last| dir.dot(last) < step_cos) {
                if self.user_dots.len() == 1000 {
                    self.user_dots.pop_front();
                }
                self.user_dots
                    .push_back((dir, self.user_dots_added as f32 * 1.7));
                self.user_dots_added = self.user_dots_added.wrapping_add(1);
                self.last_dot = Some(dir);
                self.tick_haptic(0, input.now_ms);
            }
        } else {
            self.last_dot = None;
        }
        if let Some((dir, _)) = active_aim(1) {
            let before = self.user_dots.len();
            self.user_dots.retain(|(dot, _)| dot.dot(dir) < ERASE_COS);
            if self.user_dots.len() != before {
                self.tick_haptic(1, input.now_ms);
            }
        }
    }

    fn tick_haptic(&mut self, hand: usize, now_ms: u64) {
        if now_ms.saturating_sub(self.last_haptic_ms[hand]) >= 45 {
            self.last_haptic_ms[hand] = now_ms;
            self.haptic_clicks[hand] = true;
        }
    }

    /// Consume the pending triggerHapticPulseClick requests, ordered main, offhand.
    pub fn take_haptic_clicks(&mut self) -> [bool; 2] {
        std::mem::take(&mut self.haptic_clicks)
    }

    /// Visor's non-vanilla AFTER_WORLD event. Call after the main scene.
    pub fn aim_previews(&self, input: &SkyInput) -> Vec<Batch> {
        let mut batches = Vec::new();
        if !input.canvas_active {
            return batches;
        }
        for (hand, pose) in input.hands.iter().copied().enumerate() {
            let Some((origin, forward)) = pose else {
                continue;
            };
            let Some((_, distance)) = aim((origin, forward)) else {
                continue;
            };
            let right = forward.cross(input.hand_up[hand]).normalize();
            let up = right.cross(forward);
            let scale = input.hand_scale;
            let rgb = if hand == 0 { [228; 3] } else { [255, 118, 118] };
            let color = rgba(rgb, 1.0);
            // GL_ALWAYS plus depthMask(false) has the same result as disabling depth.
            let mut dashes = background(Tex::White, Blend::Alpha);
            for i in 0..8 {
                let span = distance - 0.15;
                let near_frac = i as f32 / 8.0;
                let far_frac = (i as f32 + 0.4) / 8.0;
                let near = 0.15 + span * near_frac * near_frac;
                let far = 0.15 + span * far_frac * far_frac;
                let half = 0.009 * scale;
                let sign = (far - near).signum();
                let axes = [(right * half) * sign, up * half];
                let corners = std::array::from_fn::<_, 8, _>(|j| {
                    let center = origin + forward * (if j < 4 { near } else { far } * scale);
                    let (x, y) = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)][j % 4];
                    vert(center + axes[0] * x + axes[1] * y, [0.0; 2], color)
                });
                for face in [
                    [0, 3, 2, 1],
                    [4, 5, 6, 7],
                    [1, 2, 6, 5],
                    [0, 4, 7, 3],
                    [3, 7, 6, 2],
                    [0, 1, 5, 4],
                ] {
                    dashes.quad(face.map(|j| corners[j]));
                }
            }
            batches.push(dashes);
            if hand == 1 {
                let mut ring = background(Tex::Glow, Blend::Alpha);
                let erase_sin = (1.0 - f64::from(ERASE_COS) * f64::from(ERASE_COS)).sqrt() as f32;
                let radius = distance * erase_sin;
                let spin = ((input.now_ms % 100_000) as f64 / 1000.0) as f32 * 0.5;
                let center = origin + forward * (distance * scale);
                for i in 0..12 {
                    let angle = spin + i as f32 * (std::f64::consts::TAU / 12.0) as f32;
                    let (sin, cos) = trig(angle);
                    let point = origin
                        + (right * (radius * cos) + up * (radius * sin) + forward * distance)
                            * scale;
                    sprite(
                        &mut ring,
                        point,
                        (right, up),
                        0.5 * scale,
                        rgba8(rgb, 150.0),
                        UV,
                    );
                }
                sprite(
                    &mut ring,
                    center,
                    (right, up),
                    0.35 * scale,
                    rgba8(rgb, 120.0),
                    UV,
                );
                batches.push(ring);
            }
        }
        batches
    }
}

fn aim((origin, dir): (Vec3, Vec3)) -> Option<(Vec3, f32)> {
    if dir.length_squared() < 1.0e-6 {
        return None;
    }
    let dir = dir.normalize();
    let projection = origin.dot(dir);
    let discriminant =
        projection * projection - (origin.length_squared() - USER_RADIUS * USER_RADIUS);
    if discriminant <= 0.0 {
        return None;
    }
    let distance = -projection + discriminant.sqrt();
    let sky_dir = (origin + dir * distance).normalize();
    (sky_dir.y >= MIN_Y).then_some((sky_dir, distance))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> SkyInput {
        SkyInput {
            now_ms: 10_000,
            local_seconds: 43_200,
            unix_ms: 947_182_440_000,
            hands: [None; 2],
            triggers: [false; 2],
            hand_up: [Vec3::Y; 2],
            hand_scale: 1.0,
            canvas_active: true,
        }
    }

    #[test]
    fn vr_menu_sky_day_and_night_colors() {
        let mut frame = input();
        let mut sky = MenuSky::new(frame.now_ms);
        sky.first(&frame);
        frame.now_ms += 200;
        sky.first(&frame);
        frame.local_seconds = 0;
        frame.now_ms += 200;
        let noon = sky.first(&frame);
        assert_eq!(noon[0].verts[0].rgba, rgba([190, 210, 230], 1.0));
        assert_eq!(noon[0].verts[2].rgba, rgba([74, 116, 176], 1.0));
        assert!(noon.iter().any(|b| b.tex == Tex::Sun));
        frame.now_ms += 200;
        let midnight = sky.first(&frame);
        assert_eq!(midnight[0].verts[0].rgba, rgba([22, 26, 52], 1.0));
        assert_eq!(midnight[0].verts[2].rgba, rgba([8, 10, 28], 1.0));
        let moon = midnight.iter().find(|b| b.tex == Tex::Moon).unwrap();
        assert_eq!(moon.verts[0].uv, [0.0, 0.5]);
    }

    #[test]
    fn vr_menu_sky_star_bake() {
        // Visor's 500 hash-indexed candidates, filtered by altitude and sign cone.
        let stars = stars();
        assert_eq!(stars.len(), 226);
        let center = stars[0].0.into_iter().sum::<Vec3>() / 4.0;
        let expected = Vec3::new(-22.104_109, 82.061_45, -44.646_687);
        assert!(center.abs_diff_eq(expected, 0.000_02), "{center:?}");
    }

    #[test]
    fn vr_menu_sky_glow_sprite() {
        let (pixels, size) = glow_sprite();
        assert_eq!(size, [64, 64]);
        assert_eq!(pixels.len(), 64 * 64 * 4);
        let sample = |x: usize, y: usize| &pixels[(y * 64 + x) * 4..][..4];
        assert_eq!(sample(31, 31), [255, 255, 255, 254]);
        assert_eq!(sample(0, 32), [255, 255, 255, 0]);
        assert_eq!(sample(0, 0), [255, 255, 255, 0]);
    }

    #[test]
    fn vr_menu_sky_canvas_draws_and_erases() {
        let mut frame = input();
        let mut sky = MenuSky::new(frame.now_ms);
        frame.hands[0] = Some((Vec3::ZERO, Vec3::NEG_Z));
        frame.triggers[0] = true;
        let batches = sky.first(&frame);
        assert_eq!(sky.user_dots.len(), 1);
        assert_eq!(batches.last().unwrap().verts.len(), 12);
        assert_eq!(sky.take_haptic_clicks(), [true, false]);
        sky.first(&frame);
        assert_eq!(sky.user_dots.len(), 1);
        frame.hands[1] = frame.hands[0];
        frame.triggers = [false, true];
        let previews = sky.aim_previews(&frame);
        assert_eq!(previews.last().unwrap().verts.len(), 13 * 6);
        sky.first(&frame);
        assert!(sky.user_dots.is_empty());
        assert_eq!(sky.take_haptic_clicks(), [false, true]);
    }
}
