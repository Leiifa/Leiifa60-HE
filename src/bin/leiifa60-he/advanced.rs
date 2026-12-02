//! Milestone 6: Advanced Keys page (Rappy Snappy, Snappy Tappy / SOCD,
//! Dynamic Keystroke / DKS, Mod Tap, Toggle Key) + Active Advanced Keys N / 20.

use crate::fx;
use crate::remap::{inline_keycode_picker, keycap_label, layer_short_name, pos_label};
use crate::theme::*;
use crate::widgets::*;
use crate::Leiifa;
use gpui::{AnyElement, Context, Div, FontWeight, Stateful, div, prelude::*, px, rgb};
use madctl::draft;
use madctl::features::advanced::{
    self, AdvancedRef, Dks, DksBinding, DksEvent, HoldTap, KeyPair, MAX_ADVANCED_KEYS, MT_HOLD_MS_MAX, MT_HOLD_MS_MIN, MT_HOLD_MS_STEP,
    PAIR_TRAVEL_MAX_MM, PAIR_TRAVEL_MIN_MM, PAIR_TRAVEL_STEP_MM, PairMode, TapDance, Toggle,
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
        let mut out = Vec::new();
        match self {
            AdvEditor::Pair { key1, key2, .. } => {
                if let Some((r, c)) = key1 {
                    out.push(proto::key_index(*r as usize, *c as usize));
                }
                if let Some((r, c)) = key2 {
                    out.push(proto::key_index(*r as usize, *c as usize));
                }
            }
            AdvEditor::Dks { target, .. } | AdvEditor::ModTap { target, .. } | AdvEditor::Toggle { target, .. } => {
                if let Some((r, c)) = target {
                    out.push(proto::key_index(*r as usize, *c as usize));
                }
            }
        }
        out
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
                    if *key2 == Some((row, col)) {
                        *key2 = None;
                    }
                    *picking_key = 1;
                } else {
                    *key2 = Some((row, col));
                    if *key1 == Some((row, col)) {
                        *key1 = None;
                        *picking_key = 0;
                    } else {
                        *picking_key = 0;
                    }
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

/// Top-level two-card layout for the Advanced Keys page.
pub fn advanced_page(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    div()
        .flex()
        .gap_4()
        .w_full()
        .items_start()
        .child(left_card(app, cx))
        .child(active_list_card(app, cx))
}

fn type_badge(code: &'static str) -> Div {
    div()
        .size(px(40.))
        .flex_none()
        .rounded_lg()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(LINE))
        .flex()
        .items_center()
        .justify_center()
        .font_family(MONO_FONT)
        .text_size(px(if code.len() > 3 { 10. } else { 11.5 }))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(accent()))
        .child(code)
}

fn left_card(app: &Leiifa, cx: &mut Cx) -> Div {
    if let Some(ed) = &app.adv_editor {
        return editor_card(app, ed, cx);
    }

    let loaded = app.draft().is_some();
    let used = app.draft().map_or(0, |d| draft::advanced_usage(d).total());
    let full = used >= MAX_ADVANCED_KEYS;
    let enabled = loaded && !full;

    let types: [(&'static str, &'static str, &'static str, &'static str, u8); 5] = [
        (
            "adv-rs",
            "RS",
            "Rappy Snappy",
            "Rappy Snappy monitors the 2 selected keys and activates whichever key is pressed down further.",
            0,
        ),
        (
            "adv-socd",
            "SOCD",
            "Snappy Tappy (SOCD)",
            "Snappy Tappy (SOCD Cleaning) monitors the 2 selected keys and activates them based on your chosen priority.",
            1,
        ),
        (
            "adv-dks",
            "DKS",
            "Dynamic Keystroke (DKS)",
            "4 different actions on a single key based on key position. Activate 1 up to 4 bindings on 4 different parts of the key press.",
            2,
        ),
        (
            "adv-mt",
            "MT",
            "Mod Tap",
            "2 different actions on a single key based on press behaviour. Hold the key down for the first action or tap the key for the second action.",
            3,
        ),
        (
            "adv-tgl",
            "TGL",
            "Toggle Key",
            "Lock an action between its on and off state by tapping the key. Activate the normal key behaviour by holding down the key.",
            4,
        ),
    ];

    let tiles = types.into_iter().map(|(id, badge_txt, title, desc, kind)| {
        let tile = div()
            .id(id)
            .flex()
            .items_center()
            .gap_4()
            .w_full()
            .p_4()
            .rounded_lg()
            .border_1()
            .border_color(rgb(LINE))
            .when(!enabled, |d| d.opacity(0.45))
            .when(enabled, |d| d.cursor_pointer().hover(|s| s.border_color(rgb(accent()))))
            .child(type_badge(badge_txt))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(px(15.)).font_weight(FontWeight::BOLD).text_color(rgb(TEXT)).child(title))
                    .child(div().text_size(px(13.)).line_height(px(18.)).text_color(rgb(MUTED)).child(desc)),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if enabled {
                    this.open_new_adv_editor(kind);
                    cx.notify();
                }
            }));
        fx::hover_bg(tile, format!("adv-tile-{kind}"), Some(PANEL_HI), PANEL_HOVER, enabled)
    });

    card()
        .flex_1()
        .min_h(px(360.))
        .p_5()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(card_title("Add Advanced Key", false, true))
                .child(unverified_badge()),
        )
        .child(body_text(
            "To create a binding, first select a type of advanced key from the list below. Then follow further instructions.",
            true,
        ))
        .when(full, |d| {
            d.child(info_box("All 20 advanced-key slots are in use. Delete an existing binding on the right to add a new one."))
        })
        .child(div().flex().flex_col().gap(px(10.)).pt_1().w_full().children(tiles))
}

fn editor_header(title: &str, cx: &mut Cx) -> Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .w_full()
        .child(
            div()
                .id("adv-back")
                .size(px(30.))
                .rounded_md()
                .bg(rgb(PANEL_HI))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(PANEL_HOVER)))
                .child(icon(glyph::ARROW_BACK).size(px(16.)).text_color(rgb(TEXT)))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.adv_editor = None;
                    this.adv_key_search.clear();
                    this.adv_key_search_active = false;
                    cx.notify();
                })),
        )
        .child(div().flex_1().text_size(px(18.)).font_weight(FontWeight::BOLD).text_color(rgb(TEXT)).child(title.to_string()))
        .child(unverified_badge())
}

fn key_slot_btn(id: &'static str, title: &str, pos: Option<(u8, u8)>, picking: bool) -> Stateful<Div> {
    let val = pos.map_or_else(|| "Click a key above".to_string(), pos_label);
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap(px(2.))
        .flex_1()
        .px_3()
        .py_2()
        .rounded_lg()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(if picking { accent() } else { LINE }))
        .cursor_pointer()
        .child(div().text_size(px(11.)).font_weight(FontWeight::BOLD).text_color(rgb(MUTED)).child(title.to_string()))
        .child(
            div()
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(if pos.is_some() { accent() } else { BODY }))
                .child(val),
        )
}

fn editor_card(app: &Leiifa, ed: &AdvEditor, cx: &mut Cx) -> Div {
    let mut c = card().flex_1().min_h(px(360.)).p_5().gap_4();

    match ed.clone() {
        AdvEditor::Pair { slot, is_socd, mode, key1, key2, travel_mm, rapid_trigger, picking_key } => {
            let title = if is_socd {
                if slot.is_some() { "Edit Snappy Tappy (SOCD)" } else { "New Snappy Tappy (SOCD)" }
            } else if slot.is_some() {
                "Edit Rappy Snappy"
            } else {
                "New Rappy Snappy"
            };
            c = c.child(editor_header(title, cx)).child(small_text(
                "Click Key 1 or Key 2 below, then click the key on the keyboard above. Key pairs always apply on Win Base (layer 0).",
            ));
            // Key 1 & Key 2 selectors
            c = c.child(
                div()
                    .flex()
                    .gap_3()
                    .w_full()
                    .child(key_slot_btn("adv-p-k1", "KEY 1", key1, picking_key == 0).on_click(cx.listener(|this, _, _, cx| {
                        if let Some(AdvEditor::Pair { picking_key, .. }) = &mut this.adv_editor {
                            *picking_key = 0;
                        }
                        cx.notify();
                    })))
                    .child(key_slot_btn("adv-p-k2", "KEY 2", key2, picking_key == 1).on_click(cx.listener(|this, _, _, cx| {
                        if let Some(AdvEditor::Pair { picking_key, .. }) = &mut this.adv_editor {
                            *picking_key = 1;
                        }
                        cx.notify();
                    }))),
            );
            // SOCD Priority Mode selector
            if is_socd {
                let modes = [
                    ("socd-last", "Last Input", PairMode::SocdLastInput),
                    ("socd-k1", "Key 1 Wins", PairMode::SocdKey1Wins),
                    ("socd-k2", "Key 2 Wins", PairMode::SocdKey2Wins),
                    ("socd-neu", "Neutral", PairMode::SocdNeutral),
                ];
                c = c
                    .child(caps_label("PRIORITY MODE"))
                    .child(div().flex().flex_wrap().gap_2().children(modes.map(|(id, lbl, m)| {
                        let on = mode == m;
                        div()
                            .id(id)
                            .px_3()
                            .py(px(7.))
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(if on { accent() } else { LINE }))
                            .bg(rgb(if on { PANEL_HI } else { FIELD }))
                            .text_size(px(13.))
                            .font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                            .text_color(rgb(if on { accent() } else { TEXT }))
                            .cursor_pointer()
                            .child(lbl)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(AdvEditor::Pair { mode, .. }) = &mut this.adv_editor {
                                    *mode = m;
                                }
                                cx.notify();
                            }))
                    })));
            }
            // Trigger travel stepper (0.10..=3.50 mm, step 0.02)
            c = c.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .p_3()
                    .rounded_lg()
                    .bg(rgb(FIELD))
                    .border_1()
                    .border_color(rgb(LINE_SUBTLE))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("Trigger travel"))
                            .child(small_text("0.10 – 3.50 mm (step 0.02 mm)")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(button("adv-tr-m10", "-0.10", travel_mm > PAIR_TRAVEL_MIN_MM + 0.001).on_click(cx.listener(|this, _, _, cx| {
                                if let Some(AdvEditor::Pair { travel_mm, .. }) = &mut this.adv_editor {
                                    *travel_mm = ((*travel_mm - 0.10) * 50.0).round() / 50.0;
                                    *travel_mm = travel_mm.clamp(PAIR_TRAVEL_MIN_MM, PAIR_TRAVEL_MAX_MM);
                                }
                                cx.notify();
                            })))
                            .child(button("adv-tr-m", "-", travel_mm > PAIR_TRAVEL_MIN_MM + 0.001).on_click(cx.listener(|this, _, _, cx| {
                                if let Some(AdvEditor::Pair { travel_mm, .. }) = &mut this.adv_editor {
                                    *travel_mm = ((*travel_mm - PAIR_TRAVEL_STEP_MM) * 50.0).round() / 50.0;
                                    *travel_mm = travel_mm.clamp(PAIR_TRAVEL_MIN_MM, PAIR_TRAVEL_MAX_MM);
                                }
                                cx.notify();
                            })))
                            .child(
                                div()
                                    .w(px(68.))
                                    .text_center()
                                    .font_family(MONO_FONT)
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(accent()))
                                    .child(format!("{travel_mm:.2} mm")),
                            )
                            .child(button("adv-tr-p", "+", travel_mm < PAIR_TRAVEL_MAX_MM - 0.001).on_click(cx.listener(|this, _, _, cx| {
                                if let Some(AdvEditor::Pair { travel_mm, .. }) = &mut this.adv_editor {
                                    *travel_mm = ((*travel_mm + PAIR_TRAVEL_STEP_MM) * 50.0).round() / 50.0;
                                    *travel_mm = travel_mm.clamp(PAIR_TRAVEL_MIN_MM, PAIR_TRAVEL_MAX_MM);
                                }
                                cx.notify();
                            })))
                            .child(button("adv-tr-p10", "+0.10", travel_mm < PAIR_TRAVEL_MAX_MM - 0.001).on_click(cx.listener(|this, _, _, cx| {
                                if let Some(AdvEditor::Pair { travel_mm, .. }) = &mut this.adv_editor {
                                    *travel_mm = ((*travel_mm + 0.10) * 50.0).round() / 50.0;
                                    *travel_mm = travel_mm.clamp(PAIR_TRAVEL_MIN_MM, PAIR_TRAVEL_MAX_MM);
                                }
                                cx.notify();
                            }))),
                    ),
            );
            // Quick trigger (Rapid Trigger) toggle
            c = c.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .p_3()
                    .rounded_lg()
                    .bg(rgb(FIELD))
                    .border_1()
                    .border_color(rgb(LINE_SUBTLE))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("Quick trigger (Rapid Trigger)"))
                            .child(small_text("Enable Rapid Trigger behaviour for both keys in the pair.")),
                    )
                    .child(
                        div()
                            .id("adv-p-rt")
                            .cursor_pointer()
                            .child(toggle(Some(rapid_trigger), true))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(AdvEditor::Pair { rapid_trigger, .. }) = &mut this.adv_editor {
                                    *rapid_trigger = !*rapid_trigger;
                                }
                                cx.notify();
                            })),
                    ),
            );
            let ready = key1.is_some() && key2.is_some() && key1 != key2;
            c = c.child(div().flex_1()).child(editor_footer(ready, cx));
        }

        AdvEditor::Dks { layer, target, rows, picking_row, picking_trigger } => {
            c = c
                .child(editor_header(&format!("Dynamic Keystroke · {}", layer_short_name(layer)), cx))
                .child(key_slot_btn("adv-dks-trig", "TRIGGER KEY", target, picking_trigger).on_click(cx.listener(|this, _, _, cx| {
                    if let Some(AdvEditor::Dks { picking_trigger, picking_row, .. }) = &mut this.adv_editor {
                        *picking_trigger = true;
                        *picking_row = None;
                    }
                    cx.notify();
                })));

            // Point headers
            c = c.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .child(div().w(px(92.)).text_size(px(11.)).font_weight(FontWeight::BOLD).text_color(rgb(MUTED)).child("BINDING"))
                    .children(["↓ 1.0 mm", "↓ 3.0 mm", "↑ 3.0 mm", "↑ 1.0 mm"].map(|lbl| {
                        div()
                            .flex_1()
                            .text_center()
                            .font_family(MONO_FONT)
                            .text_size(px(11.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(MUTED))
                            .child(lbl)
                    })),
            );

            // 4 binding rows
            for ri in 0..4usize {
                let (code, evs) = rows[ri];
                let covered = dks_covered(&evs);
                let picking_this = picking_row == Some(ri as u8);
                let mut row_div = div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .p_2()
                    .rounded_md()
                    .bg(rgb(FIELD))
                    .border_1()
                    .border_color(rgb(LINE_SUBTLE))
                    .child(
                        div()
                            .id(("dks-k", ri))
                            .w(px(92.))
                            .h(px(30.))
                            .px_2()
                            .rounded_sm()
                            .bg(rgb(PANEL))
                            .border_1()
                            .border_color(rgb(if picking_this { accent() } else { LINE }))
                            .flex()
                            .items_center()
                            .justify_between()
                            .cursor_pointer()
                            .text_size(px(12.))
                            .text_color(rgb(if code != 0 { TEXT } else { MUTED }))
                            .child(if code != 0 { keycap_label(code, false) } else { format!("Key {}", ri + 1) })
                            .when(code != 0, |d| {
                                d.child(
                                    div()
                                        .id(("dks-clr", ri))
                                        .cursor_pointer()
                                        .child(icon(glyph::CLOSE).size(px(12.)).text_color(rgb(MUTED)))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            if let Some(AdvEditor::Dks { rows, .. }) = &mut this.adv_editor {
                                                rows[ri] = (0, [DksEvent::None; 4]);
                                            }
                                            cx.notify();
                                        })),
                                )
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(AdvEditor::Dks { picking_row, picking_trigger, .. }) = &mut this.adv_editor {
                                    *picking_row = if *picking_row == Some(ri as u8) { None } else { Some(ri as u8) };
                                    *picking_trigger = false;
                                }
                                cx.notify();
                            })),
                    );
                for pi in 0..4usize {
                    let ev = evs[pi];
                    let cov = covered[pi];
                    let (lbl, active) = if cov {
                        ("━━".to_string(), true)
                    } else {
                        match ev {
                            DksEvent::None => ("·".to_string(), false),
                            DksEvent::Tap => ("Tap".to_string(), true),
                            DksEvent::HoldUntil(end) => (format!("Hold→{end}"), true),
                        }
                    };
                    row_div = row_div.child(
                        div()
                            .id(("dks-pt", ri * 4 + pi))
                            .flex_1()
                            .h(px(30.))
                            .rounded_sm()
                            .bg(rgb(if active { accent() } else { PANEL }))
                            .text_size(px(11.))
                            .font_weight(if active { FontWeight::BOLD } else { FontWeight::NORMAL })
                            .text_color(rgb(if active { on_accent() } else { MUTED }))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(code != 0 && !cov, |d| d.cursor_pointer())
                            .when(code == 0, |d| d.opacity(0.35))
                            .child(lbl)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !cov
                                    && let Some(AdvEditor::Dks { rows, .. }) = &mut this.adv_editor
                                    && rows[ri].0 != 0
                                {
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
                        if rows[r].1 == [DksEvent::None; 4] {
                            rows[r].1[0] = DksEvent::Tap;
                        }
                        *picking_row = None;
                    }
                }));
            }

            let has_any = rows.iter().any(|(code, evs)| *code != 0 && *evs != [DksEvent::None; 4]);
            c = c
                .child(small_text("Click a point cell to cycle: None → Tap → Hold to later point. Travel depths (1.0 / 3.0 mm) are fixed by HE 1.01 firmware."))
                .child(div().flex_1())
                .child(editor_footer(target.is_some() && has_any, cx));
        }

        AdvEditor::ModTap { layer, target, tap, hold, hold_ms, picking_action, picking_trigger } => {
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
                    div()
                        .flex()
                        .gap_3()
                        .w_full()
                        .child(action_slot_btn("adv-mt-tap", "TAP ACTION (SHORT PRESS)", tap, picking_action == Some(0)).on_click(
                            cx.listener(|this, _, _, cx| {
                                if let Some(AdvEditor::ModTap { picking_action, picking_trigger, .. }) = &mut this.adv_editor {
                                    *picking_action = if *picking_action == Some(0) { None } else { Some(0) };
                                    *picking_trigger = false;
                                }
                                cx.notify();
                            }),
                        ))
                        .child(action_slot_btn("adv-mt-hold", "HOLD ACTION", hold, picking_action == Some(1)).on_click(
                            cx.listener(|this, _, _, cx| {
                                if let Some(AdvEditor::ModTap { picking_action, picking_trigger, .. }) = &mut this.adv_editor {
                                    *picking_action = if *picking_action == Some(1) { None } else { Some(1) };
                                    *picking_trigger = false;
                                }
                                cx.notify();
                            }),
                        )),
                );

            if let Some(which) = picking_action {
                c = c.child(inline_keycode_picker(app, cx, true, move |this, code| {
                    if let Some(AdvEditor::ModTap { tap, hold, picking_action, .. }) = &mut this.adv_editor {
                        if which == 0 {
                            *tap = code;
                        } else {
                            *hold = code;
                        }
                        *picking_action = None;
                    }
                }));
            }

            // Hold time stepper + quick presets (10..=1000 ms, step 10)
            c = c.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded_lg()
                    .bg(rgb(FIELD))
                    .border_1()
                    .border_color(rgb(LINE_SUBTLE))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("Hold time"))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(button("mt-ms-m", "-10", hold_ms > MT_HOLD_MS_MIN).on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(AdvEditor::ModTap { hold_ms, .. }) = &mut this.adv_editor {
                                            *hold_ms = hold_ms.saturating_sub(MT_HOLD_MS_STEP).max(MT_HOLD_MS_MIN);
                                        }
                                        cx.notify();
                                    })))
                                    .child(
                                        div()
                                            .w(px(68.))
                                            .text_center()
                                            .font_family(MONO_FONT)
                                            .text_size(px(14.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(rgb(accent()))
                                            .child(format!("{hold_ms} ms")),
                                    )
                                    .child(button("mt-ms-p", "+10", hold_ms < MT_HOLD_MS_MAX).on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(AdvEditor::ModTap { hold_ms, .. }) = &mut this.adv_editor {
                                            *hold_ms = (*hold_ms + MT_HOLD_MS_STEP).min(MT_HOLD_MS_MAX);
                                        }
                                        cx.notify();
                                    }))),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(small_text("Presets:"))
                            .children([100u16, 150, 200, 250, 300].map(|ms| {
                                let on = hold_ms == ms;
                                div()
                                    .id(("mt-pre", ms as usize))
                                    .px_2()
                                    .py(px(3.))
                                    .rounded_sm()
                                    .bg(rgb(if on { accent() } else { PANEL }))
                                    .font_family(MONO_FONT)
                                    .text_size(px(11.))
                                    .font_weight(if on { FontWeight::BOLD } else { FontWeight::NORMAL })
                                    .text_color(rgb(if on { on_accent() } else { BODY }))
                                    .cursor_pointer()
                                    .child(format!("{ms} ms"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(AdvEditor::ModTap { hold_ms, .. }) = &mut this.adv_editor {
                                            *hold_ms = ms;
                                        }
                                        cx.notify();
                                    }))
                            })),
                    ),
            );

            let ready = target.is_some() && tap != 0 && hold != 0;
            c = c
                .child(small_text("Mod Tap supports basic keyboard keys (0x04–0xFF) for Tap and Hold."))
                .child(div().flex_1())
                .child(editor_footer(ready, cx));
        }

        AdvEditor::Toggle { layer, target, key, picking_action, picking_trigger } => {
            c = c
                .child(editor_header(&format!("Toggle Key · {}", layer_short_name(layer)), cx))
                .child(key_slot_btn("adv-tgl-trig", "TRIGGER KEY", target, picking_trigger).on_click(cx.listener(|this, _, _, cx| {
                    if let Some(AdvEditor::Toggle { picking_trigger, picking_action, .. }) = &mut this.adv_editor {
                        *picking_trigger = true;
                        *picking_action = false;
                    }
                    cx.notify();
                })))
                .child(action_slot_btn("adv-tgl-act", "KEY TO LATCH ON TAP", key, picking_action).on_click(cx.listener(
                    |this, _, _, cx| {
                        if let Some(AdvEditor::Toggle { picking_action, picking_trigger, .. }) = &mut this.adv_editor {
                            *picking_action = !*picking_action;
                            *picking_trigger = false;
                        }
                        cx.notify();
                    },
                )));

            if picking_action {
                c = c.child(inline_keycode_picker(app, cx, false, |this, code| {
                    if let Some(AdvEditor::Toggle { key, picking_action, .. }) = &mut this.adv_editor {
                        *key = code;
                        *picking_action = false;
                    }
                }));
            }

            c = c
                .child(info_box("A short press latches the key down; the next short press releases it. Holding the key works like a normal press (firmware timer is fixed at 200 ms)."))
                .child(div().flex_1())
                .child(editor_footer(target.is_some() && key != 0, cx));
        }
    }

    c
}

fn action_slot_btn(id: &'static str, title: &str, code: u16, picking: bool) -> Stateful<Div> {
    let val = if code != 0 { keycap_label(code, false) } else { "Click to choose".to_string() };
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap(px(2.))
        .flex_1()
        .px_3()
        .py_2()
        .rounded_lg()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(if picking { accent() } else { LINE }))
        .cursor_pointer()
        .child(div().text_size(px(11.)).font_weight(FontWeight::BOLD).text_color(rgb(MUTED)).child(title.to_string()))
        .child(
            div()
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(if code != 0 { TEXT } else { MUTED }))
                .child(val),
        )
}

fn editor_footer(ready: bool, cx: &mut Cx) -> Div {
    div()
        .flex()
        .items_center()
        .justify_end()
        .gap_3()
        .pt_2()
        .child(button("adv-cancel", "Cancel", true).on_click(cx.listener(|this, _, _, cx| {
            this.adv_editor = None;
            this.adv_key_search.clear();
            this.adv_key_search_active = false;
            cx.notify();
        })))
        .child(primary("adv-save", "Save to draft", ready).on_click(cx.listener(move |this, _, _, cx| {
            if ready {
                this.commit_adv_editor(cx);
                cx.notify();
            }
        })))
}

fn dks_covered(evs: &[DksEvent; 4]) -> [bool; 4] {
    let mut cov = [false; 4];
    for (p, ev) in evs.iter().enumerate() {
        if let DksEvent::HoldUntil(end) = *ev {
            let q = (end as usize).saturating_sub(1).min(3);
            for c in cov.iter_mut().take(q).skip(p + 1) {
                *c = true;
            }
        }
    }
    cov
}

fn cycle_dks_point(evs: &mut [DksEvent; 4], p: usize) {
    let next = match evs[p] {
        DksEvent::None => DksEvent::Tap,
        DksEvent::Tap => {
            if p < 3 {
                DksEvent::HoldUntil((p + 2) as u8)
            } else {
                DksEvent::None
            }
        }
        DksEvent::HoldUntil(end) => {
            if (end as usize) < 4 {
                DksEvent::HoldUntil(end + 1)
            } else {
                DksEvent::None
            }
        }
    };
    // Clear any point covered by the new hold so DksBinding::from_events always succeeds.
    if let DksEvent::HoldUntil(end) = next {
        let q = (end as usize).saturating_sub(1).min(3);
        for item in evs.iter_mut().take(q).skip(p + 1) {
            *item = DksEvent::None;
        }
    }
    evs[p] = next;
}

/// Right card: `Active Advanced Keys N / 20` (matching `advanced-main.png`, real 20-slot limit).
fn active_list_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let mut rows: Vec<AnyElement> = Vec::new();
    let total = app.draft().map_or(0, |d| draft::advanced_usage(d).total());

    if let Some(d) = app.draft() {
        let stored = app.stored();
        // 1. Key pairs (Rappy Snappy & SOCD)
        for (slot, pair) in d.key_pairs.iter().enumerate() {
            if pair.mode == PairMode::None {
                continue;
            }
            let slot_u8 = slot as u8;
            let is_socd = pair.mode != PairMode::RappySnappy;
            let badge_txt = if is_socd { "SOCD" } else { "RS" };
            let title = format!("{} + {}", pos_label(pair.key1), pos_label(pair.key2));
            let sub = format!(
                "{} · {:.2} mm · RT {} · Win Base",
                draft::pair_mode_name(pair.mode),
                pair.travel_mm,
                if pair.rapid_trigger { "on" } else { "off" }
            );
            let dirty = stored.is_some_and(|s| {
                let st_pair = s.key_pairs.get(slot).copied().unwrap_or_default();
                !draft::same_key_pair(&st_pair, pair)
            });
            let pair_copy = *pair;
            rows.push(
                active_row(
                    ("act-pair", slot),
                    badge_txt,
                    title,
                    sub,
                    dirty,
                    cx.listener(move |this, _, _, cx| {
                        this.active_layer = Layer::WinBase;
                        this.adv_editor = Some(AdvEditor::Pair {
                            slot: Some(slot_u8),
                            is_socd,
                            mode: pair_copy.mode,
                            key1: Some(pair_copy.key1),
                            key2: Some(pair_copy.key2),
                            travel_mm: pair_copy.travel_mm,
                            rapid_trigger: pair_copy.rapid_trigger,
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

        // 2. Keymap-bound advanced keys (DKS, MT, TGL)
        for (idx, b) in advanced::find_advanced_bindings(&draft::flat_keymap(&d.keymap)).into_iter().enumerate() {
            let Ok(layer) = Layer::from_index(b.layer) else { continue };
            let key_lbl = pos_label((b.row, b.col));
            let i = proto::key_index(b.row as usize, b.col as usize);
            let dirty = stored.is_some_and(|s| {
                s.keymap.layers[b.layer as usize][i] != d.keymap.layers[b.layer as usize][i]
                    || match b.target {
                        AdvancedRef::Dks(sl) => s.dks.get(&sl) != d.dks.get(&sl),
                        AdvancedRef::Mt(sl) | AdvancedRef::Tgl(sl) => s.tap_dance.get(&sl) != d.tap_dance.get(&sl),
                    }
            });
            match b.target {
                AdvancedRef::Dks(slot) => {
                    let dks = d.dks.get(&slot).copied().unwrap_or_default();
                    let names: Vec<String> = dks.bindings.iter().filter(|x| x.keycode != 0).map(|x| keycap_label(x.keycode, false)).collect();
                    let sub = format!(
                        "{} · {}",
                        if names.is_empty() { "No bindings".into() } else { names.join(", ") },
                        layer_short_name(layer)
                    );
                    rows.push(
                        active_row(
                            ("act-km", idx),
                            "DKS",
                            key_lbl,
                            sub,
                            dirty,
                            cx.listener(move |this, _, _, cx| {
                                this.active_layer = layer;
                                let mut edit_rows = [(0u16, [DksEvent::None; 4]); 4];
                                for (ri, bind) in dks.bindings.iter().enumerate() {
                                    edit_rows[ri] = (bind.keycode, bind.events());
                                }
                                this.adv_editor = Some(AdvEditor::Dks {
                                    layer,
                                    target: Some((b.row, b.col)),
                                    rows: edit_rows,
                                    picking_row: None,
                                    picking_trigger: false,
                                });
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
                AdvancedRef::Mt(slot) => {
                    let td = d.tap_dance.get(&slot).copied().unwrap_or(TapDance { tap: 0, hold: 0, timer_ms: 200 });
                    let sub = format!(
                        "Tap {} / Hold {} · {} ms · {}",
                        keycap_label(td.tap, false),
                        keycap_label(td.hold, false),
                        td.timer_ms,
                        layer_short_name(layer)
                    );
                    rows.push(
                        active_row(
                            ("act-km", idx),
                            "MT",
                            key_lbl,
                            sub,
                            dirty,
                            cx.listener(move |this, _, _, cx| {
                                this.active_layer = layer;
                                this.adv_editor = Some(AdvEditor::ModTap {
                                    layer,
                                    target: Some((b.row, b.col)),
                                    tap: td.tap,
                                    hold: td.hold,
                                    hold_ms: td.timer_ms.clamp(MT_HOLD_MS_MIN, MT_HOLD_MS_MAX),
                                    picking_action: None,
                                    picking_trigger: false,
                                });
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
                AdvancedRef::Tgl(slot) => {
                    let td = d.tap_dance.get(&slot).copied().unwrap_or_default();
                    let sub = format!("Toggle {} · {}", keycap_label(td.tap, false), layer_short_name(layer));
                    rows.push(
                        active_row(
                            ("act-km", idx),
                            "TGL",
                            key_lbl,
                            sub,
                            dirty,
                            cx.listener(move |this, _, _, cx| {
                                this.active_layer = layer;
                                this.adv_editor = Some(AdvEditor::Toggle {
                                    layer,
                                    target: Some((b.row, b.col)),
                                    key: td.tap,
                                    picking_action: false,
                                    picking_trigger: false,
                                });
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
        }
    }

    let counter = if total >= MAX_ADVANCED_KEYS {
        status_pill(format!("{total} / {MAX_ADVANCED_KEYS}"), WARN, WARN_BG, WARN_BORDER).font_family(MONO_FONT)
    } else {
        status_pill(format!("{total} / {MAX_ADVANCED_KEYS}"), TEXT, FIELD, LINE).font_family(MONO_FONT)
    };

    let mut c = card()
        .flex_1()
        .min_h(px(360.))
        .p_5()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(card_title("Active Advanced Keys", false, true))
                .child(counter),
        );

    if rows.is_empty() {
        c = c.child(body_text("No Advanced Keys configured yet. Select one from the list to add it.", false));
    } else {
        c = c.child(
            div()
                .id("adv-active-list")
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .max_h(px(420.))
                .overflow_y_scroll()
                .children(rows),
        );
    }
    c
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
    let row = div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .gap_3()
        .w_full()
        .p_3()
        .rounded_lg()
        .border_1()
        .border_color(rgb(if dirty { accent() } else { LINE }))
        .cursor_pointer()
        .child(
            div()
                .w(px(44.))
                .h(px(28.))
                .flex_none()
                .rounded_md()
                .bg(rgb(FIELD))
                .border_1()
                .border_color(rgb(LINE_SUBTLE))
                .flex()
                .items_center()
                .justify_center()
                .font_family(MONO_FONT)
                .text_size(px(11.))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(accent()))
                .child(badge_txt),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(div().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(TEXT)).child(title))
                .child(mono_text(sub).text_size(px(11.5)).text_color(rgb(MUTED))),
        )
        .child(
            div()
                .id(("act-del", id.1 + if id.0 == "act-pair" { 0 } else { 100 }))
                .size(px(28.))
                .rounded_md()
                .border_1()
                .border_color(gpui::transparent_black())
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(BAD_BG)).border_color(rgb(BAD_BORDER)))
                .child(icon(glyph::TRASH).size(px(15.)).text_color(rgb(BAD)))
                .on_click(on_delete),
        )
        .on_click(on_edit);
    fx::hover_bg(row, format!("arow-{}-{}", id.0, id.1), Some(PANEL_HI), PANEL_HOVER, true)
}

/// Build a `Dks` struct from editor rows and save it (or other editor types) into `app.drafts`.
pub fn commit_editor(app: &mut Leiifa, cx: &mut Cx) {
    let Some(ed) = app.adv_editor.clone() else { return };
    let mut err_msg: Option<String> = None;
    match ed {
        AdvEditor::Pair { slot, mode, key1, key2, travel_mm, rapid_trigger, .. } => {
            let (Some(k1), Some(k2)) = (key1, key2) else { return };
            let pair = KeyPair { mode, travel_mm, follow_global: true, rapid_trigger, key1: k1, key2: k2, layer: 0 };
            app.drafts.edit(|p| {
                if let Err(e) = draft::set_pair_in_draft(p, slot, pair) {
                    err_msg = Some(format!("{e:#}"));
                }
            });
        }
        AdvEditor::Dks { layer, target, rows, .. } => {
            let Some((r, c)) = target else { return };
            let mut dks = Dks::default();
            for (ri, (code, evs)) in rows.into_iter().enumerate() {
                if code != 0 {
                    match DksBinding::from_events(code, evs) {
                        Ok(b) => dks.bindings[ri] = b,
                        Err(e) => {
                            err_msg = Some(format!("{e:#}"));
                            break;
                        }
                    }
                }
            }
            if err_msg.is_none() {
                app.drafts.edit(|p| {
                    if let Err(e) = draft::set_dks_on_key(p, layer, r, c, dks) {
                        err_msg = Some(format!("{e:#}"));
                    }
                });
            }
        }
        AdvEditor::ModTap { layer, target, tap, hold, hold_ms, .. } => {
            let Some((r, c)) = target else { return };
            app.drafts.edit(|p| {
                if let Err(e) = draft::set_mt_on_key(p, layer, r, c, HoldTap { tap, hold, hold_ms }) {
                    err_msg = Some(format!("{e:#}"));
                }
            });
        }
        AdvEditor::Toggle { layer, target, key, .. } => {
            let Some((r, c)) = target else { return };
            app.drafts.edit(|p| {
                if let Err(e) = draft::set_tgl_on_key(p, layer, r, c, Toggle { key }) {
                    err_msg = Some(format!("{e:#}"));
                }
            });
        }
    }
    if let Some(msg) = err_msg {
        app.toast(true, "Couldn't add advanced key", vec![msg], cx);
    } else {
        app.adv_editor = None;
        app.adv_key_search.clear();
        app.adv_key_search_active = false;
    }
}

/// Tag to display on a keycap on the Advanced Keys page (`"DKS"`, `"MT"`, `"TGL"`, `"RS"`, `"SOCD"`).
pub fn key_advanced_badge(app: &Leiifa, i: usize) -> Option<&'static str> {
    let d = app.draft()?;
    let l = app.active_layer as usize;
    let code = d.keymap.layers.get(l).and_then(|v| v.get(i)).copied().unwrap_or(0);
    if let Some(adv) = advanced::classify_keycode(code) {
        return Some(match adv {
            AdvancedRef::Dks(_) => "DKS",
            AdvancedRef::Mt(_) => "MT",
            AdvancedRef::Tgl(_) => "TGL",
        });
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
