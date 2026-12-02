//! Change Key Setting + Macro Setting (MAD60 HE V2, PID 0x1122).
//!
//! Everything here follows the official web driver's `DuckBread` controller
//! and its `duck-bread-keyboard` config page (`ConfigPage-eQr_MPuY`). The model
//! entry for PID 0x1122 is named "MAD60 HE V2 Ultra" with title "MAD60 HE V2";
//! the page looks its layout up by the title, so this keyboard uses the same
//! layout object as the other MAD60 HE V2 variants (0x1120 / 0x1121).
//!
//! Keymap and macros use the standard VIA commands. Only the "which base layer
//! is active" read uses the vendor channel (custom sub 0x13).
//!
//! Keycodes are QMK 16-bit codes, sent big-endian: high byte = "key class",
//! low byte = "key id" (the web app's `KeyAction` stores exactly these two
//! bytes). The ranges follow the newer QMK keycode layout (macros at 0x7700,
//! lighting at 0x7800, layer keys at 0x52xx), even though the firmware reports
//! VIA protocol 9.
//!
//! What the web app reads when it opens the keyboard (loader map in
//! `ConfigPage-eQr_MPuY`): `keyboardAction` = 20 x VIA 0x12, `macroList` =
//! VIA 0x0C, 0x0D, then 0x0E chunks, and `layer` = custom GET 0x13. All three
//! are pure reads. It never sends VIA 0x11 (layer count) or 0x04 (one key) on
//! load; it takes "4 layers, 5 rows, 14 cols" from its model table instead.

use crate::device::Keyboard;
use crate::proto::{self, COLS, KEYS, ROWS};
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Layers the web app works with on this model (`custom.layer = 4`).
pub const LAYERS: usize = 4;

/// VIA command ids used here (the web app's `Mu` enum).
pub mod cmd {
    /// `id_dynamic_keymap_reset`: put every layer back to the factory keymap.
    pub const KEYMAP_RESET: u8 = 0x06;
    /// `id_dynamic_keymap_macro_get_count`.
    pub const MACRO_GET_COUNT: u8 = 0x0C;
    /// `id_dynamic_keymap_macro_get_buffer_size`.
    pub const MACRO_GET_BUFFER_SIZE: u8 = 0x0D;
    /// `id_dynamic_keymap_macro_get_buffer`.
    pub const MACRO_GET_BUFFER: u8 = 0x0E;
    /// `id_dynamic_keymap_macro_set_buffer`.
    pub const MACRO_SET_BUFFER: u8 = 0x0F;
    /// `id_dynamic_keymap_macro_reset`. The web app never sends it; not used here.
    pub const MACRO_RESET: u8 = 0x10;
    /// `id_dynamic_keymap_get_buffer`.
    pub const KEYMAP_GET_BUFFER: u8 = 0x12;
    /// `id_dynamic_keymap_set_buffer`.
    pub const KEYMAP_SET_BUFFER: u8 = 0x13;
}

/// Vendor sub-command (`Bu.layer`): read which base layer is active.
pub const SUB_LAYER: u8 = 0x13;
/// Vendor sub-command (`Bu.dataReporting`): unsolicited report the keyboard
/// pushes on its own (`02 96 14 <type>`). Type 1 = default layer changed.
pub const SUB_DATA_REPORTING: u8 = 0x14;
/// Data-reporting types (`Gu` enum).
pub mod report_type {
    pub const DEFAULT_LAYER: u8 = 1;
    pub const SWAP_WASD: u8 = 2;
    pub const MAC_MODE: u8 = 3;
    pub const WIN_LOCK: u8 = 4;
    pub const NKRO: u8 = 5;
}

/// Bytes of payload per keymap / macro buffer packet (`0x1c` in the web app).
pub const CHUNK: usize = 28;
/// Whole keymap in bytes: 4 layers x 70 positions x 2 bytes = 560 = 20 packets.
pub const KEYMAP_BYTES: usize = LAYERS * KEYS * 2;

/// Macro slots the web app shows (`_DuckBreadMacro.maxMacroId = 16`, M1..M16).
pub const MACRO_SLOTS_UI: usize = 16;
/// Smallest delay the macro editor accepts (input `min=1`).
pub const MACRO_DELAY_MIN_MS: u16 = 1;
/// Largest delay that survives the web app's delay encoding without being
/// clipped (0xFEFE). The editor input says max 65535, but anything with a high
/// byte of 0xFF is stored wrong.
pub const MACRO_DELAY_MAX_MS: u16 = 0xFEFE;
/// Our default wait after a new step. The web app has no fixed default: it
/// keeps whatever gap it recorded between your key presses.
pub const MACRO_DELAY_DEFAULT_MS: u16 = 10;

/// Keycodes we refuse to write: they reboot into the bootloader (0x7C00,
/// `QK_BOOT`) or wipe the settings (0x7C03, `QK_CLEAR_EEPROM`) when pressed.
/// The web app never offers them.
pub const BLOCKED_KEYCODES: &[u16] = &[0x7C00, 0x7C03];

// ---------------------------------------------------------------------------
// Layers
// ---------------------------------------------------------------------------

/// The four keymap layers.
///
/// The web app names them twice: on the Change Key tab "Normal Layer / FN1 /
/// FN2 (Mac) / FN3", and on the Advanced Key tab "Win Base / Win Fn / Mac Base
/// / Mac Fn". The second set is the accurate one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layer {
    /// Layer 0. What the keys do in Windows mode. Web app: "Normal Layer" / "Win Base".
    WinBase = 0,
    /// Layer 1. Active while you hold Fn in Windows mode. Web app: "FN1" / "Win Fn".
    WinFn = 1,
    /// Layer 2. What the keys do in Mac mode. Web app: "FN2 (Mac)" / "Mac Base".
    MacBase = 2,
    /// Layer 3. Active while you hold Fn in Mac mode. Web app: "FN3" / "Mac Fn".
    MacFn = 3,
}

impl Layer {
    pub const ALL: [Layer; LAYERS] = [Layer::WinBase, Layer::WinFn, Layer::MacBase, Layer::MacFn];

    pub fn from_index(i: u8) -> Result<Layer> {
        match i {
            0 => Ok(Layer::WinBase),
            1 => Ok(Layer::WinFn),
            2 => Ok(Layer::MacBase),
            3 => Ok(Layer::MacFn),
            _ => bail!("layer {i} does not exist (0-3)"),
        }
    }
    pub fn index(self) -> u8 {
        self as u8
    }
    /// Plain name.
    pub fn name(self) -> &'static str {
        match self {
            Layer::WinBase => "Windows base",
            Layer::WinFn => "Windows Fn",
            Layer::MacBase => "Mac base",
            Layer::MacFn => "Mac Fn",
        }
    }
    /// Label on the web app's Change Key tab.
    pub fn web_label(self) -> &'static str {
        match self {
            Layer::WinBase => "Normal Layer",
            Layer::WinFn => "FN1",
            Layer::MacBase => "FN2 (Mac)",
            Layer::MacFn => "FN3",
        }
    }
}

/// Which base layer the keyboard is using right now (custom GET 0x13).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveLayer {
    /// Raw default-layer bit mask from the reply (bit n = layer n).
    pub mask: u8,
    /// Base layer per the web app's `layerMap` {1:0, 2:0, 4:2, 8:2}.
    /// `None` if the mask is something the web app does not know.
    pub base: Option<Layer>,
}

/// Read which base layer is active (Windows = layer 0, Mac = layer 2).
///
/// Request `02 96 13`, reply `02 96 13 <mask>`. Pure read; the web app sends it
/// on load and again whenever the keyboard pushes a "default layer changed"
/// report (`02 96 14 01`). There is no matching set command: you switch with
/// the Win/Mac key (default Fn+M, keycode 0x7E02) or the Mac-mode feature flag.
pub fn get_active_layer(kb: &mut Keyboard) -> Result<ActiveLayer> {
    let r = proto::custom(kb, true, SUB_LAYER, &[])?;
    let mask = r[3];
    let base = match mask {
        0x01 | 0x02 => Some(Layer::WinBase),
        0x04 | 0x08 => Some(Layer::MacBase),
        _ => None,
    };
    Ok(ActiveLayer { mask, base })
}

/// VIA layer count (0x11). Pure read, but the web app never sends it.
pub fn get_layer_count(kb: &mut Keyboard) -> Result<u8> {
    proto::layer_count(kb)
}

// ---------------------------------------------------------------------------
// Keymap
// ---------------------------------------------------------------------------

/// The whole keymap: `layers[layer][row * 14 + col]` = keycode.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keymap {
    pub layers: Vec<Vec<u16>>,
}

impl Keymap {
    pub fn get(&self, layer: Layer, row: u8, col: u8) -> u16 {
        self.layers[layer as usize][proto::key_index(row as usize, col as usize)]
    }
    pub fn set(&mut self, layer: Layer, row: u8, col: u8, code: u16) {
        self.layers[layer as usize][proto::key_index(row as usize, col as usize)] = code;
    }
    fn validate(&self) -> Result<()> {
        ensure!(self.layers.len() == LAYERS, "keymap needs {LAYERS} layers, got {}", self.layers.len());
        for (l, layer) in self.layers.iter().enumerate() {
            ensure!(layer.len() == KEYS, "layer {l} needs {KEYS} keys, got {}", layer.len());
            for &c in layer {
                check_writable(c)?;
            }
        }
        Ok(())
    }
}

fn check_pos(row: u8, col: u8) -> Result<()> {
    ensure!((row as usize) < ROWS && (col as usize) < COLS, "key {row},{col} out of range (rows 0-4, cols 0-13)");
    Ok(())
}

/// Refuse keycodes that would let a key press reflash or wipe the keyboard.
pub fn check_writable(code: u16) -> Result<()> {
    if BLOCKED_KEYCODES.contains(&code) {
        bail!("keycode {code:#06X} ({}) is blocked: it reboots to the bootloader or wipes settings", describe(code));
    }
    Ok(())
}

/// Read a single keymap layer via VIA 0x12 (5 packets of 28 bytes = 140 bytes = 70 keys).
pub fn get_keymap_layer(kb: &mut Keyboard, layer: Layer) -> Result<Vec<u16>> {
    const LAYER_BYTES: usize = KEYS * 2;
    let base_off = layer as usize * LAYER_BYTES;
    let mut raw = Vec::with_capacity(LAYER_BYTES);
    for i in 0..LAYER_BYTES / CHUNK {
        let off = ((base_off + i * CHUNK) as u16).to_be_bytes();
        let r = kb.xfer(&[cmd::KEYMAP_GET_BUFFER, off[0], off[1], CHUNK as u8])?;
        ensure!(r[1..3] == off, "keymap reply for offset {} came back for another offset", base_off + i * CHUNK);
        raw.extend_from_slice(&r[4..4 + CHUNK]);
    }
    Ok(raw.chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect())
}

/// Read the whole keymap the way the web app does on load: 20 x VIA 0x12.
///
/// Request `12 <off_hi> <off_lo> 1C`, reply `12 <off_hi> <off_lo> 1C <28 bytes>`.
/// Offset is in bytes, 28 per packet. Data is layer-major, then row, then col,
/// two bytes per key, big-endian.
pub fn get_keymap(kb: &mut Keyboard) -> Result<Keymap> {
    let mut layers = Vec::with_capacity(LAYERS);
    for l in Layer::ALL {
        layers.push(get_keymap_layer(kb, l)?);
    }
    Ok(Keymap { layers })
}

/// Write the whole keymap: 20 x VIA 0x13, like the web app's `setAllKeyAction`
/// (used when it applies a saved profile).
///
/// Request `13 <off_hi> <off_lo> 1C <28 bytes>` (14 keys per packet). No flash
/// operation byte and no delays: the web app sends them back to back.
pub fn set_keymap(kb: &mut Keyboard, map: &Keymap) -> Result<()> {
    map.validate()?;
    let bytes: Vec<u8> = map.layers.iter().flatten().flat_map(|c| c.to_be_bytes()).collect();
    for (i, chunk) in bytes.chunks(CHUNK).enumerate() {
        let off = ((i * CHUNK) as u16).to_be_bytes();
        let mut req = vec![cmd::KEYMAP_SET_BUFFER, off[0], off[1], chunk.len() as u8];
        req.extend_from_slice(chunk);
        kb.xfer(&req)?;
    }
    Ok(())
}

/// Read one key (VIA 0x04 `04 <layer> <row> <col>`, keycode at reply bytes 4-5).
/// Pure read. The web app does not use it; it reads the bulk buffer instead.
pub fn get_key(kb: &mut Keyboard, layer: Layer, row: u8, col: u8) -> Result<u16> {
    check_pos(row, col)?;
    proto::get_keycode(kb, layer.index(), row, col)
}

/// Change one key (VIA 0x05 `05 <layer> <row> <col> <class> <id>`). This is
/// what the web app sends when you click a key and pick a new function.
/// Takes effect at once and is saved by the keyboard.
pub fn set_key(kb: &mut Keyboard, layer: Layer, row: u8, col: u8, code: u16) -> Result<()> {
    check_pos(row, col)?;
    check_writable(code)?;
    proto::set_keycode(kb, layer.index(), row, col, code)
}

/// Put one key back to its factory function on `layer`, from the web app's
/// layout table. Keys with no factory value on that layer become transparent
/// (0x0001), which is what the web app writes when it clears a key.
pub fn reset_key(kb: &mut Keyboard, layer: Layer, row: u8, col: u8) -> Result<u16> {
    let code = physical_key(row, col).and_then(|k| k.defaults[layer as usize]).unwrap_or(KC_TRANSPARENT);
    set_key(kb, layer, row, col, code)?;
    Ok(code)
}

// ---------------------------------------------------------------------------
// Physical layout
// ---------------------------------------------------------------------------

/// One physical key: matrix position, legend, width in key units, and the
/// factory keycode on each layer (`None` = the web app gives no default).
#[derive(Clone, Copy, Debug, Serialize)]
pub struct PhysicalKey {
    pub row: u8,
    pub col: u8,
    pub label: &'static str,
    pub width: f32,
    pub defaults: [Option<u16>; LAYERS],
}

/// Matrix slots with no switch. The web app calls the first three its
/// `borrowLayout` and uses them as spare storage on the Performance pages.
/// Leave them alone.
pub const EMPTY_POSITIONS: [(u8, u8); 9] = [(2, 12), (3, 0), (3, 2), (4, 3), (4, 4), (4, 5), (4, 7), (4, 8), (4, 13)];

/// The 61 keys of the MAD60 HE V2 (layout object `It` in the web app).
/// Widths are the standard 60 % sizes of the real board (every row is 15 units),
/// measured from MADLIONS's render: Tab and `\` 1.5, Caps 1.75, Enter 2.25,
/// Left Shift 2.25, Right Shift 2.75, bottom row 1.25 with a 6.25 space.
pub const LAYOUT: &[PhysicalKey] = &[
    PhysicalKey { row: 0, col: 0, label: "Esc", width: 1.00, defaults: [Some(0x0029), Some(0x0035), Some(0x0029), Some(0x0035)] },
    PhysicalKey { row: 0, col: 1, label: "1", width: 1.00, defaults: [Some(0x001E), Some(0x003A), Some(0x001E), Some(0x003A)] },
    PhysicalKey { row: 0, col: 2, label: "2", width: 1.00, defaults: [Some(0x001F), Some(0x003B), Some(0x001F), Some(0x003B)] },
    PhysicalKey { row: 0, col: 3, label: "3", width: 1.00, defaults: [Some(0x0020), Some(0x003C), Some(0x0020), Some(0x003C)] },
    PhysicalKey { row: 0, col: 4, label: "4", width: 1.00, defaults: [Some(0x0021), Some(0x003D), Some(0x0021), Some(0x003D)] },
    PhysicalKey { row: 0, col: 5, label: "5", width: 1.00, defaults: [Some(0x0022), Some(0x003E), Some(0x0022), Some(0x003E)] },
    PhysicalKey { row: 0, col: 6, label: "6", width: 1.00, defaults: [Some(0x0023), Some(0x003F), Some(0x0023), Some(0x003F)] },
    PhysicalKey { row: 0, col: 7, label: "7", width: 1.00, defaults: [Some(0x0024), Some(0x0040), Some(0x0024), Some(0x0040)] },
    PhysicalKey { row: 0, col: 8, label: "8", width: 1.00, defaults: [Some(0x0025), Some(0x0041), Some(0x0025), Some(0x0041)] },
    PhysicalKey { row: 0, col: 9, label: "9", width: 1.00, defaults: [Some(0x0026), Some(0x0042), Some(0x0026), Some(0x0042)] },
    PhysicalKey { row: 0, col: 10, label: "0", width: 1.00, defaults: [Some(0x0027), Some(0x0043), Some(0x0027), Some(0x0043)] },
    PhysicalKey { row: 0, col: 11, label: "-", width: 1.00, defaults: [Some(0x002D), Some(0x0044), Some(0x002D), Some(0x0044)] },
    PhysicalKey { row: 0, col: 12, label: "=", width: 1.00, defaults: [Some(0x002E), Some(0x0045), Some(0x002E), Some(0x0045)] },
    PhysicalKey { row: 0, col: 13, label: "Backspace", width: 2.00, defaults: [Some(0x002A), None, Some(0x002A), None] },
    PhysicalKey { row: 1, col: 0, label: "Tab", width: 1.50, defaults: [Some(0x002B), Some(0x7820), Some(0x002B), Some(0x7820)] },
    PhysicalKey { row: 1, col: 1, label: "Q", width: 1.00, defaults: [Some(0x0014), Some(0x7827), Some(0x0014), Some(0x7827)] },
    PhysicalKey { row: 1, col: 2, label: "W", width: 1.00, defaults: [Some(0x001A), Some(0x7821), Some(0x001A), Some(0x7821)] },
    PhysicalKey { row: 1, col: 3, label: "E", width: 1.00, defaults: [Some(0x0008), Some(0x7823), Some(0x0008), Some(0x7823)] },
    PhysicalKey { row: 1, col: 4, label: "R", width: 1.00, defaults: [Some(0x0015), None, Some(0x0015), Some(0x00C2)] },
    PhysicalKey { row: 1, col: 5, label: "T", width: 1.00, defaults: [Some(0x0017), None, Some(0x0017), Some(0x00BE)] },
    PhysicalKey { row: 1, col: 6, label: "Y", width: 1.00, defaults: [Some(0x001C), None, Some(0x001C), Some(0x00BD)] },
    PhysicalKey { row: 1, col: 7, label: "U", width: 1.00, defaults: [Some(0x0018), None, Some(0x0018), Some(0x00AC)] },
    PhysicalKey { row: 1, col: 8, label: "I", width: 1.00, defaults: [Some(0x000C), None, Some(0x000C), Some(0x00AE)] },
    PhysicalKey { row: 1, col: 9, label: "O", width: 1.00, defaults: [Some(0x0012), None, Some(0x0012), Some(0x00AB)] },
    PhysicalKey { row: 1, col: 10, label: "P", width: 1.00, defaults: [Some(0x0013), None, Some(0x0013), Some(0x00A8)] },
    PhysicalKey { row: 1, col: 11, label: "[", width: 1.00, defaults: [Some(0x002F), None, Some(0x002F), Some(0x00AA)] },
    PhysicalKey { row: 1, col: 12, label: "]", width: 1.00, defaults: [Some(0x0030), None, Some(0x0030), Some(0x00A9)] },
    PhysicalKey { row: 1, col: 13, label: "\\", width: 1.50, defaults: [Some(0x0031), None, Some(0x0031), None] },
    PhysicalKey { row: 2, col: 0, label: "Caps Lock", width: 1.75, defaults: [Some(0x0039), None, Some(0x0039), None] },
    PhysicalKey { row: 2, col: 1, label: "A", width: 1.00, defaults: [Some(0x0004), Some(0x7828), Some(0x0004), Some(0x7828)] },
    PhysicalKey { row: 2, col: 2, label: "S", width: 1.00, defaults: [Some(0x0016), Some(0x7822), Some(0x0016), Some(0x7822)] },
    PhysicalKey { row: 2, col: 3, label: "D", width: 1.00, defaults: [Some(0x0007), Some(0x7824), Some(0x0007), Some(0x7824)] },
    PhysicalKey { row: 2, col: 4, label: "F", width: 1.00, defaults: [Some(0x0009), None, Some(0x0009), None] },
    PhysicalKey { row: 2, col: 5, label: "G", width: 1.00, defaults: [Some(0x000A), None, Some(0x000A), None] },
    PhysicalKey { row: 2, col: 6, label: "H", width: 1.00, defaults: [Some(0x000B), None, Some(0x000B), None] },
    PhysicalKey { row: 2, col: 7, label: "J", width: 1.00, defaults: [Some(0x000D), None, Some(0x000D), None] },
    PhysicalKey { row: 2, col: 8, label: "K", width: 1.00, defaults: [Some(0x000E), None, Some(0x000E), None] },
    PhysicalKey { row: 2, col: 9, label: "L", width: 1.00, defaults: [Some(0x000F), None, Some(0x000F), None] },
    PhysicalKey { row: 2, col: 10, label: ";", width: 1.00, defaults: [Some(0x0033), None, Some(0x0033), None] },
    PhysicalKey { row: 2, col: 11, label: "'", width: 1.00, defaults: [Some(0x0034), None, Some(0x0034), None] },
    PhysicalKey { row: 2, col: 13, label: "Enter", width: 2.25, defaults: [Some(0x0028), None, Some(0x0028), None] },
    PhysicalKey { row: 3, col: 1, label: "Left Shift", width: 2.25, defaults: [Some(0x00E1), None, Some(0x00E1), None] },
    PhysicalKey { row: 3, col: 3, label: "Z", width: 1.00, defaults: [Some(0x001D), None, Some(0x001D), None] },
    PhysicalKey { row: 3, col: 4, label: "X", width: 1.00, defaults: [Some(0x001B), None, Some(0x001B), None] },
    PhysicalKey { row: 3, col: 5, label: "C", width: 1.00, defaults: [Some(0x0006), None, Some(0x0006), None] },
    PhysicalKey { row: 3, col: 6, label: "V", width: 1.00, defaults: [Some(0x0019), None, Some(0x0019), None] },
    PhysicalKey { row: 3, col: 7, label: "B", width: 1.00, defaults: [Some(0x0005), None, Some(0x0005), None] },
    PhysicalKey { row: 3, col: 8, label: "N", width: 1.00, defaults: [Some(0x0011), Some(0x7E04), Some(0x0011), Some(0x7E04)] },
    PhysicalKey { row: 3, col: 9, label: "M", width: 1.00, defaults: [Some(0x0010), Some(0x7E02), Some(0x0010), Some(0x7E02)] },
    PhysicalKey { row: 3, col: 10, label: ",", width: 1.00, defaults: [Some(0x0036), None, Some(0x0036), None] },
    PhysicalKey { row: 3, col: 11, label: ".", width: 1.00, defaults: [Some(0x0037), None, Some(0x0037), None] },
    PhysicalKey { row: 3, col: 12, label: "/", width: 1.00, defaults: [Some(0x0038), None, Some(0x0038), None] },
    PhysicalKey { row: 3, col: 13, label: "Right Shift", width: 2.75, defaults: [Some(0x00E5), Some(0x7E01), Some(0x00E5), Some(0x7E01)] },
    PhysicalKey { row: 4, col: 0, label: "Left Ctrl", width: 1.25, defaults: [Some(0x00E0), None, Some(0x00E0), None] },
    PhysicalKey { row: 4, col: 1, label: "Left Win", width: 1.25, defaults: [Some(0x00E3), Some(0x7E03), Some(0x00E2), None] },
    PhysicalKey { row: 4, col: 2, label: "Left Alt", width: 1.25, defaults: [Some(0x00E2), None, Some(0x00E3), None] },
    PhysicalKey { row: 4, col: 6, label: "Space", width: 6.25, defaults: [Some(0x002C), None, Some(0x002C), None] },
    PhysicalKey { row: 4, col: 9, label: "Right Alt", width: 1.25, defaults: [Some(0x00E6), None, Some(0x00E7), None] },
    PhysicalKey { row: 4, col: 10, label: "Menu", width: 1.25, defaults: [Some(0x0065), None, Some(0x0065), None] },
    PhysicalKey { row: 4, col: 11, label: "Right Ctrl", width: 1.25, defaults: [Some(0x00E4), None, Some(0x00E4), None] },
    PhysicalKey { row: 4, col: 12, label: "Fn", width: 1.25, defaults: [Some(0x5221), None, Some(0x5223), None] },
];

/// Look up the physical key at a matrix position (`None` for empty slots).
pub fn physical_key(row: u8, col: u8) -> Option<&'static PhysicalKey> {
    LAYOUT.iter().find(|k| k.row == row && k.col == col)
}

// ---------------------------------------------------------------------------
// Keycode table
// ---------------------------------------------------------------------------

/// "Transparent": use whatever the layer below has on this key.
pub const KC_TRANSPARENT: u16 = 0x0001;
/// Keycode of macro slot n (0-based): 0x7700 + n. Web app labels M1..M16.
pub const fn macro_keycode(slot: u8) -> u16 {
    0x7700 | slot as u16
}

/// The tabs under "Change Key Setting" in the web app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeyGroup {
    /// "Keyboard Key": normal keys picked from an on-screen full-size keyboard.
    KeyboardKey,
    /// "System": media, volume, browser and launcher keys.
    System,
    /// "Macro Key": M1-M16.
    MacroKey,
    /// "Light Effect": lighting control keys.
    LightEffect,
    /// "Expand": transparent, Fn keys, mouse keys, macOS keys, MADLIONS keys.
    Expand,
}

/// One entry in the web app's key picker.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct KeycodeInfo {
    pub code: u16,
    /// Short name, usable on the command line.
    pub name: &'static str,
    pub group: KeyGroup,
    /// What the key does.
    pub desc: &'static str,
}

const fn k(code: u16, name: &'static str, group: KeyGroup, desc: &'static str) -> KeycodeInfo {
    KeycodeInfo { code, name, group, desc }
}
use KeyGroup::{Expand as EX, KeyboardKey as KB, LightEffect as LE, MacroKey as MK, System as SY};

/// Every key the web app offers on the Change Key tab, in its order per group.
pub const KEYCODES: &[KeycodeInfo] = &[
    // --- Keyboard Key: letters and numbers ---
    k(0x0004, "A", KB, "Letter A"),
    k(0x0005, "B", KB, "Letter B"),
    k(0x0006, "C", KB, "Letter C"),
    k(0x0007, "D", KB, "Letter D"),
    k(0x0008, "E", KB, "Letter E"),
    k(0x0009, "F", KB, "Letter F"),
    k(0x000A, "G", KB, "Letter G"),
    k(0x000B, "H", KB, "Letter H"),
    k(0x000C, "I", KB, "Letter I"),
    k(0x000D, "J", KB, "Letter J"),
    k(0x000E, "K", KB, "Letter K"),
    k(0x000F, "L", KB, "Letter L"),
    k(0x0010, "M", KB, "Letter M"),
    k(0x0011, "N", KB, "Letter N"),
    k(0x0012, "O", KB, "Letter O"),
    k(0x0013, "P", KB, "Letter P"),
    k(0x0014, "Q", KB, "Letter Q"),
    k(0x0015, "R", KB, "Letter R"),
    k(0x0016, "S", KB, "Letter S"),
    k(0x0017, "T", KB, "Letter T"),
    k(0x0018, "U", KB, "Letter U"),
    k(0x0019, "V", KB, "Letter V"),
    k(0x001A, "W", KB, "Letter W"),
    k(0x001B, "X", KB, "Letter X"),
    k(0x001C, "Y", KB, "Letter Y"),
    k(0x001D, "Z", KB, "Letter Z"),
    k(0x001E, "1", KB, "1 and !"),
    k(0x001F, "2", KB, "2 and @"),
    k(0x0020, "3", KB, "3 and #"),
    k(0x0021, "4", KB, "4 and $"),
    k(0x0022, "5", KB, "5 and %"),
    k(0x0023, "6", KB, "6 and ^"),
    k(0x0024, "7", KB, "7 and &"),
    k(0x0025, "8", KB, "8 and *"),
    k(0x0026, "9", KB, "9 and ("),
    k(0x0027, "0", KB, "0 and )"),
    // --- Keyboard Key: F row ---
    k(0x003A, "F1", KB, "F1"),
    k(0x003B, "F2", KB, "F2"),
    k(0x003C, "F3", KB, "F3"),
    k(0x003D, "F4", KB, "F4"),
    k(0x003E, "F5", KB, "F5"),
    k(0x003F, "F6", KB, "F6"),
    k(0x0040, "F7", KB, "F7"),
    k(0x0041, "F8", KB, "F8"),
    k(0x0042, "F9", KB, "F9"),
    k(0x0043, "F10", KB, "F10"),
    k(0x0044, "F11", KB, "F11"),
    k(0x0045, "F12", KB, "F12"),
    // --- Keyboard Key: number pad ---
    k(0x0054, "KP_SLASH", KB, "Number pad /"),
    k(0x0055, "KP_ASTERISK", KB, "Number pad *"),
    k(0x0056, "KP_MINUS", KB, "Number pad -"),
    k(0x0057, "KP_PLUS", KB, "Number pad +"),
    k(0x0059, "KP_1", KB, "Number pad 1"),
    k(0x005A, "KP_2", KB, "Number pad 2"),
    k(0x005B, "KP_3", KB, "Number pad 3"),
    k(0x005C, "KP_4", KB, "Number pad 4"),
    k(0x005D, "KP_5", KB, "Number pad 5"),
    k(0x005E, "KP_6", KB, "Number pad 6"),
    k(0x005F, "KP_7", KB, "Number pad 7"),
    k(0x0060, "KP_8", KB, "Number pad 8"),
    k(0x0061, "KP_9", KB, "Number pad 9"),
    k(0x0062, "KP_0", KB, "Number pad 0"),
    k(0x0063, "KP_DOT", KB, "Number pad ."),
    // --- Keyboard Key: symbols, control and navigation ---
    k(0x0035, "GRAVE", KB, "` and ~"),
    k(0x002D, "MINUS", KB, "- and _"),
    k(0x002E, "EQUAL", KB, "= and +"),
    k(0x002F, "LBRACKET", KB, "[ and {"),
    k(0x0030, "RBRACKET", KB, "] and }"),
    k(0x0031, "BACKSLASH", KB, "\\ and |"),
    k(0x0033, "SEMICOLON", KB, "; and :"),
    k(0x0034, "QUOTE", KB, "' and \""),
    k(0x0036, "COMMA", KB, ", and <"),
    k(0x0037, "DOT", KB, ". and >"),
    k(0x0038, "SLASH", KB, "/ and ?"),
    k(0x0029, "ESC", KB, "Escape"),
    k(0x002B, "TAB", KB, "Tab"),
    k(0x002A, "BACKSPACE", KB, "Backspace"),
    k(0x0028, "ENTER", KB, "Enter"),
    k(0x002C, "SPACE", KB, "Space bar"),
    k(0x00E3, "LWIN", KB, "Left Windows / Command key"),
    k(0x00E0, "LCTRL", KB, "Left Ctrl"),
    k(0x00E4, "RCTRL", KB, "Right Ctrl"),
    k(0x00E2, "LALT", KB, "Left Alt / Option"),
    k(0x00E6, "RALT", KB, "Right Alt / Option"),
    k(0x00E1, "LSHIFT", KB, "Left Shift"),
    k(0x00E5, "RSHIFT", KB, "Right Shift"),
    k(0x0052, "UP", KB, "Arrow up"),
    k(0x0050, "LEFT", KB, "Arrow left"),
    k(0x0051, "DOWN", KB, "Arrow down"),
    k(0x004F, "RIGHT", KB, "Arrow right"),
    k(0x0046, "PRINTSCREEN", KB, "Print Screen"),
    k(0x0047, "SCROLLLOCK", KB, "Scroll Lock"),
    k(0x0048, "PAUSE", KB, "Pause / Break"),
    k(0x0049, "INSERT", KB, "Insert"),
    k(0x004A, "HOME", KB, "Home"),
    k(0x004C, "DELETE", KB, "Delete"),
    k(0x004D, "END", KB, "End"),
    k(0x004B, "PGUP", KB, "Page Up"),
    k(0x004E, "PGDN", KB, "Page Down"),
    k(0x0039, "CAPSLOCK", KB, "Caps Lock"),
    k(0x0053, "NUMLOCK", KB, "Num Lock"),
    k(0x00E7, "RWIN", KB, "Right Windows / Command key"),
    k(0x0065, "MENU", KB, "Menu (right-click menu) key"),
    k(0x0058, "KP_ENTER", KB, "Number pad Enter"),
    // --- System ---
    k(0x00B2, "CALCULATOR", SY, "Open the calculator (web app label: \"Computer\"; Windows only)"),
    k(0x00B1, "MAIL", SY, "Open the mail app (not on Mac)"),
    k(0x00AF, "MEDIA_PLAYER", SY, "Open the media player (Windows only)"),
    k(0x00B3, "MY_COMPUTER", SY, "Open File Explorer / This PC (Windows only)"),
    k(0x00B4, "WWW_SEARCH", SY, "Open search (Windows only)"),
    k(0x00B5, "WWW_HOME", SY, "Browser home page (Windows only)"),
    k(0x00B6, "WWW_BACK", SY, "Browser back (Windows only)"),
    k(0x00B7, "WWW_FORWARD", SY, "Browser forward (Windows only)"),
    k(0x00B8, "WWW_STOP", SY, "Browser stop loading (Windows only)"),
    k(0x00B9, "WWW_REFRESH", SY, "Browser refresh (Windows only)"),
    k(0x00BA, "WWW_FAVORITES", SY, "Browser favorites (Windows only)"),
    k(0x00BD, "BRIGHTNESS_UP", SY, "Screen brightness up"),
    k(0x00BE, "BRIGHTNESS_DOWN", SY, "Screen brightness down"),
    k(0x00AC, "PREV_TRACK", SY, "Previous track"),
    k(0x00AB, "NEXT_TRACK", SY, "Next track"),
    k(0x00A8, "MUTE", SY, "Mute"),
    k(0x00A9, "VOLUME_UP", SY, "Volume up"),
    k(0x00AA, "VOLUME_DOWN", SY, "Volume down"),
    k(0x00AD, "MEDIA_STOP", SY, "Stop playback"),
    k(0x00AE, "PLAY_PAUSE", SY, "Play / pause"),
    k(0x0032, "NONUS_HASH", SY, "Extra # key on ISO layouts (web app label \"µ*\")"),
    k(0x0064, "NONUS_BACKSLASH", SY, "Extra \\ key next to left Shift on ISO layouts (label \"< >\")"),
    // --- Macro Key ---
    k(0x7700, "M1", MK, "Play macro 1"),
    k(0x7701, "M2", MK, "Play macro 2"),
    k(0x7702, "M3", MK, "Play macro 3"),
    k(0x7703, "M4", MK, "Play macro 4"),
    k(0x7704, "M5", MK, "Play macro 5"),
    k(0x7705, "M6", MK, "Play macro 6"),
    k(0x7706, "M7", MK, "Play macro 7"),
    k(0x7707, "M8", MK, "Play macro 8"),
    k(0x7708, "M9", MK, "Play macro 9"),
    k(0x7709, "M10", MK, "Play macro 10"),
    k(0x770A, "M11", MK, "Play macro 11"),
    k(0x770B, "M12", MK, "Play macro 12"),
    k(0x770C, "M13", MK, "Play macro 13"),
    k(0x770D, "M14", MK, "Play macro 14"),
    k(0x770E, "M15", MK, "Play macro 15"),
    k(0x770F, "M16", MK, "Play macro 16"),
    // --- Light Effect ---
    k(0x7820, "RGB_TOGGLE", LE, "Turn the key lighting on or off"),
    k(0x7821, "RGB_MODE_NEXT", LE, "Next lighting effect"),
    k(0x7822, "RGB_MODE_PREV", LE, "Previous lighting effect"),
    k(0x7823, "RGB_HUE_UP", LE, "Shift the lighting colour forward"),
    k(0x7824, "RGB_HUE_DOWN", LE, "Shift the lighting colour back"),
    k(0x7827, "RGB_BRIGHT_UP", LE, "Lighting brighter"),
    k(0x7828, "RGB_BRIGHT_DOWN", LE, "Lighting dimmer"),
    k(0x7829, "RGB_SPEED_UP", LE, "Lighting effect faster"),
    k(0x782A, "RGB_SPEED_DOWN", LE, "Lighting effect slower"),
    // --- Expand ---
    k(0x0001, "TRANSPARENT", EX, "Do whatever the key does on the layer below"),
    k(0x5221, "WIN_FN", EX, "Fn key for Windows mode: hold to use layer 1"),
    k(0x5223, "MAC_FN", EX, "Fn key for Mac mode: hold to use layer 3"),
    k(0x00CD, "MOUSE_UP", EX, "Move the mouse pointer up"),
    k(0x00CE, "MOUSE_DOWN", EX, "Move the mouse pointer down"),
    k(0x00CF, "MOUSE_LEFT", EX, "Move the mouse pointer left"),
    k(0x00D0, "MOUSE_RIGHT", EX, "Move the mouse pointer right"),
    k(0x00D1, "MOUSE_1", EX, "Left mouse click"),
    k(0x00D2, "MOUSE_2", EX, "Right mouse click"),
    k(0x00D3, "MOUSE_3", EX, "Middle mouse click"),
    k(0x00D4, "MOUSE_4", EX, "Mouse back button"),
    k(0x00D5, "MOUSE_5", EX, "Mouse forward button"),
    k(0x00D9, "WHEEL_UP", EX, "Scroll up"),
    k(0x00DA, "WHEEL_DOWN", EX, "Scroll down"),
    k(0x00DB, "WHEEL_LEFT", EX, "Scroll left"),
    k(0x00DC, "WHEEL_RIGHT", EX, "Scroll right"),
    k(0x00C1, "MISSION_CONTROL", EX, "Mission Control (macOS)"),
    k(0x00C2, "LAUNCHPAD", EX, "Launchpad (macOS)"),
    k(0x7E01, "SWAP_WASD", EX, "MADLIONS: swap WASD and the arrow keys (on/off)"),
    k(0x7E02, "WIN_MAC_SWITCH", EX, "MADLIONS: switch between Windows mode and Mac mode"),
    k(0x7E03, "WIN_LOCK", EX, "MADLIONS: lock the Windows key so it does nothing (on/off)"),
    k(0x7E04, "NKRO_6KRO", EX, "MADLIONS: switch between all-key rollover and 6-key rollover"),
];

/// Find a keycode by its short name (case-insensitive) or as hex ("0x0029").
pub fn parse_keycode(s: &str) -> Result<u16> {
    let t = s.trim();
    if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return Ok(u16::from_str_radix(h, 16)?);
    }
    if let Some(info) = KEYCODES.iter().find(|i| i.name.eq_ignore_ascii_case(t)) {
        return Ok(info.code);
    }
    if t.eq_ignore_ascii_case("NO") || t.eq_ignore_ascii_case("NONE") {
        return Ok(0);
    }
    bail!("unknown key name {s:?}; use a name from the keycode table or hex like 0x0029")
}

/// Look up a keycode in the web app's picker table.
pub fn keycode_info(code: u16) -> Option<&'static KeycodeInfo> {
    KEYCODES.iter().find(|i| i.code == code)
}

/// Short plain-English description of any keycode, including ones the web
/// app cannot show (mod combos, layer-tap) and the advanced-key slots.
pub fn describe(code: u16) -> String {
    if let Some(i) = keycode_info(code) {
        return i.name.to_string();
    }
    let class = (code >> 8) as u8;
    let id = code as u8;
    match code {
        0x0000 => "NO (does nothing)".into(),
        0x0002..=0x00FF => format!("basic key {id:#04X}"),
        0x0100..=0x1FFF => format!("{}+{}", mods_name(class & 0x1F), describe(id as u16)),
        0x2000..=0x3FFF => format!("hold {} / tap {}", mods_name(class & 0x1F), describe(id as u16)),
        0x4000..=0x4FFF => format!("hold layer {} / tap {}", class & 0x0F, describe(id as u16)),
        0x5200..=0x521F => format!("go to layer {}", id & 0x1F),
        0x5220..=0x523F => format!("hold for layer {}", id & 0x1F),
        0x5240..=0x525F => format!("set base layer {}", id & 0x1F),
        0x5260..=0x527F => format!("toggle layer {}", id & 0x1F),
        0x5280..=0x529F => format!("one-shot layer {}", id & 0x1F),
        0x5700..=0x5713 => format!("Hold/Click (MT) advanced key, slot {id}"),
        0x5714..=0x57FF => format!("Toggle (TGL) advanced key, slot {id}"),
        0x7700..=0x77FF => format!("macro M{}", id as u16 + 1),
        0x7C00 => "BOOTLOADER (blocked)".into(),
        0x7C03 => "CLEAR SETTINGS (blocked)".into(),
        0x7E05..=0x7E18 => format!("DKS advanced key, slot {}", id - 0x05),
        0x7E1A..=0x7E2D => format!("Rappy Snappy / SOCD advanced key, slot {}", id - 0x1A),
        _ => format!("{code:#06X}"),
    }
}

fn mods_name(m: u8) -> String {
    let side = if m & 0x10 != 0 { "R" } else { "L" };
    let mut parts = Vec::new();
    for (bit, n) in [(1, "Ctrl"), (2, "Shift"), (4, "Alt"), (8, "Win")] {
        if m & bit != 0 {
            parts.push(format!("{side}{n}"));
        }
    }
    if parts.is_empty() { "?".into() } else { parts.join("+") }
}

// ---------------------------------------------------------------------------
// Macros
// ---------------------------------------------------------------------------

/// Macro byte codes (`Ru` enum). Every action starts with prefix 0x01.
pub mod macro_code {
    pub const PREFIX: u8 = 0x01;
    pub const TAP: u8 = 0x01;
    pub const DOWN: u8 = 0x02;
    pub const UP: u8 = 0x03;
    pub const DELAY: u8 = 0x04;
    pub const EXT_TAP: u8 = 0x05;
    pub const EXT_DOWN: u8 = 0x06;
    pub const EXT_UP: u8 = 0x07;
}

/// One action inside a macro, as stored in the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MacroAction {
    /// Press and release a basic key (`01 01 kk`).
    Tap(u8),
    /// Press a basic key and keep it down (`01 02 kk`). The web app's editor
    /// writes only Down, Up and Delay.
    Down(u8),
    /// Release a basic key (`01 03 kk`).
    Up(u8),
    /// Wait this many milliseconds (`01 04 lo+1 hi+1`).
    Delay(u16),
    /// Tap a full 16-bit keycode (`01 05 id class`).
    ExtTap(u16),
    /// Press a full 16-bit keycode (`01 06 id class`).
    ExtDown(u16),
    /// Release a full 16-bit keycode (`01 07 id class`).
    ExtUp(u16),
    /// A plain text character (byte without the 0x01 prefix). VIA writes these
    /// for typed text; the MADLIONS web app cannot show them.
    Char(u8),
}

impl MacroAction {
    fn validate(&self) -> Result<()> {
        match *self {
            MacroAction::Tap(k) | MacroAction::Down(k) | MacroAction::Up(k) => {
                ensure!(k != 0, "macro key code 0 is not allowed (0 ends the macro)")
            }
            MacroAction::Delay(ms) => ensure!(
                ms <= MACRO_DELAY_MAX_MS,
                "macro delay {ms} ms is above {MACRO_DELAY_MAX_MS} ms"
            ),
            MacroAction::ExtTap(c) | MacroAction::ExtDown(c) | MacroAction::ExtUp(c) => {
                ensure!(c & 0xFF != 0 && c >> 8 != 0, "keycode {c:#06X} cannot be stored as a 16-bit macro step (contains a 0 byte)");
                check_writable(c)?;
            }
            MacroAction::Char(b) => ensure!(b >= 0x02, "text byte {b:#04X} is not allowed"),
        }
        Ok(())
    }

    /// Bytes for this action, exactly as the web app builds them.
    pub fn encode(&self) -> Vec<u8> {
        use macro_code::*;
        match *self {
            MacroAction::Tap(k) => vec![PREFIX, TAP, k],
            MacroAction::Down(k) => vec![PREFIX, DOWN, k],
            MacroAction::Up(k) => vec![PREFIX, UP, k],
            MacroAction::Delay(ms) => {
                // web app: little-endian u16, +1 on each byte, clipped at 0xFF
                let lo = ((ms & 0xFF) + 1).min(0xFF) as u8;
                let hi = ((ms >> 8) + 1).min(0xFF) as u8;
                vec![PREFIX, DELAY, lo, hi]
            }
            MacroAction::ExtTap(c) => vec![PREFIX, EXT_TAP, c as u8, (c >> 8) as u8],
            MacroAction::ExtDown(c) => vec![PREFIX, EXT_DOWN, c as u8, (c >> 8) as u8],
            MacroAction::ExtUp(c) => vec![PREFIX, EXT_UP, c as u8, (c >> 8) as u8],
            MacroAction::Char(b) => vec![b],
        }
    }
}

/// Turn one macro into bytes (no trailing 0).
pub fn encode_macro(actions: &[MacroAction]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    for a in actions {
        a.validate()?;
        out.extend(a.encode());
    }
    Ok(out)
}

/// Turn the bytes of one macro (without its trailing 0) back into actions.
pub fn decode_macro(b: &[u8]) -> Result<Vec<MacroAction>> {
    use macro_code::*;
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] != PREFIX {
            out.push(MacroAction::Char(b[i]));
            i += 1;
            continue;
        }
        let Some(&kind) = b.get(i + 1) else { bail!("macro ends in the middle of an action") };
        let len = match kind {
            TAP | DOWN | UP => 3,
            DELAY | EXT_TAP | EXT_DOWN | EXT_UP => 4,
            _ => bail!("unknown macro action type {kind:#04X} at byte {i}"),
        };
        ensure!(i + len <= b.len(), "macro ends in the middle of an action");
        let p = &b[i..i + len];
        out.push(match kind {
            TAP => MacroAction::Tap(p[2]),
            DOWN => MacroAction::Down(p[2]),
            UP => MacroAction::Up(p[2]),
            DELAY => MacroAction::Delay((p[2] as u16).wrapping_sub(1) & 0xFF | ((p[3] as u16).wrapping_sub(1) & 0xFF) << 8),
            EXT_TAP => MacroAction::ExtTap(u16::from_le_bytes([p[2], p[3]])),
            EXT_DOWN => MacroAction::ExtDown(u16::from_le_bytes([p[2], p[3]])),
            _ => MacroAction::ExtUp(u16::from_le_bytes([p[2], p[3]])),
        });
        i += len;
    }
    Ok(out)
}

/// Join all macros into the keyboard's macro buffer: each non-empty macro is
/// followed by one 0 byte, an empty macro is a single 0 (same as the web app).
pub fn encode_macro_buffer(macros: &[Vec<MacroAction>]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    for m in macros {
        out.extend(encode_macro(m)?);
        out.push(0);
    }
    Ok(out)
}

/// Split a raw macro buffer into `count` macros, the way the web app does:
/// split at 0 bytes and stop once `count` macros are found.
pub fn decode_macro_buffer(raw: &[u8], count: usize) -> Result<Vec<Vec<MacroAction>>> {
    let mut pieces: Vec<&[u8]> = Vec::new();
    let mut start = 0;
    for (i, &b) in raw.iter().enumerate() {
        if pieces.len() >= count {
            break;
        }
        if b == 0 {
            pieces.push(&raw[start..i]);
            start = i + 1;
        }
    }
    pieces.iter().map(|p| decode_macro(p)).collect()
}

/// A step in the web app's macro editor: press or release one key, then wait.
/// The editor always stores steps as pairs (Down|Up, Delay).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroStep {
    /// Basic keycode (0x04-0xE7, mouse buttons 0xD1-0xD5).
    pub key: u8,
    /// true = key down, false = key up.
    pub press: bool,
    /// Wait after this step, in ms.
    pub delay_ms: u16,
}

/// Editor steps -> stored actions (Down/Up followed by Delay, like the web app).
pub fn steps_to_actions(steps: &[MacroStep]) -> Vec<MacroAction> {
    steps
        .iter()
        .flat_map(|s| {
            let a = if s.press { MacroAction::Down(s.key) } else { MacroAction::Up(s.key) };
            [a, MacroAction::Delay(s.delay_ms)]
        })
        .collect()
}

/// Stored actions -> editor steps. Fails on macros the web app's editor
/// cannot show either ("macro format is wrong, please re-record").
pub fn actions_to_steps(actions: &[MacroAction]) -> Result<Vec<MacroStep>> {
    let mut out = Vec::new();
    for pair in actions.chunks(2) {
        let delay_ms = match pair.get(1) {
            Some(MacroAction::Delay(ms)) => *ms,
            None => 0,
            Some(other) => bail!("expected a delay after each key step, found {other:?}"),
        };
        let (key, press) = match pair[0] {
            MacroAction::Down(k) => (k, true),
            MacroAction::Up(k) => (k, false),
            other => bail!("the web app's editor cannot show {other:?}"),
        };
        out.push(MacroStep { key, press, delay_ms });
    }
    Ok(out)
}

/// Everything about the macro store.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Macros {
    /// Number of macro slots the firmware has (VIA 0x0C).
    pub count: u8,
    /// Size of the macro buffer in bytes (VIA 0x0D).
    pub buffer_size: u16,
    /// One list of actions per slot.
    pub macros: Vec<Vec<MacroAction>>,
}

/// VIA 0x0C: `0C` -> `0C <count>`. Pure read, sent by the web app on load.
pub fn get_macro_count(kb: &mut Keyboard) -> Result<u8> {
    Ok(kb.xfer(&[cmd::MACRO_GET_COUNT])?[1])
}

/// VIA 0x0D: `0D` -> `0D <size_hi> <size_lo>`. Pure read, sent on load.
pub fn get_macro_buffer_size(kb: &mut Keyboard) -> Result<u16> {
    Ok(proto::be16(&kb.xfer(&[cmd::MACRO_GET_BUFFER_SIZE])?, 1))
}

/// Raw macro buffer, read like the web app: 28-byte chunks
/// (`0E <off_hi> <off_lo> <n>` -> `0E <off_hi> <off_lo> <n> <n bytes>`),
/// stopping early once it has seen all `count` zero terminators.
pub fn get_macro_buffer_raw(kb: &mut Keyboard, count: u8, size: u16) -> Result<Vec<u8>> {
    let total = size as usize;
    let mut raw = Vec::new();
    let mut zeros = 0usize;
    let mut off = 0usize;
    while off < total {
        let req_n = CHUNK.min(total - off);
        let ob = (off as u16).to_be_bytes();
        let r = kb.xfer(&[cmd::MACRO_GET_BUFFER, ob[0], ob[1], req_n as u8])?;
        ensure!(r[1..3] == ob, "macro buffer reply for offset {off} came back for another offset");
        let n = (r[3] as usize).min(req_n);
        let chunk = &r[4..4 + n];
        raw.extend_from_slice(chunk);
        zeros += chunk.iter().filter(|&&b| b == 0).count();
        if zeros >= count as usize {
            break;
        }
        off += req_n;
    }
    Ok(raw)
}

/// Read all macros (what the web app does on load: 0x0C, 0x0D, then 0x0E chunks).
pub fn get_macros(kb: &mut Keyboard) -> Result<Macros> {
    let count = get_macro_count(kb)?;
    let buffer_size = get_macro_buffer_size(kb)?;
    let raw = get_macro_buffer_raw(kb, count, buffer_size)?;
    let mut macros = decode_macro_buffer(&raw, count as usize)?;
    macros.resize(count as usize, Vec::new());
    Ok(Macros { count, buffer_size, macros })
}

/// Write all macros. Packets: `0F <off_hi> <off_lo> <n> <n bytes>`, n <= 28,
/// back to back, no flash byte, no delays, only as many bytes as needed.
pub fn set_macros(kb: &mut Keyboard, macros: &[Vec<MacroAction>]) -> Result<()> {
    let count = get_macro_count(kb)? as usize;
    let size = get_macro_buffer_size(kb)? as usize;
    ensure!(macros.len() <= count, "the keyboard has {count} macro slots, got {}", macros.len());
    let mut all = macros.to_vec();
    all.resize(count, Vec::new());
    let bytes = encode_macro_buffer(&all)?;
    ensure!(bytes.len() <= size, "macros need {} bytes but the keyboard has room for {size}", bytes.len());
    for (i, chunk) in bytes.chunks(CHUNK).enumerate() {
        let off = ((i * CHUNK) as u16).to_be_bytes();
        let mut req = vec![cmd::MACRO_SET_BUFFER, off[0], off[1], chunk.len() as u8];
        req.extend_from_slice(chunk);
        kb.xfer(&req)?;
    }
    Ok(())
}

/// Replace one macro slot (0-based) and keep the others, exactly like the web
/// app's `setMacroBuffer(index, actions)`: read all, swap one, write all.
pub fn set_macro(kb: &mut Keyboard, slot: usize, actions: &[MacroAction]) -> Result<()> {
    let mut m = get_macros(kb)?;
    ensure!(slot < m.count as usize, "macro slot {slot} does not exist (0-{})", m.count.saturating_sub(1));
    encode_macro(actions)?;
    m.macros[slot] = actions.to_vec();
    set_macros(kb, &m.macros)
}

// ---------------------------------------------------------------------------
// Tests (no keyboard needed)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_has_61_keys_and_no_overlap() {
        assert_eq!(LAYOUT.len(), 61);
        assert_eq!(LAYOUT.len() + EMPTY_POSITIONS.len(), KEYS);
        for &(r, c) in &EMPTY_POSITIONS {
            assert!(physical_key(r, c).is_none());
        }
    }

    #[test]
    fn delay_round_trip_matches_web_app() {
        assert_eq!(MacroAction::Delay(0).encode(), vec![1, 4, 1, 1]);
        assert_eq!(MacroAction::Delay(300).encode(), vec![1, 4, 0x2D, 0x02]);
        for ms in [1u16, 10, 254, 256, 1000, 30000, MACRO_DELAY_MAX_MS] {
            let b = MacroAction::Delay(ms).encode();
            assert_eq!(decode_macro(&b).unwrap(), vec![MacroAction::Delay(ms)]);
        }
    }

    #[test]
    fn buffer_round_trip() {
        let m = vec![
            steps_to_actions(&[MacroStep { key: 0x04, press: true, delay_ms: 20 }, MacroStep { key: 0x04, press: false, delay_ms: 5 }]),
            vec![],
            vec![MacroAction::Tap(0x05)],
        ];
        let b = encode_macro_buffer(&m).unwrap();
        assert_eq!(decode_macro_buffer(&b, 3).unwrap(), m);
        assert_eq!(actions_to_steps(&m[0]).unwrap().len(), 2);
    }

    #[test]
    fn names() {
        assert_eq!(parse_keycode("esc").unwrap(), 0x29);
        assert_eq!(parse_keycode("0x7700").unwrap(), macro_keycode(0));
        assert_eq!(describe(0x5221), "WIN_FN");
        assert!(check_writable(0x7C00).is_err());
    }
}
