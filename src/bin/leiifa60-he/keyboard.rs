//! The keyboard, drawn in code so it fits any keycaps: a plain rounded case
//! (white or black) with the cable notch and front lip of the MAD60 HE V2,
//! flat keys with our own labels, and each key's real colour as glow around
//! its edges (and a lit legend on the Lighting page).
//!
//! Key grid: one key unit = 63 px, standard 60 % widths (madctl's layout
//! table, measured from MADLIONS's render; see assets/README.md).

use crate::theme::*;
use crate::{IndicatorPreview, Leiifa, LibhmkStudioMode, Page};
use gpui::{
    AnyElement, BoxShadow, Context, Div, FontWeight, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Rgba, div, point, prelude::*, px, relative, rgb, rgba,
};
use madctl::features::keymap::{LAYOUT, PhysicalKey};
use madctl::features::lighting::{self, Effect};
use madctl::libhmk::{AdvancedKeyData, LibhmkStatus, NUM_LAYERS, RGB_LED_COUNT, RgbColor};
use madctl::proto::{self, COLS, KEYS};
use madctl::switches;

pub const UNIT: f32 = 63.0;
const X0: f32 = 36.0;
const Y0: f32 = 18.0;
pub const CASE_W: f32 = 1000.0;
pub const CASE_H: f32 = 384.0;
const LIP: f32 = 44.0;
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
    case: 0xeef0f4, case_edge: 0xd0d5df, lip: 0xe1e4eb, plate: 0xbec4d0, plate_edge: 0xaab1bf,
    key: 0xf9fafc, key_side: 0xd9dee8, legend: 0x1b1e26, notch: 0xc6ccd8,
};

const BLACK: Look = Look {
    case: 0x1e2128, case_edge: 0x313744, lip: 0x171a20, plate: 0x0c0e12, plate_edge: 0x2a303c,
    key: 0x262b34, key_side: 0x191d24, legend: 0xe8ecf4, notch: 0x11141a,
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

fn c_arr(c: RgbColor) -> [u8; 3] {
    [c.r, c.g, c.b]
}

fn fn_key_mapped(st: &LibhmkStatus, layer: u8, led_idx: usize) -> bool {
    let kc = st.keymaps[layer as usize][led_idx];
    if kc != 0x00 && kc != 0x01 && kc != 0xD4 {
        return true;
    }
    let k = led_idx as u8;
    st.advanced_keys.iter().any(|ak| {
        ak.kind_id() != 0
            && ak.layer == layer
            && (ak.key == k || matches!(ak.data, AdvancedKeyData::NullBind { secondary_key, .. } if secondary_key == k))
    })
}

fn active_indicator_preview(app: &Leiifa) -> IndicatorPreview {
    if app.conn.usb_mode == madctl::iap::UsbMode::CustomLibhmk
        && app.page == Page::Lighting
        && app.libhmk_studio_mode == LibhmkStudioMode::Indicators
    {
        app.libhmk_ind_preview
    } else {
        IndicatorPreview::Off
    }
}

/// Apply firmware v2.09 Caps Lock & Fn Layer indicator overlay onto `out` for Live Keyboard Preview.
fn apply_indicator_preview(st: &LibhmkStatus, tachyon: bool, preview: IndicatorPreview, out: &mut [[u8; 3]; KEYS]) {
    let Some(ind) = st.indicators else { return };
    if preview == IndicatorPreview::Off || (tachyon && !ind.show_in_tachyon()) {
        return;
    }
    let active_layer = match preview {
        IndicatorPreview::Fn(l) => l.clamp(1, (NUM_LAYERS - 1) as u8),
        _ => 0,
    };
    if ind.fn_enabled() && active_layer >= 1 {
        let layer_c = c_arr(ind.fn_layer_colors[(active_layer - 1) as usize]);
        let trigger_kc = 0xC0 + active_layer;
        for (led_idx, pk) in LAYOUT.iter().enumerate().take(RGB_LED_COUNT) {
            let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
            let kc = st.keymaps[active_layer as usize][led_idx];
            if fn_key_mapped(st, active_layer, led_idx) {
                out[m_idx] = if ind.active_profile_highlight()
                    && (0xC8..=0xCF).contains(&kc)
                    && (kc - 0xC8) == st.profile
                {
                    [0xFF, 0xFF, 0xFF]
                } else if ind.smart_groups() {
                    match kc {
                        0x44..=0x50 => c_arr(ind.group_nav_color),
                        0x38..=0x43 | 0x64..=0x6F => c_arr(ind.group_fkey_color),
                        0x83..=0x9F => c_arr(ind.group_media_color),
                        0xC0..=0xD3 => c_arr(ind.group_sys_color),
                        _ => layer_c,
                    }
                } else {
                    layer_c
                };
            } else if st.keymaps[0][led_idx] == trigger_kc {
                out[m_idx] = layer_c;
            } else if ind.dim_unmapped() {
                out[m_idx] = out[m_idx].map(|v| v >> 3);
            }
        }
    }
    if ind.caps_enabled() && preview == IndicatorPreview::Caps {
        let caps_c = c_arr(ind.caps_color);
        let mut found = false;
        for (led_idx, pk) in LAYOUT.iter().enumerate().take(RGB_LED_COUNT) {
            if st.keymaps[0][led_idx] == 0x37 {
                found = true;
                if active_layer == 0 || !fn_key_mapped(st, active_layer, led_idx) {
                    out[proto::key_index(pk.row as usize, pk.col as usize)] = caps_c;
                }
            }
        }
        if !found
            && let Some(pk) = LAYOUT.get(28)
            && (active_layer == 0 || !fn_key_mapped(st, active_layer, 28))
        {
            out[proto::key_index(pk.row as usize, pk.col as usize)] = caps_c;
        }
    }
}

/// Each matrix position's colour as the draft (or keyboard) shows it now, and how bright (0-1).
pub fn key_colors(app: &Leiifa) -> ([[u8; 3]; KEYS], f32) {
    let mut out = [[0u8; 3]; KEYS];
    if app.conn.usb_mode == madctl::iap::UsbMode::CustomLibhmk {
        let Some(st) = &app.libhmk else { return (out, 0.0) };
        let Some(rgb_st) = st.rgb else { return (out, 0.0) };
        let cap = if rgb_st.brightness_unlock { 255u8 } else { madctl::libhmk::RGB_SOFT_CAP };
        let eff_b = rgb_st.brightness.min(cap);
        let lerp_c = |a: RgbColor, b: RgbColor, t: f32| -> [u8; 3] {
            let t = t.clamp(0.0, 1.0);
            [
                (a.r as f32 + (b.r as f32 - a.r as f32) * t).round().clamp(0.0, 255.0) as u8,
                (a.g as f32 + (b.g as f32 - a.g as f32) * t).round().clamp(0.0, 255.0) as u8,
                (a.b as f32 + (b.b as f32 - a.b as f32) * t).round().clamp(0.0, 255.0) as u8,
            ]
        };
        let dir_t = |row: usize, col: usize, dir: u8| -> f32 {
            match dir {
                1 => 1.0 - (col as f32 / 13.0),
                2 => row as f32 / 4.0,
                3 => 1.0 - (row as f32 / 4.0),
                4 => {
                    let (dx, dy) = ((col as f32 - 6.5) / 6.5, (row as f32 - 2.0) / 2.0);
                    ((dx * dx + dy * dy).sqrt() / 1.414).clamp(0.0, 1.0)
                }
                _ => col as f32 / 13.0,
            }
        };
        for (led_idx, pk) in LAYOUT.iter().enumerate().take(RGB_LED_COUNT) {
            let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
            let (r, col) = (pk.row as usize, pk.col as usize);
            let mut px_c = match rgb_st.base_mode {
                1 => c_arr(rgb_st.base_color_a),
                2 => lerp_c(rgb_st.base_color_a, rgb_st.base_color_b, dir_t(r, col, rgb_st.base_dir)),
                3 => c_arr(st.per_key[led_idx]),
                _ => [0, 0, 0],
            };
            if !rgb_st.tachyon_mode {
                for layer in &st.layers {
                    if layer.fx_type == 0 || layer.opacity == 0 {
                        continue;
                    }
                    let (src, a_scale) = match layer.fx_type {
                        1 => {
                            let h = (dir_t(r, col, layer.dir) * 360.0 * (255.0 / layer.width.max(1) as f32)) % 360.0;
                            let c = crate::hsv_to_rgb(h, 1.0, 1.0);
                            ([c.r, c.g, c.b], 1.0f32)
                        }
                        2 => {
                            let wave = ((dir_t(r, col, layer.dir) * std::f32::consts::TAU).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                            (lerp_c(layer.color_a, layer.color_b, wave), 1.0)
                        }
                        3 => (lerp_c(layer.color_a, layer.color_b, 0.65), 0.65),
                        _ => continue,
                    };
                    let alpha = (layer.opacity as f32 / 255.0) * a_scale;
                    px_c = [0, 1, 2].map(|ch| match layer.blend {
                        1 => (px_c[ch] as f32 + src[ch] as f32 * alpha).min(255.0) as u8,
                        2 => (255.0 - (255.0 - px_c[ch] as f32) * (255.0 - src[ch] as f32 * alpha) / 255.0) as u8,
                        3 => (src[ch] as f32 * alpha) as u8,
                        _ => (px_c[ch] as f32 + (src[ch] as f32 - px_c[ch] as f32) * alpha) as u8,
                    });
                }
            }
            out[m_idx] = px_c;
        }
        apply_indicator_preview(st, rgb_st.tachyon_mode, active_indicator_preview(app), &mut out);
        return (out, (eff_b as f32 / 255.0).clamp(0.0, 1.0));
    }

    let Some(d) = app.draft() else { return (out, 0.0) };
    let (li, cc) = (&d.light, &d.custom_colors);
    let main_bright = li.color.full_value();
    let (base_h, base_s, base_v) = crate::rgb_to_hsv(main_bright);
    let (sat, val) = (base_s.max(0.75), base_v.max(0.85));
    for (i, c) in out.iter_mut().enumerate() {
        let (r, col) = (i / COLS, i % COLS);
        let rgb_ = match li.effect {
            Effect::Off => lighting::Rgb::BLACK,
            Effect::Custom => cc.rows.get(r).and_then(|row| row.get(col)).copied().unwrap_or(lighting::Rgb::BLACK),
            Effect::Focus => {
                if r == 4 || col == 0 || col >= 12 || (r == 0 && col == 13) {
                    crate::hsv_to_rgb((base_h + 150.0) % 360.0, sat, val)
                } else {
                    main_bright
                }
            }
            Effect::GradientUpDown => crate::hsv_to_rgb((base_h + r as f32 * 52.0) % 360.0, sat, val),
            Effect::GradientLeftRight => crate::hsv_to_rgb((base_h + col as f32 * 24.0) % 360.0, sat, val),
            Effect::RainbowCycle => crate::hsv_to_rgb((col as f32 * 22.0 + r as f32 * 16.0) % 360.0, 0.9, 1.0),
            Effect::RainbowPinwheel => {
                let ang = (r as f32 - 2.0).atan2(col as f32 - 6.5).to_degrees().rem_euclid(360.0);
                crate::hsv_to_rgb(ang, 0.9, 1.0)
            }
            Effect::RainbowPinwheels => {
                let cx = if col < 7 { 3.0 } else { 10.0 };
                let ang = (r as f32 - 2.0).atan2(col as f32 - cx).to_degrees().rem_euclid(360.0);
                crate::hsv_to_rgb(ang, 0.9, 1.0)
            }
            Effect::FingertipRainbow => {
                let dist = ((col as f32 - 6.5).powi(2) + (r as f32 - 2.0).powi(2)).sqrt();
                crate::hsv_to_rgb((dist * 45.0) % 360.0, 0.9, 1.0)
            }
            Effect::Christmas => lighting::PRESET_COLORS[(r * 31 + col * 17 + 7) % 10],
            Effect::HueWave | Effect::HueBreathing => {
                let shift = ((col as f32 - 6.5) * 6.0).clamp(-35.0, 35.0);
                crate::hsv_to_rgb((base_h + shift).rem_euclid(360.0), base_s.max(0.5), base_v.max(0.5))
            }
            Effect::DigitalRain => match (r + col * 2) % 5 {
                0 => lighting::Rgb::new(0x90, 0xff, 0x90),
                1 => lighting::Rgb::new(0x00, 0xd8, 0x38),
                2 => lighting::Rgb::new(0x00, 0x70, 0x1c),
                _ => lighting::Rgb::new(0x00, 0x24, 0x0a),
            },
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

fn glow_color(c: [u8; 3]) -> [u8; 3] {
    let m = c.iter().copied().max().unwrap_or(0) as f32;
    if m < 1.0 { return c; }
    let k = 255.0 / m;
    c.map(|v| (v as f32 * k).min(255.0) as u8)
}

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

fn accent_hsla(white: bool, hex: u32) -> Hsla {
    if white { readable_accent_on_white(hex) } else { rgb(hex).into() }
}

fn abs_rect(l: f32, t: f32, w: f32, h: f32) -> Div {
    div().absolute().left(px(l)).top(px(t)).w(px(w)).h(px(h))
}

fn shadow_layer(color: u32, y: f32, blur: f32) -> BoxShadow {
    BoxShadow { color: rgba(color).into(), offset: point(px(0.), px(y)), blur_radius: px(blur), spread_radius: px(0.) }
}

fn keycap_font_size(lbl: &str, remapped: bool, width: f32) -> f32 {
    if !remapped {
        12.5
    } else if lbl.len() >= 6 && width <= 1.25 {
        9.5
    } else if lbl.len() >= 4 && width <= 1.0 {
        10.5
    } else {
        12.5
    }
}

pub fn render_scaled(app: &Leiifa, scale: f32, cx: &mut Context<Leiifa>) -> impl IntoElement {
    let look = if app.white { &WHITE } else { &BLACK };
    let (colors, bright) = key_colors(app);
    let is_libhmk = app.conn.usb_mode == madctl::iap::UsbMode::CustomLibhmk;
    let dirty = if is_libhmk {
        if app.page == Page::Switch {
            if app.libhmk_cal.is_none() { app.libhmk_flagged_keys() } else { Default::default() }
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
    let adv_hl: std::collections::BTreeSet<usize> = match (is_libhmk, app.page, &app.adv_editor) {
        (false, Page::Advanced, Some(ed)) => ed.highlighted_keys().into_iter().collect(),
        _ => Default::default(),
    };
    let check: std::collections::BTreeSet<usize> = match (is_libhmk, app.page, app.types()) {
        (false, Page::Switch, Some(t)) if app.calib.is_none() => {
            app.swing.flagged(crate::all_keys(), t).into_iter().map(|(i, _)| i).collect()
        }
        _ => Default::default(),
    };

    let s = scale;
    let (unit, x0, y0, gap, case_w, case_h, lip) = (UNIT * s, X0 * s, Y0 * s, GAP * s, CASE_W * s, CASE_H * s, LIP * s);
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
        if bright > 0.02 && colors[i] != [0, 0, 0] {
            let g = glow_color(colors[i]);
            let k_int = (colors[i].iter().copied().max().unwrap_or(0) as f32 / 255.0).powf(0.55);
            if lighting_page {
                let pad_o = gap + 1.0 * s;
                let a_o = ((0.45 + 0.55 * bright) * k_int).clamp(0.0, 0.96);
                outer_glows.push(abs_rect(l - pad_o, t - pad_o, w + 2.0 * pad_o, h + 2.0 * pad_o).rounded(px(4. * s)).bg(rgb3(g, a_o)).into_any_element());
                let pad_i = 1.5 * s;
                let g_hot = g.map(|v| (v as f32 + (255.0 - v as f32) * 0.25).round().min(255.0) as u8);
                let a_i = ((0.62 + 0.38 * bright) * k_int).clamp(0.0, 1.0);
                inner_glows.push(abs_rect(l - pad_i, t - pad_i, w + 2.0 * pad_i, h + 2.0 * pad_i).rounded(px(6. * s)).bg(rgb3(g_hot, a_i)).into_any_element());
            } else {
                let a = (0.24 + 0.48 * bright) * if app.white { 0.8 } else { 1.0 } * k_int;
                let pad = 1.5 * s;
                outer_glows.push(abs_rect(l - pad, t - pad, w + 2.0 * pad, h + 2.0 * pad).rounded(px(7. * s)).bg(rgb3(g, a * 0.65)).into_any_element());
            }
        }
        keys.push(
            key(app, look, k, i, led_idx, (l, t, w, h), s, colors[i], bright, dirty.contains(&i), check.contains(&i), adv_hl.contains(&i), cx)
                .into_any_element(),
        );
        x += k.width;
    }

    let (plate_color, plate_edge) = if lighting_page && bright > 0.02 {
        if app.white { (0x32343c, 0x454956) } else { (0x0a0b0d, 0x222630) }
    } else {
        (look.plate, look.plate_edge)
    };
    let case = rgb(look.case);
    let case_top_glint = rgba(if app.white { 0xffffffcc } else { 0xffffff16 });
    let (ear_x, ear_h) = ((14.0 * s).round(), (132.0 * s).round());
    div()
        .relative().flex_none().w(px(case_w)).h(px(case_h))
        // grounded shadow cast by the upper-left strap / USB-C ear (behind main chassis)
        .child(
            abs_rect(0., 0., ear_x + 4.0, ear_h)
                .rounded_tl(px(16. * s)).rounded_bl(px(12. * s)).bg(case)
                .shadow(vec![shadow_layer(0x00000048, 10., 20.), shadow_layer(0x0000004d, 2., 5.)]),
        )
        // main machined chassis with unbroken rounded corners, border, and two-layer studio shadow
        .child(
            abs_rect(ear_x, 0., case_w - ear_x, case_h)
                .rounded_tr(px(16. * s)).rounded_br(px(16. * s)).rounded_bl(px(16. * s))
                .bg(case).border_1().border_color(rgb(look.case_edge))
                .shadow(vec![shadow_layer(0x00000080, 14., 34.), shadow_layer(0x00000059, 2., 6.)])
                .child(div().absolute().inset_0().rounded_tr(px((15. * s).max(8.))).border_t_1().border_color(case_top_glint)),
        )
        // sculpted front lip
        .child(
            abs_rect(ear_x + 1.0, case_h - lip, case_w - ear_x - 2.0, lip - 1.0)
                .rounded_b(px(15. * s)).bg(rgb(look.lip)).border_t_1().border_color(rgb(look.case_edge)),
        )
        // upper-left strap / USB-C ear merged onto main chassis
        .child(
            abs_rect(0., 0., ear_x + 1.0, ear_h)
                .rounded_tl(px(16. * s)).rounded_bl(px(12. * s)).bg(case)
                .border_t_1().border_l_1().border_b_1().border_color(rgb(look.case_edge))
                .child(div().absolute().inset_0().rounded_tl(px((15. * s).max(8.))).border_t_1().border_color(case_top_glint)),
        )
        // 2 px interior bridge over ear/chassis join for fractional DPI
        .child(abs_rect(ear_x, 2., 2., (ear_h - 3.0).max(1.0)).bg(case))
        // precision USB-C left cable notch
        .child(abs_rect(6. * s, 16. * s, 12. * s, 92. * s).rounded_full().bg(rgb(look.notch)).border_1().border_color(rgb(look.case_edge)))
        // recessed switch plate well
        .child(abs_rect(x0 - 4.0 * s, y0 - 4.0 * s, 15.0 * unit + 8.0 * s, 5.0 * unit + 8.0 * s).rounded(px(6. * s)).bg(rgb(plate_color)).border_1().border_color(rgb(plate_edge)))
        .children(outer_glows)
        .children(inner_glows)
        .children(keys)
}

/// Active main-layer label for key `k`: returns user's Layer 0 remap when changed from QWERTY.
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
    let is_libhmk = app.conn.usb_mode == madctl::iap::UsbMode::CustomLibhmk;
    let prio_key_on = is_libhmk
        && app.libhmk.as_ref().and_then(|st| st.perf_config).is_some_and(|pc| pc.has_priority_key(led_idx));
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
    let main_fs = keycap_font_size(&main_lbl, main_remapped, k.width);
    let mut center: AnyElement = div().text_size(px(main_fs * scale)).child(main_lbl.clone()).into_any_element();
    let d = app.draft();

    if is_libhmk && app.page != Page::Lighting {
        let li = led_idx;
        if app.page == Page::Quick {
            quick_corner = true;
            if let Some(st) = app.libhmk.as_ref() {
                if li < madctl::libhmk::NUM_KEYS {
                    corner = Some(format!("{:.2}", st.key_actuation_mm(li, app.libhmk_key_travel(li))));
                    if st.key_rt_enabled(li) {
                        let cont = st.key_rt_continuous(li);
                        let tint = if cont {
                            if app.white { 0x14b8a626 } else { 0x14b8a638 }
                        } else {
                            accent_alpha(if app.white { 0x22 } else { 0x32 })
                        };
                        top = top.blend(rgba(tint).into());
                        rt_bar_color = Some(if cont { 0x14b8a6 } else { accent() });
                        rt_corner_bold = true;
                    }
                }
                let k_u8 = li as u8;
                adv_badge = st.advanced_keys.iter().find_map(|ak| {
                    if ak.kind_id() == 0 || ak.layer != 0 { return None; }
                    let hit = ak.key == k_u8 || matches!(ak.data, AdvancedKeyData::NullBind { secondary_key, .. } if secondary_key == k_u8);
                    hit.then_some(match ak.data {
                        AdvancedKeyData::NullBind { behavior: 4, .. } => "RS",
                        AdvancedKeyData::NullBind { .. } => "SOCD",
                        AdvancedKeyData::Dks { .. } => "DKS",
                        AdvancedKeyData::TapHold { .. } => "MT",
                        AdvancedKeyData::Toggle { .. } => "TGL",
                        AdvancedKeyData::Macro { .. } => "MAC",
                        AdvancedKeyData::None => "",
                    })
                }).filter(|s| !s.is_empty());
                if prio_key_on && st.perf_config.is_some_and(|pc| pc.hyper_tachyon) {
                    if adv_badge.is_none() {
                        adv_badge = Some("T2");
                    }
                    if rt_bar_color.is_none() {
                        rt_bar_color = Some(OK);
                    }
                }
            }
            let depth_mm = app.libhmk_live_mm(li, i);
            if depth_mm > 0.05 {
                let frac = (depth_mm / app.libhmk_key_travel(li).max(0.5)).clamp(0.0, 1.0);
                live_press = Some(frac);
                let mut c: Hsla = rgb(accent()).into();
                c.a = if app.white { 0.18 + 0.42 * frac } else { 0.16 + 0.32 * frac };
                top = top.blend(c);
            }
            if corner.is_some() {
                center = div().pt(px(4.5 * scale)).text_size(px(main_fs * scale)).when(main_remapped, |e| e.font_weight(FontWeight::SEMIBOLD)).child(main_lbl.clone()).into_any_element();
            }
        } else if app.page == Page::Rapid {
            if let Some(st) = app.libhmk.as_ref() && li < madctl::libhmk::NUM_KEYS {
                if st.key_rt_enabled(li) {
                    top = top.blend(rgba(accent_alpha(if app.white { 0x30 } else { 0x42 })).into());
                    rt_bar_color = Some(if st.key_rt_continuous(li) { 0x14b8a6 } else { accent() });
                    rt_corner_bold = true;
                    corner = crate::libhmk_ui::keyboard_key_badge(app, li);
                } else {
                    ink.a = 0.55;
                }
            }
        } else if let Some(badge) = crate::libhmk_ui::keyboard_key_badge(app, li) {
            if app.page == Page::Remap && app.libhmk_remap_subtab == 0 {
                let layer = (app.libhmk_layer as usize).min(NUM_LAYERS - 1);
                let cur_code = app.libhmk.as_ref().and_then(|st| st.keymaps[layer].get(li).copied()).unwrap_or(0x00);
                let is_trans = cur_code == 0x01;
                let is_none = cur_code == 0x00;
                let is_remapped = !is_trans && !is_none && (layer != 0 || cur_code != crate::libhmk_ui::default_main_keycode(li));
                if is_trans {
                    ink.a = 0.24;
                } else if is_none {
                    ink.a = 0.28;
                    top = top.blend(rgba(if app.white { 0x00000014 } else { 0x00000044 }).into());
                } else if is_remapped {
                    top = top.blend(rgba(accent_alpha(if app.white { 0x26 } else { 0x38 })).into());
                    rt_bar_color = Some(accent());
                    ink = accent_hsla(app.white, accent());
                    let phys = short_label(k);
                    if phys != badge {
                        corner = Some(phys.to_string());
                        remap_phys_corner = true;
                    }
                }
                let fs = keycap_font_size(&badge, true, k.width);
                center = div()
                    .text_size(px(fs * scale))
                    .when(is_remapped, |e| e.font_weight(FontWeight::BOLD).when(remap_phys_corner, |e| e.pt(px(7.0 * scale))))
                    .child(badge)
                    .into_any_element();
            } else {
                if app.page == Page::Advanced || (app.page == Page::Remap && app.libhmk_remap_subtab != 0) {
                    top = top.blend(rgba(accent_alpha(0x38)).into());
                }
                corner = Some(badge);
            }
        }
        if app.page == Page::Actuation {
            if prio_key_on {
                top = top.blend(rgba(accent_alpha(if app.white { 0x1e } else { 0x2c })).into());
                rt_bar_color = Some(if app.libhmk.as_ref().and_then(|st| st.perf_config).is_some_and(|pc| pc.hyper_tachyon) { OK } else { accent() });
                adv_badge = Some("T2");
            }
            let depth_mm = app.libhmk_live_mm(li, i);
            if depth_mm > 0.05 {
                let mut c: Hsla = rgb(accent()).into();
                c.a = (depth_mm / app.libhmk_key_travel(li).max(0.5)).clamp(0.25, 0.9);
                top = top.blend(c);
            }
        }
        if app.page == Page::Switch {
            if let Some(c) = switch_tint(app.libhmk_key_switch_type(li)) {
                top = top.blend(rgba(c).into());
            }
            if let Some((targets, pressed)) = &app.libhmk_cal && targets.contains(&i) {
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
                    let travel = app.types().and_then(|t| t.get(i).copied()).and_then(switches::get).map(|s| s.travel_max).filter(|t| *t > 0.5).unwrap_or(4.0);
                    let frac = (depth / travel).clamp(0.0, 1.0);
                    live_press = Some(frac);
                    let mut c: Hsla = rgb(accent()).into();
                    c.a = if app.white { 0.18 + 0.42 * frac } else { 0.16 + 0.32 * frac };
                    top = top.blend(c);
                }
                if corner.is_some() {
                    center = div().pt(px(4.5 * scale)).text_size(px(main_fs * scale)).when(main_remapped, |e| e.font_weight(FontWeight::SEMIBOLD)).child(main_lbl.clone()).into_any_element();
                }
            }
            Page::Actuation => {
                corner = d.map(|d| format!("{:.2}", d.actuation[i]));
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
                        corner = Some(if madctl::draft::same_mm(r.press, r.release) { format!("{:.2}", r.press) } else { format!("{:.2}/{:.2}", r.press, r.release) });
                    } else {
                        ink.a = 0.55;
                    }
                }
            }
            Page::Switch => {
                if let Some(t) = app.types().map(|t| t[i]) {
                    corner = Some(format!("{:.1} mm", switches::get(t).map(|s| s.travel_max).unwrap_or(0.0)));
                    if let Some(c) = switch_tint(t) {
                        top = top.blend(rgba(c).into());
                    }
                }
                if let Some(cal) = &app.calib && cal.progress.targets.contains(&i) {
                    cal_done = cal.progress.pressed(i);
                    top = top.blend(rgba(if cal_done { 0x5ec27a88 } else { 0xe6a23c99 }).into());
                }
            }
            Page::Lighting => {
                if bright > 0.02 && color != [0, 0, 0] {
                    let g = glow_color(color);
                    let k_int = (color.iter().copied().max().unwrap_or(0) as f32 / 255.0).powf(0.55);
                    side = side.blend(rgb3(g, (0.14 + 0.14 * bright) * k_int));
                    if app.white {
                        let lum = (0.299 * g[0] as f32 + 0.587 * g[1] as f32 + 0.114 * g[2] as f32) / 255.0;
                        let leg = if lum > 0.52 { let k = 0.46 / lum; g.map(|v| (v as f32 * k).round().min(255.0) as u8) } else { g };
                        ink = rgb3(leg, 0.72 + 0.28 * bright);
                        top = top.blend(rgb3(g, (0.06 + 0.08 * bright) * if lum > 0.85 { 1.0 } else { 0.8 }));
                    } else {
                        ink = rgb3(g, 0.55 + 0.45 * bright);
                    }
                } else {
                    ink.a = 0.4;
                }
                // Show mapped Fn key legend on the lit keys during Indicators Fn-layer Live Preview!
                let (lbl, fs) = match (active_indicator_preview(app), app.libhmk.as_ref()) {
                    (IndicatorPreview::Fn(l), Some(st)) if led_idx < RGB_LED_COUNT => {
                        let kc = st.keymaps[l.clamp(1, 3) as usize][led_idx];
                        if kc != 0x00 && kc != 0x01 && kc != 0xD4 {
                            let s_lbl = madctl::libhmk::kc_name(kc).to_string();
                            let sz = keycap_font_size(&s_lbl, true, k.width);
                            (s_lbl, sz)
                        } else {
                            (main_lbl.clone(), main_fs)
                        }
                    }
                    _ => (main_lbl.clone(), main_fs),
                };
                center = div().font_weight(FontWeight::BOLD).text_size(px(fs * scale)).child(lbl).into_any_element();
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
                if d.is_some_and(|d| d.keymap.layers[app.active_layer as usize][i] == madctl::features::keymap::KC_TRANSPARENT) {
                    ink.a = 0.35;
                }
            }
            _ => {}
        }
    }

    let drop_hl = is_libhmk && app.libhmk_drag_active && app.libhmk_drag_hover_key == Some(i);
    if sel {
        top = top.blend(rgba(accent_alpha(if app.white { 0x4a } else { 0x30 })).into());
        if app.white {
            side = side.blend(rgba(accent_alpha(0x30)).into());
        }
    }
    if drop_hl {
        top = top.blend(rgba(0x5ec27a55).into());
    }
    let sel_border = accent_hsla(app.white, accent());
    let focus_border = accent_hsla(app.white, focus_ring_color());
    let corner_ink = if remap_phys_corner {
        let mut c: Hsla = rgb(look.legend).into();
        c.a = if app.white { 0.45 } else { 0.42 };
        c
    } else if rt_corner_bold {
        if rt_bar_color == Some(0x14b8a6) {
            if app.white { readable_accent_on_white(0x14b8a6) } else { rgb(0x2dd4bf).into() }
        } else {
            sel_border
        }
    } else if sel {
        sel_border
    } else if quick_corner {
        let mut c: Hsla = rgb(look.legend).into();
        c.a = if app.white { 0.56 } else { 0.52 };
        c
    } else {
        ink
    };
    let cap_border = rgba(if app.white { 0x00000018 } else { 0xffffff0a });
    let top_glint = rgba(if app.white { 0xffffffaa } else { 0xffffff22 });
    let hover_border: Hsla = if app.white { rgba(0x1b1e2666).into() } else { rgb(0x6e7685).into() };
    let cap_radius = (5. * scale).max(3.);

    abs_rect(l, t, w, h)
        .id(("key", i))
        .rounded(px((6. * scale).max(4.)))
        .bg(side)
        .border_2()
        .border_color(if drop_hl { rgb(OK).into() } else if sel { sel_border } else if kb_focused { focus_border } else { gpui::transparent_black() })
        .when(!sel && !drop_hl && !kb_focused, |d| d.hover(move |s| s.border_color(hover_border)))
        .cursor_pointer()
        .when(kb_focused, |d| {
            let out = (3.0 * scale).max(2.0);
            d.child(div().absolute().left(px(-out)).top(px(-out)).right(px(-out)).bottom(px(-out)).rounded(px(8. * scale)).border_2().border_color(focus_border))
        })
        .child(
            div()
                .absolute().left(px((2. * scale).max(1.))).top(px((1. * scale).max(0.5))).right(px((2. * scale).max(1.))).bottom(px(5. * scale))
                .rounded(px(cap_radius)).overflow_hidden().bg(top).border_1().border_color(cap_border)
                .flex().items_center().justify_center().text_size(px(13. * scale)).font_weight(FontWeight::MEDIUM).text_color(ink)
                .when(rt_bar_color.is_none(), |d| {
                    d.child(div().absolute().inset_0().rounded(px((cap_radius - 1.0).max(2.))).border_t_1().border_color(top_glint))
                })
                .when_some(rt_bar_color, |d, bar_col| {
                    d.child(div().absolute().top_0().left_0().right_0().h(px(2.5 * scale)).bg(rgb(bar_col)))
                })
                .child(center)
                .when_some(adv_badge, |d, tag| {
                    let badge_bg = if app.white { rgba(if live_press.is_some() { 0xffffffdd } else { 0x1b1e2614 }) } else { rgba(0x0d0f13b8) };
                    d.child(
                        div()
                            .absolute().bottom(px(3.5 * scale)).right(px(3.0 * scale)).px(px(2.5 * scale)).py(px(0.5 * scale))
                            .rounded(px((2.5 * scale).max(2.0))).bg(badge_bg).font_family(MONO_FONT)
                            .text_size(px(7.5 * scale)).line_height(px(8.0 * scale)).font_weight(FontWeight::BOLD).text_color(sel_border)
                            .child(tag),
                    )
                })
                .when_some(live_press, |d, frac| {
                    d.child(
                        div()
                            .absolute().bottom_0().left_0().right_0().h(px(2.5 * scale))
                            .bg(rgba(if app.white { 0x00000014 } else { 0x00000055 }))
                            .child(div().h_full().w(relative(frac)).bg(sel_border)),
                    )
                }),
        )
        .when_some(corner, |d, v| {
            let top_off = if quick_corner || rt_corner_bold || remap_phys_corner { 1.0 + 4.0 * scale } else { 1.0 + 2.0 * scale };
            let font_sz = if remap_phys_corner { 8.5 } else if quick_corner { 8.75 } else { 9.5 };
            d.child(
                div()
                    .absolute().top(px(top_off)).left(px(1.0 + 4.0 * scale))
                    .font_family(MONO_FONT).text_size(px(font_sz * scale)).text_color(corner_ink)
                    .when(rt_corner_bold, |l| l.font_weight(FontWeight::BOLD))
                    .child(v),
            )
        })
        .when(cal_done, |d| {
            d.child(
                div()
                    .absolute().bottom(px(7. * scale)).right(px(4. * scale)).size(px((16.0 * scale).max(13.0)))
                    .rounded_full().bg(rgb(OK)).border_1().border_color(rgb(0x1a1a1a))
                    .flex().items_center().justify_center()
                    .child(crate::widgets::icon(glyph::CHECK).size(px((10.0 * scale).max(8.0))).text_color(rgb(0x1a1a1a))),
            )
        })
        .when(check, |d| {
            d.child(
                div()
                    .absolute().bottom(px(7. * scale)).right(px(4. * scale)).size(px((15.0 * scale).max(12.0)))
                    .rounded_full().bg(rgb(WARN)).flex().items_center().justify_center()
                    .text_size(px((10. * scale).max(8.5))).font_weight(FontWeight::BOLD).text_color(rgb(on_accent())).child("!"),
            )
        })
        .when(dirty, |d| {
            let dot = if is_libhmk && app.page == Page::Switch { WARN } else { accent() };
            d.child(
                div()
                    .absolute().top(px(1.0 + 3.0 * scale)).right(px(1.0 + 3.0 * scale)).size(px((7.0 * scale).max(5.5)))
                    .rounded_full().bg(rgb(dot)).border_1().border_color(rgb(0x1a1a1a)),
            )
        })
        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _: &MouseDownEvent, _, cx| {
            this.key_down(i);
            cx.notify();
        }))
        .on_mouse_down(MouseButton::Right, cx.listener(move |this, _: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            this.key_right_click(i, led_idx, cx);
            cx.notify();
        }))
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
        .on_mouse_up(MouseButton::Left, cx.listener(move |this, _: &MouseUpEvent, _, cx| {
            if this.libhmk_drop_on_key(i, led_idx, cx) {
                cx.stop_propagation();
                cx.notify();
            }
        }))
}

/// Tint per switch type on Switch Selector, in the colour of its picture (none for factory switch).
pub fn switch_tint(t: u8) -> Option<u32> {
    match t {
        madctl::features::performance::MODEL_SWITCH_TYPE => None,
        3 => Some(0x4fbf9a55),
        5 => Some(0xe0a04055),
        6 => Some(0xc8823a55),
        _ => Some(0x5aa9c955),
    }
}
