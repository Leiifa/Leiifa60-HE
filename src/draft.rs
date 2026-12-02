//! Drafts, undo/redo and "Apply changes" for the new window (no UI code).
//!
//! * **Stored** = what the keyboard said last.
//! * **Draft** = stored plus your edits. Edits only change the draft.
//! * **Changes** = the difference, per area. Nothing is sent until Apply.
//!
//! [`apply`] runs on the keyboard thread. For each area with changes it:
//! 1. checks the firmware gate (verified firmware, or "allow writes anyway");
//! 2. reads the area again (read before write);
//! 3. stops that area if the keyboard no longer matches "stored";
//! 4. merges the edits into what was just read (read-modify-write), so empty
//!    matrix slots and slot (2,12)'s web-app defaults are written back as they were;
//! 5. writes, reads back, compares, and reports what the keyboard stored.
//!
//! Every packet goes through the library functions the CLI uses; this file
//! never builds a raw packet.
//!
//! Switch types are an area too: they're written per key inside one config
//! session (never the "set all 70" command, which would touch the empty
//! slots), before actuation and rapid trigger, because they decide how far
//! those can go.

use crate::device::Keyboard;
use crate::features::advanced::{
    self, AdvancedRef, AdvancedUsage, DKS_SLOTS, DKS_STATUS_MASK, Dks, HoldTap, KeyPair, KeyboardFeatures, MAX_ADVANCED_KEYS, MT_HOLD_MS_MAX,
    MT_HOLD_MS_MIN, MT_LAST, PAIR_SLOTS, PAIR_TRAVEL_MAX_MM, PAIR_TRAVEL_MIN_MM, PairMode, TGL_FIRST, TGL_LAST, TGL_TIMER_MS, TapDance, Toggle,
};
use crate::features::firmware::Capabilities;
use crate::features::keymap::{self, EMPTY_POSITIONS, KC_TRANSPARENT, Keymap, LAYERS, Layer, MacroAction, Macros};
use crate::features::lighting::{self, CustomColors, LightInfo, Rgb};
use crate::features::performance::{self as perf, CompetitiveMode, FalseTouchPrevention, TravelLimits};
use crate::proto::{self, COLS, Deadzone, KEYS, Rt};
use crate::switches;
use anyhow::{Result, bail, ensure};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

/// Up to this many changed keys are written one by one; more use the
/// full 70-key buffered write (both paths are write-tested on HE 1.01).
pub const SINGLE_WRITE_MAX: usize = 4;

/// Up to this many changed keymap bindings use per-key VIA 0x05 packets;
/// larger edits (such as layout presets) use the 20-packet bulk keymap write.
pub const KEYMAP_SINGLE_WRITE_MAX: usize = 10;

/// Everything editable in Leiifa60 HE: performance, switches, lighting,
/// keymap, macros, advanced keys (DKS, MT, TGL, RS/SOCD) and feature switches.
#[derive(Clone, Debug, PartialEq)]
pub struct Perf {
    /// Actuation point per matrix position (70), mm.
    pub actuation: Vec<f32>,
    /// Rapid trigger per matrix position (70).
    pub rt: Vec<Rt>,
    /// Whole-keyboard deadzone.
    pub deadzone: Deadzone,
    pub competitive: bool,
    pub false_touch: bool,
    /// Switch type per matrix position (70), see [`switches::TYPES`].
    pub switch_types: Vec<u8>,
    /// Backlight effect, speed, main colour and brightness (channel 0x41).
    pub light: LightInfo,
    /// Per-key colours for the Custom effect (5 x 14 matrix, channels 0x45/0x42).
    pub custom_colors: CustomColors,
    /// Full 4-layer x 70-position keymap (VIA 0x12 / 0x05 / 0x13).
    pub keymap: Keymap,
    /// Macro slots and buffer metadata (VIA 0x0C..0x0F).
    pub macros: Macros,
    /// Active DKS slots referenced by `keymap`, keyed by slot 0..=19.
    pub dks: BTreeMap<u8, Dks>,
    /// Active tap-dance slots referenced by `keymap` (0..=19 MT, 20..=39 TGL).
    pub tap_dance: BTreeMap<u8, TapDance>,
    /// All 20 Rappy Snappy / SOCD key-pair slots (vendor sub 0x20).
    pub key_pairs: Vec<KeyPair>,
    /// Keyboard feature switches (WASD swap, Mac mode, Win lock, NKRO; rgb_area preserved).
    pub features: KeyboardFeatures,
}

/// Read everything in [`Perf`] (pure reads, the ones the web app sends on load).
pub fn read_perf(kb: &mut Keyboard) -> Result<Perf> {
    let actuation = proto::get_actuation_all(kb)?;
    let rt = proto::get_rt_all(kb)?;
    let deadzone = proto::get_deadzone(kb)?;
    let competitive = perf::get_competitive_mode(kb)?.on;
    let false_touch = perf::get_false_touch_prevention(kb)?.on;
    let switch_types = proto::get_switch_types(kb)?;
    let light = lighting::get_light_info(kb)?;
    let custom_colors = lighting::get_custom_colors(kb)?;
    let keymap = keymap::get_keymap(kb)?;
    let macros = keymap::get_macros(kb)?;
    let mut dks = BTreeMap::new();
    for slot in referenced_dks_slots(&keymap) {
        dks.insert(slot, advanced::get_dks(kb, slot)?);
    }
    let mut tap_dance = BTreeMap::new();
    for slot in referenced_td_slots(&keymap) {
        tap_dance.insert(slot, advanced::get_tap_dance(kb, slot)?);
    }
    let key_pairs = advanced::get_key_pairs(kb)?;
    let features = advanced::get_features(kb)?;
    Ok(Perf {
        actuation,
        rt,
        deadzone,
        competitive,
        false_touch,
        switch_types,
        light,
        custom_colors,
        keymap,
        macros,
        dks,
        tap_dance,
        key_pairs,
        features,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Area {
    SwitchType,
    Actuation,
    RapidTrigger,
    Deadzone,
    Competitive,
    FalseTouch,
    Lighting,
    CustomColors,
    Keymap,
    Macros,
    Dks,
    TapDance,
    KeyPairs,
    Features,
}

impl Area {
    pub const ALL: [Area; 14] = [
        Area::SwitchType,
        Area::Actuation,
        Area::RapidTrigger,
        Area::Deadzone,
        Area::Competitive,
        Area::FalseTouch,
        Area::Lighting,
        Area::CustomColors,
        Area::Keymap,
        Area::Macros,
        Area::Dks,
        Area::TapDance,
        Area::KeyPairs,
        Area::Features,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Area::SwitchType => "Switch type",
            Area::Actuation => "Actuation point",
            Area::RapidTrigger => "Rapid trigger",
            Area::Deadzone => "Deadzone",
            Area::Competitive => "Competitive mode",
            Area::FalseTouch => "False-touch prevention",
            Area::Lighting => "Backlight effect",
            Area::CustomColors => "Per-key colours",
            Area::Keymap => "Keymap",
            Area::Macros => "Macros",
            Area::Dks => "Dynamic Keystroke (DKS)",
            Area::TapDance => "Mod Tap / Toggle Key",
            Area::KeyPairs => "Rappy Snappy / SOCD",
            Area::Features => "Keyboard switches",
        }
    }

    /// Write-tested on real hardware (`firmware::WRITE_VERIFIED_1_01`).
    /// The others show "NOT YET VERIFIED" and ask before their first Apply.
    pub fn write_verified(self) -> bool {
        matches!(self, Area::SwitchType | Area::Actuation | Area::RapidTrigger | Area::Deadzone | Area::Lighting)
    }

    fn allowed(self, caps: &Capabilities) -> bool {
        match self {
            Area::SwitchType => caps.switch_type,
            Area::Actuation | Area::RapidTrigger | Area::Deadzone => caps.travel,
            Area::Competitive | Area::FalseTouch => caps.mode_switches,
            Area::Lighting => caps.lighting,
            Area::CustomColors => caps.custom_colors,
            Area::Keymap => caps.keymap,
            Area::Macros => caps.macros,
            Area::Dks => caps.dks,
            Area::TapDance => caps.tap_dance,
            Area::KeyPairs => caps.key_pairs,
            Area::Features => caps.features,
        }
    }

    fn same(self, a: &Perf, b: &Perf) -> bool {
        match self {
            Area::SwitchType => a.switch_types == b.switch_types,
            Area::Actuation => same_mm_all(&a.actuation, &b.actuation),
            Area::RapidTrigger => a.rt.len() == b.rt.len() && a.rt.iter().zip(&b.rt).all(|(x, y)| same_rt(x, y)),
            Area::Deadzone => same_mm(a.deadzone.top, b.deadzone.top) && same_mm(a.deadzone.bottom, b.deadzone.bottom),
            Area::Competitive => a.competitive == b.competitive,
            Area::FalseTouch => a.false_touch == b.false_touch,
            Area::Lighting => same_light(&a.light, &b.light),
            Area::CustomColors => a.custom_colors == b.custom_colors,
            Area::Keymap => a.keymap == b.keymap,
            Area::Macros => a.macros.macros == b.macros.macros,
            Area::Dks => dks_diff(a, b).is_empty(),
            Area::TapDance => td_diff(a, b).is_empty(),
            Area::KeyPairs => {
                a.key_pairs.len() == b.key_pairs.len() && a.key_pairs.iter().zip(&b.key_pairs).all(|(x, y)| same_key_pair(x, y))
            }
            Area::Features => same_features(&a.features, &b.features),
        }
    }

    /// Copy this area from `src` into `dst`.
    fn copy(self, dst: &mut Perf, src: &Perf) {
        match self {
            Area::SwitchType => dst.switch_types = src.switch_types.clone(),
            Area::Actuation => dst.actuation = src.actuation.clone(),
            Area::RapidTrigger => dst.rt = src.rt.clone(),
            Area::Deadzone => dst.deadzone = src.deadzone,
            Area::Competitive => dst.competitive = src.competitive,
            Area::FalseTouch => dst.false_touch = src.false_touch,
            Area::Lighting => dst.light = src.light,
            Area::CustomColors => dst.custom_colors = src.custom_colors.clone(),
            Area::Keymap => dst.keymap = src.keymap.clone(),
            Area::Macros => dst.macros = src.macros.clone(),
            Area::Dks => dst.dks = src.dks.clone(),
            Area::TapDance => dst.tap_dance = src.tap_dance.clone(),
            Area::KeyPairs => dst.key_pairs = src.key_pairs.clone(),
            Area::Features => dst.features = src.features,
        }
    }
}

pub fn same_mm(a: f32, b: f32) -> bool {
    proto::mm_to_raw(a) == proto::mm_to_raw(b)
}
fn same_mm_all(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same_mm(*x, *y))
}
pub fn same_rt(a: &Rt, b: &Rt) -> bool {
    a.on == b.on && same_mm(a.press, b.press) && same_mm(a.release, b.release)
}

pub fn same_key_pair(a: &KeyPair, b: &KeyPair) -> bool {
    if a.mode == PairMode::None && b.mode == PairMode::None {
        return true;
    }
    a.mode == b.mode
        && same_mm(a.travel_mm, b.travel_mm)
        && a.follow_global == b.follow_global
        && a.rapid_trigger == b.rapid_trigger
        && a.key1 == b.key1
        && a.key2 == b.key2
        && a.layer == b.layer
}

pub fn same_features(a: &KeyboardFeatures, b: &KeyboardFeatures) -> bool {
    a.wasd_swap == b.wasd_swap && a.mac_mode == b.mac_mode && a.win_lock == b.win_lock && a.nkro == b.nkro
}

pub fn flat_keymap(km: &Keymap) -> Vec<u16> {
    km.layers.iter().flatten().copied().collect()
}

fn iter_advanced_bindings(km: &Keymap) -> impl Iterator<Item = advanced::AdvancedBinding> + '_ {
    km.layers.iter().enumerate().flat_map(|(l, layer)| {
        layer.iter().enumerate().filter_map(move |(i, &code)| {
            advanced::classify_keycode(code).map(|target| advanced::AdvancedBinding {
                layer: l as u8,
                row: (i / COLS) as u8,
                col: (i % COLS) as u8,
                target,
            })
        })
    })
}

pub fn referenced_dks_slots(km: &Keymap) -> BTreeSet<u8> {
    iter_advanced_bindings(km)
        .filter_map(|b| match b.target {
            AdvancedRef::Dks(s) => Some(s),
            _ => None,
        })
        .collect()
}

pub fn referenced_td_slots(km: &Keymap) -> BTreeSet<u8> {
    iter_advanced_bindings(km)
        .filter_map(|b| match b.target {
            AdvancedRef::Mt(s) | AdvancedRef::Tgl(s) => Some(s),
            _ => None,
        })
        .collect()
}

fn dks_diff(stored: &Perf, draft: &Perf) -> Vec<(u8, Dks)> {
    let refs = referenced_dks_slots(&draft.keymap);
    draft
        .dks
        .iter()
        .filter(|(s, d)| refs.contains(s) && stored.dks.get(s) != Some(*d))
        .map(|(&s, &d)| (s, d))
        .collect()
}

fn td_diff(stored: &Perf, draft: &Perf) -> Vec<(u8, TapDance)> {
    let refs = referenced_td_slots(&draft.keymap);
    draft
        .tap_dance
        .iter()
        .filter(|(s, td)| refs.contains(s) && stored.tap_dance.get(s) != Some(*td))
        .map(|(&s, &td)| (s, td))
        .collect()
}

fn changed_keymap_entries(a: &Perf, b: &Perf) -> Vec<(u8, usize, u16)> {
    let mut out = Vec::new();
    for l in 0..a.keymap.layers.len().min(b.keymap.layers.len()) {
        for i in 0..a.keymap.layers[l].len().min(b.keymap.layers[l].len()) {
            if a.keymap.layers[l][i] != b.keymap.layers[l][i] {
                out.push((l as u8, i, b.keymap.layers[l][i]));
            }
        }
    }
    out
}

fn changed_pair_slots(a: &Perf, b: &Perf) -> Vec<(u8, KeyPair)> {
    (0..a.key_pairs.len().min(b.key_pairs.len()))
        .filter(|&s| !same_key_pair(&a.key_pairs[s], &b.key_pairs[s]))
        .map(|s| (s as u8, b.key_pairs[s]))
        .collect()
}

/// Prune any DKS or TapDance entries that are no longer referenced by `p.keymap`.
pub fn prune_unreferenced_slots(p: &mut Perf) {
    let dks_refs = referenced_dks_slots(&p.keymap);
    p.dks.retain(|s, _| dks_refs.contains(s));
    let td_refs = referenced_td_slots(&p.keymap);
    p.tap_dance.retain(|s, _| td_refs.contains(s));
}

/// True when `draft` equals `stored` or would read back identically to `stored`
/// after stock HE 1.01's HSV + `CIE1931_CURVE` conversion (e.g. `#ffffff` over
/// `#272727` at brightness 117).
pub fn same_light(stored: &LightInfo, draft: &LightInfo) -> bool {
    stored == draft || draft.expected_readback(Some(stored)) == *stored
}

/// Key name for messages ("Esc", or "row 2, col 12" for an empty slot).
pub fn key_name(i: usize) -> String {
    let (r, c) = ((i / COLS) as u8, (i % COLS) as u8);
    keymap::physical_key(r, c).map_or(format!("row {r}, col {c}"), |k| k.label.to_string())
}

fn key_list(keys: &[usize]) -> String {
    const SHOW: usize = 6;
    let mut names: Vec<String> = keys.iter().take(SHOW).map(|&i| key_name(i)).collect();
    if keys.len() > SHOW {
        names.push(format!("+{} more", keys.len() - SHOW));
    }
    names.join(", ")
}

fn on_off(b: bool) -> &'static str {
    if b { "on" } else { "off" }
}

/// "type 5, 4.0 mm"
fn type_text(t: u8) -> String {
    match switches::get(t) {
        Some(s) => format!("type {t}, {:.1} mm", s.travel_max),
        None => format!("type {t}"),
    }
}

fn rt_text(r: &Rt) -> String {
    if !r.on {
        "off".into()
    } else if same_mm(r.press, r.release) {
        format!("on, {:.2} mm", r.press)
    } else {
        format!("on, press {:.2} / release {:.2} mm", r.press, r.release)
    }
}

/// One line of the change list.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub area: Area,
    /// Plain-English description, e.g. "Actuation point: A, S → 1.20 mm (was 1.60)".
    pub text: String,
    /// Matrix positions this change touches (empty for whole-keyboard settings).
    pub keys: Vec<usize>,
}

fn custom_at(cc: &CustomColors, i: usize) -> Option<Rgb> {
    cc.rows.get(i / COLS).and_then(|r| r.get(i % COLS)).copied()
}

/// Matrix positions whose value differs between `a` and `b` in this area.
fn changed_keys(area: Area, a: &Perf, b: &Perf) -> Vec<usize> {
    match area {
        Area::SwitchType => (0..a.switch_types.len().min(b.switch_types.len()))
            .filter(|&i| a.switch_types[i] != b.switch_types[i])
            .collect(),
        Area::Actuation => (0..a.actuation.len().min(b.actuation.len()))
            .filter(|&i| !same_mm(a.actuation[i], b.actuation[i]))
            .collect(),
        Area::RapidTrigger => (0..a.rt.len().min(b.rt.len())).filter(|&i| !same_rt(&a.rt[i], &b.rt[i])).collect(),
        Area::CustomColors => (0..KEYS)
            .filter(|&i| match (custom_at(&a.custom_colors, i), custom_at(&b.custom_colors, i)) {
                (Some(x), Some(y)) => x != y,
                _ => false,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The change list from `stored` to `draft`, grouped so keys that got the
/// same new value share one line.
pub fn changes(stored: &Perf, draft: &Perf) -> Vec<Change> {
    let mut out = Vec::new();
    // switch type: group by (old, new)
    let mut groups: Vec<((u8, u8), Vec<usize>)> = Vec::new();
    for i in changed_keys(Area::SwitchType, stored, draft) {
        let k = (stored.switch_types[i], draft.switch_types[i]);
        match groups.iter_mut().find(|(g, _)| *g == k) {
            Some((_, v)) => v.push(i),
            None => groups.push((k, vec![i])),
        }
    }
    for ((old, new), keys) in groups {
        out.push(Change {
            area: Area::SwitchType,
            text: format!("Switch: {} → {}, {} (was {})", key_list(&keys), switches::plain_name(new), type_text(new), type_text(old)),
            keys,
        });
    }
    // actuation: group by (old, new)
    let mut groups: Vec<((u16, u16), Vec<usize>)> = Vec::new();
    for i in changed_keys(Area::Actuation, stored, draft) {
        let k = (proto::mm_to_raw(stored.actuation[i]), proto::mm_to_raw(draft.actuation[i]));
        match groups.iter_mut().find(|(g, _)| *g == k) {
            Some((_, v)) => v.push(i),
            None => groups.push((k, vec![i])),
        }
    }
    for ((old, new), keys) in groups {
        out.push(Change {
            area: Area::Actuation,
            text: format!(
                "Actuation point: {} → {:.2} mm (was {:.2})",
                key_list(&keys),
                proto::raw_to_mm(new),
                proto::raw_to_mm(old)
            ),
            keys,
        });
    }
    // rapid trigger: group by new value text
    let mut groups: Vec<(String, String, Vec<usize>)> = Vec::new();
    for i in changed_keys(Area::RapidTrigger, stored, draft) {
        let (old, new) = (rt_text(&stored.rt[i]), rt_text(&draft.rt[i]));
        match groups.iter_mut().find(|(o, n, _)| *o == old && *n == new) {
            Some((_, _, v)) => v.push(i),
            None => groups.push((old, new, vec![i])),
        }
    }
    for (old, new, keys) in groups {
        out.push(Change { area: Area::RapidTrigger, text: format!("Rapid trigger: {} → {new} (was {old})", key_list(&keys)), keys });
    }
    if !Area::Deadzone.same(stored, draft) {
        let (o, n) = (stored.deadzone, draft.deadzone);
        out.push(Change {
            area: Area::Deadzone,
            text: format!("Deadzone: top {:.2} / bottom {:.2} mm (was {:.2} / {:.2})", n.top, n.bottom, o.top, o.bottom),
            keys: Vec::new(),
        });
    }
    if stored.competitive != draft.competitive {
        out.push(Change { area: Area::Competitive, text: format!("Competitive mode: {}", on_off(draft.competitive)), keys: Vec::new() });
    }
    if stored.false_touch != draft.false_touch {
        out.push(Change {
            area: Area::FalseTouch,
            text: format!("False-touch prevention: {}", on_off(draft.false_touch)),
            keys: Vec::new(),
        });
    }
    if !same_light(&stored.light, &draft.light) {
        let (o, n) = (&stored.light, &draft.light);
        let exp = n.expected_readback(Some(o));
        let mut parts = Vec::new();
        if o.effect != n.effect {
            parts.push(format!("effect → {} (was {})", n.effect.plain_name(), o.effect.plain_name()));
        }
        if o.brightness != exp.brightness {
            let (op, np) = (lighting::brightness_percent(o.brightness), lighting::brightness_percent(exp.brightness));
            if op == np {
                parts.push(format!("brightness → {np} % (raw {}, was {})", exp.brightness, o.brightness));
            } else {
                parts.push(format!("brightness → {np} % (was {op} %)"));
            }
        }
        if o.speed != exp.speed {
            let (op, np) = (lighting::speed_percent(o.speed), lighting::speed_percent(exp.speed));
            if op == np {
                parts.push(format!("speed → {np} % (raw {}, was {})", exp.speed, o.speed));
            } else {
                parts.push(format!("speed → {np} % (was {op} %)"));
            }
        }
        let color_changed = o.color != n.color
            && n.effect != lighting::Effect::Off
            && LightInfo { brightness: o.brightness, ..*n }.expected_readback(Some(o)).color != o.color;
        if color_changed {
            parts.push(format!("colour → {} (was {})", n.color.full_value(), o.color.full_value()));
        }
        out.push(Change {
            area: Area::Lighting,
            text: format!("Backlight: {}", parts.join(", ")),
            keys: Vec::new(),
        });
    }
    // per-key colours: group by new colour (remembering old colour if uniform, else "mixed")
    let mut color_groups: Vec<(Rgb, Option<Rgb>, Vec<usize>)> = Vec::new();
    for i in changed_keys(Area::CustomColors, stored, draft) {
        let old = custom_at(&stored.custom_colors, i).unwrap_or(Rgb::BLACK);
        let new = custom_at(&draft.custom_colors, i).unwrap_or(Rgb::BLACK);
        match color_groups.iter_mut().find(|(g, _, _)| *g == new) {
            Some((_, prev_old, keys)) => {
                if *prev_old != Some(old) {
                    *prev_old = None;
                }
                keys.push(i);
            }
            None => color_groups.push((new, Some(old), vec![i])),
        }
    }
    for (new, old, keys) in color_groups {
        let was = match old {
            Some(c) => c.to_string(),
            None => "mixed".to_string(),
        };
        out.push(Change {
            area: Area::CustomColors,
            text: format!("Per-key colour: {} → {new} (was {was})", key_list(&keys)),
            keys,
        });
    }
    // keymap: group per layer when many keys change, or list individual key bindings
    for layer in Layer::ALL {
        let l = layer as usize;
        let mut diffs: Vec<(usize, u16, u16)> = Vec::new();
        if l < stored.keymap.layers.len() && l < draft.keymap.layers.len() {
            for i in 0..stored.keymap.layers[l].len().min(draft.keymap.layers[l].len()) {
                let old = stored.keymap.layers[l][i];
                let new = draft.keymap.layers[l][i];
                if old != new {
                    diffs.push((i, old, new));
                }
            }
        }
        if diffs.is_empty() {
            continue;
        }
        if diffs.len() <= 4 {
            for (i, old, new) in diffs {
                out.push(Change {
                    area: Area::Keymap,
                    text: format!(
                        "Keymap ({}): {} → {} (was {})",
                        layer.name(),
                        key_name(i),
                        keymap::describe(new),
                        keymap::describe(old)
                    ),
                    keys: vec![i],
                });
            }
        } else {
            let keys: Vec<usize> = diffs.iter().map(|(i, _, _)| *i).collect();
            out.push(Change {
                area: Area::Keymap,
                text: format!("Keymap ({}): {} keys changed ({})", layer.name(), diffs.len(), key_list(&keys)),
                keys,
            });
        }
    }
    // macros: report changed slots
    if !Area::Macros.same(stored, draft) {
        let n = stored.macros.macros.len().max(draft.macros.macros.len());
        let mut changed_slots = Vec::new();
        for s in 0..n {
            let a = stored.macros.macros.get(s).map(Vec::as_slice).unwrap_or(&[]);
            let b = draft.macros.macros.get(s).map(Vec::as_slice).unwrap_or(&[]);
            if a != b {
                changed_slots.push(format!("M{} ({} actions)", s + 1, b.len()));
            }
        }
        out.push(Change {
            area: Area::Macros,
            text: format!("Macros: {}", changed_slots.join(", ")),
            keys: Vec::new(),
        });
    }
    // DKS & Tap-dance (MT & TGL) slots (scan draft keymap once)
    let dks_diffs = dks_diff(stored, draft);
    let td_diffs = td_diff(stored, draft);
    let adv_bindings: Vec<advanced::AdvancedBinding> = if dks_diffs.is_empty() && td_diffs.is_empty() {
        Vec::new()
    } else {
        iter_advanced_bindings(&draft.keymap).collect()
    };
    for (slot, dks) in dks_diffs {
        let active_n = dks.bindings.iter().filter(|b| b.keycode != 0).count();
        let keys: Vec<usize> = adv_bindings
            .iter()
            .filter(|b| b.target == AdvancedRef::Dks(slot))
            .map(|b| proto::key_index(b.row as usize, b.col as usize))
            .collect();
        let where_str = if keys.is_empty() { format!("slot {slot}") } else { key_list(&keys) };
        out.push(Change {
            area: Area::Dks,
            text: format!("DKS ({where_str}): {active_n} {}", if active_n == 1 { "binding" } else { "bindings" }),
            keys,
        });
    }
    for (slot, td) in td_diffs {
        let is_mt = slot <= MT_LAST;
        let keys: Vec<usize> = adv_bindings
            .iter()
            .filter(|b| match b.target {
                AdvancedRef::Mt(s) | AdvancedRef::Tgl(s) => s == slot,
                _ => false,
            })
            .map(|b| proto::key_index(b.row as usize, b.col as usize))
            .collect();
        let where_str = if keys.is_empty() { format!("slot {slot}") } else { key_list(&keys) };
        let text = if is_mt {
            format!(
                "Mod Tap ({where_str}): tap {}, hold {} ({} ms)",
                keymap::describe(td.tap),
                keymap::describe(td.hold),
                td.timer_ms
            )
        } else {
            format!("Toggle Key ({where_str}): {}", keymap::describe(td.tap))
        };
        out.push(Change { area: Area::TapDance, text, keys });
    }
    // Key pairs (Rappy Snappy / SOCD)
    for (slot, pair) in changed_pair_slots(stored, draft) {
        let old = stored.key_pairs.get(slot as usize).copied().unwrap_or_default();
        if pair.mode == PairMode::None {
            let k1 = proto::key_index(old.key1.0 as usize, old.key1.1 as usize);
            let k2 = proto::key_index(old.key2.0 as usize, old.key2.1 as usize);
            out.push(Change {
                area: Area::KeyPairs,
                text: format!("{}: removed {} + {}", pair_mode_name(old.mode), key_name(k1), key_name(k2)),
                keys: vec![k1, k2],
            });
        } else {
            let k1 = proto::key_index(pair.key1.0 as usize, pair.key1.1 as usize);
            let k2 = proto::key_index(pair.key2.0 as usize, pair.key2.1 as usize);
            out.push(Change {
                area: Area::KeyPairs,
                text: format!(
                    "{}: {} + {} ({:.2} mm, RT {})",
                    pair_mode_name(pair.mode),
                    key_name(k1),
                    key_name(k2),
                    pair.travel_mm,
                    on_off(pair.rapid_trigger)
                ),
                keys: vec![k1, k2],
            });
        }
    }
    // Keyboard feature switches
    if !same_features(&stored.features, &draft.features) {
        let (o, n) = (stored.features, draft.features);
        let mut parts = Vec::new();
        if o.nkro != n.nkro {
            parts.push(format!("NKRO {}", on_off(n.nkro)));
        }
        if o.win_lock != n.win_lock {
            parts.push(format!("Win lock {}", on_off(n.win_lock)));
        }
        if o.mac_mode != n.mac_mode {
            parts.push(format!("Mac mode {}", on_off(n.mac_mode)));
        }
        if o.wasd_swap != n.wasd_swap {
            parts.push(format!("WASD swap {}", on_off(n.wasd_swap)));
        }
        out.push(Change {
            area: Area::Features,
            text: format!("Keyboard switches: {}", parts.join(", ")),
            keys: Vec::new(),
        });
    }
    out
}

pub fn pair_mode_name(m: PairMode) -> &'static str {
    match m {
        PairMode::None => "None",
        PairMode::RappySnappy => "Rappy Snappy",
        PairMode::SocdLastInput => "SOCD (Last input)",
        PairMode::SocdKey1Wins => "SOCD (Key 1 priority)",
        PairMode::SocdKey2Wins => "SOCD (Key 2 priority)",
        PairMode::SocdNeutral => "SOCD (Neutral)",
        PairMode::Oks => "OKS",
    }
}

// ---------------------------------------------------------------------------
// Drafts with undo / redo
// ---------------------------------------------------------------------------

/// Stored values, the draft on top, and the undo/redo history.
/// Selecting keys is not part of this, so it's never an undo step.
#[derive(Default)]
pub struct Drafts {
    stored: Option<Perf>,
    draft: Option<Perf>,
    undo: Vec<Perf>,
    redo: Vec<Perf>,
    /// A slider drag is going on: only its first edit makes an undo step.
    group: Option<bool>,
}

impl Drafts {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stored(&self) -> Option<&Perf> {
        self.stored.as_ref()
    }

    pub fn draft(&self) -> Option<&Perf> {
        self.draft.as_ref()
    }

    pub fn is_dirty(&self) -> bool {
        matches!((&self.stored, &self.draft), (Some(s), Some(d)) if Area::ALL.iter().any(|a| !a.same(s, d)))
    }

    pub fn dirty_areas(&self) -> Vec<Area> {
        match (&self.stored, &self.draft) {
            (Some(s), Some(d)) => Area::ALL.into_iter().filter(|a| !a.same(s, d)).collect(),
            _ => Vec::new(),
        }
    }

    /// Keys with an unsaved change (they get a dot on the keyboard).
    pub fn dirty_keys(&self) -> BTreeSet<usize> {
        match (&self.stored, &self.draft) {
            (Some(s), Some(d)) => {
                let mut out: BTreeSet<usize> = [Area::SwitchType, Area::Actuation, Area::RapidTrigger, Area::CustomColors]
                    .iter()
                    .flat_map(|&a| changed_keys(a, s, d))
                    .collect();
                for (_, i, _) in changed_keymap_entries(s, d) {
                    out.insert(i);
                }
                for (slot, pair) in changed_pair_slots(s, d) {
                    let old = s.key_pairs.get(slot as usize).copied().unwrap_or_default();
                    for p in [old, pair] {
                        if p.mode != PairMode::None {
                            out.insert(proto::key_index(p.key1.0 as usize, p.key1.1 as usize));
                            out.insert(proto::key_index(p.key2.0 as usize, p.key2.1 as usize));
                        }
                    }
                }
                out
            }
            _ => BTreeSet::new(),
        }
    }

    /// Keys with an unsaved keymap or advanced-key change on `layer`.
    pub fn dirty_keymap_keys(&self, layer: Layer) -> BTreeSet<usize> {
        let (Some(s), Some(d)) = (&self.stored, &self.draft) else { return BTreeSet::new() };
        let l = layer as usize;
        let mut out = BTreeSet::new();
        if l < s.keymap.layers.len() && l < d.keymap.layers.len() {
            for i in 0..s.keymap.layers[l].len().min(d.keymap.layers[l].len()) {
                if s.keymap.layers[l][i] != d.keymap.layers[l][i] {
                    out.insert(i);
                }
            }
        }
        let changed_dks: BTreeSet<u8> = dks_diff(s, d).into_iter().map(|(slot, _)| slot).collect();
        let changed_td: BTreeSet<u8> = td_diff(s, d).into_iter().map(|(slot, _)| slot).collect();
        for b in iter_advanced_bindings(&d.keymap) {
            if b.layer as usize == l {
                let hit = match b.target {
                    AdvancedRef::Dks(slot) => changed_dks.contains(&slot),
                    AdvancedRef::Mt(slot) | AdvancedRef::Tgl(slot) => changed_td.contains(&slot),
                };
                if hit {
                    out.insert(proto::key_index(b.row as usize, b.col as usize));
                }
            }
        }
        out
    }

    /// Keys with an unsaved advanced-key change on `layer` (includes RS/SOCD pairs on WinBase).
    pub fn dirty_advanced_keys(&self, layer: Layer) -> BTreeSet<usize> {
        let mut out = self.dirty_keymap_keys(layer);
        let (Some(s), Some(d)) = (&self.stored, &self.draft) else { return out };
        if layer == Layer::WinBase {
            for (slot, pair) in changed_pair_slots(s, d) {
                let old = s.key_pairs.get(slot as usize).copied().unwrap_or_default();
                for p in [old, pair] {
                    if p.mode != PairMode::None {
                        out.insert(proto::key_index(p.key1.0 as usize, p.key1.1 as usize));
                        out.insert(proto::key_index(p.key2.0 as usize, p.key2.1 as usize));
                    }
                }
            }
        }
        out
    }

    /// Which of the 4 layers have unsaved keymap or advanced-key changes.
    pub fn dirty_layers(&self) -> [bool; LAYERS] {
        let mut flags = [false; LAYERS];
        for layer in Layer::ALL {
            flags[layer as usize] = !self.dirty_advanced_keys(layer).is_empty();
        }
        flags
    }

    pub fn changes(&self) -> Vec<Change> {
        match (&self.stored, &self.draft) {
            (Some(s), Some(d)) => changes(s, d),
            _ => Vec::new(),
        }
    }

    /// New values read from the keyboard. Edits not applied yet stay on top:
    /// every value you changed keeps your value, everything else follows the keyboard.
    pub fn set_stored(&mut self, fresh: Perf) {
        let draft = match (&self.stored, &self.draft) {
            (Some(old), Some(d)) => rebase(old, d, &fresh),
            _ => fresh.clone(),
        };
        self.stored = Some(fresh);
        self.draft = Some(draft);
    }

    /// Change the draft. Makes one undo step (or joins the open drag group).
    /// Does nothing until the keyboard has been read.
    pub fn edit(&mut self, f: impl FnOnce(&mut Perf)) {
        const MAX_UNDO_STEPS: usize = 64;
        let Some(d) = self.draft.as_mut() else { return };
        if matches!(self.group, Some(true)) {
            f(d);
            self.redo.clear();
            return;
        }
        let before = d.clone();
        f(d);
        if *d == before {
            return;
        }
        if self.undo.len() >= MAX_UNDO_STEPS {
            self.undo.remove(0);
        }
        self.undo.push(before);
        if matches!(self.group, Some(false)) {
            self.group = Some(true);
        }
        self.redo.clear();
    }

    /// Start a drag: all edits until [`end_group`](Self::end_group) are one undo step.
    pub fn begin_group(&mut self) {
        self.group = Some(false);
    }

    pub fn end_group(&mut self) {
        self.group = None;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        self.group = None;
        match (self.undo.pop(), self.draft.take()) {
            (Some(prev), Some(cur)) => {
                self.redo.push(cur);
                self.draft = Some(prev);
                true
            }
            (prev, cur) => {
                if let Some(p) = prev {
                    self.undo.push(p);
                }
                self.draft = cur;
                false
            }
        }
    }

    pub fn redo(&mut self) -> bool {
        self.group = None;
        match (self.redo.pop(), self.draft.take()) {
            (Some(next), Some(cur)) => {
                self.undo.push(cur);
                self.draft = Some(next);
                true
            }
            (next, cur) => {
                if let Some(n) = next {
                    self.redo.push(n);
                }
                self.draft = cur;
                false
            }
        }
    }

    /// Drop every unsaved edit. Can be undone.
    pub fn revert(&mut self) {
        if let Some(s) = self.stored.clone() {
            self.edit(|d| *d = s);
        }
    }

    /// What Apply would send, from stored → draft.
    pub fn plan(&self) -> Option<Plan> {
        match (&self.stored, &self.draft) {
            (Some(s), Some(d)) if self.is_dirty() => Some(Plan::new(s, d)),
            _ => None,
        }
    }

    /// Take in the result of [`apply`]: stored becomes what the keyboard
    /// holds now. Areas that were written correctly lose their draft; areas
    /// that failed or were stopped keep your edits on top.
    pub fn applied(&mut self, report: &ApplyReport) {
        let Some(after) = report.after.clone() else { return };
        if let (Some(old), Some(d)) = (&self.stored, &self.draft) {
            let mut draft = rebase(old, d, &after);
            for r in &report.areas {
                if matches!(r.status, Status::Written) {
                    r.area.copy(&mut draft, &after);
                }
            }
            self.draft = Some(draft);
        } else {
            self.draft = Some(after.clone());
        }
        if let Some(d) = &mut self.draft {
            prune_unreferenced_slots(d);
        }
        self.stored = Some(after);
    }
}

/// `draft` was made on top of `old`; move its edits on top of `fresh`.
fn rebase(old: &Perf, draft: &Perf, fresh: &Perf) -> Perf {
    let mut out = fresh.clone();
    for i in changed_keys(Area::SwitchType, old, draft) {
        if i < out.switch_types.len() {
            out.switch_types[i] = draft.switch_types[i];
        }
    }
    for i in changed_keys(Area::Actuation, old, draft) {
        if i < out.actuation.len() {
            out.actuation[i] = draft.actuation[i];
        }
    }
    for i in changed_keys(Area::RapidTrigger, old, draft) {
        if i < out.rt.len() {
            out.rt[i] = draft.rt[i];
        }
    }
    for a in [Area::Deadzone, Area::Competitive, Area::FalseTouch] {
        if !a.same(old, draft) {
            a.copy(&mut out, draft);
        }
    }
    if old.light.effect != draft.light.effect {
        out.light.effect = draft.light.effect;
    }
    if old.light.brightness != draft.light.brightness {
        out.light.brightness = draft.light.brightness;
    }
    if old.light.speed != draft.light.speed {
        out.light.speed = draft.light.speed;
    }
    if old.light.color != draft.light.color {
        out.light.color = draft.light.color;
    }
    for i in changed_keys(Area::CustomColors, old, draft) {
        let (r, c) = (i / COLS, i % COLS);
        if let Some(cell) = out.custom_colors.rows.get_mut(r).and_then(|row| row.get_mut(c))
            && let Some(val) = custom_at(&draft.custom_colors, i)
        {
            *cell = val;
        }
    }
    for (l, i, code) in changed_keymap_entries(old, draft) {
        if let Some(cell) = out.keymap.layers.get_mut(l as usize).and_then(|layer| layer.get_mut(i)) {
            *cell = code;
        }
    }
    if !Area::Macros.same(old, draft) {
        let n = old.macros.macros.len().max(draft.macros.macros.len());
        if out.macros.macros.len() < n {
            out.macros.macros.resize(n, Vec::new());
        }
        for (s, slot) in out.macros.macros.iter_mut().enumerate().take(n) {
            let a = old.macros.macros.get(s).map(Vec::as_slice).unwrap_or(&[]);
            let b = draft.macros.macros.get(s).map(Vec::as_slice).unwrap_or(&[]);
            if a != b {
                *slot = b.to_vec();
            }
        }
    }
    for (slot, dks) in dks_diff(old, draft) {
        out.dks.insert(slot, dks);
    }
    for (slot, td) in td_diff(old, draft) {
        out.tap_dance.insert(slot, td);
    }
    prune_unreferenced_slots(&mut out);
    for (slot, pair) in changed_pair_slots(old, draft) {
        if let Some(cell) = out.key_pairs.get_mut(slot as usize) {
            *cell = pair;
        }
    }
    if old.features.wasd_swap != draft.features.wasd_swap {
        out.features.wasd_swap = draft.features.wasd_swap;
    }
    if old.features.mac_mode != draft.features.mac_mode {
        out.features.mac_mode = draft.features.mac_mode;
    }
    if old.features.win_lock != draft.features.win_lock {
        out.features.win_lock = draft.features.win_lock;
    }
    if old.features.nkro != draft.features.nkro {
        out.features.nkro = draft.features.nkro;
    }
    out
}

/// Real 61-key Remap layout presets (all produce real keymap draft changes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemapPreset {
    /// Factory defaults for the active layer (QWERTY on base layers, factory Fn bindings on Fn layers).
    Default,
    /// Standard ANSI US Dvorak layout on the active layer.
    Dvorak,
    /// Standard ANSI US Colemak layout on the active layer.
    Colemak,
    /// Standard ANSI US Workman layout on the active layer.
    Workman,
}

impl RemapPreset {
    pub const ALL: [RemapPreset; 4] = [RemapPreset::Default, RemapPreset::Dvorak, RemapPreset::Colemak, RemapPreset::Workman];

    pub fn name(self) -> &'static str {
        match self {
            RemapPreset::Default => "Default",
            RemapPreset::Dvorak => "Dvorak",
            RemapPreset::Colemak => "Colemak",
            RemapPreset::Workman => "Workman",
        }
    }

    pub fn preview(self) -> &'static str {
        match self {
            RemapPreset::Default => "QWERTY",
            RemapPreset::Dvorak => "AOEUI",
            RemapPreset::Colemak => "ARSTD",
            RemapPreset::Workman => "ASHTG",
        }
    }
}

fn is_real_key(i: usize) -> bool {
    let (r, c) = ((i / COLS) as u8, (i % COLS) as u8);
    i < KEYS && !EMPTY_POSITIONS.contains(&(r, c)) && keymap::physical_key(r, c).is_some()
}

/// Bind `code` to `keys` on `layer` in the draft. Empty slots and blocked keycodes are ignored.
pub fn set_keymap_codes(p: &mut Perf, layer: Layer, keys: &[usize], code: u16) {
    if keymap::check_writable(code).is_err() {
        return;
    }
    let l = layer as usize;
    if l >= p.keymap.layers.len() {
        return;
    }
    for &i in keys {
        if is_real_key(i) {
            p.keymap.layers[l][i] = code;
        }
    }
    prune_unreferenced_slots(p);
}

/// Reset `keys` on `layer` back to factory defaults (or transparent where none exists).
pub fn reset_keymap_keys(p: &mut Perf, layer: Layer, keys: &[usize]) {
    let l = layer as usize;
    if l >= p.keymap.layers.len() {
        return;
    }
    for &i in keys {
        if !is_real_key(i) {
            continue;
        }
        let (r, c) = ((i / COLS) as u8, (i % COLS) as u8);
        let code = keymap::physical_key(r, c).and_then(|k| k.defaults[l]).unwrap_or(KC_TRANSPARENT);
        p.keymap.layers[l][i] = code;
    }
    prune_unreferenced_slots(p);
}

/// Apply one of the 4 real 61-key presets to `layer` in the draft.
/// Typing layouts (Dvorak, Colemak, Workman) reset the layer to factory defaults first
/// and then apply the layout's alpha/punctuation keycodes, leaving empty slots untouched.
pub fn apply_remap_preset(p: &mut Perf, layer: Layer, preset: RemapPreset) {
    let l = layer as usize;
    if l >= p.keymap.layers.len() {
        return;
    }
    for k in keymap::LAYOUT {
        let i = proto::key_index(k.row as usize, k.col as usize);
        p.keymap.layers[l][i] = k.defaults[l].unwrap_or(KC_TRANSPARENT);
    }
    let overrides: &[(u8, u8, u16)] = match preset {
        RemapPreset::Default => &[],
        RemapPreset::Dvorak => &[
            // Row 0: - = -> [ ]
            (0, 11, 0x2F), (0, 12, 0x30),
            // Row 1: ' , . P Y F G C R L / =
            (1, 1, 0x34), (1, 2, 0x36), (1, 3, 0x37), (1, 4, 0x13), (1, 5, 0x1C), (1, 6, 0x09),
            (1, 7, 0x0A), (1, 8, 0x06), (1, 9, 0x15), (1, 10, 0x0F), (1, 11, 0x38), (1, 12, 0x2E),
            // Row 2: A O E U I D H T N S -
            (2, 1, 0x04), (2, 2, 0x12), (2, 3, 0x08), (2, 4, 0x18), (2, 5, 0x0C), (2, 6, 0x07),
            (2, 7, 0x0B), (2, 8, 0x17), (2, 9, 0x11), (2, 10, 0x16), (2, 11, 0x2D),
            // Row 3: ; Q J K X B M W V Z
            (3, 3, 0x33), (3, 4, 0x14), (3, 5, 0x0D), (3, 6, 0x0E), (3, 7, 0x1B),
            (3, 8, 0x05), (3, 9, 0x10), (3, 10, 0x1A), (3, 11, 0x19), (3, 12, 0x1D),
        ],
        RemapPreset::Colemak => &[
            // Row 1: Q W F P G J L U Y ;
            (1, 1, 0x14), (1, 2, 0x1A), (1, 3, 0x09), (1, 4, 0x13), (1, 5, 0x0A),
            (1, 6, 0x0D), (1, 7, 0x0F), (1, 8, 0x18), (1, 9, 0x1C), (1, 10, 0x33),
            // Row 2: A R S T D H N E I O
            (2, 1, 0x04), (2, 2, 0x15), (2, 3, 0x16), (2, 4, 0x17), (2, 5, 0x07),
            (2, 6, 0x0B), (2, 7, 0x11), (2, 8, 0x08), (2, 9, 0x0C), (2, 10, 0x12),
            // Row 3: Z X C V B K M
            (3, 3, 0x1D), (3, 4, 0x1B), (3, 5, 0x06), (3, 6, 0x19), (3, 7, 0x05), (3, 8, 0x0E), (3, 9, 0x10),
        ],
        RemapPreset::Workman => &[
            // Row 1: Q D R W B J F U P ;
            (1, 1, 0x14), (1, 2, 0x07), (1, 3, 0x15), (1, 4, 0x1A), (1, 5, 0x05),
            (1, 6, 0x0D), (1, 7, 0x09), (1, 8, 0x18), (1, 9, 0x13), (1, 10, 0x33),
            // Row 2: A S H T G Y N E O I
            (2, 1, 0x04), (2, 2, 0x16), (2, 3, 0x0B), (2, 4, 0x17), (2, 5, 0x0A),
            (2, 6, 0x1C), (2, 7, 0x11), (2, 8, 0x08), (2, 9, 0x12), (2, 10, 0x0C),
            // Row 3: Z X M C V K L
            (3, 3, 0x1D), (3, 4, 0x1B), (3, 5, 0x10), (3, 6, 0x06), (3, 7, 0x19), (3, 8, 0x0E), (3, 9, 0x0F),
        ],
    };
    for &(r, c, code) in overrides {
        p.keymap.set(layer, r, c, code);
    }
    prune_unreferenced_slots(p);
}

/// Encoded byte size of all macros in the buffer (including the trailing 0 byte per slot).
pub fn macro_bytes_used(macros: &[Vec<MacroAction>]) -> usize {
    macros
        .iter()
        .map(|slot| slot.iter().map(|a| a.encode().len()).sum::<usize>() + 1)
        .sum()
}

/// Replace macro slot `slot` (0..count) in the draft if the actions are valid and fit in buffer memory.
pub fn set_macro_actions(p: &mut Perf, slot: usize, actions: Vec<MacroAction>) -> Result<()> {
    let count = p.macros.count as usize;
    ensure!(slot < count, "macro slot M{} does not exist", slot + 1);
    keymap::encode_macro(&actions)?;
    let mut candidate = p.macros.macros.clone();
    if candidate.len() < count {
        candidate.resize(count, Vec::new());
    }
    candidate[slot] = actions;
    let bytes = keymap::encode_macro_buffer(&candidate)?;
    ensure!(
        bytes.len() <= p.macros.buffer_size as usize,
        "macros need {} bytes, keyboard buffer holds {} bytes",
        bytes.len(),
        p.macros.buffer_size
    );
    p.macros.macros = candidate;
    Ok(())
}

/// Count used advanced-key slots in `p` (distinct DKS + MT + TGL + active RS/SOCD pairs).
pub fn advanced_usage(p: &Perf) -> AdvancedUsage {
    let mut u = AdvancedUsage::default();
    for b in iter_advanced_bindings(&p.keymap) {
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
    u.pair_slots = (0..p.key_pairs.len().min(PAIR_SLOTS as usize))
        .filter(|&s| p.key_pairs[s].mode != PairMode::None)
        .map(|s| s as u8)
        .collect();
    u
}

fn pick_draft_slot(
    p: &Perf,
    layer: Layer,
    row: u8,
    col: u8,
    kind: fn(AdvancedRef) -> Option<u8>,
    first: u8,
    last: u8,
) -> Result<u8> {
    let here = p.keymap.get(layer, row, col);
    if let Some(s) = advanced::classify_keycode(here).and_then(kind) {
        return Ok(s);
    }
    let used: BTreeSet<u8> = iter_advanced_bindings(&p.keymap)
        .filter_map(|b| kind(b.target))
        .collect();
    // Follow the web driver's upward allocation while slots remain, falling back to any unused gap.
    if let Some(next) = used.iter().max().map_or(Some(first), |&m| (m < last).then_some(m + 1)) {
        return Ok(next);
    }
    (first..=last)
        .find(|s| !used.contains(s))
        .ok_or_else(|| anyhow::anyhow!("no free slot left"))
}

fn check_draft_advanced_room(p: &Perf, layer: Layer, row: u8, col: u8) -> Result<()> {
    let here = p.keymap.get(layer, row, col);
    if advanced::classify_keycode(here).is_some() {
        return Ok(());
    }
    let total = advanced_usage(p).total();
    ensure!(total < MAX_ADVANCED_KEYS, "already {total} advanced keys; the hardware limit is {MAX_ADVANCED_KEYS}");
    Ok(())
}

/// Bind or update a DKS on `(layer, row, col)` in the draft.
pub fn set_dks_on_key(p: &mut Perf, layer: Layer, row: u8, col: u8, dks: Dks) -> Result<u8> {
    let i = proto::key_index(row as usize, col as usize);
    ensure!(is_real_key(i), "refusing to place DKS on empty slot ({row}, {col})");
    for b in &dks.bindings {
        ensure!(b.status & !DKS_STATUS_MASK == 0, "DKS status uses bits above bit 9");
        keymap::check_writable(b.keycode)?;
    }
    check_draft_advanced_room(p, layer, row, col)?;
    let slot = pick_draft_slot(p, layer, row, col, |r| if let AdvancedRef::Dks(s) = r { Some(s) } else { None }, 0, DKS_SLOTS - 1)?;
    p.dks.insert(slot, dks);
    p.keymap.set(layer, row, col, advanced::dks_keycode(slot));
    prune_unreferenced_slots(p);
    Ok(slot)
}

/// Bind or update a Mod Tap (Hold/Tap) on `(layer, row, col)` in the draft.
pub fn set_mt_on_key(p: &mut Perf, layer: Layer, row: u8, col: u8, mt: HoldTap) -> Result<u8> {
    let i = proto::key_index(row as usize, col as usize);
    ensure!(is_real_key(i), "refusing to place Mod Tap on empty slot ({row}, {col})");
    ensure!(mt.tap <= 0xFF && mt.hold <= 0xFF, "Mod Tap keys must be basic keycodes (0x00..=0xFF)");
    ensure!(
        (MT_HOLD_MS_MIN..=MT_HOLD_MS_MAX).contains(&mt.hold_ms),
        "Mod Tap hold time must be {MT_HOLD_MS_MIN}..={MT_HOLD_MS_MAX} ms"
    );
    check_draft_advanced_room(p, layer, row, col)?;
    let slot = pick_draft_slot(p, layer, row, col, |r| if let AdvancedRef::Mt(s) = r { Some(s) } else { None }, 0, MT_LAST)?;
    p.tap_dance.insert(slot, TapDance { tap: mt.tap, hold: mt.hold, timer_ms: mt.hold_ms });
    p.keymap.set(layer, row, col, advanced::tap_dance_keycode(slot));
    prune_unreferenced_slots(p);
    Ok(slot)
}

/// Bind or update a Toggle Key (TGL) on `(layer, row, col)` in the draft.
pub fn set_tgl_on_key(p: &mut Perf, layer: Layer, row: u8, col: u8, tgl: Toggle) -> Result<u8> {
    let i = proto::key_index(row as usize, col as usize);
    ensure!(is_real_key(i), "refusing to place Toggle Key on empty slot ({row}, {col})");
    keymap::check_writable(tgl.key)?;
    check_draft_advanced_room(p, layer, row, col)?;
    let slot = pick_draft_slot(
        p,
        layer,
        row,
        col,
        |r| if let AdvancedRef::Tgl(s) = r { Some(s) } else { None },
        TGL_FIRST,
        TGL_LAST,
    )?;
    p.tap_dance.insert(slot, TapDance { tap: tgl.key, hold: 0, timer_ms: TGL_TIMER_MS });
    p.keymap.set(layer, row, col, advanced::tap_dance_keycode(slot));
    prune_unreferenced_slots(p);
    Ok(slot)
}

/// Remove a DKS/MT/TGL binding from `(layer, row, col)` by restoring its factory default keycode.
pub fn remove_keymap_advanced(p: &mut Perf, layer: Layer, row: u8, col: u8) {
    let i = proto::key_index(row as usize, col as usize);
    reset_keymap_keys(p, layer, &[i]);
}

/// Add or update an RS/SOCD key pair in the draft (`slot = None` allocates the lowest free slot).
pub fn set_pair_in_draft(p: &mut Perf, slot: Option<u8>, pair: KeyPair) -> Result<u8> {
    ensure!(pair.mode != PairMode::None, "pick a mode for the key pair");
    ensure!(pair.mode != PairMode::Oks, "OKS is not offered on this keyboard");
    ensure!(
        (PAIR_TRAVEL_MIN_MM..=PAIR_TRAVEL_MAX_MM).contains(&pair.travel_mm),
        "trigger travel must be {PAIR_TRAVEL_MIN_MM}..={PAIR_TRAVEL_MAX_MM} mm"
    );
    ensure!(pair.layer == 0, "Rappy Snappy and SOCD key pairs are stored on Win Base (layer 0)");
    ensure!(pair.key1 != pair.key2, "the two keys of a pair must be different");
    for (r, c) in [pair.key1, pair.key2] {
        ensure!(is_real_key(proto::key_index(r as usize, c as usize)), "refusing to use empty slot ({r}, {c})");
    }
    if p.key_pairs.len() < PAIR_SLOTS as usize {
        p.key_pairs.resize(PAIR_SLOTS as usize, KeyPair::default());
    }
    let idx = match slot {
        Some(s) => {
            ensure!(s < PAIR_SLOTS, "key-pair slot {s} out of range");
            if p.key_pairs[s as usize].mode == PairMode::None {
                let total = advanced_usage(p).total();
                ensure!(total < MAX_ADVANCED_KEYS, "already {total} advanced keys; the hardware limit is {MAX_ADVANCED_KEYS}");
            }
            s
        }
        None => {
            let total = advanced_usage(p).total();
            ensure!(total < MAX_ADVANCED_KEYS, "already {total} advanced keys; the hardware limit is {MAX_ADVANCED_KEYS}");
            (0..PAIR_SLOTS)
                .find(|&s| p.key_pairs[s as usize].mode == PairMode::None)
                .ok_or_else(|| anyhow::anyhow!("all {PAIR_SLOTS} key-pair slots are in use"))?
        }
    };
    p.key_pairs[idx as usize] = pair;
    Ok(idx)
}

/// Remove an RS/SOCD key pair slot in the draft.
pub fn remove_pair_in_draft(p: &mut Perf, slot: u8) {
    if let Some(cell) = p.key_pairs.get_mut(slot as usize) {
        *cell = KeyPair::default();
    }
}

/// Paint `keys` with colour `c` in a draft's per-key colours. Empty matrix
/// slots and out-of-range positions are ignored so they can never be touched.
pub fn set_custom_color(p: &mut Perf, keys: &[usize], c: Rgb) {
    for &i in keys {
        let (r, col) = (i / COLS, i % COLS);
        if i >= KEYS || EMPTY_POSITIONS.contains(&(r as u8, col as u8)) || keymap::physical_key(r as u8, col as u8).is_none() {
            continue;
        }
        if let Some(cell) = p.custom_colors.rows.get_mut(r).and_then(|row| row.get_mut(col)) {
            *cell = c;
        }
    }
}

/// Give `keys` switch type `t` in a draft. Their actuation point and rapid
/// trigger are pulled down to the new switch's travel if they were past it,
/// so the draft never holds a value the new switch can't reach (those show
/// up in the change list too).
pub fn set_switch_type(p: &mut Perf, keys: &[usize], t: u8) {
    if !switches::is_safe_to_write(t) {
        return;
    }
    let lim = TravelLimits::for_switch(t, p.competitive);
    for &i in keys {
        if i >= p.switch_types.len() {
            continue;
        }
        p.switch_types[i] = t;
        if proto::mm_to_raw(p.actuation[i]) > proto::mm_to_raw(lim.limit) {
            p.actuation[i] = lim.limit;
        }
        let cap = lim.rt_cap();
        let rt = &mut p.rt[i];
        if proto::mm_to_raw(rt.press) > proto::mm_to_raw(cap) {
            rt.press = cap;
        }
        if proto::mm_to_raw(rt.release) > proto::mm_to_raw(cap) {
            rt.release = cap;
        }
    }
}

// ---------------------------------------------------------------------------
// Apply
// ---------------------------------------------------------------------------

/// What Apply sends: only the values you changed, plus "stored" so the
/// keyboard can be checked against it first.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub expected: Perf,
    pub switch_types: Vec<(usize, u8)>,
    pub actuation: Vec<(usize, f32)>,
    pub rt: Vec<(usize, Rt)>,
    pub deadzone: Option<Deadzone>,
    pub competitive: Option<bool>,
    pub false_touch: Option<bool>,
    pub light: Option<LightInfo>,
    pub custom_colors: Vec<(usize, Rgb)>,
    /// Changed keymap entries `(layer_index, matrix_index, new_keycode)`.
    pub keymap: Vec<(u8, usize, u16)>,
    /// Full macro slot list when any macro slot changed.
    pub macros: Option<Vec<Vec<MacroAction>>>,
    /// Changed/added DKS slots referenced by the draft keymap.
    pub dks: Vec<(u8, Dks)>,
    /// Changed/added tap-dance (MT/TGL) slots referenced by the draft keymap.
    pub tap_dance: Vec<(u8, TapDance)>,
    /// Changed RS/SOCD key-pair slots (`PairMode::None` clears the slot).
    pub key_pairs: Vec<(u8, KeyPair)>,
    /// Changed keyboard feature switches (preserving `rgb_area` on merge).
    pub features: Option<KeyboardFeatures>,
}

impl Plan {
    pub fn new(stored: &Perf, draft: &Perf) -> Self {
        Plan {
            expected: stored.clone(),
            switch_types: changed_keys(Area::SwitchType, stored, draft).into_iter().map(|i| (i, draft.switch_types[i])).collect(),
            actuation: changed_keys(Area::Actuation, stored, draft).into_iter().map(|i| (i, draft.actuation[i])).collect(),
            rt: changed_keys(Area::RapidTrigger, stored, draft).into_iter().map(|i| (i, draft.rt[i])).collect(),
            deadzone: (!Area::Deadzone.same(stored, draft)).then_some(draft.deadzone),
            competitive: (stored.competitive != draft.competitive).then_some(draft.competitive),
            false_touch: (stored.false_touch != draft.false_touch).then_some(draft.false_touch),
            light: (!same_light(&stored.light, &draft.light)).then_some(draft.light),
            custom_colors: changed_keys(Area::CustomColors, stored, draft)
                .into_iter()
                .filter_map(|i| custom_at(&draft.custom_colors, i).map(|c| (i, c)))
                .collect(),
            keymap: changed_keymap_entries(stored, draft),
            macros: (!Area::Macros.same(stored, draft)).then(|| draft.macros.macros.clone()),
            dks: dks_diff(stored, draft),
            tap_dance: td_diff(stored, draft),
            key_pairs: changed_pair_slots(stored, draft),
            features: (!same_features(&stored.features, &draft.features)).then_some(draft.features),
        }
    }

    pub fn areas(&self) -> Vec<Area> {
        let mut v = Vec::new();
        if !self.switch_types.is_empty() {
            v.push(Area::SwitchType);
        }
        if !self.actuation.is_empty() {
            v.push(Area::Actuation);
        }
        if !self.rt.is_empty() {
            v.push(Area::RapidTrigger);
        }
        if self.deadzone.is_some() {
            v.push(Area::Deadzone);
        }
        if self.competitive.is_some() {
            v.push(Area::Competitive);
        }
        if self.false_touch.is_some() {
            v.push(Area::FalseTouch);
        }
        if self.light.is_some() {
            v.push(Area::Lighting);
        }
        if !self.custom_colors.is_empty() {
            v.push(Area::CustomColors);
        }
        if !self.dks.is_empty() {
            v.push(Area::Dks);
        }
        if !self.tap_dance.is_empty() {
            v.push(Area::TapDance);
        }
        if !self.keymap.is_empty() {
            v.push(Area::Keymap);
        }
        if self.macros.is_some() {
            v.push(Area::Macros);
        }
        if !self.key_pairs.is_empty() {
            v.push(Area::KeyPairs);
        }
        if self.features.is_some() {
            v.push(Area::Features);
        }
        v
    }

    /// The values the keyboard should hold afterwards, built on `fresh`
    /// (read-modify-write: every position not in the plan keeps its value).
    pub fn merged(&self, fresh: &Perf) -> Perf {
        let mut out = fresh.clone();
        for &(i, t) in &self.switch_types {
            out.switch_types[i] = t;
        }
        for &(i, v) in &self.actuation {
            out.actuation[i] = v;
        }
        for &(i, v) in &self.rt {
            out.rt[i] = v;
        }
        if let Some(d) = self.deadzone {
            out.deadzone = d;
        }
        if let Some(c) = self.competitive {
            out.competitive = c;
        }
        if let Some(f) = self.false_touch {
            out.false_touch = f;
        }
        if let Some(li) = self.light {
            out.light = li;
        }
        for &(i, c) in &self.custom_colors {
            if let Some(cell) = out.custom_colors.rows.get_mut(i / COLS).and_then(|row| row.get_mut(i % COLS)) {
                *cell = c;
            }
        }
        for &(l, i, code) in &self.keymap {
            if let Some(cell) = out.keymap.layers.get_mut(l as usize).and_then(|layer| layer.get_mut(i)) {
                *cell = code;
            }
        }
        if let Some(m) = &self.macros {
            out.macros.macros = m.clone();
        }
        for &(slot, dks) in &self.dks {
            out.dks.insert(slot, dks);
        }
        for &(slot, td) in &self.tap_dance {
            out.tap_dance.insert(slot, td);
        }
        prune_unreferenced_slots(&mut out);
        for &(slot, pair) in &self.key_pairs {
            if let Some(cell) = out.key_pairs.get_mut(slot as usize) {
                *cell = pair;
            }
        }
        if let Some(f) = self.features {
            out.features = KeyboardFeatures {
                rgb_area: fresh.features.rgb_area, // always preserve rgb_area as read
                wasd_swap: f.wasd_swap,
                mac_mode: f.mac_mode,
                win_lock: f.win_lock,
                nkro: f.nkro,
            };
        }
        out
    }

    /// Refuse anything aimed at an empty matrix slot or outside the matrix.
    pub fn check_positions(&self) -> Result<()> {
        let keys = self
            .switch_types
            .iter()
            .map(|(i, _)| *i)
            .chain(self.actuation.iter().map(|(i, _)| *i))
            .chain(self.rt.iter().map(|(i, _)| *i))
            .chain(self.custom_colors.iter().map(|(i, _)| *i))
            .chain(self.keymap.iter().map(|(_, i, _)| *i));
        for i in keys {
            let (r, c) = ((i / COLS) as u8, (i % COLS) as u8);
            if i >= KEYS || EMPTY_POSITIONS.contains(&(r, c)) || keymap::physical_key(r, c).is_none() {
                bail!("refusing to write row {r}, col {c}: there is no key there");
            }
        }
        for &(l, _, _) in &self.keymap {
            ensure!((l as usize) < LAYERS, "layer {l} out of range (0..{LAYERS})");
        }
        for &(_, pair) in &self.key_pairs {
            if pair.mode != PairMode::None {
                for (r, c) in [pair.key1, pair.key2] {
                    let i = proto::key_index(r as usize, c as usize);
                    if i >= KEYS || EMPTY_POSITIONS.contains(&(r, c)) || keymap::physical_key(r, c).is_none() {
                        bail!("refusing to bind key pair to empty slot row {r}, col {c}");
                    }
                }
            }
        }
        Ok(())
    }

    /// Check every new value against its key's own switch travel (the switch
    /// type it will have after Apply), with the competitive-mode limits the
    /// keyboard will have after Apply. A key that gets a new switch type also
    /// has its current actuation and rapid trigger checked against it.
    pub fn check_limits(&self, merged: &Perf) -> Result<()> {
        let comp = merged.competitive;
        let types = &merged.switch_types;
        for &(i, t) in &self.switch_types {
            switches::check_writable(t).map_err(|e| e.context(key_name(i)))?;
            let lim = TravelLimits::for_switch(t, comp);
            if proto::mm_to_raw(merged.actuation[i]) > proto::mm_to_raw(lim.limit) {
                bail!(
                    "{} with switch type {t}: actuation point {:.2} mm is past {:.2} mm; lower it first",
                    key_name(i),
                    merged.actuation[i],
                    lim.limit
                );
            }
            let r = merged.rt[i];
            for v in [r.press, r.release] {
                if proto::mm_to_raw(v) > proto::mm_to_raw(lim.rt_cap()) {
                    bail!("{} with switch type {t}: rapid trigger {v:.2} mm is past {:.2} mm; lower it first", key_name(i), lim.rt_cap());
                }
            }
        }
        for &(i, v) in &self.actuation {
            TravelLimits::for_switch(types[i], comp).check_actuation(v).map_err(|e| e.context(key_name(i)))?;
        }
        for &(i, v) in &self.rt {
            let lim = TravelLimits::for_switch(types[i], comp);
            lim.check_rt("re-press distance", v.press).map_err(|e| e.context(key_name(i)))?;
            lim.check_rt("release distance", v.release).map_err(|e| e.context(key_name(i)))?;
        }
        if let Some(d) = &self.deadzone {
            perf::check_deadzone(d)?;
        }
        if self.light.is_some() {
            merged.light.validate()?;
        }
        if !self.custom_colors.is_empty() {
            merged.custom_colors.validate()?;
        }
        for &(_, _, code) in &self.keymap {
            keymap::check_writable(code)?;
        }
        if let Some(m) = &self.macros {
            ensure!(
                m.len() <= merged.macros.count as usize,
                "macros has {} slots, keyboard supports {}",
                m.len(),
                merged.macros.count
            );
            let mut all = m.clone();
            all.resize(merged.macros.count as usize, Vec::new());
            let bytes = keymap::encode_macro_buffer(&all)?;
            ensure!(
                bytes.len() <= merged.macros.buffer_size as usize,
                "macros need {} bytes, keyboard buffer holds {}",
                bytes.len(),
                merged.macros.buffer_size
            );
        }
        for &(slot, dks) in &self.dks {
            ensure!(slot < DKS_SLOTS, "DKS slot {slot} out of range");
            for b in &dks.bindings {
                ensure!(b.status & !DKS_STATUS_MASK == 0, "DKS status uses bits above bit 9");
                keymap::check_writable(b.keycode)?;
            }
        }
        for &(slot, td) in &self.tap_dance {
            if slot <= MT_LAST {
                ensure!(td.tap <= 0xFF && td.hold <= 0xFF, "Mod Tap keys must be basic keycodes (0x00..=0xFF)");
                ensure!(
                    (MT_HOLD_MS_MIN..=MT_HOLD_MS_MAX).contains(&td.timer_ms),
                    "Mod Tap hold time must be {MT_HOLD_MS_MIN}..={MT_HOLD_MS_MAX} ms"
                );
            } else if (TGL_FIRST..=TGL_LAST).contains(&slot) {
                keymap::check_writable(td.tap)?;
            } else {
                bail!("tap-dance slot {slot} out of range");
            }
        }
        for &(slot, pair) in &self.key_pairs {
            ensure!(slot < PAIR_SLOTS, "key-pair slot {slot} out of range");
            if pair.mode != PairMode::None {
                ensure!(pair.mode != PairMode::Oks, "OKS is not offered on this keyboard");
                ensure!(
                    (PAIR_TRAVEL_MIN_MM..=PAIR_TRAVEL_MAX_MM).contains(&pair.travel_mm),
                    "pair travel must be {PAIR_TRAVEL_MIN_MM}..={PAIR_TRAVEL_MAX_MM} mm"
                );
                ensure!(pair.key1 != pair.key2, "the two keys of a pair must be different");
                ensure!(pair.layer == 0, "key pairs are only stored on layer 0");
            }
        }
        if !self.dks.is_empty() || !self.tap_dance.is_empty() || !self.key_pairs.is_empty() || !self.keymap.is_empty() {
            let total = advanced_usage(merged).total();
            ensure!(total <= MAX_ADVANCED_KEYS, "{total} advanced keys exceed the {MAX_ADVANCED_KEYS}-key limit");
        }
        if !comp && (self.competitive.is_some() || !self.rt.is_empty()) {
            // Competitive mode off: nothing may stay below the normal minimum.
            if let Some(i) = merged.rt.iter().enumerate().position(|(i, r)| {
                keymap::physical_key((i / COLS) as u8, (i % COLS) as u8).is_some()
                    && (proto::mm_to_raw(r.press) < proto::mm_to_raw(perf::RT_MIN_MM)
                        || proto::mm_to_raw(r.release) < proto::mm_to_raw(perf::RT_MIN_MM))
            }) {
                bail!("{}: rapid trigger below {:.2} mm needs Competitive mode on", key_name(i), perf::RT_MIN_MM);
            }
        }
        Ok(())
    }
}

/// How one area went.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// Written, read back, and the keyboard holds exactly what was asked.
    Written,
    /// Written, but the read-back differs (each entry says what the keyboard stored).
    Mismatch(Vec<String>),
    /// Not written: the keyboard changed since it was read. Your edits are kept.
    Changed(Vec<String>),
    /// Not written: firmware gate, limit check, or a USB error.
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct AreaReport {
    pub area: Area,
    pub status: Status,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ApplyReport {
    pub areas: Vec<AreaReport>,
    /// What the keyboard holds after Apply (`None` if it couldn't be read).
    pub after: Option<Perf>,
}

impl ApplyReport {
    pub fn all_written(&self) -> bool {
        self.areas.iter().all(|a| a.status == Status::Written)
    }
}

/// Where `expected` and `got` differ in one area, as plain-English lines.
pub fn differences(area: Area, expected: &Perf, got: &Perf) -> Vec<String> {
    match area {
        Area::SwitchType => changed_keys(area, expected, got)
            .into_iter()
            .map(|i| format!("{}: switch type {} (expected {})", key_name(i), got.switch_types[i], expected.switch_types[i]))
            .collect(),
        Area::Actuation => changed_keys(area, expected, got)
            .into_iter()
            .map(|i| format!("{}: {:.2} mm (expected {:.2})", key_name(i), got.actuation[i], expected.actuation[i]))
            .collect(),
        Area::RapidTrigger => changed_keys(area, expected, got)
            .into_iter()
            .map(|i| format!("{}: {} (expected {})", key_name(i), rt_text(&got.rt[i]), rt_text(&expected.rt[i])))
            .collect(),
        Area::Lighting => {
            let (e, g) = (&expected.light, &got.light);
            let mut out = Vec::new();
            if e.effect != g.effect {
                out.push(format!("effect {} (expected {})", g.effect.plain_name(), e.effect.plain_name()));
            }
            if e.brightness != g.brightness {
                out.push(format!(
                    "brightness {} % (expected {} %)",
                    lighting::brightness_percent(g.brightness),
                    lighting::brightness_percent(e.brightness)
                ));
            }
            if e.speed != g.speed {
                out.push(format!("speed {} % (expected {} %)", lighting::speed_percent(g.speed), lighting::speed_percent(e.speed)));
            }
            if e.color != g.color {
                out.push(format!("colour {} (expected {})", g.color, e.color));
            }
            out
        }
        Area::CustomColors => changed_keys(area, expected, got)
            .into_iter()
            .map(|i| {
                let g = custom_at(&got.custom_colors, i).unwrap_or(Rgb::BLACK);
                let e = custom_at(&expected.custom_colors, i).unwrap_or(Rgb::BLACK);
                format!("{}: {g} (expected {e})", key_name(i))
            })
            .collect(),
        Area::Keymap => changed_keymap_entries(expected, got)
            .into_iter()
            .take(8)
            .map(|(l, i, got_code)| {
                let exp_code = expected.keymap.layers.get(l as usize).and_then(|v| v.get(i)).copied().unwrap_or(0);
                let lname = Layer::from_index(l).map_or("layer", Layer::name);
                format!(
                    "{lname} {}: {} (expected {})",
                    key_name(i),
                    keymap::describe(got_code),
                    keymap::describe(exp_code)
                )
            })
            .collect(),
        Area::Macros => {
            let n = expected.macros.macros.len().max(got.macros.macros.len());
            (0..n)
                .filter(|&s| expected.macros.macros.get(s) != got.macros.macros.get(s))
                .map(|s| {
                    let g = got.macros.macros.get(s).map_or(0, Vec::len);
                    let e = expected.macros.macros.get(s).map_or(0, Vec::len);
                    format!("M{}: {g} actions (expected {e})", s + 1)
                })
                .collect()
        }
        Area::Dks => {
            let slots: BTreeSet<u8> = expected.dks.keys().chain(got.dks.keys()).copied().collect();
            slots
                .into_iter()
                .filter(|s| expected.dks.get(s) != got.dks.get(s))
                .map(|s| format!("DKS slot {s} differs"))
                .collect()
        }
        Area::TapDance => {
            let slots: BTreeSet<u8> = expected.tap_dance.keys().chain(got.tap_dance.keys()).copied().collect();
            slots
                .into_iter()
                .filter(|s| expected.tap_dance.get(s) != got.tap_dance.get(s))
                .map(|s| format!("{} slot {s} differs", if s <= MT_LAST { "Mod Tap" } else { "Toggle Key" }))
                .collect()
        }
        Area::KeyPairs => changed_pair_slots(expected, got)
            .into_iter()
            .map(|(s, g)| {
                let e = expected.key_pairs.get(s as usize).copied().unwrap_or_default();
                format!("pair slot {s}: {} (expected {})", pair_mode_name(g.mode), pair_mode_name(e.mode))
            })
            .collect(),
        Area::Features => {
            let (e, g) = (expected.features, got.features);
            let mut out = Vec::new();
            if e.nkro != g.nkro {
                out.push(format!("NKRO {} (expected {})", on_off(g.nkro), on_off(e.nkro)));
            }
            if e.win_lock != g.win_lock {
                out.push(format!("Win lock {} (expected {})", on_off(g.win_lock), on_off(e.win_lock)));
            }
            if e.mac_mode != g.mac_mode {
                out.push(format!("Mac mode {} (expected {})", on_off(g.mac_mode), on_off(e.mac_mode)));
            }
            if e.wasd_swap != g.wasd_swap {
                out.push(format!("WASD swap {} (expected {})", on_off(g.wasd_swap), on_off(e.wasd_swap)));
            }
            out
        }
        _ if area.same(expected, got) => Vec::new(),
        Area::Deadzone => vec![format!(
            "deadzone top {:.2} / bottom {:.2} mm (expected {:.2} / {:.2})",
            got.deadzone.top, got.deadzone.bottom, expected.deadzone.top, expected.deadzone.bottom
        )],
        Area::Competitive => vec![format!("competitive mode {} (expected {})", on_off(got.competitive), on_off(expected.competitive))],
        Area::FalseTouch => vec![format!("false-touch prevention {} (expected {})", on_off(got.false_touch), on_off(expected.false_touch))],
    }
}

/// What the keyboard is expected to read back after writing `plan` over
/// `fresh`: identical to `merged`, except stock HE 1.01 stores lighting as
/// HSV and converts it back through `CIE1931_CURVE` on read-back, and macro
/// delays with a 0xFF low byte round down by 1 ms.
pub fn expected_after_write(plan: &Plan, fresh: &Perf, merged: &Perf) -> Perf {
    let mut out = merged.clone();
    if plan.light.is_some() {
        out.light = merged.light.expected_readback(Some(&fresh.light));
    }
    if !plan.custom_colors.is_empty() {
        for k in keymap::LAYOUT {
            let (r, c) = (k.row as usize, k.col as usize);
            if let Some(cell) = out.custom_colors.rows.get_mut(r).and_then(|row| row.get_mut(c)) {
                *cell = lighting::expected_custom_color(*cell);
            }
        }
    }
    if plan.macros.is_some() {
        for slot in &mut out.macros.macros {
            if let Ok(enc) = keymap::encode_macro(slot)
                && let Ok(dec) = keymap::decode_macro(&enc)
            {
                *slot = dec;
            }
        }
    }
    prune_unreferenced_slots(&mut out);
    out
}

fn write_area(kb: &mut Keyboard, area: Area, plan: &Plan, merged: &Perf) -> Result<()> {
    match area {
        // one config session for every changed key (one flash save)
        Area::SwitchType => {
            let keys: Vec<(u8, u8, u8)> =
                plan.switch_types.iter().map(|&(i, t)| ((i / COLS) as u8, (i % COLS) as u8, t)).collect();
            proto::set_switch_types(kb, &keys)?;
        }
        Area::Actuation => {
            if plan.actuation.len() <= SINGLE_WRITE_MAX {
                for &(i, v) in &plan.actuation {
                    proto::set_actuation(kb, (i / COLS) as u8, (i % COLS) as u8, v)?;
                }
            } else {
                proto::set_actuation_all(kb, &merged.actuation)?;
            }
        }
        Area::RapidTrigger => {
            if plan.rt.len() <= SINGLE_WRITE_MAX {
                for (i, v) in &plan.rt {
                    proto::set_rt(kb, (i / COLS) as u8, (i % COLS) as u8, v)?;
                }
            } else {
                proto::set_rt_all(kb, &merged.rt)?;
            }
        }
        Area::Deadzone => perf::set_deadzone(kb, &merged.deadzone)?,
        Area::Competitive => perf::set_competitive_mode(kb, CompetitiveMode { on: merged.competitive })?,
        Area::FalseTouch => perf::set_false_touch_prevention(kb, FalseTouchPrevention { on: merged.false_touch })?,
        Area::Lighting => {
            if lighting::get_lighting_locked(kb)? {
                bail!("the keyboard reports lighting as locked");
            }
            lighting::set_light_info(kb, &merged.light)?;
        }
        Area::CustomColors => {
            if lighting::get_lighting_locked(kb)? {
                bail!("the keyboard reports lighting as locked");
            }
            if plan.light.is_some() {
                std::thread::sleep(Duration::from_millis(50));
            }
            lighting::set_custom_colors(kb, &merged.custom_colors)?;
            std::thread::sleep(Duration::from_millis(50));
            lighting::save_custom_colors(kb)?;
        }
        Area::Dks => {
            for &(slot, dks) in &plan.dks {
                advanced::set_dks(kb, slot, &dks)?;
            }
        }
        Area::TapDance => {
            for &(slot, td) in &plan.tap_dance {
                if slot <= MT_LAST {
                    advanced::set_mt(kb, slot, &HoldTap { tap: td.tap, hold: td.hold, hold_ms: td.timer_ms })?;
                } else {
                    advanced::set_tgl(kb, slot, &Toggle { key: td.tap })?;
                }
            }
        }
        Area::Keymap => {
            if plan.keymap.len() <= KEYMAP_SINGLE_WRITE_MAX {
                for &(l, i, code) in &plan.keymap {
                    let layer = Layer::from_index(l)?;
                    keymap::set_key(kb, layer, (i / COLS) as u8, (i % COLS) as u8, code)?;
                }
            } else {
                keymap::set_keymap(kb, &merged.keymap)?;
            }
        }
        Area::Macros => {
            keymap::set_macros(kb, &merged.macros.macros)?;
        }
        Area::KeyPairs => {
            for &(slot, pair) in &plan.key_pairs {
                if pair.mode == PairMode::None {
                    advanced::clear_key_pair(kb, slot)?;
                } else {
                    advanced::set_key_pair(kb, slot, &pair)?;
                }
            }
        }
        Area::Features => {
            advanced::set_features(kb, &merged.features)?;
        }
    }
    Ok(())
}

/// The order Apply writes areas in: Competitive mode on first (so 0.01 mm
/// values are allowed), switch types next (they set how far actuation and
/// rapid trigger may go), DKS/TapDance slots before Keymap (so keycodes never
/// point to uninitialized slots), lighting effect before per-key colours,
/// Competitive mode off last (after rapid trigger went back above 0.02 mm).
pub fn write_order(plan: &Plan, merged: &Perf) -> Vec<Area> {
    let mut order = plan.areas();
    order.sort_by_key(|a| match a {
        Area::Competitive if merged.competitive => 0,
        Area::SwitchType => 1,
        Area::Dks | Area::TapDance => 2,
        Area::Keymap | Area::KeyPairs | Area::Macros | Area::Features => 3,
        Area::Lighting => 4,
        Area::CustomColors => 5,
        Area::Competitive => 9,
        _ => 2,
    });
    order
}

/// Apply a plan on the keyboard thread. See the module docs for the steps.
pub fn apply(kb: &mut Keyboard, caps: &Capabilities, plan: &Plan) -> Result<ApplyReport> {
    plan.check_positions()?;
    let fresh = read_perf(kb)?;
    let merged = plan.merged(&fresh);
    let order = write_order(plan, &merged);
    let limits = plan.check_limits(&merged);
    let mut reports: Vec<AreaReport> = Vec::new();
    let prereq_failed = |reports: &[AreaReport], prereqs: &[Area]| -> Option<String> {
        reports.iter().find(|r| prereqs.contains(&r.area) && r.status != Status::Written).map(|r| {
            format!("skipped because {} was not written", r.area.name())
        })
    };
    for area in order {
        let dep_err = match area {
            Area::Keymap => prereq_failed(&reports, &[Area::Dks, Area::TapDance]),
            Area::Actuation | Area::RapidTrigger => {
                if plan.competitive == Some(true) {
                    prereq_failed(&reports, &[Area::Competitive, Area::SwitchType])
                } else {
                    prereq_failed(&reports, &[Area::SwitchType])
                }
            }
            Area::Competitive if plan.competitive == Some(false) => prereq_failed(&reports, &[Area::RapidTrigger]),
            _ => None,
        };
        let changed = differences(area, &plan.expected, &fresh);
        let status = if let Some(msg) = dep_err {
            Status::Failed(msg)
        } else if !changed.is_empty() {
            Status::Changed(changed)
        } else if let Err(e) = caps.require(area.allowed(caps), area.name()) {
            Status::Failed(format!("{e:#}"))
        } else if let Err(e) = &limits {
            Status::Failed(format!("{e:#}"))
        } else {
            match write_area(kb, area, plan, &merged) {
                Ok(()) => Status::Written,
                Err(e) => Status::Failed(format!("{e:#}")),
            }
        };
        reports.push(AreaReport { area, status });
    }

    // read back and compare against what the firmware actually stores
    let expected_after = expected_after_write(plan, &fresh, &merged);
    let mut after = read_perf(kb).ok();
    if let Some(after) = &mut after {
        // If DKS/TapDance slots were written while Keymap wasn't (e.g. Keymap failed/changed),
        // read_perf won't see unreferenced slots unless we query them explicitly.
        if reports.iter().any(|r| r.area == Area::Dks && r.status == Status::Written) {
            for &(slot, _) in &plan.dks {
                if !after.dks.contains_key(&slot)
                    && let Ok(val) = advanced::get_dks(kb, slot)
                {
                    after.dks.insert(slot, val);
                }
            }
        }
        if reports.iter().any(|r| r.area == Area::TapDance && r.status == Status::Written) {
            for &(slot, _) in &plan.tap_dance {
                if !after.tap_dance.contains_key(&slot)
                    && let Ok(val) = advanced::get_tap_dance(kb, slot)
                {
                    after.tap_dance.insert(slot, val);
                }
            }
        }
        for r in &mut reports {
            if r.status == Status::Written {
                let diff = differences(r.area, &expected_after, after);
                if !diff.is_empty() {
                    r.status = Status::Mismatch(diff);
                }
            }
        }
    }
    Ok(ApplyReport { areas: reports, after })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn idx(label: &str) -> usize {
        let k = keymap::LAYOUT.iter().find(|k| k.label == label).unwrap();
        proto::key_index(k.row as usize, k.col as usize)
    }

    fn sample_keymap() -> Keymap {
        let mut layers = vec![vec![0u16; KEYS]; LAYERS];
        for l in 0..LAYERS {
            for k in keymap::LAYOUT {
                let i = proto::key_index(k.row as usize, k.col as usize);
                layers[l][i] = k.defaults[l].unwrap_or(KC_TRANSPARENT);
            }
            // empty slot (2,12) keeps whatever the keyboard had
            layers[l][proto::key_index(2, 12)] = 0x1234;
        }
        Keymap { layers }
    }

    fn sample() -> Perf {
        let mut actuation = vec![1.6; KEYS];
        let mut rt = vec![Rt { on: false, press: 0.4, release: 0.4 }; KEYS];
        // the empty slot (2,12) holds the web app's own defaults
        actuation[proto::key_index(2, 12)] = 2.0;
        rt[proto::key_index(2, 12)] = Rt { on: true, press: 0.3, release: 0.3 };
        let mut switch_types = vec![4u8; KEYS];
        switch_types[proto::key_index(2, 12)] = 0; // empty slot: whatever the keyboard holds
        let light = LightInfo {
            effect: lighting::Effect::Solid,
            speed: 38,
            color: Rgb::new(0x27, 0x04, 0x26),
            brightness: 118,
        };
        let mut custom_colors = CustomColors::filled(Rgb::new(0x27, 0x04, 0x26));
        custom_colors.rows[2][12] = Rgb::new(0x11, 0x22, 0x33); // empty slot (2,12) holds its own colour
        let keymap = sample_keymap();
        let macros = Macros { count: 16, buffer_size: 3091, macros: vec![Vec::new(); 16] };
        let key_pairs = vec![KeyPair::default(); PAIR_SLOTS as usize];
        let features = KeyboardFeatures { rgb_area: 0, wasd_swap: false, mac_mode: false, win_lock: false, nkro: true };
        Perf {
            actuation,
            rt,
            deadzone: Deadzone { top: 0.1, bottom: 0.2 },
            competitive: false,
            false_touch: false,
            switch_types,
            light,
            custom_colors,
            keymap,
            macros,
            dks: BTreeMap::new(),
            tap_dance: BTreeMap::new(),
            key_pairs,
            features,
        }
    }

    fn loaded() -> Drafts {
        let mut d = Drafts::new();
        d.set_stored(sample());
        d
    }

    #[test]
    fn edits_stay_in_the_draft() {
        let mut d = loaded();
        assert!(!d.is_dirty());
        d.edit(|p| p.actuation[idx("A")] = 1.2);
        assert!(d.is_dirty());
        assert_eq!(d.stored().unwrap().actuation[idx("A")], 1.6);
        assert_eq!(d.draft().unwrap().actuation[idx("A")], 1.2);
        assert_eq!(d.dirty_keys().into_iter().collect::<Vec<_>>(), vec![idx("A")]);
    }

    #[test]
    fn no_edits_before_the_keyboard_is_read() {
        let mut d = Drafts::new();
        d.edit(|p| p.competitive = true);
        assert!(d.draft().is_none());
        assert!(!d.can_undo());
    }

    #[test]
    fn edit_that_changes_nothing_is_not_an_undo_step() {
        let mut d = loaded();
        d.edit(|p| p.actuation[idx("A")] = 1.6);
        assert!(!d.can_undo());
    }

    #[test]
    fn undo_and_redo() {
        let mut d = loaded();
        d.edit(|p| p.actuation[idx("A")] = 1.2);
        d.edit(|p| p.actuation[idx("S")] = 1.0);
        assert!(d.undo());
        assert_eq!(d.draft().unwrap().actuation[idx("S")], 1.6);
        assert_eq!(d.draft().unwrap().actuation[idx("A")], 1.2);
        assert!(d.undo());
        assert!(!d.is_dirty());
        assert!(!d.undo());
        assert!(d.redo());
        assert!(d.redo());
        assert_eq!(d.draft().unwrap().actuation[idx("S")], 1.0);
        assert!(!d.redo());
        // a new edit clears redo
        d.undo();
        d.edit(|p| p.competitive = true);
        assert!(!d.can_redo());
    }

    #[test]
    fn one_drag_is_one_undo_step() {
        let mut d = loaded();
        d.begin_group();
        for v in [1.5, 1.4, 1.3, 1.2] {
            d.edit(|p| p.actuation[idx("A")] = v);
        }
        d.end_group();
        d.edit(|p| p.actuation[idx("A")] = 1.0);
        d.undo();
        assert_eq!(d.draft().unwrap().actuation[idx("A")], 1.2);
        d.undo();
        assert_eq!(d.draft().unwrap().actuation[idx("A")], 1.6);
        assert!(!d.can_undo());
    }

    #[test]
    fn revert_drops_drafts_and_can_be_undone() {
        let mut d = loaded();
        d.edit(|p| p.actuation[idx("A")] = 1.2);
        d.edit(|p| p.deadzone.top = 0.3);
        d.revert();
        assert!(!d.is_dirty());
        d.undo();
        assert!(d.is_dirty());
        assert_eq!(d.draft().unwrap().deadzone.top, 0.3);
    }

    #[test]
    fn change_list_groups_keys_with_the_same_value() {
        let mut d = loaded();
        d.edit(|p| {
            p.actuation[idx("A")] = 1.2;
            p.actuation[idx("S")] = 1.2;
            p.actuation[idx("D")] = 0.8;
            p.rt[idx("W")].on = true;
            p.competitive = true;
        });
        let c = d.changes();
        let texts: Vec<&str> = c.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(
            texts,
            vec![
                "Actuation point: A, S → 1.20 mm (was 1.60)",
                "Actuation point: D → 0.80 mm (was 1.60)",
                "Rapid trigger: W → on, 0.40 mm (was off)",
                "Competitive mode: on",
            ]
        );
        assert_eq!(c[0].keys, vec![idx("A"), idx("S")]);
    }

    #[test]
    fn plan_has_only_the_changed_values() {
        let mut d = loaded();
        d.edit(|p| {
            p.actuation[idx("A")] = 1.2;
            p.rt[idx("W")] = Rt { on: true, press: 0.2, release: 0.3 };
            p.deadzone.bottom = 0.4;
        });
        let plan = d.plan().unwrap();
        assert_eq!(plan.actuation, vec![(idx("A"), 1.2)]);
        assert_eq!(plan.rt, vec![(idx("W"), Rt { on: true, press: 0.2, release: 0.3 })]);
        assert_eq!(plan.deadzone, Some(Deadzone { top: 0.1, bottom: 0.4 }));
        assert_eq!(plan.competitive, None);
        assert_eq!(plan.areas(), vec![Area::Actuation, Area::RapidTrigger, Area::Deadzone]);
        assert!(loaded().plan().is_none());
    }

    #[test]
    fn merge_keeps_everything_not_in_the_plan() {
        let mut d = loaded();
        d.edit(|p| p.actuation.iter_mut().for_each(|a| *a = 1.0)); // "select all", but only real keys count below
        // the keyboard now holds something else on the empty slots and on Esc
        let mut fresh = sample();
        fresh.actuation[proto::key_index(3, 0)] = 0.0;
        let mut plan = d.plan().unwrap();
        plan.actuation.retain(|(i, _)| keymap::physical_key((i / COLS) as u8, (i % COLS) as u8).is_some());
        let m = plan.merged(&fresh);
        assert_eq!(m.actuation[proto::key_index(2, 12)], 2.0, "slot (2,12) keeps its value");
        assert_eq!(m.rt[proto::key_index(2, 12)], fresh.rt[proto::key_index(2, 12)]);
        assert_eq!(m.actuation[proto::key_index(3, 0)], 0.0, "empty slot written back as read");
        assert_eq!(m.actuation[idx("Esc")], 1.0);
        assert!(plan.check_positions().is_ok());
    }

    #[test]
    fn plans_aimed_at_empty_slots_are_refused() {
        let mut d = loaded();
        d.edit(|p| p.actuation[proto::key_index(2, 12)] = 1.0);
        let plan = d.plan().unwrap();
        assert!(plan.check_positions().is_err());
    }

    #[test]
    fn limits_follow_each_keys_switch() {
        let mut d = loaded();
        d.edit(|p| {
            p.actuation[idx("Z")] = 3.8;
        });
        let plan = d.plan().unwrap();
        let mut merged = plan.merged(&sample());
        assert!(plan.check_limits(&merged).is_err(), "3.8 mm is past a 3.5 mm switch");
        merged.switch_types[idx("Z")] = 5; // 4 mm switch
        assert!(plan.check_limits(&merged).is_ok());
    }

    #[test]
    fn small_rapid_trigger_needs_competitive_mode() {
        let mut d = loaded();
        d.edit(|p| p.rt[idx("W")] = Rt { on: true, press: 0.01, release: 0.01 });
        let plan = d.plan().unwrap();
        assert!(plan.check_limits(&plan.merged(&sample())).is_err());
        d.edit(|p| p.competitive = true);
        let plan = d.plan().unwrap();
        assert!(plan.check_limits(&plan.merged(&sample())).is_ok());
    }

    #[test]
    fn rebase_keeps_edits_and_follows_the_keyboard_elsewhere() {
        let mut d = loaded();
        d.edit(|p| p.actuation[idx("A")] = 1.2);
        let mut fresh = sample();
        fresh.actuation[idx("S")] = 0.5; // changed on the keyboard meanwhile
        d.set_stored(fresh);
        let dr = d.draft().unwrap();
        assert_eq!(dr.actuation[idx("A")], 1.2);
        assert_eq!(dr.actuation[idx("S")], 0.5);
        assert_eq!(d.changes().len(), 1);
    }

    #[test]
    fn applied_report_clears_written_areas_only() {
        let mut d = loaded();
        d.edit(|p| {
            p.actuation[idx("A")] = 1.2;
            p.competitive = true;
        });
        let plan = d.plan().unwrap();
        let mut after = plan.merged(&sample());
        after.competitive = false; // that area failed
        let report = ApplyReport {
            areas: vec![
                AreaReport { area: Area::Actuation, status: Status::Written },
                AreaReport { area: Area::Competitive, status: Status::Failed("blocked".into()) },
            ],
            after: Some(after),
        };
        d.applied(&report);
        assert_eq!(d.stored().unwrap().actuation[idx("A")], 1.2);
        assert_eq!(d.dirty_areas(), vec![Area::Competitive]);
    }

    #[test]
    fn differences_say_what_the_keyboard_stored() {
        let a = sample();
        let mut b = sample();
        b.actuation[idx("K")] = 1.5;
        b.rt[idx("L")].on = true;
        assert_eq!(differences(Area::Actuation, &a, &b), vec!["K: 1.50 mm (expected 1.60)".to_string()]);
        assert_eq!(differences(Area::RapidTrigger, &a, &b), vec!["L: on, 0.40 mm (expected off)".to_string()]);
        assert!(differences(Area::Deadzone, &a, &b).is_empty());
    }

    // ---- switch types (Switch Selector)

    #[test]
    fn switch_type_is_a_draft_with_undo_and_a_change_line() {
        let mut d = loaded();
        let keys = [idx("Z"), idx("X")];
        d.edit(|p| set_switch_type(p, &keys, 5));
        assert_eq!(d.stored().unwrap().switch_types[idx("Z")], 4, "nothing sent yet");
        assert_eq!(d.dirty_areas(), vec![Area::SwitchType]);
        assert_eq!(d.dirty_keys().into_iter().collect::<Vec<_>>(), vec![idx("Z"), idx("X")]);
        let texts: Vec<String> = d.changes().into_iter().map(|c| c.text).collect();
        assert_eq!(texts, vec!["Switch: Z, X → Hejin Magnetic Amber, type 5, 4.0 mm (was type 4, 3.5 mm)".to_string()]);
        d.undo();
        assert!(!d.is_dirty());
        d.redo();
        d.revert();
        assert!(!d.is_dirty());
    }

    #[test]
    fn shorter_switch_pulls_actuation_and_rapid_trigger_down() {
        let mut d = loaded();
        d.edit(|p| {
            p.switch_types[idx("L")] = 5;
            p.actuation[idx("L")] = 3.8;
            p.rt[idx("L")] = Rt { on: true, press: 3.9, release: 0.5 };
        });
        d.edit(|p| set_switch_type(p, &[idx("L")], 3)); // Raptor HE V2, 3.4 mm
        let p = d.draft().unwrap();
        assert_eq!(p.switch_types[idx("L")], 3);
        assert!(same_mm(p.actuation[idx("L")], 3.4));
        assert!(same_mm(p.rt[idx("L")].press, 3.4), "capped at min(rt max, travel)");
        assert!(same_mm(p.rt[idx("L")].release, 0.5), "values that fit stay");
        // unknown type: draft unchanged
        let before = d.draft().unwrap().clone();
        d.edit(|p| set_switch_type(p, &[idx("L")], 42));
        assert_eq!(d.draft().unwrap(), &before);
    }

    #[test]
    fn switch_type_plan_is_per_key_and_keeps_empty_slots() {
        let mut d = loaded();
        d.edit(|p| set_switch_type(p, &[idx("B"), idx("C")], 5));
        let plan = d.plan().unwrap();
        assert_eq!(plan.switch_types, vec![(idx("C"), 5), (idx("B"), 5)]);
        assert_eq!(plan.areas(), vec![Area::SwitchType]);
        let mut fresh = sample();
        fresh.switch_types[proto::key_index(3, 0)] = 7; // an empty slot holds something odd
        let m = plan.merged(&fresh);
        assert_eq!(m.switch_types[proto::key_index(2, 12)], 0, "slot (2,12) kept");
        assert_eq!(m.switch_types[proto::key_index(3, 0)], 7, "empty slot kept as read");
        assert!(plan.check_positions().is_ok());
        assert!(plan.check_limits(&m).is_ok());
    }

    #[test]
    fn switch_type_on_an_empty_slot_is_refused() {
        let mut d = loaded();
        d.edit(|p| p.switch_types[proto::key_index(2, 12)] = 5);
        assert!(d.plan().unwrap().check_positions().is_err());
    }

    #[test]
    fn new_switch_type_checks_the_keys_current_values() {
        // the keyboard holds 3.8 mm on Z (4 mm switch); going back to 3.5 mm
        // without lowering it must be refused, even though actuation isn't in the plan
        let mut stored = sample();
        stored.switch_types[idx("Z")] = 5;
        stored.actuation[idx("Z")] = 3.8;
        let mut d = Drafts::new();
        d.set_stored(stored.clone());
        d.edit(|p| p.switch_types[idx("Z")] = 4); // raw edit, no clamping
        let plan = d.plan().unwrap();
        let err = plan.check_limits(&plan.merged(&stored)).unwrap_err().to_string();
        assert!(err.contains("lower it first"), "{err}");
        assert!(plan.check_limits(&plan.merged(&stored)).is_err());
        // unknown type refused
        d.edit(|p| p.switch_types[idx("Z")] = 42);
        let plan = d.plan().unwrap();
        assert!(plan.check_limits(&plan.merged(&stored)).is_err());
        // HE 1.01 dead-key bug types 10 & 11 refused both in helper and in Plan::check_limits
        for broken in [10u8, 11] {
            let mut d2 = loaded();
            d2.edit(|p| set_switch_type(p, &[idx("Z")], broken));
            assert!(d2.plan().is_none(), "set_switch_type must ignore broken type {broken}");
            d2.edit(|p| p.switch_types[idx("Z")] = broken);
            let plan = d2.plan().unwrap();
            let err = plan.check_limits(&plan.merged(&sample())).unwrap_err().to_string();
            assert!(err.contains("Z"), "expected key name in error: {err}");
        }
    }

    #[test]
    fn switch_types_are_written_before_actuation() {
        let mut d = loaded();
        d.edit(|p| {
            set_switch_type(p, &[idx("Z")], 5);
            p.actuation[idx("Z")] = 3.8;
            p.competitive = true;
        });
        let plan = d.plan().unwrap();
        let m = plan.merged(&sample());
        assert!(plan.check_limits(&m).is_ok(), "3.8 mm fits once Z is a 4 mm switch");
        assert_eq!(write_order(&plan, &m), vec![Area::Competitive, Area::SwitchType, Area::Actuation]);
        // Competitive mode going off is still last
        let mut s = sample();
        s.competitive = true;
        let mut d2 = Drafts::new();
        d2.set_stored(s.clone());
        d2.edit(|p| {
            set_switch_type(p, &[idx("Z")], 5);
            p.competitive = false;
        });
        let plan = d2.plan().unwrap();
        assert_eq!(write_order(&plan, &plan.merged(&s)), vec![Area::SwitchType, Area::Competitive]);
    }

    #[test]
    fn switch_type_rebase_and_read_back() {
        let mut d = loaded();
        d.edit(|p| set_switch_type(p, &[idx("L")], 3));
        let mut fresh = sample();
        fresh.switch_types[idx("K")] = 6; // changed elsewhere meanwhile
        d.set_stored(fresh.clone());
        assert_eq!(d.draft().unwrap().switch_types[idx("L")], 3);
        assert_eq!(d.draft().unwrap().switch_types[idx("K")], 6);
        // the keyboard stored something else on L
        let mut got = fresh.clone();
        got.switch_types[idx("L")] = 4;
        let mut want = fresh;
        want.switch_types[idx("L")] = 3;
        assert_eq!(differences(Area::SwitchType, &want, &got), vec!["L: switch type 4 (expected 3)".to_string()]);
    }

    #[test]
    fn unverified_areas_are_marked() {
        assert!(Area::SwitchType.write_verified());
        assert!(Area::Actuation.write_verified());
        assert!(Area::Lighting.write_verified());
        assert!(!Area::CustomColors.write_verified());
        assert!(!Area::Competitive.write_verified());
        assert!(!Area::FalseTouch.write_verified());
    }

    // ---- lighting (effect, brightness, speed, colour, per-key colours)

    #[test]
    fn lighting_draft_undo_redo_revert_and_change_text() {
        let mut d = loaded();
        d.edit(|p| {
            p.light.effect = lighting::Effect::Breathing;
            p.light.brightness = lighting::brightness_from_percent(40).unwrap();
            p.light.speed = lighting::speed_from_percent(50).unwrap();
            p.light.color = Rgb::new(0x3c, 0x7e, 0xff);
        });
        assert_eq!(d.dirty_areas(), vec![Area::Lighting]);
        assert!(d.dirty_keys().is_empty(), "global lighting does not dot individual keys");
        let texts: Vec<String> = d.changes().into_iter().map(|c| c.text).collect();
        assert_eq!(
            texts,
            vec!["Backlight: effect → Breathing (was Solid colour), brightness → 40 % (was 59 %), speed → 50 % (was 15 %), colour → #3c7eff (was #ff1af8)".to_string()]
        );
        assert!(d.undo());
        assert!(!d.is_dirty());
        assert!(d.redo());
        assert_eq!(d.draft().unwrap().light.effect, lighting::Effect::Breathing);
        d.revert();
        assert!(!d.is_dirty());
        d.undo();
        assert!(d.is_dirty());
    }

    #[test]
    fn per_key_colors_draft_dots_and_grouped_changes() {
        let mut d = loaded();
        let red = Rgb::new(0xff, 0x00, 0x00);
        let cyan = Rgb::new(0x00, 0xff, 0xff);
        // start with one key already a different stored colour to test "was mixed"
        let mut s = sample();
        s.custom_colors.rows[idx("A") / COLS][idx("A") % COLS] = Rgb::new(0x10, 0x20, 0x30);
        d.set_stored(s);

        d.edit(|p| {
            set_custom_color(p, &[idx("W"), idx("S")], red);
            set_custom_color(p, &[idx("A"), idx("D")], cyan);
        });
        assert_eq!(d.dirty_areas(), vec![Area::CustomColors]);
        let dirty: Vec<usize> = d.dirty_keys().into_iter().collect();
        assert!(dirty.contains(&idx("W")));
        assert!(dirty.contains(&idx("A")));
        assert!(dirty.contains(&idx("S")));
        assert!(dirty.contains(&idx("D")));
        let texts: Vec<String> = d.changes().into_iter().map(|c| c.text).collect();
        assert_eq!(
            texts,
            vec![
                "Per-key colour: W, S → #ff0000 (was #270426)".to_string(),
                "Per-key colour: A, D → #00ffff (was mixed)".to_string(),
            ]
        );
    }

    #[test]
    fn custom_color_plan_preserves_empty_slots_and_refuses_empty_targets() {
        let mut d = loaded();
        let blue = Rgb::new(0x3c, 0x7e, 0xff);
        // set_custom_color helper ignores empty slots
        d.edit(|p| set_custom_color(p, &[idx("W"), proto::key_index(2, 12), proto::key_index(3, 0)], blue));
        let plan = d.plan().unwrap();
        assert_eq!(plan.custom_colors, vec![(idx("W"), blue)]);
        assert!(plan.check_positions().is_ok());

        let mut fresh = sample();
        fresh.custom_colors.rows[3][0] = Rgb::new(0xaa, 0xbb, 0xcc);
        let m = plan.merged(&fresh);
        assert_eq!(m.custom_colors.rows[2][12], Rgb::new(0x11, 0x22, 0x33), "slot (2,12) preserved");
        assert_eq!(m.custom_colors.rows[3][0], Rgb::new(0xaa, 0xbb, 0xcc), "empty slot preserved");
        assert_eq!(m.custom_colors.rows[idx("W") / COLS][idx("W") % COLS], blue);

        // direct edit to empty slot (2,12) must be refused by check_positions
        let mut bad = loaded();
        bad.edit(|p| p.custom_colors.rows[2][12] = blue);
        assert!(bad.plan().unwrap().check_positions().is_err());
    }

    #[test]
    fn lighting_limits_and_write_order() {
        let mut d = loaded();
        d.edit(|p| {
            p.light.effect = lighting::Effect::Custom;
            set_custom_color(p, &[idx("Esc")], Rgb::new(0xff, 0xff, 0xff));
        });
        let plan = d.plan().unwrap();
        let m = plan.merged(&sample());
        assert!(plan.check_limits(&m).is_ok());
        assert_eq!(write_order(&plan, &m), vec![Area::Lighting, Area::CustomColors]);

        // unlisted effect and brightness > 200 are refused
        let mut bad_fx = loaded();
        bad_fx.edit(|p| p.light.effect = lighting::Effect::Other(99));
        let p_fx = bad_fx.plan().unwrap();
        assert!(p_fx.check_limits(&p_fx.merged(&sample())).is_err());

        let mut bad_br = loaded();
        bad_br.edit(|p| p.light.brightness = lighting::BRIGHTNESS_MAX + 1);
        let p_br = bad_br.plan().unwrap();
        assert!(p_br.check_limits(&p_br.merged(&sample())).is_err());
    }

    #[test]
    fn lighting_rebase_conflict_and_readback_diff() {
        let mut d = loaded();
        let blue = Rgb::new(0x3c, 0x7e, 0xff);
        let green = Rgb::new(0x00, 0xb4, 0x2a);
        d.edit(|p| {
            p.light.color = blue;
            set_custom_color(p, &[idx("W")], green);
        });
        // Keyboard changed brightness (e.g. via Fn key) and painted K meanwhile
        let mut fresh = sample();
        fresh.light.brightness = 160;
        fresh.custom_colors.rows[idx("K") / COLS][idx("K") % COLS] = Rgb::new(0xff, 0x7d, 0x00);

        // Conflict detection: plan.expected != fresh for both areas
        let plan = d.plan().unwrap();
        assert!(!Area::Lighting.same(&fresh, &plan.expected));
        assert!(!Area::CustomColors.same(&fresh, &plan.expected));
        assert_eq!(differences(Area::Lighting, &plan.expected, &fresh), vec!["brightness 80 % (expected 59 %)".to_string()]);
        assert_eq!(differences(Area::CustomColors, &plan.expected, &fresh), vec!["K: #ff7d00 (expected #270426)".to_string()]);

        // Rebase keeps our colour & W edits while taking the keyboard's brightness & K
        d.set_stored(fresh.clone());
        let dr = d.draft().unwrap();
        assert_eq!(dr.light.color, blue);
        assert_eq!(dr.light.brightness, 160);
        assert_eq!(dr.custom_colors.rows[idx("W") / COLS][idx("W") % COLS], green);
        assert_eq!(dr.custom_colors.rows[idx("K") / COLS][idx("K") % COLS], Rgb::new(0xff, 0x7d, 0x00));

        // Partial Apply: Lighting succeeds, CustomColors fails -> only CustomColors stays dirty
        let plan2 = d.plan().unwrap();
        let mut after = plan2.merged(&fresh);
        after.custom_colors = fresh.custom_colors.clone();
        let report = ApplyReport {
            areas: vec![
                AreaReport { area: Area::Lighting, status: Status::Written },
                AreaReport { area: Area::CustomColors, status: Status::Failed("locked".into()) },
            ],
            after: Some(after),
        };
        d.applied(&report);
        assert_eq!(d.stored().unwrap().light.color, blue);
        assert_eq!(d.dirty_areas(), vec![Area::CustomColors]);
    }

    #[test]
    fn lighting_cie1931_readback_matches_without_false_mismatch() {
        // Reproduce real-hardware Apply of white (#ffffff) at brightness 117 (59 %):
        // firmware converts RGB->HSV and reads back #272727 through CIE1931_CURVE[117].
        let mut s = sample();
        s.light.brightness = 117;
        let mut d = Drafts::new();
        d.set_stored(s.clone());
        d.edit(|p| p.light.color = Rgb::new(0xff, 0xff, 0xff));
        let plan = d.plan().unwrap();
        let merged = plan.merged(&s);
        let expected = expected_after_write(&plan, &s, &merged);
        assert_eq!(expected.light.color, Rgb::new(0x27, 0x27, 0x27));

        let mut after = s.clone();
        after.light.color = Rgb::new(0x27, 0x27, 0x27);
        assert!(differences(Area::Lighting, &expected, &after).is_empty(), "CIE read-back matches");

        // A genuinely wrong read-back is still caught as a mismatch.
        let mut wrong = after.clone();
        wrong.light.color = Rgb::new(0x00, 0x27, 0x20);
        assert_eq!(differences(Area::Lighting, &expected, &wrong), vec!["colour #002720 (expected #272727)".to_string()]);

        // Picking #ffffff on top of stored #272727 (same hue/sat at brightness 117) is not dirty.
        let mut d2 = Drafts::new();
        d2.set_stored(after);
        d2.edit(|p| p.light.color = Rgb::new(0xff, 0xff, 0xff));
        assert!(!d2.is_dirty(), "white over CIE-scaled white is already stored");
        assert!(d2.changes().is_empty());

        // Switching to Effect::Off leaves previous colour/brightness intact on the keyboard.
        let mut d3 = Drafts::new();
        d3.set_stored(s.clone());
        d3.edit(|p| {
            p.light.effect = lighting::Effect::Off;
            p.light.brightness = 50;
            p.light.color = Rgb::new(0xff, 0x00, 0x00);
        });
        let p3 = d3.plan().unwrap();
        let m3 = p3.merged(&s);
        let e3 = expected_after_write(&p3, &s, &m3);
        assert_eq!(e3.light.effect, lighting::Effect::Off);
        assert_eq!(e3.light.color, s.light.color);
        assert_eq!(e3.light.brightness, s.light.brightness);
    }

    // ---- keymap, presets, macros, advanced keys, feature switches (Milestones 5 & 6)

    #[test]
    fn keymap_draft_blocked_codes_and_empty_slot_safety() {
        let mut d = loaded();
        // Remap Caps Lock -> Esc on WinBase
        d.edit(|p| set_keymap_codes(p, Layer::WinBase, &[idx("Caps Lock")], 0x0029));
        assert_eq!(d.dirty_areas(), vec![Area::Keymap]);
        assert!(d.dirty_keymap_keys(Layer::WinBase).contains(&idx("Caps Lock")));
        assert!(d.dirty_keymap_keys(Layer::WinFn).is_empty());
        assert_eq!(d.dirty_layers(), [true, false, false, false]);
        assert_eq!(d.changes()[0].text, "Keymap (Windows base): Caps Lock → ESC (was CAPSLOCK)");

        // Blocked bootloader/wipe keycodes are refused both in helper and Plan::check_limits
        let snap = d.draft().unwrap().clone();
        d.edit(|p| set_keymap_codes(p, Layer::WinBase, &[idx("Caps Lock")], 0x7C00));
        assert_eq!(d.draft().unwrap(), &snap);
        let mut bad = loaded();
        bad.edit(|p| p.keymap.layers[0][idx("A")] = 0x7C03);
        let bp = bad.plan().unwrap();
        assert!(bp.check_limits(&bp.merged(&sample())).is_err());

        // Empty slot (2,12) is ignored by helper and refused by check_positions
        let mut bad_pos = loaded();
        bad_pos.edit(|p| p.keymap.layers[0][proto::key_index(2, 12)] = 0x0004);
        assert!(bad_pos.plan().unwrap().check_positions().is_err());

        // Merge keeps empty slot (2,12) untouched
        let plan = d.plan().unwrap();
        let mut fresh = sample();
        fresh.keymap.layers[0][proto::key_index(2, 12)] = 0xBEEF;
        let m = plan.merged(&fresh);
        assert_eq!(m.keymap.layers[0][proto::key_index(2, 12)], 0xBEEF);
        assert_eq!(m.keymap.layers[0][idx("Caps Lock")], 0x0029);

        // Undo / redo / revert
        assert!(d.undo());
        assert!(!d.is_dirty());
        assert!(d.redo());
        assert!(d.is_dirty());
        d.revert();
        assert!(!d.is_dirty());
    }

    #[test]
    fn remap_presets_produce_real_changes_and_preserve_empty_slots() {
        for preset in [RemapPreset::Dvorak, RemapPreset::Colemak, RemapPreset::Workman] {
            let mut d = loaded();
            d.edit(|p| apply_remap_preset(p, Layer::WinBase, preset));
            assert!(d.is_dirty(), "{preset:?} should change keys on WinBase");
            let plan = d.plan().unwrap();
            assert!(plan.check_positions().is_ok(), "{preset:?} must only touch real keys");
            assert!(plan.check_limits(&plan.merged(&sample())).is_ok());
            assert_eq!(d.draft().unwrap().keymap.layers[0][proto::key_index(2, 12)], 0x1234);
            // Default preset restores back to clean
            d.edit(|p| apply_remap_preset(p, Layer::WinBase, RemapPreset::Default));
            assert!(!d.is_dirty(), "Default preset should restore QWERTY");
        }
    }

    #[test]
    fn macros_draft_byte_limit_and_delay_readback() {
        let mut d = loaded();
        let steps = vec![
            MacroAction::Down(0x04),
            MacroAction::Delay(255), // encodes/decodes as 254 on hardware
            MacroAction::Up(0x04),
            MacroAction::Delay(10),
        ];
        d.edit(|p| set_macro_actions(p, 0, steps.clone()).unwrap());
        assert_eq!(d.dirty_areas(), vec![Area::Macros]);
        // 16 empty slots = 16 bytes; M1 adds 3 + 4 + 3 + 4 = 14 bytes -> 30 bytes total
        assert_eq!(macro_bytes_used(&d.draft().unwrap().macros.macros), 30);

        let plan = d.plan().unwrap();
        let m = plan.merged(&sample());
        assert!(plan.check_limits(&m).is_ok());
        let exp = expected_after_write(&plan, &sample(), &m);
        assert_eq!(exp.macros.macros[0][1], MacroAction::Delay(254));

        // Overflowing 3091 bytes is rejected
        let huge = vec![MacroAction::Delay(10); 800]; // 3200 bytes > 3091
        let mut p = sample();
        assert!(set_macro_actions(&mut p, 0, huge).is_err());
    }

    #[test]
    fn advanced_keys_dks_mt_tgl_and_pairs_write_order_and_20_limit() {
        use crate::features::advanced::{DksBinding, DksEvent};

        let mut d = loaded();
        let mut dks = Dks::default();
        dks.bindings[0] = DksBinding::from_events(0x1A, [DksEvent::HoldUntil(4), DksEvent::None, DksEvent::None, DksEvent::None]).unwrap();
        dks.bindings[1] = DksBinding::from_events(0xE1, [DksEvent::None, DksEvent::HoldUntil(3), DksEvent::None, DksEvent::None]).unwrap();

        d.edit(|p| {
            // DKS on W (1, 2)
            let ds = set_dks_on_key(p, Layer::WinBase, 1, 2, dks).unwrap();
            assert_eq!(ds, 0);
            // Mod Tap on Caps Lock (2, 0): tap Esc, hold LCtrl, 200 ms
            let ms = set_mt_on_key(p, Layer::WinBase, 2, 0, HoldTap { tap: 0x29, hold: 0xE0, hold_ms: 200 }).unwrap();
            assert_eq!(ms, 0);
            // Toggle on LShift (3, 1): toggle LShift
            let ts = set_tgl_on_key(p, Layer::WinBase, 3, 1, Toggle { key: 0xE1 }).unwrap();
            assert_eq!(ts, TGL_FIRST);
            // SOCD pair on A (2, 1) + D (2, 3)
            let ps = set_pair_in_draft(
                p,
                None,
                KeyPair {
                    mode: PairMode::SocdLastInput,
                    travel_mm: 1.60,
                    follow_global: true,
                    rapid_trigger: true,
                    key1: (2, 1),
                    key2: (2, 3),
                    layer: 0,
                },
            )
            .unwrap();
            assert_eq!(ps, 0);
        });
        assert_eq!(advanced_usage(d.draft().unwrap()).total(), 4);

        let plan = d.plan().unwrap();
        let m = plan.merged(&sample());
        assert!(plan.check_positions().is_ok());
        assert!(plan.check_limits(&m).is_ok());
        // Dks and TapDance MUST be written before Keymap!
        let ord = write_order(&plan, &m);
        let pos_dks = ord.iter().position(|a| *a == Area::Dks).unwrap();
        let pos_td = ord.iter().position(|a| *a == Area::TapDance).unwrap();
        let pos_km = ord.iter().position(|a| *a == Area::Keymap).unwrap();
        assert!(pos_dks < pos_km && pos_td < pos_km, "slots must precede keymap: {ord:?}");

        // Removing DKS from W restores W and prunes slot 0
        d.edit(|p| remove_keymap_advanced(p, Layer::WinBase, 1, 2));
        assert!(d.draft().unwrap().dks.is_empty());
        assert_eq!(advanced_usage(d.draft().unwrap()).total(), 3);

        // OKS pair and same-key pair are rejected
        let mut p = sample();
        assert!(set_pair_in_draft(
            &mut p,
            None,
            KeyPair { mode: PairMode::Oks, travel_mm: 1.6, follow_global: true, rapid_trigger: false, key1: (2, 1), key2: (2, 3), layer: 0 }
        )
        .is_err());
        assert!(set_pair_in_draft(
            &mut p,
            None,
            KeyPair { mode: PairMode::RappySnappy, travel_mm: 1.6, follow_global: true, rapid_trigger: false, key1: (2, 1), key2: (2, 1), layer: 0 }
        )
        .is_err());

        // Hardware 20-key limit is enforced across pairs + keymap advanced keys
        let mut p20 = sample();
        for s in 0..20u8 {
            let k1 = keymap::LAYOUT[s as usize];
            let k2 = keymap::LAYOUT[s as usize + 1];
            set_pair_in_draft(
                &mut p20,
                None,
                KeyPair {
                    mode: PairMode::RappySnappy,
                    travel_mm: 1.6,
                    follow_global: true,
                    rapid_trigger: false,
                    key1: (k1.row, k1.col),
                    key2: (k2.row, k2.col),
                    layer: 0,
                },
            )
            .unwrap();
        }
        assert_eq!(advanced_usage(&p20).total(), 20);
        assert!(set_tgl_on_key(&mut p20, Layer::WinBase, 0, 0, Toggle { key: 0x29 }).is_err());
    }

    #[test]
    fn feature_switches_preserve_rgb_area_and_stay_unverified() {
        let mut d = loaded();
        d.edit(|p| {
            p.features.nkro = false;
            p.features.win_lock = true;
            p.features.mac_mode = true;
            p.features.wasd_swap = true;
        });
        assert_eq!(d.dirty_areas(), vec![Area::Features]);
        assert_eq!(
            d.changes()[0].text,
            "Keyboard switches: NKRO off, Win lock on, Mac mode on, WASD swap on"
        );
        let plan = d.plan().unwrap();
        let mut fresh = sample();
        fresh.features.rgb_area = 1; // keyboard reports rgb_area = 1
        let m = plan.merged(&fresh);
        assert_eq!(m.features.rgb_area, 1, "rgb_area must always be preserved from fresh read");
        assert!(!m.features.nkro);
        assert!(m.features.win_lock);

        // All Milestone 5 & 6 areas must stay NOT YET VERIFIED
        for a in [Area::Keymap, Area::Macros, Area::Dks, Area::TapDance, Area::KeyPairs, Area::Features] {
            assert!(!a.write_verified(), "{a:?} must remain NOT YET VERIFIED");
        }
    }
}
