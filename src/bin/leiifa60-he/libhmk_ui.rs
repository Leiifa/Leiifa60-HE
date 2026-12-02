//! Custom `libhmk` (`373B:1123`) studio pages.
//! Stock HE 1.01 (`373B:1122`) pages stay untouched.

use crate::fx;
use crate::help::Topic;
use crate::pages::help;
use crate::theme::*;
use crate::widgets::*;
use crate::{ColorPart, Leiifa, LibhmkColorSlot, LibhmkDragPayload, LibhmkField, Page, Val, hsv_to_rgb};
use gpui::{
    AnyElement, ColorSpace, Context, Div, FontWeight, Hsla, Length, MouseButton, MouseDownEvent, Rgba, Stateful,
    canvas, div, linear_color_stop, linear_gradient, prelude::*, px, relative, rgb,
};
use madctl::features::keymap::LAYOUT;
use madctl::libhmk::{
    AdvancedKey, AdvancedKeyData, KEYCODE_GROUPS, MACRO_NODE_NONE, MacroNode, NULL_BIND_BEHAVIORS, NUM_KEYS,
    NUM_LAYERS, NUM_MACRO_NODES, NUM_PROFILES, RGB_BASE_MODES, RGB_BLEND_MODES, RGB_DIRS, RGB_MAX_LAYERS,
    RGB_PRESETS, RGB_SOFT_CAP, RgbColor, display_mm_for, dist_to_mm_for, gamepad_btn_name, kc_name, mm_to_dist_for,
};
use madctl::proto;

type Cx<'a> = Context<'a, Leiifa>;

fn key_label(idx: u8) -> &'static str {
    LAYOUT.get(idx as usize).map(|k| k.label).unwrap_or("?")
}

fn short_key_label(idx: u8) -> &'static str {
    LAYOUT.get(idx as usize).map(crate::keyboard::short_label).unwrap_or("?")
}

fn short_gamepad_badge(btn: u8) -> &'static str {
    match btn {
        0 => "",
        1 => "A",
        2 => "B",
        3 => "X",
        4 => "Y",
        5 => "D↑",
        6 => "D↓",
        7 => "D←",
        8 => "D→",
        9 => "Start",
        10 => "Back",
        11 => "Home",
        12 => "L3",
        13 => "R3",
        14 => "LB",
        15 => "RB",
        16 => "LS↑",
        17 => "LS↓",
        18 => "LS←",
        19 => "LS→",
        20 => "RS↑",
        21 => "RS↓",
        22 => "RS←",
        23 => "RS→",
        24 => "LT",
        25 => "RT",
        _ => gamepad_btn_name(btn),
    }
}

/// Free a linked list of `MacroNode`s starting at `head`, guarding against cycles.
pub fn free_macro_chain(nodes: &mut [MacroNode; NUM_MACRO_NODES], head: u8) {
    let mut cur = head as usize;
    for _ in 0..NUM_MACRO_NODES {
        if cur >= NUM_MACRO_NODES {
            break;
        }
        let next = nodes[cur].next as usize;
        nodes[cur] = MacroNode::default();
        if next == MACRO_NODE_NONE as usize {
            break;
        }
        cur = next;
    }
}

/// Read a linked list of `MacroNode`s starting at `head` into `(keycode, action, delay)` steps,
/// guarding against out-of-bounds indices or cycles.
pub fn read_macro_chain(nodes: &[MacroNode; NUM_MACRO_NODES], head: u8) -> Vec<(u8, u8, u16)> {
    let mut out = Vec::new();
    let mut visited = [false; NUM_MACRO_NODES];
    let mut cur = head as usize;
    while cur < NUM_MACRO_NODES && !visited[cur] {
        visited[cur] = true;
        let n = nodes[cur];
        if n.action != 0 {
            out.push((n.keycode, n.action, n.delay));
        }
        let next = n.next as usize;
        if next == MACRO_NODE_NONE as usize {
            break;
        }
        cur = next;
    }
    out
}

/// Default ANSI QWERTY keycode for a key on Layer 0 (used by right-click quick reset).
pub fn default_main_keycode(led_idx: usize) -> u8 {
    build_remap_preset(0).get(led_idx).copied().unwrap_or(0x00)
}

fn short_dir_label(d: u8) -> &'static str {
    match d {
        0 => "L → R",
        1 => "R → L",
        2 => "T → B",
        3 => "B → T",
        4 => "Radial",
        _ => "L → R",
    }
}

fn preset_label(pid: u8) -> &'static str {
    match pid {
        0 => "Leiifa Amber",
        1 => "Deep Teal RT",
        2 => "Spectrum Spark",
        3 => "Stealth Touch",
        4 => "Synthwave Ripple",
        5 => "Breathing Ember",
        6 => "Tachyon Esports",
        7 => "Lights Out",
        _ => "Custom",
    }
}

fn short_fx_name(t: u8) -> &'static str {
    match t {
        0 => "Off",
        1 => "Rainbow Wave",
        2 => "Dual Wave",
        3 => "Breathing",
        4 => "Reactive",
        5 => "Shockwave",
        6 => "RT Glow",
        _ => "Off",
    }
}

fn hmk_card() -> Div {
    card()
}

/// Natural-height card for vertical stacks inside a `flex_col` container.
/// Explicitly resets `flex_basis` to `Length::Auto` because GPUI 0.2.2's
/// `.flex_none()` leaves `card()`'s `flex_basis: 0%` (from `.flex_1()`)
/// intact, which collapses vertically stacked cards to padding height (~42px).
fn hmk_stacked_card() -> Div {
    card().flex_none().flex_basis(Length::Auto).w_full()
}

fn hmk_title(t: &str, enabled: bool) -> Div {
    card_title(t, false, enabled)
}

fn hmk_body(t: &str, enabled: bool) -> Div {
    body_text(t, enabled)
}

fn hex_hsla(hex: u32, a: f32) -> Hsla {
    Rgba {
        r: ((hex >> 16) & 0xff) as f32 / 255.0,
        g: ((hex >> 8) & 0xff) as f32 / 255.0,
        b: (hex & 0xff) as f32 / 255.0,
        a,
    }
    .into()
}

fn loading_card(title: &str, app: &Leiifa, cx: &mut Cx) -> Div {
    let busy = app.busy();
    let failed = app.libhmk_fetch_failed;
    hmk_stacked_card()
        .child(hmk_title(title, true))
        .child(hmk_body(
            if failed {
                "Could not read keyboard settings. Make sure no other app is locking its Raw HID interface, then click Retry."
            } else {
                "Reading keyboard settings…"
            },
            true,
        ))
        .child(
            div().flex().child(button("hmk-retry", if failed { "Retry" } else { "Refresh" }, !busy).on_click(cx.listener(|this, _, _, cx| {
                if !this.busy() {
                    this.libhmk_fetch_failed = false;
                    this.refresh_libhmk();
                    cx.notify();
                }
            }))),
        )
}

// ---------------------------------------------------------------- Shared Interactive Controls

pub fn libhmk_slider(
    app: &Leiifa,
    f: LibhmkField,
    vertical: bool,
    len: f32,
    enabled: bool,
    cx: &mut Cx,
) -> impl IntoElement {
    let (lo, hi, _) = app.libhmk_range(f);
    let val = app.libhmk_field_value(f);
    let fr = val.map(|v| ((v - lo) / (hi - lo).max(0.001)).clamp(0.0, 1.0)).unwrap_or(0.0);
    let store = app.libhmk_slider_bounds.clone();
    let thumb = slider_thumb(enabled).absolute();
    let track = div().absolute().rounded_full().bg(rgb(TRACK));
    let fill = div().absolute().rounded_full().bg(rgb(accent()));
    div()
        .id(("hmk-slider", f as usize))
        .relative()
        .map(|d| if vertical { d.flex_none().w(px(16.)).h(px(len)) } else { d.flex_1().min_w(px(60.)).h(px(16.)) })
        .when(!enabled, |d| d.opacity(0.45))
        .when(enabled, |d| d.cursor_pointer())
        .child(
            canvas(
                move |b, _, _| {
                    store.borrow_mut().insert(f, b);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .map(|d| {
            if vertical {
                let pos = fr * len;
                d.child(track.left(px(6.)).top_0().w(px(4.)).h(px(len)))
                    .when(enabled && val.is_some(), |d| d.child(fill.left(px(6.)).top_0().w(px(4.)).h(px(pos))))
                    .child(thumb.left_0().top(px((pos - 8.0).clamp(0.0, len - 16.0))))
            } else {
                d.child(track.top(px(6.)).left_0().right_0().h(px(4.)))
                    .when(enabled && val.is_some(), |d| d.child(fill.top(px(6.)).left_0().h(px(4.)).w(relative(fr))))
                    .child(thumb.top_0().left(relative(fr)).ml(px(-8.)))
            }
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                if enabled {
                    this.libhmk_start_slider(f, vertical, e.position);
                    cx.notify();
                }
            }),
        )
}

pub fn libhmk_number_box(app: &Leiifa, f: LibhmkField, enabled: bool, cx: &mut Cx) -> impl IntoElement {
    let editing = app.libhmk_num_editing.as_ref().filter(|(e, _)| *e == f).map(|(_, t)| t.clone());
    let text = match (&editing, app.libhmk_field_val(f)) {
        (Some(t), _) => format!("{t}|"),
        (None, Val::Same(v)) if f.is_int() => format!("{v:.0}"),
        (None, Val::Same(v)) => format!("{v:.2}"),
        (None, Val::Mixed(..)) => "mixed".into(),
        (None, Val::None) => "–".into(),
    };
    let arrow = |n: usize, g: &'static str, dir: f32| {
        div()
            .id(("hmk-step", f as usize * 2 + n))
            .w(px(22.))
            .h(px(16.))
            .flex()
            .items_center()
            .justify_center()
            .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(rgb(PANEL_HOVER))))
            .child(icon(g).size(px(12.)).text_color(rgb(if enabled { BODY } else { FAINT })))
            .on_click(cx.listener(move |this, _, _, cx| {
                if enabled {
                    this.libhmk_num_editing = None;
                    this.libhmk_step_field(f, dir, cx);
                    cx.notify();
                }
            }))
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .w(px(110.))
        .h(px(34.))
        .rounded_md()
        .overflow_hidden()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(if editing.is_some() { accent() } else if enabled { LINE } else { LINE_SUBTLE }))
        .child(
            div()
                .id(("hmk-num", f as usize))
                .flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .items_center()
                .justify_between()
                .gap_1()
                .pl(px(9.))
                .pr(px(6.))
                .when(enabled, |d| d.cursor_text())
                .child(
                    div()
                        .font_family(MONO_FONT)
                        .text_size(px(13.))
                        .text_color(rgb(if enabled { TEXT } else { FAINT }))
                        .whitespace_nowrap()
                        .child(text),
                )
                .child(
                    div()
                        .flex_none()
                        .font_family(MONO_FONT)
                        .text_size(px(11.5))
                        .text_color(rgb(if enabled { MUTED } else { FAINT }))
                        .whitespace_nowrap()
                        .child(f.unit()),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if enabled {
                        this.libhmk_start_num_editing(f);
                        cx.notify();
                    }
                })),
        )
        .child(div().w(px(1.)).h_full().bg(rgb(LINE_SUBTLE)))
        .child(div().flex().flex_col().flex_none().child(arrow(0, glyph::CHEV_UP, 1.0)).child(arrow(1, glyph::CHEV_DOWN, -1.0)))
}

fn libhmk_compact_pct_box(app: &Leiifa, f: LibhmkField, bg_col: u32, enabled: bool, cx: &mut Cx) -> impl IntoElement {
    let editing = app.libhmk_num_editing.as_ref().filter(|(e, _)| *e == f).map(|(_, t)| t.clone());
    let text = match (&editing, app.libhmk_field_value(f)) {
        (Some(t), _) => format!("{t}|"),
        (None, Some(v)) => format!("{v:.0}"),
        (None, None) => "–".into(),
    };
    div()
        .id(("hmk-pnum", f as usize))
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap_1()
        .w(px(64.))
        .h(px(30.))
        .px_2()
        .rounded_md()
        .bg(rgb(bg_col))
        .border_1()
        .border_color(rgb(if editing.is_some() { accent() } else if enabled { LINE } else { LINE_SUBTLE }))
        .when(enabled, |d| d.cursor_text())
        .child(
            div()
                .font_family(MONO_FONT)
                .text_size(px(12.))
                .text_color(rgb(if enabled { TEXT } else { FAINT }))
                .whitespace_nowrap()
                .child(text),
        )
        .child(
            div()
                .flex_none()
                .font_family(MONO_FONT)
                .text_size(px(11.5))
                .text_color(rgb(if enabled { MUTED } else { FAINT }))
                .whitespace_nowrap()
                .child(f.unit()),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            if enabled {
                this.libhmk_start_num_editing(f);
                cx.notify();
            }
        }))
}

// ---------------------------------------------------------------- Sidebar Profiles

const PROFILE_GLOW_COLORS: [u32; 4] = [0x6366f1, 0x38bdf8, 0x34d399, 0xc084fc];

pub fn profile_glow_color(idx: usize) -> u32 {
    PROFILE_GLOW_COLORS[idx.min(3)]
}

fn profile_icon_circle(p: u8, icon_path: &'static str, active: bool, size: f32) -> Div {
    let col = profile_glow_color(p as usize);
    let icon_sz = (size * 0.52).round();
    div()
        .relative()
        .size(px(size))
        .flex_none()
        .rounded_full()
        .bg(rgb(if active { PANEL_HI } else { FIELD }))
        .map(|d| if active { d.border_2().border_color(rgb(col)) } else { d.border_1().border_color(rgb(LINE)) })
        .flex()
        .items_center()
        .justify_center()
        .child(icon(icon_path).size(px(icon_sz)).text_color(rgb(if active { TEXT } else { MUTED })))
        .child(
            div()
                .absolute()
                .right(px(-1.))
                .bottom(px(-1.))
                .size(px(7.))
                .rounded_full()
                .bg(rgb(col))
                .border_1()
                .border_color(rgb(PANEL)),
        )
}

/// Floating top-bar profile selector dropdown rendered in `pages::root`.
pub fn profile_dropdown_overlay(app: &Leiifa, cx: &mut Cx, vw: f32, vh: f32) -> Option<AnyElement> {
    if !app.profile_menu_open || app.conn.usb_mode != madctl::iap::UsbMode::CustomLibhmk {
        return None;
    }
    let b = (*app.profile_menu_bounds.borrow())?;
    let locked = app.busy() || app.calibrating();
    let cur = app.libhmk.as_ref().map(|s| s.profile).unwrap_or(0);

    const M: f32 = 8.0;
    let w = f32::from(b.size.width).max(276.0);
    let (bx, by, bh) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.height));
    let est_h = 310.0f32;
    let below = by + bh + 6.0;
    let top = if below + est_h > vh - M { (by - 6.0 - est_h).max(M) } else { below };
    let left = bx.clamp(M, (vw - w - M).max(M));

    let profile_rows: Vec<_> = (0..NUM_PROFILES as u8)
        .map(|p| {
            let active = p == cur;
            let sw_key = format!("swprof-{p}");
            let armed = app.libhmk_confirm_action.as_deref() == Some(sw_key.as_str());
            let row = div()
                .id(("top-pdd-row", p as usize))
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .h(px(38.))
                .px_2()
                .rounded_lg()
                .border_1()
                .border_color(if armed {
                    rgb(WARN_BORDER).into()
                } else if active {
                    rgb(LINE).into()
                } else {
                    gpui::transparent_black()
                })
                .when(!locked, |d| d.cursor_pointer())
                .child(profile_icon_circle(p, app.profile_icon(p as usize), active, 24.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(13.))
                        .font_weight(if active || armed { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                        .text_color(rgb(if armed { WARN } else if active { TEXT } else { BODY }))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(if armed {
                            format!("Switch to P{}? (discards edits)", p + 1)
                        } else {
                            app.profile_name(p as usize).to_string()
                        }),
                )
                .when(!armed, |d| d.child(chip(&format!("P{}", p + 1)).font_family(MONO_FONT)))
                .when(active && !armed, |d| {
                    d.child(icon(glyph::CHECK).size(px(14.)).text_color(rgb(accent())))
                })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.busy() && !this.calibrating() {
                        if p == cur {
                            this.profile_menu_open = false;
                            this.libhmk_confirm_action = None;
                            cx.notify();
                        } else if this.libhmk_is_dirty() && this.libhmk_confirm_action.as_deref() != Some(sw_key.as_str()) {
                            this.libhmk_confirm_action = Some(sw_key.clone());
                            cx.notify();
                        } else {
                            this.profile_menu_open = false;
                            this.libhmk_confirm_action = None;
                            this.libhmk_switch_profile(p, cx);
                        }
                    }
                }));
            if armed {
                row.bg(rgb(WARN_BG))
            } else if active {
                row.bg(rgb(PANEL_HI))
            } else {
                fx::hover_bg(row, format!("top-pdd-{p}"), None, PANEL_HI, !locked)
            }
        })
        .collect();

    let dup_pills: Vec<_> = (0..NUM_PROFILES as u8)
        .filter(|&dst| dst != cur)
        .map(|dst| {
            let dst_col = profile_glow_color(dst as usize);
            let dup_key = format!("dup-{cur}-{dst}");
            let dup_armed = app.libhmk_confirm_action.as_deref() == Some(dup_key.as_str());
            div()
                .id(("top-pdup", dst as usize))
                .map(|d| if dup_armed { d.flex_none().px(px(8.)) } else { d.flex_1().min_w_0() })
                .h(px(26.))
                .rounded_md()
                .border_1()
                .border_color(rgb(if dup_armed { WARN_BORDER } else { LINE_SUBTLE }))
                .bg(rgb(if dup_armed { WARN_BG } else { FIELD }))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(5.))
                .text_size(px(11.5))
                .font_family(MONO_FONT)
                .whitespace_nowrap()
                .font_weight(if dup_armed { FontWeight::BOLD } else { FontWeight::MEDIUM })
                .text_color(rgb(if dup_armed { WARN } else if !locked { TEXT } else { FAINT }))
                .when(!locked, |d| {
                    d.cursor_pointer().hover(|s| {
                        if dup_armed {
                            s.bg(rgb(WARN_BG)).border_color(rgb(WARN))
                        } else {
                            s.bg(rgb(PANEL_HOVER)).border_color(rgb(dst_col))
                        }
                    })
                })
                .when(!dup_armed, |d| d.child(div().size(px(6.)).flex_none().rounded_full().bg(rgb(dst_col))))
                .child(if dup_armed {
                    format!("Copy→P{}?", dst + 1)
                } else {
                    format!("P{}", dst + 1)
                })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.busy() && !this.calibrating() {
                        if this.libhmk_confirm_action.as_deref() == Some(dup_key.as_str()) {
                            this.libhmk_confirm_action = None;
                            this.profile_menu_open = false;
                            this.libhmk_duplicate_profile(dst, cur, cx);
                        } else {
                            this.libhmk_confirm_action = Some(dup_key.clone());
                            cx.notify();
                        }
                    }
                }))
        })
        .collect();

    let rst_key = format!("rst-{cur}");
    let rst_armed = app.libhmk_confirm_action.as_deref() == Some(rst_key.as_str());

    let panel = div()
        .id("top-prof-pop")
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(w))
        .flex()
        .flex_col()
        .gap(px(6.))
        .p(px(10.))
        .rounded_xl()
        .bg(rgb(0x181c25))
        .border_1()
        .border_color(rgb(LINE))
        .shadow_lg()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(div().text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(MUTED)).child("PROFILES"))
                        .child(help(app, cx, Topic::CustomProfiles, 0)),
                )
                .child(div().text_size(px(10.5)).text_color(rgb(FAINT)).child("Onboard slots")),
        )
        .child(div().flex().flex_col().gap(px(3.)).w_full().children(profile_rows))
        .child(div().h(px(1.)).w_full().bg(rgb(LINE_SUBTLE)))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(5.))
                .px_1()
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(MUTED))
                        .child(format!("DUPLICATE P{} TO", cur + 1)),
                )
                .child(div().flex().items_center().gap(px(5.)).w_full().children(dup_pills)),
        )
        .child(div().h(px(1.)).w_full().bg(rgb(LINE_SUBTLE)))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .w_full()
                .child(
                    div()
                        .id("top-pren")
                        .flex()
                        .items_center()
                        .w_full()
                        .h(px(30.))
                        .px_2()
                        .rounded_md()
                        .border_1()
                        .border_color(gpui::transparent_black())
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(if !locked { BODY } else { FAINT }))
                        .when(!locked, |d| d.cursor_pointer().hover(|s| s.bg(rgb(PANEL_HI)).border_color(rgb(LINE_SUBTLE)).text_color(rgb(TEXT))))
                        .child("Rename active profile")
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.busy() && !this.calibrating() {
                                this.profile_menu_open = false;
                                this.libhmk_confirm_action = None;
                                this.start_profile_rename(cur as usize);
                                cx.notify();
                            }
                        })),
                )
                .child(
                    div()
                        .id("top-prst")
                        .flex()
                        .items_center()
                        .w_full()
                        .h(px(30.))
                        .px_2()
                        .rounded_md()
                        .border_1()
                        .border_color(if rst_armed { rgb(BAD_BORDER).into() } else { gpui::transparent_black() })
                        .text_size(px(12.5))
                        .when(rst_armed, |d| d.bg(rgb(BAD_BG)).text_color(rgb(BAD)).font_weight(FontWeight::BOLD))
                        .when(!rst_armed, |d| d.font_weight(FontWeight::MEDIUM).text_color(rgb(if !locked { BAD } else { FAINT })))
                        .when(!locked, |d| {
                            d.cursor_pointer().hover(|s| {
                                if rst_armed {
                                    s.bg(rgb(BAD)).border_color(rgb(BAD)).text_color(rgb(0xffffff))
                                } else {
                                    s.bg(rgb(BAD_BG)).border_color(rgb(BAD_BORDER)).text_color(rgb(BAD))
                                }
                            })
                        })
                        .child(if rst_armed { "Click again to confirm reset" } else { "Reset active profile" })
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.busy() && !this.calibrating() {
                                if this.libhmk_confirm_action.as_deref() == Some(rst_key.as_str()) {
                                    this.libhmk_confirm_action = None;
                                    this.profile_menu_open = false;
                                    this.libhmk_reset_profile(cur, cx);
                                } else {
                                    this.libhmk_confirm_action = Some(rst_key.clone());
                                    cx.notify();
                                }
                            }
                        })),
                ),
        );
    Some(panel.into_any_element())
}

// ---------------------------------------------------------------- Left Layers Rail (Hide Unused + Add / Delete)

fn layer_has_bindings(app: &Leiifa, layer: usize) -> bool {
    if layer == 0 {
        return true;
    }
    // Ignore empty (0x00), transparent (0x01), and firmware-preserved SP_BOOT (0xD4) alone
    // so clearing Fn Layer 1 doesn't ghost-resurrect after saving.
    app.libhmk
        .as_ref()
        .is_some_and(|st| st.keymaps[layer].iter().any(|&c| c != 0x00 && c != 0x01 && c != 0xD4))
}

fn layer_visible(app: &Leiifa, layer: usize) -> bool {
    layer == 0
        || layer == (app.libhmk_layer as usize)
        || app.libhmk_extra_layers[layer]
        || layer_has_bindings(app, layer)
}

pub fn layers_rail(app: &Leiifa, cx: &mut Cx) -> Div {
    let cur = (app.libhmk_layer as usize).min(NUM_LAYERS - 1);
    let locked = app.busy() || app.calibrating();
    let prof = app.libhmk.as_ref().map(|s| s.profile).unwrap_or(0);
    let names = ["Main Layer", "Fn Layer 1", "Fn Layer 2", "Fn Layer 3"];
    let visible: Vec<usize> = (0..NUM_LAYERS).filter(|&l| layer_visible(app, l)).collect();
    let next_hidden = (1..NUM_LAYERS).find(|&l| !visible.contains(&l));

    let mut rail = div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(6.))
        .w(px(134.))
        .p(px(8.))
        .rounded_xl()
        .bg(rgb(SURFACE_CHROME))
        .border_1()
        .border_color(rgb(LINE_SUBTLE))
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .px_1()
                .pb(px(2.))
                .child(div().text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(MUTED)).child("LAYERS"))
                .child(help(app, cx, Topic::CustomLayers, 0)),
        );

    for l in visible {
        let active = l == cur;
        let can_del = l > 0 && !locked;
        let has_binds = layer_has_bindings(app, l);
        let del_key = format!("ldel-{l}");
        let del_armed = app.libhmk_confirm_action.as_deref() == Some(del_key.as_str());
        let pill = div()
            .id(("hmk-lrail", l))
            .flex()
            .items_center()
            .justify_between()
            .gap_1()
            .w_full()
            .h(px(32.))
            .px(px(10.))
            .rounded_lg()
            .border_1()
            .border_color(rgb(if del_armed { BAD_BORDER } else if active { accent() } else { LINE_SUBTLE }))
            .cursor_pointer()
            .child(
                div()
                    .text_size(px(12.5))
                    .font_weight(if active || del_armed { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                    .text_color(rgb(if del_armed { BAD } else if active { TEXT } else { BODY }))
                    .whitespace_nowrap()
                    .child(if del_armed { "Clear layer?" } else { names[l] }),
            )
            .when(l > 0, |d| {
                d.child(
                    div()
                        .id(("hmk-ldel", l))
                        .size(px(18.))
                        .flex_none()
                        .rounded_sm()
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(del_armed, |d| d.bg(rgb(BAD)))
                        .when(can_del, |d| d.cursor_pointer().hover(|s| s.bg(rgb(BAD_BG)).text_color(rgb(BAD))))
                        .child(icon(glyph::CLOSE).size(px(11.)).text_color(rgb(if del_armed { 0xffffff } else { MUTED })))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.busy() && !this.calibrating() {
                                if has_binds && this.libhmk_confirm_action.as_deref() != Some(del_key.as_str()) {
                                    this.libhmk_confirm_action = Some(del_key.clone());
                                    cx.notify();
                                    return;
                                }
                                this.libhmk_confirm_action = None;
                                this.libhmk_extra_layers[l] = false;
                                if this.libhmk_layer as usize == l {
                                    this.libhmk_layer = 0;
                                }
                                let clear = [0x01u8; NUM_KEYS];
                                this.libhmk_set_keymap_layer(prof, l as u8, clear, cx);
                            }
                        })),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.libhmk_layer = l as u8;
                cx.notify();
            }));
        rail = rail.child(if del_armed {
            pill.bg(rgb(BAD_BG))
        } else if active {
            pill.bg(rgb(PANEL_HI))
        } else {
            fx::hover_bg(pill, format!("hmk-lrail-{l}"), Some(PANEL), PANEL_HI, true)
        });
    }

    if let Some(add_l) = next_hidden {
        let add_btn = div()
            .id("hmk-ladd")
            .mt(px(2.))
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(32.))
            .px(px(10.))
            .rounded_lg()
            .border_1()
            .border_color(rgb(LINE_SUBTLE))
            .cursor_pointer()
            .hover(|s| s.border_color(rgb(LINE)))
            .child(div().text_size(px(12.5)).font_weight(FontWeight::MEDIUM).text_color(rgb(BODY)).child("Add Layer"))
            .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(MUTED)).child("+"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.libhmk_extra_layers[add_l] = true;
                this.libhmk_layer = add_l as u8;
                cx.notify();
            }));
        rail = rail.child(fx::hover_bg(add_btn, "hmk-ladd", Some(PANEL), PANEL_HI, true));
    }

    rail
}

// ---------------------------------------------------------------- Quick Settings

pub fn quick_page(app: &Leiifa, cx: &mut Cx) -> Div {
    let Some(st) = &app.libhmk else {
        return loading_card("Quick Settings", app, cx);
    };
    let busy = app.busy();
    let prof = st.profile;
    let cur_act = st.actuation;
    let rgb_opt = st.rgb;

    let has_sel = app.libhmk_has_selection();
    let targets = app.libhmk_target_keys();
    let sample_idx = targets.first().copied().unwrap_or(0);
    let sample = cur_act[sample_idx];
    let sample_sw = app.libhmk_key_switch_type(sample_idx);
    let act_mm = display_mm_for(sample.actuation_point, app.libhmk_key_travel(sample_idx));
    let rt_on_n = targets.iter().filter(|&&k| cur_act[k].rt_down > 0).count();
    let rt_toggle_state = if !has_sel || rt_on_n == 0 {
        Some(false)
    } else if rt_on_n == targets.len() {
        Some(true)
    } else {
        None
    };
    let rt_on = has_sel && rt_on_n > 0;
    let rt_all_on = has_sel && rt_on_n == targets.len();
    let split = app.libhmk_rt_is_split();
    let tachyon = rgb_opt.is_some_and(|r| r.tachyon_mode);
    let act_en = has_sel && !busy;
    let rt_en = has_sel && !busy;
    let rt_sens_en = rt_on && !busy;

    let (act_lo, act_hi, _) = app.libhmk_range(LibhmkField::Actuation);
    let quick_scope = if !has_sel {
        "No keys".to_string()
    } else if targets.len() == 1 {
        "1 key".to_string()
    } else {
        format!("{} keys", targets.len())
    };

    // Card 1: Actuation Point
    let card_act = hmk_card()
        .min_w(px(300.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(hmk_title("Actuation Point", has_sel).child(help(app, cx, Topic::Actuation, 0)))
                .child(status_pill(
                    quick_scope,
                    if has_sel { accent() } else { MUTED },
                    if has_sel { PANEL_HI } else { FIELD },
                    if has_sel { LINE } else { LINE_SUBTLE },
                )),
        )
        .child(hmk_body("Set the point to activate a keypress for all selected keys.", has_sel))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .pt_2()
                .child(div().when(!has_sel, |d| d.opacity(0.45)).child(app.art.picture(sample_sw, 82.0, if has_sel { act_mm } else { 0.0 })))
                .child(div().flex_1())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .justify_between()
                        .items_end()
                        .h(px(124.))
                        .font_family(MONO_FONT)
                        .text_size(px(10.5))
                        .text_color(rgb(if has_sel { MUTED } else { FAINT }))
                        .whitespace_nowrap()
                        .child(format!("{act_lo:.2} mm"))
                        .child(format!("{:.2} mm", (act_lo + act_hi) * 0.5))
                        .child(format!("{act_hi:.2} mm")),
                )
                .child(libhmk_slider(app, LibhmkField::Actuation, true, 124.0, act_en, cx))
                .child(libhmk_number_box(app, LibhmkField::Actuation, act_en, cx)),
        );

    // Card 2: Rapid Trigger
    let t_rt_tog = targets.clone();
    let t_split = targets.clone();
    let card_rt = hmk_card()
        .min_w(px(300.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(hmk_title("Rapid Trigger", has_sel).child(help(app, cx, Topic::RapidTrigger, 0)))
                .child(
                    div()
                        .id("q-rt-tog")
                        .when(rt_en, |d| d.cursor_pointer())
                        .child(toggle(rt_toggle_state, rt_en))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if rt_en && !this.busy() && !t_rt_tog.is_empty() {
                                let mut next = cur_act;
                                let enable = !rt_all_on;
                                for &k in &t_rt_tog {
                                    if enable {
                                        let def_d = mm_to_dist_for(0.15, this.libhmk_key_travel(k));
                                        let d = if next[k].rt_down > 0 { next[k].rt_down } else { def_d };
                                        next[k].rt_down = d;
                                        next[k].rt_up = if next[k].rt_up > 0 { next[k].rt_up } else { d };
                                    } else {
                                        next[k].rt_down = 0;
                                        next[k].rt_up = 0;
                                        next[k].continuous = false;
                                    }
                                }
                                this.libhmk_set_actuation(prof, next, cx);
                            }
                        })),
                ),
        )
        .child(hmk_body(
            "When enabled, a key rapidly activates and resets based on intended press or release.",
            has_sel,
        ))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pt_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(if rt_on { TEXT } else { MUTED }))
                        .child("Split sensitivity")
                        .child(help(app, cx, Topic::RtSplit, 0)),
                )
                .child(
                    div()
                        .id("q-rt-split")
                        .when(rt_sens_en, |d| d.cursor_pointer())
                        .child(toggle(Some(rt_on && split), rt_sens_en))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if rt_on && !this.busy() && !t_split.is_empty() {
                                let next_split = !split;
                                this.libhmk_rt_split = next_split;
                                if !next_split {
                                    let mut next = cur_act;
                                    for &k in &t_split {
                                        next[k].rt_up = next[k].rt_down;
                                    }
                                    this.libhmk_set_actuation(prof, next, cx);
                                } else {
                                    cx.notify();
                                }
                            }
                        })),
                ),
        )
        .child(div().pt_1().child(caps_label(if split && rt_on { "PRESS SENSITIVITY" } else { "SENSITIVITY" })))
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(libhmk_slider(app, LibhmkField::RtDown, false, 160.0, rt_sens_en, cx))
                .child(libhmk_number_box(app, LibhmkField::RtDown, rt_sens_en, cx)),
        )
        .when(split && rt_on, |d| {
            d.child(div().pt_1().child(caps_label("RELEASE SENSITIVITY"))).child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(libhmk_slider(app, LibhmkField::RtUp, false, 160.0, rt_sens_en, cx))
                    .child(libhmk_number_box(app, LibhmkField::RtUp, rt_sens_en, cx)),
            )
        })
        .child(
            div()
                .flex()
                .gap_3()
                .child(div().flex_1().flex().justify_between().child(chip("HIGH")).child(chip("LOW")))
                .child(div().flex_none().w(px(110.))),
        );

    // Card 3: Tachyon Mode (global setting — stays enabled even with 0 keys selected)
    let poll_str = if st.options.high_polling_rate_enabled { "8,000 Hz" } else { "1,000 Hz" };
    let rgb_str = if tachyon { "Paused" } else { "Active" };
    let prio_str = if tachyon { "Ultra-Low Latency" } else { "Standard" };
    let card_tachyon = hmk_card()
        .min_w(px(300.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(hmk_title("Tachyon Mode", true).child(help(app, cx, Topic::TachyonMode, 0)))
                .child(
                    div()
                        .id("q-tachyon-tog")
                        .when(rgb_opt.is_some(), |d| d.cursor_pointer())
                        .child(toggle(Some(tachyon), rgb_opt.is_some() && !busy))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.busy()
                                && let Some(mut next) = rgb_opt
                            {
                                next.tachyon_mode = !next.tachyon_mode;
                                next.preset_id = 0xFF;
                                this.libhmk_update_rgb(next, cx);
                            }
                        })),
                ),
        )
        .child(hmk_body(
            "Tachyon Mode maximizes input speed by prioritizing keypress response. It disables dynamic RGB effects for optimal performance.",
            true,
        ))
        .child(div().flex_1())
        .child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .pt_2()
                .border_t_1()
                .border_color(rgb(LINE_SUBTLE))
                .child(spec_row("USB Polling", poll_str))
                .child(spec_row("Dynamic RGB", rgb_str))
                .child(spec_row("Input Priority", prio_str).border_b_0()),
        );

    div()
        .flex()
        .flex_wrap()
        .gap_3()
        .w_full()
        .child(card_act)
        .child(card_rt)
        .child(card_tachyon)
}

// ---------------------------------------------------------------- Actuation Point

pub fn actuation_page(app: &Leiifa, cx: &mut Cx) -> Div {
    let Some(st) = &app.libhmk else {
        return loading_card("Actuation Point", app, cx);
    };
    let busy = app.busy();
    let act = st.actuation;
    let has_sel = app.libhmk_has_selection();
    let targets = app.libhmk_target_keys();
    let sel = app.selected_libhmk_keys();
    let sel_n = sel.len();
    let sample_idx = targets.first().copied().unwrap_or(0);
    let sample = act[sample_idx];
    let sample_sw = app.libhmk_key_switch_type(sample_idx);
    let sample_travel = app.libhmk_key_travel(sample_idx);
    let act_mm = display_mm_for(sample.actuation_point, sample_travel);
    let act_en = has_sel && !busy;

    let (act_lo, act_hi, _) = app.libhmk_range(LibhmkField::Actuation);
    let scope_text = if sel_n == 0 {
        "No keys selected".to_string()
    } else {
        format!("{sel_n} {}", if sel_n == 1 { "key" } else { "keys" })
    };

    let left = hmk_card()
        .min_w(px(300.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(hmk_title("Set Actuation Point", has_sel).child(help(app, cx, Topic::Actuation, 0)))
                .child(status_pill(
                    scope_text,
                    if has_sel { accent() } else { MUTED },
                    if has_sel { PANEL_HI } else { FIELD },
                    if has_sel { LINE } else { LINE_SUBTLE },
                )),
        )
        .child(hmk_body(
            "Customize the actuation point by setting the exact distance a key must be pressed before it registers a keypress.",
            has_sel,
        ))
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .pt_2()
                .child(div().when(!has_sel, |d| d.opacity(0.45)).child(app.art.picture(sample_sw, 88.0, if has_sel { act_mm } else { 0.0 })))
                .child(div().flex_1())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .justify_between()
                        .items_end()
                        .h(px(126.))
                        .font_family(MONO_FONT)
                        .text_size(px(10.5))
                        .text_color(rgb(if has_sel { MUTED } else { FAINT }))
                        .whitespace_nowrap()
                        .child(format!("{act_lo:.2} mm"))
                        .child(format!("{:.2} mm", (act_lo + act_hi) * 0.5))
                        .child(format!("{act_hi:.2} mm")),
                )
                .child(libhmk_slider(app, LibhmkField::Actuation, true, 126.0, act_en, cx))
                .child(libhmk_number_box(app, LibhmkField::Actuation, act_en, cx)),
        );

    // Live Visual Feedback: pin small selections (1..=4) in fixed order so pressing keys never
    // reorders or evicts them; fill any remaining slots in stable `led_idx` order.
    let mut active_rows: Vec<(usize, f32, f32, f32, bool)> = Vec::new();
    if let Some(live) = &app.live {
        let make_row = |led_idx: usize| -> (usize, f32, f32, f32, bool) {
            let pk = &LAYOUT[led_idx];
            let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
            let travel = app.libhmk_key_travel(led_idx);
            let d = live.get(m_idx).map(|lk| dist_to_mm_for(lk.status, travel)).unwrap_or(0.0);
            let a = display_mm_for(act[led_idx].actuation_point, travel);
            (led_idx, d, a, travel, d >= a && d > 0.08)
        };
        if !sel.is_empty() && sel.len() <= 4 {
            // Always keep selected keys pinned FIRST in their fixed, stable order
            for &k in &sel {
                active_rows.push(make_row(k as usize));
            }
            // Use remaining unused slots (up to 4) for any other currently pressed keys in stable led_idx order
            for (led_idx, pk) in LAYOUT.iter().enumerate() {
                if active_rows.len() >= 4 || led_idx >= NUM_KEYS {
                    break;
                }
                if active_rows.iter().any(|r| r.0 == led_idx) {
                    continue;
                }
                let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
                let travel = app.libhmk_key_travel(led_idx);
                let d = live.get(m_idx).map(|k| dist_to_mm_for(k.status, travel)).unwrap_or(0.0);
                if d > 0.08 {
                    let a = display_mm_for(act[led_idx].actuation_point, travel);
                    active_rows.push((led_idx, d, a, travel, d >= a && d > 0.08));
                }
            }
        } else if !sel.is_empty() {
            // Large selection (> 4 keys, e.g. Select All): show up to 4 pressed keys within `sel`
            // in stable `led_idx` order; fall back to the first 4 selected keys when idle.
            for &k in &sel {
                if active_rows.len() >= 4 {
                    break;
                }
                let row = make_row(k as usize);
                if row.1 > 0.08 {
                    active_rows.push(row);
                }
            }
            if active_rows.is_empty() {
                for &k in sel.iter().take(4) {
                    active_rows.push(make_row(k as usize));
                }
            }
        } else {
            // No keys selected: show up to 4 currently pressed keys in stable `led_idx` order
            for (led_idx, pk) in LAYOUT.iter().enumerate() {
                if active_rows.len() >= 4 || led_idx >= NUM_KEYS {
                    break;
                }
                let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
                let travel = app.libhmk_key_travel(led_idx);
                let d = live.get(m_idx).map(|k| dist_to_mm_for(k.status, travel)).unwrap_or(0.0);
                if d > 0.08 {
                    let a = display_mm_for(act[led_idx].actuation_point, travel);
                    active_rows.push((led_idx, d, a, travel, d >= a && d > 0.08));
                }
            }
        }
    }

    // Drive the animated switch graphic from the deepest currently pressed row (preferring a pressed selected key)
    let focus_row = active_rows
        .iter()
        .filter(|r| r.1 > 0.08)
        .max_by(|a, b| {
            let a_sel = sel.contains(&(a.0 as u8));
            let b_sel = sel.contains(&(b.0 as u8));
            a_sel.cmp(&b_sel).then_with(|| a.1.total_cmp(&b.1))
        })
        .or_else(|| active_rows.first());
    let live_sw = focus_row.map(|r| app.libhmk_key_switch_type(r.0)).unwrap_or(sample_sw);
    let live_depth = focus_row.map(|r| r.1).unwrap_or(0.0);
    let mut right = hmk_card()
        .min_w(px(300.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(hmk_title("Visual Feedback", true).child(help(app, cx, Topic::VisualFeedback, 0)))
                .child(if app.live.is_some() {
                    status_pill("Live", OK, OK_BG, OK_BORDER)
                } else {
                    status_pill("Idle", MUTED, FIELD, LINE_SUBTLE)
                }),
        )
        .child(hmk_body(
            if active_rows.is_empty() {
                "Press any key on your keyboard to see live key travel and actuation."
            } else {
                "Live key travel. The white mark shows each key's actuation point."
            },
            true,
        ));

    if active_rows.is_empty() {
        let act_frac = (act_mm / sample_travel).clamp(0.02, 0.98);
        right = right.child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .pt_2()
                .child(div().when(!has_sel, |d| d.opacity(0.45)).child(app.art.picture(sample_sw, 86.0, 0.0)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(caps_label("ACTUATION"))
                                .child(
                                    div()
                                        .font_family(MONO_FONT)
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(rgb(if has_sel { accent() } else { MUTED }))
                                        .child(if has_sel { format!("{act_mm:.2} mm") } else { "–".into() }),
                                ),
                        )
                        .child(
                            div()
                                .relative()
                                .w_full()
                                .h(px(10.))
                                .rounded_full()
                                .bg(rgb(TRACK))
                                .child(
                                    div()
                                        .absolute()
                                        .top(px(-3.))
                                        .left(relative(act_frac))
                                        .w(px(2.))
                                        .h(px(16.))
                                        .bg(rgb(if has_sel { TEXT } else { FAINT })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .font_family(MONO_FONT)
                                .text_size(px(11.))
                                .text_color(rgb(MUTED))
                                .child("0.0 mm")
                                .child(format!("{:.1} mm", sample_travel * 0.5))
                                .child(format!("{sample_travel:.1} mm")),
                        ),
                ),
        );
    } else {
        let mut bars = div().flex().flex_col().gap_2().flex_1().min_w_0();
        for (led_idx, d, a_mm, travel, down) in active_rows {
            let d_frac = (d / travel).clamp(0.0, 1.0);
            let a_frac = (a_mm / travel).clamp(0.02, 0.98);
            bars = bars.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .text_size(px(12.5))
                    .child(
                        div()
                            .w(px(54.))
                            .flex_none()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(if down { accent() } else { TEXT }))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(short_key_label(led_idx as u8)),
                    )
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w(px(80.))
                            .h(px(8.))
                            .rounded_full()
                            .bg(rgb(TRACK))
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top_0()
                                    .h_full()
                                    .w(relative(d_frac))
                                    .rounded_full()
                                    .bg(rgb(if down { accent() } else { 0x8a8c93 })),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(px(-3.))
                                    .left(relative(a_frac))
                                    .w(px(2.))
                                    .h(px(14.))
                                    .bg(rgb(TEXT)),
                            ),
                    )
                    .child(
                        div()
                            .w(px(58.))
                            .flex_none()
                            .font_family(MONO_FONT)
                            .text_color(rgb(if down { TEXT } else { BODY }))
                            .whitespace_nowrap()
                            .child(format!("{d:.2} mm")),
                    )
                    .child(
                        div()
                            .w(px(62.))
                            .flex_none()
                            .flex()
                            .justify_end()
                            .when(down, |el| el.child(status_pill("ACTIVE", OK, OK_BG, OK_BORDER))),
                    ),
            );
        }
        right = right.child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .pt_2()
                .child(app.art.picture(live_sw, 86.0, live_depth))
                .child(bars),
        );
    }

    div().flex().flex_wrap().gap_3().w_full().child(left).child(right)
}

// ---------------------------------------------------------------- Rapid Trigger

pub fn rapid_page(app: &Leiifa, cx: &mut Cx) -> Div {
    let Some(st) = &app.libhmk else {
        return loading_card("Rapid Trigger", app, cx);
    };
    let busy = app.busy();
    let prof = st.profile;
    let act = st.actuation;
    let has_sel = app.libhmk_has_selection();
    let targets = app.libhmk_target_keys();
    let sel_n = targets.len();
    let rt_on_n = targets.iter().filter(|&&k| act[k].rt_down > 0).count();
    let rt_toggle_state = if !has_sel || rt_on_n == 0 {
        Some(false)
    } else if rt_on_n == targets.len() {
        Some(true)
    } else {
        None
    };
    let rt_on = has_sel && rt_on_n > 0;
    let rt_all_on = has_sel && rt_on_n == targets.len();
    let crt_on = rt_on && targets.iter().any(|&k| act[k].rt_down > 0 && act[k].continuous);
    let split = app.libhmk_rt_is_split();
    let rt_count = act.iter().filter(|a| a.rt_down > 0).count();
    let rt_en = has_sel && !busy;
    let rt_sens_en = rt_on && !busy;

    let scope_text = if sel_n == 0 {
        "No keys selected".to_string()
    } else {
        format!("{sel_n} {}", if sel_n == 1 { "key" } else { "keys" })
    };

    let t_rt = targets.clone();
    let t_crt = targets.clone();
    let t_split = targets.clone();

    // Card 1: Enable Rapid Trigger
    let enable_card = hmk_card()
        .min_w(px(300.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(hmk_title("Enable Rapid Trigger", has_sel).child(help(app, cx, Topic::RapidTrigger, 0)))
                .child(
                    div()
                        .id("hmk-rt-master")
                        .when(rt_en, |d| d.cursor_pointer())
                        .child(toggle(rt_toggle_state, rt_en))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if rt_en && !this.busy() && !t_rt.is_empty() {
                                let mut next = act;
                                let enable = !rt_all_on;
                                for &k in &t_rt {
                                    if enable {
                                        let def_d = mm_to_dist_for(0.15, this.libhmk_key_travel(k));
                                        let d = if next[k].rt_down > 0 { next[k].rt_down } else { def_d };
                                        next[k].rt_down = d;
                                        next[k].rt_up = if next[k].rt_up > 0 { next[k].rt_up } else { d };
                                    } else {
                                        next[k].rt_down = 0;
                                        next[k].rt_up = 0;
                                        next[k].continuous = false;
                                    }
                                }
                                this.libhmk_set_actuation(prof, next, cx);
                            }
                        })),
                ),
        )
        .child(hmk_body(
            "Rapid Trigger dynamically actuates and resets your key based on your intention to press or release the key. Rapid Trigger starts and ends after the actuation point.",
            has_sel,
        ))
        .child(div().flex_1())
        .child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .pt_2()
                .border_t_1()
                .border_color(rgb(LINE_SUBTLE))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .py(px(6.))
                        .border_b_1()
                        .border_color(rgb(LINE_SUBTLE))
                        .child(div().text_size(px(12.5)).text_color(rgb(MUTED)).child("Selection"))
                        .child(status_pill(
                            scope_text,
                            if has_sel { accent() } else { MUTED },
                            if has_sel { PANEL_HI } else { FIELD },
                            if has_sel { LINE } else { LINE_SUBTLE },
                        )),
                )
                .child(spec_row("Active Keys", format!("{rt_count} / {NUM_KEYS}")).border_b_0()),
        );

    // Card 2: Rapid Trigger Sensitivity
    let sens_card = hmk_card()
        .min_w(px(300.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(hmk_title("Rapid Trigger Sensitivity", rt_on).child(help(app, cx, Topic::RtSensitivity, 0)))
                .child(if rt_on {
                    status_pill(if split { "Split" } else { "Unified" }, OK, OK_BG, OK_BORDER)
                } else {
                    status_pill("Off", MUTED, FIELD, LINE_SUBTLE)
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pt_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(if rt_on { TEXT } else { MUTED }))
                        .child("Split sensitivity")
                        .child(help(app, cx, Topic::RtSplit, 0)),
                )
                .child(
                    div()
                        .id("hmk-rt-split")
                        .when(rt_sens_en, |d| d.cursor_pointer())
                        .child(toggle(Some(rt_on && split), rt_sens_en))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if rt_on && !this.busy() && !t_split.is_empty() {
                                let next_split = !split;
                                this.libhmk_rt_split = next_split;
                                if !next_split {
                                    let mut next = act;
                                    for &k in &t_split {
                                        next[k].rt_up = next[k].rt_down;
                                    }
                                    this.libhmk_set_actuation(prof, next, cx);
                                } else {
                                    cx.notify();
                                }
                            }
                        })),
                ),
        )
        .child(div().pt_1().child(caps_label(if split && rt_on { "PRESS SENSITIVITY" } else { "SENSITIVITY" })))
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(libhmk_slider(app, LibhmkField::RtDown, false, 160.0, rt_sens_en, cx))
                .child(libhmk_number_box(app, LibhmkField::RtDown, rt_sens_en, cx)),
        )
        .when(split && rt_on, |d| {
            d.child(div().pt_1().child(caps_label("RELEASE SENSITIVITY"))).child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(libhmk_slider(app, LibhmkField::RtUp, false, 160.0, rt_sens_en, cx))
                    .child(libhmk_number_box(app, LibhmkField::RtUp, rt_sens_en, cx)),
            )
        })
        .child(
            div()
                .flex()
                .gap_3()
                .child(div().flex_1().flex().justify_between().child(chip("HIGH")).child(chip("LOW")))
                .child(div().flex_none().w(px(110.))),
        );

    // Card 3: Continuous Rapid Trigger
    let crt_card = hmk_card()
        .min_w(px(300.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(hmk_title("Continuous Rapid Trigger", has_sel).child(help(app, cx, Topic::ContinuousRt, 0)))
                .child(
                    div()
                        .id("hmk-crt-toggle")
                        .when(rt_en, |d| d.cursor_pointer())
                        .child(toggle(Some(crt_on), rt_en))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if rt_en && !this.busy() && !t_crt.is_empty() {
                                let mut next = act;
                                let enable = !crt_on;
                                for &k in &t_crt {
                                    if enable && next[k].rt_down == 0 {
                                        let def_d = mm_to_dist_for(0.15, this.libhmk_key_travel(k));
                                        next[k].rt_down = def_d;
                                        next[k].rt_up = def_d;
                                    }
                                    next[k].continuous = enable;
                                }
                                this.libhmk_set_actuation(prof, next, cx);
                            }
                        })),
                ),
        )
        .child(hmk_body(
            "When enabled, Rapid Trigger ends when the entire key is released. When disabled, Rapid Trigger ends at the actuation point.",
            has_sel,
        ))
        .child(div().flex_1())
        .child(
            div()
                .w_full()
                .pt_2()
                .border_t_1()
                .border_color(rgb(LINE_SUBTLE))
                .child(spec_row("Release Floor", if crt_on { "Full Key Release" } else { "Actuation Point" }).border_b_0()),
        )
        .child(info_box(
            "Keeps Rapid Trigger active until the key is fully released — ideal for rapid repeated taps.",
        ));

    div()
        .flex()
        .flex_wrap()
        .gap_3()
        .w_full()
        .child(enable_card)
        .child(sens_card)
        .child(crt_card)
}

// ---------------------------------------------------------------- Lighting

const STUDIO_SWATCHES: [[RgbColor; 6]; 2] = [
    [
        RgbColor::from_u32(0x00_00_00),
        RgbColor::from_u32(0x3C_7E_FF),
        RgbColor::from_u32(0x00_E6_76),
        RgbColor::from_u32(0x00_FF_CC),
        RgbColor::from_u32(0xFF_C4_00),
        RgbColor::from_u32(0xFF_38_00),
    ],
    [
        RgbColor::from_u32(0xFF_1E_8E),
        RgbColor::from_u32(0x9B_51_E0),
        RgbColor::from_u32(0x00_C0_FF),
        RgbColor::from_u32(0x08_60_70),
        RgbColor::from_u32(0x90_5C_00),
        RgbColor::from_u32(0xFF_FF_FF),
    ],
];

fn dir_grid_rows(
    id_prefix: &'static str,
    selected: u8,
    height: f32,
    font_sz: f32,
    on_pick: impl Fn(&mut Leiifa, u8, &mut Cx) + Copy + 'static,
    cx: &mut Cx,
) -> Div {
    let mut dir_rows = div().flex().flex_col().gap(px(4.)).w_full();
    for chunk in RGB_DIRS.chunks(3) {
        let mut row = div().flex().gap(px(4.)).w_full();
        for &(d, _) in chunk {
            let on = selected == d;
            row = row.child(
                div()
                    .id((id_prefix, d as usize))
                    .flex_1()
                    .h(px(height))
                    .rounded_sm()
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(rgb(if on { accent() } else { PANEL }))
                    .text_size(px(font_sz))
                    .font_weight(if on { FontWeight::BOLD } else { FontWeight::NORMAL })
                    .text_color(rgb(if on { on_accent() } else { BODY }))
                    .whitespace_nowrap()
                    .child(short_dir_label(d))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.busy() && !this.calibrating() {
                            on_pick(this, d, cx);
                        }
                    })),
            );
        }
        for _ in chunk.len()..3 {
            row = row.child(div().flex_1());
        }
        dir_rows = dir_rows.child(row);
    }
    dir_rows
}

fn color_chip_btn(
    id: (&'static str, usize),
    label: &str,
    c: RgbColor,
    active: bool,
    on_click: impl Fn(&mut Leiifa, &mut Cx) + 'static,
    cx: &mut Cx,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_2()
        .px(px(8.))
        .h(px(28.))
        .rounded_md()
        .cursor_pointer()
        .bg(rgb(if active { PANEL_HI } else { PANEL }))
        .border_1()
        .border_color(rgb(if active { accent() } else { LINE_SUBTLE }))
        .child(
            div()
                .size(px(12.))
                .flex_none()
                .rounded_full()
                .bg(rgb(c.to_u32()))
                .border_1()
                .border_color(rgb(0x666870)),
        )
        .child(
            div()
                .text_size(px(12.))
                .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                .text_color(rgb(if active { TEXT } else { BODY }))
                .whitespace_nowrap()
                .child(label.to_string()),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            on_click(this, cx);
        }))
}

/// Floating preset dropdown menu rendered in `pages::root`.
pub fn preset_dropdown_overlay(app: &Leiifa, cx: &mut Cx, vw: f32, vh: f32) -> Option<AnyElement> {
    if !app.libhmk_preset_menu_open
        || app.page != Page::Lighting
        || app.conn.usb_mode != madctl::iap::UsbMode::CustomLibhmk
    {
        return None;
    }
    let b = (*app.libhmk_preset_bounds.borrow())?;
    let cur = app.libhmk.as_ref().and_then(|s| s.rgb).map(|r| r.preset_id);
    const M: f32 = 8.0;
    let w = f32::from(b.size.width).max(240.0);
    let (bx, by, bh) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.height));
    let est_h = (RGB_PRESETS.len() as f32 * 34.0 + 16.0).min(360.0);
    let below = by + bh + 6.0;
    let top = if below + est_h > vh - M { (by - 6.0 - est_h).max(M) } else { below };
    let left = bx.clamp(M, (vw - w - M).max(M));

    let rows = RGB_PRESETS.iter().map(|&(pid, _, _)| {
        let active = cur == Some(pid);
        let row = div()
            .id(("hmk-pdd", pid as usize))
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .w_full()
            .h(px(34.))
            .px_3()
            .rounded_lg()
            .border_1()
            .border_color(if active { rgb(LINE).into() } else { gpui::transparent_black() })
            .cursor_pointer()
            .text_size(px(13.))
            .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
            .text_color(rgb(if active { TEXT } else { BODY }))
            .child(preset_label(pid))
            .when(active, |d| d.child(icon(glyph::CHECK).size(px(14.)).text_color(rgb(accent()))))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.libhmk_preset_menu_open = false;
                    if !this.busy() {
                        this.libhmk_apply_preset(pid, cx);
                    }
                    cx.notify();
                }),
            );
        if active {
            row.bg(rgb(PANEL_HI))
        } else {
            fx::hover_bg(row, format!("hmk-pdd-{pid}"), None, PANEL_HI, true)
        }
    });

    let panel = div()
        .id("hmk-preset-pop")
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(w))
        .flex()
        .flex_col()
        .gap(px(2.))
        .p(px(6.))
        .rounded_xl()
        .bg(rgb(0x181c25))
        .border_1()
        .border_color(rgb(LINE))
        .shadow_lg()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .children(rows);
    Some(panel.into_any_element())
}

fn studio_colours_card(
    app: &Leiifa,
    rgb_st: madctl::libhmk::RgbGlobalState,
    layer: madctl::libhmk::RgbLayer,
    slot_idx: usize,
    cx: &mut Cx,
) -> Div {
    let locked = app.busy() || app.calibrating();

    let mut slot_choices: Vec<(LibhmkColorSlot, String, RgbColor)> = Vec::new();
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
    // Auto-coerce to the first valid choice whenever the stored slot is hidden/inactive.
    let active_slot = slot_choices
        .iter()
        .find(|(sl, _, _)| *sl == app.libhmk_color_slot)
        .or_else(|| slot_choices.first())
        .map(|(sl, _, _)| *sl);
    let enabled = !locked && active_slot.is_some();
    let c = active_slot
        .and_then(|sl| slot_choices.iter().find(|(s, _, _)| *s == sl).map(|(_, _, col)| *col))
        .unwrap_or_else(|| app.libhmk_active_color());
    let (h, s, v) = if active_slot == Some(app.libhmk_color_slot) {
        app.libhmk_hsv
    } else {
        crate::rgb_to_hsv(madctl::features::lighting::Rgb::new(c.r, c.g, c.b))
    };
    let pure_hue = hsv_to_rgb(h, 1.0, 1.0);
    let pure_u32 = ((pure_hue.r as u32) << 16) | ((pure_hue.g as u32) << 8) | (pure_hue.b as u32);

    let sv_bounds = app.libhmk_color_bounds.clone();
    let hue_bounds = app.libhmk_color_bounds.clone();

    let white = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    let white_clear = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.0 };
    let black = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    let black_clear = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

    let slot_row = (!slot_choices.is_empty()).then(|| {
        div().flex().gap(px(6.)).w_full().children(slot_choices.into_iter().enumerate().map(|(i, (sl, lbl, col))| {
            let on = active_slot == Some(sl);
            div()
                .id(("hmk-cslot", i))
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(5.))
                .h(px(26.))
                .px(px(6.))
                .rounded_md()
                .cursor_pointer()
                .bg(rgb(if on { PANEL_HI } else { FIELD }))
                .border_1()
                .border_color(rgb(if on { accent() } else { LINE_SUBTLE }))
                .child(div().size(px(10.)).flex_none().rounded_full().bg(rgb(col.to_u32())).border_1().border_color(rgb(0x666870)))
                .child(
                    div()
                        .text_size(px(11.))
                        .font_weight(if on { FontWeight::BOLD } else { FontWeight::MEDIUM })
                        .text_color(rgb(if on { TEXT } else { MUTED }))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(lbl),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.libhmk_select_color_slot(sl);
                    cx.notify();
                }))
        }))
    });

    let sv_pad = div()
        .id("hmk-color-sv")
        .relative()
        .w_full()
        .h(px(138.))
        .when(enabled, |d| d.cursor_crosshair())
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded_lg()
                .overflow_hidden()
                .bg(rgb(pure_u32))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(linear_gradient(90.0, linear_color_stop(white, 0.0), linear_color_stop(white_clear, 1.0)).color_space(ColorSpace::Srgb)),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(linear_gradient(180.0, linear_color_stop(black_clear, 0.0), linear_color_stop(black, 1.0)).color_space(ColorSpace::Srgb)),
                ),
        )
        .child(
            canvas(
                move |b, _, _| {
                    sv_bounds.borrow_mut().insert(ColorPart::Sv, b);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .left(relative(s.clamp(0.0, 1.0)))
                .top(relative((1.0 - v).clamp(0.0, 1.0)))
                .ml(px(-7.))
                .mt(px(-7.))
                .size(px(14.))
                .rounded_full()
                .border_2()
                .border_color(rgb(0xffffff))
                .bg(rgb(c.to_u32()))
                .shadow_md(),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                if enabled
                    && let Some(sl) = active_slot
                {
                    if this.libhmk_color_slot != sl {
                        this.libhmk_select_color_slot(sl);
                    }
                    this.libhmk_start_color_drag(ColorPart::Sv, e.position);
                    cx.notify();
                }
            }),
        );

    let stops = [0xff0000u32, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000];
    let hue_segments = stops.windows(2).map(|w| {
        div()
            .flex_1()
            .h_full()
            .bg(linear_gradient(90.0, linear_color_stop(rgb(w[0]), 0.0), linear_color_stop(rgb(w[1]), 1.0)).color_space(ColorSpace::Srgb))
    });
    let hue_bar = div()
        .id("hmk-color-hue")
        .relative()
        .flex_1()
        .h(px(20.))
        .flex()
        .items_center()
        .when(enabled, |d| d.cursor_pointer())
        .child(div().w_full().h(px(12.)).rounded_full().overflow_hidden().flex().children(hue_segments))
        .child(
            canvas(
                move |b, _, _| {
                    hue_bounds.borrow_mut().insert(ColorPart::Hue, b);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .left(relative((h / 360.0).clamp(0.0, 1.0)))
                .ml(px(-9.))
                .size(px(18.))
                .rounded_full()
                .bg(rgb(0xffffff))
                .border_2()
                .border_color(rgb(0xffffff))
                .shadow_md(),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                if enabled
                    && let Some(sl) = active_slot
                {
                    if this.libhmk_color_slot != sl {
                        this.libhmk_select_color_slot(sl);
                    }
                    this.libhmk_start_color_drag(ColorPart::Hue, e.position);
                    cx.notify();
                }
            }),
        );

    let can_pick = enabled && rgb_st.base_mode == 3 && !app.selected.is_empty();
    let eyedropper = div()
        .id("hmk-eyedropper")
        .size(px(26.))
        .flex_none()
        .rounded_md()
        .flex()
        .items_center()
        .justify_center()
        .when(can_pick, |d| d.cursor_pointer())
        .child(icon(glyph::EYEDROPPER).size(px(18.)).text_color(rgb(if can_pick { TEXT } else { FAINT })))
        .on_click(cx.listener(move |this, _, _, cx| {
            if can_pick {
                this.libhmk_pick_eyedropper();
                cx.notify();
            }
        }));
    let eyedropper = fx::hover_bg(eyedropper, "hmk-eyedropper", None, PANEL_HI, can_pick);

    let mode_btn = div()
        .id("hmk-color-mode")
        .flex()
        .flex_none()
        .items_center()
        .gap_1()
        .h(px(30.))
        .px(px(6.))
        .rounded_md()
        .when(enabled, |d| d.cursor_pointer())
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(if enabled { TEXT } else { FAINT }))
        .child(if app.color_hex_mode { "HEX" } else { "RGB" })
        .child(icon(glyph::CHEV_DOWN).size(px(14.)).text_color(rgb(MUTED)))
        .on_click(cx.listener(move |this, _, _, cx| {
            if enabled {
                this.color_hex_mode = !this.color_hex_mode;
                this.libhmk_hex_editing = None;
                this.libhmk_rgb_editing = None;
                cx.notify();
            }
        }));
    let mode_btn = fx::hover_bg(mode_btn, "hmk-color-mode", None, PANEL_HI, enabled);

    let value_inputs: AnyElement = if app.color_hex_mode {
        let hex_text = match &app.libhmk_hex_editing {
            Some(t) => format!("{t}|"),
            None => format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b),
        };
        div()
            .id("hmk-hex")
            .flex_1()
            .h(px(30.))
            .px_3()
            .rounded_md()
            .bg(rgb(FIELD))
            .border_1()
            .border_color(rgb(if app.libhmk_hex_editing.is_some() { accent() } else { LINE }))
            .flex()
            .items_center()
            .font_family(MONO_FONT)
            .text_size(px(13.))
            .text_color(rgb(if enabled { TEXT } else { MUTED }))
            .when(enabled, |d| d.cursor_text())
            .child(hex_text)
            .on_click(cx.listener(move |this, _, _, cx| {
                if enabled
                    && !this.busy()
                    && !this.calibrating()
                    && let Some(sl) = active_slot
                {
                    if this.libhmk_color_slot != sl {
                        this.libhmk_select_color_slot(sl);
                    }
                    this.libhmk_start_hex_editing();
                    cx.notify();
                }
            }))
            .into_any_element()
    } else {
        let chan_box = |ch: u8, lbl: &'static str, val: u8| {
            let editing = app.libhmk_rgb_editing.as_ref().filter(|(k, _)| *k == ch).map(|(_, t)| t.clone());
            let txt = match &editing {
                Some(t) => format!("{t}|"),
                None => val.to_string(),
            };
            div()
                .id(("hmk-rgb-ch", ch as usize))
                .flex_1()
                .min_w_0()
                .h(px(30.))
                .px_2()
                .rounded_md()
                .bg(rgb(FIELD))
                .border_1()
                .border_color(rgb(if editing.is_some() { accent() } else { LINE }))
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(12.))
                .when(enabled, |d| d.cursor_text())
                .child(div().text_color(rgb(MUTED)).child(lbl))
                .child(div().font_family(MONO_FONT).text_color(rgb(if enabled { TEXT } else { MUTED })).child(txt))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if enabled
                        && !this.busy()
                        && !this.calibrating()
                        && let Some(sl) = active_slot
                    {
                        if this.libhmk_color_slot != sl {
                            this.libhmk_select_color_slot(sl);
                        }
                        this.libhmk_start_rgb_editing(ch);
                        cx.notify();
                    }
                }))
        };
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .gap(px(6.))
            .child(chan_box(0, "R", c.r))
            .child(chan_box(1, "G", c.g))
            .child(chan_box(2, "B", c.b))
            .into_any_element()
    };

    let swatch_grid = div().flex().flex_col().gap(px(8.)).w_full().children(
        STUDIO_SWATCHES.iter().enumerate().map(|(ri, row)| {
            div().flex().items_center().justify_between().w_full().children(row.iter().enumerate().map(|(ci, &sw)| {
                let active = enabled && c == sw;
                let is_black = sw == RgbColor::new(0, 0, 0);
                let idx = ri * 6 + ci;
                div()
                    .id(("hmk-sw", idx))
                    .size(px(32.))
                    .flex_none()
                    .rounded_full()
                    .bg(rgb(sw.to_u32()))
                    .border_2()
                    .border_color(rgb(if active { accent() } else if is_black { 0x45464e } else { 0x000000 }))
                    .when(!active && !is_black, |d| d.border_color(gpui::transparent_black()))
                    .when(enabled, |d| d.cursor_pointer().hover(|s| s.border_color(rgb(TEXT))))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if enabled
                            && !this.busy()
                            && !this.calibrating()
                            && let Some(sl) = active_slot
                        {
                            if this.libhmk_color_slot != sl {
                                this.libhmk_select_color_slot(sl);
                            }
                            this.libhmk_pick_swatch(sw, cx);
                            cx.notify();
                        }
                    }))
            }))
        }),
    );

    let sel_n = app.selected.len();
    let brush = app.libhmk_paint_color;

    card()
        .flex_none()
        .flex_basis(px(332.))
        .w(px(332.))
        .min_h(px(0.))
        .p_4()
        .gap(px(10.))
        .child(card_title("Colours", false, true))
        .children(slot_row)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .w_full()
                .when(!enabled, |d| d.opacity(0.45))
                .child(sv_pad)
                .child(div().flex().items_center().gap_2().child(eyedropper).child(hue_bar))
                .child(div().flex().items_center().gap_2().child(mode_btn).child(value_inputs))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .pt_1()
                        .child(caps_label("QUICK COLOURS"))
                        .child(swatch_grid),
                ),
        )
        .when(rgb_st.base_mode == 3, |d| {
            d.child(
                div()
                    .flex()
                    .gap_2()
                    .w_full()
                    .pt_2()
                    .border_t_1()
                    .border_color(rgb(LINE_SUBTLE))
                    .child(
                        primary("st-pk-paint", "Paint", !locked && sel_n > 0)
                            .flex_1()
                            .flex()
                            .justify_center()
                            .py(px(6.))
                            .text_size(px(12.))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.busy() && !this.calibrating() {
                                    this.libhmk_paint_selected_keys(brush, cx);
                                }
                            })),
                    )
                    .child(
                        button("st-pk-off", "Off", !locked && sel_n > 0)
                            .flex_1()
                            .justify_center()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if !this.busy() && !this.calibrating() {
                                    this.libhmk_paint_selected_keys(RgbColor::new(0, 0, 0), cx);
                                }
                            })),
                    )
                    .child(
                        button("st-pk-all", "Fill all", !locked)
                            .flex_1()
                            .justify_center()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.busy() && !this.calibrating() {
                                    this.libhmk_fill_all_per_key(brush, cx);
                                }
                            })),
                    ),
            )
        })
}

pub fn lighting_studio(app: &Leiifa, cx: &mut Cx) -> Div {
    let busy = app.busy();
    let Some(st) = &app.libhmk else {
        return loading_card("Lighting", app, cx);
    };
    let Some(rgb_st) = st.rgb else {
        return hmk_stacked_card().child(card_title("Lighting", false, true)).child(body_text("RGB engine unavailable.", true));
    };

    let slot = app.libhmk_rgb_layer.min(RGB_MAX_LAYERS - 1);
    let layer = st.layers[slot];
    let slot_idx_u8 = slot as u8;
    let left_card = studio_colours_card(app, rgb_st, layer, slot, cx);

    // Preset dropdown trigger
    let open = app.libhmk_preset_menu_open;
    let store = app.libhmk_preset_bounds.clone();
    let preset_trigger = div()
        .id("hmk-preset-dd")
        .relative()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .w_full()
        .h(px(36.))
        .px_3()
        .rounded_md()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(if open { accent() } else { LINE }))
        .cursor_pointer()
        .hover(|s| s.border_color(rgb(if open { accent() } else { MUTED })))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(13.))
                .text_color(rgb(TEXT))
                .whitespace_nowrap()
                .overflow_hidden()
                .child(preset_label(rgb_st.preset_id)),
        )
        .child(icon(if open { glyph::CHEV_UP } else { glyph::CHEV_DOWN }).size(px(16.)).text_color(rgb(MUTED)))
        .child(
            canvas(
                move |b, _, _| {
                    *store.borrow_mut() = Some(b);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.libhmk_preset_menu_open = !this.libhmk_preset_menu_open;
                cx.notify();
            }),
        );

    let editing_base = app.libhmk_rgb_editing_base;
    let base_mode_name = RGB_BASE_MODES
        .iter()
        .find(|&&(m, _)| m == rgb_st.base_mode)
        .map(|&(_, n)| n)
        .unwrap_or("Off");

    // Col 1 (164 px): BASE LAYER + 4 EFFECT LAYERS
    let base_layer_card = div()
        .id("st-col-base")
        .flex()
        .items_center()
        .gap_2()
        .w_full()
        .h(px(36.))
        .px_3()
        .rounded_lg()
        .cursor_pointer()
        .bg(rgb(if editing_base { PANEL_HI } else { FIELD }))
        .border_1()
        .border_color(rgb(if editing_base { accent() } else { LINE_SUBTLE }))
        .child(
            icon(match rgb_st.base_mode {
                0 => glyph::FX_OFF,
                3 => glyph::FX_CUSTOM,
                _ => glyph::FX_STATIC,
            })
            .size(px(16.))
            .text_color(rgb(if editing_base { accent() } else { BODY })),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(13.))
                .font_weight(if editing_base { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(rgb(if editing_base { TEXT } else { BODY }))
                .whitespace_nowrap()
                .overflow_hidden()
                .child(base_mode_name),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.libhmk_rgb_editing_base = true;
            match rgb_st.base_mode {
                1 | 2 => this.libhmk_select_color_slot(LibhmkColorSlot::BaseA),
                3 => this.libhmk_select_color_slot(LibhmkColorSlot::PaintBrush),
                _ => {}
            }
            cx.notify();
        }));

    let fx_layer_list = div().flex().flex_col().gap(px(5.)).w_full().children((0..RGB_MAX_LAYERS).map(|i| {
        let active = !editing_base && i == slot;
        let l = st.layers[i];
        let is_on = l.fx_type != 0 && l.opacity > 0;
        div()
            .id(("st-ltab", i))
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .w_full()
            .h(px(36.))
            .px_3()
            .rounded_lg()
            .cursor_pointer()
            .bg(rgb(if active { PANEL_HI } else { FIELD }))
            .border_1()
            .border_color(rgb(if active { accent() } else { LINE_SUBTLE }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(if active { accent() } else { TEXT }))
                            .child(format!("Layer {}", i + 1)),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(rgb(MUTED))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(short_fx_name(l.fx_type)),
                    ),
            )
            .child(div().size(px(7.)).flex_none().rounded_full().bg(rgb(if is_on { OK } else { FAINT })))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.libhmk_rgb_editing_base = false;
                this.libhmk_rgb_layer = i;
                if l.fx_type != 0 && l.fx_type != 1 {
                    this.libhmk_select_color_slot(LibhmkColorSlot::LayerA);
                }
                cx.notify();
            }))
    }));

    let col_layers = div()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(164.))
        .gap_2()
        .child(caps_label("BASE LAYER"))
        .child(base_layer_card)
        .child(div().pt_1().child(caps_label("EFFECT LAYERS")))
        .child(fx_layer_list);

    // Col 2: EFFECT SELECTION
    let sel_box = if editing_base {
        let base_items: [(u8, &'static str, &'static str); 4] = [
            (0, "Off", glyph::FX_OFF),
            (1, "Solid", glyph::FX_STATIC),
            (2, "Gradient", glyph::FX_WAVE),
            (3, "Per-Key", glyph::FX_CUSTOM),
        ];
        let mut grid = div().flex().flex_col().gap(px(6.)).w_full();
        for chunk in base_items.chunks(2) {
            let mut row = div().flex().gap(px(6.)).w_full();
            for &(m, lbl, ic) in chunk {
                let active = rgb_st.base_mode == m;
                let tile = div()
                    .id(("st-bm", m as usize))
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_1()
                    .min_w_0()
                    .h(px(36.))
                    .px_3()
                    .rounded_lg()
                    .cursor_pointer()
                    .child(icon(ic).size(px(16.)).text_color(rgb(if active { on_accent() } else { BODY })))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                            .text_color(rgb(if active { on_accent() } else { TEXT }))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(lbl),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.busy() {
                            let mut next = rgb_st;
                            next.base_mode = m;
                            next.preset_id = 0xFF;
                            match m {
                                1 | 2 => this.libhmk_select_color_slot(LibhmkColorSlot::BaseA),
                                3 => this.libhmk_select_color_slot(LibhmkColorSlot::PaintBrush),
                                _ => {}
                            }
                            this.libhmk_update_rgb(next, cx);
                        }
                    }));
                row = row.child(if active { tile.bg(rgb(accent())) } else { fx::hover_bg(tile, format!("st-bm-{m}"), None, PANEL_HI, true) });
            }
            grid = grid.child(row);
        }
        grid
    } else {
        let fx_items: [(u8, &'static str, &'static str); 7] = [
            (0, "Off", glyph::FX_OFF),
            (1, "Rainbow", glyph::FX_CYCLE),
            (2, "Dual Wave", glyph::FX_WAVE),
            (3, "Breathing", glyph::FX_BREATH),
            (4, "Reactive", glyph::FX_REACTIVE),
            (5, "Shockwave", glyph::FX_WAVE),
            (6, "RT Glow", glyph::FX_REACTIVE),
        ];
        let mut grid = div().flex().flex_col().gap(px(6.)).w_full();
        for chunk in fx_items.chunks(2) {
            let mut row = div().flex().gap(px(6.)).w_full();
            for &(t, lbl, ic) in chunk {
                let active = layer.fx_type == t;
                let tile = div()
                    .id(("st-fx", t as usize))
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_1()
                    .min_w_0()
                    .h(px(36.))
                    .px_3()
                    .rounded_lg()
                    .cursor_pointer()
                    .child(icon(ic).size(px(16.)).text_color(rgb(if active { on_accent() } else { BODY })))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                            .text_color(rgb(if active { on_accent() } else { TEXT }))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(lbl),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.busy() {
                            let mut next = layer;
                            next.fx_type = t;
                            if t != 0 && next.opacity == 0 {
                                next.opacity = 255;
                            }
                            if t != 0 && next.speed == 0 {
                                next.speed = 96;
                            }
                            if t != 0 && next.width == 0 {
                                next.width = 128;
                            }
                            if t != 0 && next.color_a == RgbColor::new(0, 0, 0) && next.color_b == RgbColor::new(0, 0, 0) {
                                next.color_a = RgbColor::from_u32(0xFF_C4_00);
                                next.color_b = RgbColor::from_u32(0xFF_FF_FF);
                            }
                            if t != 0 && t != 1 {
                                this.libhmk_select_color_slot(LibhmkColorSlot::LayerA);
                            }
                            this.libhmk_update_layer(slot_idx_u8, next, cx);
                        }
                    }));
                row = row.child(if active { tile.bg(rgb(accent())) } else { fx::hover_bg(tile, format!("st-fx-{t}"), None, PANEL_HI, true) });
            }
            if chunk.len() == 1 {
                row = row.child(div().flex_1().min_w_0());
            }
            grid = grid.child(row);
        }
        grid
    };

    let col_selection = div()
        .flex()
        .flex_col()
        .gap_2()
        .flex_1()
        .min_w_0()
        .child(caps_label("EFFECT SELECTION"))
        .child(div().w_full().flex_1().p_3().rounded_xl().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE)).child(sel_box));

    // Col 3: EFFECT PARAMETERS
    let mut params_box = div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .flex_1()
        .p_3()
        .rounded_xl()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(LINE_SUBTLE));

    if editing_base {
        match rgb_st.base_mode {
            1 => {
                params_box = params_box
                    .child(color_chip_btn(
                        ("st-chip-ba", 0),
                        "Base Colour",
                        rgb_st.base_color_a,
                        app.libhmk_color_slot == LibhmkColorSlot::BaseA,
                        |this, cx| {
                            this.libhmk_select_color_slot(LibhmkColorSlot::BaseA);
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(small_text("Pick any colour on the left."));
            }
            2 => {
                let dir_rows = dir_grid_rows(
                    "st-bdir",
                    rgb_st.base_dir,
                    26.0,
                    11.0,
                    move |this, d, cx| {
                        let mut next = rgb_st;
                        next.base_dir = d;
                        next.preset_id = 0xFF;
                        this.libhmk_update_rgb(next, cx);
                    },
                    cx,
                );
                params_box = params_box
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .w_full()
                            .child(
                                color_chip_btn(
                                    ("st-chip-ga", 0),
                                    "Start A",
                                    rgb_st.base_color_a,
                                    app.libhmk_color_slot == LibhmkColorSlot::BaseA,
                                    |this, cx| {
                                        this.libhmk_select_color_slot(LibhmkColorSlot::BaseA);
                                        cx.notify();
                                    },
                                    cx,
                                )
                                .flex_1(),
                            )
                            .child(
                                color_chip_btn(
                                    ("st-chip-gb", 1),
                                    "End B",
                                    rgb_st.base_color_b,
                                    app.libhmk_color_slot == LibhmkColorSlot::BaseB,
                                    |this, cx| {
                                        this.libhmk_select_color_slot(LibhmkColorSlot::BaseB);
                                        cx.notify();
                                    },
                                    cx,
                                )
                                .flex_1(),
                            ),
                    )
                    .child(caps_label("DIRECTION"))
                    .child(dir_rows);
            }
            3 => {
                params_box = params_box
                    .child(color_chip_btn(
                        ("st-chip-br", 0),
                        "Brush",
                        app.libhmk_paint_color,
                        app.libhmk_color_slot == LibhmkColorSlot::PaintBrush,
                        |this, cx| {
                            this.libhmk_select_color_slot(LibhmkColorSlot::PaintBrush);
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(small_text("Select keys above and pick a colour on the left to paint."));
            }
            _ => {
                params_box = params_box
                    .items_center()
                    .justify_center()
                    .child(small_text("Select an effect to configure it."));
            }
        }
    } else if layer.fx_type != 0 {
        let needs_dir = matches!(layer.fx_type, 1 | 2 | 5);
        let uses_colors = layer.fx_type != 1;
        let (lbl_a, lbl_b) = if layer.fx_type == 6 {
            ("Touch A", "Bottom B")
        } else {
            ("Colour A", "Colour B")
        };

        let blend_row = div().flex().gap(px(4.)).w_full().children(RGB_BLEND_MODES.iter().map(|&(b, lbl)| {
            let on = layer.blend == b;
            div()
                .id(("st-bl", b as usize))
                .flex_1()
                .h(px(26.))
                .rounded_sm()
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgb(if on { accent() } else { PANEL }))
                .text_size(px(11.))
                .font_weight(if on { FontWeight::BOLD } else { FontWeight::NORMAL })
                .text_color(rgb(if on { on_accent() } else { BODY }))
                .whitespace_nowrap()
                .child(lbl)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.busy() {
                        let mut next = layer;
                        next.blend = b;
                        this.libhmk_update_layer(slot_idx_u8, next, cx);
                    }
                }))
        }));

        let slider_row = |label: &'static str, f: LibhmkField, cx: &mut Cx| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(div().flex_none().w(px(48.)).text_size(px(11.5)).text_color(rgb(BODY)).child(label))
                .child(libhmk_slider(app, f, false, 110.0, !busy, cx))
                .child(libhmk_compact_pct_box(app, f, PANEL, !busy, cx))
        };

        params_box = params_box
            .child(caps_label("BLEND"))
            .child(blend_row)
            .child(slider_row("Opacity", LibhmkField::LayerOpacity, cx))
            .child(slider_row("Speed", LibhmkField::LayerSpeed, cx))
            .child(slider_row("Width", LibhmkField::LayerWidth, cx));

        if needs_dir {
            let dir_rows = dir_grid_rows(
                "st-ldir",
                layer.dir,
                24.0,
                10.5,
                move |this, d, cx| {
                    let mut next = layer;
                    next.dir = d;
                    this.libhmk_update_layer(slot_idx_u8, next, cx);
                },
                cx,
            );
            params_box = params_box.child(dir_rows);
        }

        if uses_colors {
            params_box = params_box.child(
                div()
                    .flex()
                    .gap_2()
                    .w_full()
                    .child(
                        color_chip_btn(
                            ("st-chip-la", slot),
                            lbl_a,
                            layer.color_a,
                            app.libhmk_color_slot == LibhmkColorSlot::LayerA,
                            |this, cx| {
                                this.libhmk_select_color_slot(LibhmkColorSlot::LayerA);
                                cx.notify();
                            },
                            cx,
                        )
                        .flex_1(),
                    )
                    .child(
                        color_chip_btn(
                            ("st-chip-lb", slot),
                            lbl_b,
                            layer.color_b,
                            app.libhmk_color_slot == LibhmkColorSlot::LayerB,
                            |this, cx| {
                                this.libhmk_select_color_slot(LibhmkColorSlot::LayerB);
                                cx.notify();
                            },
                            cx,
                        )
                        .flex_1(),
                    ),
            );
        }
    } else {
        params_box = params_box
            .items_center()
            .justify_center()
            .child(small_text("Select an effect to configure it."));
    }

    let col_params = div()
        .flex()
        .flex_col()
        .gap_2()
        .flex_1()
        .min_w_0()
        .child(caps_label("EFFECT PARAMETERS"))
        .child(params_box);

    let right_card = card()
        .flex_1()
        .min_w_0()
        .min_h(px(0.))
        .p_4()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(card_title("Effects", false, true).child(help(app, cx, Topic::LayeredRgb, 0)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(help(app, cx, Topic::TachyonMode, 0))
                        .child(
                            div()
                                .id("st-tachyon")
                                .flex()
                                .items_center()
                                .gap_2()
                                .cursor_pointer()
                                .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child("Tachyon"))
                                .child(toggle(Some(rgb_st.tachyon_mode), !busy))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if !this.busy() {
                                        let mut next = rgb_st;
                                        next.tachyon_mode = !next.tachyon_mode;
                                        next.preset_id = 0xFF;
                                        this.libhmk_update_rgb(next, cx);
                                    }
                                })),
                        ),
                ),
        )
        // Top row: PRESETS dropdown | GLOBAL BRIGHTNESS slider
        .child(
            div()
                .flex()
                .items_end()
                .gap_5()
                .w_full()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .flex_1()
                        .max_w(px(320.))
                        .child(caps_label("PRESETS"))
                        .child(preset_trigger),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .flex_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .child(caps_label("GLOBAL BRIGHTNESS"))
                                        .child(help(app, cx, Topic::BrightnessCap, 0)),
                                )
                                .child(
                                    div()
                                        .id("st-unlock")
                                        .cursor_pointer()
                                        .child(if rgb_st.brightness_unlock {
                                            status_pill("100% unlocked", WARN, WARN_BG, WARN_BORDER).font_family(MONO_FONT)
                                        } else {
                                            status_pill("70% cap", OK, OK_BG, OK_BORDER).font_family(MONO_FONT)
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if !this.busy() {
                                                let mut next = rgb_st;
                                                next.brightness_unlock = !next.brightness_unlock;
                                                if !next.brightness_unlock && next.brightness > RGB_SOFT_CAP {
                                                    next.brightness = RGB_SOFT_CAP;
                                                }
                                                this.libhmk_update_rgb(next, cx);
                                            }
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .h(px(36.))
                                .child(libhmk_slider(app, LibhmkField::RgbBrightness, false, 180.0, !busy, cx))
                                .child(libhmk_compact_pct_box(app, LibhmkField::RgbBrightness, FIELD, !busy, cx)),
                        ),
                ),
        )
        // Bottom 3-column studio
        .child(
            div()
                .flex()
                .gap_3()
                .w_full()
                .flex_1()
                .child(col_layers)
                .child(col_selection)
                .child(col_params),
        );

    div()
        .flex()
        .items_start()
        .gap_4()
        .w_full()
        .child(left_card)
        .child(right_card)
}

// ---------------------------------------------------------------- Remap, Gamepad & Macros

fn remap_tab_switch(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    div()
        .flex()
        .w_full()
        .p(px(3.))
        .rounded_md()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(LINE_SUBTLE))
        .children([("hmk-rtab-0", "Keys", 0u8), ("hmk-rtab-1", "Gamepad", 1), ("hmk-rtab-2", "Macros", 2)].map(
            |(id, label, tab)| {
                let on = app.libhmk_remap_subtab == tab;
                div()
                    .id(id)
                    .flex_1()
                    .flex()
                    .justify_center()
                    .py(px(5.))
                    .rounded_sm()
                    .text_size(px(13.))
                    .cursor_pointer()
                    .when(on, |d| d.bg(rgb(accent())).text_color(rgb(on_accent())).font_weight(FontWeight::SEMIBOLD))
                    .when(!on, |d| d.text_color(rgb(MUTED)).hover(|s| s.text_color(rgb(TEXT))))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.libhmk_remap_subtab = tab;
                        this.libhmk_remap_search_active = false;
                        this.libhmk_clear_drag();
                        this.sync_live();
                        cx.notify();
                    }))
            },
        ))
}

pub fn remap_page(app: &Leiifa, cx: &mut Cx) -> Div {
    let Some(st) = &app.libhmk else {
        return loading_card("Remap", app, cx);
    };
    let sel = app.selected_libhmk_keys();

    let (left_body, right_card) = match app.libhmk_remap_subtab {
        1 => (remap_gamepad_left(app, st, &sel, cx), remap_gamepad_right(app, st, &sel, cx)),
        2 => (remap_macros_left(app, st, &sel, cx), remap_macros_right(app, cx)),
        _ => (remap_keys_left(app, st, &sel, cx), remap_keys_right(app, st, &sel, cx)),
    };

    let left_card = hmk_card()
        .flex_none()
        .flex_basis(px(344.))
        .w(px(344.))
        .min_h(px(340.))
        .gap_3()
        .child(remap_tab_switch(app, cx))
        .child(left_body);

    div()
        .flex()
        .items_start()
        .gap_3()
        .w_full()
        .child(left_card)
        .child(right_card)
}

/// Build one of the 7 61-key Remap Presets for Custom `libhmk`.
fn build_remap_preset(id: u8) -> [u8; NUM_KEYS] {
    // Standard ANSI 60% QWERTY (libhmk keycodes: A=0x02..Z=0x1B, 1=0x1C..0=0x25)
    let mut km: [u8; NUM_KEYS] = [
        // Row 0: Esc, 1..0, -, =, Bksp
        0x27, 0x1C, 0x1D, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x2B, 0x2C, 0x28,
        // Row 1: Tab, Q..P, [, ], \
        0x29, 0x12, 0x18, 0x06, 0x13, 0x15, 0x1A, 0x16, 0x0A, 0x10, 0x11, 0x2D, 0x2E, 0x2F,
        // Row 2: Caps, A..L, ;, ', Enter
        0x37, 0x02, 0x14, 0x05, 0x07, 0x08, 0x09, 0x0B, 0x0C, 0x0D, 0x31, 0x32, 0x26,
        // Row 3: LShift, Z..M, ,, ., /, RShift
        0x7C, 0x1B, 0x19, 0x04, 0x17, 0x03, 0x0F, 0x0E, 0x34, 0x35, 0x36, 0x80,
        // Row 4: LCtrl, LWin, LAlt, Space, RAlt, Menu, RCtrl, Fn L1
        0x7B, 0x7E, 0x7D, 0x2A, 0x81, 0x63, 0x7F, 0xC1,
    ];
    match id {
        0 => km, // Default (ANSI QWERTY)
        1 => {
            // Function Layer preset (all Transparent + F1-F12, Arrows, Nav, Media, Profile Swap)
            let mut f = [0x01u8; NUM_KEYS];
            f[0] = 0x33; // Esc -> `
            for i in 0..12 {
                f[1 + i] = 0x38 + i as u8; // 1..= -> F1..F12
            }
            f[13] = 0x4A; // Bksp -> Del
            f[16] = 0x50; // W -> Up
            f[29] = 0x4E; // A -> Left
            f[30] = 0x4F; // S -> Down
            f[31] = 0x4D; // D -> Right
            f[21] = 0x49; // U -> PgUp
            f[22] = 0x50; // I -> Up
            f[23] = 0x4C; // O -> PgDn
            f[24] = 0x44; // P -> PrtSc
            f[34] = 0x48; // H -> Home
            f[35] = 0x4E; // J -> Left
            f[36] = 0x4F; // K -> Down
            f[37] = 0x4D; // L -> Right
            f[47] = 0x4B; // N -> End
            f[48] = 0x86; // M -> Mute
            f[49] = 0x88; // , -> Vol-
            f[50] = 0x87; // . -> Vol+
            f[38] = 0x8A; // ; -> Prev
            f[39] = 0x8C; // ' -> Play/Pause
            f[40] = 0xD2; // Enter -> Prof Swap
            f[52] = 0x50; // RShift -> Up
            f[57] = 0x4E; // RAlt -> Left
            f[58] = 0x4F; // Menu -> Down
            f[59] = 0x4D; // RCtrl -> Right
            f
        }
        2 => {
            // Dvorak
            km[11] = 0x2D; km[12] = 0x2E; // - = -> [ ]
            let r1 = [0x32, 0x34, 0x35, 0x11, 0x1A, 0x07, 0x08, 0x04, 0x13, 0x0D, 0x36, 0x2C]; // ' , . P Y F G C R L / =
            km[15..27].copy_from_slice(&r1);
            let r2 = [0x02, 0x10, 0x06, 0x16, 0x0A, 0x05, 0x09, 0x15, 0x0F, 0x14, 0x2B]; // A O E U I D H T N S -
            km[29..40].copy_from_slice(&r2);
            let r3 = [0x31, 0x12, 0x0B, 0x0C, 0x19, 0x03, 0x0E, 0x18, 0x17, 0x1B]; // ; Q J K X B M W V Z
            km[42..52].copy_from_slice(&r3);
            km
        }
        3 => {
            // Colemak
            km[28] = 0x28; // Caps -> Bksp
            let r1 = [0x12, 0x18, 0x07, 0x11, 0x08, 0x0B, 0x0D, 0x16, 0x1A, 0x31]; // Q W F P G J L U Y ;
            km[15..25].copy_from_slice(&r1);
            let r2 = [0x02, 0x13, 0x14, 0x15, 0x05, 0x09, 0x0F, 0x06, 0x0A, 0x10]; // A R S T D H N E I O
            km[29..39].copy_from_slice(&r2);
            let r3 = [0x1B, 0x19, 0x04, 0x17, 0x03, 0x0C, 0x0E]; // Z X C V B K M
            km[42..49].copy_from_slice(&r3);
            km
        }
        4 => {
            // Workman
            let r1 = [0x12, 0x05, 0x13, 0x18, 0x03, 0x0B, 0x07, 0x16, 0x11, 0x31]; // Q D R W B J F U P ;
            km[15..25].copy_from_slice(&r1);
            let r2 = [0x02, 0x14, 0x09, 0x15, 0x08, 0x1A, 0x0F, 0x06, 0x10, 0x0A]; // A S H T G Y N E O I
            km[29..39].copy_from_slice(&r2);
            let r3 = [0x1B, 0x19, 0x0E, 0x04, 0x17, 0x0C, 0x0D]; // Z X M C V K L
            km[42..49].copy_from_slice(&r3);
            km
        }
        5 => {
            // 1337 (Leetspeak)
            km[29] = 0x1F; // A -> 4
            km[46] = 0x23; // B -> 8
            km[17] = 0x1E; // E -> 3
            km[33] = 0x21; // G -> 6
            km[22] = 0x1C; // I -> 1
            km[37] = 0x1C; // L -> 1
            km[23] = 0x25; // O -> 0
            km[30] = 0x20; // S -> 5
            km[19] = 0x22; // T -> 7
            km[42] = 0x1D; // Z -> 2
            km
        }
        _ => {
            // ABC (Alphabetical across the 26 alpha slots)
            let slots: [usize; 26] = [
                15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
                29, 30, 31, 32, 33, 34, 35, 36, 37,
                42, 43, 44, 45, 46, 47, 48,
            ];
            for (i, &pos) in slots.iter().enumerate() {
                km[pos] = 0x02 + i as u8;
            }
            km
        }
    }
}

fn remap_keys_left(app: &Leiifa, st: &madctl::libhmk::LibhmkStatus, sel: &[u8], cx: &mut Cx) -> Div {
    let busy = app.busy();
    let prof = st.profile;
    let layer = (app.libhmk_layer as usize).min(NUM_LAYERS - 1);
    let cur_km = st.keymaps[layer];

    let mut box_el = div()
        .flex()
        .flex_col()
        .flex_auto()
        .gap_2()
        .w_full()
        .child(hmk_title("Remap keys", true).child(help(app, cx, Topic::Remap, 0)))
        .child(hmk_body(
            "Select keys above and click or drag a binding from the palette, or right-click a key to reset it.",
            true,
        ));

    if !sel.is_empty() {
        let summary = if sel.len() == 1 {
            let k = sel[0];
            format!("{}  →  {}", key_label(k), kc_name(cur_km[k as usize]))
        } else {
            format!("{} keys selected", sel.len())
        };
        let s1 = sel.to_vec();
        let s2 = sel.to_vec();
        box_el = box_el.child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .p(px(10.))
                .rounded_lg()
                .bg(rgb(FIELD))
                .border_1()
                .border_color(rgb(LINE_SUBTLE))
                .child(div().text_size(px(12.5)).font_weight(FontWeight::BOLD).text_color(rgb(accent())).child(summary))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .w_full()
                        .child(
                            button("hmk-rm-trns", "Transparent", !busy)
                                .flex_1()
                                .justify_center()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if !this.busy() {
                                        let mut next = cur_km;
                                        for &k in &s1 {
                                            next[k as usize] = 0x01;
                                        }
                                        this.libhmk_set_keymap_layer(prof, layer as u8, next, cx);
                                    }
                                })),
                        )
                        .child(
                            button("hmk-rm-none", "Disable", !busy)
                                .flex_1()
                                .justify_center()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if !this.busy() {
                                        let mut next = cur_km;
                                        for &k in &s2 {
                                            next[k as usize] = 0x00;
                                        }
                                        this.libhmk_set_keymap_layer(prof, layer as u8, next, cx);
                                    }
                                })),
                        ),
                ),
        );
    }

    // SELECT A PRESET 4x2 grid
    let presets: [(u8, &'static str, &'static str); 7] = [
        (0, "Default", glyph::PRESET_DEFAULT),
        (1, "Function", glyph::PRESET_FUNCTION),
        (2, "Dvorak", glyph::PRESET_DVORAK),
        (3, "Colemak", glyph::PRESET_COLEMAK),
        (4, "Workman", glyph::PRESET_WORKMAN),
        (5, "1337", glyph::PRESET_1337),
        (6, "ABC", glyph::PRESET_ABC),
    ];
    let mut preset_grid = div().flex().flex_col().gap(px(6.)).w_full();
    for chunk in presets.chunks(4) {
        let mut row = div().flex().gap(px(6.)).w_full();
        for &(pid, label, ic) in chunk {
            let fn_main_warn = pid == 1 && layer == 0;
            let fn_armed = fn_main_warn && app.libhmk_confirm_action.as_deref() == Some("preset-fn-main");
            let is_active = !fn_armed && cur_km == build_remap_preset(pid);
            let tile = div()
                .id(("hmk-rm-pre", pid as usize))
                .flex_1()
                .min_w_0()
                .h(px(64.))
                .rounded_lg()
                .border_1()
                .border_color(rgb(if fn_armed {
                    WARN_BORDER
                } else if is_active {
                    accent()
                } else {
                    LINE_SUBTLE
                }))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(4.))
                .when(!busy, |d| {
                    d.cursor_pointer().hover(|s| s.border_color(rgb(if fn_armed { WARN } else { accent() })))
                })
                .child(icon(ic).w(px(36.)).h(px(24.)).text_color(rgb(if fn_armed {
                    WARN
                } else if is_active {
                    accent()
                } else {
                    TEXT
                })))
                .child(
                    div()
                        .text_size(px(11.))
                        .font_weight(if fn_armed || is_active { FontWeight::BOLD } else { FontWeight::MEDIUM })
                        .text_color(rgb(if fn_armed {
                            WARN
                        } else if is_active {
                            TEXT
                        } else {
                            BODY
                        }))
                        .whitespace_nowrap()
                        .child(if fn_armed { "Confirm?" } else { label }),
                )
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.busy() {
                        if fn_main_warn && this.libhmk_confirm_action.as_deref() != Some("preset-fn-main") {
                            this.libhmk_confirm_action = Some("preset-fn-main".into());
                            this.toast(
                                false,
                                "Function preset on Main Layer",
                                vec!["This replaces normal typing keys on Main Layer. Click Function again to confirm, or switch to Fn Layer 1 first.".into()],
                                cx,
                            );
                            return;
                        }
                        this.libhmk_confirm_action = None;
                        let km = build_remap_preset(pid);
                        this.libhmk_set_keymap_layer(prof, layer as u8, km, cx);
                    }
                }));
            row = row.child(if fn_armed {
                tile.bg(rgb(WARN_BG))
            } else if is_active {
                tile.bg(gpui::rgba(accent_alpha(0x22)))
            } else {
                fx::hover_bg(tile, format!("hmk-rm-pre-{pid}"), Some(PANEL_HI), PANEL_HOVER, !busy)
            });
        }
        for _ in chunk.len()..4 {
            row = row.child(div().flex_1().min_w_0());
        }
        preset_grid = preset_grid.child(row);
    }

    box_el
        .child(div().pt_1().child(caps_label("SELECT A PRESET")))
        .child(preset_grid)
}

/// Keycode SVG icon for a `libhmk` keycode, if one exists.
fn keycode_svg_icon(code: u8) -> Option<&'static str> {
    Some(match code {
        0x50 => glyph::KEY_ARROW_UP,
        0x4F => glyph::KEY_ARROW_DOWN,
        0x4E => glyph::KEY_ARROW_LEFT,
        0x4D => glyph::KEY_ARROW_RIGHT,
        0x8C => glyph::KEY_MEDIA_PLAY,
        0x89 => glyph::KEY_MEDIA_NEXT,
        0x8A => glyph::KEY_MEDIA_PREV,
        0x8B => glyph::KEY_MEDIA_STOP,
        0x86 => glyph::KEY_VOL_MUTE,
        0x87 => glyph::KEY_VOL_UP,
        0x88 => glyph::KEY_VOL_DOWN,
        0x97 => glyph::KEY_BRIGHT_UP,
        0x98 => glyph::KEY_BRIGHT_DOWN,
        0x9B => glyph::KEY_MOUSE_L,
        0x9C => glyph::KEY_MOUSE_R,
        0x9D => glyph::KEY_MOUSE_M,
        0x9E => glyph::KEY_MOUSE_4,
        0x9F => glyph::KEY_MOUSE_5,
        _ => return None,
    })
}

/// Short crisp symbol prefix for navigation / modifier / special keys.
fn keycode_symbol_prefix(code: u8) -> Option<&'static str> {
    Some(match code {
        0x28 => "⌫",
        0x26 => "↵",
        0x29 => "⇥",
        0x37 => "⇪",
        0x7C | 0x80 => "⇧",
        0x7E | 0x82 => "⌘",
        0x00 => "⊘",
        0x01 => "▽",
        _ => return None,
    })
}

fn category_icon_badge(group_idx: usize) -> Div {
    let ic = match group_idx {
        0 => glyph::CAT_BASIC,
        1 => glyph::CAT_EXTENDED,
        2 => glyph::SETTINGS,
        3 => glyph::MEDIA,
        _ => glyph::PRESET_FUNCTION,
    };
    div()
        .size(px(22.))
        .flex_none()
        .rounded_sm()
        .bg(rgb(PANEL_HI))
        .border_1()
        .border_color(rgb(LINE_SUBTLE))
        .flex()
        .items_center()
        .justify_center()
        .child(icon(ic).size(px(13.)).text_color(rgb(BODY)))
}

fn key_button_content(code: u8, name: &'static str) -> AnyElement {
    if let Some(svg_path) = keycode_svg_icon(code) {
        let is_mouse = matches!(code, 0x9B..=0x9F);
        let short = match code {
            0x4D..=0x50 => "",
            0x8C => "Play",
            0x89 => "Next",
            0x8A => "Prev",
            0x8B => "Stop",
            0x86 => "Mute",
            0x87 => "Vol+",
            0x88 => "Vol-",
            0x97 => "Br+",
            0x98 => "Br-",
            0x9B => "M1",
            0x9C => "M2",
            0x9D => "M3",
            0x9E => "M4",
            0x9F => "M5",
            _ => name,
        };
        let ic = if is_mouse {
            icon(svg_path).w(px(12.)).h(px(17.)).text_color(rgb(TEXT))
        } else {
            icon(svg_path).w(px(18.)).h(px(14.)).text_color(rgb(TEXT))
        };
        if short.is_empty() {
            return ic.into_any_element();
        }
        return div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .child(ic)
            .child(div().text_size(px(11.)).text_color(rgb(BODY)).child(short))
            .into_any_element();
    }
    if let Some(sym) = keycode_symbol_prefix(code) {
        return div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(sym))
            .child(div().text_size(px(11.5)).text_color(rgb(TEXT)).child(name))
            .into_any_element();
    }
    div().child(name).into_any_element()
}

fn libhmk_kc_tags(code: u8) -> &'static str {
    match code {
        0x00 => "none disable clear empty",
        0x01 => "transparent inherit fallthrough clear",
        0x26 => "enter return",
        0x27 => "esc escape",
        0x28 => "backspace bksp delete",
        0x29 => "tab",
        0x2A => "space spacebar",
        0x2B => "minus dash underscore",
        0x2C => "equal plus",
        0x2D => "left bracket brace",
        0x2E => "right bracket brace",
        0x2F => "backslash pipe",
        0x31 => "semicolon colon",
        0x32 => "quote apostrophe",
        0x33 => "grave tilde backtick",
        0x34 => "comma",
        0x35 => "period dot",
        0x36 => "slash question",
        0x37 => "caps lock capslock",
        0x44 => "print screen screenshot prtsc",
        0x47 => "insert ins",
        0x48 => "home",
        0x49 => "page up pgup",
        0x4A => "delete del",
        0x4B => "end",
        0x4C => "page down pgdn",
        0x4D..=0x50 => "arrow direction",
        0x63 => "menu context app",
        0x7B | 0x7F => "control ctrl modifier",
        0x7C | 0x80 => "shift modifier",
        0x7D | 0x81 => "alt option modifier",
        0x7E | 0x82 => "win windows super gui command meta modifier",
        0x86..=0x88 => "volume audio sound",
        0x89..=0x8C => "media audio music track",
        0x97 | 0x98 => "brightness screen display",
        0x9B..=0x9F => "mouse click button",
        0xC1..=0xC3 | 0xD1 => "fn layer",
        0xC8..=0xCB | 0xD2 | 0xD3 => "profile switch",
        0xD0 => "lock key",
        _ => "",
    }
}

fn remap_keys_right(app: &Leiifa, st: &madctl::libhmk::LibhmkStatus, sel: &[u8], cx: &mut Cx) -> Div {
    let locked = app.busy() || app.calibrating();
    let prof = st.profile;
    let layer = (app.libhmk_layer as usize).min(NUM_LAYERS - 1);
    let can_bind = !locked && !sel.is_empty();
    let query = app.libhmk_remap_search.trim().to_ascii_lowercase();
    let searching = !query.is_empty();
    let search_focused = app.libhmk_remap_search_active;

    let search_bar = div()
        .id("hmk-rm-search")
        .flex()
        .items_center()
        .gap_2()
        .w_full()
        .h(px(36.))
        .px_3()
        .rounded_lg()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(if search_focused { accent() } else { LINE }))
        .cursor_text()
        .child(icon(glyph::SEARCH).size(px(15.)).text_color(rgb(if search_focused { accent() } else { MUTED })))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(13.))
                .text_color(rgb(if app.libhmk_remap_search.is_empty() && !search_focused { MUTED } else { TEXT }))
                .child(if search_focused {
                    if app.libhmk_remap_search.is_empty() {
                        "|".to_string()
                    } else {
                        format!("{}|", app.libhmk_remap_search)
                    }
                } else if app.libhmk_remap_search.is_empty() {
                    "Search bindings or drag onto any key…".to_string()
                } else {
                    app.libhmk_remap_search.clone()
                }),
        )
        .when(!app.libhmk_remap_search.is_empty(), |d| {
            d.child(
                div()
                    .id("hmk-rm-search-clr")
                    .size(px(20.))
                    .rounded_sm()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(PANEL_HI)))
                    .child(icon(glyph::CLOSE).size(px(13.)).text_color(rgb(MUTED)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.libhmk_remap_search.clear();
                            cx.notify();
                        }),
                    ),
            )
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.libhmk_remap_search_active = true;
                this.libhmk_num_editing = None;
                this.libhmk_hex_editing = None;
                this.libhmk_rgb_editing = None;
                cx.notify();
            }),
        );

    let mut groups_el = div()
        .id("hmk-kc-scroll")
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .max_h(px(340.))
        .overflow_y_scroll()
        .pr_1();

    let mut total_matches = 0usize;
    for (gi, &(gname, items)) in KEYCODE_GROUPS.iter().enumerate() {
        let filtered: Vec<(u8, &'static str)> = items
            .iter()
            .copied()
            .filter(|&(code, name)| {
                if !searching {
                    return true;
                }
                name.to_ascii_lowercase().contains(&query)
                    || libhmk_kc_tags(code).contains(&query)
                    || gname.to_ascii_lowercase().contains(&query)
            })
            .collect();
        if filtered.is_empty() {
            continue;
        }
        total_matches += filtered.len();
        let expanded = searching || app.libhmk_picker_open.get(gi).copied().unwrap_or(true);

        let header = div()
            .id(("hmk-kc-hdr", gi))
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .px_2()
            .py(px(5.))
            .rounded_md()
            .cursor_pointer()
            .child(category_icon_badge(gi))
            .child(div().flex_1().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(TEXT)).child(gname))
            .child(small_text(format!("{}", filtered.len())))
            .child(icon(if expanded { glyph::CHEV_UP } else { glyph::CHEV_DOWN }).size(px(15.)).text_color(rgb(MUTED)))
            .on_click(cx.listener(move |this, _, _, cx| {
                if gi < this.libhmk_picker_open.len() {
                    this.libhmk_picker_open[gi] = !this.libhmk_picker_open[gi];
                    cx.notify();
                }
            }));
        let header = fx::hover_bg(header, format!("hmk-kch-{gi}"), None, PANEL_HI, true);

        let mut sec_el = div()
            .flex()
            .flex_col()
            .gap(px(5.))
            .w_full()
            .when(gi > 0, |d| d.pt_1().border_t_1().border_color(rgb(LINE_SUBTLE)))
            .child(header);
        if expanded {
            let max_len = filtered.iter().map(|(_, n)| n.len()).max().unwrap_or(1);
            let cols = if max_len <= 2 { 10 } else if max_len <= 5 { 8 } else { 6 };
            let mut rows = div().flex().flex_col().gap(px(4.)).w_full();
            for (ri, chunk) in filtered.chunks(cols).enumerate() {
                let mut row = div().flex().gap(px(4.)).w_full();
                for (ci, &(code, name)) in chunk.iter().enumerate() {
                    let id_n = gi * 128 + ri * 16 + ci;
                    row = row.child(
                        div()
                            .id(("hmk-kc", id_n))
                            .flex_1()
                            .min_w_0()
                            .h(px(30.))
                            .px_1()
                            .rounded_md()
                            .bg(rgb(FIELD))
                            .border_1()
                            .border_color(rgb(LINE_SUBTLE))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(!locked, |d| d.cursor_pointer().hover(|s| s.border_color(rgb(accent())).bg(rgb(PANEL_HI))))
                            .when(!can_bind && !locked, |d| d.opacity(0.75))
                            .when(locked, |d| d.opacity(0.45))
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(TEXT))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(key_button_content(code, name))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                                    if !this.busy() && !this.calibrating() {
                                        this.libhmk_start_drag(LibhmkDragPayload::Keycode(code), e.position);
                                        cx.notify();
                                    }
                                }),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.busy() && !this.calibrating() {
                                    let sel_keys = this.selected_libhmk_keys();
                                    if !sel_keys.is_empty()
                                        && let Some(mut next) = this.libhmk.as_ref().map(|s| s.keymaps[layer])
                                    {
                                        for k in sel_keys {
                                            next[k as usize] = code;
                                        }
                                        this.libhmk_set_keymap_layer(prof, layer as u8, next, cx);
                                    }
                                }
                            })),
                    );
                }
                for _ in chunk.len()..cols {
                    row = row.child(div().flex_1().min_w_0());
                }
                rows = rows.child(row);
            }
            sec_el = sec_el.child(rows);
        }
        groups_el = groups_el.child(sec_el);
    }

    if total_matches == 0 {
        groups_el = groups_el.child(
            div()
                .py_6()
                .flex()
                .justify_center()
                .text_size(px(13.))
                .text_color(rgb(MUTED))
                .child(format!("No keys matching \"{}\"", app.libhmk_remap_search.trim())),
        );
    }

    hmk_card()
        .flex_1()
        .min_w_0()
        .min_h(px(340.))
        .gap_2()
        .child(search_bar)
        .child(groups_el)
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
    let y = if x <= p[0].0 {
        p[0].1
    } else if x >= p[3].0 {
        p[3].1
    } else {
        let mut out = p[3].1;
        for w in p.windows(2) {
            if x <= w[1].0 {
                let span = (w[1].0 - w[0].0).max(1.0);
                let t = ((x - w[0].0) / span).clamp(0.0, 1.0);
                out = w[0].1 + (w[1].1 - w[0].1) * t;
                break;
            }
        }
        out
    };
    (y / 255.0).clamp(0.0, 1.0)
}

/// Compute live `(ls_x, ls_y, rs_x, rs_y, lt, rt, max_analog_raw)` from live Hall readings.
fn compute_live_gamepad(
    app: &Leiifa,
    st: &madctl::libhmk::LibhmkStatus,
) -> (f32, f32, f32, f32, f32, f32, u8) {
    let Some(live) = &app.live else {
        return (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0);
    };
    let gp = st.gamepad_options;
    let mut ls_u = 0.0f32;
    let mut ls_d = 0.0f32;
    let mut ls_l = 0.0f32;
    let mut ls_r = 0.0f32;
    let mut rs_u = 0.0f32;
    let mut rs_d = 0.0f32;
    let mut rs_l = 0.0f32;
    let mut rs_r = 0.0f32;
    let mut lt = 0.0f32;
    let mut rt = 0.0f32;
    let mut max_raw = 0u8;

    for (led_idx, pk) in LAYOUT.iter().enumerate() {
        if led_idx >= NUM_KEYS {
            break;
        }
        let bid = st.gamepad_buttons[led_idx];
        if !(16..=25).contains(&bid) {
            continue;
        }
        let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
        let raw = live.get(m_idx).map(|k| k.status).unwrap_or(0);
        if raw > max_raw {
            max_raw = raw;
        }
        let v = eval_analog_curve(raw, &gp.analog_curve);
        match bid {
            16 => ls_u = ls_u.max(v),
            17 => ls_d = ls_d.max(v),
            18 => ls_l = ls_l.max(v),
            19 => ls_r = ls_r.max(v),
            20 => rs_u = rs_u.max(v),
            21 => rs_d = rs_d.max(v),
            22 => rs_l = rs_l.max(v),
            23 => rs_r = rs_r.max(v),
            24 => lt = lt.max(v),
            25 => rt = rt.max(v),
            _ => {}
        }
    }

    let resolve_axis = |pos: f32, neg: f32| -> f32 {
        if gp.snappy_joystick && pos > 0.01 && neg > 0.01 {
            if pos >= neg { pos } else { -neg }
        } else {
            (pos - neg).clamp(-1.0, 1.0)
        }
    };
    let clamp_stick = |x: f32, y: f32| -> (f32, f32) {
        if gp.square_joystick {
            (x.clamp(-1.0, 1.0), y.clamp(-1.0, 1.0))
        } else {
            let mag = (x * x + y * y).sqrt();
            if mag > 1.0 { (x / mag, y / mag) } else { (x, y) }
        }
    };

    let (lx, ly) = clamp_stick(resolve_axis(ls_r, ls_l), resolve_axis(ls_u, ls_d));
    let (rx, ry) = clamp_stick(resolve_axis(rs_r, rs_l), resolve_axis(rs_u, rs_d));
    (lx, ly, rx, ry, lt, rt, max_raw)
}

fn stick_pad(title: &'static str, x: f32, y: f32, square: bool) -> Div {
    let active = x.abs() > 0.02 || y.abs() > 0.02;
    let px_f = ((x + 1.0) * 0.5).clamp(0.0, 1.0);
    let py_f = ((1.0 - y) * 0.5).clamp(0.0, 1.0);
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.))
        .child(caps_label(title))
        .child(
            div()
                .relative()
                .size(px(82.))
                .map(|d| if square { d.rounded_lg() } else { d.rounded_full() })
                .bg(if active { hex_hsla(accent(), 0.08) } else { rgb(FIELD).into() })
                .border_1()
                .border_color(rgb(if active { accent() } else { LINE }))
                .child(div().absolute().left_0().right_0().top(relative(0.5)).h(px(1.)).bg(rgb(LINE_SUBTLE)))
                .child(div().absolute().top_0().bottom_0().left(relative(0.5)).w(px(1.)).bg(rgb(LINE_SUBTLE)))
                .child(
                    div()
                        .absolute()
                        .left(relative(0.5))
                        .top(relative(0.5))
                        .ml(px(-2.))
                        .mt(px(-2.))
                        .size(px(4.))
                        .rounded_full()
                        .bg(rgb(LINE)),
                )
                .child(
                    div()
                        .absolute()
                        .left(relative(px_f))
                        .top(relative(py_f))
                        .ml(px(-6.))
                        .mt(px(-6.))
                        .size(px(12.))
                        .rounded_full()
                        .bg(rgb(if active { accent() } else { MUTED }))
                        .border_2()
                        .border_color(rgb(SURFACE_CHROME)),
                ),
        )
        .child(
            div()
                .font_family(MONO_FONT)
                .text_size(px(10.5))
                .text_color(rgb(if active { TEXT } else { MUTED }))
                .whitespace_nowrap()
                .child(format!("{:+.2}, {:+.2}", x, y)),
        )
}

fn trigger_bar(label: &'static str, val: f32) -> Div {
    let pct = (val * 100.0).round() as u32;
    let active = val > 0.02;
    div()
        .flex()
        .items_center()
        .gap_2()
        .w_full()
        .child(
            div()
                .w(px(24.))
                .flex_none()
                .font_family(MONO_FONT)
                .text_size(px(11.))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(if active { TEXT } else { MUTED }))
                .child(label),
        )
        .child(
            div()
                .flex_1()
                .h(px(8.))
                .rounded_full()
                .bg(rgb(TRACK))
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(val.clamp(0.0, 1.0)))
                        .rounded_full()
                        .bg(rgb(if active { accent() } else { FAINT })),
                ),
        )
        .child(
            div()
                .w(px(38.))
                .flex_none()
                .flex()
                .justify_end()
                .font_family(MONO_FONT)
                .text_size(px(11.))
                .text_color(rgb(if active { TEXT } else { MUTED }))
                .whitespace_nowrap()
                .child(format!("{pct}%")),
        )
}

fn remap_gamepad_left(app: &Leiifa, st: &madctl::libhmk::LibhmkStatus, _sel: &[u8], cx: &mut Cx) -> Div {
    let busy = app.busy();
    let locked = busy || app.calibrating();
    let prof = st.profile;
    let opts = st.options;
    let gp = st.gamepad_options;
    let bound_count = st.gamepad_buttons.iter().filter(|&&b| b != 0).count();
    let (lx, ly, rx, ry, lt, rt, _) = compute_live_gamepad(app, st);

    let opt_row = |id: &'static str,
                   title: &'static str,
                   on: bool,
                   divider: bool,
                   mut next_gp: madctl::libhmk::GamepadOptions,
                   set: fn(&mut madctl::libhmk::GamepadOptions, bool),
                   cx: &mut Cx| {
        set(&mut next_gp, !on);
        div()
            .id(id)
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .py(px(7.))
            .when(divider, |d| d.border_b_1().border_color(rgb(LINE_SUBTLE)))
            .when(!busy, |d| d.cursor_pointer().hover(|s| s.text_color(rgb(TEXT))))
            .text_size(px(12.5))
            .text_color(rgb(if on { TEXT } else { BODY }))
            .child(div().whitespace_nowrap().child(title))
            .child(toggle(Some(on), !busy))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.busy() {
                    this.libhmk_set_gamepad_options(prof, next_gp, cx);
                }
            }))
    };

    div()
        .flex()
        .flex_col()
        .flex_auto()
        .gap_3()
        .w_full()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(card_title("Enable Gamepad", false, true).child(help(app, cx, Topic::GamepadAnalog, 0)))
                .child(
                    div()
                        .id("hmk-gp-master")
                        .when(!busy, |d| d.cursor_pointer())
                        .child(toggle(Some(opts.xinput_enabled), !busy))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.busy() {
                                let mut next = opts;
                                next.xinput_enabled = !next.xinput_enabled;
                                this.libhmk_update_options(next, cx);
                            }
                        })),
                ),
        )
        .child(hmk_body(
            "Map magnetic key travel to analog Xbox sticks and triggers. Right-click any key above to clear it.",
            true,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .px_3()
                .py(px(2.))
                .rounded_lg()
                .bg(rgb(SURFACE_CHROME))
                .border_1()
                .border_color(rgb(LINE_SUBTLE))
                .child(opt_row("hmk-gp-kb", "Enable keyboard keys", gp.keyboard_enabled, true, gp, |g, v| g.keyboard_enabled = v, cx))
                .child(opt_row("hmk-gp-ov", "Override mapped keys", gp.gamepad_override, true, gp, |g, v| g.gamepad_override = v, cx))
                .child(opt_row("hmk-gp-sq", "Square joystick", gp.square_joystick, true, gp, |g, v| g.square_joystick = v, cx))
                .child(opt_row("hmk-gp-sn", "Snappy opposing axes", gp.snappy_joystick, false, gp, |g, v| g.snappy_joystick = v, cx)),
        )
        // Live Joystick & Trigger Tester
        .child(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .w_full()
                .p_3()
                .rounded_lg()
                .bg(rgb(SURFACE_CHROME))
                .border_1()
                .border_color(rgb(LINE_SUBTLE))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(caps_label("LIVE JOYSTICK TESTER"))
                        .child(if app.live.is_some() {
                            status_pill("Live", OK, OK_BG, OK_BORDER)
                        } else {
                            status_pill("Idle", MUTED, FIELD, LINE_SUBTLE)
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_around()
                        .w_full()
                        .py(px(2.))
                        .child(stick_pad("LEFT STICK", lx, ly, gp.square_joystick))
                        .child(stick_pad("RIGHT STICK", rx, ry, gp.square_joystick)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .w_full()
                        .pt_2()
                        .border_t_1()
                        .border_color(rgb(LINE_SUBTLE))
                        .child(trigger_bar("LT", lt))
                        .child(trigger_bar("RT", rt)),
                ),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .w_full()
                .child(
                    primary("hmk-gp-wasd", "WASD → Stick", !locked)
                        .flex_1()
                        .px_3()
                        .whitespace_nowrap()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.busy()
                                && !this.calibrating()
                                && let Some(mut next) = this.libhmk.as_ref().map(|s| s.gamepad_buttons)
                            {
                                next[16] = 16;
                                next[30] = 17;
                                next[29] = 18;
                                next[31] = 19;
                                next[15] = 24;
                                next[17] = 25;
                                this.libhmk_set_gamepad_buttons(prof, next, cx);
                            }
                        })),
                )
                .child(
                    button("hmk-gp-clr", "Clear all", !locked && bound_count > 0)
                        .flex_1()
                        .h(px(34.))
                        .px_3()
                        .whitespace_nowrap()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.busy() && !this.calibrating() && bound_count > 0 {
                                this.libhmk_set_gamepad_buttons(prof, [0u8; NUM_KEYS], cx);
                            }
                        })),
                ),
        )
}

fn remap_gamepad_right(app: &Leiifa, st: &madctl::libhmk::LibhmkStatus, sel: &[u8], cx: &mut Cx) -> Div {
    let locked = app.busy() || app.calibrating();
    let prof = st.profile;
    let can_bind = !locked && !sel.is_empty();
    let gp = st.gamepad_options;
    let curve = gp.analog_curve;
    let sel_pt = app.libhmk_curve_point.min(3);
    let (_, _, _, _, _, _, max_raw) = compute_live_gamepad(app, st);
    let bound_count = st.gamepad_buttons.iter().filter(|&&b| b != 0).count();
    let active_sel_bid = (sel.len() == 1)
        .then(|| st.gamepad_buttons[sel[0] as usize])
        .filter(|&b| b != 0);

    let face_dot = |bid: u8| -> Option<u32> {
        match bid {
            1 => Some(0x22c55e), // Xbox A (Green)
            2 => Some(0xef4444), // Xbox B (Red)
            3 => Some(0x3b82f6), // Xbox X (Blue)
            4 => Some(0xeab308), // Xbox Y (Amber)
            _ => None,
        }
    };

    let gp_tile = |bid: u8, prefix: Option<&'static str>, label: &'static str, analog: bool, cx: &mut Cx| {
        let is_bound = active_sel_bid == Some(bid);
        let is_clear = bid == 0;
        div()
            .id(("hmk-gp-b", bid as usize))
            .flex_1()
            .min_w_0()
            .h(px(34.))
            .px_2()
            .rounded_md()
            .bg(rgb(if is_bound { PANEL_HI } else { FIELD }))
            .border_1()
            .border_color(rgb(if is_bound { accent() } else { LINE_SUBTLE }))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .when(!locked, |d| {
                d.cursor_pointer().hover(|s| {
                    s.border_color(rgb(if is_clear { MUTED } else { accent() }))
                        .bg(rgb(PANEL_HI))
                })
            })
            .when(!can_bind && !locked, |d| d.opacity(0.82))
            .when(locked, |d| d.opacity(0.45))
            .map(|d| {
                if let Some(dot_col) = face_dot(bid) {
                    d.child(
                        div()
                            .size(px(10.))
                            .flex_none()
                            .rounded_full()
                            .bg(rgb(dot_col)),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(TEXT))
                            .whitespace_nowrap()
                            .child(label),
                    )
                } else {
                    d.when(analog, |el| {
                        el.child(
                            div()
                                .size(px(6.))
                                .flex_none()
                                .rounded_full()
                                .bg(rgb(if is_bound { accent() } else { MUTED })),
                        )
                    })
                    .when_some(prefix, |el, sym| {
                        el.child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(if is_bound { accent() } else { MUTED }))
                                .whitespace_nowrap()
                                .child(sym),
                        )
                    })
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(if is_bound { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                            .text_color(rgb(if is_clear { MUTED } else { TEXT }))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(label),
                    )
                }
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    if !this.busy() && !this.calibrating() {
                        this.libhmk_start_drag(LibhmkDragPayload::Gamepad(bid), e.position);
                        cx.notify();
                    }
                }),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.busy() && !this.calibrating() {
                    let sel_keys = this.selected_libhmk_keys();
                    if !sel_keys.is_empty()
                        && let Some(mut next) = this.libhmk.as_ref().map(|s| s.gamepad_buttons)
                    {
                        for k in sel_keys {
                            next[k as usize] = bid;
                        }
                        this.libhmk_set_gamepad_buttons(prof, next, cx);
                    }
                }
            }))
    };

    let gp_row = |items: &[(u8, Option<&'static str>, &'static str, bool)], cx: &mut Cx| {
        let mut row = div().flex().gap(px(6.)).w_full();
        for &(bid, prefix, label, analog) in items {
            row = row.child(gp_tile(bid, prefix, label, analog, cx));
        }
        row
    };

    let face_row = gp_row(
        &[
            (1, None, "A", false),
            (2, None, "B", false),
            (3, None, "X", false),
            (4, None, "Y", false),
        ],
        cx,
    );
    let dpad_row = gp_row(
        &[
            (5, Some("↑"), "D-Up", false),
            (6, Some("↓"), "D-Down", false),
            (7, Some("←"), "D-Left", false),
            (8, Some("→"), "D-Right", false),
        ],
        cx,
    );
    let shoulder_row = gp_row(
        &[
            (14, None, "LB", false),
            (15, None, "RB", false),
            (12, None, "L3 Click", false),
            (13, None, "R3 Click", false),
        ],
        cx,
    );
    let system_row = gp_row(
        &[
            (9, None, "Start", false),
            (10, None, "Back", false),
            (11, None, "Home", false),
            (0, Some("⊘"), "Clear", false),
        ],
        cx,
    );
    let ls_row = gp_row(
        &[
            (16, None, "L-Stick ↑", true),
            (17, None, "L-Stick ↓", true),
            (18, None, "L-Stick ←", true),
            (19, None, "L-Stick →", true),
        ],
        cx,
    );
    let rs_row = gp_row(
        &[
            (20, None, "R-Stick ↑", true),
            (21, None, "R-Stick ↓", true),
            (22, None, "R-Stick ←", true),
            (23, None, "R-Stick →", true),
        ],
        cx,
    );
    let trigger_row = gp_row(
        &[
            (24, None, "LT · Left Trigger", true),
            (25, None, "RT · Right Trigger", true),
        ],
        cx,
    );

    let bound_pill = if bound_count > 0 {
        status_pill(format!("{bound_count} bound"), accent(), PANEL_HI, LINE).font_family(MONO_FONT)
    } else {
        status_pill("None bound", MUTED, FIELD, LINE_SUBTLE)
    };

    let mapping_card = hmk_stacked_card()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(hmk_title("Controller Mapping", true))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .when(!sel.is_empty(), |d| {
                            d.child(status_pill(
                                if sel.len() == 1 {
                                    format!("Key {}", short_key_label(sel[0]))
                                } else {
                                    format!("{} keys", sel.len())
                                },
                                BODY,
                                FIELD,
                                LINE_SUBTLE,
                            ))
                        })
                        .child(bound_pill),
                ),
        )
        .child(hmk_body(
            "Select keys above and click a control, or drag any control onto a keycap.",
            true,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .w_full()
                .child(caps_label("FACE & D-PAD"))
                .child(face_row)
                .child(dpad_row),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .w_full()
                .pt_2()
                .border_t_1()
                .border_color(rgb(LINE_SUBTLE))
                .child(caps_label("SHOULDERS, STICKS & SYSTEM"))
                .child(shoulder_row)
                .child(system_row),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .w_full()
                .pt_2()
                .border_t_1()
                .border_color(rgb(LINE_SUBTLE))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(caps_label("ANALOG STICKS & TRIGGERS"))
                        .child(small_text("Uses response curve below")),
                )
                .child(ls_row)
                .child(rs_row)
                .child(trigger_row),
        );

    // Analog Response Curve Visualizer (48 vertical columns + unclipped control handles + presets + steppers)
    let curve_cols = (0..48usize).map(|ci| {
        let sample_x = ((ci as f32 + 0.5) / 48.0 * 255.0).round().clamp(0.0, 255.0) as u8;
        let out_y = eval_analog_curve(sample_x, &curve);
        let h_frac = out_y.clamp(0.015, 1.0);
        let lit = max_raw > 5 && sample_x <= max_raw;
        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .justify_end()
            .child(
                div()
                    .w_full()
                    .h(relative(h_frac))
                    .bg(if lit {
                        hex_hsla(accent(), 0.65)
                    } else {
                        hex_hsla(accent(), 0.22)
                    })
                    .border_t_2()
                    .border_color(rgb(accent())),
            )
    });

    let curve_dots = curve.iter().enumerate().map(|(pi, pt)| {
        let active = pi == sel_pt;
        let fx = (pt[0] as f32 / 255.0).clamp(0.0, 1.0);
        let fy = (1.0 - pt[1] as f32 / 255.0).clamp(0.0, 1.0);
        let sz = if active { 14.0 } else { 10.0 };
        let half = sz * 0.5;
        div()
            .id(("hmk-cv-dot", pi))
            .absolute()
            .left(relative(fx))
            .top(relative(fy))
            .ml(px(-half))
            .mt(px(-half))
            .size(px(sz))
            .rounded_full()
            .bg(rgb(if active { TEXT } else { accent() }))
            .border_2()
            .border_color(rgb(if active { accent() } else { SURFACE_CHROME }))
            .when(active, |d| d.shadow_md())
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.libhmk_curve_point = pi;
                cx.notify();
            }))
    });

    let curve_plot = div()
        .relative()
        .flex_1()
        .min_w_0()
        .h(px(136.))
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded_lg()
                .bg(rgb(SURFACE_CHROME))
                .border_1()
                .border_color(rgb(LINE))
                .overflow_hidden()
                // 25 / 50 / 75% reference grid
                .child(div().absolute().left_0().right_0().top(relative(0.25)).h(px(1.)).bg(rgb(LINE_SUBTLE)))
                .child(div().absolute().left_0().right_0().top(relative(0.50)).h(px(1.)).bg(rgb(LINE)))
                .child(div().absolute().left_0().right_0().top(relative(0.75)).h(px(1.)).bg(rgb(LINE_SUBTLE)))
                .child(div().absolute().top_0().bottom_0().left(relative(0.25)).w(px(1.)).bg(rgb(LINE_SUBTLE)))
                .child(div().absolute().top_0().bottom_0().left(relative(0.50)).w(px(1.)).bg(rgb(LINE)))
                .child(div().absolute().top_0().bottom_0().left(relative(0.75)).w(px(1.)).bg(rgb(LINE_SUBTLE)))
                // Curve fill
                .child(div().absolute().inset_0().flex().items_end().gap(px(1.)).children(curve_cols))
                // Live press travel cursor
                .when(max_raw > 5, |d| {
                    let lx = (max_raw as f32 / 255.0).clamp(0.0, 1.0);
                    d.child(div().absolute().top_0().bottom_0().left(relative(lx)).w(px(2.)).bg(rgb(TEXT)))
                }),
        )
        // Unclipped overlay so edge control handles (0% / 100%) stay crisp and whole
        .child(div().absolute().inset_0().children(curve_dots));

    let curve_graph = div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .w_full()
        .child(
            div()
                .flex()
                .items_start()
                .gap_2()
                .w_full()
                .child(
                    div()
                        .w(px(34.))
                        .h(px(136.))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .justify_between()
                        .items_end()
                        .py(px(2.))
                        .font_family(MONO_FONT)
                        .text_size(px(10.))
                        .text_color(rgb(MUTED))
                        .whitespace_nowrap()
                        .child("100%")
                        .child("50%")
                        .child("0%"),
                )
                .child(curve_plot),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pl(px(42.))
                .font_family(MONO_FONT)
                .text_size(px(10.))
                .text_color(rgb(MUTED))
                .child("0%")
                .child("KEY TRAVEL")
                .child("100%"),
        );

    let preset_row = div()
        .flex()
        .gap(px(4.))
        .w_full()
        .p(px(3.))
        .rounded_lg()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(LINE_SUBTLE))
        .children(ANALOG_CURVE_PRESETS.iter().enumerate().map(|(pi, &(lbl, preset_c))| {
            let on = curve == preset_c;
            div()
                .id(("hmk-cv-pre", pi))
                .flex_1()
                .min_w_0()
                .h(px(28.))
                .px_2()
                .rounded_md()
                .flex()
                .items_center()
                .justify_center()
                .when(on, |d| d.bg(rgb(accent())).text_color(rgb(on_accent())).font_weight(FontWeight::SEMIBOLD))
                .when(!on, |d| {
                    d.text_color(rgb(MUTED))
                        .font_weight(FontWeight::MEDIUM)
                        .when(!locked, |el| el.hover(|s| s.bg(rgb(PANEL_HI)).text_color(rgb(TEXT))))
                })
                .text_size(px(11.5))
                .when(!locked, |d| d.cursor_pointer())
                .whitespace_nowrap()
                .overflow_hidden()
                .child(lbl)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.busy() && !this.calibrating() {
                        let mut next = gp;
                        next.analog_curve = preset_c;
                        this.libhmk_set_gamepad_options(prof, next, cx);
                    }
                }))
        }));

    let pt_tabs = div()
        .flex()
        .gap(px(3.))
        .p(px(2.))
        .rounded_md()
        .bg(rgb(SURFACE_CHROME))
        .border_1()
        .border_color(rgb(LINE_SUBTLE))
        .children((0..4usize).map(|pi| {
            let on = pi == sel_pt;
            div()
                .id(("hmk-cv-pt", pi))
                .px(px(9.))
                .h(px(24.))
                .rounded_sm()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(on, |d| d.bg(rgb(accent())).text_color(rgb(on_accent())))
                .when(!on, |d| d.text_color(rgb(MUTED)).hover(|s| s.bg(rgb(PANEL_HI)).text_color(rgb(TEXT))))
                .font_family(MONO_FONT)
                .text_size(px(11.))
                .font_weight(FontWeight::BOLD)
                .child(format!("P{}", pi + 1))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.libhmk_curve_point = pi;
                    cx.notify();
                }))
        }));

    let cur_x = curve[sel_pt][0];
    let cur_y = curve[sel_pt][1];
    let min_x = if sel_pt == 0 { 0u8 } else { curve[sel_pt - 1][0].saturating_add(5) };
    let max_x = if sel_pt == 3 { 255u8 } else { curve[sel_pt + 1][0].saturating_sub(5) };
    let x_pct = (cur_x as f32 / 255.0 * 100.0).round() as u32;
    let y_pct = (cur_y as f32 / 255.0 * 100.0).round() as u32;

    let nudge_btn = |id: &'static str, lbl: &'static str, enabled: bool, next_c: [[u8; 2]; 4], cx: &mut Cx| {
        div()
            .id(id)
            .size(px(24.))
            .flex_none()
            .rounded_sm()
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(if enabled { LINE } else { LINE_SUBTLE }))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(13.))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(if enabled { TEXT } else { FAINT }))
            .when(enabled, |d| d.cursor_pointer().hover(|s| s.border_color(rgb(accent())).bg(rgb(PANEL_HI))))
            .child(lbl)
            .on_click(cx.listener(move |this, _, _, cx| {
                if enabled && !this.busy() && !this.calibrating() {
                    let mut next = gp;
                    next.analog_curve = next_c;
                    this.libhmk_set_gamepad_options(prof, next, cx);
                }
            }))
    };

    let mut c_x_dn = curve;
    c_x_dn[sel_pt][0] = cur_x.saturating_sub(8).max(min_x);
    let mut c_x_up = curve;
    c_x_up[sel_pt][0] = cur_x.saturating_add(8).min(max_x);
    let mut c_y_dn = curve;
    c_y_dn[sel_pt][1] = cur_y.saturating_sub(8);
    let mut c_y_up = curve;
    c_y_up[sel_pt][1] = cur_y.saturating_add(8);

    let live_readout = if max_raw > 5 {
        let in_pct = (max_raw as f32 / 255.0 * 100.0).round() as u32;
        let out_pct = (eval_analog_curve(max_raw, &curve) * 100.0).round() as u32;
        status_pill(format!("In {in_pct}% → Out {out_pct}%"), accent(), PANEL_HI, LINE)
            .font_family(MONO_FONT)
            .into_any_element()
    } else {
        small_text("Key Travel → Stick Output").into_any_element()
    };

    let stepper_group = |name: &'static str,
                         val_pct: u32,
                         dn_id: &'static str,
                         dn_en: bool,
                         dn_c: [[u8; 2]; 4],
                         up_id: &'static str,
                         up_en: bool,
                         up_c: [[u8; 2]; 4],
                         cx: &mut Cx| {
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(div().text_size(px(11.5)).font_weight(FontWeight::MEDIUM).text_color(rgb(MUTED)).child(name))
            .child(nudge_btn(dn_id, "−", dn_en, dn_c, cx))
            .child(
                div()
                    .w(px(36.))
                    .flex()
                    .justify_center()
                    .font_family(MONO_FONT)
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .whitespace_nowrap()
                    .child(format!("{val_pct}%")),
            )
            .child(nudge_btn(up_id, "+", up_en, up_c, cx))
    };

    let curve_card = hmk_stacked_card()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(hmk_title("Analog Response Curve", true).child(help(app, cx, Topic::GamepadAnalog, 2)))
                .child(live_readout),
        )
        .child(preset_row)
        .child(curve_graph)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .w_full()
                .px_3()
                .py_2()
                .rounded_lg()
                .bg(rgb(FIELD))
                .border_1()
                .border_color(rgb(LINE_SUBTLE))
                .child(pt_tabs)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_4()
                        .child(stepper_group(
                            "Travel",
                            x_pct,
                            "hmk-cv-xdn",
                            !locked && c_x_dn[sel_pt][0] != cur_x,
                            c_x_dn,
                            "hmk-cv-xup",
                            !locked && c_x_up[sel_pt][0] != cur_x,
                            c_x_up,
                            cx,
                        ))
                        .child(stepper_group(
                            "Output",
                            y_pct,
                            "hmk-cv-ydn",
                            !locked && c_y_dn[sel_pt][1] != cur_y,
                            c_y_dn,
                            "hmk-cv-yup",
                            !locked && c_y_up[sel_pt][1] != cur_y,
                            c_y_up,
                            cx,
                        )),
                ),
        );

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap_3()
        .child(mapping_card)
        .child(curve_card)
}

fn remap_macros_left(app: &Leiifa, st: &madctl::libhmk::LibhmkStatus, sel: &[u8], cx: &mut Cx) -> Div {
    let locked = app.busy() || app.calibrating();
    let layer = app.libhmk_layer.min(3);
    let used_nodes = st.macros.iter().filter(|n| n.action != 0).count();
    let frac = (used_nodes as f32 / NUM_MACRO_NODES as f32).clamp(0.0, 1.0);
    let can_save = !locked && sel.len() == 1 && !app.libhmk_macro_draft.is_empty();
    let target_key = sel.first().copied();

    // Currently bound macros on the active layer (click to load & edit, or trash to remove)
    let bound_macros: Vec<(usize, u8, u8)> = st
        .advanced_keys
        .iter()
        .enumerate()
        .filter_map(|(slot, ak)| {
            if ak.layer == layer
                && let AdvancedKeyData::Macro { head } = ak.data
            {
                Some((slot, ak.key, head))
            } else {
                None
            }
        })
        .collect();

    let bound_section = (!bound_macros.is_empty()).then(|| {
        let mut rows = div().id("hmk-bm-list").flex().flex_col().gap(px(4.)).w_full().max_h(px(120.)).overflow_y_scroll();
        for (slot, mkey, head) in bound_macros {
            let steps = read_macro_chain(&st.macros, head);
            let preview = if steps.is_empty() {
                "Empty".to_string()
            } else {
                let first: Vec<&str> = steps.iter().take(4).map(|(kc, _, _)| kc_name(*kc)).collect();
                if steps.len() > 4 {
                    format!("{} +{} ({} steps)", first.join(" → "), steps.len() - 4, steps.len())
                } else {
                    format!("{} ({} {})", first.join(" → "), steps.len(), if steps.len() == 1 { "step" } else { "steps" })
                }
            };
            let is_sel = target_key == Some(mkey);
            rows = rows.child(
                div()
                    .id(("hmk-bm-row", slot))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py(px(5.))
                    .rounded_md()
                    .bg(rgb(if is_sel { PANEL_HI } else { FIELD }))
                    .border_1()
                    .border_color(rgb(if is_sel { accent() } else { LINE_SUBTLE }))
                    .cursor_pointer()
                    .hover(|s| s.border_color(rgb(accent())))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(div().text_size(px(12.)).font_weight(FontWeight::BOLD).text_color(rgb(accent())).child(key_label(mkey)))
                                    .child(small_text("Click to edit")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgb(BODY))
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .child(preview),
                            ),
                    )
                    .child(
                        div()
                            .id(("hmk-bm-del", slot))
                            .flex_none()
                            .size(px(22.))
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(!locked, |d| d.cursor_pointer().hover(|s| s.bg(rgb(PANEL_HOVER))))
                            .child(icon(glyph::TRASH).size(px(12.)).text_color(rgb(if !locked { MUTED } else { FAINT })))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.busy() && !this.calibrating() {
                                    this.libhmk_delete_macro_slot(slot as u8, cx);
                                }
                            })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.libhmk_load_macro_for_edit(layer, mkey, head, cx);
                    })),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .w_full()
            .child(caps_label("BOUND MACROS ON THIS LAYER"))
            .child(rows)
    });

    let mut steps_list = div()
        .id("hmk-m-steps")
        .flex()
        .flex_col()
        .gap(px(5.))
        .w_full()
        .max_h(px(180.))
        .overflow_y_scroll();

    if app.libhmk_macro_draft.is_empty() {
        steps_list = steps_list.child(
            div()
                .p_3()
                .rounded_lg()
                .bg(rgb(FIELD))
                .border_1()
                .border_color(rgb(LINE_SUBTLE))
                .child(small_text("Click keys on the right to add steps, or click a bound macro above to edit it.")),
        );
    } else {
        for (i, &(kc, act, delay)) in app.libhmk_macro_draft.iter().enumerate() {
            let act_lbl = match act {
                1 => "Down",
                3 => "Up",
                _ => "Tap",
            };
            steps_list = steps_list.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_3()
                    .py(px(6.))
                    .rounded_md()
                    .bg(rgb(FIELD))
                    .border_1()
                    .border_color(rgb(LINE_SUBTLE))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_size(px(12.))
                            .child(div().text_color(rgb(MUTED)).child(format!("{}.", i + 1)))
                            .child(div().font_weight(FontWeight::BOLD).text_color(rgb(accent())).child(act_lbl))
                            .child(div().text_color(rgb(TEXT)).child(kc_name(kc)))
                            .child(div().font_family(MONO_FONT).text_color(rgb(MUTED)).child(format!("{delay} ms"))),
                    )
                    .child(
                        div()
                            .id(("hmk-m-del", i))
                            .cursor_pointer()
                            .px(px(4.))
                            .text_size(px(12.))
                            .text_color(rgb(MUTED))
                            .hover(|s| s.text_color(rgb(BAD)))
                            .child("×")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if i < this.libhmk_macro_draft.len() {
                                    this.libhmk_macro_draft.remove(i);
                                    cx.notify();
                                }
                            })),
                    ),
            );
        }
    }

    div()
        .flex()
        .flex_col()
        .flex_auto()
        .gap_2()
        .w_full()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(card_title("Macros", false, true).child(help(app, cx, Topic::Macros, 0)))
                .child(
                    status_pill(
                        format!("{used_nodes} / {NUM_MACRO_NODES}"),
                        if frac > 0.85 { WARN } else { MUTED },
                        if frac > 0.85 { WARN_BG } else { FIELD },
                        if frac > 0.85 { WARN_BORDER } else { LINE_SUBTLE },
                    )
                    .font_family(MONO_FONT),
                ),
        )
        .child(
            div()
                .w_full()
                .h(px(5.))
                .rounded_full()
                .bg(rgb(TRACK))
                .overflow_hidden()
                .child(div().h_full().w(relative(frac)).rounded_full().bg(rgb(if frac > 0.85 { WARN } else { accent() }))),
        )
        .children(bound_section)
        .child(caps_label("MACRO STEPS"))
        .child(steps_list)
        .child(div().flex_1())
        .child(
            div()
                .flex()
                .gap_2()
                .w_full()
                .child(
                    button("hmk-m-pop", "Undo", !app.libhmk_macro_draft.is_empty())
                        .flex_1()
                        .justify_center()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.libhmk_macro_draft.pop();
                            cx.notify();
                        })),
                )
                .child(
                    button("hmk-m-clr", "Clear", !app.libhmk_macro_draft.is_empty())
                        .flex_1()
                        .justify_center()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.libhmk_macro_draft.clear();
                            cx.notify();
                        })),
                ),
        )
        .child(
            primary(
                "hmk-m-save",
                &match target_key {
                    Some(k) => format!("Bind to {}", key_label(k)),
                    None => "Select 1 key above".to_string(),
                },
                can_save,
            )
            .flex()
            .justify_center()
            .w_full()
            .py(px(8.))
            .text_size(px(12.))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !can_save || this.busy() || this.calibrating() {
                    return;
                }
                if let Some(k) = target_key {
                    this.libhmk_bind_macro_draft(layer, k, cx);
                }
            })),
        )
}

fn remap_macros_right(app: &Leiifa, cx: &mut Cx) -> Div {
    let mode = app.libhmk_macro_mode;
    let delay = app.libhmk_macro_delay;

    let mode_bar = div()
        .flex()
        .gap_1()
        .p(px(3.))
        .rounded_md()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(LINE_SUBTLE))
        .children(
        [(2u8, "Tap"), (1, "Down"), (3, "Up")].into_iter().map(|(m, lbl)| {
            let on = mode == m;
            div()
                .id(("hmk-mmode", m as usize))
                .px_3()
                .py(px(4.))
                .rounded_sm()
                .cursor_pointer()
                .bg(rgb(if on { accent() } else { FIELD }))
                .text_size(px(12.))
                .font_weight(if on { FontWeight::BOLD } else { FontWeight::NORMAL })
                .text_color(rgb(if on { on_accent() } else { MUTED }))
                .child(lbl)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.libhmk_macro_mode = m;
                    cx.notify();
                }))
        }),
    );

    let delay_bar = div()
        .flex()
        .gap_1()
        .p(px(3.))
        .rounded_md()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(LINE_SUBTLE))
        .children(
        [10u16, 20, 50, 100].into_iter().map(|ms| {
            let on = delay == ms;
            div()
                .id(("hmk-mdel", ms as usize))
                .px_2()
                .py(px(4.))
                .rounded_sm()
                .cursor_pointer()
                .bg(rgb(if on { accent() } else { FIELD }))
                .font_family(MONO_FONT)
                .text_size(px(12.))
                .font_weight(if on { FontWeight::BOLD } else { FontWeight::NORMAL })
                .text_color(rgb(if on { on_accent() } else { MUTED }))
                .child(format!("{ms} ms"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.libhmk_macro_delay = ms;
                    cx.notify();
                }))
        }),
    );

    let mut groups_el = div()
        .id("hmk-m-keys")
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .max_h(px(290.))
        .overflow_y_scroll()
        .pr_1();

    for (gi, &(gname, items)) in KEYCODE_GROUPS.iter().take(4).enumerate() {
        let max_len = items.iter().map(|(_, n)| n.len()).max().unwrap_or(1);
        let cols = if max_len <= 2 { 10 } else if max_len <= 5 { 8 } else { 6 };
        let mut rows = div().flex().flex_col().gap(px(5.)).w_full();
        for (ri, chunk) in items.chunks(cols).enumerate() {
            let mut row = div().flex().gap(px(5.)).w_full();
            for (ci, &(code, name)) in chunk.iter().enumerate() {
                let id_n = gi * 128 + ri * 16 + ci;
                row = row.child(
                    div()
                        .id(("hmk-mk", id_n))
                        .flex_1()
                        .min_w_0()
                        .h(px(30.))
                        .px_1()
                        .rounded_md()
                        .bg(rgb(FIELD))
                        .border_1()
                        .border_color(rgb(LINE_SUBTLE))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.border_color(rgb(accent())).bg(rgb(PANEL_HI)))
                        .text_size(px(11.5))
                        .text_color(rgb(TEXT))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(key_button_content(code, name))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.libhmk_macro_draft.push((code, mode, delay));
                            cx.notify();
                        })),
                );
            }
            for _ in chunk.len()..cols {
                row = row.child(div().flex_1().min_w_0());
            }
            rows = rows.child(row);
        }
        groups_el = groups_el.child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .w_full()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(category_icon_badge(gi))
                        .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(BODY)).child(gname)),
                )
                .child(rows),
        );
    }

    hmk_card()
        .flex_1()
        .min_w_0()
        .min_h(px(340.))
        .gap_2()
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(hmk_title("Add Steps", true))
                .child(div().flex().items_center().gap_2().child(mode_bar).child(delay_bar)),
        )
        .child(groups_el)
}

// ---------------------------------------------------------------- Advanced Keys

fn key_readout_slot(label: &'static str, key: Option<u8>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(2.))
        .px_3()
        .py_2()
        .rounded_lg()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(if key.is_some() { accent() } else { LINE_SUBTLE }))
        .child(caps_label(label))
        .child(
            div()
                .text_size(px(14.))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(if key.is_some() { accent() } else { BODY }))
                .child(key.map_or_else(|| "Select key above".into(), |k| key_label(k).to_string())),
        )
}

fn fixed_choice_grid(
    prefix: &'static str,
    choices: &[(u8, &'static str)],
    cols: usize,
    selected_code: u8,
    on_pick: impl Fn(&mut Leiifa, u8, &mut Cx) + 'static + Copy,
    cx: &mut Cx,
) -> Div {
    let mut grid = div().flex().flex_col().gap(px(5.)).w_full();
    for (ri, chunk) in choices.chunks(cols).enumerate() {
        let mut row = div().flex().gap(px(5.)).w_full();
        for (ci, &(c, n)) in chunk.iter().enumerate() {
            let active = selected_code == c;
            row = row.child(
                div()
                    .id((prefix, ri * cols + ci))
                    .flex_1()
                    .min_w_0()
                    .h(px(30.))
                    .rounded_md()
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(rgb(if active { accent() } else { FIELD }))
                    .border_1()
                    .border_color(rgb(if active { accent() } else { LINE_SUBTLE }))
                    .text_size(px(12.))
                    .font_weight(if active { FontWeight::BOLD } else { FontWeight::NORMAL })
                    .text_color(rgb(if active { on_accent() } else { BODY }))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(n)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        on_pick(this, c, cx);
                    })),
            );
        }
        for _ in chunk.len()..cols {
            row = row.child(div().flex_1().min_w_0());
        }
        grid = grid.child(row);
    }
    grid
}

fn adv_type_icon_badge(svg_path: &'static str) -> Div {
    div()
        .size(px(38.))
        .flex_none()
        .rounded_lg()
        .bg(rgb(PANEL_HI))
        .border_1()
        .border_color(rgb(LINE))
        .flex()
        .items_center()
        .justify_center()
        .child(icon(svg_path).size(px(26.)).text_color(rgb(TEXT)))
}

pub fn advanced_page(app: &Leiifa, cx: &mut Cx) -> Div {
    let Some(st) = &app.libhmk else {
        return loading_card("Advanced Keys", app, cx);
    };
    let locked = app.busy() || app.calibrating();
    let prof = st.profile;
    let layer = app.libhmk_layer.min(3);
    let sel = app.selected_libhmk_keys();
    let aks = st.advanced_keys;

    let left_card = if !app.libhmk_adv_editing {
        let types: [(&'static str, &'static str, &'static str, &'static str, u8); 5] = [
            (
                "hmk-adv-rs",
                glyph::AK_RS,
                "Rappy Snappy",
                "Monitors 2 keys and activates whichever is pressed further.",
                0,
            ),
            (
                "hmk-adv-socd",
                glyph::AK_SOCD,
                "Snappy Tappy (SOCD)",
                "Resolves opposing keys based on your chosen priority.",
                1,
            ),
            (
                "hmk-adv-dks",
                glyph::AK_DKS,
                "Dynamic Keystroke (DKS)",
                "Up to 4 actions on a single key based on press depth.",
                2,
            ),
            (
                "hmk-adv-mt",
                glyph::AK_MT,
                "Mod Tap",
                "Hold the key for the first action or tap for the second.",
                3,
            ),
            (
                "hmk-adv-tgl",
                glyph::AK_TGL,
                "Toggle Key",
                "Lock an action on or off by tapping the key.",
                4,
            ),
        ];

        let tiles: Vec<_> = types.into_iter().map(|(id, svg_path, title, desc, kind)| {
            let tile = div()
                .id(id)
                .flex()
                .items_center()
                .gap_3()
                .w_full()
                .px_3()
                .py(px(8.))
                .rounded_lg()
                .border_1()
                .border_color(rgb(LINE_SUBTLE))
                .cursor_pointer()
                .hover(|s| s.border_color(rgb(accent())))
                .child(adv_type_icon_badge(svg_path))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .flex_1()
                        .min_w_0()
                        .child(div().text_size(px(14.)).font_weight(FontWeight::BOLD).text_color(rgb(TEXT)).child(title))
                        .child(div().text_size(px(12.)).line_height(px(16.)).text_color(rgb(MUTED)).child(desc)),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.libhmk_adv_kind = kind;
                    this.libhmk_adv_edit_slot = None;
                    this.libhmk_adv_editing = true;
                    cx.notify();
                }));
            fx::hover_bg(tile, format!("hmk-adv-t-{kind}"), Some(PANEL_HI), PANEL_HOVER, true)
        }).collect();

        hmk_card()
            .flex_1()
            .min_w_0()
            .min_h(px(340.))
            .gap_2()
            .child(hmk_title("Add Advanced Key", true).child(help(app, cx, Topic::Advanced, 0)))
            .child(hmk_body("Select an advanced key type below, or click any active binding on the right to edit it.", true))
            .child(div().flex().flex_col().gap(px(6.)).pt_1().w_full().children(tiles))
    } else {
        let ed_title = match app.libhmk_adv_kind {
            0 => "Rappy Snappy",
            1 => "Snappy Tappy (SOCD)",
            2 => "Dynamic Keystroke (DKS)",
            3 => "Mod Tap",
            _ => "Toggle Key",
        };
        let mut editor = div().flex().flex_col().gap_3().w_full();
        match app.libhmk_adv_kind {
            0 => {
                let ready = !locked && sel.len() == 2;
                let k1 = sel.first().copied();
                let k2 = sel.get(1).copied();
                editor = editor
                    .child(body_text("Select 2 keys on the keyboard above.", true))
                    .child(div().flex().gap_3().w_full().child(key_readout_slot("KEY 1", k1)).child(key_readout_slot("KEY 2", k2)))
                    .child(
                        primary(
                            "hmk-add-rs",
                            &match (k1, k2) {
                                (Some(a), Some(b)) => format!("Save: {} + {}", key_label(a), key_label(b)),
                                _ => "Select 2 keys above".into(),
                            },
                            ready,
                        )
                        .flex()
                        .justify_center()
                        .w_full()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !ready || this.busy() || this.calibrating() {
                                return;
                            }
                            if let (Some(a), Some(b)) = (k1, k2) {
                                let ak = AdvancedKey {
                                    layer,
                                    key: a,
                                    data: AdvancedKeyData::NullBind { secondary_key: b, behavior: 4, bottom_out_point: 0 },
                                };
                                if this.libhmk_save_advanced_key_clean(ak, cx) {
                                    this.libhmk_adv_editing = false;
                                }
                            }
                        })),
                    );
            }
            1 => {
                let ready = !locked && sel.len() == 2;
                let (k1, k2) = if app.libhmk_socd_swap && sel.len() == 2 {
                    (sel.get(1).copied(), sel.first().copied())
                } else {
                    (sel.first().copied(), sel.get(1).copied())
                };
                let mode = app.libhmk_socd_mode.min(4);
                let short_modes = [(0u8, "Last Input"), (1, "Key 1 Wins"), (2, "Key 2 Wins"), (3, "Neutral"), (4, "Depth")];
                let mode_row = div().flex().gap(px(5.)).w_full().children(short_modes.into_iter().map(|(m, lbl)| {
                    let on = mode == m;
                    div()
                        .id(("hmk-socd-m", m as usize))
                        .flex_1()
                        .h(px(30.))
                        .rounded_md()
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(rgb(if on { accent() } else { FIELD }))
                        .border_1()
                        .border_color(rgb(if on { accent() } else { LINE }))
                        .text_size(px(12.))
                        .font_weight(if on { FontWeight::BOLD } else { FontWeight::MEDIUM })
                        .text_color(rgb(if on { on_accent() } else { BODY }))
                        .whitespace_nowrap()
                        .child(lbl)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.libhmk_socd_mode = m;
                            cx.notify();
                        }))
                }));
                editor = editor
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .child(key_readout_slot("KEY 1", k1))
                            .child(
                                button("hmk-socd-swap", "↔", sel.len() == 2)
                                    .px_2()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if this.selected_libhmk_keys().len() == 2 {
                                            this.libhmk_socd_swap = !this.libhmk_socd_swap;
                                            cx.notify();
                                        }
                                    })),
                            )
                            .child(key_readout_slot("KEY 2", k2)),
                    )
                    .child(caps_label("PRIORITY MODE"))
                    .child(mode_row)
                    .child(
                        primary(
                            "hmk-add-socd",
                            &match (k1, k2) {
                                (Some(a), Some(b)) => format!("Save: {} + {}", key_label(a), key_label(b)),
                                _ => "Select 2 keys above".into(),
                            },
                            ready,
                        )
                        .flex()
                        .justify_center()
                        .w_full()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !ready || this.busy() || this.calibrating() {
                                return;
                            }
                            if let (Some(a), Some(b)) = (k1, k2) {
                                let ak = AdvancedKey {
                                    layer,
                                    key: a,
                                    data: AdvancedKeyData::NullBind { secondary_key: b, behavior: mode, bottom_out_point: 0 },
                                };
                                if this.libhmk_save_advanced_key_clean(ak, cx) {
                                    this.libhmk_adv_editing = false;
                                    this.libhmk_socd_swap = false;
                                }
                            }
                        })),
                    );
            }
            2 => {
                let ready = !locked && sel.len() == 1;
                let k1 = sel.first().copied();
                let kc_light = app.libhmk_dks_kc_light;
                let kc_deep = app.libhmk_dks_kc_deep;
                let bottom_mm = app.libhmk_dks_bottom_mm;
                let choices = [(0x18u8, "W"), (0x7C, "L-Shift"), (0x7B, "L-Ctrl"), (0x2A, "Space"), (0x06, "E"), (0x07, "F"), (0x13, "R"), (0x27, "Esc")];
                editor = editor
                    .child(key_readout_slot("TRIGGER KEY", k1))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(caps_label("LIGHT PRESS"))
                            .child(chip(kc_name(kc_light))),
                    )
                    .child(fixed_choice_grid("hmk-dks-a", &choices, 4, kc_light, |this, c, cx| { this.libhmk_dks_kc_light = c; cx.notify(); }, cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(caps_label("BOTTOM OUT"))
                            .child(chip(kc_name(kc_deep))),
                    )
                    .child(fixed_choice_grid("hmk-dks-b", &choices, 4, kc_deep, |this, c, cx| { this.libhmk_dks_kc_deep = c; cx.notify(); }, cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .w_full()
                            .child(div().flex_none().text_size(px(13.)).text_color(rgb(BODY)).child("Bottom-out depth"))
                            .child(libhmk_slider(app, LibhmkField::DksBottomOut, false, 160.0, true, cx))
                            .child(libhmk_number_box(app, LibhmkField::DksBottomOut, true, cx)),
                    )
                    .child(
                        primary(
                            "hmk-add-dks",
                            &match k1 {
                                Some(k) => format!("Save on {}", key_label(k)),
                                None => "Select 1 key above".into(),
                            },
                            ready,
                        )
                        .flex()
                        .justify_center()
                        .w_full()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !ready || this.busy() || this.calibrating() {
                                return;
                            }
                            if let Some(k) = k1 {
                                // Bits [7:6] = RELEASE must be DKS_ACTION_RELEASE (0b10) on kc_deep too,
                                // otherwise fast releases that cross both thresholds in one scan leave kc_deep stuck held!
                                let ak = AdvancedKey {
                                    layer,
                                    key: k,
                                    data: AdvancedKeyData::Dks {
                                        keycodes: [kc_light, kc_deep, 0, 0],
                                        bitmap: [0b10_00_00_01, 0b10_10_01_00, 0, 0],
                                        bottom_out_point: mm_to_dist_for(bottom_mm, this.libhmk_key_travel(k as usize)),
                                    },
                                };
                                if this.libhmk_save_advanced_key_clean(ak, cx) {
                                    this.libhmk_adv_editing = false;
                                }
                            }
                        })),
                    );
            }
            3 => {
                let ready = !locked && sel.len() == 1;
                let k1 = sel.first().copied();
                let tap_kc = app.libhmk_tap_kc;
                let hold_kc = app.libhmk_hold_kc;
                let term = app.libhmk_tap_term;
                let hold_other = app.libhmk_hold_other;
                let choices = [(0x27u8, "Esc"), (0x7B, "L-Ctrl"), (0x7C, "L-Shift"), (0x7D, "L-Alt"), (0xC1, "Fn L1"), (0xC2, "Fn L2"), (0x2A, "Space"), (0x28, "Bksp")];
                editor = editor
                    .child(key_readout_slot("TRIGGER KEY", k1))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(caps_label("TAP ACTION"))
                            .child(chip(kc_name(tap_kc))),
                    )
                    .child(fixed_choice_grid("hmk-th-t", &choices, 4, tap_kc, |this, c, cx| { this.libhmk_tap_kc = c; cx.notify(); }, cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(caps_label("HOLD ACTION"))
                            .child(chip(kc_name(hold_kc))),
                    )
                    .child(fixed_choice_grid("hmk-th-h", &choices, 4, hold_kc, |this, c, cx| { this.libhmk_hold_kc = c; cx.notify(); }, cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .w_full()
                            .child(div().flex_none().text_size(px(13.)).text_color(rgb(BODY)).child("Hold time"))
                            .child(libhmk_slider(app, LibhmkField::TapTerm, false, 160.0, true, cx))
                            .child(libhmk_number_box(app, LibhmkField::TapTerm, true, cx)),
                    )
                    .child(
                        div()
                            .id("hmk-th-other")
                            .flex()
                            .items_center()
                            .justify_between()
                            .py_1()
                            .cursor_pointer()
                            .child(div().text_size(px(13.)).text_color(rgb(BODY)).child("Hold on other key press"))
                            .child(toggle(Some(hold_other), true))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.libhmk_hold_other = !this.libhmk_hold_other;
                                cx.notify();
                            })),
                    )
                    .child(
                        primary(
                            "hmk-add-th",
                            &match k1 {
                                Some(k) => format!("Save on {}", key_label(k)),
                                None => "Select 1 key above".into(),
                            },
                            ready,
                        )
                        .flex()
                        .justify_center()
                        .w_full()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !ready || this.busy() || this.calibrating() {
                                return;
                            }
                            if let Some(k) = k1 {
                                let ak = AdvancedKey {
                                    layer,
                                    key: k,
                                    data: AdvancedKeyData::TapHold {
                                        tap_keycode: tap_kc,
                                        hold_keycode: hold_kc,
                                        tapping_term: term,
                                        hold_on_other_key_press: hold_other,
                                    },
                                };
                                if this.libhmk_save_advanced_key_clean(ak, cx) {
                                    this.libhmk_adv_editing = false;
                                }
                            }
                        })),
                    );
            }
            _ => {
                let ready = !locked && sel.len() == 1;
                let k1 = sel.first().copied();
                let tog_kc = app.libhmk_tgl_kc;
                let choices = [(0x7Cu8, "L-Shift"), (0x7B, "L-Ctrl"), (0x18, "W"), (0x04, "C"), (0x2A, "Space"), (0x06, "E")];
                editor = editor
                    .child(key_readout_slot("TRIGGER KEY", k1))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(caps_label("KEY TO LATCH"))
                            .child(chip(kc_name(tog_kc))),
                    )
                    .child(fixed_choice_grid("hmk-tg-k", &choices, 6, tog_kc, |this, c, cx| { this.libhmk_tgl_kc = c; cx.notify(); }, cx))
                    .child(
                        primary(
                            "hmk-add-tg",
                            &match k1 {
                                Some(k) => format!("Save on {}", key_label(k)),
                                None => "Select 1 key above".into(),
                            },
                            ready,
                        )
                        .flex()
                        .justify_center()
                        .w_full()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !ready || this.busy() || this.calibrating() {
                                return;
                            }
                            if let Some(k) = k1 {
                                let ak = AdvancedKey {
                                    layer,
                                    key: k,
                                    data: AdvancedKeyData::Toggle { keycode: tog_kc, tapping_term: 200 },
                                };
                                if this.libhmk_save_advanced_key_clean(ak, cx) {
                                    this.libhmk_adv_editing = false;
                                }
                            }
                        })),
                    );
            }
        }

        hmk_card()
            .flex_1()
            .min_w_0()
            .min_h(px(340.))
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .pb_2()
                    .border_b_1()
                    .border_color(rgb(LINE_SUBTLE))
                    .child(
                        div()
                            .id("hmk-adv-back")
                            .size(px(30.))
                            .rounded_md()
                            .bg(rgb(PANEL_HI))
                            .border_1()
                            .border_color(rgb(LINE_SUBTLE))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(PANEL_HOVER)).border_color(rgb(LINE)))
                            .child(icon(glyph::ARROW_BACK).size(px(16.)).text_color(rgb(TEXT)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.libhmk_adv_editing = false;
                                this.libhmk_adv_edit_slot = None;
                                cx.notify();
                            })),
                    )
                    .child(card_title(ed_title, false, true).child(help(app, cx, Topic::Advanced, 0)))
                    .when(app.libhmk_adv_edit_slot.is_some(), |d| d.child(status_pill("EDITING", accent(), PANEL_HI, LINE))),
            )
            .child(editor)
    };

    // Right Card: Active Advanced Keys
    let active_entries: Vec<(usize, AdvancedKey)> = aks
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, a)| a.kind_id() != 0)
        .collect();

    let mut list_scroll = div()
        .id("hmk-ak-list")
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .max_h(px(330.))
        .overflow_y_scroll()
        .pr_1();

    if active_entries.is_empty() {
        list_scroll = list_scroll.child(hmk_body(
            "No Advanced Keys configured yet. Select one from the list to add it.",
            false,
        ));
    } else {
        for (slot_idx, ak) in &active_entries {
            let slot_idx = *slot_idx;
            let ak_copy = *ak;
            let layer_tag = match ak.layer {
                0 => "Main",
                1 => "Fn 1",
                2 => "Fn 2",
                _ => "Fn 3",
            };
            let (svg_path, desc) = match ak.data {
                AdvancedKeyData::NullBind { secondary_key, behavior, .. } => {
                    let bname = NULL_BIND_BEHAVIORS
                        .iter()
                        .find(|&&(b, _, _)| b == behavior)
                        .map(|&(_, n, _)| n)
                        .unwrap_or("SOCD");
                    (
                        if behavior == 4 { glyph::AK_RS } else { glyph::AK_SOCD },
                        format!("{} + {} · {bname} · {layer_tag}", key_label(ak.key), key_label(secondary_key)),
                    )
                }
                AdvancedKeyData::Dks { keycodes, bottom_out_point, .. } => (
                    glyph::AK_DKS,
                    format!(
                        "{} → {} / {} ({:.2} mm) · {layer_tag}",
                        key_label(ak.key),
                        kc_name(keycodes[0]),
                        kc_name(keycodes[1]),
                        display_mm_for(bottom_out_point, app.libhmk_key_travel(ak.key as usize))
                    ),
                ),
                AdvancedKeyData::TapHold { tap_keycode, hold_keycode, tapping_term, .. } => (
                    glyph::AK_MT,
                    format!("{} → {} / {} ({tapping_term} ms) · {layer_tag}", key_label(ak.key), kc_name(tap_keycode), kc_name(hold_keycode)),
                ),
                AdvancedKeyData::Toggle { keycode, .. } => (glyph::AK_TGL, format!("{} → {} · {layer_tag}", key_label(ak.key), kc_name(keycode))),
                AdvancedKeyData::Macro { head } => (glyph::ADVANCED, format!("{} → Macro #{head} · {layer_tag}", key_label(ak.key))),
                AdvancedKeyData::None => (glyph::ADVANCED, String::new()),
            };
            let is_editing_this = app.libhmk_adv_editing && app.libhmk_adv_edit_slot == Some(slot_idx);
            list_scroll = list_scroll.child(
                div()
                    .id(("hmk-ak-row", slot_idx))
                    .flex()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .bg(rgb(if is_editing_this { PANEL_HI } else { FIELD }))
                    .border_1()
                    .border_color(rgb(if is_editing_this { accent() } else { LINE_SUBTLE }))
                    .cursor_pointer()
                    .hover(|s| s.border_color(rgb(accent())))
                    .child(adv_type_icon_badge(svg_path))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(13.)).font_weight(FontWeight::BOLD).text_color(rgb(TEXT)).child(ak.kind_name()))
                            .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(desc)),
                    )
                    .child(
                        div()
                            .id(("hmk-ak-del", slot_idx))
                            .flex_none()
                            .size(px(28.))
                            .rounded_md()
                            .bg(rgb(PANEL_HI))
                            .border_1()
                            .border_color(rgb(LINE_SUBTLE))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(!locked, |d| d.cursor_pointer().hover(|s| s.bg(rgb(BAD_BG)).border_color(rgb(BAD_BORDER))))
                            .child(icon(glyph::TRASH).size(px(14.)).text_color(rgb(if !locked { MUTED } else { FAINT })))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.busy() && !this.calibrating() {
                                    if this.libhmk_adv_edit_slot == Some(slot_idx) {
                                        this.libhmk_adv_edit_slot = None;
                                        this.libhmk_adv_editing = false;
                                    }
                                    if matches!(ak_copy.data, AdvancedKeyData::Macro { .. }) {
                                        this.libhmk_delete_macro_slot(slot_idx as u8, cx);
                                    } else {
                                        this.libhmk_set_advanced_key(prof, slot_idx as u8, AdvancedKey::default(), cx);
                                    }
                                }
                            })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.libhmk_load_advanced_for_edit(slot_idx, ak_copy, cx);
                    })),
            );
        }
    }

    let right_card = hmk_card()
        .flex_none()
        .flex_basis(px(376.))
        .w(px(376.))
        .min_h(px(340.))
        .gap_2()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(hmk_title("Active Advanced Keys", true))
                .child(status_pill(format!("{} / 32", active_entries.len()), MUTED, FIELD, LINE_SUBTLE).font_family(MONO_FONT)),
        )
        .child(list_scroll);

    div()
        .flex()
        .items_start()
        .gap_3()
        .w_full()
        .child(left_card)
        .child(right_card)
}

// ---------------------------------------------------------------- Switch & Calibration (Custom libhmk)

pub fn switch_calibration_page(app: &Leiifa, cx: &mut Cx) -> Div {
    let Some(st) = &app.libhmk else {
        return loading_card("Switch Selector", app, cx);
    };
    let busy = app.busy();
    let has_sel = app.libhmk_has_selection();
    let sel_n = app.selected.len();
    let targets_led = app.libhmk_target_keys();
    let flagged = app.libhmk_flagged_keys();
    let flagged_n = flagged.len();
    let key_cal = st.key_cal.as_ref();
    let saved_n = key_cal.map(|c| c.iter().filter(|k| k.is_saved()).count());
    let unsaved_exp_n = key_cal.map_or(0, |c| c.iter().filter(|k| k.is_unsaved_expansion()).count());

    let info_card = if let Some((targets, pressed)) = &app.libhmk_cal {
        let mut live_rows: Vec<(usize, f32, f32, bool)> = Vec::new();
        let mut deepest_mm = 0.0f32;
        let mut deepest_sw = madctl::features::performance::MODEL_SWITCH_TYPE;
        if let Some(live) = &app.live {
            for (led_idx, pk) in LAYOUT.iter().enumerate() {
                let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
                if targets.contains(&m_idx)
                    && let Some(lk) = live.get(m_idx)
                {
                    let travel = app.libhmk_key_travel(led_idx);
                    let d = dist_to_mm_for(lk.status, travel);
                    if d > deepest_mm {
                        deepest_mm = d;
                        deepest_sw = app.libhmk_key_switch_type(led_idx);
                    }
                    if d > 0.05 {
                        live_rows.push((led_idx, d, travel, pressed.contains(&m_idx)));
                    }
                }
            }
        }
        live_rows.sort_by(|a, b| b.1.total_cmp(&a.1));
        live_rows.truncate(4);
        if live_rows.is_empty() {
            for (led_idx, pk) in LAYOUT.iter().enumerate() {
                let m_idx = proto::key_index(pk.row as usize, pk.col as usize);
                if targets.contains(&m_idx) {
                    let travel = app.libhmk_key_travel(led_idx);
                    let d = app.libhmk_live_mm(led_idx, m_idx);
                    if live_rows.is_empty() {
                        deepest_sw = app.libhmk_key_switch_type(led_idx);
                    }
                    live_rows.push((led_idx, d, travel, pressed.contains(&m_idx)));
                    if live_rows.len() >= 3 {
                        break;
                    }
                }
            }
        }
        let mut bars = div().flex().flex_col().gap_2().flex_1().min_w_0();
        for (led_idx, d, travel, ok) in live_rows {
            let d_frac = (d / travel).clamp(0.0, 1.0);
            let target_frac = 0.70f32;
            bars = bars.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .text_size(px(12.5))
                    .child(
                        div()
                            .w(px(54.))
                            .flex_none()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(if ok { OK } else { TEXT }))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(short_key_label(led_idx as u8)),
                    )
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w(px(80.))
                            .h(px(8.))
                            .rounded_full()
                            .bg(rgb(TRACK))
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top_0()
                                    .h_full()
                                    .w(relative(d_frac))
                                    .rounded_full()
                                    .bg(rgb(if ok { OK } else { accent() })),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(px(-3.))
                                    .left(relative(target_frac))
                                    .w(px(2.))
                                    .h(px(14.))
                                    .bg(rgb(TEXT)),
                            ),
                    )
                    .child(
                        div()
                            .w(px(64.))
                            .flex_none()
                            .font_family(MONO_FONT)
                            .text_color(rgb(if d > 0.05 { TEXT } else { BODY }))
                            .whitespace_nowrap()
                            .child(format!("{d:.2} mm")),
                    )
                    .child(
                        div()
                            .w(px(42.))
                            .flex_none()
                            .flex()
                            .justify_end()
                            .when(ok, |el| el.child(status_pill("OK", OK, OK_BG, OK_BORDER))),
                    ),
            );
        }
        hmk_card()
            .flex_1()
            .min_w_0()
            .min_h(px(190.))
            .gap_2()
            .child(hmk_title("Live Monitor", true))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .pt_1()
                    .child(app.art.picture(deepest_sw, 80.0, deepest_mm))
                    .child(bars),
            )
    } else {
        let shared_type = targets_led
            .first()
            .map(|&k| app.libhmk_key_switch_type(k))
            .filter(|&first| targets_led.iter().all(|&k| app.libhmk_key_switch_type(k) == first));
        let scope = if !has_sel {
            "No keys selected".to_string()
        } else if sel_n >= NUM_KEYS {
            "All 61 keys".to_string()
        } else if sel_n == 1 {
            "1 key".to_string()
        } else {
            format!("{sel_n} keys")
        };
        let sw_en = has_sel && !busy;
        let options: &[(u8, &str, &str)] = &[
            (4, "Factory", "3.5 mm"),
            (3, "Raptor HE V2", "3.4 mm"),
            (5, "4 mm", "4.0 mm"),
        ];
        let tiles: Vec<_> = options.iter().map(|&(sw_id, name, travel_lbl)| {
            let active = has_sel && shared_type == Some(sw_id);
            div()
                .id(("hmk-sw-opt", sw_id as usize))
                .flex_1()
                .min_w(px(120.))
                .flex()
                .items_center()
                .gap_3()
                .p_3()
                .rounded_lg()
                .bg(rgb(if active { PANEL_HI } else { FIELD }))
                .border_1()
                .border_color(rgb(if active { accent() } else { LINE_SUBTLE }))
                .when(!sw_en, |d| d.opacity(0.45))
                .when(sw_en, |d| d.cursor_pointer().hover(|s| s.bg(rgb(PANEL_HOVER))))
                .child(app.art.picture(sw_id, 42.0, 0.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(13.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(if active { accent() } else { TEXT }))
                                .whitespace_nowrap()
                                .child(name),
                        )
                        .child(div().font_family(MONO_FONT).text_size(px(12.)).text_color(rgb(MUTED)).child(travel_lbl)),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.libhmk_has_selection() && !this.busy() {
                        this.libhmk_set_switch_type(sw_id, cx);
                    }
                }))
        }).collect();
        let legend_dot = |color: u32, label: &'static str| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .font_family(MONO_FONT)
                .text_size(px(11.5))
                .text_color(rgb(MUTED))
                .child(div().size(px(8.)).rounded_full().bg(rgb(color)))
                .child(label)
        };
        hmk_card()
            .flex_1()
            .min_w_0()
            .min_h(px(190.))
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(hmk_title("Switch travel", has_sel).child(help(app, cx, Topic::PickSwitch, 0)))
                    .child(status_pill(
                        scope,
                        if has_sel { accent() } else { MUTED },
                        if has_sel { PANEL_HI } else { FIELD },
                        if has_sel { LINE } else { LINE_SUBTLE },
                    )),
            )
            .child(div().flex().gap_2().w_full().children(tiles))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .pt_2()
                    .border_t_1()
                    .border_color(rgb(LINE_SUBTLE))
                    .child(legend_dot(0x4fbf9a, "3.4 mm"))
                    .child(legend_dot(0xe0a040, "4.0 mm"))
                    .child(legend_dot(WARN, "Needs calibration")),
            )
    };

    let cal_card = if let Some((targets, pressed)) = &app.libhmk_cal {
        let total = targets.len();
        let done = pressed.len().min(total);
        let all_done = done >= total;
        let finish_armed = !all_done && app.libhmk_confirm_action.as_deref() == Some("hmk-cal-finish-inc");
        let finish_lbl = if finish_armed {
            format!("Save anyway? ({done}/{total})")
        } else {
            "Finish & Save".to_string()
        };
        hmk_card()
            .flex_none()
            .flex_basis(px(400.))
            .w(px(400.))
            .min_h(px(190.))
            .gap_3()
            .child(hmk_title("Calibration", true).child(help(app, cx, Topic::CustomCalibration, 0)))
            .child(
                div()
                    .font_family(MONO_FONT)
                    .text_size(px(22.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(if all_done { OK } else { accent() }))
                    .child(if all_done {
                        format!("All {total} {} ready", if total == 1 { "key" } else { "keys" })
                    } else {
                        format!("{done} / {total} {}", if total == 1 { "key" } else { "keys" })
                    }),
            )
            .child(hmk_body(
                "Press highlighted keys all the way down. Keyboard input is locked while calibrating — use your mouse to finish.",
                true,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .pt_1()
                    .child(
                        primary("hmk-sw-finish", &finish_lbl, !busy)
                            .flex_1()
                            .flex()
                            .justify_center()
                            .when(finish_armed, |d| d.bg(rgb(WARN)).text_color(rgb(0x1a1a1a)))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.busy() {
                                    if !all_done && this.libhmk_confirm_action.as_deref() != Some("hmk-cal-finish-inc") {
                                        this.libhmk_confirm_action = Some("hmk-cal-finish-inc".into());
                                        this.toast(
                                            false,
                                            format!("Only {done} of {total} keys pressed"),
                                            vec!["Press the remaining highlighted keys first, or click Save anyway to save now.".into()],
                                            cx,
                                        );
                                    } else {
                                        this.libhmk_finish_calibration(cx);
                                    }
                                }
                            })),
                    )
                    .child(button("hmk-sw-cancel", "Cancel", !busy).on_click(cx.listener(|this, _, _, cx| {
                        this.libhmk_cancel_calibration(cx);
                    }))),
            )
    } else {
        let (is_warn, status_text) = if flagged_n > 0 {
            let detail = if unsaved_exp_n > 0 {
                format!("{flagged_n} {} need calibration ({unsaved_exp_n} unsaved swap)", if flagged_n == 1 { "key" } else { "keys" })
            } else {
                format!("{flagged_n} {} need calibration", if flagged_n == 1 { "key" } else { "keys" })
            };
            (true, detail)
        } else if let Some(n) = saved_n {
            (n < NUM_KEYS, format!("{n} / {NUM_KEYS} calibrated"))
        } else {
            (false, "Ready".to_string())
        };

        let use_flagged_primary = (sel_n == 0 || sel_n >= NUM_KEYS) && flagged_n > 0 && flagged_n < NUM_KEYS;
        let btn_lbl = if sel_n > 0 && sel_n < NUM_KEYS {
            format!("Calibrate {sel_n} {}", if sel_n == 1 { "key" } else { "keys" })
        } else if use_flagged_primary {
            format!("Calibrate {flagged_n} flagged")
        } else {
            "Calibrate all keys".to_string()
        };
        let hint = if sel_n > 0 && sel_n < NUM_KEYS {
            "Resets rest and bottom-out for selected keys."
        } else {
            "Swapped or moved a switch? Select it and calibrate."
        };
        let flagged_targets = flagged.clone();
        hmk_card()
            .flex_none()
            .flex_basis(px(400.))
            .w(px(400.))
            .min_h(px(190.))
            .gap_3()
            .child(hmk_title("Calibration", true).child(help(app, cx, Topic::CustomCalibration, 0)))
            .child(
                div().flex().items_center().child(if is_warn {
                    status_pill(status_text, WARN, WARN_BG, WARN_BORDER)
                } else {
                    status_pill(status_text, OK, OK_BG, OK_BORDER)
                }),
            )
            .child(small_text(hint))
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        primary("hmk-sw-start", &btn_lbl, !busy)
                            .flex_1()
                            .flex()
                            .justify_center()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.busy() {
                                    if use_flagged_primary {
                                        this.libhmk_start_calibration_for(flagged_targets.clone(), cx);
                                    } else {
                                        this.libhmk_start_calibration(cx);
                                    }
                                }
                            })),
                    )
                    .when(use_flagged_primary, |d| {
                        d.child(button("hmk-sw-all", "All 61", !busy).on_click(cx.listener(|this, _, _, cx| {
                            if !this.busy() {
                                this.libhmk_start_calibration_for(crate::all_keys(), cx);
                            }
                        })))
                    }),
            )
    };

    div()
        .flex()
        .items_start()
        .gap_3()
        .w_full()
        .child(info_card)
        .child(cal_card)
}

// ---------------------------------------------------------------- Keyboard Badges

pub fn keyboard_key_badge(app: &Leiifa, led_idx: usize) -> Option<String> {
    if led_idx >= NUM_KEYS {
        return None;
    }
    if app.page == Page::Switch {
        return Some(format!("{:.1}", app.libhmk_key_travel(led_idx)));
    }
    let st = app.libhmk.as_ref()?;
    let travel = app.libhmk_key_travel(led_idx);
    match app.page {
        Page::Actuation => Some(format!("{:.2}", display_mm_for(st.actuation[led_idx].actuation_point, travel))),
        Page::Rapid => {
            let a = st.actuation[led_idx];
            if a.rt_down > 0 {
                let down = display_mm_for(a.rt_down, travel);
                if a.rt_up > 0 && a.rt_up != a.rt_down {
                    let up = display_mm_for(a.rt_up, travel);
                    Some(format!("{down:.2}/{up:.2}"))
                } else {
                    Some(format!("{down:.2}"))
                }
            } else {
                None
            }
        }
        Page::Remap => {
            if app.libhmk_remap_subtab == 1 {
                let b = st.gamepad_buttons[led_idx];
                (b != 0).then(|| short_gamepad_badge(b).to_string())
            } else if app.libhmk_remap_subtab == 2 {
                let k = led_idx as u8;
                let l = app.libhmk_layer.min(3);
                st.advanced_keys
                    .iter()
                    .any(|a| a.layer == l && a.key == k && matches!(a.data, AdvancedKeyData::Macro { .. }))
                    .then(|| "MAC".to_string())
            } else {
                let l = (app.libhmk_layer as usize).min(NUM_LAYERS - 1);
                Some(kc_name(st.keymaps[l][led_idx]).to_string())
            }
        }
        Page::Advanced => {
            let k = led_idx as u8;
            let l = app.libhmk_layer.min(3);
            st.advanced_keys.iter().find_map(|a| {
                if a.kind_id() == 0 || a.layer != l {
                    return None;
                }
                let hit = a.key == k || matches!(a.data, AdvancedKeyData::NullBind { secondary_key, .. } if secondary_key == k);
                hit.then(|| match a.data {
                    AdvancedKeyData::NullBind { behavior: 4, .. } => "RS".to_string(),
                    AdvancedKeyData::NullBind { .. } => "SOCD".to_string(),
                    AdvancedKeyData::Dks { .. } => "DKS".to_string(),
                    AdvancedKeyData::TapHold { .. } => "MT".to_string(),
                    AdvancedKeyData::Toggle { .. } => "TGL".to_string(),
                    AdvancedKeyData::Macro { .. } => "MAC".to_string(),
                    AdvancedKeyData::None => String::new(),
                })
            })
        }
        _ => None,
    }
}
