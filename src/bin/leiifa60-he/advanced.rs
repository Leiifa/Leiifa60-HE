//! Milestone 6: Advanced Keys page (Rappy Snappy, Snappy Tappy / SOCD,
//! Dynamic Keystroke / DKS, Mod Tap, Toggle Key) + Active Advanced Keys N / 20.

use crate::fx;
use crate::remap::{inline_keycode_picker, keycap_label, layer_short_name, pos_label};
use crate::theme::*;
use crate::widgets::kit::*;
use crate::widgets::*;
use crate::Leiifa;
use gpui::{AnyElement, Context, Div, FontWeight, Stateful, div, prelude::*, px, rgb};
use madctl::draft;
use madctl::features::advanced::{
    self, AdvancedRef, Dks, DksBinding, DksEvent, HoldTap, KeyPair, MAX_ADVANCED_KEYS, MT_HOLD_MS_MAX, MT_HOLD_MS_MIN,
    MT_HOLD_MS_STEP, PAIR_TRAVEL_MAX_MM, PAIR_TRAVEL_MIN_MM, PAIR_TRAVEL_STEP_MM, PairMode, TapDance, Toggle,
};
use madctl::features::keymap::Layer;
use madctl::proto::{self, COLS};

type Cx<'a> = Context<'a, Leiifa>;

/// Active editor state in the left card of the Advanced Keys page.
#[derive(Clone, Debug)]
pub enum AdvEditor {
    Pair {
        /// `Some(slot)` when editing an existing pair; `None` when adding a new one.
        slot: Option<u8>,
        is_socd: bool,
        mode: PairMode,
        key1: Option<(u8, u8)>,
        key2: Option<(u8, u8)>,
        travel_mm: f32,
        rapid_trigger: bool,
        /// Which key slot (`0` = Key 1, `1` = Key 2) receives the next click on the keyboard.
        picking_key: u8,
    },
    Dks {
        layer: Layer,
        target: Option<(u8, u8)>,
        /// Four bindings: `(keycode, [point 1..4 events])`.
        rows: [(u16, [DksEvent; 4]); 4],
        /// Which row (`0..4`) currently has the inline keycode picker open, if any.
        picking_row: Option<u8>,
        /// True while clicking the keyboard selects the target physical key.
        picking_trigger: bool,
    },
    ModTap {
        layer: Layer,
        target: Option<(u8, u8)>,
        tap: u16,
        hold: u16,
        hold_ms: u16,
        /// `Some(0)` = picking tap action, `Some(1)` = picking hold action.
        picking_action: Option<u8>,
        picking_trigger: bool,
    },
    Toggle {
        layer: Layer,
        target: Option<(u8, u8)>,
        key: u16,
        picking_action: bool,
        picking_trigger: bool,
    },
}

impl AdvEditor {
    /// Physical matrix indices highlighted on the keyboard while this editor is open.
    pub fn highlighted_keys(&self) -> Vec<usize> {
        let idx = |(r, c): (u8, u8)| proto::key_index(r as usize, c as usize);
        match self {
            AdvEditor::Pair { key1, key2, .. } => [key1, key2].into_iter().filter_map(|k| k.map(idx)).collect(),
            AdvEditor::Dks { target, .. } | AdvEditor::ModTap { target, .. } | AdvEditor::Toggle { target, .. } => {
                target.map(idx).into_iter().collect()
            }
        }
    }

    /// True if clicking a key on the keyboard above should fill a key slot in this editor.
    pub fn accepts_keyboard_click(&self) -> bool {
        match self {
            AdvEditor::Pair { .. } => true,
            AdvEditor::Dks { picking_trigger, .. }
            | AdvEditor::ModTap { picking_trigger, .. }
            | AdvEditor::Toggle { picking_trigger, .. } => *picking_trigger,
        }
    }

    /// Feed a clicked matrix key `(row, col)` into the active editor.
    pub fn on_keyboard_click(&mut self, row: u8, col: u8) {
        match self {
            AdvEditor::Pair { key1, key2, picking_key, .. } => {
                if *picking_key == 0 {
                    *key1 = Some((row, col));
                    if *key2 == Some((row, col)) { *key2 = None; }
                    *picking_key = 1;
                } else {
                    *key2 = Some((row, col));
                    if *key1 == Some((row, col)) { *key1 = None; }
                    *picking_key = 0;
                }
            }
            AdvEditor::Dks { target, picking_trigger, .. }
            | AdvEditor::ModTap { target, picking_trigger, .. }
            | AdvEditor::Toggle { target, picking_trigger, .. } => {
                *target = Some((row, col));
                *picking_trigger = false;
            }
        }
    }
}

fn close_adv_editor(this: &mut Leiifa) {
    this.adv_editor = None;
    this.adv_key_search.clear();
    this.adv_key_search_active = false;
}

/// Top-level two-card layout for the Advanced Keys page.
pub fn advanced_page(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    div().flex().gap_4().w_full().items_start().child(left_card(app, cx)).child(active_list_card(app, cx))
}

fn type_badge(code: &'static str) -> Div {
    icon_box(40.0)
        .rounded_lg().bg(rgb(FIELD)).border_1().border_color(rgb(LINE))
        .font_family(MONO_FONT).text_size(px(if code.len() > 3 { 10. } else { 11.5 }))
        .font_weight(FontWeight::BOLD).text_color(rgb(accent())).child(code)
}

fn left_card(app: &Leiifa, cx: &mut Cx) -> Div {
    if let Some(ed) = &app.adv_editor {
        return editor_card(app, ed, cx);
    }

    let loaded = app.draft().is_some();
    let full = app.draft().map_or(0, |d| draft::advanced_usage(d).total()) >= MAX_ADVANCED_KEYS;
    let enabled = loaded && !full;

    const TYPES: [(&str, &str, &str, &str, u8); 5] = [
        ("adv-rs", "RS", "Rappy Snappy", "Rappy Snappy monitors the 2 selected keys and activates whichever key is pressed down further.", 0),
        ("adv-socd", "SOCD", "Snappy Tappy (SOCD)", "Snappy Tappy (SOCD Cleaning) monitors the 2 selected keys and activates them based on your chosen priority.", 1),
        ("adv-dks", "DKS", "Dynamic Keystroke (DKS)", "4 different actions on a single key based on key position. Activate 1 up to 4 bindings on 4 different parts of the key press.", 2),
        ("adv-mt", "MT", "Mod Tap", "2 different actions on a single key based on press behaviour. Hold the key down for the first action or tap the key for the second action.", 3),
        ("adv-tgl", "TGL", "Toggle Key", "Lock an action between its on and off state by tapping the key. Activate the normal key behaviour by holding down the key.", 4),
    ];

    let tiles = TYPES.into_iter().map(|(id, badge_txt, title, desc, kind)| {
        let tile = row()
            .id(id).gap_4().w_full().p_4().rounded_lg().border_1().border_color(rgb(LINE))
            .when(!enabled, |d| d.opacity(0.45))
            .when(enabled, |d| d.cursor_pointer().hover(|s| s.border_color(rgb(accent()))))
            .child(type_badge(badge_txt))
            .child(
                col().gap(px(3.)).flex_1().min_w_0()
                    .child(txt(title, 15.0, FontWeight::BOLD, TEXT))
                    .child(txt(desc, 13.0, FontWeight::NORMAL, MUTED).line_height(px(18.))),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if enabled { this.open_new_adv_editor(kind); cx.notify(); }
            }));
        fx::hover_bg(tile, format!("adv-tile-{kind}"), Some(PANEL_HI), PANEL_HOVER, enabled)
    });

    card()
        .flex_1().min_h(px(360.)).p_5().gap_3()
        .child(row().justify_between().gap_2().child(card_title("Add Advanced Key", false, true)).child(unverified_badge()))
        .child(body_text("To create a binding, first select a type of advanced key from the list below. Then follow further instructions.", true))
        .when(full, |d| d.child(info_box("All 20 advanced-key slots are in use. Delete an existing binding on the right to add a new one.")))
        .child(col().gap(px(10.)).pt_1().w_full().children(tiles))
}

fn editor_header(title: &str, cx: &mut Cx) -> Div {
    row()
        .gap_3().w_full()
        .child(
            icon_box(30.0)
                .id("adv-back").rounded_md().bg(rgb(PANEL_HI)).cursor_pointer().hover(|s| s.bg(rgb(PANEL_HOVER)))
                .child(icon(glyph::ARROW_BACK).size(px(16.)).text_color(rgb(TEXT)))
                .on_click(cx.listener(|this, _, _, cx| { close_adv_editor(this); cx.notify(); })),
        )
        .child(txt(title.to_string(), 18.0, FontWeight::BOLD, TEXT).flex_1())
        .child(unverified_badge())
}

fn slot_btn(id: &'static str, title: &str, val: String, val_color: u32, picking: bool) -> Stateful<Div> {
    col()
        .id(id).gap(px(2.)).flex_1().px_3().py_2().rounded_lg().bg(rgb(FIELD))
        .border_1().border_color(rgb(if picking { accent() } else { LINE })).cursor_pointer()
        .child(txt(title.to_string(), 11.0, FontWeight::BOLD, MUTED))
        .child(txt(val, 14.0, FontWeight::SEMIBOLD, val_color))
}

fn key_slot_btn(id: &'static str, title: &str, pos: Option<(u8, u8)>, picking: bool) -> Stateful<Div> {
    let val = pos.map_or_else(|| "Click a key above".into(), pos_label);
    slot_btn(id, title, val, if pos.is_some() { accent() } else { BODY }, picking)
}

fn action_slot_btn(id: &'static str, title: &str, code: u16, picking: bool) -> Stateful<Div> {
    let val = if code != 0 { keycap_label(code, false) } else { "Click to choose".into() };
    slot_btn(id, title, val, if code != 0 { TEXT } else { MUTED }, picking)
}

fn editor_card(app: &Leiifa, ed: &AdvEditor, cx: &mut Cx) -> Div {
    let c = card().flex_1().min_h(px(360.)).p_5().gap_4();
    match ed.clone() {
        AdvEditor::Pair { slot, is_socd, mode, key1, key2, travel_mm, rapid_trigger, picking_key } => {
            pair_editor(c, slot, is_socd, mode, key1, key2, travel_mm, rapid_trigger, picking_key, cx)
        }
        AdvEditor::Dks { layer, target, rows, picking_row, picking_trigger } => {
            dks_editor(c, app, layer, target, rows, picking_row, picking_trigger, cx)
        }
        AdvEditor::ModTap { layer, target, tap, hold, hold_ms, picking_action, picking_trigger } => {
            modtap_editor(c, app, layer, target, tap, hold, hold_ms, picking_action, picking_trigger, cx)
        }
        AdvEditor::Toggle { layer, target, key, picking_action, picking_trigger } => {
            toggle_editor(c, app, layer, target, key, picking_action, picking_trigger, cx)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn pair_editor(
    mut c: Div,
    slot: Option<u8>,
    is_socd: bool,
    mode: PairMode,
    key1: Option<(u8, u8)>,
    key2: Option<(u8, u8)>,
    travel_mm: f32,
    rapid_trigger: bool,
    picking_key: u8,
    cx: &mut Cx,
) -> Div {
    let title = match (is_socd, slot.is_some()) {
        (true, true) => "Edit Snappy Tappy (SOCD)",
        (true, false) => "New Snappy Tappy (SOCD)",
        (false, true) => "Edit Rappy Snappy",
        (false, false) => "New Rappy Snappy",
    };
    let pair_slot = |id: &'static str, lbl: &'static str, pos: Option<(u8, u8)>, idx: u8, cx: &mut Cx| {
        key_slot_btn(id, lbl, pos, picking_key == idx).on_click(cx.listener(move |this, _, _, cx| {
            if let Some(AdvEditor::Pair { picking_key, .. }) = &mut this.adv_editor { *picking_key = idx; }
            cx.notify();
        }))
    };
    c = c
        .child(editor_header(title, cx))
        .child(small_text("Click Key 1 or Key 2 below, then click the key on the keyboard above. Key pairs always apply on Win Base (layer 0)."))
        .child(div().flex().gap_3().w_full().child(pair_slot("adv-p-k1", "KEY 1", key1, 0, cx)).child(pair_slot("adv-p-k2", "KEY 2", key2, 1, cx)));

    if is_socd {
        const MODES: [(&str, &str, PairMode); 4] = [
            ("socd-last", "Last Input", PairMode::SocdLastInput),
            ("socd-k1", "Key 1 Wins", PairMode::SocdKey1Wins),
            ("socd-k2", "Key 2 Wins", PairMode::SocdKey2Wins),
            ("socd-neu", "Neutral", PairMode::SocdNeutral),
        ];
        c = c.child(caps_label("PRIORITY MODE")).child(
            div().flex().flex_wrap().gap_2().children(MODES.map(|(id, lbl, m)| {
                let on = mode == m;
                div()
                    .id(id).px_3().py(px(7.)).rounded_md().border_1()
                    .border_color(rgb(if on { accent() } else { LINE }))
                    .bg(rgb(if on { PANEL_HI } else { FIELD }))
                    .text_size(px(13.)).font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                    .text_color(rgb(if on { accent() } else { TEXT })).cursor_pointer().child(lbl)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(AdvEditor::Pair { mode, .. }) = &mut this.adv_editor { *mode = m; }
                        cx.notify();
                    }))
            })),
        );
    }

    let step_btn = |id: &'static str, lbl: &'static str, delta: f32, enabled: bool, cx: &mut Cx| {
        button(id, lbl, enabled).on_click(cx.listener(move |this, _, _, cx| {
            if let Some(AdvEditor::Pair { travel_mm, .. }) = &mut this.adv_editor {
                *travel_mm = (((*travel_mm + delta) * 50.0).round() / 50.0).clamp(PAIR_TRAVEL_MIN_MM, PAIR_TRAVEL_MAX_MM);
            }
            cx.notify();
        }))
    };
    let can_dec = travel_mm > PAIR_TRAVEL_MIN_MM + 0.001;
    let can_inc = travel_mm < PAIR_TRAVEL_MAX_MM - 0.001;

    c.child(
        row()
            .justify_between().gap_3().p_3().rounded_lg().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE))
            .child(col().child(txt("Trigger travel", 13.0, FontWeight::SEMIBOLD, TEXT)).child(small_text("0.10 – 3.50 mm (step 0.02 mm)")))
            .child(
                row().gap_2()
                    .child(step_btn("adv-tr-m10", "-0.10", -0.10, can_dec, cx))
                    .child(step_btn("adv-tr-m", "-", -PAIR_TRAVEL_STEP_MM, can_dec, cx))
                    .child(mono(format!("{travel_mm:.2} mm"), 14.0, FontWeight::BOLD, accent()).w(px(68.)).text_center())
                    .child(step_btn("adv-tr-p", "+", PAIR_TRAVEL_STEP_MM, can_inc, cx))
                    .child(step_btn("adv-tr-p10", "+0.10", 0.10, can_inc, cx)),
            ),
    )
    .child(
        row()
            .justify_between().p_3().rounded_lg().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE))
            .child(col().child(txt("Quick trigger (Rapid Trigger)", 13.0, FontWeight::SEMIBOLD, TEXT)).child(small_text("Enable Rapid Trigger behaviour for both keys in the pair.")))
            .child(div().id("adv-p-rt").cursor_pointer().child(toggle(Some(rapid_trigger), true)).on_click(cx.listener(|this, _, _, cx| {
                if let Some(AdvEditor::Pair { rapid_trigger, .. }) = &mut this.adv_editor { *rapid_trigger = !*rapid_trigger; }
                cx.notify();
            }))),
    )
    .child(div().flex_1())
    .child(editor_footer(key1.is_some() && key2.is_some() && key1 != key2, cx))
}

#[allow(clippy::too_many_arguments)]
fn dks_editor(
    mut c: Div,
    app: &Leiifa,
    layer: Layer,
    target: Option<(u8, u8)>,
    rows: [(u16, [DksEvent; 4]); 4],
    picking_row: Option<u8>,
    picking_trigger: bool,
    cx: &mut Cx,
) -> Div {
    c = c
        .child(editor_header(&format!("Dynamic Keystroke · {}", layer_short_name(layer)), cx))
        .child(key_slot_btn("adv-dks-trig", "TRIGGER KEY", target, picking_trigger).on_click(cx.listener(|this, _, _, cx| {
            if let Some(AdvEditor::Dks { picking_trigger, picking_row, .. }) = &mut this.adv_editor {
                *picking_trigger = true;
                *picking_row = None;
            }
            cx.notify();
        })))
        .child(
            row().gap_2().px_2()
                .child(txt("BINDING", 11.0, FontWeight::BOLD, MUTED).w(px(92.)))
                .children(["↓ 1.0 mm", "↓ 3.0 mm", "↑ 3.0 mm", "↑ 1.0 mm"].map(|lbl| mono(lbl, 11.0, FontWeight::BOLD, MUTED).flex_1().text_center())),
        );

    for (ri, (code, evs)) in rows.into_iter().enumerate() {
        let covered = dks_covered(&evs);
        let picking_this = picking_row == Some(ri as u8);
        let mut row_div = row().gap_2().p_2().rounded_md().bg(rgb(FIELD)).border_1().border_color(rgb(LINE_SUBTLE)).child(
            row()
                .id(("dks-k", ri)).w(px(92.)).h(px(30.)).px_2().rounded_sm().bg(rgb(PANEL))
                .border_1().border_color(rgb(if picking_this { accent() } else { LINE }))
                .justify_between().cursor_pointer().text_size(px(12.)).text_color(rgb(if code != 0 { TEXT } else { MUTED }))
                .child(if code != 0 { keycap_label(code, false) } else { format!("Key {}", ri + 1) })
                .when(code != 0, |d| {
                    d.child(div().id(("dks-clr", ri)).cursor_pointer().child(icon(glyph::CLOSE).size(px(12.)).text_color(rgb(MUTED))).on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(AdvEditor::Dks { rows, .. }) = &mut this.adv_editor { rows[ri] = (0, [DksEvent::None; 4]); }
                        cx.notify();
                    })))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(AdvEditor::Dks { picking_row, picking_trigger, .. }) = &mut this.adv_editor {
                        *picking_row = if *picking_row == Some(ri as u8) { None } else { Some(ri as u8) };
                        *picking_trigger = false;
                    }
                    cx.notify();
                })),
        );
        for (pi, ev) in evs.into_iter().enumerate() {
            let cov = covered[pi];
            let (lbl, active) = if cov {
                ("━━".into(), true)
            } else {
                match ev {
                    DksEvent::None => ("·".into(), false),
                    DksEvent::Tap => ("Tap".into(), true),
                    DksEvent::HoldUntil(end) => (format!("Hold→{end}"), true),
                }
            };
            row_div = row_div.child(
                row()
                    .id(("dks-pt", ri * 4 + pi)).flex_1().h(px(30.)).rounded_sm().justify_center()
                    .bg(rgb(if active { accent() } else { PANEL })).text_size(px(11.))
                    .font_weight(if active { FontWeight::BOLD } else { FontWeight::NORMAL })
                    .text_color(rgb(if active { on_accent() } else { MUTED }))
                    .when(code != 0 && !cov, |d| d.cursor_pointer()).when(code == 0, |d| d.opacity(0.35))
                    .child(lbl)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !cov && let Some(AdvEditor::Dks { rows, .. }) = &mut this.adv_editor && rows[ri].0 != 0 {
                            cycle_dks_point(&mut rows[ri].1, pi);
                        }
                        cx.notify();
                    })),
            );
        }
        c = c.child(row_div);
    }

    if let Some(ri) = picking_row {
        c = c.child(inline_keycode_picker(app, cx, false, move |this, code| {
            if let Some(AdvEditor::Dks { rows, picking_row, .. }) = &mut this.adv_editor {
                let r = ri as usize;
                rows[r].0 = code;
                if rows[r].1 == [DksEvent::None; 4] { rows[r].1[0] = DksEvent::Tap; }
                *picking_row = None;
            }
        }));
    }

    let has_any = rows.iter().any(|(code, evs)| *code != 0 && *evs != [DksEvent::None; 4]);
    c.child(small_text("Click a point cell to cycle: None → Tap → Hold to later point. Travel depths (1.0 / 3.0 mm) are fixed by HE 1.01 firmware."))
        .child(div().flex_1())
        .child(editor_footer(target.is_some() && has_any, cx))
}

#[allow(clippy::too_many_arguments)]
fn modtap_editor(
    mut c: Div,
    app: &Leiifa,
    layer: Layer,
    target: Option<(u8, u8)>,
    tap: u16,
    hold: u16,
    hold_ms: u16,
    picking_action: Option<u8>,
    picking_trigger: bool,
    cx: &mut Cx,
) -> Div {
    let act_slot = |id: &'static str, lbl: &'static str, code: u16, which: u8, cx: &mut Cx| {
        action_slot_btn(id, lbl, code, picking_action == Some(which)).on_click(cx.listener(move |this, _, _, cx| {
            if let Some(AdvEditor::ModTap { picking_action, picking_trigger, .. }) = &mut this.adv_editor {
                *picking_action = if *picking_action == Some(which) { None } else { Some(which) };
                *picking_trigger = false;
            }
            cx.notify();
        }))
    };
    c = c
        .child(editor_header(&format!("Mod Tap · {}", layer_short_name(layer)), cx))
        .child(key_slot_btn("adv-mt-trig", "TRIGGER KEY", target, picking_trigger).on_click(cx.listener(|this, _, _, cx| {
            if let Some(AdvEditor::ModTap { picking_trigger, picking_action, .. }) = &mut this.adv_editor {
                *picking_trigger = true;
                *picking_action = None;
            }
            cx.notify();
        })))
        .child(
            div().flex().gap_3().w_full()
                .child(act_slot("adv-mt-tap", "TAP ACTION (SHORT PRESS)", tap, 0, cx))
                .child(act_slot("adv-mt-hold", "HOLD ACTION", hold, 1, cx)),
        );

    if let Some(which) = picking_action {
        c = c.child(inline_keycode_picker(app, cx, true, move |this, code| {
            if let Some(AdvEditor::ModTap { tap, hold, picking_action, .. }) = &mut this.adv_editor {
                if which == 0 { *tap = code; } else { *hold = code; }
                *picking_action = None;
            }
        }));
    }

    c.child(
        inset_box().gap_2()
            .child(
                row().justify_between()
                    .child(txt("Hold time", 13.0, FontWeight::SEMIBOLD, TEXT))
                    .child(
                        row().gap_2()
                            .child(button("mt-ms-m", "-10", hold_ms > MT_HOLD_MS_MIN).on_click(cx.listener(|this, _, _, cx| {
                                if let Some(AdvEditor::ModTap { hold_ms, .. }) = &mut this.adv_editor {
                                    *hold_ms = hold_ms.saturating_sub(MT_HOLD_MS_STEP).max(MT_HOLD_MS_MIN);
                                }
                                cx.notify();
                            })))
                            .child(mono(format!("{hold_ms} ms"), 14.0, FontWeight::BOLD, accent()).w(px(68.)).text_center())
                            .child(button("mt-ms-p", "+10", hold_ms < MT_HOLD_MS_MAX).on_click(cx.listener(|this, _, _, cx| {
                                if let Some(AdvEditor::ModTap { hold_ms, .. }) = &mut this.adv_editor {
                                    *hold_ms = (*hold_ms + MT_HOLD_MS_STEP).min(MT_HOLD_MS_MAX);
                                }
                                cx.notify();
                            }))),
                    ),
            )
            .child(
                row().gap_2().child(small_text("Presets:")).children([100u16, 150, 200, 250, 300].map(|ms| {
                    let on = hold_ms == ms;
                    mono(format!("{ms} ms"), 11.0, if on { FontWeight::BOLD } else { FontWeight::NORMAL }, if on { on_accent() } else { BODY })
                        .id(("mt-pre", ms as usize)).px_2().py(px(3.)).rounded_sm()
                        .bg(rgb(if on { accent() } else { PANEL })).cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(AdvEditor::ModTap { hold_ms, .. }) = &mut this.adv_editor { *hold_ms = ms; }
                            cx.notify();
                        }))
                })),
            ),
    )
    .child(small_text("Mod Tap supports basic keyboard keys (0x04–0xFF) for Tap and Hold."))
    .child(div().flex_1())
    .child(editor_footer(target.is_some() && tap != 0 && hold != 0, cx))
}

#[allow(clippy::too_many_arguments)]
fn toggle_editor(
    mut c: Div,
    app: &Leiifa,
    layer: Layer,
    target: Option<(u8, u8)>,
    key: u16,
    picking_action: bool,
    picking_trigger: bool,
    cx: &mut Cx,
) -> Div {
    c = c
        .child(editor_header(&format!("Toggle Key · {}", layer_short_name(layer)), cx))
        .child(key_slot_btn("adv-tgl-trig", "TRIGGER KEY", target, picking_trigger).on_click(cx.listener(|this, _, _, cx| {
            if let Some(AdvEditor::Toggle { picking_trigger, picking_action, .. }) = &mut this.adv_editor {
                *picking_trigger = true;
                *picking_action = false;
            }
            cx.notify();
        })))
        .child(action_slot_btn("adv-tgl-act", "KEY TO LATCH ON TAP", key, picking_action).on_click(cx.listener(|this, _, _, cx| {
            if let Some(AdvEditor::Toggle { picking_action, picking_trigger, .. }) = &mut this.adv_editor {
                *picking_action = !*picking_action;
                *picking_trigger = false;
            }
            cx.notify();
        })));

    if picking_action {
        c = c.child(inline_keycode_picker(app, cx, false, |this, code| {
            if let Some(AdvEditor::Toggle { key, picking_action, .. }) = &mut this.adv_editor {
                *key = code;
                *picking_action = false;
            }
        }));
    }

    c.child(info_box("A short press latches the key down; the next short press releases it. Holding the key works like a normal press (firmware timer is fixed at 200 ms)."))
        .child(div().flex_1())
        .child(editor_footer(target.is_some() && key != 0, cx))
}

fn editor_footer(ready: bool, cx: &mut Cx) -> Div {
    row()
        .justify_end().gap_3().pt_2()
        .child(button("adv-cancel", "Cancel", true).on_click(cx.listener(|this, _, _, cx| {
            close_adv_editor(this);
            cx.notify();
        })))
        .child(primary("adv-save", "Save to draft", ready).on_click(cx.listener(move |this, _, _, cx| {
            if ready { this.commit_adv_editor(cx); cx.notify(); }
        })))
}

fn dks_covered(evs: &[DksEvent; 4]) -> [bool; 4] {
    let mut cov = [false; 4];
    for (p, ev) in evs.iter().enumerate() {
        if let DksEvent::HoldUntil(end) = *ev {
            for c in cov.iter_mut().take((end as usize).saturating_sub(1).min(3)).skip(p + 1) { *c = true; }
        }
    }
    cov
}

fn cycle_dks_point(evs: &mut [DksEvent; 4], p: usize) {
    let next = match evs[p] {
        DksEvent::None => DksEvent::Tap,
        DksEvent::Tap if p < 3 => DksEvent::HoldUntil((p + 2) as u8),
        DksEvent::HoldUntil(end) if (end as usize) < 4 => DksEvent::HoldUntil(end + 1),
        _ => DksEvent::None,
    };
    if let DksEvent::HoldUntil(end) = next {
        for item in evs.iter_mut().take((end as usize).saturating_sub(1).min(3)).skip(p + 1) { *item = DksEvent::None; }
    }
    evs[p] = next;
}

/// Right card: `Active Advanced Keys N / 20`.
fn active_list_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let mut rows: Vec<AnyElement> = Vec::new();
    let total = app.draft().map_or(0, |d| draft::advanced_usage(d).total());

    if let Some(d) = app.draft() {
        let stored = app.stored();
        for (slot, &pair) in d.key_pairs.iter().enumerate() {
            if pair.mode == PairMode::None { continue; }
            let slot_u8 = slot as u8;
            let is_socd = pair.mode != PairMode::RappySnappy;
            let sub = format!(
                "{} · {:.2} mm · RT {} · Win Base",
                draft::pair_mode_name(pair.mode),
                pair.travel_mm,
                if pair.rapid_trigger { "on" } else { "off" }
            );
            let dirty = stored.is_some_and(|s| !draft::same_key_pair(&s.key_pairs.get(slot).copied().unwrap_or_default(), &pair));
            rows.push(
                active_row(
                    ("act-pair", slot),
                    if is_socd { "SOCD" } else { "RS" },
                    format!("{} + {}", pos_label(pair.key1), pos_label(pair.key2)),
                    sub,
                    dirty,
                    cx.listener(move |this, _, _, cx| {
                        this.active_layer = Layer::WinBase;
                        this.adv_editor = Some(AdvEditor::Pair {
                            slot: Some(slot_u8),
                            is_socd,
                            mode: pair.mode,
                            key1: Some(pair.key1),
                            key2: Some(pair.key2),
                            travel_mm: pair.travel_mm,
                            rapid_trigger: pair.rapid_trigger,
                            picking_key: 0,
                        });
                        cx.notify();
                    }),
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.drafts.edit(|p| draft::remove_pair_in_draft(p, slot_u8));
                        cx.notify();
                    }),
                )
                .into_any_element(),
            );
        }

        for (idx, b) in advanced::find_advanced_bindings(&draft::flat_keymap(&d.keymap)).into_iter().enumerate() {
            let Ok(layer) = Layer::from_index(b.layer) else { continue };
            let i = proto::key_index(b.row as usize, b.col as usize);
            let dirty = stored.is_some_and(|s| {
                s.keymap.layers[b.layer as usize][i] != d.keymap.layers[b.layer as usize][i]
                    || match b.target {
                        AdvancedRef::Dks(sl) => s.dks.get(&sl) != d.dks.get(&sl),
                        AdvancedRef::Mt(sl) | AdvancedRef::Tgl(sl) => s.tap_dance.get(&sl) != d.tap_dance.get(&sl),
                    }
            });
            let (badge_txt, sub, next_editor) = match b.target {
                AdvancedRef::Dks(slot) => {
                    let dks = d.dks.get(&slot).copied().unwrap_or_default();
                    let names: Vec<String> = dks.bindings.iter().filter(|x| x.keycode != 0).map(|x| keycap_label(x.keycode, false)).collect();
                    let sub = format!("{} · {}", if names.is_empty() { "No bindings".into() } else { names.join(", ") }, layer_short_name(layer));
                    let mut edit_rows = [(0u16, [DksEvent::None; 4]); 4];
                    for (ri, bind) in dks.bindings.iter().enumerate() { edit_rows[ri] = (bind.keycode, bind.events()); }
                    ("DKS", sub, AdvEditor::Dks { layer, target: Some((b.row, b.col)), rows: edit_rows, picking_row: None, picking_trigger: false })
                }
                AdvancedRef::Mt(slot) => {
                    let td = d.tap_dance.get(&slot).copied().unwrap_or(TapDance { tap: 0, hold: 0, timer_ms: 200 });
                    let sub = format!("Tap {} / Hold {} · {} ms · {}", keycap_label(td.tap, false), keycap_label(td.hold, false), td.timer_ms, layer_short_name(layer));
                    ("MT", sub, AdvEditor::ModTap {
                        layer, target: Some((b.row, b.col)), tap: td.tap, hold: td.hold,
                        hold_ms: td.timer_ms.clamp(MT_HOLD_MS_MIN, MT_HOLD_MS_MAX), picking_action: None, picking_trigger: false,
                    })
                }
                AdvancedRef::Tgl(slot) => {
                    let td = d.tap_dance.get(&slot).copied().unwrap_or_default();
                    let sub = format!("Toggle {} · {}", keycap_label(td.tap, false), layer_short_name(layer));
                    ("TGL", sub, AdvEditor::Toggle { layer, target: Some((b.row, b.col)), key: td.tap, picking_action: false, picking_trigger: false })
                }
            };
            rows.push(
                active_row(
                    ("act-km", idx),
                    badge_txt,
                    pos_label((b.row, b.col)),
                    sub,
                    dirty,
                    cx.listener(move |this, _, _, cx| {
                        this.active_layer = layer;
                        this.adv_editor = Some(next_editor.clone());
                        cx.notify();
                    }),
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.drafts.edit(|p| draft::remove_keymap_advanced(p, layer, b.row, b.col));
                        cx.notify();
                    }),
                )
                .into_any_element(),
            );
        }
    }

    let (fg, bg, border) = if total >= MAX_ADVANCED_KEYS { (WARN, WARN_BG, WARN_BORDER) } else { (TEXT, FIELD, LINE) };
    let counter = status_pill(format!("{total} / {MAX_ADVANCED_KEYS}"), fg, bg, border).font_family(MONO_FONT);

    let c = card()
        .flex_1().min_h(px(360.)).p_5().gap_3()
        .child(row().gap_3().child(card_title("Active Advanced Keys", false, true)).child(counter));

    if rows.is_empty() {
        c.child(body_text("No Advanced Keys configured yet. Select one from the list to add it.", false))
    } else {
        c.child(col().id("adv-active-list").gap_2().w_full().max_h(px(420.)).overflow_y_scroll().children(rows))
    }
}

#[allow(clippy::too_many_arguments)]
fn active_row(
    id: (&'static str, usize),
    badge_txt: &'static str,
    title: String,
    sub: String,
    dirty: bool,
    on_edit: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
    on_delete: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    let r = row()
        .id(id).relative().gap_3().w_full().p_3().rounded_lg()
        .border_1().border_color(rgb(if dirty { accent() } else { LINE })).cursor_pointer()
        .child(
            row().w(px(44.)).h(px(28.)).flex_none().justify_center().rounded_md().bg(rgb(FIELD))
                .border_1().border_color(rgb(LINE_SUBTLE)).font_family(MONO_FONT).text_size(px(11.))
                .font_weight(FontWeight::BOLD).text_color(rgb(accent())).child(badge_txt),
        )
        .child(
            col().flex_1().min_w_0()
                .child(txt(title, 13.5, FontWeight::SEMIBOLD, TEXT))
                .child(mono(sub, 11.5, FontWeight::NORMAL, MUTED)),
        )
        .child(
            icon_box(28.0)
                .id(("act-del", id.1 + if id.0 == "act-pair" { 0 } else { 100 }))
                .rounded_md().border_1().border_color(gpui::transparent_black()).cursor_pointer()
                .hover(|s| s.bg(rgb(BAD_BG)).border_color(rgb(BAD_BORDER)))
                .child(icon(glyph::TRASH).size(px(15.)).text_color(rgb(BAD)))
                .on_click(on_delete),
        )
        .on_click(on_edit);
    fx::hover_bg(r, format!("arow-{}-{}", id.0, id.1), Some(PANEL_HI), PANEL_HOVER, true)
}

/// Build a `Dks` struct from editor rows and save it (or other editor types) into `app.drafts`.
pub fn commit_editor(app: &mut Leiifa, cx: &mut Cx) {
    let Some(ed) = app.adv_editor.clone() else { return };
    let mut res: anyhow::Result<u8> = Ok(0);
    match ed {
        AdvEditor::Pair { slot, mode, key1: Some(k1), key2: Some(k2), travel_mm, rapid_trigger, .. } => {
            let pair = KeyPair { mode, travel_mm, follow_global: true, rapid_trigger, key1: k1, key2: k2, layer: 0 };
            app.drafts.edit(|p| res = draft::set_pair_in_draft(p, slot, pair));
        }
        AdvEditor::Dks { layer, target: Some((r, c)), rows, .. } => {
            let mut dks = Dks::default();
            for (ri, (code, evs)) in rows.into_iter().enumerate() {
                if code != 0 {
                    match DksBinding::from_events(code, evs) {
                        Ok(b) => dks.bindings[ri] = b,
                        Err(e) => { res = Err(e); break; }
                    }
                }
            }
            if res.is_ok() { app.drafts.edit(|p| res = draft::set_dks_on_key(p, layer, r, c, dks)); }
        }
        AdvEditor::ModTap { layer, target: Some((r, c)), tap, hold, hold_ms, .. } => {
            app.drafts.edit(|p| res = draft::set_mt_on_key(p, layer, r, c, HoldTap { tap, hold, hold_ms }));
        }
        AdvEditor::Toggle { layer, target: Some((r, c)), key, .. } => {
            app.drafts.edit(|p| res = draft::set_tgl_on_key(p, layer, r, c, Toggle { key }));
        }
        _ => return,
    }
    if let Err(e) = res {
        app.toast(true, "Couldn't add advanced key", vec![format!("{e:#}")], cx);
    } else {
        close_adv_editor(app);
    }
}

/// Tag to display on a keycap on the Advanced Keys page (`"DKS"`, `"MT"`, `"TGL"`, `"RS"`, `"SOCD"`).
pub fn key_advanced_badge(app: &Leiifa, i: usize) -> Option<&'static str> {
    let d = app.draft()?;
    let code = d.keymap.layers.get(app.active_layer as usize).and_then(|v| v.get(i)).copied().unwrap_or(0);
    if let Some(adv) = advanced::classify_keycode(code) {
        return Some(match adv { AdvancedRef::Dks(_) => "DKS", AdvancedRef::Mt(_) => "MT", AdvancedRef::Tgl(_) => "TGL" });
    }
    if app.active_layer == Layer::WinBase {
        let pos = ((i / COLS) as u8, (i % COLS) as u8);
        for p in &d.key_pairs {
            if p.mode != PairMode::None && (p.key1 == pos || p.key2 == pos) {
                return Some(if p.mode == PairMode::RappySnappy { "RS" } else { "SOCD" });
            }
        }
    }
    None
}
