//! Milestone 5: Remap & Macros page, shared `LAYERS ?` rail, and searchable
//! collapsible keycode picker (showing only real MAD60 HE V2 keycodes).

use crate::fx;
use crate::help::Topic;
use crate::pages::help;
use crate::theme::*;
use crate::widgets::*;
use crate::Leiifa;
use gpui::{AnyElement, Context, Div, FontWeight, MouseButton, Stateful, div, prelude::*, px, rgb};
use madctl::draft::{self, RemapPreset};
use madctl::features::advanced::{self, AdvancedRef};
use madctl::features::keymap::{self, KC_TRANSPARENT, Layer, MACRO_SLOTS_UI, MacroAction};
use madctl::proto;

type Cx<'a> = Context<'a, Leiifa>;

/// Which sub-tab is active inside the left card on the Remap page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RemapTab {
    Keys,
    Macros,
}

/// How clicking a key in the right-hand picker adds it to the active macro slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MacroAddMode {
    /// Press + delay + release + delay (standard web-driver pair format).
    Tap,
    /// Key down + delay.
    Down,
    /// Key up + delay.
    Up,
}

/// One collapsible category in the key picker (matching the reference's sections).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PickerSection {
    Basic,
    Extended,
    Functions,
    Media,
    Mouse,
    Macros,
}

impl PickerSection {
    pub const ALL: [PickerSection; 6] = [
        PickerSection::Basic,
        PickerSection::Extended,
        PickerSection::Functions,
        PickerSection::Media,
        PickerSection::Mouse,
        PickerSection::Macros,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn title(self) -> &'static str {
        match self {
            PickerSection::Basic => "Basic Characters",
            PickerSection::Extended => "Extended Characters",
            PickerSection::Functions => "Functions",
            PickerSection::Media => "Media and Audio control",
            PickerSection::Mouse => "Mouse",
            PickerSection::Macros => "Macros (M1–M16)",
        }
    }
}

pub struct PickerKey {
    pub code: u16,
    pub label: &'static str,
    pub section: PickerSection,
    pub tags: &'static str,
}

const fn pk(code: u16, label: &'static str, section: PickerSection, tags: &'static str) -> PickerKey {
    PickerKey { code, label, section, tags }
}

use PickerSection::{Basic as BA, Extended as EX, Functions as FN, Macros as MA, Media as ME, Mouse as MO};

/// Every real MAD60 HE V2 keycode organized into the reference's collapsible sections.
/// No fake Profiles (P1–P4), no Fn 2/Fn 3, no blocked bootloader/wipe codes.
pub const PICKER_KEYS: &[PickerKey] = &[
    // ---- Basic Characters (37 keys, matching reference grid order)
    pk(0x0004, "A", BA, "a letter"),
    pk(0x0005, "B", BA, "b letter"),
    pk(0x0006, "C", BA, "c letter"),
    pk(0x0007, "D", BA, "d letter"),
    pk(0x0008, "E", BA, "e letter"),
    pk(0x0009, "F", BA, "f letter"),
    pk(0x000A, "G", BA, "g letter"),
    pk(0x000B, "H", BA, "h letter"),
    pk(0x000C, "I", BA, "i letter"),
    pk(0x000D, "J", BA, "j letter"),
    pk(0x000E, "K", BA, "k letter"),
    pk(0x000F, "L", BA, "l letter"),
    pk(0x0010, "M", BA, "m letter"),
    pk(0x0011, "N", BA, "n letter"),
    pk(0x0012, "O", BA, "o letter"),
    pk(0x0013, "P", BA, "p letter"),
    pk(0x0014, "Q", BA, "q letter"),
    pk(0x0015, "R", BA, "r letter"),
    pk(0x0016, "S", BA, "s letter"),
    pk(0x0017, "T", BA, "t letter"),
    pk(0x0018, "U", BA, "u letter"),
    pk(0x0019, "V", BA, "v letter"),
    pk(0x001A, "W", BA, "w letter"),
    pk(0x001B, "X", BA, "x letter"),
    pk(0x001C, "Y", BA, "y letter"),
    pk(0x001D, "Z", BA, "z letter"),
    pk(0x001E, "1", BA, "1 ! number one"),
    pk(0x001F, "2", BA, "2 @ number two"),
    pk(0x0020, "3", BA, "3 # number three"),
    pk(0x0021, "4", BA, "4 $ number four"),
    pk(0x0022, "5", BA, "5 % number five"),
    pk(0x0023, "6", BA, "6 ^ number six"),
    pk(0x0024, "7", BA, "7 & number seven"),
    pk(0x0025, "8", BA, "8 * number eight"),
    pk(0x0026, "9", BA, "9 ( number nine"),
    pk(0x0027, "0", BA, "0 ) number zero"),
    pk(0x002D, "-", BA, "- _ minus dash underscore"),
    pk(0x002E, "=", BA, "= + equal plus"),
    pk(0x002F, "[", BA, "[ { left bracket"),
    pk(0x0030, "]", BA, "] } right bracket"),
    pk(0x0031, "\\", BA, "\\ | backslash pipe"),
    pk(0x0033, ";", BA, "; : semicolon colon"),
    pk(0x0034, "'", BA, "' \" quote apostrophe"),
    pk(0x0035, "`", BA, "` ~ grave tilde backtick"),
    pk(0x0036, ",", BA, ", < comma"),
    pk(0x0037, ".", BA, ". > dot period"),
    pk(0x0038, "/", BA, "/ ? slash question"),
    // ---- Extended Characters (modifiers, navigation, F1-F12, numpad, ISO)
    pk(0x0029, "Esc", EX, "esc escape"),
    pk(0x002B, "Tab", EX, "tab"),
    pk(0x0039, "Caps", EX, "caps lock capslock"),
    pk(0x002A, "Bksp", EX, "backspace bksp"),
    pk(0x0028, "Enter", EX, "enter return"),
    pk(0x002C, "Space", EX, "space spacebar"),
    pk(0x00E0, "L-Ctrl", EX, "left ctrl control lctrl"),
    pk(0x00E4, "R-Ctrl", EX, "right ctrl control rctrl"),
    pk(0x00E1, "L-Shift", EX, "left shift lshift"),
    pk(0x00E5, "R-Shift", EX, "right shift rshift"),
    pk(0x00E2, "L-Alt", EX, "left alt option lalt"),
    pk(0x00E6, "R-Alt", EX, "right alt option ralt"),
    pk(0x00E3, "L-Win", EX, "left win windows command gui super lwin"),
    pk(0x00E7, "R-Win", EX, "right win windows command gui super rwin"),
    pk(0x0065, "Menu", EX, "menu context app"),
    pk(0x004F, "→", EX, "right arrow"),
    pk(0x0050, "←", EX, "left arrow"),
    pk(0x0051, "↓", EX, "down arrow"),
    pk(0x0052, "↑", EX, "up arrow"),
    pk(0x0046, "Prt Sc", EX, "print screen prtsc screenshot"),
    pk(0x0047, "Scr Lk", EX, "scroll lock scrlk"),
    pk(0x0048, "Pause", EX, "pause break"),
    pk(0x004A, "Home", EX, "home"),
    pk(0x004D, "End", EX, "end"),
    pk(0x0049, "Ins", EX, "insert ins"),
    pk(0x004C, "Del", EX, "delete del"),
    pk(0x004B, "Pg Up", EX, "page up pgup"),
    pk(0x004E, "Pg Dn", EX, "page down pgdn"),
    pk(0x003A, "F1", EX, "f1 function"),
    pk(0x003B, "F2", EX, "f2 function"),
    pk(0x003C, "F3", EX, "f3 function"),
    pk(0x003D, "F4", EX, "f4 function"),
    pk(0x003E, "F5", EX, "f5 function"),
    pk(0x003F, "F6", EX, "f6 function"),
    pk(0x0040, "F7", EX, "f7 function"),
    pk(0x0041, "F8", EX, "f8 function"),
    pk(0x0042, "F9", EX, "f9 function"),
    pk(0x0043, "F10", EX, "f10 function"),
    pk(0x0044, "F11", EX, "f11 function"),
    pk(0x0045, "F12", EX, "f12 function"),
    pk(0x0053, "Num Lk", EX, "num lock numlock numpad"),
    pk(0x0059, "Num 1", EX, "numpad 1 kp1"),
    pk(0x005A, "Num 2", EX, "numpad 2 kp2"),
    pk(0x005B, "Num 3", EX, "numpad 3 kp3"),
    pk(0x005C, "Num 4", EX, "numpad 4 kp4"),
    pk(0x005D, "Num 5", EX, "numpad 5 kp5"),
    pk(0x005E, "Num 6", EX, "numpad 6 kp6"),
    pk(0x005F, "Num 7", EX, "numpad 7 kp7"),
    pk(0x0060, "Num 8", EX, "numpad 8 kp8"),
    pk(0x0061, "Num 9", EX, "numpad 9 kp9"),
    pk(0x0062, "Num 0", EX, "numpad 0 kp0"),
    pk(0x0054, "Num /", EX, "numpad slash divide"),
    pk(0x0055, "Num *", EX, "numpad asterisk multiply"),
    pk(0x0056, "Num -", EX, "numpad minus subtract"),
    pk(0x0057, "Num +", EX, "numpad plus add"),
    pk(0x0063, "Num .", EX, "numpad dot decimal"),
    pk(0x0058, "Num Ent", EX, "numpad enter"),
    pk(0x0032, "ISO #", EX, "iso hash nonus"),
    pk(0x0064, "ISO \\", EX, "iso backslash nonus"),
    // ---- Functions (ONLY real MAD60 HE V2 firmware keycodes)
    pk(0x00AF, "Media", FN, "media player app"),
    pk(0x00B1, "Mail", FN, "mail email app"),
    pk(0x00B2, "Calc", FN, "calculator app"),
    pk(0x00B3, "Files", FN, "explorer my computer files"),
    pk(0x00B4, "Search", FN, "search find"),
    pk(0x00B5, "Web", FN, "browser home www"),
    pk(0x00B6, "W-Back", FN, "browser back www"),
    pk(0x00B7, "W-Fwd", FN, "browser forward www"),
    pk(0x00B8, "W-Stop", FN, "browser stop www"),
    pk(0x00B9, "Reload", FN, "browser refresh reload www"),
    pk(0x00BA, "Favs", FN, "browser favorites bookmarks www"),
    pk(0x00C1, "Mission", FN, "mission control macos"),
    pk(0x00C2, "Launch", FN, "launchpad macos"),
    pk(0x00BE, "Scr -", FN, "screen brightness down dimmer"),
    pk(0x00BD, "Scr +", FN, "screen brightness up brighter"),
    pk(0x5221, "Win Fn", FN, "fn layer 1 windows"),
    pk(0x5223, "Mac Fn", FN, "fn layer 3 mac"),
    pk(0x0001, "Trans", FN, "transparent inherit fall through clear"),
    pk(0x7E03, "Win Lk", FN, "win lock windows key lock"),
    pk(0x7E01, "WASD", FN, "swap wasd arrows"),
    pk(0x7E02, "Win/Mac", FN, "switch windows mac mode"),
    pk(0x7E04, "NKRO", FN, "rollover nkro 6kro"),
    pk(0x7820, "RGB", FN, "rgb lighting toggle on off"),
    pk(0x7821, "FX +", FN, "rgb next lighting effect mode"),
    pk(0x7822, "FX -", FN, "rgb previous lighting effect mode"),
    pk(0x7823, "Hue +", FN, "rgb colour hue forward"),
    pk(0x7824, "Hue -", FN, "rgb colour hue back"),
    pk(0x7827, "Br +", FN, "rgb lighting brighter"),
    pk(0x7828, "Br -", FN, "rgb lighting dimmer"),
    pk(0x7829, "Spd +", FN, "rgb effect faster speed"),
    pk(0x782A, "Spd -", FN, "rgb effect slower speed"),
    // ---- Media and Audio control
    pk(0x00AC, "Prev", ME, "previous track media"),
    pk(0x00AE, "Play", ME, "play pause media"),
    pk(0x00AD, "Stop", ME, "stop playback media"),
    pk(0x00AB, "Next", ME, "next track media"),
    pk(0x00A8, "Mute", ME, "mute audio volume"),
    pk(0x00AA, "Vol -", ME, "volume down audio"),
    pk(0x00A9, "Vol +", ME, "volume up audio"),
    // ---- Mouse
    pk(0x00D1, "L-Click", MO, "mouse left click button 1 lmb"),
    pk(0x00D2, "R-Click", MO, "mouse right click button 2 rmb"),
    pk(0x00D3, "M-Click", MO, "mouse middle click button 3 mmb"),
    pk(0x00D4, "M-Back", MO, "mouse back button 4"),
    pk(0x00D5, "M-Fwd", MO, "mouse forward button 5"),
    pk(0x00CD, "Move ↑", MO, "mouse pointer up"),
    pk(0x00CE, "Move ↓", MO, "mouse pointer down"),
    pk(0x00CF, "Move ←", MO, "mouse pointer left"),
    pk(0x00D0, "Move →", MO, "mouse pointer right"),
    pk(0x00D9, "Whl ↑", MO, "mouse scroll wheel up"),
    pk(0x00DA, "Whl ↓", MO, "mouse scroll wheel down"),
    pk(0x00DB, "Whl ←", MO, "mouse scroll wheel left"),
    pk(0x00DC, "Whl →", MO, "mouse scroll wheel right"),
    // ---- Macros (M1..M16)
    pk(0x7700, "M1", MA, "macro 1 m1"),
    pk(0x7701, "M2", MA, "macro 2 m2"),
    pk(0x7702, "M3", MA, "macro 3 m3"),
    pk(0x7703, "M4", MA, "macro 4 m4"),
    pk(0x7704, "M5", MA, "macro 5 m5"),
    pk(0x7705, "M6", MA, "macro 6 m6"),
    pk(0x7706, "M7", MA, "macro 7 m7"),
    pk(0x7707, "M8", MA, "macro 8 m8"),
    pk(0x7708, "M9", MA, "macro 9 m9"),
    pk(0x7709, "M10", MA, "macro 10 m10"),
    pk(0x770A, "M11", MA, "macro 11 m11"),
    pk(0x770B, "M12", MA, "macro 12 m12"),
    pk(0x770C, "M13", MA, "macro 13 m13"),
    pk(0x770D, "M14", MA, "macro 14 m14"),
    pk(0x770E, "M15", MA, "macro 15 m15"),
    pk(0x770F, "M16", MA, "macro 16 m16"),
];

/// True when a keycode can be stored inside a 1-byte macro Down/Up step
/// (normal keyboard keys 0x04..=0xE7 and mouse buttons 0xD1..=0xD5).
pub fn is_macro_key(code: u16) -> bool {
    (0x0004..=0x00E7).contains(&code)
}

/// True when a keycode is allowed inside a Mod Tap (MT) tap/hold field.
pub fn is_basic_mt_key(code: u16) -> bool {
    (0x0004..=0x00FF).contains(&code)
}

/// Short, crisp label for drawing inside a keycap on the keyboard picture.
pub fn keycap_label(code: u16, wide: bool) -> String {
    if code == KC_TRANSPARENT {
        return "▽".to_string();
    }
    if code == 0 {
        return "None".to_string();
    }
    if let Some(adv) = advanced::classify_keycode(code) {
        return match adv {
            AdvancedRef::Dks(_) => "DKS".to_string(),
            AdvancedRef::Mt(_) => "MT".to_string(),
            AdvancedRef::Tgl(_) => "TGL".to_string(),
        };
    }
    if wide {
        match code {
            0x002A => return "Backspace".to_string(),
            0x002C => return "Spacebar".to_string(),
            _ => {}
        }
    }
    if let Some(pk) = PICKER_KEYS.iter().find(|k| k.code == code) {
        return pk.label.to_string();
    }
    keymap::describe(code)
}

/// Plain short layer label for the `LAYERS ?` rail.
pub fn layer_short_name(layer: Layer) -> &'static str {
    match layer {
        Layer::WinBase => "Win Base",
        Layer::WinFn => "Win Fn",
        Layer::MacBase => "Mac Base",
        Layer::MacFn => "Mac Fn",
    }
}

/// Left-of-keyboard `LAYERS ?` rail (matching `remap-main.png` & `advanced-main.png`,
/// showing only the 4 real MAD60 HE V2 layers and NO fake "Add Layer +" button).
pub fn layers_rail(app: &Leiifa, cx: &mut Cx) -> Div {
    let dirty_layers = app.drafts.dirty_layers();
    let hw_base = app.active_hw_base;
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap_2()
        .w(px(126.))
        .pt_2()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .pb_1()
                .child(div().text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(MUTED)).child("LAYERS"))
                .child(help(app, cx, Topic::Layers, 0)),
        )
        .children(Layer::ALL.into_iter().map(|layer| {
            let active = app.active_layer == layer;
            let is_dirty = dirty_layers[layer as usize];
            let is_hw = hw_base == Some(layer);
            let id = ("layer-pill", layer as usize);
            let pill = div()
                .id(id)
                .flex()
                .items_center()
                .justify_between()
                .gap_1()
                .w_full()
                .h(px(36.))
                .px_3()
                .rounded_lg()
                .border_1()
                .border_color(rgb(if active { accent() } else { LINE_SUBTLE }))
                .cursor_pointer()
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                        .text_color(rgb(if active { TEXT } else { BODY }))
                        .whitespace_nowrap()
                        .child(layer_short_name(layer)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .when(is_hw, |d| d.child(div().size(px(6.)).rounded_full().bg(rgb(OK))))
                        .when(is_dirty, |d| d.child(div().size(px(6.)).rounded_full().bg(rgb(accent())))),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.active_layer = layer;
                    cx.notify();
                }));
            if active {
                pill.bg(rgb(PANEL_HI))
            } else {
                fx::hover_bg(pill, format!("layer-{}", layer as usize), Some(SURFACE_CHROME), PANEL_HI, true)
            }
        }))
        .child(
            div()
                .pt_2()
                .font_family(MONO_FONT)
                .text_size(px(10.5))
                .line_height(px(15.))
                .text_color(rgb(FAINT))
                .child("4 layers · HE 1.01"),
        )
}

/// Top-level Remap & Macros two-card layout below the keyboard.
pub fn remap_page(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    div()
        .flex()
        .gap_4()
        .w_full()
        .items_start()
        .child(left_card(app, cx))
        .child(picker_card(app, cx))
}

fn tab_switch(app: &Leiifa, cx: &mut Cx) -> impl IntoElement {
    div()
        .flex()
        .flex_none()
        .p(px(3.))
        .rounded_md()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(LINE_SUBTLE))
        .children([("rm-tab-keys", "Remap keys", RemapTab::Keys), ("rm-tab-macros", "Macros", RemapTab::Macros)].map(
            |(id, label, tab)| {
                let on = app.remap_tab == tab;
                div()
                    .id(id)
                    .px_3()
                    .py(px(5.))
                    .rounded_sm()
                    .text_size(px(13.))
                    .cursor_pointer()
                    .when(on, |d| d.bg(rgb(accent())).text_color(rgb(on_accent())).font_weight(FontWeight::SEMIBOLD))
                    .when(!on, |d| d.text_color(rgb(MUTED)).hover(|s| s.text_color(rgb(TEXT))))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.remap_tab = tab;
                        this.macro_delay_edit = None;
                        cx.notify();
                    }))
                    .map(|d| if on { d } else { fx::hover_bg(d, id, None, PANEL_HI, true) })
            },
        ))
}

fn left_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let base = card()
        .flex_none()
        .flex_basis(px(356.))
        .w(px(356.))
        .min_h(px(360.))
        .p_5()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(tab_switch(app, cx))
                .child(unverified_badge()),
        );
    match app.remap_tab {
        RemapTab::Keys => remap_keys_body(base, app, cx),
        RemapTab::Macros => macros_body(base, app, cx),
    }
}

fn remap_keys_body(mut c: Div, app: &Leiifa, cx: &mut Cx) -> Div {
    let loaded = app.draft().is_some();
    let sel_n = app.selected.len();
    let layer = app.active_layer;
    let is_base_layer = matches!(layer, Layer::WinBase | Layer::MacBase);

    c = c
        .child(card_title("Remap keys", false, true))
        .child(body_text(
            "Select a key on the keyboard above, then click any binding on the right to remap it on the active layer. Or pick a preset below.",
            true,
        ));

    // Selected key readout + quick Transparent / Reset actions
    if loaded && sel_n > 0 {
        let summary_el: AnyElement = if sel_n == 1 {
            let i = *app.selected.iter().next().unwrap();
            let code = app.draft().map_or(0, |d| d.keymap.layers[layer as usize][i]);
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(accent()))
                        .child(format!("{}  →  {}", draft::key_name(i), keymap::describe(code))),
                )
                .child(
                    div()
                        .flex_none()
                        .px(px(6.))
                        .py(px(2.))
                        .rounded_sm()
                        .bg(rgb(PANEL))
                        .border_1()
                        .border_color(rgb(LINE_SUBTLE))
                        .font_family(MONO_FONT)
                        .text_size(px(10.5))
                        .text_color(rgb(MUTED))
                        .child(format!("{code:#06X}")),
                )
                .into_any_element()
        } else {
            div()
                .text_size(px(12.5))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(accent()))
                .child(format!("{sel_n} keys selected on {}", layer_short_name(layer)))
                .into_any_element()
        };
        c = c.child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded_lg()
                .bg(rgb(FIELD))
                .border_1()
                .border_color(rgb(LINE))
                .child(summary_el)
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(button("rm-trans", "Transparent", true).on_click(cx.listener(|this, _, _, cx| {
                            this.assign_keycode(KC_TRANSPARENT);
                            cx.notify();
                        })))
                        .child(button("rm-reset", "Reset key", true).on_click(cx.listener(|this, _, _, cx| {
                            this.reset_selected_keys();
                            cx.notify();
                        }))),
                ),
        );
    } else if !loaded {
        c = c.child(small_text("Connect the keyboard to load its keymap."));
    }

    // SELECT A PRESET (2x2 grid of real 61-key layouts matching remap-main.png)
    let mut rows = div().flex().flex_col().gap_2().w_full();
    for pair in RemapPreset::ALL.chunks(2) {
        let mut row = div().flex().gap_2().w_full();
        for &preset in pair {
            let enabled = loaded && (preset == RemapPreset::Default || is_base_layer);
            let id = ("preset", preset as usize);
            let tile = div()
                .id(id)
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_1()
                .flex_1()
                .h(px(58.))
                .px_2()
                .rounded_lg()
                .border_1()
                .border_color(rgb(LINE))
                .when(!enabled, |d| d.opacity(0.4))
                .when(enabled, |d| d.cursor_pointer())
                .child(
                    div()
                        .font_family(MONO_FONT)
                        .text_size(px(11.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(if enabled { TEXT } else { MUTED }))
                        .child(preset.preview()),
                )
                .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(preset.name()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if enabled {
                        this.apply_preset(preset);
                        cx.notify();
                    }
                }));
            let tile = fx::hover_bg(tile, format!("preset-{}", preset as usize), Some(PANEL_HI), PANEL_HOVER, enabled);
            row = row.child(tile);
        }
        rows = rows.child(row);
    }

    c.child(div().pt_1().child(caps_label("SELECT A PRESET")))
        .child(rows)
        .when(!is_base_layer, |d| {
            d.child(small_text("Dvorak, Colemak and Workman apply to base layers (Win Base / Mac Base). Default restores this Fn layer."))
        })
        .child(div().flex_1())
        .child(small_text("Keymap changes stay in your draft until Apply changes."))
}

fn macros_body(mut c: Div, app: &Leiifa, cx: &mut Cx) -> Div {
    let loaded = app.draft().is_some();
    let slot = app.active_macro.min(MACRO_SLOTS_UI - 1);
    let (used_bytes, max_bytes, actions) = match app.draft() {
        Some(d) => {
            let used = draft::macro_bytes_used(&d.macros.macros);
            let max = d.macros.buffer_size as usize;
            let acts = d.macros.macros.get(slot).cloned().unwrap_or_default();
            (used, max, acts)
        }
        None => (0, 3091, Vec::new()),
    };
    let frac = if max_bytes > 0 { (used_bytes as f32 / max_bytes as f32).clamp(0.0, 1.0) } else { 0.0 };
    let can_bind = loaded && !app.selected.is_empty();

    c = c
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(card_title("Macros", false, true).child(help(app, cx, Topic::Macros, 0)))
                .child(mono_text(format!("{used_bytes} / {max_bytes} bytes")).text_size(px(12.)).text_color(rgb(MUTED))),
        )
        // Thin memory bar
        .child(
            div()
                .w_full()
                .h(px(5.))
                .rounded_full()
                .bg(rgb(TRACK))
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(gpui::relative(frac))
                        .rounded_full()
                        .bg(rgb(if frac > 0.85 { WARN } else { accent() })),
                ),
        );

    // 4x4 slot grid M1..M16
    let mut grid = div().flex().flex_col().gap(px(5.)).w_full();
    for row_i in 0..4usize {
        let mut row = div().flex().gap(px(5.)).w_full();
        for col_i in 0..4usize {
            let s = row_i * 4 + col_i;
            let active = s == slot;
            let non_empty = app.draft().is_some_and(|d| d.macros.macros.get(s).is_some_and(|m| !m.is_empty()));
            let btn = div()
                .id(("m-slot", s))
                .relative()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .h(px(30.))
                .rounded_md()
                .border_1()
                .border_color(rgb(if active { accent() } else { LINE_SUBTLE }))
                .cursor_pointer()
                .font_family(MONO_FONT)
                .text_size(px(11.5))
                .font_weight(if active { FontWeight::BOLD } else { FontWeight::MEDIUM })
                .text_color(rgb(if active { accent() } else { TEXT }))
                .child(format!("M{}", s + 1))
                .when(non_empty, |d| {
                    d.child(div().absolute().top(px(3.)).right(px(3.)).size(px(5.)).rounded_full().bg(rgb(accent())))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.active_macro = s;
                    this.macro_delay_edit = None;
                    cx.notify();
                }));
            let btn = if active {
                btn.bg(rgb(PANEL_HI))
            } else {
                fx::hover_bg(btn, format!("mslot-{s}"), Some(FIELD), PANEL_HI, true)
            };
            row = row.child(btn);
        }
        grid = grid.child(row);
    }
    c = c.child(grid);

    // Bind / Clear buttons
    c = c.child(
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(button("m-bind", &format!("Bind M{} to key", slot + 1), can_bind).on_click(cx.listener(move |this, _, _, cx| {
                this.assign_keycode(keymap::macro_keycode(slot as u8));
                cx.notify();
            })))
            .child(button("m-clear", "Clear", loaded && !actions.is_empty()).on_click(cx.listener(move |this, _, _, cx| {
                this.macro_clear_slot(slot);
                cx.notify();
            }))),
    );

    // Insert mode selector + "+ Delay" button
    c = c.child(
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(div().text_size(px(11.)).text_color(rgb(MUTED)).child("Click key →"))
            .children(
                [
                    ("mm-tap", "Tap", MacroAddMode::Tap),
                    ("mm-dn", "Down", MacroAddMode::Down),
                    ("mm-up", "Up", MacroAddMode::Up),
                ]
                .map(|(id, lbl, mode)| {
                    let on = app.macro_add_mode == mode;
                    div()
                        .id(id)
                        .px_2()
                        .py(px(3.))
                        .rounded_sm()
                        .text_size(px(11.))
                        .cursor_pointer()
                        .bg(rgb(if on { accent() } else { FIELD }))
                        .text_color(rgb(if on { on_accent() } else { BODY }))
                        .font_weight(if on { FontWeight::BOLD } else { FontWeight::MEDIUM })
                        .child(lbl)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.macro_add_mode = mode;
                            cx.notify();
                        }))
                }),
            )
            .child(div().flex_1())
            .child(button("m-add-delay", "+ Delay", loaded).on_click(cx.listener(|this, _, _, cx| {
                this.macro_add_delay(10, cx);
                cx.notify();
            }))),
    );

    // Scrollable step list
    let step_rows: Vec<AnyElement> = if actions.is_empty() {
        vec![
            div()
                .p_3()
                .rounded_md()
                .bg(rgb(FIELD))
                .border_1()
                .border_color(rgb(LINE_SUBTLE))
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(rgb(MUTED))
                .child(format!(
                    "M{} is empty. Click any basic key or mouse button on the right to record steps, or add a delay.",
                    slot + 1
                ))
                .into_any_element(),
        ]
    } else {
        let len = actions.len();
        actions
            .iter()
            .enumerate()
            .map(|(idx, act)| {
                let (kind_lbl, kind_col, detail, is_delay) = match *act {
                    MacroAction::Down(k) => ("DOWN", OK, keycap_label(k as u16, false), false),
                    MacroAction::Up(k) => ("UP", 0x6ea8fe, keycap_label(k as u16, false), false),
                    MacroAction::Tap(k) => ("TAP", accent(), keycap_label(k as u16, false), false),
                    MacroAction::Delay(ms) => ("WAIT", MUTED, format!("{ms} ms"), true),
                    MacroAction::ExtDown(k) => ("DOWN", OK, keycap_label(k, false), false),
                    MacroAction::ExtUp(k) => ("UP", 0x6ea8fe, keycap_label(k, false), false),
                    MacroAction::ExtTap(k) => ("TAP", accent(), keycap_label(k, false), false),
                    MacroAction::Char(b) => ("CHAR", BODY, format!("{:?}", b as char), false),
                };
                let editing_this = app.macro_delay_edit.as_ref().filter(|(i, _)| *i == idx).map(|(_, t)| t.clone());
                let detail_el: AnyElement = if is_delay {
                    let txt = match &editing_this {
                        Some(t) => format!("{t}| ms"),
                        None => detail,
                    };
                    div()
                        .id(("m-del-ed", idx))
                        .px_2()
                        .py(px(2.))
                        .rounded_sm()
                        .bg(rgb(PANEL))
                        .border_1()
                        .border_color(rgb(if editing_this.is_some() { accent() } else { LINE }))
                        .font_family(MONO_FONT)
                        .text_size(px(12.))
                        .text_color(rgb(TEXT))
                        .cursor_text()
                        .child(txt)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.start_macro_delay_edit(idx);
                            cx.notify();
                        }))
                        .into_any_element()
                } else {
                    div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(rgb(TEXT)).child(detail).into_any_element()
                };
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .px_2()
                    .py(px(5.))
                    .rounded_md()
                    .bg(rgb(FIELD))
                    .border_1()
                    .border_color(rgb(LINE_SUBTLE))
                    .child(div().w(px(18.)).font_family(MONO_FONT).text_size(px(11.)).text_color(rgb(FAINT)).child(format!("{}", idx + 1)))
                    .child(
                        div()
                            .w(px(40.))
                            .font_family(MONO_FONT)
                            .text_size(px(10.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(kind_col))
                            .child(kind_lbl),
                    )
                    .child(div().flex_1().min_w_0().child(detail_el))
                    .child(
                        div()
                            .id(("m-up", idx))
                            .size(px(20.))
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(idx > 0, |d| d.cursor_pointer().hover(|s| s.bg(rgb(PANEL_HI))))
                            .child(icon(glyph::CHEV_UP).size(px(14.)).text_color(rgb(if idx > 0 { BODY } else { FAINT })))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if idx > 0 {
                                    this.macro_move_step(idx, idx - 1);
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        div()
                            .id(("m-dn", idx))
                            .size(px(20.))
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(idx + 1 < len, |d| d.cursor_pointer().hover(|s| s.bg(rgb(PANEL_HI))))
                            .child(icon(glyph::CHEV_DOWN).size(px(14.)).text_color(rgb(if idx + 1 < len { BODY } else { FAINT })))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if idx + 1 < len {
                                    this.macro_move_step(idx, idx + 1);
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        div()
                            .id(("m-rm", idx))
                            .size(px(20.))
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(PANEL_HI)))
                            .child(icon(glyph::TRASH).size(px(13.)).text_color(rgb(BAD)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.macro_delete_step(idx);
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            })
            .collect()
    };

    c.child(
        div()
            .id("macro-steps")
            .flex()
            .flex_col()
            .gap(px(4.))
            .w_full()
            .max_h(px(220.))
            .overflow_y_scroll()
            .children(step_rows),
    )
}

fn section_badge(sec: PickerSection) -> Div {
    let box_el = div()
        .size(px(24.))
        .flex_none()
        .rounded_md()
        .bg(rgb(PANEL_HI))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(TEXT));
    match sec {
        PickerSection::Basic => box_el.child("A"),
        PickerSection::Extended => box_el.child("#"),
        PickerSection::Functions => box_el.child(icon(glyph::SETTINGS).size(px(14.)).text_color(rgb(BODY))),
        PickerSection::Media => box_el.child(icon(glyph::MEDIA).size(px(14.)).text_color(rgb(BODY))),
        PickerSection::Mouse => box_el.child(icon(glyph::MOUSE).size(px(14.)).text_color(rgb(BODY))),
        PickerSection::Macros => box_el.child("M"),
    }
}

fn picker_card(app: &Leiifa, cx: &mut Cx) -> Div {
    let loaded = app.draft().is_some();
    let in_macro_tab = app.remap_tab == RemapTab::Macros;
    let query = app.remap_search.trim().to_ascii_lowercase();
    let searching = !query.is_empty();
    let search_focused = app.remap_search_active;

    // Real text search bar ("Search for a character")
    let search_bar = div()
        .id("rm-search")
        .flex()
        .items_center()
        .gap_2()
        .w_full()
        .h(px(40.))
        .px_3()
        .rounded_lg()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(if search_focused { accent() } else { LINE }))
        .cursor_text()
        .child(icon(glyph::SEARCH).size(px(16.)).text_color(rgb(if search_focused { accent() } else { MUTED })))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(14.))
                .text_color(rgb(if app.remap_search.is_empty() && !search_focused { MUTED } else { TEXT }))
                .child(if search_focused {
                    if app.remap_search.is_empty() { "|".to_string() } else { format!("{}|", app.remap_search) }
                } else if app.remap_search.is_empty() {
                    "Search for a character".to_string()
                } else {
                    app.remap_search.clone()
                }),
        )
        .when(!app.remap_search.is_empty(), |d| {
            d.child(
                div()
                    .id("rm-search-clr")
                    .size(px(22.))
                    .rounded_sm()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(PANEL_HI)))
                    .child(icon(glyph::CLOSE).size(px(14.)).text_color(rgb(MUTED)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.remap_search.clear();
                            cx.notify();
                        }),
                    ),
            )
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.remap_search_active = true;
                this.editing = None;
                this.macro_delay_edit = None;
                cx.notify();
            }),
        );

    let mut sections_el: Vec<AnyElement> = Vec::new();
    let mut total_matches = 0usize;

    for sec in PickerSection::ALL {
        let items: Vec<&PickerKey> = PICKER_KEYS
            .iter()
            .filter(|k| k.section == sec)
            .filter(|k| {
                if !searching {
                    return true;
                }
                k.label.to_ascii_lowercase().contains(&query)
                    || k.tags.contains(&query)
                    || keymap::describe(k.code).to_ascii_lowercase().contains(&query)
            })
            .collect();
        if items.is_empty() {
            continue;
        }
        total_matches += items.len();
        let expanded = searching || app.picker_open[sec.index()];

        let header = div()
            .id(("pk-sec", sec.index()))
            .flex()
            .items_center()
            .gap_3()
            .w_full()
            .py_2()
            .px_2()
            .rounded_md()
            .cursor_pointer()
            .child(section_badge(sec))
            .child(div().flex_1().text_size(px(15.)).font_weight(FontWeight::MEDIUM).text_color(rgb(TEXT)).child(sec.title()))
            .child(icon(if expanded { glyph::CHEV_UP } else { glyph::CHEV_DOWN }).size(px(18.)).text_color(rgb(MUTED)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.picker_open[sec.index()] = !this.picker_open[sec.index()];
                cx.notify();
            }));
        let header = fx::hover_bg(header, format!("pksec-{}", sec.index()), None, PANEL_HI, true);

        let mut sec_box = div().flex().flex_col().gap_2().w_full().child(header);
        if expanded {
            let tiles = items.into_iter().map(|pk_item| {
                let code = pk_item.code;
                let macro_ok = !in_macro_tab || is_macro_key(code);
                let enabled = loaded && macro_ok && (in_macro_tab || !app.selected.is_empty());
                let is_macro_slot = (0x7700..=0x770F).contains(&code);
                let macro_has_steps = is_macro_slot
                    && app
                        .draft()
                        .is_some_and(|d| d.macros.macros.get((code - 0x7700) as usize).is_some_and(|m| !m.is_empty()));
                let tile_w = if pk_item.label.len() > 5 { 64.0 } else { 52.0 };
                let tile = div()
                    .id(("pk-key", code as usize))
                    .relative()
                    .w(px(tile_w))
                    .h(px(44.))
                    .px_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(LINE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(if pk_item.label.len() > 5 { 11. } else { 12. }))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(if macro_ok { TEXT } else { FAINT }))
                    .when(!macro_ok, |d| d.opacity(0.35))
                    .when(enabled, |d| d.cursor_pointer().hover(|s| s.border_color(rgb(accent()))))
                    .child(pk_item.label)
                    .when(macro_has_steps, |d| {
                        d.child(div().absolute().top(px(3.)).right(px(3.)).size(px(5.)).rounded_full().bg(rgb(accent())))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !loaded || !macro_ok {
                            return;
                        }
                        if this.remap_tab == RemapTab::Macros {
                            this.macro_add_key(code as u8, cx);
                        } else if !this.selected.is_empty() {
                            this.assign_keycode(code);
                        }
                        cx.notify();
                    }));
                fx::hover_bg(tile, format!("pk-{code}"), Some(PANEL_HI), PANEL_HOVER, enabled)
            });
            sec_box = sec_box.child(div().flex().flex_wrap().gap(px(6.)).px_1().pb_2().children(tiles));
        }
        sections_el.push(sec_box.into_any_element());
    }

    if total_matches == 0 {
        sections_el.push(
            div()
                .py_6()
                .flex()
                .justify_center()
                .text_size(px(13.))
                .text_color(rgb(MUTED))
                .child(format!("No keys matching \"{}\"", app.remap_search.trim()))
                .into_any_element(),
        );
    }

    card()
        .min_h(px(360.))
        .p_5()
        .gap_3()
        .child(search_bar)
        .when(in_macro_tab, |d| {
            d.child(small_text("Macros tab active: click any Basic, Extended or Mouse key below to append it to the selected macro."))
        })
        .child(
            div()
                .id("rm-picker-scroll")
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .max_h(px(380.))
                .overflow_y_scroll()
                .children(sections_el),
        )
}

/// Compact searchable keycode picker used inside Advanced Key editors (DKS, MT, TGL).
pub fn inline_keycode_picker(
    app: &Leiifa,
    cx: &mut Cx,
    basic_only: bool,
    on_pick: impl Fn(&mut Leiifa, u16) + Copy + 'static,
) -> Stateful<Div> {
    let query = app.adv_key_search.trim().to_ascii_lowercase();
    let items: Vec<&PickerKey> = PICKER_KEYS
        .iter()
        .filter(|k| !basic_only || is_basic_mt_key(k.code))
        .filter(|k| {
            if query.is_empty() {
                true
            } else {
                k.label.to_ascii_lowercase().contains(&query)
                    || k.tags.contains(&query)
                    || keymap::describe(k.code).to_ascii_lowercase().contains(&query)
            }
        })
        .take(48)
        .collect();

    div()
        .id("adv-kc-picker")
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .p_3()
        .rounded_lg()
        .bg(rgb(FIELD))
        .border_1()
        .border_color(rgb(accent()))
        .child(
            div()
                .id("adv-kc-search")
                .flex()
                .items_center()
                .gap_2()
                .h(px(32.))
                .px_2()
                .rounded_md()
                .bg(rgb(PANEL))
                .border_1()
                .border_color(rgb(if app.adv_key_search_active { accent() } else { LINE }))
                .cursor_text()
                .child(icon(glyph::SEARCH).size(px(14.)).text_color(rgb(MUTED)))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(12.))
                        .text_color(rgb(if app.adv_key_search.is_empty() && !app.adv_key_search_active { MUTED } else { TEXT }))
                        .child(if app.adv_key_search_active {
                            if app.adv_key_search.is_empty() { "|".to_string() } else { format!("{}|", app.adv_key_search) }
                        } else if app.adv_key_search.is_empty() {
                            "Filter keycodes…".to_string()
                        } else {
                            app.adv_key_search.clone()
                        }),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.adv_key_search_active = true;
                        cx.notify();
                    }),
                ),
        )
        .child(
            div()
                .id("adv-kc-grid")
                .flex()
                .flex_wrap()
                .gap(px(4.))
                .max_h(px(150.))
                .overflow_y_scroll()
                .children(items.into_iter().map(|pk_item| {
                    let code = pk_item.code;
                    div()
                        .id(("adv-pk", code as usize))
                        .px_2()
                        .py(px(4.))
                        .rounded_sm()
                        .bg(rgb(PANEL_HI))
                        .border_1()
                        .border_color(rgb(LINE))
                        .cursor_pointer()
                        .hover(|s| s.border_color(rgb(accent())).bg(rgb(PANEL_HOVER)))
                        .text_size(px(11.))
                        .text_color(rgb(TEXT))
                        .child(pk_item.label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_pick(this, code);
                            this.adv_key_search.clear();
                            this.adv_key_search_active = false;
                            cx.notify();
                        }))
                })),
        )
}

/// Matrix position helper for key labels.
pub fn pos_label(pos: (u8, u8)) -> String {
    draft::key_name(proto::key_index(pos.0 as usize, pos.1 as usize))
}
