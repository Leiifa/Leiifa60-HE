//! Custom `libhmk` (`373B:1123`) studio pages.
//! Stock HE 1.01 (`373B:1122`) pages stay untouched.

use crate::fx;
use crate::help::Topic;
use crate::pages::help;
use crate::theme::*;
use crate::widgets::*;
use crate::{
    ColorPart, IndicatorPreview, Leiifa, LibhmkColorSlot, LibhmkDragPayload, LibhmkField, LibhmkStudioMode, Page, Val,
    hsv_to_rgb,
};
use gpui::{
    AnyElement, ColorSpace, Context, Div, FontWeight, Hsla, Length, MouseButton, MouseDownEvent, Rgba, Stateful,
    canvas, div, linear_color_stop, linear_gradient, prelude::*, px, relative, rgb,
};
use madctl::features::keymap::LAYOUT;
use madctl::libhmk::{
    Actuation, ActuationHd, AdvancedKey, AdvancedKeyData, KEYCODE_GROUPS, LibhmkStatus, MACRO_NODE_NONE, MacroNode,
    NULL_BIND_BEHAVIORS, NUM_KEYS, NUM_LAYERS, NUM_MACRO_NODES, NUM_PROFILES, PERF_MAX_PRIORITY_KEYS,
    PERF_MAX_PRIORITY_MUXES, PERF_PRIORITY_PRESETS, RGB_BASE_MODES, RGB_BLEND_MODES,
    RGB_DIRS, RGB_IND_ACTIVE_PROFILE, RGB_IND_CAPS_EN, RGB_IND_FN_DIM_UNMAPPED, RGB_IND_FN_EN,
    RGB_IND_FN_SMART_GROUPS, RGB_IND_SHOW_IN_TACHYON, RGB_MAX_LAYERS, RGB_PRESETS, RGB_SOFT_CAP, RgbColor,
    RgbGlobalState, RgbIndicators, RgbLayer, display_mm_for, gamepad_btn_name, kc_name, mm_to_dist_for,
};
use madctl::proto;

type Cx<'a> = Context<'a, Leiifa>;

fn key_label(idx: u8) -> &'static str { LAYOUT.get(idx as usize).map(|k| k.label).unwrap_or("?") }
fn short_key_label(idx: u8) -> &'static str { LAYOUT.get(idx as usize).map(crate::keyboard::short_label).unwrap_or("?") }

fn short_gamepad_badge(btn: u8) -> &'static str {
    const NAMES: [&str; 26] = [
        "", "A", "B", "X", "Y", "D↑", "D↓", "D←", "D→", "Start", "Back", "Home", "L3", "R3", "LB", "RB",
        "LS↑", "LS↓", "LS←", "LS→", "RS↑", "RS↓", "RS←", "RS→", "LT", "RT",
    ];
    NAMES.get(btn as usize).copied().unwrap_or_else(|| gamepad_btn_name(btn))
}

/// Free a linked list of `MacroNode`s starting at `head`, guarding against cycles.
pub fn free_macro_chain(nodes: &mut [MacroNode; NUM_MACRO_NODES], head: u8) {
    let mut cur = head as usize;
    for _ in 0..NUM_MACRO_NODES {
        if cur >= NUM_MACRO_NODES { break; }
        let next = nodes[cur].next as usize;
        nodes[cur] = MacroNode::default();
        if next == MACRO_NODE_NONE as usize { break; }
        cur = next;
    }
}

/// Read a linked list of `MacroNode`s starting at `head` into `(keycode, action, delay)` steps.
pub fn read_macro_chain(nodes: &[MacroNode; NUM_MACRO_NODES], head: u8) -> Vec<(u8, u8, u16)> {
    let (mut out, mut visited, mut cur) = (Vec::new(), [false; NUM_MACRO_NODES], head as usize);
    while cur < NUM_MACRO_NODES && !visited[cur] {
        visited[cur] = true;
        let n = nodes[cur];
        if n.action != 0 { out.push((n.keycode, n.action, n.delay)); }
        let next = n.next as usize;
        if next == MACRO_NODE_NONE as usize { break; }
        cur = next;
    }
    out
}

/// Default ANSI QWERTY keycode for a key on Layer 0 (used by right-click quick reset).
pub fn default_main_keycode(led_idx: usize) -> u8 {
    build_remap_preset(0).get(led_idx).copied().unwrap_or(0x00)
}

fn short_dir_label(d: u8) -> &'static str {
    match d { 1 => "R to L", 2 => "T to B", 3 => "B to T", 4 => "Radial", _ => "L to R" }
}

fn preset_label(pid: u8) -> &'static str {
    const NAMES: [&str; 8] = [
        "Leiifa Amber", "Deep Teal RT", "Spectrum Spark", "Stealth Touch",
        "Synthwave Ripple", "Breathing Ember", "Tachyon Esports", "Lights Out",
    ];
    NAMES.get(pid as usize).copied().unwrap_or("Custom")
}

fn short_fx_name(t: u8) -> &'static str {
    const NAMES: [&str; 7] = ["Off", "Rainbow Wave", "Dual Wave", "Breathing", "Reactive", "Shockwave", "RT Glow"];
    NAMES.get(t as usize).copied().unwrap_or("Off")
}

// ---------------------------------------------------------------- Shared Layout Primitives

fn hmk_card() -> Div { card() }
/// Natural-height card for vertical stacks inside a `flex_col` container.
fn hmk_stacked_card() -> Div { card().flex_none().flex_basis(Length::Auto).w_full() }
fn hmk_title(t: &str, enabled: bool) -> Div { card_title(t, false, enabled) }
fn hmk_body(t: &str, enabled: bool) -> Div { body_text(t, enabled) }
fn divider() -> Div { div().h(px(1.)).w_full().bg(rgb(LINE_SUBTLE)) }

fn hex_hsla(hex: u32, a: f32) -> Hsla {
    Rgba { r: ((hex >> 16) & 0xff) as f32 / 255.0, g: ((hex >> 8) & 0xff) as f32 / 255.0, b: (hex & 0xff) as f32 / 255.0, a }.into()
}

fn scope_badge(text: String, active: bool) -> Div {
    status_pill(text, if active { accent() } else { MUTED }, if active { PANEL_HI } else { FIELD }, if active { LINE } else { LINE_SUBTLE })
}

fn popover_rect(b: gpui::Bounds<gpui::Pixels>, min_w: f32, est_h: f32, vw: f32, vh: f32) -> (f32, f32, f32) {
    const M: f32 = 8.0;
    let w = f32::from(b.size.width).max(min_w);
    let (bx, by, bh) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.height));
    let below = by + bh + 6.0;
    let top = if below + est_h > vh - M { (by - 6.0 - est_h).max(M) } else { below };
    (bx.clamp(M, (vw - w - M).max(M)), top, w)
}

fn popover_shell(id: &'static str, left: f32, top: f32, w: f32) -> Stateful<Div> {
    div()
        .id(id).absolute().left(px(left)).top(px(top)).w(px(w))
        .flex().flex_col().rounded_xl().bg(rgb(0x181c25)).border_1().border_color(rgb(LINE))
        .shadow_lg().occlude().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

fn loading_card(title: &str, app: &Leiifa, cx: &mut Cx) -> Div {
    let (busy, failed) = (app.busy(), app.libhmk_fetch_failed);
    hmk_stacked_card()
        .child(hmk_title(title, true))
        .child(hmk_body(
            if failed { "Could not read keyboard settings. Close any other app using the keyboard's USB connection, then click Retry." }
            else { "Reading keyboard settings..." },
            true,
        ))
        .child(div().flex().child(
            button("hmk-retry", if failed { "Retry" } else { "Refresh" }, !busy).on_click(cx.listener(|this, _, _, cx| {
                if !this.busy() { this.libhmk_fetch_failed = false; this.refresh_libhmk(); cx.notify(); }
            })),
        ))
}

#[allow(clippy::too_many_arguments)]
fn live_travel_row(led_idx: usize, d: f32, travel: f32, marker_frac: f32, active: bool, active_col: u32, badge: Option<(&'static str, f32)>, mm_w: f32) -> Div {
    let d_frac = (d / travel).clamp(0.0, 1.0);
    div()
        .flex().items_center().gap_3().w_full().text_size(px(12.5))
        .child(div().w(px(54.)).flex_none().font_weight(FontWeight::BOLD).text_color(rgb(if active { active_col } else { TEXT })).whitespace_nowrap().overflow_hidden().child(short_key_label(led_idx as u8)))
        .child(
            div().relative().flex_1().min_w(px(80.)).h(px(8.)).rounded_full().bg(rgb(TRACK))
                .child(div().absolute().left_0().top_0().h_full().w(relative(d_frac)).rounded_full().bg(rgb(if active { active_col } else { 0x8a8c93 })))
                .child(div().absolute().top(px(-3.)).left(relative(marker_frac)).w(px(2.)).h(px(14.)).bg(rgb(TEXT))),
        )
        .child(div().w(px(mm_w)).flex_none().font_family(MONO_FONT).text_color(rgb(if active || d > 0.05 { TEXT } else { BODY })).whitespace_nowrap().child(format!("{d:.2} mm")))
        .when_some(badge, |row, (lbl, badge_w)| {
            row.child(div().w(px(badge_w)).flex_none().flex().justify_end().when(active, |el| el.child(status_pill(lbl, OK, OK_BG, OK_BORDER))))
        })
}

// ---------------------------------------------------------------- Shared Interactive Controls

pub fn libhmk_slider(app: &Leiifa, f: LibhmkField, vertical: bool, len: f32, enabled: bool, cx: &mut Cx) -> impl IntoElement {
    let (lo, hi, _) = app.libhmk_range(f);
    let val = app.libhmk_field_value(f);
    let fr = val.map(|v| ((v - lo) / (hi - lo).max(0.001)).clamp(0.0, 1.0)).unwrap_or(0.0);
    let store = app.libhmk_slider_bounds.clone();
    let thumb = slider_thumb(enabled).absolute();
    let track = div().absolute().rounded_full().bg(rgb(TRACK));
    let fill = div().absolute().rounded_full().bg(rgb(accent()));
    div()
        .id(("hmk-slider", f as usize)).relative()
        .map(|d| if vertical { d.flex_none().w(px(16.)).h(px(len)) } else { d.flex_1().min_w(px(60.)).h(px(16.)) })
        .when(!enabled, |d| d.opacity(0.45)).when(enabled, |d| d.cursor_pointer())
        .child(canvas(move |b, _, _| { store.borrow_mut().insert(f, b); }, |_, _, _, _| {}).absolute().size_full())
        .map(|d| if vertical {
            let pos = fr * len;
            d.child(track.left(px(6.)).top_0().w(px(4.)).h(px(len)))
                .when(enabled && val.is_some(), |d| d.child(fill.left(px(6.)).top_0().w(px(4.)).h(px(pos))))
                .child(thumb.left_0().top(px((pos - 8.0).clamp(0.0, len - 16.0))))
        } else {
            d.child(track.top(px(6.)).left_0().right_0().h(px(4.)))
                .when(enabled && val.is_some(), |d| d.child(fill.top(px(6.)).left_0().h(px(4.)).w(relative(fr))))
                .child(thumb.top_0().left(relative(fr)).ml(px(-8.)))
        })
        .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, _, cx| {
            if enabled { this.libhmk_start_slider(f, vertical, e.position); cx.notify(); }
        }))
}

pub fn libhmk_number_box(app: &Leiifa, f: LibhmkField, enabled: bool, cx: &mut Cx) -> impl IntoElement {
    let editing = app.libhmk_num_editing.as_ref().filter(|(e, _)| *e == f).map(|(_, t)| t.clone());
    let text = match (&editing, app.libhmk_field_val(f)) {
        (Some(t), _) => format!("{t}|"),
        (None, Val::Same(v)) if f.is_int() => format!("{v:.0}"),
        (None, Val::Same(v)) => format!("{v:.2}"),
        (None, Val::Mixed(..)) => "mixed".into(),
        (None, Val::None) => "-".into(),
    };
    let arrow = |n: usize, g: &'static str, dir: f32, cx: &mut Cx| {
        div()
            .id(("hmk-step", f as usize * 2 + n)).w(px(22.)).h(px(16.)).flex().items_center().justify_center()
            .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(rgb(PANEL_HOVER))))
            .child(icon(g).size(px(12.)).text_color(rgb(if enabled { BODY } else { FAINT })))
            .on_click(cx.listener(move |this, _, _, cx| {
                if enabled { this.libhmk_num_editing = None; this.libhmk_step_field(f, dir, cx); cx.notify(); }
            }))
    };
    let (up, dn) = (arrow(0, glyph::CHEV_UP, 1.0, cx), arrow(1, glyph::CHEV_DOWN, -1.0, cx));
    div()
        .flex().flex_none().items_center().w(px(110.)).h(px(34.)).rounded_md().overflow_hidden().bg(rgb(FIELD))
        .border_1().border_color(rgb(if editing.is_some() { accent() } else if enabled { LINE } else { LINE_SUBTLE }))
        .child(
            div()
                .id(("hmk-num", f as usize)).flex().flex_1().min_w_0().h_full().items_center().justify_between().gap_1().pl(px(9.)).pr(px(6.))
                .when(enabled, |d| d.cursor_text())
                .child(div().font_family(MONO_FONT).text_size(px(13.)).text_color(rgb(if enabled { TEXT } else { FAINT })).whitespace_nowrap().child(text))
                .child(div().flex_none().font_family(MONO_FONT).text_size(px(11.5)).text_color(rgb(if enabled { MUTED } else { FAINT })).whitespace_nowrap().child(f.unit()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if enabled { this.libhmk_start_num_editing(f); cx.notify(); }
                })),
        )
        .child(div().w(px(1.)).h_full().bg(rgb(LINE_SUBTLE)))
        .child(div().flex().flex_col().flex_none().child(up).child(dn))
}

fn libhmk_compact_pct_box(app: &Leiifa, f: LibhmkField, bg_col: u32, enabled: bool, cx: &mut Cx) -> impl IntoElement {
    let editing = app.libhmk_num_editing.as_ref().filter(|(e, _)| *e == f).map(|(_, t)| t.clone());
    let text = match (&editing, app.libhmk_field_value(f)) {
        (Some(t), _) => format!("{t}|"),
        (None, Some(v)) => format!("{v:.0}"),
        (None, None) => "-".into(),
    };
    div()
        .id(("hmk-pnum", f as usize)).flex().flex_none().items_center().justify_between().gap_1().w(px(64.)).h(px(30.)).px_2().rounded_md().bg(rgb(bg_col))
        .border_1().border_color(rgb(if editing.is_some() { accent() } else if enabled { LINE } else { LINE_SUBTLE }))
        .when(enabled, |d| d.cursor_text())
        .child(div().font_family(MONO_FONT).text_size(px(12.)).text_color(rgb(if enabled { TEXT } else { FAINT })).whitespace_nowrap().child(text))
        .child(div().flex_none().font_family(MONO_FONT).text_size(px(11.5)).text_color(rgb(if enabled { MUTED } else { FAINT })).whitespace_nowrap().child(f.unit()))
        .on_click(cx.listener(move |this, _, _, cx| {
            if enabled { this.libhmk_start_num_editing(f); cx.notify(); }
        }))
}

// ---------------------------------------------------------------- Sidebar Profiles

const PROFILE_GLOW_COLORS: [u32; 4] = [0x6366f1, 0x38bdf8, 0x34d399, 0xc084fc];
pub fn profile_glow_color(idx: usize) -> u32 { PROFILE_GLOW_COLORS[idx.min(3)] }

fn profile_icon_circle(p: u8, icon_path: &'static str, active: bool, size: f32) -> Div {
    let col = profile_glow_color(p as usize);
    div()
        .relative().size(px(size)).flex_none().rounded_full().bg(rgb(if active { PANEL_HI } else { FIELD }))
        .map(|d| if active { d.border_2().border_color(rgb(col)) } else { d.border_1().border_color(rgb(LINE)) })
        .flex().items_center().justify_center()
        .child(icon(icon_path).size(px((size * 0.52).round())).text_color(rgb(if active { TEXT } else { MUTED })))
        .child(div().absolute().right(px(-1.)).bottom(px(-1.)).size(px(7.)).rounded_full().bg(rgb(col)).border_1().border_color(rgb(PANEL)))
}

pub fn profile_dropdown_overlay(app: &Leiifa, cx: &mut Cx, vw: f32, vh: f32) -> Option<AnyElement> {
    if !app.profile_menu_open || app.conn.usb_mode != madctl::iap::UsbMode::CustomLibhmk { return None; }
    let b = (*app.profile_menu_bounds.borrow())?;
    let locked = app.busy() || app.calibrating();
    let cur = app.libhmk.as_ref().map(|s| s.profile).unwrap_or(0);
    let (left, top, w) = popover_rect(b, 276.0, 310.0, vw, vh);

    let profile_rows: Vec<_> = (0..NUM_PROFILES as u8).map(|p| {
        let active = p == cur;
        let sw_key = format!("swprof-{p}");
        let armed = app.libhmk_confirm_action.as_deref() == Some(sw_key.as_str());
        let row = div()
            .id(("top-pdd-row", p as usize)).flex().items_center().gap_2().w_full().h(px(38.)).px_2().rounded_lg()
            .border_1().border_color(if armed { rgb(WARN_BORDER).into() } else if active { rgb(LINE).into() } else { gpui::transparent_black() })
            .when(!locked, |d| d.cursor_pointer())
            .child(profile_icon_circle(p, app.profile_icon(p as usize), active, 24.0))
            .child(
                div().flex_1().min_w_0().text_size(px(13.)).font_weight(if active || armed { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                    .text_color(rgb(if armed { WARN } else if active { TEXT } else { BODY })).whitespace_nowrap().overflow_hidden()
                    .child(if armed { format!("Switch to P{}? Edits will be lost.", p + 1) } else { app.profile_name(p as usize).to_string() }),
            )
            .when(!armed, |d| d.child(chip(&format!("P{}", p + 1)).font_family(MONO_FONT)))
            .when(active && !armed, |d| d.child(icon(glyph::CHECK).size(px(14.)).text_color(rgb(accent()))))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.busy() && !this.calibrating() {
                    if p == cur { this.profile_menu_open = false; this.libhmk_confirm_action = None; cx.notify(); }
                    else if this.libhmk_is_dirty() && this.libhmk_confirm_action.as_deref() != Some(sw_key.as_str()) {
                        this.libhmk_confirm_action = Some(sw_key.clone()); cx.notify();
                    } else {
                        this.profile_menu_open = false; this.libhmk_confirm_action = None; this.libhmk_switch_profile(p, cx);
                    }
                }
            }));
        if armed { row.bg(rgb(WARN_BG)) } else if active { row.bg(rgb(PANEL_HI)) } else { fx::hover_bg(row, format!("top-pdd-{p}"), None, PANEL_HI, !locked) }
    }).collect();

    let dup_pills: Vec<_> = (0..NUM_PROFILES as u8).filter(|&dst| dst != cur).map(|dst| {
        let dst_col = profile_glow_color(dst as usize);
        let dup_key = format!("dup-{cur}-{dst}");
        let dup_armed = app.libhmk_confirm_action.as_deref() == Some(dup_key.as_str());
        div()
            .id(("top-pdup", dst as usize)).map(|d| if dup_armed { d.flex_none().px(px(8.)) } else { d.flex_1().min_w_0() })
            .h(px(26.)).rounded_md().border_1().border_color(rgb(if dup_armed { WARN_BORDER } else { LINE_SUBTLE })).bg(rgb(if dup_armed { WARN_BG } else { FIELD }))
            .flex().items_center().justify_center().gap(px(5.)).text_size(px(11.5)).font_family(MONO_FONT).whitespace_nowrap()
            .font_weight(if dup_armed { FontWeight::BOLD } else { FontWeight::MEDIUM })
            .text_color(rgb(if dup_armed { WARN } else if !locked { TEXT } else { FAINT }))
            .when(!locked, |d| d.cursor_pointer().hover(move |s| if dup_armed { s.bg(rgb(WARN_BG)).border_color(rgb(WARN)) } else { s.bg(rgb(PANEL_HOVER)).border_color(rgb(dst_col)) }))
            .when(!dup_armed, |d| d.child(div().size(px(6.)).flex_none().rounded_full().bg(rgb(dst_col))))
            .child(if dup_armed { format!("Copy to P{}?", dst + 1) } else { format!("P{}", dst + 1) })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.busy() && !this.calibrating() {
                    if this.libhmk_confirm_action.as_deref() == Some(dup_key.as_str()) {
                        this.libhmk_confirm_action = None; this.profile_menu_open = false; this.libhmk_duplicate_profile(dst, cur, cx);
                    } else { this.libhmk_confirm_action = Some(dup_key.clone()); cx.notify(); }
                }
            }))
    }).collect();

    let rst_key = format!("rst-{cur}");
    let rst_armed = app.libhmk_confirm_action.as_deref() == Some(rst_key.as_str());

    let panel = popover_shell("top-prof-pop", left, top, w)
        .gap(px(6.)).p(px(10.))
        .child(
            div().flex().items_center().justify_between().px_1()
                .child(div().flex().items_center().gap_1().child(div().text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(MUTED)).child("PROFILES")).child(help(app, cx, Topic::CustomProfiles, 0)))
                .child(div().text_size(px(10.5)).text_color(rgb(FAINT)).child("Onboard slots")),
        )
        .child(div().flex().flex_col().gap(px(3.)).w_full().children(profile_rows))
        .child(divider())
        .child(
            div().flex().flex_col().gap(px(5.)).px_1()
                .child(div().text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(MUTED)).child(format!("DUPLICATE P{} TO", cur + 1)))
                .child(div().flex().items_center().gap(px(5.)).w_full().children(dup_pills)),
        )
        .child(divider())
        .child(
            div().flex().flex_col().gap(px(2.)).w_full()
                .child(
                    div().id("top-pren").flex().items_center().w_full().h(px(30.)).px_2().rounded_md().border_1().border_color(gpui::transparent_black())
                        .text_size(px(12.5)).font_weight(FontWeight::MEDIUM).text_color(rgb(if !locked { BODY } else { FAINT }))
                        .when(!locked, |d| d.cursor_pointer().hover(|s| s.bg(rgb(PANEL_HI)).border_color(rgb(LINE_SUBTLE)).text_color(rgb(TEXT))))
                        .child("Rename active profile")
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.busy() && !this.calibrating() {
                                this.profile_menu_open = false; this.libhmk_confirm_action = None; this.start_profile_rename(cur as usize); cx.notify();
                            }
                        })),
                )
                .child(
                    div().id("top-prst").flex().items_center().w_full().h(px(30.)).px_2().rounded_md().border_1()
                        .border_color(if rst_armed { rgb(BAD_BORDER).into() } else { gpui::transparent_black() }).text_size(px(12.5))
                        .when(rst_armed, |d| d.bg(rgb(BAD_BG)).text_color(rgb(BAD)).font_weight(FontWeight::BOLD))
                        .when(!rst_armed, |d| d.font_weight(FontWeight::MEDIUM).text_color(rgb(if !locked { BAD } else { FAINT })))
                        .when(!locked, |d| d.cursor_pointer().hover(move |s| if rst_armed { s.bg(rgb(BAD)).border_color(rgb(BAD)).text_color(rgb(0xffffff)) } else { s.bg(rgb(BAD_BG)).border_color(rgb(BAD_BORDER)).text_color(rgb(BAD)) }))
                        .child(if rst_armed { "Click again to confirm reset" } else { "Reset active profile" })
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.busy() && !this.calibrating() {
                                if this.libhmk_confirm_action.as_deref() == Some(rst_key.as_str()) {
                                    this.libhmk_confirm_action = None; this.profile_menu_open = false; this.libhmk_reset_profile(cur, cx);
                                } else { this.libhmk_confirm_action = Some(rst_key.clone()); cx.notify(); }
                            }
                        })),
                ),
        );
    Some(panel.into_any_element())
}

// ---------------------------------------------------------------- Left Layers Rail

fn layer_has_bindings(app: &Leiifa, layer: usize) -> bool {
    layer == 0 || app.libhmk.as_ref().is_some_and(|st| st.keymaps[layer].iter().any(|&c| c != 0x00 && c != 0x01 && c != 0xD4))
}

fn layer_visible(app: &Leiifa, layer: usize) -> bool {
    layer == 0 || layer == (app.libhmk_layer as usize) || app.libhmk_extra_layers[layer] || layer_has_bindings(app, layer)
}

pub fn layers_rail(app: &Leiifa, cx: &mut Cx) -> Div {
    let cur = (app.libhmk_layer as usize).min(NUM_LAYERS - 1);
    let locked = app.busy() || app.calibrating();
    let prof = app.libhmk.as_ref().map(|s| s.profile).unwrap_or(0);
    let names = ["Main Layer", "Fn Layer 1", "Fn Layer 2", "Fn Layer 3"];
    let visible: Vec<usize> = (0..NUM_LAYERS).filter(|&l| layer_visible(app, l)).collect();
    let next_hidden = (1..NUM_LAYERS).find(|&l| !visible.contains(&l));

    let mut rail = div()
        .flex().flex_col().flex_none().gap(px(6.)).w(px(134.)).p(px(8.)).rounded_xl()
        .bg(rgb(SURFACE_CHROME)).border_1().border_color(rgb(LINE_SUBTLE))
        .child(div().flex().items_center().gap_1().px_1().pb(px(2.))
            .child(div().text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(MUTED)).child("LAYERS"))
            .child(help(app, cx, Topic::CustomLayers, 0)));

    for l in visible {
        let (active, can_del, has_binds) = (l == cur, l > 0 && !locked, layer_has_bindings(app, l));
        let del_key = format!("ldel-{l}");
        let del_armed = app.libhmk_confirm_action.as_deref() == Some(del_key.as_str());
        let pill = div()
            .id(("hmk-lrail", l)).flex().items_center().justify_between().gap_1().w_full().h(px(32.)).px(px(10.)).rounded_lg()
            .border_1().border_color(rgb(if del_armed { BAD_BORDER } else if active { accent() } else { LINE_SUBTLE })).cursor_pointer()
            .child(div().text_size(px(12.5)).font_weight(if active || del_armed { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(rgb(if del_armed { BAD } else if active { TEXT } else { BODY })).whitespace_nowrap()
                .child(if del_armed { "Clear layer?" } else { names[l] }))
            .when(l > 0, |d| d.child(
                div().id(("hmk-ldel", l)).size(px(18.)).flex_none().rounded_sm().flex().items_center().justify_center()
                    .when(del_armed, |d| d.bg(rgb(BAD)))
                    .when(can_del, |d| d.cursor_pointer().hover(|s| s.bg(rgb(BAD_BG)).text_color(rgb(BAD))))
                    .child(icon(glyph::CLOSE).size(px(11.)).text_color(rgb(if del_armed { 0xffffff } else { MUTED })))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.busy() && !this.calibrating() {
                            if has_binds && this.libhmk_confirm_action.as_deref() != Some(del_key.as_str()) {
                                this.libhmk_confirm_action = Some(del_key.clone()); cx.notify(); return;
                            }
                            this.libhmk_confirm_action = None;
                            this.libhmk_extra_layers[l] = false;
                            if this.libhmk_layer as usize == l { this.libhmk_layer = 0; }
                            this.libhmk_set_keymap_layer(prof, l as u8, [0x01u8; NUM_KEYS], cx);
                        }
                    })),
            ))
            .on_click(cx.listener(move |this, _, _, cx| { this.libhmk_layer = l as u8; cx.notify(); }));
        rail = rail.child(if del_armed { pill.bg(rgb(BAD_BG)) } else if active { pill.bg(rgb(PANEL_HI)) } else { fx::hover_bg(pill, format!("hmk-lr-{l}"), Some(FIELD), PANEL_HOVER, true) });
    }
    if let Some(add_l) = next_hidden {
        rail = rail.child(
            div().id("hmk-ladd").flex().items_center().justify_center().gap_1().w_full().h(px(30.)).rounded_lg()
                .bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE)).text_size(px(12.)).font_weight(FontWeight::MEDIUM)
                .text_color(rgb(if !locked { BODY } else { FAINT }))
                .when(!locked, |d| d.cursor_pointer().hover(|s| s.bg(rgb(PANEL_HI)).border_color(rgb(accent())).text_color(rgb(TEXT))))
                .child("+ Add Fn Layer")
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.busy() && !this.calibrating() {
                        this.libhmk_extra_layers[add_l] = true; this.libhmk_layer = add_l as u8; cx.notify();
                    }
                })),
        );
    }
    rail
}

// ---------------------------------------------------------------- Shared Actuation & Rapid Trigger Helpers

#[allow(clippy::too_many_arguments)]
fn actuation_point_card(app: &Leiifa, title: &'static str, body: &'static str, scope: String, pic_sz: f32, slider_h: f32, act_mm: f32, sample_sw: u8, cx: &mut Cx) -> Div {
    let has_sel = app.libhmk_has_selection();
    let act_en = has_sel && !app.busy();
    let (act_lo, act_hi, _) = app.libhmk_range(LibhmkField::Actuation);
    let hd_mode = app.libhmk.as_ref().is_some_and(|s| s.supports_actuation_hd());
    hmk_card()
        .min_w(px(300.))
        .child(div().flex().items_center().justify_between().gap_2()
            .child(hmk_title(title, has_sel).child(help(app, cx, Topic::Actuation, 0)))
            .child(
                div().flex().items_center().gap(px(5.))
                    .when(hd_mode, |d| d.child(status_pill("0.01 mm HD", OK, OK_BG, OK_BORDER).font_family(MONO_FONT)))
                    .child(scope_badge(scope, has_sel)),
            ))
        .child(hmk_body(body, has_sel))
        .child(
            div().flex().items_center().gap_2().pt_2()
                .child(div().when(!has_sel, |d| d.opacity(0.45)).child(app.art.picture(sample_sw, pic_sz, if has_sel { act_mm } else { 0.0 })))
                .child(div().flex_1())
                .child(
                    div().flex().flex_col().justify_between().items_end().h(px(slider_h)).font_family(MONO_FONT).text_size(px(10.5))
                        .text_color(rgb(if has_sel { MUTED } else { FAINT })).whitespace_nowrap()
                        .child(format!("{act_lo:.2} mm")).child(format!("{:.2} mm", (act_lo + act_hi) * 0.5)).child(format!("{act_hi:.2} mm")),
                )
                .child(libhmk_slider(app, LibhmkField::Actuation, true, slider_h, act_en, cx))
                .child(libhmk_number_box(app, LibhmkField::Actuation, act_en, cx)),
        )
}

#[allow(clippy::too_many_arguments)]
fn rt_toggle_btn(id: &'static str, prof: u8, cur_act: [Actuation; NUM_KEYS], cur_hd: Option<[ActuationHd; NUM_KEYS]>, targets: Vec<usize>, state: Option<bool>, rt_all_on: bool, enabled: bool, cx: &mut Cx) -> Stateful<Div> {
    div().id(id).when(enabled, |d| d.cursor_pointer()).child(toggle(state, enabled)).on_click(cx.listener(move |this, _, _, cx| {
        if enabled && !this.busy() && !targets.is_empty() {
            let mut next = cur_act;
            let mut next_hd = cur_hd;
            let enable = !rt_all_on;
            for &k in &targets {
                let travel = this.libhmk_key_travel(k);
                if let Some(hd) = next_hd.as_mut() {
                    if enable {
                        let d5 = if hd[k].rt_down_5um > 0 { hd[k].rt_down_5um } else { ActuationHd::mm_to_5um(0.10) };
                        hd[k].rt_down_5um = d5;
                        hd[k].rt_up_5um = if hd[k].rt_up_5um > 0 { hd[k].rt_up_5um } else { d5 };
                    } else {
                        hd[k].rt_down_5um = 0;
                        hd[k].rt_up_5um = 0;
                        hd[k].continuous = false;
                    }
                    next[k] = hd[k].to_legacy(travel);
                } else if enable {
                    let def_d = mm_to_dist_for(0.10, travel);
                    let d = if next[k].rt_down > 0 { next[k].rt_down } else { def_d };
                    next[k].rt_down = d;
                    next[k].rt_up = if next[k].rt_up > 0 { next[k].rt_up } else { d };
                } else {
                    next[k].rt_down = 0; next[k].rt_up = 0; next[k].continuous = false;
                }
            }
            this.libhmk_set_actuation(prof, next, next_hd, cx);
        }
    }))
}

#[allow(clippy::too_many_arguments)]
fn append_rt_sensitivity_controls(mut card_el: Div, app: &Leiifa, prof: u8, cur_act: [Actuation; NUM_KEYS], cur_hd: Option<[ActuationHd; NUM_KEYS]>, targets: Vec<usize>, rt_on: bool, split: bool, rt_sens_en: bool, split_id: &'static str, cx: &mut Cx) -> Div {
    let rt_cur = app.libhmk_field_value(LibhmkField::RtDown);
    let in_esports_band = rt_on && rt_cur.is_some_and(|v| (0.049..=0.101).contains(&v));
    let ultra_fine = rt_on && rt_cur.is_some_and(|v| v < 0.049);
    card_el = card_el
        .child(
            div().flex().items_center().justify_between().pt_1()
                .child(div().flex().items_center().gap_1().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(if rt_on { TEXT } else { MUTED })).child("Split sensitivity").child(help(app, cx, Topic::RtSplit, 0)))
                .child(
                    div().id(split_id).when(rt_sens_en, |d| d.cursor_pointer()).child(toggle(Some(rt_on && split), rt_sens_en)).on_click(cx.listener(move |this, _, _, cx| {
                        if rt_on && !this.busy() && !targets.is_empty() {
                            let next_split = !split;
                            this.libhmk_rt_split = next_split;
                            if !next_split {
                                let mut next = cur_act;
                                let mut next_hd = cur_hd;
                                for &k in &targets {
                                    if let Some(hd) = next_hd.as_mut() {
                                        hd[k].rt_up_5um = hd[k].rt_down_5um;
                                        next[k] = hd[k].to_legacy(this.libhmk_key_travel(k));
                                    } else {
                                        next[k].rt_up = next[k].rt_down;
                                    }
                                }
                                this.libhmk_set_actuation(prof, next, next_hd, cx);
                            } else { cx.notify(); }
                        }
                    })),
                ),
        )
        .child(
            div().flex().items_center().justify_between().gap_2().pt_1()
                .child(caps_label(if split && rt_on { "PRESS SENSITIVITY" } else { "SENSITIVITY" }))
                .child(status_pill(
                    "0.05–0.10 mm esports recommended",
                    if in_esports_band { OK } else { MUTED },
                    if in_esports_band { OK_BG } else { FIELD },
                    if in_esports_band { OK_BORDER } else { LINE_SUBTLE },
                )),
        )
        .child(div().flex().items_center().gap_3().child(libhmk_slider(app, LibhmkField::RtDown, false, 160.0, rt_sens_en, cx)).child(libhmk_number_box(app, LibhmkField::RtDown, rt_sens_en, cx)))
        .when(split && rt_on, |d| {
            d.child(div().pt_1().child(caps_label("RELEASE SENSITIVITY")))
                .child(div().flex().items_center().gap_3().child(libhmk_slider(app, LibhmkField::RtUp, false, 160.0, rt_sens_en, cx)).child(libhmk_number_box(app, LibhmkField::RtUp, rt_sens_en, cx)))
        })
        .when(ultra_fine, |d| {
            d.child(small_text("0.01–0.04 mm steps are cleanest in the lower half of key travel (>= 1.8 mm)."))
        })
        .child(div().flex().gap_3().child(div().flex_1().flex().justify_between().child(chip("HIGH")).child(chip("LOW"))).child(div().flex_none().w(px(110.))));
    card_el
}

fn rt_selection_state(has_sel: bool, targets: &[usize], st: &LibhmkStatus) -> (Option<bool>, bool, bool) {
    let rt_on_n = targets.iter().filter(|&&k| st.key_rt_enabled(k)).count();
    let toggle_state = if !has_sel || rt_on_n == 0 { Some(false) } else if rt_on_n == targets.len() { Some(true) } else { None };
    (toggle_state, has_sel && rt_on_n > 0, has_sel && rt_on_n == targets.len())
}

// ---------------------------------------------------------------- Quick Settings

pub fn quick_page(app: &Leiifa, cx: &mut Cx) -> Div {
    let Some(st) = &app.libhmk else { return loading_card("Quick settings", app, cx) };
    let (busy, prof, cur_act, cur_hd, rgb_opt) = (app.busy(), st.profile, st.actuation, st.actuation_hd, st.rgb);
    let has_sel = app.libhmk_has_selection();
    let targets = app.libhmk_target_keys();
    let sample_idx = targets.first().copied().unwrap_or(0);
    let act_mm = st.key_actuation_mm(sample_idx, app.libhmk_key_travel(sample_idx));
    let (rt_state, rt_on, rt_all_on) = rt_selection_state(has_sel, &targets, st);
    let (split, tachyon, rt_en, rt_sens_en) = (app.libhmk_rt_is_split(), rgb_opt.is_some_and(|r| r.tachyon_mode), has_sel && !busy, rt_on && !busy);
    let scope = if !has_sel { "No keys".into() } else if targets.len() == 1 { "1 key".into() } else { format!("{} keys", targets.len()) };

    let card_act = actuation_point_card(app, "Actuation point", "Set how far selected keys must travel before they register.", scope, 82.0, 124.0, act_mm, app.libhmk_key_switch_type(sample_idx), cx);

    let card_rt_base = hmk_card()
        .min_w(px(300.))
        .child(div().flex().items_center().justify_between()
            .child(hmk_title("Rapid Trigger", has_sel).child(help(app, cx, Topic::RapidTrigger, 0)))
            .child(rt_toggle_btn("q-rt-tog", prof, cur_act, cur_hd, targets.clone(), rt_state, rt_all_on, rt_en, cx)))
        .child(hmk_body("Resets a key as soon as it moves up and presses it again as soon as it moves down.", has_sel));
    let t2_targets = targets.clone();
    let card_rt = append_rt_sensitivity_controls(card_rt_base, app, prof, cur_act, cur_hd, targets, rt_on, split, rt_sens_en, "q-rt-split", cx);

    let perf_opt = st.perf_config;
    let tourn_avail = st.supports_tournament_safe();
    let hyper_label = match perf_opt {
        Some(pc) if pc.hyper_tachyon && pc.priority_key_count() > 0 && tachyon => {
            let khz = pc.estimated_priority_scan_hz().unwrap_or(0) as f32 / 1000.0;
            format!("{} keys · {}/{} mux · ~{khz:.1} kHz", pc.priority_key_count(), pc.priority_mux_count(), PERF_MAX_PRIORITY_MUXES)
        }
        Some(pc) if pc.hyper_tachyon && pc.priority_key_count() > 0 => "Standby (Tachyon off)".into(),
        Some(pc) if pc.hyper_tachyon => "Select keys above".into(),
        Some(_) => "Off".into(),
        None => "v2.14+".into(),
    };
    let card_tachyon = hmk_card()
        .min_w(px(300.))
        .child(div().flex().items_center().justify_between()
            .child(hmk_title("Tachyon Mode", true).child(help(app, cx, Topic::TachyonMode, 0)))
            .child(
                div().id("q-tachyon-tog").when(rgb_opt.is_some(), |d| d.cursor_pointer()).child(toggle(Some(tachyon), rgb_opt.is_some() && !busy))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.busy() && let Some(mut next) = rgb_opt {
                            next.tachyon_mode = !next.tachyon_mode; next.preset_id = 0xFF; this.libhmk_update_rgb(next, cx);
                        }
                    })),
            ))
        .child(hmk_body("Pauses RGB animations for minimum jitter. Static lighting stays on.", true))
        .when_some(perf_opt, |d, pc| {
            let sel_in_t2 = t2_targets.iter().filter(|&&k| pc.hyper_tachyon && pc.has_priority_key(k)).count();
            let t2_state = if !has_sel {
                None
            } else if sel_in_t2 == t2_targets.len() {
                Some(true)
            } else if sel_in_t2 == 0 {
                Some(false)
            } else {
                None
            };
            let t2_all_on = has_sel && sel_in_t2 == t2_targets.len();
            let t2_en = has_sel && !busy && !app.calibrating();
            let targets_click = t2_targets.clone();
            let tourn_en = tourn_avail && !busy && !app.calibrating();
            d.child(
                div().flex().items_center().justify_between().gap_2()
                    .px_3().py(px(7.)).rounded_lg().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE))
                    .when(!has_sel, |e| e.opacity(0.65))
                    .child(
                        div().flex().flex_col().gap(px(1.))
                            .child(div().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(if has_sel { TEXT } else { MUTED })).child("Tachyon 2.0"))
                            .child(div().font_family(MONO_FONT).text_size(px(11.)).text_color(rgb(MUTED)).child(hyper_label.clone())),
                    )
                    .child(
                        div().id("q-hyper-tachyon-tog").when(t2_en, |e| e.cursor_pointer())
                            .child(toggle(t2_state, t2_en))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.busy() && !this.calibrating() && !targets_click.is_empty() {
                                    let mut next = pc;
                                    if t2_all_on {
                                        for &k in &targets_click {
                                            if next.has_priority_key(k) {
                                                next.toggle_priority_key(k);
                                            }
                                        }
                                        if next.priority_key_count() == 0 {
                                            next.hyper_tachyon = false;
                                        }
                                    } else {
                                        let mut blocked_keys = false;
                                        let mut blocked_mux = false;
                                        for &k in &targets_click {
                                            if !next.has_priority_key(k) && !next.toggle_priority_key(k) {
                                                if next.priority_key_count() >= PERF_MAX_PRIORITY_KEYS {
                                                    blocked_keys = true;
                                                } else {
                                                    blocked_mux = true;
                                                }
                                            }
                                        }
                                        if next.priority_key_count() > 0 {
                                            next.hyper_tachyon = true;
                                        }
                                        if blocked_mux {
                                            this.toast(
                                                false,
                                                format!("Max {} Tachyon 2.0 mux groups", PERF_MAX_PRIORITY_MUXES),
                                                vec!["Capped at 4 distinct muxes to keep priority scan > 11 kHz. Remove a key from another mux group first.".into()],
                                                cx,
                                            );
                                        } else if blocked_keys {
                                            this.toast(
                                                false,
                                                format!("Max {} Tachyon 2.0 keys", PERF_MAX_PRIORITY_KEYS),
                                                vec!["Remove a key first to add another.".into()],
                                                cx,
                                            );
                                        }
                                    }
                                    this.libhmk_update_perf_config(next, cx);
                                }
                            })),
                    ),
            )
            .child(
                div().flex().items_center().justify_between().gap_2()
                    .px_3().py(px(7.)).rounded_lg()
                    .bg(rgb(if pc.tournament_safe { OK_BG } else { FIELD }))
                    .border_1().border_color(rgb(if pc.tournament_safe { OK_BORDER } else { LINE_SUBTLE }))
                    .when(!tourn_avail, |e| e.opacity(0.65))
                    .child(
                        div().flex().flex_col().gap(px(1.)).flex_1().min_w_0()
                            .child(
                                div().flex().items_center().gap_1()
                                    .child(div().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(if pc.tournament_safe { OK } else { TEXT })).child("Tournament Safe"))
                                    .child(help(app, cx, Topic::TournamentSafe, 0))
                                    .when(!tourn_avail, |e| e.child(status_pill("v2.15+", WARN, WARN_BG, WARN_BORDER).font_family(MONO_FONT))),
                            )
                            .child(div().text_size(px(11.)).text_color(rgb(MUTED)).child(
                                if pc.tournament_safe {
                                    "CS2/Vanguard/FACEIT 1:1 — SOCD, Macros & DKS bypassed"
                                } else {
                                    "Disables SOCD, Macros & multi-action DKS (keeps RT, 8K & T2)"
                                },
                            )),
                    )
                    .child(
                        div().id("q-tourn-safe-tog").when(tourn_en, |e| e.cursor_pointer())
                            .child(toggle(Some(tourn_avail && pc.tournament_safe), tourn_en))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if tourn_en && !this.busy() && !this.calibrating() {
                                    let mut next = pc;
                                    next.tournament_safe = !next.tournament_safe;
                                    this.libhmk_update_perf_config(next, cx);
                                }
                            })),
                    ),
            )
        })
        .child(div().flex_1())
        .child(
            div().flex().flex_col().w_full().pt_2().border_t_1().border_color(rgb(LINE_SUBTLE))
                .child(spec_row("USB polling", if st.options.high_polling_rate_enabled { "8,000 Hz" } else { "1,000 Hz" }))
                .child(spec_row("Dynamic RGB", if tachyon { "Paused" } else { "Active" }))
                .when_some(perf_opt, |d, pc| {
                    d.child(spec_row("Anti-accidental touch", if pc.anti_touch { "Rest shield" } else { "0.10 mm" }))
                        .when(tourn_avail, |e| e.child(spec_row("Tournament Safe", if pc.tournament_safe { "Active (1:1)" } else { "Off" })))
                })
                .child(spec_row("Input priority", if tachyon { "Low latency" } else { "Standard" }).border_b_0()),
        );

    div().flex().flex_wrap().gap_3().w_full().child(card_act).child(card_rt).child(card_tachyon)
}

// ---------------------------------------------------------------- Actuation Point

pub fn actuation_page(app: &Leiifa, cx: &mut Cx) -> Div {
    let Some(st) = &app.libhmk else { return loading_card("Actuation point", app, cx) };
    let (has_sel, targets, sel) = (app.libhmk_has_selection(), app.libhmk_target_keys(), app.selected_libhmk_keys());
    let sample_idx = targets.first().copied().unwrap_or(0);
    let sample_sw = app.libhmk_key_switch_type(sample_idx);
    let sample_travel = app.libhmk_key_travel(sample_idx);
    let act_mm = st.key_actuation_mm(sample_idx, sample_travel);
    let scope = if sel.is_empty() { "No keys selected".into() } else { format!("{} {}", sel.len(), if sel.len() == 1 { "key" } else { "keys" }) };

    let left = actuation_point_card(
        app, "Actuation point",
        "Set the distance a key must travel before it registers a press.",
        scope, 88.0, 126.0, act_mm, sample_sw, cx,
    );

    let mut active_rows: Vec<(usize, f32, f32, f32, bool)> = Vec::new();
    if app.live.is_some() {
        let make_row = |led_idx: usize| -> (usize, f32, f32, f32, bool) {
            let pk = &LAYOUT[led_idx];
            let travel = app.libhmk_key_travel(led_idx);
            let d = app.libhmk_live_mm(led_idx, proto::key_index(pk.row as usize, pk.col as usize));
            let a = st.key_actuation_mm(led_idx, travel);
            (led_idx, d, a, travel, d >= a && d > 0.08)
        };
        if !sel.is_empty() && sel.len() <= 4 {
            for &k in &sel { active_rows.push(make_row(k as usize)); }
            for led_idx in 0..NUM_KEYS.min(LAYOUT.len()) {
                if active_rows.len() >= 4 { break; }
                if !active_rows.iter().any(|r| r.0 == led_idx) {
                    let row = make_row(led_idx);
                    if row.1 > 0.08 { active_rows.push(row); }
                }
            }
        } else if !sel.is_empty() {
            for &k in &sel {
                if active_rows.len() >= 4 { break; }
                let row = make_row(k as usize);
                if row.1 > 0.08 { active_rows.push(row); }
            }
            if active_rows.is_empty() {
                for &k in sel.iter().take(4) { active_rows.push(make_row(k as usize)); }
            }
        } else {
            for led_idx in 0..NUM_KEYS.min(LAYOUT.len()) {
                if active_rows.len() >= 4 { break; }
                let row = make_row(led_idx);
                if row.1 > 0.08 { active_rows.push(row); }
            }
        }
    }

    let focus_row = active_rows.iter().filter(|r| r.1 > 0.08)
        .max_by(|a, b| sel.contains(&(a.0 as u8)).cmp(&sel.contains(&(b.0 as u8))).then_with(|| a.1.total_cmp(&b.1)))
        .or_else(|| active_rows.first());
    let live_sw = focus_row.map(|r| app.libhmk_key_switch_type(r.0)).unwrap_or(sample_sw);
    let live_depth = focus_row.map(|r| r.1).unwrap_or(0.0);

    let mut right = hmk_card()
        .min_w(px(300.))
        .child(hmk_title("Visual feedback", true).child(help(app, cx, Topic::VisualFeedback, 0)))
        .child(hmk_body(if active_rows.is_empty() { "Press any key to see live key travel and actuation." } else { "Live key travel. The white mark shows each key's actuation point." }, true));

    if active_rows.is_empty() {
        let act_frac = (act_mm / sample_travel).clamp(0.02, 0.98);
        right = right.child(
            div().flex().items_center().gap_4().pt_2()
                .child(div().when(!has_sel, |d| d.opacity(0.45)).child(app.art.picture(sample_sw, 86.0, 0.0)))
                .child(
                    div().flex().flex_col().gap_2().flex_1().min_w_0()
                        .child(div().flex().items_center().justify_between().child(caps_label("ACTUATION"))
                            .child(div().font_family(MONO_FONT).text_size(px(13.)).font_weight(FontWeight::BOLD).text_color(rgb(if has_sel { accent() } else { MUTED })).child(if has_sel { format!("{act_mm:.2} mm") } else { "-".into() })))
                        .child(div().relative().w_full().h(px(10.)).rounded_full().bg(rgb(TRACK))
                            .child(div().absolute().top(px(-3.)).left(relative(act_frac)).w(px(2.)).h(px(16.)).bg(rgb(if has_sel { TEXT } else { FAINT }))))
                        .child(div().flex().justify_between().font_family(MONO_FONT).text_size(px(11.)).text_color(rgb(MUTED))
                            .child("0.0 mm").child(format!("{:.1} mm", sample_travel * 0.5)).child(format!("{sample_travel:.1} mm"))),
                ),
        );
    } else {
        let bars = div().flex().flex_col().gap_2().flex_1().min_w_0().children(
            active_rows.into_iter().map(|(li, d, a_mm, travel, down)| {
                live_travel_row(li, d, travel, (a_mm / travel).clamp(0.02, 0.98), down, accent(), None, 58.0)
            }),
        );
        right = right.child(div().flex().items_center().gap_4().pt_2().child(app.art.picture(live_sw, 86.0, live_depth)).child(bars));
    }
    let top_row = div().flex().flex_wrap().gap_3().w_full().child(left).child(right);
    let perf_row = perf_tuning_section(app, st, cx);
    div().flex().flex_col().gap_3().w_full().child(top_row).child(perf_row)
}

fn perf_tuning_section(app: &Leiifa, st: &LibhmkStatus, cx: &mut Cx) -> Div {
    let locked = app.busy() || app.calibrating();
    let Some(pc) = st.perf_config else {
        return hmk_stacked_card()
            .gap_2()
            .child(
                div().flex().flex_wrap().items_center().justify_between().gap_2()
                    .child(hmk_title("Anti-accidental touch & Tachyon 2.0", true)
                        .child(help(app, cx, Topic::HyperTachyon, 0)))
                    .child(status_pill("LeiifaMLv2 v2.14+ required", WARN, WARN_BG, WARN_BORDER).font_family(MONO_FONT)),
            )
            .child(info_box("Update to LeiifaMLv2 v2.14+ in General → Firmware to unlock Anti-accidental touch and Tachyon 2.0."));
    };

    let anti_card = hmk_card()
        .flex_none().flex_basis(px(320.)).w(px(320.)).gap_2()
        .child(
            div().flex().items_center().justify_between().gap_2()
                .child(
                    div().flex().items_center().gap_2().min_w_0()
                        .child(hmk_title("Anti-accidental touch", true).child(help(app, cx, Topic::AntiTouch, 0)))
                        .child(
                            if pc.anti_touch {
                                status_pill("Rest shield", WARN, WARN_BG, WARN_BORDER)
                            } else {
                                status_pill("0.10 mm", OK, OK_BG, OK_BORDER)
                            },
                        ),
                )
                .child(
                    div().id("hmk-anti-touch-tog")
                        .when(!locked, |d| d.cursor_pointer())
                        .child(toggle(Some(pc.anti_touch), !locked))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.busy() && !this.calibrating() {
                                let mut next = pc;
                                next.anti_touch = !next.anti_touch;
                                this.libhmk_update_perf_config(next, cx);
                            }
                        })),
                ),
        )
        .child(hmk_body(
            "Prevents accidental presses while resting fingers.",
            true,
        ));

    let key_count = pc.priority_key_count();
    let mux_count = pc.priority_mux_count();
    let mux_over = mux_count > PERF_MAX_PRIORITY_MUXES;
    let sel_keys = pc.priority_keys();
    let rgb_opt = st.rgb;
    let tachyon_on = rgb_opt.is_some_and(|r| r.tachyon_mode);
    let active_hyper = tachyon_on && pc.hyper_tachyon && key_count > 0;
    let est_hz = pc.estimated_priority_scan_hz();
    let other_hz = pc.estimated_other_scan_hz();

    let has_sel = app.libhmk_has_selection();
    let targets = app.libhmk_target_keys();
    let sel_in_t2 = targets.iter().filter(|&&k| pc.has_priority_key(k)).count();
    let t2_sel_state = if !has_sel {
        None
    } else if sel_in_t2 == targets.len() {
        Some(true)
    } else if sel_in_t2 == 0 {
        Some(false)
    } else {
        None
    };
    let t2_sel_all = has_sel && sel_in_t2 == targets.len();
    let t2_sel_label = if !has_sel {
        "Select keys above".to_string()
    } else if targets.len() == 1 {
        format!("Selected: {}", short_key_label(targets[0] as u8))
    } else {
        format!("Selected ({} keys)", targets.len())
    };
    let targets_for_tog = targets.clone();

    let count_pill = status_pill(
        format!("{key_count} / {PERF_MAX_PRIORITY_KEYS} keys"),
        if key_count >= PERF_MAX_PRIORITY_KEYS { WARN } else if key_count > 0 { accent() } else { MUTED },
        if key_count >= PERF_MAX_PRIORITY_KEYS { WARN_BG } else if key_count > 0 { PANEL_HI } else { FIELD },
        if key_count >= PERF_MAX_PRIORITY_KEYS { WARN_BORDER } else if key_count > 0 { LINE } else { LINE_SUBTLE },
    ).font_family(MONO_FONT);

    let mux_pill = status_pill(
        format!("{mux_count} / {PERF_MAX_PRIORITY_MUXES} muxes"),
        if mux_over { BAD } else if mux_count >= PERF_MAX_PRIORITY_MUXES { WARN } else if mux_count > 0 { BODY } else { MUTED },
        if mux_over { BAD_BG } else if mux_count >= PERF_MAX_PRIORITY_MUXES { WARN_BG } else { FIELD },
        if mux_over { BAD_BORDER } else if mux_count >= PERF_MAX_PRIORITY_MUXES { WARN_BORDER } else { LINE_SUBTLE },
    ).font_family(MONO_FONT);

    let state_pill = if active_hyper {
        Some(status_pill("Active", OK, OK_BG, OK_BORDER).font_family(MONO_FONT))
    } else if pc.hyper_tachyon && key_count > 0 {
        Some(status_pill("Standby", WARN, WARN_BG, WARN_BORDER).font_family(MONO_FONT))
    } else {
        None
    };

    let preset_row = div()
        .flex().flex_wrap().items_center().gap(px(5.)).w_full()
        .children(PERF_PRIORITY_PRESETS.iter().enumerate().map(|(pi, &(name, keys))| {
            let matches = sel_keys == keys;
            div()
                .id(("hmk-pk-pre", pi))
                .px(px(10.)).h(px(26.)).rounded_md().border_1()
                .border_color(rgb(if matches { accent() } else { LINE_SUBTLE }))
                .bg(rgb(if matches { accent() } else { FIELD }))
                .flex().items_center().justify_center()
                .text_size(px(11.5)).font_weight(if matches { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(rgb(if matches { on_accent() } else { BODY }))
                .whitespace_nowrap()
                .when(!locked, |d| {
                    d.cursor_pointer().hover(move |s| {
                        if matches {
                            s.bg(rgb(accent_hover()))
                        } else {
                            s.bg(rgb(PANEL_HI)).border_color(rgb(accent())).text_color(rgb(TEXT))
                        }
                    })
                })
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.busy() && !this.calibrating() {
                        let mut next = pc;
                        next.set_priority_keys(keys);
                        if !next.hyper_tachyon {
                            next.hyper_tachyon = true;
                        }
                        this.libhmk_update_perf_config(next, cx);
                    }
                }))
        }))
        .child(div().mx(px(4.)).w(px(1.)).h(px(14.)).bg(rgb(LINE_SUBTLE)))
        .child(
            div()
                .id("hmk-pk-clr")
                .px(px(8.)).h(px(26.)).rounded_md()
                .flex().items_center().justify_center()
                .text_size(px(11.5)).font_weight(FontWeight::MEDIUM)
                .text_color(rgb(if key_count > 0 && !locked { MUTED } else { FAINT }))
                .when(key_count > 0 && !locked, |d| {
                    d.cursor_pointer().hover(|s| s.bg(rgb(PANEL_HI)).text_color(rgb(BAD)))
                })
                .child("Clear")
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.busy() && !this.calibrating() && key_count > 0 {
                        let mut next = pc;
                        next.priority_key_mask = 0;
                        this.libhmk_update_perf_config(next, cx);
                    }
                })),
        );

    let sel_toggle_row = div()
        .flex().flex_wrap().items_center().justify_between().gap_2().w_full().min_h(px(26.))
        .child(
            div().flex().flex_wrap().items_center().gap(px(5.)).flex_1().min_w_0()
                .when(sel_keys.is_empty(), |d| {
                    d.child(small_text("No keys assigned — select keys above or pick a preset."))
                })
                .children(sel_keys.into_iter().map(|k| {
                    div()
                        .id(("hmk-pk-chip", k))
                        .flex().items_center().gap(px(4.)).px(px(8.)).h(px(24.)).rounded_md()
                        .bg(rgb(PANEL_HI)).border_1().border_color(rgb(LINE))
                        .text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(TEXT))
                        .when(!locked, |d| d.cursor_pointer().hover(|s| s.border_color(rgb(BAD)).text_color(rgb(BAD))))
                        .child(short_key_label(k as u8))
                        .child(div().text_color(rgb(MUTED)).child("×"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.busy() && !this.calibrating() {
                                let mut next = pc;
                                if next.toggle_priority_key(k) {
                                    this.libhmk_update_perf_config(next, cx);
                                }
                            }
                        }))
                })),
        )
        .child(
            div().flex().items_center().gap_2()
                .child(div().text_size(px(11.5)).font_weight(FontWeight::MEDIUM).text_color(rgb(if has_sel { BODY } else { MUTED })).child(t2_sel_label))
                .child(
                    div().id("hmk-pk-sel-tog")
                        .when(has_sel && !locked, |d| d.cursor_pointer())
                        .child(toggle(t2_sel_state, has_sel && !locked))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.busy() && !this.calibrating() && !targets_for_tog.is_empty() {
                                let mut next = pc;
                                if t2_sel_all {
                                    for &k in &targets_for_tog {
                                        if next.has_priority_key(k) {
                                            next.toggle_priority_key(k);
                                        }
                                    }
                                } else {
                                    let mut blocked_keys = false;
                                    let mut blocked_mux = false;
                                    for &k in &targets_for_tog {
                                        if !next.has_priority_key(k) && !next.toggle_priority_key(k) {
                                            if next.priority_key_count() >= PERF_MAX_PRIORITY_KEYS {
                                                blocked_keys = true;
                                            } else {
                                                blocked_mux = true;
                                            }
                                        }
                                    }
                                    if !next.hyper_tachyon && next.priority_key_count() > 0 {
                                        next.hyper_tachyon = true;
                                    }
                                    if blocked_mux {
                                        this.toast(
                                            false,
                                            format!("Max {} Tachyon 2.0 mux groups", PERF_MAX_PRIORITY_MUXES),
                                            vec!["Some keys spanned a 5th hardware mux group — remove a key from another mux group first.".into()],
                                            cx,
                                        );
                                    } else if blocked_keys {
                                        this.toast(
                                            false,
                                            format!("Max {} Tachyon 2.0 keys", PERF_MAX_PRIORITY_KEYS),
                                            vec!["Some selected keys weren't added — remove keys first.".into()],
                                            cx,
                                        );
                                    }
                                }
                                this.libhmk_update_perf_config(next, cx);
                            }
                        })),
                ),
        );

    let rate_footer = div()
        .flex().flex_wrap().items_center().justify_between().gap_2().w_full()
        .pt_2().border_t_1().border_color(rgb(LINE_SUBTLE))
        .font_family(MONO_FONT).text_size(px(11.)).text_color(rgb(MUTED))
        .child(format!(
            "Priority: {}",
            est_hz.map(|hz| format!("~{:.1} kHz", hz as f32 / 1000.0)).unwrap_or_else(|| "—".into())
        ))
        .child(format!("Other keys: ~{:.2} kHz (normal 5.25 kHz)", other_hz as f32 / 1000.0));

    let hyper_card = hmk_card()
        .flex_1().min_w(px(360.)).gap_2()
        .child(
            div().flex().flex_wrap().items_center().justify_between().gap_2()
                .child(
                    div().flex().items_center().gap_2()
                        .child(hmk_title("Tachyon 2.0", true).child(help(app, cx, Topic::HyperTachyon, 0)))
                        .child(count_pill)
                        .child(mux_pill)
                        .children(state_pill),
                )
                .child(
                    div().id("hmk-hyper-tog")
                        .when(!locked, |d| d.cursor_pointer())
                        .child(toggle(Some(pc.hyper_tachyon), !locked))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.busy() && !this.calibrating() {
                                let mut next = pc;
                                next.hyper_tachyon = !next.hyper_tachyon;
                                this.libhmk_update_perf_config(next, cx);
                            }
                        })),
                ),
        )
        .child(hmk_body(
            "Max scan rate on your main keys (<= 4 mux groups keeps > 11 kHz priority scan).",
            true,
        ))
        .when(mux_over, |d| {
            d.child(
                div().flex().flex_wrap().items_center().justify_between().gap_2()
                    .px_3().py(px(6.)).rounded_lg().bg(rgb(BAD_BG)).border_1().border_color(rgb(BAD_BORDER))
                    .child(div().text_size(px(12.)).text_color(rgb(BAD)).child(format!("{mux_count} mux groups selected — trim to <= {PERF_MAX_PRIORITY_MUXES} before saving.")))
                    .child(
                        button("hmk-trim-mux", "Trim to 4 muxes", !locked)
                            .h(px(24.)).px_3().text_size(px(11.5))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.busy() && !this.calibrating() {
                                    let mut next = pc;
                                    next.trim_to_max_muxes();
                                    this.libhmk_update_perf_config(next, cx);
                                }
                            })),
                    ),
            )
        })
        .when(pc.hyper_tachyon && !tachyon_on && rgb_opt.is_some(), |d| {
            d.child(
                div().flex().flex_wrap().items_center().justify_between().gap_2()
                    .px_3().py(px(6.)).rounded_lg().bg(rgb(WARN_BG)).border_1().border_color(rgb(WARN_BORDER))
                    .child(div().text_size(px(12.)).text_color(rgb(WARN)).child("Tachyon Mode is off — turn it on to activate."))
                    .child(
                        button("hmk-enable-tachyon", "Turn on Tachyon", !locked)
                            .h(px(24.)).px_3().text_size(px(11.5))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.busy() && !this.calibrating() && let Some(mut next_rgb) = rgb_opt {
                                    next_rgb.tachyon_mode = true;
                                    next_rgb.preset_id = 0xFF;
                                    this.libhmk_update_rgb(next_rgb, cx);
                                }
                            })),
                    ),
            )
        })
        .child(preset_row)
        .child(sel_toggle_row)
        .child(rate_footer);

    div().flex().flex_wrap().gap_3().w_full().child(anti_card).child(hyper_card)
}

// ---------------------------------------------------------------- Rapid Trigger

pub fn rapid_page(app: &Leiifa, cx: &mut Cx) -> Div {
    let Some(st) = &app.libhmk else { return loading_card("Rapid Trigger", app, cx) };
    let (busy, prof, act, act_hd, has_sel, targets) = (app.busy(), st.profile, st.actuation, st.actuation_hd, app.libhmk_has_selection(), app.libhmk_target_keys());
    let (rt_state, rt_on, rt_all_on) = rt_selection_state(has_sel, &targets, st);
    let crt_on = rt_on && targets.iter().any(|&k| st.key_rt_continuous(k));
    let (split, rt_count, rt_en, rt_sens_en) = (app.libhmk_rt_is_split(), (0..NUM_KEYS).filter(|&k| st.key_rt_enabled(k)).count(), has_sel && !busy, rt_on && !busy);
    let scope = if targets.is_empty() { "No keys selected".into() } else { format!("{} {}", targets.len(), if targets.len() == 1 { "key" } else { "keys" }) };

    let enable_card = hmk_card()
        .min_w(px(300.))
        .child(div().flex().items_center().justify_between()
            .child(hmk_title("Enable Rapid Trigger", has_sel).child(help(app, cx, Topic::RapidTrigger, 0)))
            .child(rt_toggle_btn("hmk-rt-master", prof, act, act_hd, targets.clone(), rt_state, rt_all_on, rt_en, cx)))
        .child(hmk_body("Rapid Trigger resets a key as soon as it lifts and presses it again as soon as it moves down. It starts working past the actuation point.", has_sel))
        .child(div().flex_1())
        .child(
            div().flex().flex_col().w_full().pt_2().border_t_1().border_color(rgb(LINE_SUBTLE))
                .child(div().flex().items_center().justify_between().py(px(6.)).border_b_1().border_color(rgb(LINE_SUBTLE))
                    .child(div().text_size(px(12.5)).text_color(rgb(MUTED)).child("Selection")).child(scope_badge(scope, has_sel)))
                .child(spec_row("Active keys", format!("{rt_count} / {NUM_KEYS}")).border_b_0()),
        );

    let sens_base = hmk_card()
        .min_w(px(300.))
        .child(div().flex().items_center().justify_between().gap_2()
            .child(hmk_title("Rapid Trigger sensitivity", rt_on).child(help(app, cx, Topic::RtSensitivity, 0)))
            .child(if rt_on { status_pill(if split { "Split" } else { "Unified" }, OK, OK_BG, OK_BORDER) } else { status_pill("Off", MUTED, FIELD, LINE_SUBTLE) }));
    let sens_card = append_rt_sensitivity_controls(sens_base, app, prof, act, act_hd, targets.clone(), rt_on, split, rt_sens_en, "hmk-rt-split", cx);

    let t_crt = targets;
    let crt_card = hmk_card()
        .min_w(px(300.))
        .child(div().flex().items_center().justify_between()
            .child(hmk_title("Continuous Rapid Trigger", has_sel).child(help(app, cx, Topic::ContinuousRt, 0)))
            .child(
                div().id("hmk-crt-toggle").when(rt_en, |d| d.cursor_pointer()).child(toggle(Some(crt_on), rt_en)).on_click(cx.listener(move |this, _, _, cx| {
                    if rt_en && !this.busy() && !t_crt.is_empty() {
                        let (mut next, mut next_hd, enable) = (act, act_hd, !crt_on);
                        for &k in &t_crt {
                            let travel = this.libhmk_key_travel(k);
                            if let Some(hd) = next_hd.as_mut() {
                                if enable && hd[k].rt_down_5um == 0 {
                                    let d5 = ActuationHd::mm_to_5um(0.10);
                                    hd[k].rt_down_5um = d5;
                                    hd[k].rt_up_5um = d5;
                                }
                                hd[k].continuous = enable;
                                next[k] = hd[k].to_legacy(travel);
                            } else {
                                if enable && next[k].rt_down == 0 {
                                    let d = mm_to_dist_for(0.10, travel);
                                    next[k].rt_down = d; next[k].rt_up = d;
                                }
                                next[k].continuous = enable;
                            }
                        }
                        this.libhmk_set_actuation(prof, next, next_hd, cx);
                    }
                })),
            ))
        .child(hmk_body("When enabled, Rapid Trigger stays active until the key returns all the way to rest. When disabled, it stops above the actuation point.", has_sel))
        .child(div().flex_1())
        .child(div().w_full().pt_2().border_t_1().border_color(rgb(LINE_SUBTLE)).child(spec_row("Release floor", if crt_on { "Full key release" } else { "Actuation point" }).border_b_0()))
        .child(info_box("Keeps Rapid Trigger active until the key returns all the way to rest for fast repeated taps."));

    div().flex().flex_wrap().gap_3().w_full().child(enable_card).child(sens_card).child(crt_card)
}

// ---------------------------------------------------------------- Lighting Studio + v2.09 Indicators

const STUDIO_SWATCHES: [[RgbColor; 6]; 2] = [
    [RgbColor::from_u32(0x00_00_00), RgbColor::from_u32(0x3C_7E_FF), RgbColor::from_u32(0x00_E6_76), RgbColor::from_u32(0x00_FF_CC), RgbColor::from_u32(0xFF_C4_00), RgbColor::from_u32(0xFF_38_00)],
    [RgbColor::from_u32(0xFF_1E_8E), RgbColor::from_u32(0x9B_51_E0), RgbColor::from_u32(0x00_C0_FF), RgbColor::from_u32(0x08_60_70), RgbColor::from_u32(0x90_5C_00), RgbColor::from_u32(0xFF_FF_FF)],
];

fn dir_grid_rows(id_prefix: &'static str, selected: u8, height: f32, font_sz: f32, on_pick: impl Fn(&mut Leiifa, u8, &mut Cx) + Copy + 'static, cx: &mut Cx) -> Div {
    let mut rows = div().flex().flex_col().gap(px(4.)).w_full();
    for chunk in RGB_DIRS.chunks(3) {
        let mut row = div().flex().gap(px(4.)).w_full();
        for &(d, _) in chunk {
            let on = selected == d;
            row = row.child(
                div().id((id_prefix, d as usize)).flex_1().h(px(height)).rounded_sm().cursor_pointer().flex().items_center().justify_center()
                    .bg(rgb(if on { accent() } else { PANEL })).text_size(px(font_sz)).font_weight(if on { FontWeight::BOLD } else { FontWeight::NORMAL })
                    .text_color(rgb(if on { on_accent() } else { BODY })).whitespace_nowrap().child(short_dir_label(d))
                    .on_click(cx.listener(move |this, _, _, cx| if !this.busy() && !this.calibrating() { on_pick(this, d, cx); })),
            );
        }
        for _ in chunk.len()..3 { row = row.child(div().flex_1()); }
        rows = rows.child(row);
    }
    rows
}

fn color_chip_btn(id: (&'static str, usize), label: &str, c: RgbColor, active: bool, on_click: impl Fn(&mut Leiifa, &mut Cx) + 'static, cx: &mut Cx) -> Stateful<Div> {
    div()
        .id(id).flex().items_center().gap_2().px(px(8.)).h(px(28.)).rounded_md().cursor_pointer()
        .bg(rgb(if active { PANEL_HI } else { PANEL })).border_1().border_color(rgb(if active { accent() } else { LINE_SUBTLE }))
        .child(div().size(px(12.)).flex_none().rounded_full().bg(rgb(c.to_u32())).border_1().border_color(rgb(0x666870)))
        .child(div().text_size(px(12.)).font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }).text_color(rgb(if active { TEXT } else { BODY })).whitespace_nowrap().overflow_hidden().child(label.to_string()))
        .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
}

fn studio_effect_grid(
    id_prefix: &'static str,
    items: &[(u8, &'static str, &'static str)],
    selected: u8,
    font_sz: f32,
    on_pick: impl Fn(&mut Leiifa, u8, &mut Cx) + Copy + 'static,
    cx: &mut Cx,
) -> Div {
    let mut grid = div().flex().flex_col().gap(px(6.)).w_full();
    for chunk in items.chunks(2) {
        let mut row = div().flex().gap(px(6.)).w_full();
        for &(val, lbl, ic) in chunk {
            let active = selected == val;
            let tile = div()
                .id((id_prefix, val as usize)).flex().items_center().gap_2().flex_1().min_w_0().h(px(36.)).px_3().rounded_lg().cursor_pointer()
                .child(icon(ic).size(px(16.)).text_color(rgb(if active { on_accent() } else { BODY })))
                .child(div().text_size(px(font_sz)).font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }).text_color(rgb(if active { on_accent() } else { TEXT })).whitespace_nowrap().overflow_hidden().child(lbl))
                .on_click(cx.listener(move |this, _, _, cx| if !this.busy() { on_pick(this, val, cx); }));
            row = row.child(if active { tile.bg(rgb(accent())) } else { fx::hover_bg(tile, format!("{id_prefix}-{val}"), None, PANEL_HI, true) });
        }
        if chunk.len() == 1 { row = row.child(div().flex_1().min_w_0()); }
        grid = grid.child(row);
    }
    grid
}

fn ind_toggle_row(id: &'static str, label: &'static str, on: bool, enabled: bool, divider_b: bool, on_toggle: impl Fn(&mut Leiifa, &mut Cx) + 'static, cx: &mut Cx) -> Stateful<Div> {
    div()
        .id(id).flex().items_center().justify_between().gap_2().py(px(6.))
        .when(divider_b, |d| d.border_b_1().border_color(rgb(LINE_SUBTLE)))
        .when(enabled, |d| d.cursor_pointer().hover(|s| s.text_color(rgb(TEXT))))
        .text_size(px(12.5)).text_color(rgb(if on && enabled { TEXT } else if enabled { BODY } else { FAINT }))
        .child(div().whitespace_nowrap().child(label))
        .child(toggle(Some(on), enabled))
        .on_click(cx.listener(move |this, _, _, cx| if enabled && !this.busy() && !this.calibrating() { on_toggle(this, cx); }))
}

fn indicator_slot_label(slot: LibhmkColorSlot) -> &'static str {
    match slot {
        LibhmkColorSlot::IndCaps => "Caps Lock",
        LibhmkColorSlot::IndFn(0) => "Fn 1",
        LibhmkColorSlot::IndFn(1) => "Fn 2",
        LibhmkColorSlot::IndFn(_) => "Fn 3",
        LibhmkColorSlot::IndGroupNav => "Arrows / Nav",
        LibhmkColorSlot::IndGroupFkey => "F-Keys",
        LibhmkColorSlot::IndGroupMedia => "Media",
        LibhmkColorSlot::IndGroupSys => "Profiles / Sys",
        _ => "Indicator",
    }
}

pub fn preset_dropdown_overlay(app: &Leiifa, cx: &mut Cx, vw: f32, vh: f32) -> Option<AnyElement> {
    if !app.libhmk_preset_menu_open || app.page != Page::Lighting || app.conn.usb_mode != madctl::iap::UsbMode::CustomLibhmk { return None; }
    let b = (*app.libhmk_preset_bounds.borrow())?;
    let cur = app.libhmk.as_ref().and_then(|s| s.rgb).map(|r| r.preset_id);
    let est_h = (RGB_PRESETS.len() as f32 * 34.0 + 16.0).min(360.0);
    let (left, top, w) = popover_rect(b, 240.0, est_h, vw, vh);
    let rows = RGB_PRESETS.iter().map(|&(pid, _, _)| {
        let active = cur == Some(pid);
        let row = div()
            .id(("hmk-pdd", pid as usize)).flex().items_center().justify_between().gap_2().w_full().h(px(34.)).px_3().rounded_lg()
            .border_1().border_color(if active { rgb(LINE).into() } else { gpui::transparent_black() }).cursor_pointer()
            .text_size(px(13.)).font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }).text_color(rgb(if active { TEXT } else { BODY }))
            .child(preset_label(pid))
            .when(active, |d| d.child(icon(glyph::CHECK).size(px(14.)).text_color(rgb(accent()))))
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                cx.stop_propagation(); this.libhmk_preset_menu_open = false;
                if !this.busy() { this.libhmk_apply_preset(pid, cx); }
                cx.notify();
            }));
        if active { row.bg(rgb(PANEL_HI)) } else { fx::hover_bg(row, format!("hmk-pdd-{pid}"), None, PANEL_HI, true) }
    });
    Some(popover_shell("hmk-preset-pop", left, top, w).gap(px(2.)).p(px(6.)).children(rows).into_any_element())
}

fn studio_colours_card(app: &Leiifa, rgb_st: RgbGlobalState, layer: RgbLayer, slot_idx: usize, ind_opt: Option<RgbIndicators>, cx: &mut Cx) -> Div {
    let locked = app.busy() || app.calibrating();
    let in_indicators = app.libhmk_studio_mode == LibhmkStudioMode::Indicators;

    let mut slot_choices: Vec<(LibhmkColorSlot, String, RgbColor)> = Vec::new();
    if in_indicators {
        if let Some(ind) = ind_opt {
            let cur_ind_slot = if app.libhmk_color_slot.is_indicator() { app.libhmk_color_slot } else { LibhmkColorSlot::IndCaps };
            let col_for = |sl: LibhmkColorSlot| match sl {
                LibhmkColorSlot::IndCaps => ind.caps_color,
                LibhmkColorSlot::IndFn(i) => ind.fn_layer_colors[(i as usize).min(2)],
                LibhmkColorSlot::IndGroupNav => ind.group_nav_color,
                LibhmkColorSlot::IndGroupFkey => ind.group_fkey_color,
                LibhmkColorSlot::IndGroupMedia => ind.group_media_color,
                LibhmkColorSlot::IndGroupSys => ind.group_sys_color,
                _ => ind.caps_color,
            };
            slot_choices.push((cur_ind_slot, indicator_slot_label(cur_ind_slot).into(), col_for(cur_ind_slot)));
        }
    } else {
        match rgb_st.base_mode {
            1 => slot_choices.push((LibhmkColorSlot::BaseA, "Base".into(), rgb_st.base_color_a)),
            2 => {
                slot_choices.push((LibhmkColorSlot::BaseA, "Base A".into(), rgb_st.base_color_a));
                slot_choices.push((LibhmkColorSlot::BaseB, "Base B".into(), rgb_st.base_color_b));
            }
            3 => slot_choices.push((LibhmkColorSlot::PaintBrush, "Brush".into(), app.libhmk_paint_color)),
            _ => {}
        }
        if layer.fx_type != 0 && layer.fx_type != 1 {
            slot_choices.push((LibhmkColorSlot::LayerA, format!("L{} A", slot_idx + 1), layer.color_a));
            slot_choices.push((LibhmkColorSlot::LayerB, format!("L{} B", slot_idx + 1), layer.color_b));
        }
    }

    let active_slot = slot_choices.iter().find(|(sl, _, _)| *sl == app.libhmk_color_slot).or_else(|| slot_choices.first()).map(|(sl, _, _)| *sl);
    let enabled = !locked && active_slot.is_some();
    let c = active_slot.and_then(|sl| slot_choices.iter().find(|(s, _, _)| *s == sl).map(|(_, _, col)| *col)).unwrap_or_else(|| app.libhmk_active_color());
    let (h, s, v) = if active_slot == Some(app.libhmk_color_slot) { app.libhmk_hsv } else { crate::rgb_to_hsv(madctl::features::lighting::Rgb::new(c.r, c.g, c.b)) };
    let pure_hue = hsv_to_rgb(h, 1.0, 1.0);
    let pure_u32 = ((pure_hue.r as u32) << 16) | ((pure_hue.g as u32) << 8) | (pure_hue.b as u32);
    let (sv_bounds, hue_bounds) = (app.libhmk_color_bounds.clone(), app.libhmk_color_bounds.clone());

    let slot_row = (!slot_choices.is_empty()).then(|| {
        div().flex().gap(px(6.)).w_full().children(slot_choices.into_iter().enumerate().map(|(i, (sl, lbl, col))| {
            let on = active_slot == Some(sl);
            div()
                .id(("hmk-cslot", i)).flex_1().min_w_0().flex().items_center().justify_center().gap(px(5.)).h(px(26.)).px(px(6.)).rounded_md().cursor_pointer()
                .bg(rgb(if on { PANEL_HI } else { FIELD })).border_1().border_color(rgb(if on { accent() } else { LINE_SUBTLE }))
                .child(div().size(px(10.)).flex_none().rounded_full().bg(rgb(col.to_u32())).border_1().border_color(rgb(0x666870)))
                .child(div().text_size(px(11.)).font_weight(if on { FontWeight::BOLD } else { FontWeight::MEDIUM }).text_color(rgb(if on { TEXT } else { MUTED })).whitespace_nowrap().overflow_hidden().child(lbl))
                .on_click(cx.listener(move |this, _, _, cx| { this.libhmk_select_color_slot(sl); cx.notify(); }))
        }))
    });

    let white = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    let white_clear = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.0 };
    let black = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    let black_clear = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

    let sv_pad = div()
        .id("hmk-color-sv").relative().w_full().h(px(138.)).when(enabled, |d| d.cursor_crosshair())
        .child(
            div().absolute().inset_0().rounded_lg().overflow_hidden().bg(rgb(pure_u32))
                .child(div().absolute().inset_0().bg(linear_gradient(90.0, linear_color_stop(white, 0.0), linear_color_stop(white_clear, 1.0)).color_space(ColorSpace::Srgb)))
                .child(div().absolute().inset_0().bg(linear_gradient(180.0, linear_color_stop(black_clear, 0.0), linear_color_stop(black, 1.0)).color_space(ColorSpace::Srgb))),
        )
        .child(canvas(move |b, _, _| { sv_bounds.borrow_mut().insert(ColorPart::Sv, b); }, |_, _, _, _| {}).absolute().size_full())
        .child(div().absolute().left(relative(s.clamp(0.0, 1.0))).top(relative((1.0 - v).clamp(0.0, 1.0))).ml(px(-7.)).mt(px(-7.)).size(px(14.)).rounded_full().border_2().border_color(rgb(0xffffff)).bg(rgb(c.to_u32())).shadow_md())
        .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, _, cx| {
            if enabled && let Some(sl) = active_slot {
                if this.libhmk_color_slot != sl { this.libhmk_select_color_slot(sl); }
                this.libhmk_start_color_drag(ColorPart::Sv, e.position);
                cx.notify();
            }
        }));

    let stops = [0xff0000u32, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000];
    let hue_bar = div()
        .id("hmk-color-hue").relative().flex_1().h(px(20.)).flex().items_center().when(enabled, |d| d.cursor_pointer())
        .child(div().w_full().h(px(12.)).rounded_full().overflow_hidden().flex().children(
            stops.windows(2).map(|w| div().flex_1().h_full().bg(linear_gradient(90.0, linear_color_stop(rgb(w[0]), 0.0), linear_color_stop(rgb(w[1]), 1.0)).color_space(ColorSpace::Srgb))),
        ))
        .child(canvas(move |b, _, _| { hue_bounds.borrow_mut().insert(ColorPart::Hue, b); }, |_, _, _, _| {}).absolute().size_full())
        .child(div().absolute().left(relative((h / 360.0).clamp(0.0, 1.0))).ml(px(-9.)).size(px(18.)).rounded_full().bg(rgb(0xffffff)).border_2().border_color(rgb(0xffffff)).shadow_md())
        .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, _, cx| {
            if enabled && let Some(sl) = active_slot {
                if this.libhmk_color_slot != sl { this.libhmk_select_color_slot(sl); }
                this.libhmk_start_color_drag(ColorPart::Hue, e.position);
                cx.notify();
            }
        }));

    let can_pick = enabled && !in_indicators && rgb_st.base_mode == 3 && !app.selected.is_empty();
    let eyedropper = fx::hover_bg(
        div().id("hmk-eyedropper").size(px(26.)).flex_none().rounded_md().flex().items_center().justify_center().when(can_pick, |d| d.cursor_pointer())
            .child(icon(glyph::EYEDROPPER).size(px(18.)).text_color(rgb(if can_pick { TEXT } else { FAINT })))
            .on_click(cx.listener(move |this, _, _, cx| if can_pick { this.libhmk_pick_eyedropper(); cx.notify(); })),
        "hmk-eyedropper", None, PANEL_HI, can_pick,
    );

    let mode_btn = fx::hover_bg(
        div().id("hmk-color-mode").flex().flex_none().items_center().gap_1().h(px(30.)).px(px(6.)).rounded_md().when(enabled, |d| d.cursor_pointer())
            .text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(rgb(if enabled { TEXT } else { FAINT }))
            .child(if app.color_hex_mode { "HEX" } else { "RGB" })
            .child(icon(glyph::CHEV_DOWN).size(px(14.)).text_color(rgb(MUTED)))
            .on_click(cx.listener(move |this, _, _, cx| if enabled {
                this.color_hex_mode = !this.color_hex_mode; this.libhmk_hex_editing = None; this.libhmk_rgb_editing = None; cx.notify();
            })),
        "hmk-color-mode", None, PANEL_HI, enabled,
    );

    let value_inputs: AnyElement = if app.color_hex_mode {
        let hex_text = match &app.libhmk_hex_editing { Some(t) => format!("{t}|"), None => format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b) };
        div().id("hmk-hex").flex_1().h(px(30.)).px_3().rounded_md().bg(rgb(FIELD)).border_1()
            .border_color(rgb(if app.libhmk_hex_editing.is_some() { accent() } else { LINE }))
            .flex().items_center().font_family(MONO_FONT).text_size(px(13.)).text_color(rgb(if enabled { TEXT } else { MUTED }))
            .when(enabled, |d| d.cursor_text()).child(hex_text)
            .on_click(cx.listener(move |this, _, _, cx| {
                if enabled && !this.busy() && !this.calibrating() && let Some(sl) = active_slot {
                    if this.libhmk_color_slot != sl { this.libhmk_select_color_slot(sl); }
                    this.libhmk_start_hex_editing(); cx.notify();
                }
            })).into_any_element()
    } else {
        let ch_boxes = [(0u8, "R", c.r), (1, "G", c.g), (2, "B", c.b)].map(|(ch, lbl, val)| {
            let editing = app.libhmk_rgb_editing.as_ref().filter(|(k, _)| *k == ch).map(|(_, t)| t.clone());
            div().id(("hmk-rgb-ch", ch as usize)).flex_1().min_w_0().h(px(30.)).px_2().rounded_md().bg(rgb(FIELD)).border_1()
                .border_color(rgb(if editing.is_some() { accent() } else { LINE }))
                .flex().items_center().justify_between().text_size(px(12.)).when(enabled, |d| d.cursor_text())
                .child(div().text_color(rgb(MUTED)).child(lbl))
                .child(div().font_family(MONO_FONT).text_color(rgb(if enabled { TEXT } else { MUTED })).child(match &editing { Some(t) => format!("{t}|"), None => val.to_string() }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if enabled && !this.busy() && !this.calibrating() && let Some(sl) = active_slot {
                        if this.libhmk_color_slot != sl { this.libhmk_select_color_slot(sl); }
                        this.libhmk_start_rgb_editing(ch); cx.notify();
                    }
                }))
        });
        div().flex().flex_1().min_w_0().gap(px(6.)).children(ch_boxes).into_any_element()
    };

    let swatch_grid = div().flex().flex_col().gap(px(8.)).w_full().children(STUDIO_SWATCHES.iter().enumerate().map(|(ri, row)| {
        div().flex().items_center().justify_between().w_full().children(row.iter().enumerate().map(|(ci, &sw)| {
            let (active, is_black) = (enabled && c == sw, sw == RgbColor::new(0, 0, 0));
            div().id(("hmk-sw", ri * 6 + ci)).size(px(32.)).flex_none().rounded_full().bg(rgb(sw.to_u32())).border_2()
                .border_color(if active { rgb(accent()).into() } else if is_black { rgb(0x45464e).into() } else { gpui::transparent_black() })
                .when(enabled, |d| d.cursor_pointer().hover(|s| s.border_color(rgb(TEXT))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if enabled && !this.busy() && !this.calibrating() && let Some(sl) = active_slot {
                        if this.libhmk_color_slot != sl { this.libhmk_select_color_slot(sl); }
                        this.libhmk_pick_swatch(sw, cx); cx.notify();
                    }
                }))
        }))
    }));

    let (sel_n, brush) = (app.selected.len(), app.libhmk_paint_color);
    card()
        .flex_none().flex_basis(px(332.)).w(px(332.)).min_h(px(0.)).p_4().gap(px(10.))
        .child(card_title("Colors", false, true))
        .children(slot_row)
        .child(
            div().flex().flex_col().gap(px(10.)).w_full().when(!enabled, |d| d.opacity(0.45))
                .child(sv_pad)
                .child(div().flex().items_center().gap_2().child(eyedropper).child(hue_bar))
                .child(div().flex().items_center().gap_2().child(mode_btn).child(value_inputs))
                .child(div().flex().flex_col().gap(px(6.)).pt_1().child(caps_label("QUICK COLORS")).child(swatch_grid)),
        )
        .when(!in_indicators && rgb_st.base_mode == 3, |d| {
            d.child(
                div().flex().gap_2().w_full().pt_2().border_t_1().border_color(rgb(LINE_SUBTLE))
                    .child(primary("st-pk-paint", "Paint", !locked && sel_n > 0).flex_1().flex().justify_center().py(px(6.)).text_size(px(12.)).on_click(cx.listener(move |this, _, _, cx| if !this.busy() && !this.calibrating() { this.libhmk_paint_selected_keys(brush, cx); })))
                    .child(button("st-pk-off", "Off", !locked && sel_n > 0).flex_1().justify_center().on_click(cx.listener(|this, _, _, cx| if !this.busy() && !this.calibrating() { this.libhmk_paint_selected_keys(RgbColor::new(0, 0, 0), cx); })))
                    .child(button("st-pk-all", "Fill all", !locked).flex_1().justify_center().on_click(cx.listener(move |this, _, _, cx| if !this.busy() && !this.calibrating() { this.libhmk_fill_all_per_key(brush, cx); }))),
            )
        })
}

fn studio_indicators_columns(app: &Leiifa, ind_opt: Option<RgbIndicators>, tachyon: bool, cx: &mut Cx) -> (Div, Option<Div>) {
    let locked = app.busy() || app.calibrating();
    let Some(ind) = ind_opt else {
        let upgrade_col = div()
            .flex().flex_col().gap_2().flex_1().min_w_0()
            .child(div().flex().items_center().gap_1().child(caps_label("CAPS LOCK & FN INDICATORS")).child(help(app, cx, Topic::LightingIndicators, 0)))
            .child(
                div().flex().flex_col().items_center().justify_center().gap_3().w_full().flex_1().p_5().rounded_xl().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE))
                    .child(status_pill("LeiifaMLv2 v2.09+ required", WARN, WARN_BG, WARN_BORDER).font_family(MONO_FONT))
                    .child(div().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(TEXT)).child("Update to LeiifaMLv2 v2.09 or newer for Caps Lock and Fn indicators"))
                    .child(small_text("Open General settings, then Firmware to update to LeiifaMLv2 v2.09 or newer. Your lighting layers and profiles stay saved.")),
            );
        return (upgrade_col, None);
    };

    let smart = ind.smart_groups();
    let preview = app.libhmk_ind_preview;
    let preview_pills = [
        (IndicatorPreview::Off, "Live"),
        (IndicatorPreview::Caps, "Caps"),
        (IndicatorPreview::Fn(1), "Fn 1"),
        (IndicatorPreview::Fn(2), "Fn 2"),
        (IndicatorPreview::Fn(3), "Fn 3"),
    ];
    let preview_bar = div()
        .flex().gap(px(3.)).w_full().p(px(2.)).rounded_md().bg(rgb(SURFACE_CHROME)).border_1().border_color(rgb(LINE_SUBTLE))
        .children(preview_pills.into_iter().enumerate().map(|(i, (mode, lbl))| {
            let on = preview == mode;
            div().id(("st-ind-prev", i)).flex_1().h(px(24.)).rounded_sm().cursor_pointer().flex().items_center().justify_center()
                .text_size(px(11.)).font_weight(if on { FontWeight::BOLD } else { FontWeight::MEDIUM })
                .when(on, |d| d.bg(rgb(accent())).text_color(rgb(on_accent())))
                .when(!on, |d| d.text_color(rgb(MUTED)).hover(|s| s.bg(rgb(PANEL_HI)).text_color(rgb(TEXT))))
                .whitespace_nowrap().child(lbl)
                .on_click(cx.listener(move |this, _, _, cx| { this.libhmk_ind_preview = mode; cx.notify(); }))
        }));

    let fn_style_row = div()
        .flex().items_center().justify_between().gap_2().py(px(6.)).border_b_1().border_color(rgb(LINE_SUBTLE))
        .child(div().text_size(px(12.5)).text_color(rgb(if ind.fn_enabled() { TEXT } else { MUTED })).whitespace_nowrap().child("Fn style"))
        .child(
            div().flex().gap(px(2.)).p(px(2.)).rounded_md().bg(rgb(SURFACE_CHROME)).border_1().border_color(rgb(LINE_SUBTLE))
                .children([(false, "Layer color"), (true, "Smart Groups")].into_iter().enumerate().map(|(i, (is_smart, lbl))| {
                    let on = smart == is_smart;
                    div().id(("st-ind-style", i)).px_2().h(px(22.)).rounded_sm().flex().items_center().justify_center()
                        .text_size(px(11.)).font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                        .when(!locked, |d| d.cursor_pointer())
                        .when(on, |d| d.bg(rgb(accent())).text_color(rgb(on_accent())))
                        .when(!on, |d| d.text_color(rgb(MUTED)).hover(|s| s.text_color(rgb(TEXT))))
                        .whitespace_nowrap().child(lbl)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.busy() && !this.calibrating() {
                                let mut next = ind;
                                next.set_flag(RGB_IND_FN_SMART_GROUPS, is_smart);
                                this.libhmk_update_indicators(next, cx);
                            }
                        }))
                })),
        );

    let options_box = div()
        .flex().flex_col().gap(px(2.)).w_full().flex_1().p_3().rounded_xl().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE))
        .child(div().flex().items_center().justify_between().pb_1().child(caps_label("BOARD PREVIEW")).child(small_text(if preview == IndicatorPreview::Off { "Normal" } else { "Simulating" })))
        .child(div().pb_2().child(preview_bar))
        .child(ind_toggle_row("st-ind-caps", "Caps Lock indicator", ind.caps_enabled(), !locked, true, move |this, cx| {
            let mut next = ind; next.set_flag(RGB_IND_CAPS_EN, !ind.caps_enabled()); this.libhmk_update_indicators(next, cx);
        }, cx))
        .child(ind_toggle_row("st-ind-fn", "Fn layer highlights", ind.fn_enabled(), !locked, true, move |this, cx| {
            let mut next = ind; next.set_flag(RGB_IND_FN_EN, !ind.fn_enabled()); this.libhmk_update_indicators(next, cx);
        }, cx))
        .child(fn_style_row)
        .child(ind_toggle_row("st-ind-dim", "Dim unmapped keys", ind.dim_unmapped(), !locked && ind.fn_enabled(), true, move |this, cx| {
            let mut next = ind; next.set_flag(RGB_IND_FN_DIM_UNMAPPED, !ind.dim_unmapped()); this.libhmk_update_indicators(next, cx);
        }, cx))
        .when(smart, |d| {
            d.child(ind_toggle_row("st-ind-prof", "Active profile highlight", ind.active_profile_highlight(), !locked && ind.fn_enabled(), true, move |this, cx| {
                let mut next = ind; next.set_flag(RGB_IND_ACTIVE_PROFILE, !ind.active_profile_highlight()); this.libhmk_update_indicators(next, cx);
            }, cx))
        })
        .child(ind_toggle_row("st-ind-tach", "Show in Tachyon Mode", ind.show_in_tachyon(), !locked, false, move |this, cx| {
            let mut next = ind; next.set_flag(RGB_IND_SHOW_IN_TACHYON, !ind.show_in_tachyon()); this.libhmk_update_indicators(next, cx);
        }, cx))
        .when(tachyon && !ind.show_in_tachyon(), |d| d.child(div().pt_1().child(small_text("Tachyon Mode is on. Indicators stay hidden until you enable this option."))));

    let col_opts = div()
        .flex().flex_col().gap_2().flex_1().min_w_0()
        .child(div().flex().items_center().gap_1().child(caps_label("INDICATOR OPTIONS")).child(help(app, cx, Topic::LightingIndicators, 0)))
        .child(options_box);

    let ind_chip = |id_n: usize, label: &'static str, col: RgbColor, slot: LibhmkColorSlot, cx: &mut Cx| {
        color_chip_btn(("st-ind-chip", id_n), label, col, app.libhmk_color_slot == slot, move |this, cx| {
            this.libhmk_select_color_slot(slot);
            cx.notify();
        }, cx).flex_1().min_w_0()
    };

    let mut colors_box = div()
        .flex().flex_col().gap(px(8.)).w_full().flex_1().p_3().rounded_xl().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE))
        .child(caps_label("CAPS LOCK"))
        .child(div().flex().w_full().child(ind_chip(0, "Caps Lock", ind.caps_color, LibhmkColorSlot::IndCaps, cx)))
        .child(caps_label("FN LAYERS"))
        .child(
            div().flex().gap(px(6.)).w_full()
                .child(ind_chip(1, "Fn 1", ind.fn_layer_colors[0], LibhmkColorSlot::IndFn(0), cx))
                .child(ind_chip(2, "Fn 2", ind.fn_layer_colors[1], LibhmkColorSlot::IndFn(1), cx))
                .child(ind_chip(3, "Fn 3", ind.fn_layer_colors[2], LibhmkColorSlot::IndFn(2), cx)),
        );

    if smart {
        colors_box = colors_box
            .child(caps_label("SMART GROUPS"))
            .child(
                div().flex().gap(px(6.)).w_full()
                    .child(ind_chip(4, "Arrows / Nav", ind.group_nav_color, LibhmkColorSlot::IndGroupNav, cx))
                    .child(ind_chip(5, "F-Keys", ind.group_fkey_color, LibhmkColorSlot::IndGroupFkey, cx)),
            )
            .child(
                div().flex().gap(px(6.)).w_full()
                    .child(ind_chip(6, "Media", ind.group_media_color, LibhmkColorSlot::IndGroupMedia, cx))
                    .child(ind_chip(7, "Profiles / Sys", ind.group_sys_color, LibhmkColorSlot::IndGroupSys, cx)),
            );
    } else {
        colors_box = colors_box.child(small_text("Click any color chip to edit it on the left and preview it on the keyboard."));
    }

    let col_colors = div()
        .flex().flex_col().gap_2().flex_1().min_w_0()
        .child(caps_label("INDICATOR COLORS"))
        .child(colors_box);

    (col_opts, Some(col_colors))
}

pub fn lighting_studio(app: &Leiifa, cx: &mut Cx) -> Div {
    let busy = app.busy();
    let Some(st) = &app.libhmk else { return loading_card("Lighting", app, cx) };
    let Some(rgb_st) = st.rgb else {
        return hmk_stacked_card().child(card_title("Lighting", false, true)).child(body_text("RGB engine unavailable.", true));
    };

    let slot = app.libhmk_rgb_layer.min(RGB_MAX_LAYERS - 1);
    let (layer, slot_idx_u8) = (st.layers[slot], slot as u8);
    let left_card = studio_colours_card(app, rgb_st, layer, slot, st.indicators, cx);

    let (open, store) = (app.libhmk_preset_menu_open, app.libhmk_preset_bounds.clone());
    let preset_trigger = div()
        .id("hmk-preset-dd").relative().flex().items_center().justify_between().gap_2().w_full().h(px(36.)).px_3().rounded_md()
        .bg(rgb(FIELD)).border_1().border_color(rgb(if open { accent() } else { LINE })).cursor_pointer()
        .hover(move |s| s.border_color(rgb(if open { accent() } else { MUTED })))
        .child(div().flex_1().min_w_0().text_size(px(13.)).text_color(rgb(TEXT)).whitespace_nowrap().overflow_hidden().child(preset_label(rgb_st.preset_id)))
        .child(icon(if open { glyph::CHEV_UP } else { glyph::CHEV_DOWN }).size(px(16.)).text_color(rgb(MUTED)))
        .child(canvas(move |b, _, _| { *store.borrow_mut() = Some(b); }, |_, _, _, _| {}).absolute().size_full())
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
            cx.stop_propagation(); this.libhmk_preset_menu_open = !this.libhmk_preset_menu_open; cx.notify();
        }));

    let editing_base = app.libhmk_studio_mode == LibhmkStudioMode::Base;
    let editing_ind = app.libhmk_studio_mode == LibhmkStudioMode::Indicators;
    let base_mode_name = RGB_BASE_MODES.iter().find(|&&(m, _)| m == rgb_st.base_mode).map(|&(_, n)| n).unwrap_or("Off");

    let base_layer_card = div()
        .id("st-col-base").flex().items_center().gap_2().w_full().h(px(34.)).px_3().rounded_lg().cursor_pointer()
        .bg(rgb(if editing_base { PANEL_HI } else { FIELD })).border_1().border_color(rgb(if editing_base { accent() } else { LINE_SUBTLE }))
        .child(icon(match rgb_st.base_mode { 0 => glyph::FX_OFF, 3 => glyph::FX_CUSTOM, _ => glyph::FX_STATIC }).size(px(15.)).text_color(rgb(if editing_base { accent() } else { BODY })))
        .child(div().flex_1().min_w_0().text_size(px(12.5)).font_weight(if editing_base { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }).text_color(rgb(if editing_base { TEXT } else { BODY })).whitespace_nowrap().overflow_hidden().child(base_mode_name))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.libhmk_studio_mode = LibhmkStudioMode::Base;
            match rgb_st.base_mode { 1 | 2 => this.libhmk_select_color_slot(LibhmkColorSlot::BaseA), 3 => this.libhmk_select_color_slot(LibhmkColorSlot::PaintBrush), _ => {} }
            cx.notify();
        }));

    let fx_layer_list = div().flex().flex_col().gap(px(4.)).w_full().children((0..RGB_MAX_LAYERS).map(|i| {
        let active = app.libhmk_studio_mode == LibhmkStudioMode::Effect(i) || (matches!(app.libhmk_studio_mode, LibhmkStudioMode::Effect(_)) && i == slot);
        let l = st.layers[i];
        let is_on = l.fx_type != 0 && l.opacity > 0;
        div()
            .id(("st-ltab", i)).flex().items_center().justify_between().gap_2().w_full().h(px(34.)).px_3().rounded_lg().cursor_pointer()
            .bg(rgb(if active { PANEL_HI } else { FIELD })).border_1().border_color(rgb(if active { accent() } else { LINE_SUBTLE }))
            .child(div().flex().flex_col().min_w_0()
                .child(div().text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(if active { accent() } else { TEXT })).child(format!("Layer {}", i + 1)))
                .child(div().text_size(px(10.)).text_color(rgb(MUTED)).whitespace_nowrap().overflow_hidden().child(short_fx_name(l.fx_type))))
            .child(div().size(px(7.)).flex_none().rounded_full().bg(rgb(if is_on { OK } else { FAINT })))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.libhmk_studio_mode = LibhmkStudioMode::Effect(i);
                this.libhmk_rgb_layer = i;
                if l.fx_type != 0 && l.fx_type != 1 { this.libhmk_select_color_slot(LibhmkColorSlot::LayerA); }
                cx.notify();
            }))
    }));

    let ind_sub = match st.indicators {
        None => "v2.09+ only",
        Some(i) if i.fn_enabled() && i.smart_groups() => "Smart Groups",
        Some(i) if i.fn_enabled() => "Layer color",
        Some(i) if i.caps_enabled() => "Caps Lock",
        Some(_) => "Off",
    };
    let ind_on = st.indicators.is_some_and(|i| i.caps_enabled() || i.fn_enabled());
    let ind_opt_click = st.indicators;
    let ind_card_btn = div()
        .id("st-col-ind").flex().items_center().justify_between().gap_2().w_full().h(px(36.)).px_3().rounded_lg().cursor_pointer()
        .bg(rgb(if editing_ind { PANEL_HI } else { FIELD })).border_1().border_color(rgb(if editing_ind { accent() } else { LINE_SUBTLE }))
        .child(div().flex().flex_col().min_w_0()
            .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(if editing_ind { accent() } else { TEXT })).child("Caps and Fn"))
            .child(div().text_size(px(10.)).text_color(rgb(MUTED)).whitespace_nowrap().overflow_hidden().child(ind_sub)))
        .child(div().size(px(7.)).flex_none().rounded_full().bg(rgb(if ind_on { OK } else { FAINT })))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.libhmk_studio_mode = LibhmkStudioMode::Indicators;
            if let Some(ind) = ind_opt_click {
                if !this.libhmk_color_slot.is_indicator() {
                    this.libhmk_select_color_slot(if ind.fn_enabled() { LibhmkColorSlot::IndFn(this.libhmk_default_preview_fn() - 1) } else { LibhmkColorSlot::IndCaps });
                } else if this.libhmk_ind_preview == IndicatorPreview::Off {
                    this.libhmk_ind_preview = if ind.fn_enabled() { IndicatorPreview::Fn(this.libhmk_default_preview_fn()) } else { IndicatorPreview::Caps };
                }
            }
            cx.notify();
        }));

    let col_layers = div()
        .flex().flex_col().flex_none().w(px(164.)).gap(px(5.))
        .child(caps_label("BASE LAYER")).child(base_layer_card)
        .child(div().pt_1().child(caps_label("EFFECT LAYERS"))).child(fx_layer_list)
        .child(div().pt_1().child(caps_label("INDICATORS"))).child(ind_card_btn);

    let (col_mid, col_right_opt) = if editing_ind {
        studio_indicators_columns(app, st.indicators, rgb_st.tachyon_mode, cx)
    } else {
        let sel_box = if editing_base {
            studio_effect_grid(
                "st-bm",
                &[(0, "Off", glyph::FX_OFF), (1, "Solid", glyph::FX_STATIC), (2, "Gradient", glyph::FX_WAVE), (3, "Per-Key", glyph::FX_CUSTOM)],
                rgb_st.base_mode, 13.0,
                move |this, m, cx| {
                    let mut next = rgb_st; next.base_mode = m; next.preset_id = 0xFF;
                    match m { 1 | 2 => this.libhmk_select_color_slot(LibhmkColorSlot::BaseA), 3 => this.libhmk_select_color_slot(LibhmkColorSlot::PaintBrush), _ => {} }
                    this.libhmk_update_rgb(next, cx);
                },
                cx,
            )
        } else {
            studio_effect_grid(
                "st-fx",
                &[(0, "Off", glyph::FX_OFF), (1, "Rainbow", glyph::FX_CYCLE), (2, "Dual Wave", glyph::FX_WAVE), (3, "Breathing", glyph::FX_BREATH), (4, "Reactive", glyph::FX_REACTIVE), (5, "Shockwave", glyph::FX_WAVE), (6, "RT Glow", glyph::FX_REACTIVE)],
                layer.fx_type, 12.5,
                move |this, t, cx| {
                    let mut next = layer; next.fx_type = t;
                    if t != 0 {
                        if next.opacity == 0 { next.opacity = 255; }
                        if next.speed == 0 { next.speed = 96; }
                        if next.width == 0 { next.width = 128; }
                        if next.color_a == RgbColor::new(0, 0, 0) && next.color_b == RgbColor::new(0, 0, 0) {
                            next.color_a = RgbColor::from_u32(0xFF_C4_00); next.color_b = RgbColor::from_u32(0xFF_FF_FF);
                        }
                        if t != 1 { this.libhmk_select_color_slot(LibhmkColorSlot::LayerA); }
                    }
                    this.libhmk_update_layer(slot_idx_u8, next, cx);
                },
                cx,
            )
        };
        let col_selection = div().flex().flex_col().gap_2().flex_1().min_w_0()
            .child(caps_label("EFFECT SELECTION"))
            .child(div().w_full().flex_1().p_3().rounded_xl().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE)).child(sel_box));

        let mut params_box = div().flex().flex_col().gap_3().w_full().flex_1().p_3().rounded_xl().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE));
        if editing_base {
            match rgb_st.base_mode {
                1 => params_box = params_box
                    .child(color_chip_btn(("st-chip-ba", 0), "Base color", rgb_st.base_color_a, app.libhmk_color_slot == LibhmkColorSlot::BaseA, |t, cx| { t.libhmk_select_color_slot(LibhmkColorSlot::BaseA); cx.notify(); }, cx))
                    .child(small_text("Pick a color on the left.")),
                2 => params_box = params_box
                    .child(div().flex().gap_2().w_full()
                        .child(color_chip_btn(("st-chip-ga", 0), "Start A", rgb_st.base_color_a, app.libhmk_color_slot == LibhmkColorSlot::BaseA, |t, cx| { t.libhmk_select_color_slot(LibhmkColorSlot::BaseA); cx.notify(); }, cx).flex_1())
                        .child(color_chip_btn(("st-chip-gb", 1), "End B", rgb_st.base_color_b, app.libhmk_color_slot == LibhmkColorSlot::BaseB, |t, cx| { t.libhmk_select_color_slot(LibhmkColorSlot::BaseB); cx.notify(); }, cx).flex_1()))
                    .child(caps_label("DIRECTION"))
                    .child(dir_grid_rows("st-bdir", rgb_st.base_dir, 26.0, 11.0, move |this, d, cx| { let mut n = rgb_st; n.base_dir = d; n.preset_id = 0xFF; this.libhmk_update_rgb(n, cx); }, cx)),
                3 => params_box = params_box
                    .child(color_chip_btn(("st-chip-br", 0), "Brush", app.libhmk_paint_color, app.libhmk_color_slot == LibhmkColorSlot::PaintBrush, |t, cx| { t.libhmk_select_color_slot(LibhmkColorSlot::PaintBrush); cx.notify(); }, cx))
                    .child(small_text("Select keys above and pick a color on the left to paint.")),
                _ => params_box = params_box.items_center().justify_center().child(small_text("Select an effect to configure it.")),
            }
        } else if layer.fx_type != 0 {
            let (lbl_a, lbl_b) = if layer.fx_type == 6 { ("Touch A", "Bottom B") } else { ("Color A", "Color B") };
            let blend_row = div().flex().gap(px(4.)).w_full().children(RGB_BLEND_MODES.iter().map(|&(b, lbl)| {
                let on = layer.blend == b;
                div().id(("st-bl", b as usize)).flex_1().h(px(26.)).rounded_sm().cursor_pointer().flex().items_center().justify_center()
                    .bg(rgb(if on { accent() } else { PANEL })).text_size(px(11.)).font_weight(if on { FontWeight::BOLD } else { FontWeight::NORMAL })
                    .text_color(rgb(if on { on_accent() } else { BODY })).whitespace_nowrap().child(lbl)
                    .on_click(cx.listener(move |this, _, _, cx| if !this.busy() { let mut n = layer; n.blend = b; this.libhmk_update_layer(slot_idx_u8, n, cx); }))
            }));
            let srow = |label: &'static str, f: LibhmkField, cx: &mut Cx| {
                div().flex().items_center().gap_2().w_full()
                    .child(div().flex_none().w(px(48.)).text_size(px(11.5)).text_color(rgb(BODY)).child(label))
                    .child(libhmk_slider(app, f, false, 110.0, !busy, cx))
                    .child(libhmk_compact_pct_box(app, f, PANEL, !busy, cx))
            };
            params_box = params_box
                .child(caps_label("BLEND")).child(blend_row)
                .child(srow("Opacity", LibhmkField::LayerOpacity, cx))
                .child(srow("Speed", LibhmkField::LayerSpeed, cx))
                .child(srow("Width", LibhmkField::LayerWidth, cx));
            if matches!(layer.fx_type, 1 | 2 | 5) {
                params_box = params_box.child(dir_grid_rows("st-ldir", layer.dir, 24.0, 10.5, move |this, d, cx| { let mut n = layer; n.dir = d; this.libhmk_update_layer(slot_idx_u8, n, cx); }, cx));
            }
            if layer.fx_type != 1 {
                params_box = params_box.child(div().flex().gap_2().w_full()
                    .child(color_chip_btn(("st-chip-la", slot), lbl_a, layer.color_a, app.libhmk_color_slot == LibhmkColorSlot::LayerA, |t, cx| { t.libhmk_select_color_slot(LibhmkColorSlot::LayerA); cx.notify(); }, cx).flex_1())
                    .child(color_chip_btn(("st-chip-lb", slot), lbl_b, layer.color_b, app.libhmk_color_slot == LibhmkColorSlot::LayerB, |t, cx| { t.libhmk_select_color_slot(LibhmkColorSlot::LayerB); cx.notify(); }, cx).flex_1()));
            }
        } else {
            params_box = params_box.items_center().justify_center().child(small_text("Select an effect to configure it."));
        }
        let col_params = div().flex().flex_col().gap_2().flex_1().min_w_0().child(caps_label("EFFECT PARAMETERS")).child(params_box);
        (col_selection, Some(col_params))
    };

    let right_card = card()
        .flex_1().min_w_0().min_h(px(0.)).p_4().gap_3()
        .child(
            div().flex().items_center().justify_between()
                .child(card_title("Effects", false, true).child(help(app, cx, Topic::LayeredRgb, 0)))
                .child(
                    div().flex().items_center().gap_2()
                        .when_some(
                            st.perf_config.filter(|p| rgb_st.tachyon_mode && p.hyper_tachyon && p.priority_key_count() > 0),
                            |d, pc| {
                                let khz = pc.estimated_priority_scan_hz().unwrap_or(0) as f32 / 1000.0;
                                d.child(status_pill(format!("Tachyon 2.0 · ~{khz:.1} kHz"), OK, OK_BG, OK_BORDER).font_family(MONO_FONT))
                            },
                        )
                        .child(help(app, cx, Topic::TachyonMode, 0)).child(
                        div().id("st-tachyon").flex().items_center().gap_2().cursor_pointer()
                            .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child("Tachyon"))
                            .child(toggle(Some(rgb_st.tachyon_mode), !busy))
                            .on_click(cx.listener(move |this, _, _, cx| if !this.busy() {
                                let mut n = rgb_st; n.tachyon_mode = !n.tachyon_mode; n.preset_id = 0xFF; this.libhmk_update_rgb(n, cx);
                            })),
                    ),
                ),
        )
        .child(
            div().flex().items_end().gap_5().w_full()
                .child(div().flex().flex_col().gap_2().flex_1().max_w(px(320.)).child(caps_label("PRESETS")).child(preset_trigger))
                .child(
                    div().flex().flex_col().gap_2().flex_1()
                        .child(
                            div().flex().items_center().justify_between()
                                .child(div().flex().items_center().gap_1().child(caps_label("GLOBAL BRIGHTNESS")).child(help(app, cx, Topic::BrightnessCap, 0)))
                                .child(
                                    div().id("st-unlock").cursor_pointer()
                                        .child(if rgb_st.brightness_unlock { status_pill("100% unlocked", WARN, WARN_BG, WARN_BORDER).font_family(MONO_FONT) } else { status_pill("70% cap", OK, OK_BG, OK_BORDER).font_family(MONO_FONT) })
                                        .on_click(cx.listener(move |this, _, _, cx| if !this.busy() {
                                            let mut n = rgb_st; n.brightness_unlock = !n.brightness_unlock;
                                            if !n.brightness_unlock && n.brightness > RGB_SOFT_CAP { n.brightness = RGB_SOFT_CAP; }
                                            this.libhmk_update_rgb(n, cx);
                                        })),
                                ),
                        )
                        .child(div().flex().items_center().gap_3().h(px(36.)).child(libhmk_slider(app, LibhmkField::RgbBrightness, false, 180.0, !busy, cx)).child(libhmk_compact_pct_box(app, LibhmkField::RgbBrightness, FIELD, !busy, cx))),
                ),
        )
        .child(div().flex().gap_3().w_full().flex_1().child(col_layers).child(col_mid).children(col_right_opt));

    div().flex().items_start().gap_4().w_full().child(left_card).child(right_card)
}

// ---------------------------------------------------------------- Remap, Gamepad & Macros

fn remap_tab_switch(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    div().flex().w_full().p(px(3.)).rounded_md().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE)).children(
        [("hmk-rtab-0", "Keys", 0u8), ("hmk-rtab-1", "Gamepad", 1), ("hmk-rtab-2", "Macros", 2)].map(|(id, label, tab)| {
            let on = app.libhmk_remap_subtab == tab;
            div().id(id).flex_1().flex().justify_center().py(px(5.)).rounded_sm().text_size(px(13.)).cursor_pointer()
                .when(on, |d| d.bg(rgb(accent())).text_color(rgb(on_accent())).font_weight(FontWeight::SEMIBOLD))
                .when(!on, |d| d.text_color(rgb(MUTED)).hover(|s| s.text_color(rgb(TEXT))))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.libhmk_remap_subtab = tab; this.libhmk_remap_search_active = false; this.libhmk_clear_drag(); this.sync_live(); cx.notify();
                }))
        }),
    )
}

pub fn remap_page(app: &Leiifa, cx: &mut Cx) -> Div {
    let Some(st) = &app.libhmk else { return loading_card("Remap", app, cx) };
    let sel = app.selected_libhmk_keys();
    let (left_body, right_card) = match app.libhmk_remap_subtab {
        1 => (remap_gamepad_left(app, st, &sel, cx), remap_gamepad_right(app, st, &sel, cx)),
        2 => (remap_macros_left(app, st, &sel, cx), remap_macros_right(app, cx)),
        _ => (remap_keys_left(app, st, &sel, cx), remap_keys_right(app, st, &sel, cx)),
    };
    let left_card = hmk_card().flex_none().flex_basis(px(344.)).w(px(344.)).min_h(px(340.)).gap_3().child(remap_tab_switch(app, cx)).child(left_body);
    div().flex().items_start().gap_3().w_full().child(left_card).child(right_card)
}

fn build_remap_preset(id: u8) -> [u8; NUM_KEYS] {
    let mut km: [u8; NUM_KEYS] = [
        0x27, 0x1C, 0x1D, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x2B, 0x2C, 0x28,
        0x29, 0x12, 0x18, 0x06, 0x13, 0x15, 0x1A, 0x16, 0x0A, 0x10, 0x11, 0x2D, 0x2E, 0x2F,
        0x37, 0x02, 0x14, 0x05, 0x07, 0x08, 0x09, 0x0B, 0x0C, 0x0D, 0x31, 0x32, 0x26,
        0x7C, 0x1B, 0x19, 0x04, 0x17, 0x03, 0x0F, 0x0E, 0x34, 0x35, 0x36, 0x80,
        0x7B, 0x7E, 0x7D, 0x2A, 0x81, 0x63, 0x7F, 0xC1,
    ];
    match id {
        0 => km,
        1 => {
            let mut f = [0x01u8; NUM_KEYS];
            f[0] = 0x33;
            for i in 0..12 { f[1 + i] = 0x38 + i as u8; }
            for &(idx, kc) in &[
                (13, 0x4A), (16, 0x50), (29, 0x4E), (30, 0x4F), (31, 0x4D), (21, 0x49), (22, 0x50), (23, 0x4C),
                (24, 0x44), (34, 0x48), (35, 0x4E), (36, 0x4F), (37, 0x4D), (47, 0x4B), (48, 0x86), (49, 0x88),
                (50, 0x87), (38, 0x8A), (39, 0x8C), (40, 0xD2), (52, 0x50), (57, 0x4E), (58, 0x4F), (59, 0x4D),
            ] { f[idx] = kc; }
            f
        }
        2 => {
            km[11] = 0x2D; km[12] = 0x2E;
            km[15..27].copy_from_slice(&[0x32, 0x34, 0x35, 0x11, 0x1A, 0x07, 0x08, 0x04, 0x13, 0x0D, 0x36, 0x2C]);
            km[29..40].copy_from_slice(&[0x02, 0x10, 0x06, 0x16, 0x0A, 0x05, 0x09, 0x15, 0x0F, 0x14, 0x2B]);
            km[42..52].copy_from_slice(&[0x31, 0x12, 0x0B, 0x0C, 0x19, 0x03, 0x0E, 0x18, 0x17, 0x1B]);
            km
        }
        3 => {
            km[28] = 0x28;
            km[15..25].copy_from_slice(&[0x12, 0x18, 0x07, 0x11, 0x08, 0x0B, 0x0D, 0x16, 0x1A, 0x31]);
            km[29..39].copy_from_slice(&[0x02, 0x13, 0x14, 0x15, 0x05, 0x09, 0x0F, 0x06, 0x0A, 0x10]);
            km[42..49].copy_from_slice(&[0x1B, 0x19, 0x04, 0x17, 0x03, 0x0C, 0x0E]);
            km
        }
        4 => {
            km[15..25].copy_from_slice(&[0x12, 0x05, 0x13, 0x18, 0x03, 0x0B, 0x07, 0x16, 0x11, 0x31]);
            km[29..39].copy_from_slice(&[0x02, 0x14, 0x09, 0x15, 0x08, 0x1A, 0x0F, 0x06, 0x10, 0x0A]);
            km[42..49].copy_from_slice(&[0x1B, 0x19, 0x0E, 0x04, 0x17, 0x0C, 0x0D]);
            km
        }
        5 => {
            for &(idx, kc) in &[(29, 0x1F), (46, 0x23), (17, 0x1E), (33, 0x21), (22, 0x1C), (37, 0x1C), (23, 0x25), (30, 0x20), (19, 0x22), (42, 0x1D)] { km[idx] = kc; }
            km
        }
        _ => {
            for (i, &pos) in [15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 29, 30, 31, 32, 33, 34, 35, 36, 37, 42, 43, 44, 45, 46, 47, 48].iter().enumerate() { km[pos] = 0x02 + i as u8; }
            km
        }
    }
}

fn remap_keys_left(app: &Leiifa, st: &LibhmkStatus, sel: &[u8], cx: &mut Cx) -> Div {
    let (busy, prof, layer) = (app.busy(), st.profile, (app.libhmk_layer as usize).min(NUM_LAYERS - 1));
    let cur_km = st.keymaps[layer];
    let mut box_el = div().flex().flex_col().flex_auto().gap_2().w_full()
        .child(hmk_title("Remap keys", true).child(help(app, cx, Topic::Remap, 0)))
        .child(hmk_body("Select keys above and click or drag a binding from the palette, or right-click a key to reset it.", true));

    if !sel.is_empty() {
        let summary = if sel.len() == 1 { format!("{} mapped to {}", key_label(sel[0]), kc_name(cur_km[sel[0] as usize])) } else { format!("{} keys selected", sel.len()) };
        let (s1, s2) = (sel.to_vec(), sel.to_vec());
        box_el = box_el.child(
            div().flex().flex_col().gap(px(6.)).p(px(10.)).rounded_lg().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE))
                .child(div().text_size(px(12.5)).font_weight(FontWeight::BOLD).text_color(rgb(accent())).child(summary))
                .child(div().flex().gap_2().w_full()
                    .child(button("hmk-rm-trns", "Transparent", !busy).flex_1().justify_center().on_click(cx.listener(move |this, _, _, cx| if !this.busy() {
                        let mut n = cur_km; for &k in &s1 { n[k as usize] = 0x01; } this.libhmk_set_keymap_layer(prof, layer as u8, n, cx);
                    })))
                    .child(button("hmk-rm-none", "Disable", !busy).flex_1().justify_center().on_click(cx.listener(move |this, _, _, cx| if !this.busy() {
                        let mut n = cur_km; for &k in &s2 { n[k as usize] = 0x00; } this.libhmk_set_keymap_layer(prof, layer as u8, n, cx);
                    })))),
        );
    }

    let presets = [
        (0u8, "Default", glyph::PRESET_DEFAULT), (1, "Function", glyph::PRESET_FUNCTION), (2, "Dvorak", glyph::PRESET_DVORAK),
        (3, "Colemak", glyph::PRESET_COLEMAK), (4, "Workman", glyph::PRESET_WORKMAN), (5, "1337", glyph::PRESET_1337), (6, "ABC", glyph::PRESET_ABC),
    ];
    let mut preset_grid = div().flex().flex_col().gap(px(6.)).w_full();
    for chunk in presets.chunks(4) {
        let mut row = div().flex().gap(px(6.)).w_full();
        for &(pid, label, ic) in chunk {
            let fn_main_warn = pid == 1 && layer == 0;
            let fn_armed = fn_main_warn && app.libhmk_confirm_action.as_deref() == Some("preset-fn-main");
            let is_active = !fn_armed && cur_km == build_remap_preset(pid);
            let tile = div()
                .id(("hmk-rm-pre", pid as usize)).flex_1().min_w_0().h(px(64.)).rounded_lg().border_1()
                .border_color(rgb(if fn_armed { WARN_BORDER } else if is_active { accent() } else { LINE_SUBTLE }))
                .flex().flex_col().items_center().justify_center().gap(px(4.))
                .when(!busy, |d| d.cursor_pointer().hover(move |s| s.border_color(rgb(if fn_armed { WARN } else { accent() }))))
                .child(icon(ic).w(px(36.)).h(px(24.)).text_color(rgb(if fn_armed { WARN } else if is_active { accent() } else { TEXT })))
                .child(div().text_size(px(11.)).font_weight(if fn_armed || is_active { FontWeight::BOLD } else { FontWeight::MEDIUM })
                    .text_color(rgb(if fn_armed { WARN } else if is_active { TEXT } else { BODY })).whitespace_nowrap()
                    .child(if fn_armed { "Confirm?" } else { label }))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| if !this.busy() {
                    if fn_main_warn && this.libhmk_confirm_action.as_deref() != Some("preset-fn-main") {
                        this.libhmk_confirm_action = Some("preset-fn-main".into());
                        this.toast(false, "Function preset on Main Layer", vec!["This replaces normal typing keys on Main Layer. Click Function again to confirm, or switch to Fn Layer 1 first.".into()], cx);
                        return;
                    }
                    this.libhmk_confirm_action = None;
                    this.libhmk_set_keymap_layer(prof, layer as u8, build_remap_preset(pid), cx);
                }));
            row = row.child(if fn_armed { tile.bg(rgb(WARN_BG)) } else if is_active { tile.bg(gpui::rgba(accent_alpha(0x22))) } else { fx::hover_bg(tile, format!("hmk-rm-pre-{pid}"), Some(PANEL_HI), PANEL_HOVER, !busy) });
        }
        for _ in chunk.len()..4 { row = row.child(div().flex_1().min_w_0()); }
        preset_grid = preset_grid.child(row);
    }
    box_el.child(div().pt_1().child(caps_label("SELECT A PRESET"))).child(preset_grid)
}

fn keycode_svg_icon(code: u8) -> Option<&'static str> {
    Some(match code {
        0x50 => glyph::KEY_ARROW_UP, 0x4F => glyph::KEY_ARROW_DOWN, 0x4E => glyph::KEY_ARROW_LEFT, 0x4D => glyph::KEY_ARROW_RIGHT,
        0x8C => glyph::KEY_MEDIA_PLAY, 0x89 => glyph::KEY_MEDIA_NEXT, 0x8A => glyph::KEY_MEDIA_PREV, 0x8B => glyph::KEY_MEDIA_STOP,
        0x86 => glyph::KEY_VOL_MUTE, 0x87 => glyph::KEY_VOL_UP, 0x88 => glyph::KEY_VOL_DOWN,
        0x97 => glyph::KEY_BRIGHT_UP, 0x98 => glyph::KEY_BRIGHT_DOWN,
        0x9B => glyph::KEY_MOUSE_L, 0x9C => glyph::KEY_MOUSE_R, 0x9D => glyph::KEY_MOUSE_M, 0x9E => glyph::KEY_MOUSE_4, 0x9F => glyph::KEY_MOUSE_5,
        _ => return None,
    })
}

fn category_icon_badge(group_idx: usize) -> Div {
    let ic = match group_idx { 0 => glyph::CAT_BASIC, 1 => glyph::CAT_EXTENDED, 2 => glyph::SETTINGS, 3 => glyph::MEDIA, _ => glyph::PRESET_FUNCTION };
    div().size(px(22.)).flex_none().rounded_sm().bg(rgb(PANEL_HI)).border_1().border_color(rgb(LINE_SUBTLE)).flex().items_center().justify_center().child(icon(ic).size(px(13.)).text_color(rgb(BODY)))
}

fn key_button_content(code: u8, name: &'static str) -> AnyElement {
    if let Some(svg_path) = keycode_svg_icon(code) {
        let short = match code {
            0x4D..=0x50 => "", 0x8C => "Play", 0x89 => "Next", 0x8A => "Prev", 0x8B => "Stop",
            0x86 => "Mute", 0x87 => "Vol+", 0x88 => "Vol-", 0x97 => "Br+", 0x98 => "Br-",
            0x9B => "M1", 0x9C => "M2", 0x9D => "M3", 0x9E => "M4", 0x9F => "M5", _ => name,
        };
        let ic = if matches!(code, 0x9B..=0x9F) { icon(svg_path).w(px(12.)).h(px(17.)).text_color(rgb(TEXT)) } else { icon(svg_path).w(px(18.)).h(px(14.)).text_color(rgb(TEXT)) };
        if short.is_empty() { return ic.into_any_element(); }
        return div().flex().items_center().justify_center().gap(px(4.)).child(ic).child(div().text_size(px(11.)).text_color(rgb(BODY)).child(short)).into_any_element();
    }
    let sym = match code { 0x28 => Some("⌫"), 0x26 => Some("↵"), 0x29 => Some("⇥"), 0x37 => Some("⇪"), 0x7C | 0x80 => Some("⇧"), 0x7E | 0x82 => Some("⌘"), 0x00 => Some("⊘"), 0x01 => Some("▽"), _ => None };
    if let Some(s) = sym {
        return div().flex().items_center().justify_center().gap(px(4.)).child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(s)).child(div().text_size(px(11.5)).text_color(rgb(TEXT)).child(name)).into_any_element();
    }
    div().child(name).into_any_element()
}

fn libhmk_kc_tags(code: u8) -> &'static str {
    match code {
        0x00 => "none disable clear empty", 0x01 => "transparent inherit fallthrough clear",
        0x26 => "enter return", 0x27 => "esc escape", 0x28 => "backspace bksp delete", 0x29 => "tab",
        0x2A => "space spacebar", 0x2B => "minus dash underscore", 0x2C => "equal plus",
        0x2D => "left bracket brace", 0x2E => "right bracket brace", 0x2F => "backslash pipe",
        0x31 => "semicolon colon", 0x32 => "quote apostrophe", 0x33 => "grave tilde backtick",
        0x34 => "comma", 0x35 => "period dot", 0x36 => "slash question", 0x37 => "caps lock capslock",
        0x44 => "print screen screenshot prtsc", 0x47 => "insert ins", 0x48 => "home", 0x49 => "page up pgup",
        0x4A => "delete del", 0x4B => "end", 0x4C => "page down pgdn", 0x4D..=0x50 => "arrow direction",
        0x63 => "menu context app", 0x7B | 0x7F => "control ctrl modifier", 0x7C | 0x80 => "shift modifier",
        0x7D | 0x81 => "alt option modifier", 0x7E | 0x82 => "win windows super gui command meta modifier",
        0x86..=0x88 => "volume audio sound", 0x89..=0x8C => "media audio music track",
        0x97 | 0x98 => "brightness screen display", 0x9B..=0x9F => "mouse click button",
        0xC1..=0xC3 | 0xD1 => "fn layer", 0xC8..=0xCB | 0xD2 | 0xD3 => "profile switch", 0xD0 => "lock key",
        _ => "",
    }
}

fn remap_keys_right(app: &Leiifa, st: &LibhmkStatus, sel: &[u8], cx: &mut Cx) -> Div {
    let (locked, prof, layer) = (app.busy() || app.calibrating(), st.profile, (app.libhmk_layer as usize).min(NUM_LAYERS - 1));
    let can_bind = !locked && !sel.is_empty();
    let query = app.libhmk_remap_search.trim().to_ascii_lowercase();
    let (searching, search_focused) = (!query.is_empty(), app.libhmk_remap_search_active);

    let search_bar = div()
        .id("hmk-rm-search").flex().items_center().gap_2().w_full().h(px(36.)).px_3().rounded_lg().bg(rgb(FIELD))
        .border_1().border_color(rgb(if search_focused { accent() } else { LINE })).cursor_text()
        .child(icon(glyph::SEARCH).size(px(15.)).text_color(rgb(if search_focused { accent() } else { MUTED })))
        .child(
            div().flex_1().min_w_0().text_size(px(13.)).text_color(rgb(if app.libhmk_remap_search.is_empty() && !search_focused { MUTED } else { TEXT }))
                .child(if search_focused { format!("{}|", app.libhmk_remap_search) } else if app.libhmk_remap_search.is_empty() { "Search bindings or drag onto any key...".into() } else { app.libhmk_remap_search.clone() }),
        )
        .when(!app.libhmk_remap_search.is_empty(), |d| d.child(
            div().id("hmk-rm-search-clr").size(px(20.)).rounded_sm().flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(rgb(PANEL_HI)))
                .child(icon(glyph::CLOSE).size(px(13.)).text_color(rgb(MUTED)))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| { cx.stop_propagation(); this.libhmk_remap_search.clear(); cx.notify(); })),
        ))
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
            cx.stop_propagation(); this.libhmk_remap_search_active = true; this.libhmk_num_editing = None; this.libhmk_hex_editing = None; this.libhmk_rgb_editing = None; cx.notify();
        }));

    let mut groups_el = div().id("hmk-kc-scroll").flex().flex_col().gap_2().w_full().max_h(px(340.)).overflow_y_scroll().pr_1();
    let mut total_matches = 0usize;
    for (gi, &(gname, items)) in KEYCODE_GROUPS.iter().enumerate() {
        let filtered: Vec<(u8, &'static str)> = items.iter().copied().filter(|&(code, name)| {
            !searching || name.to_ascii_lowercase().contains(&query) || libhmk_kc_tags(code).contains(&query) || gname.to_ascii_lowercase().contains(&query)
        }).collect();
        if filtered.is_empty() { continue; }
        total_matches += filtered.len();
        let expanded = searching || app.libhmk_picker_open.get(gi).copied().unwrap_or(true);
        let header = fx::hover_bg(
            div().id(("hmk-kc-hdr", gi)).flex().items_center().gap_2().w_full().px_2().py(px(5.)).rounded_md().cursor_pointer()
                .child(category_icon_badge(gi))
                .child(div().flex_1().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(TEXT)).child(gname))
                .child(small_text(format!("{}", filtered.len())))
                .child(icon(if expanded { glyph::CHEV_UP } else { glyph::CHEV_DOWN }).size(px(15.)).text_color(rgb(MUTED)))
                .on_click(cx.listener(move |this, _, _, cx| if gi < this.libhmk_picker_open.len() { this.libhmk_picker_open[gi] = !this.libhmk_picker_open[gi]; cx.notify(); })),
            format!("hmk-kch-{gi}"), None, PANEL_HI, true,
        );
        let mut sec_el = div().flex().flex_col().gap(px(5.)).w_full().when(gi > 0, |d| d.pt_1().border_t_1().border_color(rgb(LINE_SUBTLE))).child(header);
        if expanded {
            let max_len = filtered.iter().map(|(_, n)| n.len()).max().unwrap_or(1);
            let cols = if max_len <= 2 { 10 } else if max_len <= 5 { 8 } else { 6 };
            let mut rows = div().flex().flex_col().gap(px(4.)).w_full();
            for (ri, chunk) in filtered.chunks(cols).enumerate() {
                let mut row = div().flex().gap(px(4.)).w_full();
                for (ci, &(code, name)) in chunk.iter().enumerate() {
                    row = row.child(
                        div().id(("hmk-kc", gi * 128 + ri * 16 + ci)).flex_1().min_w_0().h(px(30.)).px_1().rounded_md().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE))
                            .flex().items_center().justify_center()
                            .when(!locked, |d| d.cursor_pointer().hover(|s| s.border_color(rgb(accent())).bg(rgb(PANEL_HI))))
                            .when(!can_bind && !locked, |d| d.opacity(0.75)).when(locked, |d| d.opacity(0.45))
                            .text_size(px(11.5)).font_weight(FontWeight::MEDIUM).text_color(rgb(TEXT)).whitespace_nowrap().overflow_hidden()
                            .child(key_button_content(code, name))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                                if !this.busy() && !this.calibrating() { this.libhmk_start_drag(LibhmkDragPayload::Keycode(code), e.position); cx.notify(); }
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| if !this.busy() && !this.calibrating() {
                                let sel_keys = this.selected_libhmk_keys();
                                if !sel_keys.is_empty() && let Some(mut next) = this.libhmk.as_ref().map(|s| s.keymaps[layer]) {
                                    for k in sel_keys { next[k as usize] = code; }
                                    this.libhmk_set_keymap_layer(prof, layer as u8, next, cx);
                                }
                            })),
                    );
                }
                for _ in chunk.len()..cols { row = row.child(div().flex_1().min_w_0()); }
                rows = rows.child(row);
            }
            sec_el = sec_el.child(rows);
        }
        groups_el = groups_el.child(sec_el);
    }
    if total_matches == 0 {
        groups_el = groups_el.child(div().py_6().flex().justify_center().text_size(px(13.)).text_color(rgb(MUTED)).child(format!("No keys matching \"{}\"", app.libhmk_remap_search.trim())));
    }
    hmk_card().flex_1().min_w_0().min_h(px(340.)).gap_2().child(search_bar).child(groups_el)
}

const ANALOG_CURVE_PRESETS: &[(&str, [[u8; 2]; 4])] = &[
    ("Linear", [[10, 0], [90, 85], [170, 170], [245, 255]]),
    ("Fast / FPS", [[8, 0], [60, 130], [135, 225], [220, 255]]),
    ("Smooth / Racing", [[14, 0], [105, 45], [190, 140], [248, 255]]),
    ("Precision", [[18, 0], [115, 70], [195, 165], [250, 255]]),
];

fn eval_analog_curve(raw: u8, curve: &[[u8; 2]; 4]) -> f32 {
    let x = raw as f32;
    let p = curve.map(|pt| (pt[0] as f32, pt[1] as f32));
    let y = if x <= p[0].0 { p[0].1 } else if x >= p[3].0 { p[3].1 } else {
        let mut out = p[3].1;
        for w in p.windows(2) {
            if x <= w[1].0 { out = w[0].1 + (w[1].1 - w[0].1) * ((x - w[0].0) / (w[1].0 - w[0].0).max(1.0)).clamp(0.0, 1.0); break; }
        }
        out
    };
    (y / 255.0).clamp(0.0, 1.0)
}

fn compute_live_gamepad(app: &Leiifa, st: &LibhmkStatus) -> (f32, f32, f32, f32, f32, f32, u8) {
    let Some(live) = &app.live else { return (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0) };
    let gp = st.gamepad_options;
    let (mut ls, mut rs, mut lt, mut rt, mut max_raw) = ([0.0f32; 4], [0.0f32; 4], 0.0f32, 0.0f32, 0u8);
    for (led_idx, pk) in LAYOUT.iter().enumerate().take(NUM_KEYS) {
        let bid = st.gamepad_buttons[led_idx];
        if !(16..=25).contains(&bid) { continue; }
        let raw = live.get(proto::key_index(pk.row as usize, pk.col as usize)).map(|k| k.status).unwrap_or(0);
        max_raw = max_raw.max(raw);
        let v = eval_analog_curve(raw, &gp.analog_curve);
        match bid {
            16..=19 => ls[(bid - 16) as usize] = ls[(bid - 16) as usize].max(v),
            20..=23 => rs[(bid - 20) as usize] = rs[(bid - 20) as usize].max(v),
            24 => lt = lt.max(v),
            25 => rt = rt.max(v),
            _ => {}
        }
    }
    let resolve = |pos: f32, neg: f32| if gp.snappy_joystick && pos > 0.02 && neg > 0.02 { if pos >= neg { pos } else { -neg } } else { pos - neg };
    let clamp_s = |x: f32, y: f32| {
        if gp.square_joystick { (x.clamp(-1.0, 1.0), y.clamp(-1.0, 1.0)) }
        else { let m = (x * x + y * y).sqrt(); if m > 1.0 { (x / m, y / m) } else { (x, y) } }
    };
    let (lx, ly) = clamp_s(resolve(ls[3], ls[2]), resolve(ls[0], ls[1]));
    let (rx, ry) = clamp_s(resolve(rs[3], rs[2]), resolve(rs[0], rs[1]));
    (lx, ly, rx, ry, lt, rt, max_raw)
}

fn stick_pad(title: &'static str, x: f32, y: f32, square: bool) -> Div {
    let active = x.abs() > 0.02 || y.abs() > 0.02;
    let (px_f, py_f) = (((x + 1.0) * 0.5).clamp(0.0, 1.0), ((1.0 - y) * 0.5).clamp(0.0, 1.0));
    div().flex().flex_col().items_center().gap(px(6.)).child(caps_label(title))
        .child(
            div().relative().size(px(82.)).map(|d| if square { d.rounded_lg() } else { d.rounded_full() })
                .bg(if active { hex_hsla(accent(), 0.08) } else { rgb(FIELD).into() }).border_1().border_color(rgb(if active { accent() } else { LINE }))
                .child(div().absolute().left_0().right_0().top(relative(0.5)).h(px(1.)).bg(rgb(LINE_SUBTLE)))
                .child(div().absolute().top_0().bottom_0().left(relative(0.5)).w(px(1.)).bg(rgb(LINE_SUBTLE)))
                .child(div().absolute().left(relative(0.5)).top(relative(0.5)).ml(px(-2.)).mt(px(-2.)).size(px(4.)).rounded_full().bg(rgb(LINE)))
                .child(div().absolute().left(relative(px_f)).top(relative(py_f)).ml(px(-6.)).mt(px(-6.)).size(px(12.)).rounded_full().bg(rgb(if active { accent() } else { MUTED })).border_2().border_color(rgb(SURFACE_CHROME))),
        )
        .child(div().font_family(MONO_FONT).text_size(px(10.5)).text_color(rgb(if active { TEXT } else { MUTED })).whitespace_nowrap().child(format!("{x:+.2}, {y:+.2}")))
}

fn trigger_bar(label: &'static str, val: f32) -> Div {
    let active = val > 0.02;
    div().flex().items_center().gap_2().w_full()
        .child(div().w(px(24.)).flex_none().font_family(MONO_FONT).text_size(px(11.)).font_weight(FontWeight::BOLD).text_color(rgb(if active { TEXT } else { MUTED })).child(label))
        .child(div().flex_1().h(px(8.)).rounded_full().bg(rgb(TRACK)).overflow_hidden().child(div().h_full().w(relative(val.clamp(0.0, 1.0))).rounded_full().bg(rgb(if active { accent() } else { FAINT }))))
        .child(div().w(px(38.)).flex_none().flex().justify_end().font_family(MONO_FONT).text_size(px(11.)).text_color(rgb(if active { TEXT } else { MUTED })).whitespace_nowrap().child(format!("{}%", (val * 100.0).round() as u32)))
}

fn remap_gamepad_left(app: &Leiifa, st: &LibhmkStatus, _sel: &[u8], cx: &mut Cx) -> Div {
    let (busy, locked, prof, opts, gp) = (app.busy(), app.busy() || app.calibrating(), st.profile, st.options, st.gamepad_options);
    let bound_count = st.gamepad_buttons.iter().filter(|&&b| b != 0).count();
    let (lx, ly, rx, ry, lt, rt, _) = compute_live_gamepad(app, st);
    let opt_row = |id: &'static str, title: &'static str, on: bool, div_b: bool, mut next_gp: madctl::libhmk::GamepadOptions, set: fn(&mut madctl::libhmk::GamepadOptions, bool), cx: &mut Cx| {
        set(&mut next_gp, !on);
        ind_toggle_row(id, title, on, !busy, div_b, move |this, cx| this.libhmk_set_gamepad_options(prof, next_gp, cx), cx)
    };
    div().flex().flex_col().flex_auto().gap_3().w_full()
        .child(div().flex().items_center().justify_between().gap_2()
            .child(card_title("Enable gamepad", false, true).child(help(app, cx, Topic::GamepadAnalog, 0)))
            .child(div().id("hmk-gp-master").when(!busy, |d| d.cursor_pointer()).child(toggle(Some(opts.xinput_enabled), !busy))
                .on_click(cx.listener(move |this, _, _, cx| if !this.busy() { let mut n = opts; n.xinput_enabled = !n.xinput_enabled; this.libhmk_update_options(n, cx); }))))
        .child(hmk_body("Map magnetic key travel to analog Xbox sticks and triggers. Right-click any key above to clear it.", true))
        .child(
            div().flex().flex_col().w_full().px_3().py(px(2.)).rounded_lg().bg(rgb(SURFACE_CHROME)).border_1().border_color(rgb(LINE_SUBTLE))
                .child(opt_row("hmk-gp-kb", "Enable keyboard keys", gp.keyboard_enabled, true, gp, |g, v| g.keyboard_enabled = v, cx))
                .child(opt_row("hmk-gp-ov", "Override mapped keys", gp.gamepad_override, true, gp, |g, v| g.gamepad_override = v, cx))
                .child(opt_row("hmk-gp-sq", "Square joystick", gp.square_joystick, true, gp, |g, v| g.square_joystick = v, cx))
                .child(opt_row("hmk-gp-sn", "Snappy opposing axes", gp.snappy_joystick, false, gp, |g, v| g.snappy_joystick = v, cx)),
        )
        .child(
            div().flex().flex_col().gap_3().w_full().p_3().rounded_lg().bg(rgb(SURFACE_CHROME)).border_1().border_color(rgb(LINE_SUBTLE))
                .child(caps_label("LIVE JOYSTICK TESTER"))
                .child(div().flex().items_center().justify_around().w_full().py(px(2.)).child(stick_pad("LEFT STICK", lx, ly, gp.square_joystick)).child(stick_pad("RIGHT STICK", rx, ry, gp.square_joystick)))
                .child(div().flex().flex_col().gap(px(6.)).w_full().pt_2().border_t_1().border_color(rgb(LINE_SUBTLE)).child(trigger_bar("LT", lt)).child(trigger_bar("RT", rt))),
        )
        .child(
            div().flex().gap_2().w_full()
                .child(primary("hmk-gp-wasd", "WASD to stick", !locked).flex_1().px_3().whitespace_nowrap().on_click(cx.listener(move |this, _, _, cx| {
                    if !this.busy() && !this.calibrating() && let Some(mut next) = this.libhmk.as_ref().map(|s| s.gamepad_buttons) {
                        for &(i, b) in &[(16, 16), (30, 17), (29, 18), (31, 19), (15, 24), (17, 25)] { next[i] = b; }
                        this.libhmk_set_gamepad_buttons(prof, next, cx);
                    }
                })))
                .child(button("hmk-gp-clr", "Clear all", !locked && bound_count > 0).flex_1().h(px(34.)).px_3().whitespace_nowrap().on_click(cx.listener(move |this, _, _, cx| {
                    if !this.busy() && !this.calibrating() && bound_count > 0 { this.libhmk_set_gamepad_buttons(prof, [0u8; NUM_KEYS], cx); }
                }))),
        )
}

fn remap_gamepad_right(app: &Leiifa, st: &LibhmkStatus, sel: &[u8], cx: &mut Cx) -> Div {
    let (locked, prof, gp) = (app.busy() || app.calibrating(), st.profile, st.gamepad_options);
    let (can_bind, curve, sel_pt) = (!locked && !sel.is_empty(), gp.analog_curve, app.libhmk_curve_point.min(3));
    let (_, _, _, _, _, _, max_raw) = compute_live_gamepad(app, st);
    let bound_count = st.gamepad_buttons.iter().filter(|&&b| b != 0).count();
    let active_sel_bid = (sel.len() == 1).then(|| st.gamepad_buttons[sel[0] as usize]).filter(|&b| b != 0);

    let gp_row = |items: &[(u8, Option<&'static str>, &'static str, bool)], cx: &mut Cx| {
        div().flex().gap(px(6.)).w_full().children(items.iter().map(|&(bid, prefix, label, analog)| {
            let (is_bound, is_clear) = (active_sel_bid == Some(bid), bid == 0);
            let face_dot = match bid { 1 => Some(0x22c55e), 2 => Some(0xef4444), 3 => Some(0x3b82f6), 4 => Some(0xeab308), _ => None };
            div().id(("hmk-gp-b", bid as usize)).flex_1().min_w_0().h(px(34.)).px_2().rounded_md()
                .bg(rgb(if is_bound { PANEL_HI } else { FIELD })).border_1().border_color(rgb(if is_bound { accent() } else { LINE_SUBTLE }))
                .flex().items_center().justify_center().gap(px(6.))
                .when(!locked, |d| d.cursor_pointer().hover(move |s| s.border_color(rgb(if is_clear { MUTED } else { accent() })).bg(rgb(PANEL_HI))))
                .when(!can_bind && !locked, |d| d.opacity(0.82)).when(locked, |d| d.opacity(0.45))
                .map(|d| if let Some(dc) = face_dot {
                    d.child(div().size(px(10.)).flex_none().rounded_full().bg(rgb(dc)))
                        .child(div().text_size(px(12.5)).font_weight(FontWeight::BOLD).text_color(rgb(TEXT)).whitespace_nowrap().child(label))
                } else {
                    d.when(analog, |el| el.child(div().size(px(6.)).flex_none().rounded_full().bg(rgb(if is_bound { accent() } else { MUTED }))))
                        .when_some(prefix, |el, sym| el.child(div().text_size(px(12.)).text_color(rgb(if is_bound { accent() } else { MUTED })).whitespace_nowrap().child(sym)))
                        .child(div().text_size(px(12.)).font_weight(if is_bound { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }).text_color(rgb(if is_clear { MUTED } else { TEXT })).whitespace_nowrap().overflow_hidden().child(label))
                })
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    if !this.busy() && !this.calibrating() { this.libhmk_start_drag(LibhmkDragPayload::Gamepad(bid), e.position); cx.notify(); }
                }))
                .on_click(cx.listener(move |this, _, _, cx| if !this.busy() && !this.calibrating() {
                    let sel_keys = this.selected_libhmk_keys();
                    if !sel_keys.is_empty() && let Some(mut next) = this.libhmk.as_ref().map(|s| s.gamepad_buttons) {
                        for k in sel_keys { next[k as usize] = bid; }
                        this.libhmk_set_gamepad_buttons(prof, next, cx);
                    }
                }))
        }))
    };

    let mapping_card = hmk_stacked_card().gap_3()
        .child(div().flex().items_center().justify_between().gap_2().child(hmk_title("Controller mapping", true)).child(
            div().flex().items_center().gap_2()
                .when(!sel.is_empty(), |d| d.child(status_pill(if sel.len() == 1 { format!("Key {}", short_key_label(sel[0])) } else { format!("{} keys", sel.len()) }, BODY, FIELD, LINE_SUBTLE)))
                .child(if bound_count > 0 { status_pill(format!("{bound_count} bound"), accent(), PANEL_HI, LINE).font_family(MONO_FONT) } else { status_pill("None bound", MUTED, FIELD, LINE_SUBTLE) }),
        ))
        .child(hmk_body("Select keys above and click a control, or drag any control onto a keycap.", true))
        .child(div().flex().flex_col().gap(px(6.)).w_full().child(caps_label("FACE & D-PAD"))
            .child(gp_row(&[(1, None, "A", false), (2, None, "B", false), (3, None, "X", false), (4, None, "Y", false)], cx))
            .child(gp_row(&[(5, Some("↑"), "D-Up", false), (6, Some("↓"), "D-Down", false), (7, Some("←"), "D-Left", false), (8, Some("→"), "D-Right", false)], cx)))
        .child(div().flex().flex_col().gap(px(6.)).w_full().pt_2().border_t_1().border_color(rgb(LINE_SUBTLE)).child(caps_label("SHOULDERS, STICKS & SYSTEM"))
            .child(gp_row(&[(14, None, "LB", false), (15, None, "RB", false), (12, None, "L3 Click", false), (13, None, "R3 Click", false)], cx))
            .child(gp_row(&[(9, None, "Start", false), (10, None, "Back", false), (11, None, "Home", false), (0, Some("⊘"), "Clear", false)], cx)))
        .child(div().flex().flex_col().gap(px(6.)).w_full().pt_2().border_t_1().border_color(rgb(LINE_SUBTLE))
            .child(div().flex().items_center().justify_between().child(caps_label("ANALOG STICKS & TRIGGERS")).child(small_text("Uses response curve below")))
            .child(gp_row(&[(16, None, "L-Stick ↑", true), (17, None, "L-Stick ↓", true), (18, None, "L-Stick ←", true), (19, None, "L-Stick →", true)], cx))
            .child(gp_row(&[(20, None, "R-Stick ↑", true), (21, None, "R-Stick ↓", true), (22, None, "R-Stick ←", true), (23, None, "R-Stick →", true)], cx))
            .child(gp_row(&[(24, None, "LT · Left Trigger", true), (25, None, "RT · Right Trigger", true)], cx)));

    let curve_cols = (0..48usize).map(|ci| {
        let sx = ((ci as f32 + 0.5) / 48.0 * 255.0).round().clamp(0.0, 255.0) as u8;
        let h_frac = eval_analog_curve(sx, &curve).clamp(0.015, 1.0);
        div().flex_1().h_full().flex().flex_col().justify_end().child(
            div().w_full().h(relative(h_frac)).bg(hex_hsla(accent(), if max_raw > 5 && sx <= max_raw { 0.65 } else { 0.22 })).border_t_2().border_color(rgb(accent())),
        )
    });
    let curve_dots = curve.iter().enumerate().map(|(pi, pt)| {
        let active = pi == sel_pt;
        let (sz, fx, fy) = (if active { 14.0 } else { 10.0 }, (pt[0] as f32 / 255.0).clamp(0.0, 1.0), (1.0 - pt[1] as f32 / 255.0).clamp(0.0, 1.0));
        div().id(("hmk-cv-dot", pi)).absolute().left(relative(fx)).top(relative(fy)).ml(px(-sz * 0.5)).mt(px(-sz * 0.5)).size(px(sz)).rounded_full()
            .bg(rgb(if active { TEXT } else { accent() })).border_2().border_color(rgb(if active { accent() } else { SURFACE_CHROME }))
            .when(active, |d| d.shadow_md()).cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| { this.libhmk_curve_point = pi; cx.notify(); }))
    });
    let curve_plot = div().relative().flex_1().min_w_0().h(px(136.))
        .child(
            div().absolute().inset_0().rounded_lg().bg(rgb(SURFACE_CHROME)).border_1().border_color(rgb(LINE)).overflow_hidden()
                .child(div().absolute().left_0().right_0().top(relative(0.25)).h(px(1.)).bg(rgb(LINE_SUBTLE)))
                .child(div().absolute().left_0().right_0().top(relative(0.50)).h(px(1.)).bg(rgb(LINE)))
                .child(div().absolute().left_0().right_0().top(relative(0.75)).h(px(1.)).bg(rgb(LINE_SUBTLE)))
                .child(div().absolute().top_0().bottom_0().left(relative(0.25)).w(px(1.)).bg(rgb(LINE_SUBTLE)))
                .child(div().absolute().top_0().bottom_0().left(relative(0.50)).w(px(1.)).bg(rgb(LINE)))
                .child(div().absolute().top_0().bottom_0().left(relative(0.75)).w(px(1.)).bg(rgb(LINE_SUBTLE)))
                .child(div().absolute().inset_0().flex().items_end().gap(px(1.)).children(curve_cols))
                .when(max_raw > 5, |d| d.child(div().absolute().top_0().bottom_0().left(relative((max_raw as f32 / 255.0).clamp(0.0, 1.0))).w(px(2.)).bg(rgb(TEXT)))),
        )
        .child(div().absolute().inset_0().children(curve_dots));

    let preset_row = div().flex().gap(px(4.)).w_full().p(px(3.)).rounded_lg().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE)).children(
        ANALOG_CURVE_PRESETS.iter().enumerate().map(|(pi, &(lbl, preset_c))| {
            let on = curve == preset_c;
            div().id(("hmk-cv-pre", pi)).flex_1().min_w_0().h(px(28.)).px_2().rounded_md().flex().items_center().justify_center()
                .when(on, |d| d.bg(rgb(accent())).text_color(rgb(on_accent())).font_weight(FontWeight::SEMIBOLD))
                .when(!on, |d| d.text_color(rgb(MUTED)).font_weight(FontWeight::MEDIUM).when(!locked, |el| el.hover(|s| s.bg(rgb(PANEL_HI)).text_color(rgb(TEXT)))))
                .text_size(px(11.5)).when(!locked, |d| d.cursor_pointer()).whitespace_nowrap().overflow_hidden().child(lbl)
                .on_click(cx.listener(move |this, _, _, cx| if !this.busy() && !this.calibrating() { let mut n = gp; n.analog_curve = preset_c; this.libhmk_set_gamepad_options(prof, n, cx); }))
        }),
    );

    let pt_tabs = div().flex().gap(px(3.)).p(px(2.)).rounded_md().bg(rgb(SURFACE_CHROME)).border_1().border_color(rgb(LINE_SUBTLE)).children((0..4usize).map(|pi| {
        let on = pi == sel_pt;
        div().id(("hmk-cv-pt", pi)).px(px(9.)).h(px(24.)).rounded_sm().flex().items_center().justify_center().cursor_pointer()
            .when(on, |d| d.bg(rgb(accent())).text_color(rgb(on_accent())))
            .when(!on, |d| d.text_color(rgb(MUTED)).hover(|s| s.bg(rgb(PANEL_HI)).text_color(rgb(TEXT))))
            .font_family(MONO_FONT).text_size(px(11.)).font_weight(FontWeight::BOLD).child(format!("P{}", pi + 1))
            .on_click(cx.listener(move |this, _, _, cx| { this.libhmk_curve_point = pi; cx.notify(); }))
    }));

    let (cur_x, cur_y) = (curve[sel_pt][0], curve[sel_pt][1]);
    let min_x = if sel_pt == 0 { 0u8 } else { curve[sel_pt - 1][0].saturating_add(5) };
    let max_x = if sel_pt == 3 { 255u8 } else { curve[sel_pt + 1][0].saturating_sub(5) };
    let mut c_x_dn = curve; c_x_dn[sel_pt][0] = cur_x.saturating_sub(8).max(min_x);
    let mut c_x_up = curve; c_x_up[sel_pt][0] = cur_x.saturating_add(8).min(max_x);
    let mut c_y_dn = curve; c_y_dn[sel_pt][1] = cur_y.saturating_sub(8);
    let mut c_y_up = curve; c_y_up[sel_pt][1] = cur_y.saturating_add(8);

    let stepper = |name: &'static str, val_u8: u8, dn_id: &'static str, dn_en: bool, dn_c: [[u8; 2]; 4], up_id: &'static str, up_en: bool, up_c: [[u8; 2]; 4], cx: &mut Cx| {
        let btn = |id: &'static str, lbl: &'static str, en: bool, nc: [[u8; 2]; 4], cx: &mut Cx| {
            div().id(id).size(px(24.)).flex_none().rounded_sm().bg(rgb(PANEL)).border_1().border_color(rgb(if en { LINE } else { LINE_SUBTLE }))
                .flex().items_center().justify_center().text_size(px(13.)).font_weight(FontWeight::BOLD).text_color(rgb(if en { TEXT } else { FAINT }))
                .when(en, |d| d.cursor_pointer().hover(|s| s.border_color(rgb(accent())).bg(rgb(PANEL_HI)))).child(lbl)
                .on_click(cx.listener(move |this, _, _, cx| if en && !this.busy() && !this.calibrating() { let mut n = gp; n.analog_curve = nc; this.libhmk_set_gamepad_options(prof, n, cx); }))
        };
        div().flex().items_center().gap(px(6.))
            .child(div().text_size(px(11.5)).font_weight(FontWeight::MEDIUM).text_color(rgb(MUTED)).child(name))
            .child(btn(dn_id, "−", dn_en, dn_c, cx))
            .child(div().w(px(36.)).flex().justify_center().font_family(MONO_FONT).text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(TEXT)).whitespace_nowrap().child(format!("{}%", (val_u8 as f32 / 255.0 * 100.0).round() as u32)))
            .child(btn(up_id, "+", up_en, up_c, cx))
    };

    let live_readout: AnyElement = if max_raw > 5 {
        status_pill(format!("In {}% to Out {}%", (max_raw as f32 / 255.0 * 100.0).round() as u32, (eval_analog_curve(max_raw, &curve) * 100.0).round() as u32), accent(), PANEL_HI, LINE).font_family(MONO_FONT).into_any_element()
    } else { small_text("Key travel to stick output").into_any_element() };

    let curve_card = hmk_stacked_card().gap_3()
        .child(div().flex().items_center().justify_between().gap_2().child(hmk_title("Analog response curve", true).child(help(app, cx, Topic::GamepadAnalog, 2))).child(live_readout))
        .child(preset_row)
        .child(
            div().flex().flex_col().gap(px(6.)).w_full()
                .child(div().flex().items_start().gap_2().w_full()
                    .child(div().w(px(34.)).h(px(136.)).flex_none().flex().flex_col().justify_between().items_end().py(px(2.)).font_family(MONO_FONT).text_size(px(10.)).text_color(rgb(MUTED)).whitespace_nowrap().child("100%").child("50%").child("0%"))
                    .child(curve_plot))
                .child(div().flex().items_center().justify_between().pl(px(42.)).font_family(MONO_FONT).text_size(px(10.)).text_color(rgb(MUTED)).child("0%").child("KEY TRAVEL").child("100%")),
        )
        .child(
            div().flex().flex_wrap().items_center().justify_between().gap_2().w_full().px_3().py_2().rounded_lg().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE))
                .child(pt_tabs)
                .child(div().flex().flex_wrap().items_center().gap_4()
                    .child(stepper("Travel", cur_x, "hmk-cv-xdn", !locked && c_x_dn[sel_pt][0] != cur_x, c_x_dn, "hmk-cv-xup", !locked && c_x_up[sel_pt][0] != cur_x, c_x_up, cx))
                    .child(stepper("Output", cur_y, "hmk-cv-ydn", !locked && c_y_dn[sel_pt][1] != cur_y, c_y_dn, "hmk-cv-yup", !locked && c_y_up[sel_pt][1] != cur_y, c_y_up, cx))),
        );
    div().flex().flex_col().flex_1().min_w_0().gap_3().child(mapping_card).child(curve_card)
}

fn remap_macros_left(app: &Leiifa, st: &LibhmkStatus, sel: &[u8], cx: &mut Cx) -> Div {
    let (locked, layer) = (app.busy() || app.calibrating(), app.libhmk_layer.min(3));
    let used_nodes = st.macros.iter().filter(|n| n.action != 0).count();
    let frac = (used_nodes as f32 / NUM_MACRO_NODES as f32).clamp(0.0, 1.0);
    let can_save = !locked && sel.len() == 1 && !app.libhmk_macro_draft.is_empty();
    let target_key = sel.first().copied();

    let bound_macros: Vec<(usize, u8, u8)> = st.advanced_keys.iter().enumerate()
        .filter_map(|(slot, ak)| (ak.layer == layer).then_some(match ak.data { AdvancedKeyData::Macro { head } => Some((slot, ak.key, head)), _ => None }).flatten())
        .collect();

    let bound_section = (!bound_macros.is_empty()).then(|| {
        let rows = div().id("hmk-bm-list").flex().flex_col().gap(px(4.)).w_full().max_h(px(120.)).overflow_y_scroll().children(bound_macros.into_iter().map(|(slot, mkey, head)| {
            let steps = read_macro_chain(&st.macros, head);
            let preview = if steps.is_empty() { "Empty".into() } else {
                let first: Vec<&str> = steps.iter().take(4).map(|(kc, _, _)| kc_name(*kc)).collect();
                if steps.len() > 4 { format!("{}, +{} more · {} steps", first.join(", "), steps.len() - 4, steps.len()) }
                else { format!("{} · {} {}", first.join(", "), steps.len(), if steps.len() == 1 { "step" } else { "steps" }) }
            };
            let is_sel = target_key == Some(mkey);
            div().id(("hmk-bm-row", slot)).flex().items_center().justify_between().gap_2().px_2().py(px(5.)).rounded_md()
                .bg(rgb(if is_sel { PANEL_HI } else { FIELD })).border_1().border_color(rgb(if is_sel { accent() } else { LINE_SUBTLE })).cursor_pointer().hover(|s| s.border_color(rgb(accent())))
                .child(div().flex().flex_col().flex_1().min_w_0()
                    .child(div().flex().items_center().gap_2().child(div().text_size(px(12.)).font_weight(FontWeight::BOLD).text_color(rgb(accent())).child(key_label(mkey))).child(small_text("Click to edit")))
                    .child(div().text_size(px(11.)).text_color(rgb(BODY)).whitespace_nowrap().overflow_hidden().child(preview)))
                .child(div().id(("hmk-bm-del", slot)).flex_none().size(px(22.)).rounded_sm().flex().items_center().justify_center()
                    .when(!locked, |d| d.cursor_pointer().hover(|s| s.bg(rgb(PANEL_HOVER))))
                    .child(icon(glyph::TRASH).size(px(12.)).text_color(rgb(if !locked { MUTED } else { FAINT })))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| if !this.busy() && !this.calibrating() { this.libhmk_delete_macro_slot(slot as u8, cx); })))
                .on_click(cx.listener(move |this, _, _, cx| this.libhmk_load_macro_for_edit(layer, mkey, head, cx)))
        }));
        div().flex().flex_col().gap(px(4.)).w_full().child(caps_label("BOUND MACROS ON THIS LAYER")).child(rows)
    });

    let mut steps_list = div().id("hmk-m-steps").flex().flex_col().gap(px(5.)).w_full().max_h(px(180.)).overflow_y_scroll();
    if app.libhmk_macro_draft.is_empty() {
        steps_list = steps_list.child(div().p_3().rounded_lg().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE)).child(small_text("Click keys on the right to add steps, or click a bound macro above to edit it.")));
    } else {
        for (i, &(kc, act, delay)) in app.libhmk_macro_draft.iter().enumerate() {
            steps_list = steps_list.child(
                div().flex().items_center().justify_between().gap_2().px_3().py(px(6.)).rounded_md().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE))
                    .child(div().flex().items_center().gap_2().text_size(px(12.))
                        .child(div().text_color(rgb(MUTED)).child(format!("{}.", i + 1)))
                        .child(div().font_weight(FontWeight::BOLD).text_color(rgb(accent())).child(match act { 1 => "Down", 3 => "Up", _ => "Tap" }))
                        .child(div().text_color(rgb(TEXT)).child(kc_name(kc)))
                        .child(div().font_family(MONO_FONT).text_color(rgb(MUTED)).child(format!("{delay} ms"))))
                    .child(div().id(("hmk-m-del", i)).cursor_pointer().px(px(4.)).text_size(px(12.)).text_color(rgb(MUTED)).hover(|s| s.text_color(rgb(BAD))).child("×")
                        .on_click(cx.listener(move |this, _, _, cx| if i < this.libhmk_macro_draft.len() { this.libhmk_macro_draft.remove(i); cx.notify(); }))),
            );
        }
    }

    div().flex().flex_col().flex_auto().gap_2().w_full()
        .child(div().flex().items_center().justify_between()
            .child(card_title("Macros", false, true).child(help(app, cx, Topic::Macros, 0)))
            .child(status_pill(format!("{used_nodes} / {NUM_MACRO_NODES}"), if frac > 0.85 { WARN } else { MUTED }, if frac > 0.85 { WARN_BG } else { FIELD }, if frac > 0.85 { WARN_BORDER } else { LINE_SUBTLE }).font_family(MONO_FONT)))
        .child(div().w_full().h(px(5.)).rounded_full().bg(rgb(TRACK)).overflow_hidden().child(div().h_full().w(relative(frac)).rounded_full().bg(rgb(if frac > 0.85 { WARN } else { accent() }))))
        .children(bound_section).child(caps_label("MACRO STEPS")).child(steps_list).child(div().flex_1())
        .child(div().flex().gap_2().w_full()
            .child(button("hmk-m-pop", "Undo", !app.libhmk_macro_draft.is_empty()).flex_1().justify_center().on_click(cx.listener(|t, _, _, cx| { t.libhmk_macro_draft.pop(); cx.notify(); })))
            .child(button("hmk-m-clr", "Clear", !app.libhmk_macro_draft.is_empty()).flex_1().justify_center().on_click(cx.listener(|t, _, _, cx| { t.libhmk_macro_draft.clear(); cx.notify(); }))))
        .child(
            primary("hmk-m-save", &match target_key { Some(k) => format!("Bind to {}", key_label(k)), None => "Select 1 key above".into() }, can_save)
                .flex().justify_center().w_full().py(px(8.)).text_size(px(12.))
                .on_click(cx.listener(move |this, _, _, cx| if can_save && !this.busy() && !this.calibrating() && let Some(k) = target_key { this.libhmk_bind_macro_draft(layer, k, cx); })),
        )
}

fn remap_macros_right(app: &Leiifa, cx: &mut Cx) -> Div {
    let (mode, delay) = (app.libhmk_macro_mode, app.libhmk_macro_delay);
    let mode_bar = div().flex().gap_1().p(px(3.)).rounded_md().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE)).children(
        [(2u8, "Tap"), (1, "Down"), (3, "Up")].map(|(m, lbl)| {
            let on = mode == m;
            div().id(("hmk-mmode", m as usize)).px_3().py(px(4.)).rounded_sm().cursor_pointer().bg(rgb(if on { accent() } else { FIELD }))
                .text_size(px(12.)).font_weight(if on { FontWeight::BOLD } else { FontWeight::NORMAL }).text_color(rgb(if on { on_accent() } else { MUTED })).child(lbl)
                .on_click(cx.listener(move |this, _, _, cx| { this.libhmk_macro_mode = m; cx.notify(); }))
        }),
    );
    let delay_bar = div().flex().gap_1().p(px(3.)).rounded_md().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE)).children(
        [10u16, 20, 50, 100].map(|ms| {
            let on = delay == ms;
            div().id(("hmk-mdel", ms as usize)).px_2().py(px(4.)).rounded_sm().cursor_pointer().bg(rgb(if on { accent() } else { FIELD }))
                .font_family(MONO_FONT).text_size(px(12.)).font_weight(if on { FontWeight::BOLD } else { FontWeight::NORMAL }).text_color(rgb(if on { on_accent() } else { MUTED })).child(format!("{ms} ms"))
                .on_click(cx.listener(move |this, _, _, cx| { this.libhmk_macro_delay = ms; cx.notify(); }))
        }),
    );

    let mut groups_el = div().id("hmk-m-keys").flex().flex_col().gap_2().w_full().max_h(px(290.)).overflow_y_scroll().pr_1();
    for (gi, &(gname, items)) in KEYCODE_GROUPS.iter().take(4).enumerate() {
        let max_len = items.iter().map(|(_, n)| n.len()).max().unwrap_or(1);
        let cols = if max_len <= 2 { 10 } else if max_len <= 5 { 8 } else { 6 };
        let mut rows = div().flex().flex_col().gap(px(5.)).w_full();
        for (ri, chunk) in items.chunks(cols).enumerate() {
            let mut row = div().flex().gap(px(5.)).w_full();
            for (ci, &(code, name)) in chunk.iter().enumerate() {
                row = row.child(
                    div().id(("hmk-mk", gi * 128 + ri * 16 + ci)).flex_1().min_w_0().h(px(30.)).px_1().rounded_md().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE))
                        .flex().items_center().justify_center().cursor_pointer().hover(|s| s.border_color(rgb(accent())).bg(rgb(PANEL_HI)))
                        .text_size(px(11.5)).text_color(rgb(TEXT)).whitespace_nowrap().overflow_hidden().child(key_button_content(code, name))
                        .on_click(cx.listener(move |this, _, _, cx| { this.libhmk_macro_draft.push((code, mode, delay)); cx.notify(); })),
                );
            }
            for _ in chunk.len()..cols { row = row.child(div().flex_1().min_w_0()); }
            rows = rows.child(row);
        }
        groups_el = groups_el.child(div().flex().flex_col().gap(px(4.)).w_full()
            .child(div().flex().items_center().gap_2().child(category_icon_badge(gi)).child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(BODY)).child(gname)))
            .child(rows));
    }
    hmk_card().flex_1().min_w_0().min_h(px(340.)).gap_2()
        .child(div().flex().flex_wrap().items_center().justify_between().gap_2().child(hmk_title("Add Steps", true)).child(div().flex().items_center().gap_2().child(mode_bar).child(delay_bar)))
        .child(groups_el)
}

// ---------------------------------------------------------------- Advanced Keys

fn key_readout_slot(label: &'static str, key: Option<u8>) -> Div {
    div().flex_1().min_w_0().flex().flex_col().gap(px(2.)).px_3().py_2().rounded_lg().bg(rgb(FIELD)).border_1().border_color(rgb(if key.is_some() { accent() } else { LINE_SUBTLE }))
        .child(caps_label(label))
        .child(div().text_size(px(14.)).font_weight(FontWeight::BOLD).text_color(rgb(if key.is_some() { accent() } else { BODY })).child(key.map_or_else(|| "Select key above".into(), |k| key_label(k).to_string())))
}

fn fixed_choice_grid(prefix: &'static str, choices: &[(u8, &'static str)], cols: usize, selected_code: u8, on_pick: impl Fn(&mut Leiifa, u8, &mut Cx) + 'static + Copy, cx: &mut Cx) -> Div {
    let mut grid = div().flex().flex_col().gap(px(5.)).w_full();
    for (ri, chunk) in choices.chunks(cols).enumerate() {
        let mut row = div().flex().gap(px(5.)).w_full();
        for (ci, &(c, n)) in chunk.iter().enumerate() {
            let active = selected_code == c;
            row = row.child(
                div().id((prefix, ri * cols + ci)).flex_1().min_w_0().h(px(30.)).rounded_md().cursor_pointer().flex().items_center().justify_center()
                    .bg(rgb(if active { accent() } else { FIELD })).border_1().border_color(rgb(if active { accent() } else { LINE_SUBTLE }))
                    .text_size(px(12.)).font_weight(if active { FontWeight::BOLD } else { FontWeight::NORMAL }).text_color(rgb(if active { on_accent() } else { BODY }))
                    .whitespace_nowrap().overflow_hidden().child(n)
                    .on_click(cx.listener(move |this, _, _, cx| on_pick(this, c, cx))),
            );
        }
        for _ in chunk.len()..cols { row = row.child(div().flex_1().min_w_0()); }
        grid = grid.child(row);
    }
    grid
}

fn adv_type_icon_badge(svg_path: &'static str) -> Div {
    div().size(px(38.)).flex_none().rounded_lg().bg(rgb(PANEL_HI)).border_1().border_color(rgb(LINE)).flex().items_center().justify_center().child(icon(svg_path).size(px(26.)).text_color(rgb(TEXT)))
}

fn adv_save_btn(id: &'static str, label: String, ready: bool, on_save: impl Fn(&mut Leiifa, &mut Cx) + 'static, cx: &mut Cx) -> Stateful<Div> {
    primary(id, &label, ready).flex().justify_center().w_full().on_click(cx.listener(move |this, _, _, cx| {
        if ready && !this.busy() && !this.calibrating() { on_save(this, cx); }
    }))
}

pub fn advanced_page(app: &Leiifa, cx: &mut Cx) -> Div {
    let Some(st) = &app.libhmk else { return loading_card("Advanced keys", app, cx) };
    let (locked, prof, layer, sel, aks) = (app.busy() || app.calibrating(), st.profile, app.libhmk_layer.min(3), app.selected_libhmk_keys(), st.advanced_keys);

    let left_card = if !app.libhmk_adv_editing {
        let types = [
            ("hmk-adv-rs", glyph::AK_RS, "Rappy Snappy", "Monitors 2 keys and activates whichever key is pressed further down.", 0u8),
            ("hmk-adv-socd", glyph::AK_SOCD, "Snappy Tappy", "Resolves 2 opposing keys based on your chosen priority.", 1),
            ("hmk-adv-dks", glyph::AK_DKS, "Dynamic Keystroke", "Assigns up to 4 actions to one key based on press depth.", 2),
            ("hmk-adv-mt", glyph::AK_MT, "Mod Tap", "Hold the key for the first action, or tap it for the second.", 3),
            ("hmk-adv-tgl", glyph::AK_TGL, "Toggle Key", "Toggles an action on and off with each tap.", 4),
        ];
        let tiles: Vec<_> = types.into_iter().map(|(id, svg_path, title, desc, kind)| {
            fx::hover_bg(
                div().id(id).flex().items_center().gap_3().w_full().px_3().py(px(8.)).rounded_lg().border_1().border_color(rgb(LINE_SUBTLE)).cursor_pointer().hover(|s| s.border_color(rgb(accent())))
                    .child(adv_type_icon_badge(svg_path))
                    .child(div().flex().flex_col().gap(px(2.)).flex_1().min_w_0()
                        .child(div().text_size(px(14.)).font_weight(FontWeight::BOLD).text_color(rgb(TEXT)).child(title))
                        .child(div().text_size(px(12.)).line_height(px(16.)).text_color(rgb(MUTED)).child(desc)))
                    .on_click(cx.listener(move |this, _, _, cx| { this.libhmk_adv_kind = kind; this.libhmk_adv_edit_slot = None; this.libhmk_adv_editing = true; cx.notify(); })),
                format!("hmk-adv-t-{kind}"), Some(PANEL_HI), PANEL_HOVER, true,
            )
        }).collect();
        hmk_card().flex_1().min_w_0().min_h(px(340.)).gap_2()
            .child(hmk_title("Add advanced key", true).child(help(app, cx, Topic::Advanced, 0)))
            .child(hmk_body("Select an advanced key type below, or click any active binding on the right to edit it.", true))
            .child(div().flex().flex_col().gap(px(6.)).pt_1().w_full().children(tiles))
    } else {
        let ed_title = match app.libhmk_adv_kind { 0 => "Rappy Snappy", 1 => "Snappy Tappy", 2 => "Dynamic Keystroke", 3 => "Mod Tap", _ => "Toggle Key" };
        let mut editor = div().flex().flex_col().gap_3().w_full();
        match app.libhmk_adv_kind {
            0 => {
                let (ready, k1, k2) = (!locked && sel.len() == 2, sel.first().copied(), sel.get(1).copied());
                let lbl = match (k1, k2) { (Some(a), Some(b)) => format!("Save: {} + {}", key_label(a), key_label(b)), _ => "Select 2 keys above".into() };
                editor = editor.child(body_text("Select 2 keys on the keyboard above.", true))
                    .child(div().flex().gap_3().w_full().child(key_readout_slot("KEY 1", k1)).child(key_readout_slot("KEY 2", k2)))
                    .child(adv_save_btn("hmk-add-rs", lbl, ready, move |this, cx| if let (Some(a), Some(b)) = (k1, k2) {
                        let ak = AdvancedKey { layer, key: a, data: AdvancedKeyData::NullBind { secondary_key: b, behavior: 4, bottom_out_point: 0 } };
                        if this.libhmk_save_advanced_key_clean(ak, cx) { this.libhmk_adv_editing = false; }
                    }, cx));
            }
            1 => {
                let ready = !locked && sel.len() == 2;
                let (k1, k2) = if app.libhmk_socd_swap && sel.len() == 2 { (sel.get(1).copied(), sel.first().copied()) } else { (sel.first().copied(), sel.get(1).copied()) };
                let mode = app.libhmk_socd_mode.min(4);
                let lbl = match (k1, k2) { (Some(a), Some(b)) => format!("Save: {} + {}", key_label(a), key_label(b)), _ => "Select 2 keys above".into() };
                let mode_row = div().flex().gap(px(5.)).w_full().children([(0u8, "Last input"), (1, "Key 1 wins"), (2, "Key 2 wins"), (3, "Neutral"), (4, "Depth")].map(|(m, ml)| {
                    let on = mode == m;
                    div().id(("hmk-socd-m", m as usize)).flex_1().h(px(30.)).rounded_md().cursor_pointer().flex().items_center().justify_center()
                        .bg(rgb(if on { accent() } else { FIELD })).border_1().border_color(rgb(if on { accent() } else { LINE }))
                        .text_size(px(12.)).font_weight(if on { FontWeight::BOLD } else { FontWeight::MEDIUM }).text_color(rgb(if on { on_accent() } else { BODY })).whitespace_nowrap().child(ml)
                        .on_click(cx.listener(move |this, _, _, cx| { this.libhmk_socd_mode = m; cx.notify(); }))
                }));
                editor = editor
                    .child(div().flex().items_center().gap_2().w_full().child(key_readout_slot("KEY 1", k1))
                        .child(button("hmk-socd-swap", "Swap", sel.len() == 2).px_2().on_click(cx.listener(|this, _, _, cx| if this.selected_libhmk_keys().len() == 2 { this.libhmk_socd_swap = !this.libhmk_socd_swap; cx.notify(); })))
                        .child(key_readout_slot("KEY 2", k2)))
                    .child(caps_label("PRIORITY MODE")).child(mode_row)
                    .when(mode == 0 || mode == 1 || mode == 2, |d| {
                        d.child(info_box("Valve CS2 official servers auto-kick Last-Input / Priority SOCD. Enable Tournament Safe Mode in Quick Settings before queuing CS2."))
                    })
                    .child(adv_save_btn("hmk-add-socd", lbl, ready, move |this, cx| if let (Some(a), Some(b)) = (k1, k2) {
                        let ak = AdvancedKey { layer, key: a, data: AdvancedKeyData::NullBind { secondary_key: b, behavior: mode, bottom_out_point: 0 } };
                        if this.libhmk_save_advanced_key_clean(ak, cx) { this.libhmk_adv_editing = false; this.libhmk_socd_swap = false; }
                    }, cx));
            }
            2 => {
                let (ready, k1, kc_l, kc_d, bot) = (!locked && sel.len() == 1, sel.first().copied(), app.libhmk_dks_kc_light, app.libhmk_dks_kc_deep, app.libhmk_dks_bottom_mm);
                let choices = [(0x18u8, "W"), (0x7C, "L-Shift"), (0x7B, "L-Ctrl"), (0x2A, "Space"), (0x06, "E"), (0x07, "F"), (0x13, "R"), (0x27, "Esc")];
                let lbl = k1.map_or_else(|| "Select 1 key above".into(), |k| format!("Save on {}", key_label(k)));
                editor = editor.child(key_readout_slot("TRIGGER KEY", k1))
                    .child(div().flex().items_center().justify_between().child(caps_label("LIGHT PRESS")).child(chip(kc_name(kc_l))))
                    .child(fixed_choice_grid("hmk-dks-a", &choices, 4, kc_l, |t, c, cx| { t.libhmk_dks_kc_light = c; cx.notify(); }, cx))
                    .child(div().flex().items_center().justify_between().child(caps_label("BOTTOM OUT")).child(chip(kc_name(kc_d))))
                    .child(fixed_choice_grid("hmk-dks-b", &choices, 4, kc_d, |t, c, cx| { t.libhmk_dks_kc_deep = c; cx.notify(); }, cx))
                    .child(div().flex().items_center().gap_3().w_full().child(div().flex_none().text_size(px(13.)).text_color(rgb(BODY)).child("Bottom-out depth"))
                        .child(libhmk_slider(app, LibhmkField::DksBottomOut, false, 160.0, true, cx)).child(libhmk_number_box(app, LibhmkField::DksBottomOut, true, cx)))
                    .child(adv_save_btn("hmk-add-dks", lbl, ready, move |this, cx| if let Some(k) = k1 {
                        let ak = AdvancedKey { layer, key: k, data: AdvancedKeyData::Dks { keycodes: [kc_l, kc_d, 0, 0], bitmap: [0b10_00_00_01, 0b10_10_01_00, 0, 0], bottom_out_point: mm_to_dist_for(bot, this.libhmk_key_travel(k as usize)) } };
                        if this.libhmk_save_advanced_key_clean(ak, cx) { this.libhmk_adv_editing = false; }
                    }, cx));
            }
            3 => {
                let (ready, k1, tap_kc, hold_kc, term, hold_other) = (!locked && sel.len() == 1, sel.first().copied(), app.libhmk_tap_kc, app.libhmk_hold_kc, app.libhmk_tap_term, app.libhmk_hold_other);
                let choices = [(0x27u8, "Esc"), (0x7B, "L-Ctrl"), (0x7C, "L-Shift"), (0x7D, "L-Alt"), (0xC1, "Fn L1"), (0xC2, "Fn L2"), (0x2A, "Space"), (0x28, "Bksp")];
                let lbl = k1.map_or_else(|| "Select 1 key above".into(), |k| format!("Save on {}", key_label(k)));
                editor = editor.child(key_readout_slot("TRIGGER KEY", k1))
                    .child(div().flex().items_center().justify_between().child(caps_label("TAP ACTION")).child(chip(kc_name(tap_kc))))
                    .child(fixed_choice_grid("hmk-th-t", &choices, 4, tap_kc, |t, c, cx| { t.libhmk_tap_kc = c; cx.notify(); }, cx))
                    .child(div().flex().items_center().justify_between().child(caps_label("HOLD ACTION")).child(chip(kc_name(hold_kc))))
                    .child(fixed_choice_grid("hmk-th-h", &choices, 4, hold_kc, |t, c, cx| { t.libhmk_hold_kc = c; cx.notify(); }, cx))
                    .child(div().flex().items_center().gap_3().w_full().child(div().flex_none().text_size(px(13.)).text_color(rgb(BODY)).child("Hold time"))
                        .child(libhmk_slider(app, LibhmkField::TapTerm, false, 160.0, true, cx)).child(libhmk_number_box(app, LibhmkField::TapTerm, true, cx)))
                    .child(ind_toggle_row("hmk-th-other", "Hold on other key press", hold_other, true, false, |t, cx| { t.libhmk_hold_other = !t.libhmk_hold_other; cx.notify(); }, cx))
                    .child(adv_save_btn("hmk-add-th", lbl, ready, move |this, cx| if let Some(k) = k1 {
                        let ak = AdvancedKey { layer, key: k, data: AdvancedKeyData::TapHold { tap_keycode: tap_kc, hold_keycode: hold_kc, tapping_term: term, hold_on_other_key_press: hold_other } };
                        if this.libhmk_save_advanced_key_clean(ak, cx) { this.libhmk_adv_editing = false; }
                    }, cx));
            }
            _ => {
                let (ready, k1, tog_kc) = (!locked && sel.len() == 1, sel.first().copied(), app.libhmk_tgl_kc);
                let choices = [(0x7Cu8, "L-Shift"), (0x7B, "L-Ctrl"), (0x18, "W"), (0x04, "C"), (0x2A, "Space"), (0x06, "E")];
                let lbl = k1.map_or_else(|| "Select 1 key above".into(), |k| format!("Save on {}", key_label(k)));
                editor = editor.child(key_readout_slot("TRIGGER KEY", k1))
                    .child(div().flex().items_center().justify_between().child(caps_label("KEY TO LATCH")).child(chip(kc_name(tog_kc))))
                    .child(fixed_choice_grid("hmk-tg-k", &choices, 6, tog_kc, |t, c, cx| { t.libhmk_tgl_kc = c; cx.notify(); }, cx))
                    .child(adv_save_btn("hmk-add-tg", lbl, ready, move |this, cx| if let Some(k) = k1 {
                        let ak = AdvancedKey { layer, key: k, data: AdvancedKeyData::Toggle { keycode: tog_kc, tapping_term: 200 } };
                        if this.libhmk_save_advanced_key_clean(ak, cx) { this.libhmk_adv_editing = false; }
                    }, cx));
            }
        }
        hmk_card().flex_1().min_w_0().min_h(px(340.)).gap_3()
            .child(div().flex().items_center().gap_3().w_full().pb_2().border_b_1().border_color(rgb(LINE_SUBTLE))
                .child(div().id("hmk-adv-back").size(px(30.)).rounded_md().bg(rgb(PANEL_HI)).border_1().border_color(rgb(LINE_SUBTLE))
                    .flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(rgb(PANEL_HOVER)).border_color(rgb(LINE)))
                    .child(icon(glyph::ARROW_BACK).size(px(16.)).text_color(rgb(TEXT)))
                    .on_click(cx.listener(|this, _, _, cx| { this.libhmk_adv_editing = false; this.libhmk_adv_edit_slot = None; cx.notify(); })))
                .child(card_title(ed_title, false, true).child(help(app, cx, Topic::Advanced, 0)))
                .when(app.libhmk_adv_edit_slot.is_some(), |d| d.child(status_pill("EDITING", accent(), PANEL_HI, LINE))))
            .child(editor)
    };

    let active_entries: Vec<(usize, AdvancedKey)> = aks.iter().copied().enumerate().filter(|(_, a)| a.kind_id() != 0).collect();
    let mut list_scroll = div().id("hmk-ak-list").flex().flex_col().gap_2().w_full().max_h(px(330.)).overflow_y_scroll().pr_1();
    if active_entries.is_empty() {
        list_scroll = list_scroll.child(hmk_body("No advanced keys configured yet. Pick one from the list to add it.", false));
    } else {
        for &(slot_idx, ak) in &active_entries {
            let layer_tag = match ak.layer { 0 => "Main", 1 => "Fn 1", 2 => "Fn 2", _ => "Fn 3" };
            let (svg_path, desc) = match ak.data {
                AdvancedKeyData::NullBind { secondary_key, behavior, .. } => {
                    let bname = NULL_BIND_BEHAVIORS.iter().find(|&&(b, _, _)| b == behavior).map(|&(_, n, _)| n).unwrap_or("SOCD");
                    (if behavior == 4 { glyph::AK_RS } else { glyph::AK_SOCD }, format!("{} + {} · {bname} · {layer_tag}", key_label(ak.key), key_label(secondary_key)))
                }
                AdvancedKeyData::Dks { keycodes, bottom_out_point, .. } => (glyph::AK_DKS, format!("{} to {} / {} · {:.2} mm · {layer_tag}", key_label(ak.key), kc_name(keycodes[0]), kc_name(keycodes[1]), display_mm_for(bottom_out_point, app.libhmk_key_travel(ak.key as usize)))),
                AdvancedKeyData::TapHold { tap_keycode, hold_keycode, tapping_term, .. } => (glyph::AK_MT, format!("{} to {} / {} · {tapping_term} ms · {layer_tag}", key_label(ak.key), kc_name(tap_keycode), kc_name(hold_keycode))),
                AdvancedKeyData::Toggle { keycode, .. } => (glyph::AK_TGL, format!("{} to {} · {layer_tag}", key_label(ak.key), kc_name(keycode))),
                AdvancedKeyData::Macro { head } => (glyph::ADVANCED, format!("{} to Macro #{head} · {layer_tag}", key_label(ak.key))),
                AdvancedKeyData::None => (glyph::ADVANCED, String::new()),
            };
            let is_ed = app.libhmk_adv_editing && app.libhmk_adv_edit_slot == Some(slot_idx);
            list_scroll = list_scroll.child(
                div().id(("hmk-ak-row", slot_idx)).flex().items_center().gap_3().w_full().px_3().py_2().rounded_lg()
                    .bg(rgb(if is_ed { PANEL_HI } else { FIELD })).border_1().border_color(rgb(if is_ed { accent() } else { LINE_SUBTLE })).cursor_pointer().hover(|s| s.border_color(rgb(accent())))
                    .child(adv_type_icon_badge(svg_path))
                    .child(div().flex().flex_col().flex_1().min_w_0().child(div().text_size(px(13.)).font_weight(FontWeight::BOLD).text_color(rgb(TEXT)).child(ak.kind_name())).child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(desc)))
                    .child(div().id(("hmk-ak-del", slot_idx)).flex_none().size(px(28.)).rounded_md().bg(rgb(PANEL_HI)).border_1().border_color(rgb(LINE_SUBTLE))
                        .flex().items_center().justify_center().when(!locked, |d| d.cursor_pointer().hover(|s| s.bg(rgb(BAD_BG)).border_color(rgb(BAD_BORDER))))
                        .child(icon(glyph::TRASH).size(px(14.)).text_color(rgb(if !locked { MUTED } else { FAINT })))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| if !this.busy() && !this.calibrating() {
                            if this.libhmk_adv_edit_slot == Some(slot_idx) { this.libhmk_adv_edit_slot = None; this.libhmk_adv_editing = false; }
                            if matches!(ak.data, AdvancedKeyData::Macro { .. }) { this.libhmk_delete_macro_slot(slot_idx as u8, cx); }
                            else { this.libhmk_set_advanced_key(prof, slot_idx as u8, AdvancedKey::default(), cx); }
                        })))
                    .on_click(cx.listener(move |this, _, _, cx| this.libhmk_load_advanced_for_edit(slot_idx, ak, cx))),
            );
        }
    }
    let right_card = hmk_card().flex_none().flex_basis(px(376.)).w(px(376.)).min_h(px(340.)).gap_2()
        .child(div().flex().items_center().justify_between().gap_2().child(hmk_title("Active advanced keys", true)).child(status_pill(format!("{} / 32", active_entries.len()), MUTED, FIELD, LINE_SUBTLE).font_family(MONO_FONT)))
        .when(st.perf_config.is_some_and(|p| p.tournament_safe), |d| {
            d.child(info_box("Tournament Safe Mode is ON — SOCD Null-Bind, Macros & multi-action DKS are bypassed in hardware for 1:1 esports compliance."))
        })
        .child(list_scroll);
    div().flex().items_start().gap_3().w_full().child(left_card).child(right_card)
}

// ---------------------------------------------------------------- Switch & Calibration

pub fn switch_calibration_page(app: &Leiifa, cx: &mut Cx) -> Div {
    let Some(st) = &app.libhmk else { return loading_card("Switch selector", app, cx) };
    let (busy, has_sel, sel_n, targets_led) = (app.busy(), app.libhmk_has_selection(), app.selected.len(), app.libhmk_target_keys());
    let flagged = app.libhmk_flagged_keys();
    let (flagged_n, key_cal) = (flagged.len(), st.key_cal.as_ref());
    let saved_n = key_cal.map(|c| c.iter().filter(|k| k.is_saved()).count());
    let unsaved_exp_n = key_cal.map_or(0, |c| c.iter().filter(|k| k.is_unsaved_expansion()).count());

    let info_card = if let Some((targets, pressed)) = &app.libhmk_cal {
        let (mut live_rows, mut deepest_mm, mut deepest_sw) = (Vec::new(), 0.0f32, madctl::features::performance::MODEL_SWITCH_TYPE);
        if app.live.is_some() {
            for (li, pk) in LAYOUT.iter().enumerate() {
                let m = proto::key_index(pk.row as usize, pk.col as usize);
                if targets.contains(&m) {
                    let travel = app.libhmk_key_travel(li);
                    let d = app.libhmk_live_mm(li, m);
                    if d > deepest_mm { deepest_mm = d; deepest_sw = app.libhmk_key_switch_type(li); }
                    if d > 0.05 { live_rows.push((li, d, travel, pressed.contains(&m))); }
                }
            }
        }
        live_rows.sort_by(|a, b| b.1.total_cmp(&a.1));
        live_rows.truncate(4);
        if live_rows.is_empty() {
            for (li, pk) in LAYOUT.iter().enumerate() {
                let m = proto::key_index(pk.row as usize, pk.col as usize);
                if targets.contains(&m) {
                    if live_rows.is_empty() { deepest_sw = app.libhmk_key_switch_type(li); }
                    live_rows.push((li, app.libhmk_live_mm(li, m), app.libhmk_key_travel(li), pressed.contains(&m)));
                    if live_rows.len() >= 3 { break; }
                }
            }
        }
        let bars = div().flex().flex_col().gap_2().flex_1().min_w_0().children(
            live_rows.into_iter().map(|(li, d, travel, ok)| live_travel_row(li, d, travel, 0.70, ok, OK, Some(("OK", 42.0)), 64.0)),
        );
        hmk_card().flex_1().min_w_0().min_h(px(190.)).gap_2().child(hmk_title("Live monitor", true))
            .child(div().flex().items_center().gap_4().pt_1().child(app.art.picture(deepest_sw, 80.0, deepest_mm)).child(bars))
    } else {
        let shared_type = targets_led.first().map(|&k| app.libhmk_key_switch_type(k)).filter(|&f| targets_led.iter().all(|&k| app.libhmk_key_switch_type(k) == f));
        let scope = if !has_sel { "No keys selected".into() } else if sel_n >= NUM_KEYS { "All 61 keys".into() } else if sel_n == 1 { "1 key".into() } else { format!("{sel_n} keys") };
        let sw_en = has_sel && !busy;
        let tiles = [(4u8, "Factory", "3.5 mm"), (3, "Raptor HE V2", "3.4 mm"), (5, "4 mm", "4.0 mm")].map(|(sw_id, name, travel_lbl)| {
            let active = has_sel && shared_type == Some(sw_id);
            div().id(("hmk-sw-opt", sw_id as usize)).flex_1().min_w(px(120.)).flex().items_center().gap_3().p_3().rounded_lg()
                .bg(rgb(if active { PANEL_HI } else { FIELD })).border_1().border_color(rgb(if active { accent() } else { LINE_SUBTLE }))
                .when(!sw_en, |d| d.opacity(0.45)).when(sw_en, |d| d.cursor_pointer().hover(|s| s.bg(rgb(PANEL_HOVER))))
                .child(app.art.picture(sw_id, 42.0, 0.0))
                .child(div().flex().flex_col().gap(px(2.)).min_w_0()
                    .child(div().text_size(px(13.5)).font_weight(FontWeight::BOLD).text_color(rgb(if active { accent() } else { TEXT })).whitespace_nowrap().child(name))
                    .child(div().font_family(MONO_FONT).text_size(px(12.)).text_color(rgb(MUTED)).child(travel_lbl)))
                .on_click(cx.listener(move |this, _, _, cx| if this.libhmk_has_selection() && !this.busy() { this.libhmk_set_switch_type(sw_id, cx); }))
        });
        let dot = |col: u32, lbl: &'static str| div().flex().items_center().gap(px(6.)).font_family(MONO_FONT).text_size(px(11.5)).text_color(rgb(MUTED)).child(div().size(px(8.)).rounded_full().bg(rgb(col))).child(lbl);
        hmk_card().flex_1().min_w_0().min_h(px(190.)).gap_3()
            .child(div().flex().items_center().justify_between().gap_2().child(hmk_title("Switch travel", has_sel).child(help(app, cx, Topic::PickSwitch, 0))).child(scope_badge(scope, has_sel)))
            .child(div().flex().gap_2().w_full().children(tiles))
            .child(div().flex().items_center().gap_4().pt_2().border_t_1().border_color(rgb(LINE_SUBTLE)).child(dot(0x4fbf9a, "3.4 mm")).child(dot(0xe0a040, "4.0 mm")).child(dot(WARN, "Needs calibration")))
    };

    let cal_card = if let Some((targets, pressed)) = &app.libhmk_cal {
        let (total, done) = (targets.len(), pressed.len().min(targets.len()));
        let all_done = done >= total;
        let armed = !all_done && app.libhmk_confirm_action.as_deref() == Some("hmk-cal-finish-inc");
        let lbl = if armed { format!("Save anyway? {done}/{total}") } else { "Finish and save".into() };
        hmk_card().flex_none().flex_basis(px(400.)).w(px(400.)).min_h(px(190.)).gap_3()
            .child(hmk_title("Calibration", true).child(help(app, cx, Topic::CustomCalibration, 0)))
            .child(div().font_family(MONO_FONT).text_size(px(22.)).font_weight(FontWeight::BOLD).text_color(rgb(if all_done { OK } else { accent() }))
                .child(if all_done { format!("All {total} {} ready", if total == 1 { "key" } else { "keys" }) } else { format!("{done} / {total} {}", if total == 1 { "key" } else { "keys" }) }))
            .child(hmk_body("Press each highlighted key all the way down. Keyboard typing is paused during calibration, so use your mouse to finish.", true))
            .child(div().flex().items_center().gap_2().pt_1()
                .child(primary("hmk-sw-finish", &lbl, !busy).flex_1().flex().justify_center().when(armed, |d| d.bg(rgb(WARN)).text_color(rgb(0x1a1a1a)))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| if !this.busy() {
                        if !all_done && this.libhmk_confirm_action.as_deref() != Some("hmk-cal-finish-inc") {
                            this.libhmk_confirm_action = Some("hmk-cal-finish-inc".into());
                            this.toast(false, format!("Only {done} of {total} keys pressed"), vec!["Press the remaining highlighted keys first, or click Save anyway to save now.".into()], cx);
                        } else { this.libhmk_finish_calibration(cx); }
                    })))
                .child(button("hmk-sw-cancel", "Cancel", !busy).on_click(cx.listener(|this, _, _, cx| this.libhmk_cancel_calibration(cx)))))
    } else {
        let (is_warn, status_text) = if flagged_n > 0 {
            let tail = if unsaved_exp_n > 0 { format!(", {unsaved_exp_n} unsaved swap") } else { String::new() };
            (true, format!("{flagged_n} {} need calibration{tail}", if flagged_n == 1 { "key" } else { "keys" }))
        } else if let Some(n) = saved_n {
            (n < NUM_KEYS, format!("{n} / {NUM_KEYS} calibrated"))
        } else { (false, "Ready".into()) };
        let use_flagged = (sel_n == 0 || sel_n >= NUM_KEYS) && flagged_n > 0 && flagged_n < NUM_KEYS;
        let btn_lbl = if sel_n > 0 && sel_n < NUM_KEYS { format!("Calibrate {sel_n} {}", if sel_n == 1 { "key" } else { "keys" }) }
            else if use_flagged { format!("Calibrate {flagged_n} flagged") } else { "Calibrate all keys".into() };
        let hint = if sel_n > 0 && sel_n < NUM_KEYS { "Resets rest and bottom-out for selected keys." } else { "Swapped or moved a switch? Select it and calibrate." };
        let flagged_targets = flagged;
        hmk_card().flex_none().flex_basis(px(400.)).w(px(400.)).min_h(px(190.)).gap_3()
            .child(hmk_title("Calibration", true).child(help(app, cx, Topic::CustomCalibration, 0)))
            .child(div().flex().items_center().child(if is_warn { status_pill(status_text, WARN, WARN_BG, WARN_BORDER) } else { status_pill(status_text, OK, OK_BG, OK_BORDER) }))
            .child(small_text(hint)).child(div().flex_1())
            .child(div().flex().items_center().gap_2().w_full()
                .child(primary("hmk-sw-start", &btn_lbl, !busy).flex_1().flex().justify_center().on_click(cx.listener(move |this, _, _, cx| if !this.busy() {
                    if use_flagged { this.libhmk_start_calibration_for(flagged_targets.clone(), cx); } else { this.libhmk_start_calibration(cx); }
                })))
                .when(use_flagged, |d| d.child(button("hmk-sw-all", "All 61", !busy).on_click(cx.listener(|this, _, _, cx| if !this.busy() { this.libhmk_start_calibration_for(crate::all_keys(), cx); })))))
    };

    div().flex().items_start().gap_3().w_full().child(info_card).child(cal_card)
}

// ---------------------------------------------------------------- Keyboard Badges

pub fn keyboard_key_badge(app: &Leiifa, led_idx: usize) -> Option<String> {
    if led_idx >= NUM_KEYS { return None; }
    if app.page == Page::Switch { return Some(format!("{:.1}", app.libhmk_key_travel(led_idx))); }
    let st = app.libhmk.as_ref()?;
    let travel = app.libhmk_key_travel(led_idx);
    match app.page {
        Page::Actuation => Some(format!("{:.2}", st.key_actuation_mm(led_idx, travel))),
        Page::Rapid => st.key_rt_down_mm(led_idx, travel).map(|down| {
            if st.key_rt_is_split(led_idx)
                && let Some(up) = st.key_rt_up_mm(led_idx, travel)
            {
                format!("{down:.2}/{up:.2}")
            } else {
                format!("{down:.2}")
            }
        }),
        Page::Remap => match app.libhmk_remap_subtab {
            1 => { let b = st.gamepad_buttons[led_idx]; (b != 0).then(|| short_gamepad_badge(b).to_string()) }
            2 => {
                let (k, l) = (led_idx as u8, app.libhmk_layer.min(3));
                st.advanced_keys.iter().any(|a| a.layer == l && a.key == k && matches!(a.data, AdvancedKeyData::Macro { .. })).then(|| "MAC".into())
            }
            _ => Some(kc_name(st.keymaps[(app.libhmk_layer as usize).min(NUM_LAYERS - 1)][led_idx]).to_string()),
        },
        Page::Advanced => {
            let (k, l) = (led_idx as u8, app.libhmk_layer.min(3));
            st.advanced_keys.iter().find_map(|a| {
                if a.kind_id() == 0 || a.layer != l { return None; }
                let hit = a.key == k || matches!(a.data, AdvancedKeyData::NullBind { secondary_key, .. } if secondary_key == k);
                hit.then(|| match a.data {
                    AdvancedKeyData::NullBind { behavior: 4, .. } => "RS",
                    AdvancedKeyData::NullBind { .. } => "SOCD",
                    AdvancedKeyData::Dks { .. } => "DKS",
                    AdvancedKeyData::TapHold { .. } => "MT",
                    AdvancedKeyData::Toggle { .. } => "TGL",
                    AdvancedKeyData::Macro { .. } => "MAC",
                    AdvancedKeyData::None => "",
                }.to_string())
            })
        }
        _ => None,
    }
}
