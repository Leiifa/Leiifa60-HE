//! Advanced keys and keyboard feature switches.
//!
//! This covers the web driver's "Advanced Key" tab and the on/off switches the
//! web driver keeps in the `feature` block (WASD swap, Mac mode, Win lock,
//! 6-key rollover). It mirrors the `DuckBread` controller (MAD60 HE V2,
//! `isV2 = true`) byte for byte.
//!
//! # How the keyboard stores advanced keys
//!
//! There are two storage schemes:
//!
//! * **DKS, MT and TGL live in the keymap.** The settings go into a numbered
//!   slot, and a special keycode that points at that slot is written to the key
//!   with the normal VIA "set keycode" command (`0x05`):
//!   * DKS slot `n` (0..=19) is keycode `0x7E00 | (n + 5)` (`0x7E05..=0x7E18`).
//!   * MT and TGL both use tap-dance slots. Keycode `0x5700 | i`. Slots
//!     `0..=19` are MT (hold/tap), slots `20..` are TGL (toggle).
//!
//!   Because they are keycodes, these are per layer.
//! * **RS and SOCD live in 20 "key pair" slots** (vendor sub `0x20`). Each slot
//!   names its two keys by row/column directly. Nothing is written to the
//!   keymap. The web app only offers them on layer 0 ("Win Base") and always
//!   writes `layer = 0`.
//!
//! The web app allows at most [`MAX_ADVANCED_KEYS`] (20) advanced keys in
//! total: DKS slots in use + tap-dance slots in use + key-pair slots whose
//! mode is not `None`.
//!
//! # What the web app reads when it opens the keyboard
//!
//! All pure reads, none of them change anything:
//! * keymap buffer, VIA `0x12` (20 packets of 28 bytes),
//! * feature flags `02 96 11`, active layer `02 96 13`,
//! * tap-dance get `FE 0D 01 <i>` for every tap-dance slot the keymap uses,
//! * DKS get `02 96 0F 00 00 01 <n>` for every DKS slot the keymap uses,
//! * key-pair get `02 96 20 00 00 01 <n> 00 <n>` for all 20 slots.
//!
//! # Blocked
//!
//! "Restore factory settings" (`03 96 15`), the firmware-update channel
//! (`0x98`), VIA `0x0A` (EEPROM reset) and `0x0B` (bootloader jump) are not
//! exposed here. [`crate::proto::check_raw_safety`] refuses them.

use crate::device::{Keyboard, Report};
use crate::proto::{self, COLS, ROWS};
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Wire constants
// ---------------------------------------------------------------------------

/// Number of keymap layers (Win Base, Win Fn, Mac Base, Mac Fn).
pub const LAYERS: u8 = 4;

/// Vendor sub-command: dynamic keystroke slots (`Bu.dks`).
const SUB_DKS: u8 = 0x0F;
/// Vendor sub-command: keyboard feature flags (`Bu.feature`).
const SUB_FEATURE: u8 = 0x11;
/// Vendor sub-command: Rappy Snappy / SOCD key pairs (`Bu.rs`).
const SUB_RS: u8 = 0x20;

/// Sub-field byte for DKS and key-pair packets (`Nu` / `Fu` enums).
const FIELD_GET: u8 = 0x01;
const FIELD_SET: u8 = 0x03;

/// Vial-style prefix used for tap dance (`Mu.id_vial_prefix`).
const VIAL_PREFIX: u8 = 0xFE;
/// Tap-dance entry op (`Bu.entryOp`).
const VIAL_TAP_DANCE: u8 = 0x0D;
const TD_GET: u8 = 0x01;
const TD_SET: u8 = 0x02;

// ---------------------------------------------------------------------------
// Keycodes and limits
// ---------------------------------------------------------------------------

/// The web app refuses to add a 21st advanced key.
pub const MAX_ADVANCED_KEYS: usize = 20;

/// Keycode class byte for tap dance (MT and TGL).
pub const KC_CLASS_TAP_DANCE: u8 = 0x57;
/// Keycode class byte for "keyboard/user" codes, used for DKS.
pub const KC_CLASS_KB_USER: u8 = 0x7E;

/// Number of DKS slots.
pub const DKS_SLOTS: u8 = 20;
/// keyId of DKS slot 0 inside class 0x7E.
const DKS_KEYID_FIRST: u8 = 0x05;

/// MT uses tap-dance slots 0..=19.
pub const MT_FIRST: u8 = 0;
pub const MT_LAST: u8 = 0x13;
/// TGL uses tap-dance slots from 20 up. The web app has no upper bound other
/// than the 20-key total, so 20 + 19 = 39 is the highest slot it can reach.
pub const TGL_FIRST: u8 = 0x14;
pub const TGL_LAST: u8 = 0x27;

/// Number of RS/SOCD key-pair slots.
pub const PAIR_SLOTS: u8 = 20;

/// MT "press and hold time" slider: 10..=1000 ms in steps of 10, default 10.
pub const MT_HOLD_MS_MIN: u16 = 10;
pub const MT_HOLD_MS_MAX: u16 = 1000;
pub const MT_HOLD_MS_STEP: u16 = 10;
pub const MT_HOLD_MS_DEFAULT: u16 = 10;
/// The web app always writes 200 ms as the timer of a TGL slot.
pub const TGL_TIMER_MS: u16 = 200;

/// RS/SOCD trigger travel. The slider runs from 0.10 mm to the switch limit
/// of the factory switch (3.5 mm for the MAD60 HE V2 Ultra), step 0.02 mm.
/// When you do not move the slider the web app uses the current global
/// actuation point.
pub const PAIR_TRAVEL_MIN_MM: f32 = 0.10;
pub const PAIR_TRAVEL_MAX_MM: f32 = 3.50;
pub const PAIR_TRAVEL_STEP_MM: f32 = 0.02;

/// The web app shows the four DKS points at these depths and does not let you
/// move them (`ban-change-point`). They are not part of the packet.
pub const DKS_POINTS_MM: [f32; 4] = [1.0, 3.0, 3.0, 1.0];

/// Keycode for DKS slot `slot` (0..=19).
pub fn dks_keycode(slot: u8) -> u16 {
    u16::from_be_bytes([KC_CLASS_KB_USER, DKS_KEYID_FIRST + slot])
}
/// Keycode for tap-dance slot `index` (MT if <= 19, TGL if >= 20).
pub fn tap_dance_keycode(index: u8) -> u16 {
    u16::from_be_bytes([KC_CLASS_TAP_DANCE, index])
}

/// What an advanced keycode in the keymap points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "slot", rename_all = "lowercase")]
pub enum AdvancedRef {
    /// Dynamic keystroke, DKS slot 0..=19.
    Dks(u8),
    /// Hold/tap, tap-dance slot 0..=19.
    Mt(u8),
    /// Toggle, tap-dance slot 20 and up.
    Tgl(u8),
}

/// Recognise the keycodes the web app treats as advanced keys.
pub fn classify_keycode(code: u16) -> Option<AdvancedRef> {
    let [class, id] = code.to_be_bytes();
    match class {
        KC_CLASS_TAP_DANCE if id <= MT_LAST => Some(AdvancedRef::Mt(id)),
        KC_CLASS_TAP_DANCE => Some(AdvancedRef::Tgl(id)),
        KC_CLASS_KB_USER if (DKS_KEYID_FIRST..DKS_KEYID_FIRST + DKS_SLOTS).contains(&id) => {
            Some(AdvancedRef::Dks(id - DKS_KEYID_FIRST))
        }
        _ => None,
    }
}

fn check_pos(layer: u8, row: u8, col: u8) -> Result<()> {
    ensure!(layer < LAYERS, "layer {layer} out of range (0..{LAYERS})");
    ensure!((row as usize) < ROWS && (col as usize) < COLS, "key {row},{col} is outside the 5x14 matrix");
    Ok(())
}

fn be16(r: &Report, i: usize) -> u16 {
    proto::be16(r, i)
}

// ---------------------------------------------------------------------------
// Keymap scan (pure read, the web app's `getAllKeyAction`)
// ---------------------------------------------------------------------------

/// Read the whole keymap with VIA `0x12`, flattened as `[layer][row][col]` (layer-major).
pub fn read_keymap(kb: &mut Keyboard) -> Result<Vec<u16>> {
    Ok(crate::features::keymap::get_keymap(kb)?.layers.into_iter().flatten().collect())
}

/// One key in the keymap that holds an advanced keycode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdvancedBinding {
    pub layer: u8,
    pub row: u8,
    pub col: u8,
    pub target: AdvancedRef,
}

/// List every DKS/MT/TGL keycode in the keymap.
pub fn find_advanced_bindings(keymap: &[u16]) -> Vec<AdvancedBinding> {
    let mut out = Vec::new();
    for (i, &code) in keymap.iter().enumerate() {
        if let Some(target) = classify_keycode(code) {
            let layer = (i / (ROWS * COLS)) as u8;
            let row = ((i / COLS) % ROWS) as u8;
            let col = (i % COLS) as u8;
            out.push(AdvancedBinding { layer, row, col, target });
        }
    }
    out
}

/// How many of the 20 advanced-key places are used, counted the way the web
/// app counts them (distinct slots, not keys).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AdvancedUsage {
    pub dks_slots: Vec<u8>,
    pub mt_slots: Vec<u8>,
    pub tgl_slots: Vec<u8>,
    pub pair_slots: Vec<u8>,
}

impl AdvancedUsage {
    pub fn total(&self) -> usize {
        self.dks_slots.len() + self.mt_slots.len() + self.tgl_slots.len() + self.pair_slots.len()
    }
}

/// Count used slots: scans the keymap and reads all 20 key-pair slots.
pub fn get_advanced_usage(kb: &mut Keyboard) -> Result<AdvancedUsage> {
    let keymap = read_keymap(kb)?;
    let mut u = usage_from_keymap(&keymap);
    for slot in 0..PAIR_SLOTS {
        if get_key_pair(kb, slot)?.mode != PairMode::None {
            u.pair_slots.push(slot);
        }
    }
    Ok(u)
}

fn usage_from_keymap(keymap: &[u16]) -> AdvancedUsage {
    let mut u = AdvancedUsage::default();
    for b in find_advanced_bindings(keymap) {
        let (list, s) = match b.target {
            AdvancedRef::Dks(s) => (&mut u.dks_slots, s),
            AdvancedRef::Mt(s) => (&mut u.mt_slots, s),
            AdvancedRef::Tgl(s) => (&mut u.tgl_slots, s),
        };
        if !list.contains(&s) {
            list.push(s);
        }
    }
    for l in [&mut u.dks_slots, &mut u.mt_slots, &mut u.tgl_slots] {
        l.sort_unstable();
    }
    u
}

// ---------------------------------------------------------------------------
// DKS: dynamic keystroke (vendor sub 0x0F)
// ---------------------------------------------------------------------------

/// What one DKS binding does at one of the four points.
///
/// Points: 1 = pressed past the first point, 2 = bottomed out,
/// 3 = starting to come back up from the bottom, 4 = fully let go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DksEvent {
    /// Nothing happens at this point.
    None,
    /// Quick press-and-release of the bound key at this point.
    Tap,
    /// Press the bound key at this point and keep it held until the given
    /// later point (2, 3 or 4).
    HoldUntil(u8),
}

/// One of the four keys a DKS slot can send.
///
/// `status` is the raw 10-bit timeline the firmware stores. Bit layout
/// (from the web app's DKS slider): bit `3p` = "down at point p+1",
/// bit `3p+1` = "still down on the way to point p+2", bit `3p+2` = "stays
/// down through point p+2" (link). Bit 8 is never set by the web app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DksBinding {
    /// 16-bit VIA keycode to send (0 = empty).
    pub keycode: u16,
    /// Raw 10-bit timeline (see type docs).
    pub status: u16,
}

/// Mask of the bits the firmware uses.
pub const DKS_STATUS_MASK: u16 = 0x03FF;

impl DksBinding {
    /// Build the timeline from four point events. Fails if a hold runs over a
    /// point that also has its own event (the web app hides that point).
    pub fn from_events(keycode: u16, events: [DksEvent; 4]) -> Result<Self> {
        let mut bits = 0u16;
        let mut covered = [false; 4];
        for (p, ev) in events.iter().enumerate() {
            match *ev {
                DksEvent::None => {}
                DksEvent::Tap => {
                    ensure!(!covered[p], "DKS point {} is inside an earlier hold", p + 1);
                    bits |= 1 << (3 * p);
                }
                DksEvent::HoldUntil(end) => {
                    ensure!(!covered[p], "DKS point {} is inside an earlier hold", p + 1);
                    let q = end as usize;
                    ensure!((2..=4).contains(&q) && q - 1 > p, "DKS hold from point {} must end at a later point (2..=4)", p + 1);
                    let q = q - 1; // zero-based end point
                    for b in (3 * p)..=(3 * q - 2) {
                        bits |= 1 << b;
                    }
                    for c in covered.iter_mut().take(q).skip(p + 1) {
                        *c = true;
                    }
                }
            }
        }
        for (p, ev) in events.iter().enumerate() {
            if covered[p] && *ev != DksEvent::None {
                bail!("DKS point {} is inside an earlier hold", p + 1);
            }
        }
        Ok(Self { keycode, status: bits })
    }

    /// Read the timeline back as four point events.
    pub fn events(&self) -> [DksEvent; 4] {
        let bit = |i: usize| self.status & (1 << i) != 0;
        let mut ev = [DksEvent::None; 4];
        let mut p = 0usize;
        while p < 4 {
            if !bit(3 * p) {
                p += 1;
                continue;
            }
            let mut q = p;
            while q < 3 && bit(3 * q + 1) {
                q += 1;
                if !(q < 3 && bit(3 * q - 1)) {
                    break;
                }
            }
            if q == p {
                ev[p] = DksEvent::Tap;
                p += 1;
            } else {
                ev[p] = DksEvent::HoldUntil(q as u8 + 1);
                p = q;
            }
        }
        ev
    }
}

/// A full DKS slot: up to four keys, each with its own timeline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dks {
    pub bindings: [DksBinding; 4],
}

fn check_dks_slot(slot: u8) -> Result<()> {
    ensure!(slot < DKS_SLOTS, "DKS slot {slot} out of range (0..{DKS_SLOTS})");
    Ok(())
}

/// Read DKS slot `slot` (0..=19). Request `02 96 0F 00 00 01 <slot>`,
/// reply: four 4-byte entries from byte 7 (status u16 BE, keycode u16 BE).
pub fn get_dks(kb: &mut Keyboard, slot: u8) -> Result<Dks> {
    check_dks_slot(slot)?;
    let r = proto::custom(kb, true, SUB_DKS, &[0, 0, FIELD_GET, slot])?;
    let mut d = Dks::default();
    for (i, b) in d.bindings.iter_mut().enumerate() {
        let o = 7 + 4 * i;
        b.status = be16(&r, o) & DKS_STATUS_MASK;
        b.keycode = be16(&r, o + 2);
    }
    Ok(d)
}

/// Write DKS slot `slot`. Request `03 96 0F 00 00 03 <slot>` + 16 bytes.
/// This only fills the slot; use [`bind_dks`] to also put it on a key.
pub fn set_dks(kb: &mut Keyboard, slot: u8, dks: &Dks) -> Result<()> {
    check_dks_slot(slot)?;
    let mut rest = vec![0, 0, FIELD_SET, slot];
    for b in &dks.bindings {
        ensure!(b.status & !DKS_STATUS_MASK == 0, "DKS status uses bits above bit 9");
        crate::features::keymap::check_writable(b.keycode)?;
        rest.extend_from_slice(&b.status.to_be_bytes());
        rest.extend_from_slice(&b.keycode.to_be_bytes());
    }
    proto::custom(kb, false, SUB_DKS, &rest)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Tap dance slots (Vial prefix 0xFE): the storage behind MT and TGL
// ---------------------------------------------------------------------------

/// Raw tap-dance slot as stored by the firmware.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TapDance {
    /// Keycode sent on a short press.
    pub tap: u16,
    /// Keycode sent when held (0 for TGL).
    pub hold: u16,
    /// Timer in ms. For MT this is the hold time; TGL always uses 200.
    pub timer_ms: u16,
}

/// Read tap-dance slot `index`. Request `FE 0D 01 <index>`, reply tap @4,
/// hold @6, timer @8 (all u16 BE).
pub fn get_tap_dance(kb: &mut Keyboard, index: u8) -> Result<TapDance> {
    let r = kb.xfer(&[VIAL_PREFIX, VIAL_TAP_DANCE, TD_GET, index])?;
    Ok(TapDance { tap: be16(&r, 4), hold: be16(&r, 6), timer_ms: be16(&r, 8) })
}

/// Write tap-dance slot `index`. Request `FE 0D 02 <index> tap hold timer`.
pub fn set_tap_dance(kb: &mut Keyboard, index: u8, td: &TapDance) -> Result<()> {
    let t = td.tap.to_be_bytes();
    let h = td.hold.to_be_bytes();
    let m = td.timer_ms.to_be_bytes();
    kb.xfer(&[VIAL_PREFIX, VIAL_TAP_DANCE, TD_SET, index, t[0], t[1], h[0], h[1], m[0], m[1]])?;
    Ok(())
}

// ---------------------------------------------------------------------------
// MT: hold / tap
// ---------------------------------------------------------------------------

/// Hold/tap ("MT"): one key on a short press, another when held.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoldTap {
    /// Basic keycode (0x0000..=0x00FF) for a short press.
    pub tap: u16,
    /// Basic keycode (0x0000..=0x00FF) when held.
    pub hold: u16,
    /// How long you must hold before it counts as "held", 10..=1000 ms.
    pub hold_ms: u16,
}

fn check_mt(index: u8, mt: &HoldTap) -> Result<()> {
    ensure!(index <= MT_LAST, "MT slot {index} out of range (0..={MT_LAST})");
    // The web app saves only the low byte (keyId) of each MT key.
    ensure!(mt.tap <= 0xFF && mt.hold <= 0xFF, "MT keys must be basic keycodes (0x00..=0xFF)");
    ensure!(
        (MT_HOLD_MS_MIN..=MT_HOLD_MS_MAX).contains(&mt.hold_ms),
        "MT hold time must be {MT_HOLD_MS_MIN}..={MT_HOLD_MS_MAX} ms"
    );
    Ok(())
}

/// Read MT slot `index` (0..=19).
pub fn get_mt(kb: &mut Keyboard, index: u8) -> Result<HoldTap> {
    ensure!(index <= MT_LAST, "MT slot {index} out of range (0..={MT_LAST})");
    let td = get_tap_dance(kb, index)?;
    Ok(HoldTap { tap: td.tap, hold: td.hold, hold_ms: td.timer_ms })
}

/// Write MT slot `index` (0..=19). Does not touch the keymap.
pub fn set_mt(kb: &mut Keyboard, index: u8, mt: &HoldTap) -> Result<()> {
    check_mt(index, mt)?;
    set_tap_dance(kb, index, &TapDance { tap: mt.tap, hold: mt.hold, timer_ms: mt.hold_ms })
}

// ---------------------------------------------------------------------------
// TGL: toggle
// ---------------------------------------------------------------------------

/// Toggle ("TGL"): a short press latches the key down, the next short press
/// lets it go. Holding the key works like a normal key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Toggle {
    /// Keycode that gets latched.
    pub key: u16,
}

/// Read TGL slot `index` (20..=39).
pub fn get_tgl(kb: &mut Keyboard, index: u8) -> Result<Toggle> {
    ensure!((TGL_FIRST..=TGL_LAST).contains(&index), "TGL slot {index} out of range ({TGL_FIRST}..={TGL_LAST})");
    Ok(Toggle { key: get_tap_dance(kb, index)?.tap })
}

/// Write TGL slot `index` (20..=39) exactly like the web app: tap = key,
/// hold = 0, timer = 200 ms. Does not touch the keymap.
pub fn set_tgl(kb: &mut Keyboard, index: u8, tgl: &Toggle) -> Result<()> {
    ensure!((TGL_FIRST..=TGL_LAST).contains(&index), "TGL slot {index} out of range ({TGL_FIRST}..={TGL_LAST})");
    crate::features::keymap::check_writable(tgl.key)?;
    set_tap_dance(kb, index, &TapDance { tap: tgl.key, hold: 0, timer_ms: TGL_TIMER_MS })
}

// ---------------------------------------------------------------------------
// Putting DKS / MT / TGL on a key (slot choice copied from the web app)
// ---------------------------------------------------------------------------

/// Which slot the web app would use for a key: keep the slot already on the
/// key if it is the same type, otherwise highest used slot of that type + 1.
fn pick_slot(keymap: &[u16], layer: u8, row: u8, col: u8, kind: fn(AdvancedRef) -> Option<u8>, first: u8, last: u8) -> Result<u8> {
    let here = keymap[(layer as usize * ROWS + row as usize) * COLS + col as usize];
    if let Some(s) = classify_keycode(here).and_then(kind) {
        return Ok(s);
    }
    let used: Vec<u8> = find_advanced_bindings(keymap).into_iter().filter_map(|b| kind(b.target)).collect();
    let next = used.iter().max().map_or(first, |m| m + 1);
    ensure!(next <= last, "no free slot left (the web app counts upward and does not reuse gaps)");
    Ok(next)
}

fn check_room(kb: &mut Keyboard, keymap: &[u16], layer: u8, row: u8, col: u8) -> Result<()> {
    let here = keymap[(layer as usize * ROWS + row as usize) * COLS + col as usize];
    if classify_keycode(here).is_some() {
        return Ok(()); // editing an existing advanced key
    }
    let mut u = usage_from_keymap(keymap);
    for slot in 0..PAIR_SLOTS {
        if get_key_pair(kb, slot)?.mode != PairMode::None {
            u.pair_slots.push(slot);
        }
    }
    ensure!(u.total() < MAX_ADVANCED_KEYS, "already {} advanced keys; the limit is {MAX_ADVANCED_KEYS}", u.total());
    Ok(())
}

/// Put a DKS on a key: write the slot (sub 0x0F), then the keycode (VIA 0x05).
/// Returns the slot used.
pub fn bind_dks(kb: &mut Keyboard, layer: u8, row: u8, col: u8, dks: &Dks) -> Result<u8> {
    check_pos(layer, row, col)?;
    let keymap = read_keymap(kb)?;
    check_room(kb, &keymap, layer, row, col)?;
    let kind = |r| if let AdvancedRef::Dks(s) = r { Some(s) } else { None };
    let slot = pick_slot(&keymap, layer, row, col, kind, 0, DKS_SLOTS - 1)?;
    set_dks(kb, slot, dks)?;
    proto::set_keycode(kb, layer, row, col, dks_keycode(slot))?;
    Ok(slot)
}

/// Put a hold/tap on a key: tap-dance slot first, then the keycode.
pub fn bind_mt(kb: &mut Keyboard, layer: u8, row: u8, col: u8, mt: &HoldTap) -> Result<u8> {
    check_pos(layer, row, col)?;
    let keymap = read_keymap(kb)?;
    check_room(kb, &keymap, layer, row, col)?;
    let kind = |r| if let AdvancedRef::Mt(s) = r { Some(s) } else { None };
    let index = pick_slot(&keymap, layer, row, col, kind, MT_FIRST, MT_LAST)?;
    set_mt(kb, index, mt)?;
    proto::set_keycode(kb, layer, row, col, tap_dance_keycode(index))?;
    Ok(index)
}

/// Put a toggle on a key: tap-dance slot first, then the keycode.
pub fn bind_tgl(kb: &mut Keyboard, layer: u8, row: u8, col: u8, tgl: &Toggle) -> Result<u8> {
    check_pos(layer, row, col)?;
    let keymap = read_keymap(kb)?;
    check_room(kb, &keymap, layer, row, col)?;
    let kind = |r| if let AdvancedRef::Tgl(s) = r { Some(s) } else { None };
    let index = pick_slot(&keymap, layer, row, col, kind, TGL_FIRST, TGL_LAST)?;
    set_tgl(kb, index, tgl)?;
    proto::set_keycode(kb, layer, row, col, tap_dance_keycode(index))?;
    Ok(index)
}

/// Remove a DKS/MT/TGL from a key by writing a normal keycode back. Like the
/// web app, the slot contents are left in place on the keyboard.
pub fn unbind_key(kb: &mut Keyboard, layer: u8, row: u8, col: u8, restore_keycode: u16) -> Result<()> {
    check_pos(layer, row, col)?;
    crate::features::keymap::check_writable(restore_keycode)?;
    ensure!(classify_keycode(restore_keycode).is_none(), "restore keycode is itself an advanced key");
    proto::set_keycode(kb, layer, row, col, restore_keycode)
}

// ---------------------------------------------------------------------------
// RS and SOCD key pairs (vendor sub 0x20, `RappySnappy` packet)
// ---------------------------------------------------------------------------

/// What a key pair does. Values are the firmware's `mode` byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum PairMode {
    /// Slot unused.
    None = 0,
    /// Rappy Snappy: whichever of the two keys is pressed deeper wins.
    RappySnappy = 1,
    /// SOCD "last input priority": the newest press wins.
    SocdLastInput = 2,
    /// SOCD "absolute key 1 priority".
    SocdKey1Wins = 3,
    /// SOCD "absolute key 2 priority".
    SocdKey2Wins = 4,
    /// SOCD "neutral": both held = neither is sent.
    SocdNeutral = 5,
    /// OKS. Exists in the firmware enum, but the web app does not offer it on
    /// this keyboard, so [`set_key_pair`] refuses it.
    Oks = 6,
}

impl PairMode {
    pub fn from_u8(v: u8) -> Option<Self> {
        Some(match v {
            0 => Self::None,
            1 => Self::RappySnappy,
            2 => Self::SocdLastInput,
            3 => Self::SocdKey1Wins,
            4 => Self::SocdKey2Wins,
            5 => Self::SocdNeutral,
            6 => Self::Oks,
            _ => return None,
        })
    }
}

/// One RS/SOCD slot.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeyPair {
    pub mode: PairMode,
    /// Trigger travel for the pair, mm (`rsApcLv`, stored in 0.01 mm).
    pub travel_mm: f32,
    /// `gapcSw`. The web app always writes 1 for new pairs ("with global")
    /// and has no visible switch for it.
    pub follow_global: bool,
    /// `rtSw`: rapid trigger on for both keys ("Quick trigger" switch).
    pub rapid_trigger: bool,
    /// First key (the one you clicked first), (row, col).
    pub key1: (u8, u8),
    /// Second key, (row, col).
    pub key2: (u8, u8),
    /// Layer byte. The web app always writes 0.
    pub layer: u8,
}

impl Default for KeyPair {
    fn default() -> Self {
        Self {
            mode: PairMode::None,
            travel_mm: 0.0,
            follow_global: false,
            rapid_trigger: false,
            key1: (0, 0),
            key2: (0, 0),
            layer: 0,
        }
    }
}

fn check_pair_slot(slot: u8) -> Result<()> {
    ensure!(slot < PAIR_SLOTS, "key-pair slot {slot} out of range (0..{PAIR_SLOTS})");
    Ok(())
}

/// Read slot `slot` (0..=19). Request `02 96 20 00 00 01 <slot> 00 <slot>`.
/// Reply: mode @7, id @8, travel u16 BE @9, follow_global @11, rt @12,
/// key1 row/col @13/@14, key2 row/col @15/@16, layer @17.
pub fn get_key_pair(kb: &mut Keyboard, slot: u8) -> Result<KeyPair> {
    check_pair_slot(slot)?;
    let r = proto::custom(kb, true, SUB_RS, &[0, 0, FIELD_GET, slot, 0, slot])?;
    let mode = PairMode::from_u8(r[7]).ok_or_else(|| anyhow::anyhow!("unknown key-pair mode {}", r[7]))?;
    Ok(KeyPair {
        mode,
        travel_mm: proto::raw_to_mm(be16(&r, 9)),
        follow_global: r[11] != 0,
        rapid_trigger: r[12] != 0,
        key1: (r[13], r[14]),
        key2: (r[15], r[16]),
        layer: r[17],
    })
}

/// Read all 20 slots (the web app does this on every load).
pub fn get_key_pairs(kb: &mut Keyboard) -> Result<Vec<KeyPair>> {
    (0..PAIR_SLOTS).map(|s| get_key_pair(kb, s)).collect()
}

/// Write slot `slot`. Request `03 96 20 00 00 03 <slot> <mode> <slot>
/// <travel u16 BE> <follow_global> <rt> <r1> <c1> <r2> <c2> <layer>`.
pub fn set_key_pair(kb: &mut Keyboard, slot: u8, p: &KeyPair) -> Result<()> {
    check_pair_slot(slot)?;
    if p.mode != PairMode::None {
        ensure!(p.mode != PairMode::Oks, "OKS is not offered by the web app for this keyboard");
        ensure!(
            (PAIR_TRAVEL_MIN_MM..=PAIR_TRAVEL_MAX_MM).contains(&p.travel_mm),
            "pair travel must be {PAIR_TRAVEL_MIN_MM}..={PAIR_TRAVEL_MAX_MM} mm"
        );
        for (r, c) in [p.key1, p.key2] {
            check_pos(0, r, c)?;
        }
        ensure!(p.key1 != p.key2, "the two keys of a pair must be different");
        ensure!(p.layer == 0, "the web app only stores key pairs on layer 0");
    }
    let t = proto::mm_to_raw(p.travel_mm).to_be_bytes();
    let rest = [
        0,
        0,
        FIELD_SET,
        slot,
        p.mode as u8,
        slot, // id: DuckBread.setRappySnappy passes the slot index as id
        t[0],
        t[1],
        p.follow_global as u8,
        p.rapid_trigger as u8,
        p.key1.0,
        p.key1.1,
        p.key2.0,
        p.key2.1,
        p.layer,
    ];
    proto::custom(kb, false, SUB_RS, &rest)?;
    Ok(())
}

/// Add a pair in the lowest free slot (what the web app does) and return it.
/// Checks the 20-advanced-key total first.
pub fn add_key_pair(kb: &mut Keyboard, p: &KeyPair) -> Result<u8> {
    ensure!(p.mode != PairMode::None, "pick a mode for the new pair");
    let pairs = get_key_pairs(kb)?;
    let keymap = read_keymap(kb)?;
    let mut u = usage_from_keymap(&keymap);
    u.pair_slots = (0..PAIR_SLOTS).filter(|&s| pairs[s as usize].mode != PairMode::None).collect();
    ensure!(u.total() < MAX_ADVANCED_KEYS, "already {} advanced keys; the limit is {MAX_ADVANCED_KEYS}", u.total());
    let slot = (0..PAIR_SLOTS)
        .find(|&s| pairs[s as usize].mode == PairMode::None)
        .ok_or_else(|| anyhow::anyhow!("all {PAIR_SLOTS} RS/SOCD slots are in use"))?;
    set_key_pair(kb, slot, p)?;
    Ok(slot)
}

/// Delete a pair: the web app writes mode 0 and leaves every other field 0.
pub fn clear_key_pair(kb: &mut Keyboard, slot: u8) -> Result<()> {
    set_key_pair(kb, slot, &KeyPair::default())
}

// ---------------------------------------------------------------------------
// Keyboard feature switches (vendor sub 0x11)
// ---------------------------------------------------------------------------

/// The switches the web app shows under Performance > Performance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyboardFeatures {
    /// `rgbArea`. Read by the lighting page (key lighting controls are greyed
    /// out when it is 1). The web app never changes it; it writes the value
    /// it read back unchanged.
    pub rgb_area: u8,
    /// Swap WASD with the arrow keys.
    pub wasd_swap: bool,
    /// Mac mode: the base layer becomes "Mac Base" (layer 2).
    pub mac_mode: bool,
    /// Windows key disabled.
    pub win_lock: bool,
    /// `nKroSwitch`: true = all keys at once (NKRO). The web app shows this
    /// inverted as "Switch to 6-key rollover".
    pub nkro: bool,
}

/// Read the switches. Request `02 96 11`; reply rgbArea @3, wasd @4, mac @5,
/// winLock @6, nkro @7.
pub fn get_features(kb: &mut Keyboard) -> Result<KeyboardFeatures> {
    let r = proto::custom(kb, true, SUB_FEATURE, &[])?;
    Ok(KeyboardFeatures {
        rgb_area: r[3],
        wasd_swap: r[4] != 0,
        mac_mode: r[5] != 0,
        win_lock: r[6] != 0,
        nkro: r[7] != 0,
    })
}

/// Write all five fields at once, like the web app. Read first with
/// [`get_features`] and change only what you need so `rgb_area` is kept.
pub fn set_features(kb: &mut Keyboard, f: &KeyboardFeatures) -> Result<()> {
    proto::custom(
        kb,
        false,
        SUB_FEATURE,
        &[f.rgb_area, f.wasd_swap as u8, f.mac_mode as u8, f.win_lock as u8, f.nkro as u8],
    )?;
    Ok(())
}

pub use crate::features::keymap::{ActiveLayer, get_active_layer};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dks_round_trip() {
        use DksEvent::*;
        let cases = [
            ([Tap, None, None, None], 0b0000000001),
            ([HoldUntil(2), None, None, None], 0b0000000011),
            ([HoldUntil(3), None, None, None], 0b0000011111),
            ([HoldUntil(4), None, None, None], 0b0011111111),
            ([None, HoldUntil(3), None, None], 0b0000011000),
            ([None, HoldUntil(4), None, None], 0b0011111000),
            ([None, None, HoldUntil(4), None], 0b0011000000),
            ([HoldUntil(2), Tap, Tap, Tap], 0b1001001011),
        ];
        for (ev, bits) in cases {
            let b = DksBinding::from_events(4, ev).unwrap();
            assert_eq!(b.status, bits, "{ev:?}");
            assert_eq!(b.events(), ev, "{bits:b}");
        }
        assert!(DksBinding::from_events(4, [HoldUntil(3), Tap, None, None]).is_err());
    }

    #[test]
    fn keycodes() {
        assert_eq!(dks_keycode(0), 0x7E05);
        assert_eq!(classify_keycode(0x7E18), Some(AdvancedRef::Dks(19)));
        assert_eq!(classify_keycode(0x7E19), None);
        assert_eq!(classify_keycode(0x5713), Some(AdvancedRef::Mt(19)));
        assert_eq!(classify_keycode(0x5714), Some(AdvancedRef::Tgl(20)));
    }
}
