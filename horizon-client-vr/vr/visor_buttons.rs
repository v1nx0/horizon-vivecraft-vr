/* SPDX-License-Identifier: MPL-2.0 */
/* Ported from Visor by VisorModStudio, under the Mozilla Public License 2.0. */
//! Visor's button overlays (`VROverlayButton`, `ButtonImaged`): each button's 200x200 picture,
//! normal and hovered, drawn here for `horizon_vr` to show, and redrawn when its options change.
use ab_glyph::{Font as _, FontRef, PxScale, ScaleFont as _};
use horizon_vr::overlay_options::{self, BUTTON_PX, Button};
use std::sync::Mutex;

/// Each button's options as last drawn (id, options).
static DRAWN: Mutex<Vec<(String, Button)>> = Mutex::new(Vec::new());

/// Draws every button overlay whose options changed since. `read` gives a resource's bytes
/// (`assets/<namespace>/<path>`).
pub(crate) fn refresh(read: impl Fn(&str) -> Option<Vec<u8>>) {
    let mut drawn = DRAWN.lock().unwrap_or_else(|e| e.into_inner());
    let now: Vec<(String, Button)> = overlay_options::all()
        .into_iter()
        .filter_map(|o| Some((overlay_options::piece_id(o)?, overlay_options::button(o)?)))
        .collect();
    for (id, b) in &now {
        if drawn.iter().any(|(i, d)| i == id && d == b) {
            continue;
        }
        let texture = |path: Option<&str>| path.and_then(|p| texture(p, &read));
        let font = texture(Some("minecraft:textures/font/ascii.png"));
        // `Component.translatable(text)`.
        let mut b = b.clone();
        if horizon_client::lang::has(&b.text) {
            b.text = horizon_client::lang::get(&b.text);
        }
        let b = &b;
        let normal = picture(b, false, texture(b.picture(false)), font.as_ref());
        let hovered = picture(b, true, texture(b.picture(true)), font.as_ref());
        horizon_vr::set_button_picture(id, normal, hovered);
    }
    *drawn = now;
}

/// A `namespace:path.png` resource as width, height and RGBA.
fn texture(path: &str, read: &impl Fn(&str) -> Option<Vec<u8>>) -> Option<(u32, u32, Vec<u8>)> {
    let (namespace, path) = path.split_once(':').unwrap_or(("minecraft", path));
    let bytes = read(&format!("assets/{namespace}/{path}"))?;
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let n = info.color_type.samples();
    let rgba = buf[..info.buffer_size()]
        .chunks_exact(n)
        .flat_map(|p| match n {
            4 => [p[0], p[1], p[2], p[3]],
            3 => [p[0], p[1], p[2], 255],
            2 => [p[0], p[0], p[0], p[1]],
            _ => [p[0], p[0], p[0], 255],
        })
        .collect();
    Some((info.width, info.height, rgba))
}

/// `GuiHelper.renderScalableText` with the game's own font: `text` in the rectangle less a 2 px
/// margin, as large as fits (at most 20 x), centred. False when it has a character the font
/// picture lacks.
fn game_text(out: &mut [u8], size: usize, rect: [usize; 4], text: &str, color: [u8; 3], font: &(u32, u32, Vec<u8>)) -> bool {
    let (fw, fh, px) = font;
    let (cell, cell_h) = (*fw as usize / 16, *fh as usize / 16);
    if cell == 0 || cell_h == 0 || !text.chars().all(|c| (' '..='~').contains(&c)) {
        return false;
    }
    let ink = |c: usize, x: usize, y: usize| px[((c / 16 * cell_h + y) * *fw as usize + c % 16 * cell + x) * 4 + 3] > 0;
    // A glyph's advance: its last inked column and a gap; a space is 4.
    let advance = |c: usize| match c {
        32 => 4.0,
        _ => {
            let last = (0..cell).rev().find(|&x| (0..cell_h).any(|y| ink(c, x, y)));
            (last.map_or(0.0, |x| (x + 1) as f32 * 8.0 / cell as f32) + 0.5).floor() + 1.0
        }
    };
    let [bx, by, bw, bh] = rect.map(|v| v as f32);
    let (w, h) = (bw - 4.0, bh - 4.0);
    let width: f32 = text.bytes().map(|c| advance(usize::from(c))).sum();
    let scale = (w / width).min(h / 9.0).min(20.0);
    let mut pen = bx + 2.0 + (w - width * scale) / 2.0;
    let top = by + 2.0 + (h - 9.0 * scale) / 2.0;
    for c in text.bytes().map(usize::from) {
        let side = 8.0 * scale;
        for y in top.max(0.0) as usize..((top + side).ceil().max(0.0) as usize).min(size) {
            for x in pen.max(0.0) as usize..((pen + side).ceil().max(0.0) as usize).min(size) {
                let (u, v) = ((x as f32 + 0.5 - pen) / side, (y as f32 + 0.5 - top) / side);
                if (0.0..1.0).contains(&u)
                    && (0.0..1.0).contains(&v)
                    && ink(c, (u * cell as f32) as usize, (v * cell_h as f32) as usize)
                {
                    out[(y * size + x) * 4..][..4].copy_from_slice(&[color[0], color[1], color[2], 255]);
                }
            }
        }
        pen += advance(c) * scale;
    }
    true
}

/// `ButtonImaged.renderWidget` into a `BUTTON_PX` square: the fill or the picture (stretched; a
/// missing one is the missing-texture checks) over the button's rectangle, then its text,
/// scaled to fit (`dynamicTextScale`, at most 20 x the game's 8 px font), centred.
fn picture(b: &Button, hovered: bool, texture: Option<(u32, u32, Vec<u8>)>, font: Option<&(u32, u32, Vec<u8>)>) -> Vec<u8> {
    let size = BUTTON_PX as usize;
    let mut out = vec![0u8; size * size * 4];
    let [bx, by, bw, bh] = b.bounds().map(|v| v.max(0) as usize);
    let (bw, bh) = (bw.min(size - bx), bh.min(size - by));
    let mut put = |x: usize, y: usize, c: [u8; 4]| {
        let i = (y * size + x) * 4;
        out[i..i + 4].copy_from_slice(&c);
    };
    for y in 0..bh {
        for x in 0..bw {
            let c = match (&texture, b.texture_mode) {
                (Some((tw, th, px)), true) => {
                    let (u, v) = (x * *tw as usize / bw, y * *th as usize / bh);
                    let i = (v * *tw as usize + u) * 4;
                    [px[i], px[i + 1], px[i + 2], px[i + 3]]
                }
                // The missing texture: magenta and black in 2x2 checks.
                (None, true) => {
                    if (x * 2 / bw + y * 2 / bh) % 2 == 0 { [248, 0, 248, 255] } else { [0, 0, 0, 255] }
                }
                (_, false) => match b.fill(hovered) {
                    Some([r, g, b]) => [r, g, b, 255],
                    None => continue,
                },
            };
            put(bx + x, by + y, c);
        }
    }
    if !b.text.is_empty()
        && let Some(font) = font
        && game_text(&mut out, size, [bx, by, bw, bh], &b.text, b.text_color, font)
    {
        return out;
    }
    // Other characters: the theme's font.
    let Ok(font) = FontRef::try_from_slice(horizon_theme::fonts::GEIST_MEDIUM) else {
        return out;
    };
    let text = b.text.trim();
    if text.is_empty() {
        return out;
    }
    // The text's width at 1 px, then the largest size that fits inside a 2 px margin.
    let width_at = |px: f32| {
        let f = font.as_scaled(PxScale::from(px));
        text.chars().map(|c| f.h_advance(f.glyph_id(c))).sum::<f32>()
    };
    let unit = width_at(1.0).max(1e-3);
    let px = ((bw as f32 - 4.0) / unit).min((bh as f32 - 4.0) * 0.8).min(8.0 * 20.0).max(1.0);
    let f = font.as_scaled(PxScale::from(px));
    let mut pen = bx as f32 + (bw as f32 - width_at(px)) / 2.0;
    let baseline = by as f32 + (bh as f32 + f.ascent() + f.descent()) / 2.0;
    let [r, g, bl] = b.text_color;
    for c in text.chars() {
        let id = f.glyph_id(c);
        let glyph = id.with_scale_and_position(PxScale::from(px), ab_glyph::point(pen, baseline));
        pen += f.h_advance(id);
        let Some(outline) = font.outline_glyph(glyph) else { continue };
        let bounds = outline.px_bounds();
        outline.draw(|x, y, cov| {
            let (x, y) = (bounds.min.x as i32 + x as i32, bounds.min.y as i32 + y as i32);
            if x < 0 || y < 0 || x as usize >= size || y as usize >= size {
                return;
            }
            let i = (y as usize * size + x as usize) * 4;
            let a = cov.clamp(0.0, 1.0);
            let under = [out[i], out[i + 1], out[i + 2], out[i + 3]];
            let mix = |t: u8, u: u8| (f32::from(t) * a + f32::from(u) * (1.0 - a)).round() as u8;
            // Over a see-through pixel the text keeps its colour, its coverage as alpha.
            let base = if under[3] == 0 { [r, g, bl] } else { [under[0], under[1], under[2]] };
            out[i] = mix(r, base[0]);
            out[i + 1] = mix(g, base[1]);
            out[i + 2] = mix(bl, base[2]);
            out[i + 3] = under[3].max((a * 255.0).round() as u8);
        });
    }
    out
}

#[cfg(test)]
#[test]
fn vr_visor_button_picture_fills_its_rect_with_text() {
    let mut b = Button::template();
    b.width = 100;
    b.height = 60;
    let px = picture(&b, false, None, None);
    let at = |x: usize, y: usize| {
        let i = (y * BUTTON_PX as usize + x) * 4;
        [px[i], px[i + 1], px[i + 2], px[i + 3]]
    };
    // Outside the button: clear; its corner: the fill; somewhere inside: the white text.
    assert_eq!(at(10, 10), [0, 0, 0, 0]);
    assert_eq!(at(51, 71), [0x55, 0x55, 0x55, 255]);
    assert!((70..130).any(|x| at(x, 100) == [255, 255, 255, 255]));
    b.hover_color = Some([1, 2, 3]);
    assert_eq!(picture(&b, true, None, None)[(71 * 200 + 51) * 4..][..4], [1, 2, 3, 255]);
    // The game's font: "I" with one inked column is 2 wide, 9 high: as tall as the margin lets it.
    let mut font = (128u32, 128u32, vec![0u8; 128 * 128 * 4]);
    for y in 0..8 {
        font.2[((4 * 8 + y) * 128 + 9 * 8) * 4 + 3] = 255;
    }
    b.text = "I".into();
    let px = picture(&b, false, None, Some(&font));
    let ink = |x: usize, y: usize| px[(y * 200 + x) * 4] == 255;
    // Scale 56 / 9: 12.4 wide from x 93.8, its ink half of that; 8 of 9 rows from y 72.
    assert!(ink(95, 100) && ink(99, 100) && !ink(101, 100) && !ink(92, 100) && !ink(95, 124));
}
