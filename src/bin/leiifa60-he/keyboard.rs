//! The keyboard, drawn in code so it fits any keycaps: a plain rounded case
//! (white or black) with the cable notch and front lip of the MAD60 HE V2,
//! flat keys with our own labels, and each key's real colour as glow around
//! its edges (and a lit legend on the Lighting page).
//!
//! Key grid: one key unit = 63 px, standard 60 % widths (madctl's layout
//! table, measured from MADLIONS's render; see assets/README.md).

use crate::theme::*;
use crate::{Leiifa, Page};
use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Rgba,
    div, point, prelude::*, px, relative, rgb, rgba,
};
use madctl::features::keymap::{LAYOUT, PhysicalKey};
use madctl::features::lighting::{self, Effect};
use madctl::proto::{self, COLS, KEYS};
use madctl::switches;

pub const UNIT: f32 = 63.0;
/// Keys start here inside the case.
const X0: f32 = 36.0;
const Y0: f32 = 18.0;
pub const CASE_W: f32 = 1000.0;
pub const CASE_H: f32 = 384.0;
/// Front lip height.
const LIP: f32 = 44.0;
/// Gap between keys.
const GAP: f32 = 3.0;

struct Look {
    case: u32,
    case_edge: u32,
    lip: u32,
    plate: u32,
    plate_edge: u32,
    key: u32,
    key_side: u32,
    legend: u32,
    notch: u32,
}

const WHITE: Look = Look {
    case: 0xeef0f4,
    case_edge: 0xd0d5df,
    lip: 0xe1e4eb,
    plate: 0xbec4d0,
    plate_edge: 0xaab1bf,
    key: 0xf9fafc,
    key_side: 0xd9dee8,
    legend: 0x1b1e26,
    notch: 0xc6ccd8,
};

const BLACK: Look = Look {
    case: 0x1e2128,
    case_edge: 0x313744,
    lip: 0x171a20,
    plate: 0x0c0e12,
    plate_edge: 0x2a303c,
    key: 0x262b34,
    key_side: 0x191d24,
    legend: 0xe8ecf4,
    notch: 0x11141a,
};

/// Concise hardware legend for a physical keycap ("L-Shift", "Caps", "Win", "Space").
pub fn short_label(k: &PhysicalKey) -> &'static str {
    match k.label {
        "Caps Lock" => "Caps",
        "Left Shift" => "L-Shift",
        "Right Shift" => "R-Shift",
        "Left Ctrl" => "L-Ctrl",
        "Left Win" => "Win",
        "Left Alt" => "Alt",
        "Right Alt" => "R-Alt",
        "Right Ctrl" => "R-Ctrl",
        "Space" => "Space",
        l => l,
    }
}

/// Each matrix position's colour as the draft (or keyboard) shows it now, and how bright (0-1).
pub fn key_colors(app: &Leiifa) -> ([[u8; 3]; KEYS], f32) {
    let mut out = [[0u8; 3]; KEYS];
    if app.conn.usb_mode == madctl::iap::UsbMode::CustomLibhmk {
        if let Some(st) = &app.libhmk
            && let Some(rgb_st) = st.rgb
        {
            let cap = if rgb_st.brightness_unlock { 255u8 } else { madctl::libhmk::RGB_SOFT_CAP };
            let eff_b = rgb_st.brightness.min(cap);
            let lerp_c = |a: madctl::libhmk::RgbColor, b: madctl::libhmk::RgbColor, t: f32| -> [u8; 3] {
                let t = t.clamp(0.0, 1.0);
                [
                    (a.r as f32 + (b.r as f32 - a.r as f32) * t).round().clamp(0.0, 255.0) as u8,
                    (a.g as f32 + (b.g as f32 - a.g as f32) * t).round().clamp(0.0, 255.0) as u8,
                    (a.b as f32 + (b.b as f32 - a.b as f32) * t).round().clamp(0.0, 255.0) as u8,
                ]
            };
            let dir_t = |row: usize, col: usize, dir: u8| -> f32 {
                match dir {
                    0 => col as f32 / 13.0,
                    1 => 1.0 - (col as f32 / 13.0),
                    2 => row as f32 / 4.0,
                    3 => 1.0 - (row as f32 / 4.0),
                    4 => {
                        let dx = (col as f32 - 6.5) / 6.5;
                        let dy = (row as f32 - 2.0) / 2.0;
                        ((dx * dx + dy * dy).sqrt() / 1.414).clamp(0.0, 1.0)
                    }
                    _ => col as f32 / 13.0,
                }
            };
            for (led_idx, pk) in LAYOUT.iter().enumerate() {
                if led_idx >= madctl::libhmk::RGB_LED_COUNT {
                    break;
                }
                let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
                let r = pk.row as usize;
                let col = pk.col as usize;
                let mut px_c = match rgb_st.base_mode {
                    1 => [rgb_st.base_color_a.r, rgb_st.base_color_a.g, rgb_st.base_color_a.b],
                    2 => lerp_c(rgb_st.base_color_a, rgb_st.base_color_b, dir_t(r, col, rgb_st.base_dir)),
                    3 => {
                        let c = st.per_key[led_idx];
                        [c.r, c.g, c.b]
                    }
                    _ => [0, 0, 0],
                };
                if !rgb_st.tachyon_mode {
                    for layer in &st.layers {
                        if layer.fx_type == 0 || layer.opacity == 0 {
                            continue;
                        }
                        let (src, a_scale) = match layer.fx_type {
                            1 => {
                                let t = dir_t(r, col, layer.dir);
                                let h = (t * 360.0 * (255.0 / (layer.width.max(1) as f32))) % 360.0;
                                let c = crate::hsv_to_rgb(h, 1.0, 1.0);
                                ([c.r, c.g, c.b], 1.0f32)
                            }
                            2 => {
                                let t = dir_t(r, col, layer.dir);
                                let wave = ((t * std::f32::consts::TAU).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                                (lerp_c(layer.color_a, layer.color_b, wave), 1.0)
                            }
                            3 => (lerp_c(layer.color_a, layer.color_b, 0.65), 0.65),
                            _ => continue, // Reactive / Ripple / RT Depth trigger on live press
                        };
                        let alpha = (layer.opacity as f32 / 255.0) * a_scale;
                        px_c = match layer.blend {
                            1 => [
                                (px_c[0] as f32 + src[0] as f32 * alpha).min(255.0) as u8,
                                (px_c[1] as f32 + src[1] as f32 * alpha).min(255.0) as u8,
                                (px_c[2] as f32 + src[2] as f32 * alpha).min(255.0) as u8,
                            ],
                            2 => [
                                (255.0 - (255.0 - px_c[0] as f32) * (255.0 - src[0] as f32 * alpha) / 255.0) as u8,
                                (255.0 - (255.0 - px_c[1] as f32) * (255.0 - src[1] as f32 * alpha) / 255.0) as u8,
                                (255.0 - (255.0 - px_c[2] as f32) * (255.0 - src[2] as f32 * alpha) / 255.0) as u8,
                            ],
                            3 => [
                                (src[0] as f32 * alpha) as u8,
                                (src[1] as f32 * alpha) as u8,
                                (src[2] as f32 * alpha) as u8,
                            ],
                            _ => [
                                (px_c[0] as f32 + (src[0] as f32 - px_c[0] as f32) * alpha) as u8,
                                (px_c[1] as f32 + (src[1] as f32 - px_c[1] as f32) * alpha) as u8,
                                (px_c[2] as f32 + (src[2] as f32 - px_c[2] as f32) * alpha) as u8,
                            ],
                        };
                    }
                }
                out[m_idx] = px_c;
            }
            return (out, (eff_b as f32 / 255.0).clamp(0.0, 1.0));
        }
        return (out, 0.0);
    }
    let Some(d) = app.draft() else { return (out, 0.0) };
    let li = &d.light;
    let cc = &d.custom_colors;
    let main_bright = li.color.full_value();
    let (base_h, base_s, base_v) = crate::rgb_to_hsv(main_bright);
    let sat = base_s.max(0.75);
    let val = base_v.max(0.85);
    for (i, c) in out.iter_mut().enumerate() {
        let (r, col) = (i / COLS, i % COLS);
        let rgb_ = match li.effect {
            Effect::Off => lighting::Rgb::BLACK,
            Effect::Custom => cc.rows.get(r).and_then(|row| row.get(col)).copied().unwrap_or(lighting::Rgb::BLACK),
            Effect::Focus => {
                // Modifier keys (outer columns / bottom row) get a shifted hue, letter keys keep main colour.
                let is_mod = r == 4 || col == 0 || col >= 12 || (r == 0 && col == 13);
                if is_mod {
                    crate::hsv_to_rgb((base_h + 150.0) % 360.0, sat, val)
                } else {
                    main_bright
                }
            }
            Effect::GradientUpDown => crate::hsv_to_rgb((base_h + r as f32 * 52.0) % 360.0, sat, val),
            Effect::GradientLeftRight => crate::hsv_to_rgb((base_h + col as f32 * 24.0) % 360.0, sat, val),
            Effect::RainbowCycle => crate::hsv_to_rgb((col as f32 * 22.0 + r as f32 * 16.0) % 360.0, 0.9, 1.0),
            Effect::RainbowPinwheel => {
                let dy = r as f32 - 2.0;
                let dx = col as f32 - 6.5;
                let ang = dy.atan2(dx).to_degrees().rem_euclid(360.0);
                crate::hsv_to_rgb(ang, 0.9, 1.0)
            }
            Effect::RainbowPinwheels => {
                let dy = r as f32 - 2.0;
                let cx = if col < 7 { 3.0 } else { 10.0 };
                let dx = col as f32 - cx;
                let ang = dy.atan2(dx).to_degrees().rem_euclid(360.0);
                crate::hsv_to_rgb(ang, 0.9, 1.0)
            }
            Effect::FingertipRainbow => {
                let dy = r as f32 - 2.0;
                let dx = col as f32 - 6.5;
                let dist = (dx * dx + dy * dy).sqrt();
                crate::hsv_to_rgb((dist * 45.0) % 360.0, 0.9, 1.0)
            }
            Effect::Christmas => {
                let hash = (r * 31 + col * 17 + 7) % 10;
                lighting::PRESET_COLORS[hash]
            }
            Effect::HueWave | Effect::HueBreathing => {
                let shift = ((col as f32 - 6.5) * 6.0).clamp(-35.0, 35.0);
                crate::hsv_to_rgb((base_h + shift).rem_euclid(360.0), base_s.max(0.5), base_v.max(0.5))
            }
            Effect::DigitalRain => {
                let drop = (r + col * 2) % 5;
                match drop {
                    0 => lighting::Rgb::new(0x90, 0xff, 0x90),
                    1 => lighting::Rgb::new(0x00, 0xd8, 0x38),
                    2 => lighting::Rgb::new(0x00, 0x70, 0x1c),
                    _ => lighting::Rgb::new(0x00, 0x24, 0x0a),
                }
            }
            _ => main_bright,
        };
        *c = [rgb_.r, rgb_.g, rgb_.b];
    }
    let bright = if li.effect == Effect::Off { 0.0 } else { li.brightness as f32 / lighting::BRIGHTNESS_MAX as f32 };
    (out, bright.clamp(0.0, 1.0))
}

fn rgb3(c: [u8; 3], a: f32) -> Hsla {
    Rgba { r: c[0] as f32 / 255.0, g: c[1] as f32 / 255.0, b: c[2] as f32 / 255.0, a }.into()
}

/// Lift a dark colour so its glow is still visible (the light itself is bright).
fn glow_color(c: [u8; 3]) -> [u8; 3] {
    let m = c.iter().copied().max().unwrap_or(0) as f32;
    if m < 1.0 {
        return c;
    }
    let k = 255.0 / m;
    c.map(|v| (v as f32 * k).min(255.0) as u8)
}

/// Darken high-luminance accents (e.g. bright yellow, cyan) so borders, focus rings,
/// and corner labels stay crisp and high-contrast (>= 3:1 against plate, >= 4.5:1 against white caps).
fn readable_accent_on_white(hex: u32) -> Hsla {
    let c = [((hex >> 16) & 0xFF) as u8, ((hex >> 8) & 0xFF) as u8, (hex & 0xFF) as u8];
    let lum = (0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32) / 255.0;
    let adj = if lum > 0.38 {
        let k = 0.35 / lum;
        c.map(|v| (v as f32 * k).round().min(255.0) as u8)
    } else {
        c
    };
    rgb3(adj, 1.0)
}

pub fn render_scaled(app: &Leiifa, scale: f32, cx: &mut Context<Leiifa>) -> impl IntoElement {
    let look = if app.white { &WHITE } else { &BLACK };
    let (colors, bright) = key_colors(app);
    let is_libhmk = app.conn.usb_mode == madctl::iap::UsbMode::CustomLibhmk;
    let dirty = if is_libhmk {
        if app.page == Page::Switch {
            if app.libhmk_cal.is_none() {
                app.libhmk_flagged_keys()
            } else {
                std::collections::BTreeSet::new()
            }
        } else {
            app.libhmk_dirty_keys()
        }
    } else {
        match app.page {
            Page::Remap => app.drafts.dirty_keymap_keys(app.active_layer),
            Page::Advanced => app.drafts.dirty_advanced_keys(app.active_layer),
            _ => app.drafts.dirty_keys(),
        }
    };
    let adv_hl: std::collections::BTreeSet<usize> = if is_libhmk {
        Default::default()
    } else {
        match (app.page, &app.adv_editor) {
            (Page::Advanced, Some(ed)) => ed.highlighted_keys().into_iter().collect(),
            _ => Default::default(),
        }
    };
    // Switch Selector: keys whose sensor swing looks like a longer switch
    let check: std::collections::BTreeSet<usize> = if is_libhmk {
        Default::default()
    } else {
        match (app.page, app.types()) {
            (Page::Switch, Some(t)) if app.calib.is_none() => app.swing.flagged(crate::all_keys(), t).into_iter().map(|(i, _)| i).collect(),
            _ => Default::default(),
        }
    };

    let s = scale;
    let unit = UNIT * s;
    let x0 = X0 * s;
    let y0 = Y0 * s;
    let gap = GAP * s;
    let case_w = CASE_W * s;
    let case_h = CASE_H * s;
    let lip = LIP * s;

    let lighting_page = app.page == Page::Lighting;
    let mut outer_glows: Vec<AnyElement> = Vec::with_capacity(LAYOUT.len());
    let mut inner_glows: Vec<AnyElement> = Vec::with_capacity(if lighting_page { LAYOUT.len() } else { 0 });
    let mut keys: Vec<AnyElement> = Vec::with_capacity(LAYOUT.len());
    let mut cur_row = u8::MAX;
    let mut x = 0.0;
    for (led_idx, k) in LAYOUT.iter().enumerate() {
        if k.row != cur_row {
            cur_row = k.row;
            x = 0.0;
        }
        let i = proto::key_index(k.row as usize, k.col as usize);
        let (l, t, w, h) = (x0 + x * unit + gap, y0 + k.row as f32 * unit + gap, k.width * unit - 2.0 * gap, unit - 2.0 * gap);
        // Lightweight flat underglow quads behind all keycaps (zero GPU blur passes).
        if bright > 0.02 && colors[i] != [0, 0, 0] {
            let g = glow_color(colors[i]);
            let key_lum = colors[i].iter().copied().max().unwrap_or(0) as f32 / 255.0;
            let k_int = key_lum.powf(0.55);
            if lighting_page {
                // Gap-filling plate glow: fills the entire gap grid between keycaps & around the plate border
                let pad_outer = gap + 1.0 * s;
                let a_outer = ((0.45 + 0.55 * bright) * k_int).clamp(0.0, 0.96);
                outer_glows.push(
                    div()
                        .absolute()
                        .left(px(l - pad_outer))
                        .top(px(t - pad_outer))
                        .w(px(w + 2.0 * pad_outer))
                        .h(px(h + 2.0 * pad_outer))
                        .rounded(px(4. * s))
                        .bg(rgb3(g, a_outer))
                        .into_any_element(),
                );
                // Crisp tight inner edge glow right under the keycap skirt
                let pad_inner = 1.5 * s;
                let g_hot = g.map(|v| (v as f32 + (255.0 - v as f32) * 0.25).round().min(255.0) as u8);
                let a_inner = ((0.62 + 0.38 * bright) * k_int).clamp(0.0, 1.0);
                inner_glows.push(
                    div()
                        .absolute()
                        .left(px(l - pad_inner))
                        .top(px(t - pad_inner))
                        .w(px(w + 2.0 * pad_inner))
                        .h(px(h + 2.0 * pad_inner))
                        .rounded(px(6. * s))
                        .bg(rgb3(g_hot, a_inner))
                        .into_any_element(),
                );
            } else {
                let a = (0.24 + 0.48 * bright) * if app.white { 0.8 } else { 1.0 } * k_int;
                let pad = 1.5 * s;
                outer_glows.push(
                    div()
                        .absolute()
                        .left(px(l - pad))
                        .top(px(t - pad))
                        .w(px(w + 2.0 * pad))
                        .h(px(h + 2.0 * pad))
                        .rounded(px(7. * s))
                        .bg(rgb3(g, a * 0.65))
                        .into_any_element(),
                );
            }
        }
        keys.push(
            key(app, look, k, i, led_idx, (l, t, w, h), s, colors[i], bright, dirty.contains(&i), check.contains(&i), adv_hl.contains(&i), cx)
                .into_any_element(),
        );
        x += k.width;
    }

    let plate_color = if lighting_page && bright > 0.02 {
        if app.white { 0x32343c } else { 0x0a0b0d }
    } else {
        look.plate
    };
    let plate_edge = if lighting_page && bright > 0.02 {
        if app.white { 0x454956 } else { 0x222630 }
    } else {
        look.plate_edge
    };
    let case = rgb(look.case);
    let case_top_glint = rgba(if app.white { 0xffffffcc } else { 0xffffff16 });
    let ear_x = (14.0 * s).round();
    let ear_h = (132.0 * s).round();
    div()
        .relative()
        .flex_none()
        .w(px(case_w))
        .h(px(case_h))
        // grounded shadow cast by the upper-left strap / USB-C ear (behind main chassis)
        .child(
            div()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(ear_x + 4.0))
                .h(px(ear_h))
                .rounded_tl(px(16. * s))
                .rounded_bl(px(12. * s))
                .bg(case)
                .shadow(vec![
                    BoxShadow {
                        color: rgba(0x00000048).into(),
                        offset: point(px(0.), px(10.)),
                        blur_radius: px(20.),
                        spread_radius: px(0.),
                    },
                    BoxShadow {
                        color: rgba(0x0000004d).into(),
                        offset: point(px(0.), px(2.)),
                        blur_radius: px(5.),
                        spread_radius: px(0.),
                    },
                ]),
        )
        // main machined chassis with unbroken rounded corners, border, and two-layer studio shadow
        .child(
            div()
                .absolute()
                .left(px(ear_x))
                .top(px(0.))
                .w(px(case_w - ear_x))
                .h(px(case_h))
                .rounded_tr(px(16. * s))
                .rounded_br(px(16. * s))
                .rounded_bl(px(16. * s))
                .bg(case)
                .border_1()
                .border_color(rgb(look.case_edge))
                .shadow(vec![
                    BoxShadow {
                        color: rgba(0x00000080).into(),
                        offset: point(px(0.), px(14.)),
                        blur_radius: px(34.),
                        spread_radius: px(0.),
                    },
                    BoxShadow {
                        color: rgba(0x00000059).into(),
                        offset: point(px(0.), px(2.)),
                        blur_radius: px(6.),
                        spread_radius: px(0.),
                    },
                ])
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded_tr(px((15. * s).max(8.)))
                        .border_t_1()
                        .border_color(case_top_glint),
                ),
        )
        // sculpted front lip inset cleanly inside the main chassis border
        .child(
            div()
                .absolute()
                .left(px(ear_x + 1.0))
                .top(px(case_h - lip))
                .w(px(case_w - ear_x - 2.0))
                .h(px(lip - 1.0))
                .rounded_b(px(15. * s))
                .bg(rgb(look.lip))
                .border_t_1()
                .border_color(rgb(look.case_edge)),
        )
        // upper-left strap / USB-C ear merged seamlessly onto the main chassis (no BG mask)
        .child(
            div()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(ear_x + 1.0))
                .h(px(ear_h))
                .rounded_tl(px(16. * s))
                .rounded_bl(px(12. * s))
                .bg(case)
                .border_t_1()
                .border_l_1()
                .border_b_1()
                .border_color(rgb(look.case_edge))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded_tl(px((15. * s).max(8.)))
                        .border_t_1()
                        .border_color(case_top_glint),
                ),
        )
        // 2 px interior bridge over the ear/chassis join so fractional DPI never shows a seam
        .child(
            div()
                .absolute()
                .left(px(ear_x))
                .top(px(2.))
                .w(px(2.))
                .h(px((ear_h - 3.0).max(1.0)))
                .bg(case),
        )
        // precision USB-C left cable notch
        .child(
            div()
                .absolute()
                .left(px(6. * s))
                .top(px(16. * s))
                .w(px(12. * s))
                .h(px(92. * s))
                .rounded_full()
                .bg(rgb(look.notch))
                .border_1()
                .border_color(rgb(look.case_edge)),
        )
        // recessed switch plate well with machined 1 px inner bezel
        .child(
            div()
                .absolute()
                .left(px(x0 - 4.0 * s))
                .top(px(y0 - 4.0 * s))
                .w(px(15.0 * unit + 8.0 * s))
                .h(px(5.0 * unit + 8.0 * s))
                .rounded(px(6. * s))
                .bg(rgb(plate_color))
                .border_1()
                .border_color(rgb(plate_edge)),
        )
        .children(outer_glows)
        .children(inner_glows)
        .children(keys)
}

/// Active main-layer label for key `k`: returns the user's custom Layer 0 remap
/// (e.g. `Up`, `Left`, `Down`, `Right`) whenever remapped from default QWERTY,
/// falling back to the standard physical keycap label otherwise.
fn active_key_label(app: &Leiifa, k: &PhysicalKey, i: usize, led_idx: usize) -> (String, bool) {
    if app.conn.usb_mode == madctl::iap::UsbMode::CustomLibhmk {
        if let Some(code) = app.libhmk.as_ref().and_then(|st| st.keymaps[0].get(led_idx).copied()) {
            let def = crate::libhmk_ui::default_main_keycode(led_idx);
            if code != def && code != 0x01 {
                return (madctl::libhmk::kc_name(code).to_string(), true);
            }
        }
    } else if let Some(d) = app.draft() {
        let code = d.keymap.layers[0][i];
        let def = k.defaults[0].unwrap_or(madctl::features::keymap::KC_TRANSPARENT);
        if code != def && code != madctl::features::keymap::KC_TRANSPARENT {
            return (crate::remap::keycap_label(code, k.width >= 2.0), true);
        }
    }
    (short_label(k).to_string(), false)
}

#[allow(clippy::too_many_arguments)]
fn key(
    app: &Leiifa,
    look: &Look,
    k: &PhysicalKey,
    i: usize,
    led_idx: usize,
    (l, t, w, h): (f32, f32, f32, f32),
    scale: f32,
    color: [u8; 3],
    bright: f32,
    dirty: bool,
    check: bool,
    adv_hl: bool,
    cx: &mut Context<Leiifa>,
) -> impl IntoElement {
    let sel = app.selected.contains(&i) || adv_hl;
    let kb_focused = app.focus_area == Some(crate::FocusArea::Keyboard) && app.kb_focus_key == Some(i);
    let mut side: Hsla = rgb(look.key_side).into();
    let mut top: Hsla = rgb(look.key).into();
    let mut ink: Hsla = rgb(look.legend).into();
    let mut corner: Option<String> = None;
    let mut rt_bar_color: Option<u32> = None;
    let mut rt_corner_bold = false;
    let mut quick_corner = false;
    let mut remap_phys_corner = false;
    let mut adv_badge: Option<&'static str> = None;
    let mut live_press: Option<f32> = None;
    let mut cal_done = false;
    let (main_lbl, main_remapped) = active_key_label(app, k, i, led_idx);
    let main_fs = if main_remapped && main_lbl.len() >= 6 && k.width <= 1.25 {
        9.5
    } else if main_remapped && main_lbl.len() >= 4 && k.width <= 1.0 {
        10.5
    } else {
        12.5
    };
    let mut center: AnyElement = div().text_size(px(main_fs * scale)).child(main_lbl.clone()).into_any_element();
    let d = app.draft();
    let is_libhmk = app.conn.usb_mode == madctl::iap::UsbMode::CustomLibhmk;
    if is_libhmk && app.page != Page::Lighting {
        let li = led_idx;
        if app.page == Page::Quick {
            quick_corner = true;
            if let Some(st) = app.libhmk.as_ref() {
                if let Some(a) = st.actuation.get(li).copied() {
                    let travel = app.libhmk_key_travel(li);
                    corner = Some(format!("{:.2}", madctl::libhmk::display_mm_for(a.actuation_point, travel)));
                    if a.rt_down > 0 {
                        let tint = if a.continuous {
                            if app.white { 0x14b8a626 } else { 0x14b8a638 }
                        } else {
                            accent_alpha(if app.white { 0x22 } else { 0x32 })
                        };
                        top = top.blend(rgba(tint).into());
                        rt_bar_color = Some(if a.continuous { 0x14b8a6 } else { accent() });
                        rt_corner_bold = true;
                    }
                }
                let k_u8 = li as u8;
                adv_badge = st
                    .advanced_keys
                    .iter()
                    .find_map(|ak| {
                        if ak.kind_id() == 0 || ak.layer != 0 {
                            return None;
                        }
                        let hit = ak.key == k_u8
                            || matches!(
                                ak.data,
                                madctl::libhmk::AdvancedKeyData::NullBind { secondary_key, .. }
                                if secondary_key == k_u8
                            );
                        hit.then_some(match ak.data {
                            madctl::libhmk::AdvancedKeyData::NullBind { behavior: 4, .. } => "RS",
                            madctl::libhmk::AdvancedKeyData::NullBind { .. } => "SOCD",
                            madctl::libhmk::AdvancedKeyData::Dks { .. } => "DKS",
                            madctl::libhmk::AdvancedKeyData::TapHold { .. } => "MT",
                            madctl::libhmk::AdvancedKeyData::Toggle { .. } => "TGL",
                            madctl::libhmk::AdvancedKeyData::Macro { .. } => "MAC",
                            madctl::libhmk::AdvancedKeyData::None => "",
                        })
                    })
                    .filter(|s| !s.is_empty());
            }
            if let Some(raw_d) = app.live.as_ref().and_then(|l| l.get(i)).map(|k| k.status).filter(|d| *d > 5) {
                let frac = (raw_d as f32 / 255.0).clamp(0.0, 1.0);
                live_press = Some(frac);
                let mut c: Hsla = rgb(accent()).into();
                c.a = if app.white { 0.18 + 0.42 * frac } else { 0.16 + 0.32 * frac };
                top = top.blend(c);
            }
            if corner.is_some() {
                let mut el = div().pt(px(4.5 * scale)).text_size(px(main_fs * scale));
                if main_remapped {
                    el = el.font_weight(FontWeight::SEMIBOLD);
                }
                center = el.child(main_lbl.clone()).into_any_element();
            }
        } else if app.page == Page::Rapid {
            if let Some(a) = app.libhmk.as_ref().and_then(|st| st.actuation.get(li).copied()) {
                if a.rt_down > 0 {
                    top = top.blend(rgba(accent_alpha(if app.white { 0x30 } else { 0x42 })).into());
                    rt_bar_color = Some(if a.continuous { 0x14b8a6 } else { accent() });
                    rt_corner_bold = true;
                    corner = crate::libhmk_ui::keyboard_key_badge(app, li);
                } else {
                    ink.a = 0.55;
                }
            }
        } else if let Some(badge) = crate::libhmk_ui::keyboard_key_badge(app, li) {
            if app.page == Page::Remap && app.libhmk_remap_subtab == 0 {
                let layer = (app.libhmk_layer as usize).min(madctl::libhmk::NUM_LAYERS - 1);
                let cur_code = app
                    .libhmk
                    .as_ref()
                    .and_then(|st| st.keymaps[layer].get(li).copied())
                    .unwrap_or(0x00);
                let def_code = crate::libhmk_ui::default_main_keycode(li);
                let is_trans = cur_code == 0x01;
                let is_none = cur_code == 0x00;
                let is_remapped = if layer == 0 {
                    !is_trans && !is_none && cur_code != def_code
                } else {
                    !is_trans && !is_none
                };
                if is_trans {
                    ink.a = 0.24;
                } else if is_none {
                    ink.a = 0.28;
                    top = top.blend(rgba(if app.white { 0x00000014 } else { 0x00000044 }).into());
                } else if is_remapped {
                    // Distinct visual highlight for remapped keys: tinted cap + top accent bar
                    // + bold accent legend + subtle original physical key label in top-left corner.
                    top = top.blend(rgba(accent_alpha(if app.white { 0x26 } else { 0x38 })).into());
                    rt_bar_color = Some(accent());
                    ink = if app.white { readable_accent_on_white(accent()) } else { rgb(accent()).into() };
                    let phys = short_label(k);
                    if phys != badge {
                        corner = Some(phys.to_string());
                        remap_phys_corner = true;
                    }
                }
                let fs = if badge.len() >= 6 && k.width <= 1.25 {
                    9.5
                } else if badge.len() >= 4 && k.width <= 1.0 {
                    10.5
                } else {
                    12.5
                };
                let mut label_el = div().text_size(px(fs * scale));
                if is_remapped {
                    label_el = label_el.font_weight(FontWeight::BOLD);
                    if remap_phys_corner {
                        label_el = label_el.pt(px(7.0 * scale));
                    }
                }
                center = label_el.child(badge).into_any_element();
            } else {
                if app.page == Page::Advanced || (app.page == Page::Remap && app.libhmk_remap_subtab != 0) {
                    top = top.blend(rgba(accent_alpha(0x38)).into());
                }
                corner = Some(badge);
            }
        }
        if app.page == Page::Actuation
            && let Some(raw_d) = app.live.as_ref().and_then(|l| l.get(i)).map(|k| k.status).filter(|d| *d > 5)
        {
            let mut c: Hsla = rgb(accent()).into();
            c.a = (raw_d as f32 / 255.0).clamp(0.25, 0.9);
            top = top.blend(c);
        }
        if app.page == Page::Switch {
            if let Some(c) = switch_tint(app.libhmk_key_switch_type(li)) {
                top = top.blend(rgba(c).into());
            }
            if let Some((targets, pressed)) = &app.libhmk_cal
                && targets.contains(&i)
            {
                cal_done = pressed.contains(&i);
                top = top.blend(rgba(if cal_done { 0x5ec27a88 } else { 0xe6a23c99 }).into());
            }
        }
    } else {
    match app.page {
        Page::Quick => {
            quick_corner = true;
            if let Some(d) = d {
                corner = Some(format!("{:.2}", d.actuation[i]));
                if d.rt[i].on {
                    top = top.blend(rgba(accent_alpha(if app.white { 0x22 } else { 0x32 })).into());
                    rt_bar_color = Some(accent());
                    rt_corner_bold = true;
                }
            }
            adv_badge = crate::advanced::key_advanced_badge(app, i);
            if let Some(depth) = app.live.as_ref().and_then(|l| l.get(i)).map(|k| k.depth).filter(|d| *d > 0.05) {
                let travel = app
                    .types()
                    .and_then(|t| t.get(i).copied())
                    .and_then(switches::get)
                    .map(|s| s.travel_max)
                    .filter(|t| *t > 0.5)
                    .unwrap_or(4.0);
                let frac = (depth / travel).clamp(0.0, 1.0);
                live_press = Some(frac);
                let mut c: Hsla = rgb(accent()).into();
                c.a = if app.white { 0.18 + 0.42 * frac } else { 0.16 + 0.32 * frac };
                top = top.blend(c);
            }
            if corner.is_some() {
                let mut el = div().pt(px(4.5 * scale)).text_size(px(main_fs * scale));
                if main_remapped {
                    el = el.font_weight(FontWeight::SEMIBOLD);
                }
                center = el.child(main_lbl.clone()).into_any_element();
            }
        }
        Page::Actuation => {
            corner = d.map(|d| format!("{:.2}", d.actuation[i]));
            // live depth tints the key yellow while it's pressed
            if let Some(depth) = app.live.as_ref().and_then(|l| l.get(i)).map(|k| k.depth).filter(|d| *d > 0.05) {
                let mut c: Hsla = rgb(accent()).into();
                c.a = (depth / 4.0).clamp(0.25, 0.9);
                top = top.blend(c);
            }
        }
        Page::Rapid => {
            if let Some(r) = d.map(|d| d.rt[i]) {
                if r.on {
                    top = top.blend(rgba(accent_alpha(if app.white { 0x30 } else { 0x42 })).into());
                    rt_bar_color = Some(accent());
                    rt_corner_bold = true;
                    corner = Some(if draft_same(r.press, r.release) {
                        format!("{:.2}", r.press)
                    } else {
                        format!("{:.2}/{:.2}", r.press, r.release)
                    });
                } else {
                    ink.a = 0.55;
                }
            }
        }
        Page::Switch => {
            if let Some(t) = app.types().map(|t| t[i]) {
                let travel = switches::get(t).map(|s| s.travel_max).unwrap_or(0.0);
                corner = Some(format!("{travel:.1} mm"));
                if let Some(c) = switch_tint(t) {
                    top = top.blend(rgba(c).into());
                }
            }
            // calibration: amber = still to press, green + checkmark = pressed fully
            if let Some(cal) = &app.calib
                && cal.progress.targets.contains(&i)
            {
                cal_done = cal.progress.pressed(i);
                top = top.blend(rgba(if cal_done { 0x5ec27a88 } else { 0xe6a23c99 }).into());
            }
        }
        Page::Lighting => {
            // lit legend in the key's colour; dim when off
            if bright > 0.02 && color != [0, 0, 0] {
                let g = glow_color(color);
                let key_lum = color.iter().copied().max().unwrap_or(0) as f32 / 255.0;
                let k_int = key_lum.powf(0.55);
                side = side.blend(rgb3(g, (0.14 + 0.14 * bright) * k_int));
                if app.white {
                    // High-luminance colours (white, bright yellow, cyan) wash out on white keycaps;
                    // darken the legend proportionally for crisp contrast and tint the cap lightly.
                    let lum = (0.299 * g[0] as f32 + 0.587 * g[1] as f32 + 0.114 * g[2] as f32) / 255.0;
                    let leg = if lum > 0.52 {
                        let k = 0.46 / lum;
                        g.map(|v| (v as f32 * k).round().min(255.0) as u8)
                    } else {
                        g
                    };
                    ink = rgb3(leg, 0.72 + 0.28 * bright);
                    top = top.blend(rgb3(g, (0.06 + 0.08 * bright) * if lum > 0.85 { 1.0 } else { 0.8 }));
                } else {
                    ink = rgb3(g, 0.55 + 0.45 * bright);
                }
            } else {
                ink.a = 0.4;
            }
            center = div().font_weight(FontWeight::BOLD).text_size(px(main_fs * scale)).child(main_lbl.clone()).into_any_element();
        }
        Page::Remap => {
            if let Some(d) = d {
                let code = d.keymap.layers[app.active_layer as usize][i];
                let lbl = crate::remap::keycap_label(code, k.width >= 2.0);
                if code == madctl::features::keymap::KC_TRANSPARENT {
                    ink.a = 0.28;
                } else if madctl::features::advanced::classify_keycode(code).is_some() || (0x7700..=0x770F).contains(&code) {
                    top = top.blend(rgba(accent_alpha(0x24)).into());
                }
                let fs = if lbl.len() >= 6 && k.width <= 1.25 { 10.0 } else if lbl.len() >= 4 && k.width <= 1.0 { 11.0 } else { 12.5 };
                center = div().text_size(px(fs * scale)).child(lbl).into_any_element();
            }
        }
        Page::Advanced => {
            if let Some(tag) = crate::advanced::key_advanced_badge(app, i) {
                corner = Some(tag.to_string());
                top = top.blend(rgba(accent_alpha(0x38)).into());
            }
            if let Some(d) = d {
                let code = d.keymap.layers[app.active_layer as usize][i];
                if code == madctl::features::keymap::KC_TRANSPARENT {
                    ink.a = 0.35;
                }
            }
        }
        _ => {}
    }
    }
    let drop_hl = is_libhmk && app.libhmk_drag_active && app.libhmk_drag_hover_key == Some(i);
    if sel {
        if app.white {
            top = top.blend(rgba(accent_alpha(0x4a)).into());
            side = side.blend(rgba(accent_alpha(0x30)).into());
        } else {
            top = top.blend(rgba(accent_alpha(0x30)).into());
        }
    }
    if drop_hl {
        top = top.blend(rgba(0x5ec27a55).into());
    }
    let sel_border: Hsla = if app.white { readable_accent_on_white(accent()) } else { rgb(accent()).into() };
    let focus_border: Hsla = if app.white {
        readable_accent_on_white(focus_ring_color())
    } else {
        rgb(focus_ring_color()).into()
    };
    let corner_ink = if remap_phys_corner {
        let mut muted_phys: Hsla = rgb(look.legend).into();
        muted_phys.a = if app.white { 0.45 } else { 0.42 };
        muted_phys
    } else if rt_corner_bold {
        if rt_bar_color == Some(0x14b8a6) {
            if app.white { readable_accent_on_white(0x14b8a6) } else { rgb(0x2dd4bf).into() }
        } else if app.white {
            readable_accent_on_white(accent())
        } else {
            rgb(accent()).into()
        }
    } else if sel {
        if app.white { readable_accent_on_white(accent()) } else { rgb(accent()).into() }
    } else if quick_corner {
        let mut muted_act: Hsla = rgb(look.legend).into();
        muted_act.a = if app.white { 0.56 } else { 0.52 };
        muted_act
    } else {
        ink
    };
    let cap_border = rgba(if app.white { 0x00000018 } else { 0xffffff0a });
    let top_glint = rgba(if app.white { 0xffffffaa } else { 0xffffff22 });
    let hover_border: Hsla = if app.white { rgba(0x1b1e2666).into() } else { rgb(0x6e7685).into() };
    let cap_radius = (5. * scale).max(3.);
    div()
        .id(("key", i))
        .absolute()
        .left(px(l))
        .top(px(t))
        .w(px(w))
        .h(px(h))
        .rounded(px((6. * scale).max(4.)))
        .bg(side)
        .border_2()
        .border_color(if drop_hl {
            rgb(OK).into()
        } else if sel {
            sel_border
        } else if kb_focused {
            focus_border
        } else {
            gpui::transparent_black()
        })
        .when(!sel && !drop_hl && !kb_focused, |d| d.hover(move |s| s.border_color(hover_border)))
        .cursor_pointer()
        .when(kb_focused, |d| {
            let out = (3.0 * scale).max(2.0);
            d.child(
                div()
                    .absolute()
                    .left(px(-out))
                    .top(px(-out))
                    .right(px(-out))
                    .bottom(px(-out))
                    .rounded(px(8. * scale))
                    .border_2()
                    .border_color(focus_border),
            )
        })
        .child(
            // sculpted double-shot PBT keycap top face above shaded skirt
            div()
                .absolute()
                .left(px((2. * scale).max(1.)))
                .top(px((1. * scale).max(0.5)))
                .right(px((2. * scale).max(1.)))
                .bottom(px(5. * scale))
                .rounded(px(cap_radius))
                .overflow_hidden()
                .bg(top)
                .border_1()
                .border_color(cap_border)
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13. * scale))
                .font_weight(FontWeight::MEDIUM)
                .text_color(ink)
                .when(rt_bar_color.is_none(), |d| {
                    // subtle 1 px top-edge specular chamfer highlight
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px((cap_radius - 1.0).max(2.)))
                            .border_t_1()
                            .border_color(top_glint),
                    )
                })
                .when_some(rt_bar_color, |d, bar_col| {
                    d.child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .h(px(2.5 * scale))
                            .bg(rgb(bar_col)),
                    )
                })
                .child(center)
                .when_some(adv_badge, |d, tag| {
                    let badge_bg = if app.white {
                        rgba(if live_press.is_some() { 0xffffffdd } else { 0x1b1e2614 })
                    } else {
                        rgba(0x0d0f13b8)
                    };
                    let badge_ink: Hsla = if app.white {
                        readable_accent_on_white(accent())
                    } else {
                        rgb(accent()).into()
                    };
                    d.child(
                        div()
                            .absolute()
                            .bottom(px(3.5 * scale))
                            .right(px(3.0 * scale))
                            .px(px(2.5 * scale))
                            .py(px(0.5 * scale))
                            .rounded(px((2.5 * scale).max(2.0)))
                            .bg(badge_bg)
                            .font_family(MONO_FONT)
                            .text_size(px(7.5 * scale))
                            .line_height(px(8.0 * scale))
                            .font_weight(FontWeight::BOLD)
                            .text_color(badge_ink)
                            .child(tag),
                    )
                })
                .when_some(live_press, |d, frac| {
                    let bar_bg: Hsla = if app.white {
                        readable_accent_on_white(accent())
                    } else {
                        rgb(accent()).into()
                    };
                    d.child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .right_0()
                            .h(px(2.5 * scale))
                            .bg(rgba(if app.white { 0x00000014 } else { 0x00000055 }))
                            .child(div().h_full().w(relative(frac)).bg(bar_bg)),
                    )
                }),
        )
        .when_some(corner, |d, v| {
            let top_off = if quick_corner || rt_corner_bold || remap_phys_corner {
                1.0 + 4.0 * scale
            } else {
                1.0 + 2.0 * scale
            };
            let font_sz = if remap_phys_corner {
                8.5
            } else if quick_corner {
                8.75
            } else {
                9.5
            };
            let mut lbl = div()
                .absolute()
                .top(px(top_off))
                .left(px(1.0 + 4.0 * scale))
                .font_family(MONO_FONT)
                .text_size(px(font_sz * scale))
                .text_color(corner_ink);
            if rt_corner_bold {
                lbl = lbl.font_weight(FontWeight::BOLD);
            }
            d.child(lbl.child(v))
        })
        .when(cal_done, |d| {
            let sz = (16.0 * scale).max(13.0);
            let icon_sz = (10.0 * scale).max(8.0);
            d.child(
                div()
                    .absolute()
                    .bottom(px(7. * scale))
                    .right(px(4. * scale))
                    .size(px(sz))
                    .rounded_full()
                    .bg(rgb(OK))
                    .border_1()
                    .border_color(rgb(0x1a1a1a))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(crate::widgets::icon(glyph::CHECK).size(px(icon_sz)).text_color(rgb(0x1a1a1a))),
            )
        })
        .when(check, |d| {
            let sz = (15.0 * scale).max(12.0);
            d.child(
                div()
                    .absolute()
                    .bottom(px(7. * scale))
                    .right(px(4. * scale))
                    .size(px(sz))
                    .rounded_full()
                    .bg(rgb(WARN))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px((10. * scale).max(8.5)))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(on_accent()))
                    .child("!"),
            )
        })
        .when(dirty, |d| {
            let dot = if is_libhmk && app.page == Page::Switch { WARN } else { accent() };
            let sz = (7.0 * scale).max(5.5);
            d.child(
                div()
                    .absolute()
                    .top(px(1.0 + 3.0 * scale))
                    .right(px(1.0 + 3.0 * scale))
                    .size(px(sz))
                    .rounded_full()
                    .bg(rgb(dot))
                    .border_1()
                    .border_color(rgb(0x1a1a1a)),
            )
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                this.key_down(i);
                cx.notify();
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.key_right_click(i, led_idx, cx);
                cx.notify();
            }),
        )
        .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
            if this.libhmk_drag_active {
                if this.libhmk_drag_hover_key != Some(i) {
                    this.libhmk_drag_hover_key = Some(i);
                    cx.notify();
                }
            } else if this.key_drag(i, e) {
                cx.notify();
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(move |this, _: &MouseUpEvent, _, cx| {
                if this.libhmk_drop_on_key(i, led_idx, cx) {
                    cx.stop_propagation();
                    cx.notify();
                }
            }),
        )
}

/// Tint per switch type on Switch Selector, in the colour of its picture
/// (none for the factory switch).
pub fn switch_tint(t: u8) -> Option<u32> {
    match t {
        madctl::features::performance::MODEL_SWITCH_TYPE => None,
        3 => Some(0x4fbf9a55), // jade
        5 => Some(0xe0a04055), // amber
        6 => Some(0xc8823a55), // amber pro
        _ => Some(0x5aa9c955),
    }
}

fn draft_same(a: f32, b: f32) -> bool {
    madctl::draft::same_mm(a, b)
}
